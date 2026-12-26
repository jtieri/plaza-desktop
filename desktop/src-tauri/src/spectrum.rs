//! The frequency spectrum behind the player's visualizer.
//!
//! On the website this is a Web Audio `AnalyserNode` hanging off the `<audio>`
//! element. Here the audio never enters the webview, so the same analysis runs on
//! this side, on samples read from the player's [`SampleTap`], and the resulting
//! bars are sent to the UI to draw.
//!
//! [`Analyser`] follows the `AnalyserNode` algorithm (Blackman window, FFT,
//! smoothing over time, decibel scaling to bytes) with the website's settings, so
//! the bars look the same.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::Thread;
use std::time::Duration;

use plaza_audio::SampleTap;
use rustfft::num_complex::Complex;
use rustfft::{Fft, FftPlanner};

/// Samples per analysis window. The website sets `fftSize = 512`.
pub const FFT_SIZE: usize = 512;
/// Number of frequency bins an analysis yields.
pub const BIN_COUNT: usize = FFT_SIZE / 2;

// `AnalyserNode` defaults, which the website leaves alone.
const SMOOTHING: f32 = 0.8;
const MIN_DECIBELS: f32 = -100.0;
const MAX_DECIBELS: f32 = -30.0;

/// The website only draws the spectrum below this frequency.
const DISPLAY_LIMIT_HZ: f32 = 10_000.0;

/// How often a frame is produced while the visualizer is on.
const FRAME_INTERVAL: Duration = Duration::from_millis(33);

/// Turns windows of samples into bar heights, remembering the previous frame so
/// the bars ease rather than jump.
pub struct Analyser {
    fft: Arc<dyn Fft<f32>>,
    window: Vec<f32>,
    buffer: Vec<Complex<f32>>,
    smoothed: Vec<f32>,
    bytes: Vec<u8>,
}

impl Default for Analyser {
    fn default() -> Self {
        Self::new()
    }
}

impl Analyser {
    /// An analyser with no history.
    pub fn new() -> Self {
        // The Blackman window as the Web Audio specification defines it.
        let (a0, a1, a2) = (0.42, 0.5, 0.08);
        let window = (0..FFT_SIZE)
            .map(|n| {
                let phase = 2.0 * std::f32::consts::PI * n as f32 / FFT_SIZE as f32;
                a0 - a1 * phase.cos() + a2 * (2.0 * phase).cos()
            })
            .collect();

        Self {
            fft: FftPlanner::new().plan_fft_forward(FFT_SIZE),
            window,
            buffer: vec![Complex::default(); FFT_SIZE],
            smoothed: vec![0.0; BIN_COUNT],
            bytes: vec![0; BIN_COUNT],
        }
    }

    /// Analyse the most recent [`FFT_SIZE`] samples of `samples` and return one
    /// byte per bin, `0` for silence up to `255` for full scale.
    ///
    /// Fewer samples than a full window are treated as preceded by silence, and an
    /// empty slice is silence, which lets the bars fall away after playback stops.
    pub fn process(&mut self, samples: &[f32]) -> &[u8] {
        let recent = &samples[samples.len().saturating_sub(FFT_SIZE)..];
        let lead = FFT_SIZE - recent.len();

        for (i, slot) in self.buffer.iter_mut().enumerate() {
            let sample = if i < lead { 0.0 } else { recent[i - lead] };
            // A decoder glitch must not poison the smoothing history with NaN.
            let sample = if sample.is_finite() { sample } else { 0.0 };
            *slot = Complex::new(sample * self.window[i], 0.0);
        }
        self.fft.process(&mut self.buffer);

        let scale = 255.0 / (MAX_DECIBELS - MIN_DECIBELS);
        for (k, (smoothed, byte)) in self.smoothed.iter_mut().zip(&mut self.bytes).enumerate() {
            let magnitude = self.buffer[k].norm() / FFT_SIZE as f32;
            *smoothed = SMOOTHING * *smoothed + (1.0 - SMOOTHING) * magnitude;
            // log10(0) is -inf, which clamps to 0 like any other quiet bin.
            let decibels = 20.0 * smoothed.log10();
            *byte = (scale * (decibels - MIN_DECIBELS)).clamp(0.0, 255.0) as u8;
        }
        &self.bytes
    }

    /// Whether every bar has fallen to zero.
    pub fn is_silent(&self) -> bool {
        self.bytes.iter().all(|&b| b == 0)
    }
}

/// How many bins the website draws for audio at `sample_rate`: those below 10 kHz,
/// counted the same slightly conservative way its drawing code counts them.
pub fn visible_bins(sample_rate: u32) -> usize {
    if sample_rate == 0 {
        return 0;
    }
    let bin_width = sample_rate as f32 / FFT_SIZE as f32;
    let mut frequency = bin_width;
    let mut bins = 0;
    while frequency + bin_width < DISPLAY_LIMIT_HZ && bins < BIN_COUNT {
        frequency += bin_width;
        bins += 1;
    }
    bins
}

/// Controls the thread that analyses the tap and emits frames.
///
/// The thread sleeps while the visualizer is off and costs nothing.
#[derive(Clone)]
pub struct SpectrumHandle {
    enabled: Arc<AtomicBool>,
    thread: Thread,
}

impl SpectrumHandle {
    /// Start the analysis thread, reading from `tap` and handing each frame of
    /// bar heights to `emit`.
    ///
    /// # Errors
    /// Fails only if the thread cannot be spawned.
    pub fn spawn(tap: SampleTap, emit: impl Fn(&[u8]) + Send + 'static) -> std::io::Result<Self> {
        let enabled = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&enabled);
        let join = std::thread::Builder::new()
            .name("plaza-desktop-spectrum".to_owned())
            .spawn(move || run(&tap, &flag, &emit))?;
        Ok(Self {
            enabled,
            thread: join.thread().clone(),
        })
    }

    /// Turn frame production on or off.
    pub fn set_enabled(&self, enabled: bool) {
        self.enabled.store(enabled, Ordering::Release);
        if enabled {
            self.thread.unpark();
        }
    }
}

fn run(tap: &SampleTap, enabled: &AtomicBool, emit: &dyn Fn(&[u8])) {
    let mut analyser = Analyser::new();
    let mut samples = Vec::with_capacity(FFT_SIZE);
    let mut last_written = 0;
    let mut bins = 0;

    loop {
        if !enabled.load(Ordering::Acquire) {
            // Start from rest next time rather than from a stale frame.
            analyser = Analyser::new();
            std::thread::park();
            continue;
        }

        let info = tap.snapshot(&mut samples);
        let fresh = info.written != last_written && !samples.is_empty();
        last_written = info.written;
        if fresh {
            bins = visible_bins(info.sample_rate);
        } else {
            // Nothing played since the last frame: paused, stopped, or stalled.
            samples.clear();
        }

        let was_silent = analyser.is_silent();
        let frame = analyser.process(&samples);
        // Once the bars have settled at zero there is nothing new to draw.
        if !(was_silent && frame.iter().all(|&b| b == 0)) {
            emit(&frame[..bins.min(frame.len())]);
        }

        std::thread::sleep(FRAME_INTERVAL);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use super::*;

    /// Loud enough to register clearly, quiet enough not to saturate neighbouring
    /// bars at 255 (the window spreads a tone over a few bins).
    const TONE: f32 = 0.01;

    fn sine(frequency: f32, sample_rate: u32, amplitude: f32) -> Vec<f32> {
        (0..FFT_SIZE)
            .map(|n| {
                let t = n as f32 / sample_rate as f32;
                amplitude * (2.0 * std::f32::consts::PI * frequency * t).sin()
            })
            .collect()
    }

    /// Run enough frames for the smoothing to settle.
    fn settle(analyser: &mut Analyser, samples: &[f32]) -> Vec<u8> {
        for _ in 0..50 {
            analyser.process(samples);
        }
        analyser.process(samples).to_vec()
    }

    fn loudest(frame: &[u8]) -> usize {
        frame
            .iter()
            .enumerate()
            .max_by_key(|&(_, &level)| level)
            .map(|(bin, _)| bin)
            .unwrap()
    }

    #[test]
    fn silence_is_all_zeros() {
        let mut analyser = Analyser::new();
        assert!(analyser.process(&[0.0; FFT_SIZE]).iter().all(|&b| b == 0));
        assert!(analyser.process(&[]).iter().all(|&b| b == 0));
        assert!(analyser.is_silent());
    }

    #[test]
    fn a_tone_peaks_in_its_own_bin() {
        let rate = 48_000;
        let bin_width = rate as f32 / FFT_SIZE as f32;
        for bin in [4, 20, 64, 100] {
            let mut analyser = Analyser::new();
            let frame = settle(&mut analyser, &sine(bin as f32 * bin_width, rate, TONE));

            assert_eq!(loudest(&frame), bin);
            assert!(frame[bin] > 100, "bin {bin} only reached {}", frame[bin]);
            assert!(frame[bin] < 255, "bin {bin} saturated");
            // Far from the tone the window keeps leakage out.
            let far = if bin > 128 { 10 } else { 200 };
            assert_eq!(frame[far], 0);
        }
    }

    #[test]
    fn louder_is_taller() {
        let quiet = settle(&mut Analyser::new(), &sine(1_500.0, 48_000, 0.001));
        let loud = settle(&mut Analyser::new(), &sine(1_500.0, 48_000, TONE));
        let bin = loudest(&loud);
        assert!(quiet[bin] > 0);
        assert!(loud[bin] > quiet[bin]);
    }

    #[test]
    fn bars_rise_and_fall_gradually() {
        let mut analyser = Analyser::new();
        let tone = sine(3_000.0, 48_000, TONE);
        let bin = 32;

        let first = analyser.process(&tone)[bin];
        let settled = settle(&mut analyser, &tone)[bin];
        assert!(
            first < settled,
            "{first} should still be rising to {settled}"
        );

        let after_one = analyser.process(&[])[bin];
        assert!(after_one > 0 && after_one < settled);
        assert!(!analyser.is_silent());

        for _ in 0..200 {
            analyser.process(&[]);
        }
        assert!(analyser.is_silent());
    }

    #[test]
    fn full_scale_saturates_instead_of_wrapping() {
        let frame = settle(&mut Analyser::new(), &sine(3_000.0, 48_000, 1.0));
        assert_eq!(frame[32], 255);
    }

    #[test]
    fn a_short_window_is_padded_not_rejected() {
        let mut analyser = Analyser::new();
        let frame = settle(&mut analyser, &sine(3_000.0, 48_000, 0.5)[..100]);
        assert!(frame.iter().any(|&b| b > 0));
    }

    #[test]
    fn only_the_newest_samples_of_a_long_buffer_count() {
        let mut old_then_tone = vec![0.9; 4096];
        old_then_tone.extend(sine(3_000.0, 48_000, 0.5));

        let from_long = settle(&mut Analyser::new(), &old_then_tone);
        let from_exact = settle(&mut Analyser::new(), &sine(3_000.0, 48_000, 0.5));
        assert_eq!(from_long, from_exact);
    }

    #[test]
    fn bad_samples_do_not_stick() {
        let mut analyser = Analyser::new();
        let mut glitch = sine(3_000.0, 48_000, 0.5);
        glitch[10] = f32::NAN;
        glitch[11] = f32::INFINITY;
        analyser.process(&glitch);

        for _ in 0..200 {
            analyser.process(&[]);
        }
        assert!(analyser.is_silent());
    }

    #[test]
    fn visible_bins_stop_short_of_ten_kilohertz() {
        // 48 kHz: 93.75 Hz per bin.
        assert_eq!(visible_bins(48_000), 105);
        // 44.1 kHz: ~86.13 Hz per bin.
        assert_eq!(visible_bins(44_100), 115);
        // Below a 20 kHz sample rate every bin is under the limit.
        assert_eq!(visible_bins(8_000), BIN_COUNT);
        assert_eq!(visible_bins(0), 0);

        for rate in [22_050, 32_000, 44_100, 48_000, 96_000] {
            let bins = visible_bins(rate);
            let top = (bins + 1) as f32 * rate as f32 / FFT_SIZE as f32;
            assert!(top < DISPLAY_LIMIT_HZ, "{rate} Hz draws up to {top} Hz");
        }
    }

    #[test]
    fn the_thread_stays_quiet_until_enabled_and_while_nothing_plays() {
        let tap = SampleTap::new(FFT_SIZE);
        let (frames, received) = mpsc::channel::<Vec<u8>>();
        let handle = SpectrumHandle::spawn(tap, move |frame| {
            let _ = frames.send(frame.to_vec());
        })
        .unwrap();

        assert!(received.recv_timeout(Duration::from_millis(150)).is_err());

        // Enabled with an empty tap: all-zero frames are not worth sending.
        handle.set_enabled(true);
        assert!(received.recv_timeout(Duration::from_millis(150)).is_err());
    }
}
