//! A window onto the audio at the moment it is played.
//!
//! A [`SampleTap`] holds the most recent stretch of output, downmixed to mono. The
//! player writes to it from the output path, sample for sample as the device
//! consumes them, so what a reader sees lines up with what is being heard rather
//! than with what has merely been decoded and queued. It exists for visualizers.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use rodio::Source;

/// How many mono samples the output path gathers before handing them over.
/// Small enough to stay current, large enough to keep locking rare.
const FLUSH_FRAMES: usize = 256;

#[derive(Debug)]
struct Ring {
    samples: VecDeque<f32>,
    capacity: usize,
    sample_rate: u32,
    written: u64,
}

/// A snapshot's bookkeeping, returned by [`SampleTap::snapshot`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TapInfo {
    /// Sample rate of the captured audio in Hz; `0` if nothing has played yet.
    pub sample_rate: u32,
    /// Total mono samples written since the tap was created or cleared. If this has
    /// not moved between two snapshots, no audio was played in between.
    pub written: u64,
}

/// A shared, fixed-size buffer of the most recently played mono samples.
///
/// Cloning yields another handle to the same buffer.
#[derive(Debug, Clone)]
pub struct SampleTap {
    ring: Arc<Mutex<Ring>>,
}

impl SampleTap {
    /// A tap that remembers the last `capacity` mono samples.
    pub fn new(capacity: usize) -> Self {
        Self {
            ring: Arc::new(Mutex::new(Ring {
                samples: VecDeque::with_capacity(capacity),
                capacity,
                sample_rate: 0,
                written: 0,
            })),
        }
    }

    /// Copy the remembered samples into `out`, oldest first, replacing its contents.
    /// `out` ends up shorter than the capacity until enough audio has played.
    pub fn snapshot(&self, out: &mut Vec<f32>) -> TapInfo {
        let ring = self.ring.lock().unwrap_or_else(PoisonError::into_inner);
        out.clear();
        out.extend(ring.samples.iter().copied());
        TapInfo {
            sample_rate: ring.sample_rate,
            written: ring.written,
        }
    }

    /// Forget everything captured so far.
    pub fn clear(&self) {
        let mut ring = self.ring.lock().unwrap_or_else(PoisonError::into_inner);
        ring.samples.clear();
        ring.written = 0;
    }

    /// Append mono samples. Called from the audio output path, so it never waits:
    /// if a reader holds the lock, this batch is dropped. A visualizer losing a few
    /// milliseconds is invisible; the output stalling is not.
    fn push(&self, mono: &[f32], sample_rate: u32) {
        let Ok(mut ring) = self.ring.try_lock() else {
            return;
        };
        ring.sample_rate = sample_rate;
        ring.written += mono.len() as u64;
        // Only the newest `capacity` samples can survive.
        let mono = &mono[mono.len().saturating_sub(ring.capacity)..];
        let overflow = (ring.samples.len() + mono.len()).saturating_sub(ring.capacity);
        ring.samples.drain(..overflow);
        ring.samples.extend(mono.iter().copied());
    }
}

/// Wraps a source and copies what passes through it into a [`SampleTap`].
pub(crate) struct Tapped<S> {
    inner: S,
    tap: SampleTap,
    channels: u16,
    sample_rate: u32,
    /// Sum and count of the samples of the frame in progress.
    frame_sum: f32,
    frame_len: u16,
    pending: Vec<f32>,
}

impl<S> Tapped<S>
where
    S: Source<Item = f32>,
{
    pub(crate) fn new(inner: S, tap: SampleTap) -> Self {
        Self {
            channels: inner.channels().max(1),
            sample_rate: inner.sample_rate(),
            inner,
            tap,
            frame_sum: 0.0,
            frame_len: 0,
            pending: Vec::with_capacity(FLUSH_FRAMES),
        }
    }

    fn flush(&mut self) {
        if !self.pending.is_empty() {
            self.tap.push(&self.pending, self.sample_rate);
            self.pending.clear();
        }
    }
}

impl<S> Iterator for Tapped<S>
where
    S: Source<Item = f32>,
{
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        let Some(sample) = self.inner.next() else {
            self.flush();
            return None;
        };

        self.frame_sum += sample;
        self.frame_len += 1;
        if self.frame_len == self.channels {
            self.pending.push(self.frame_sum / f32::from(self.channels));
            self.frame_sum = 0.0;
            self.frame_len = 0;
            if self.pending.len() >= FLUSH_FRAMES {
                self.flush();
            }
        }
        Some(sample)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.inner.size_hint()
    }
}

impl<S> Source for Tapped<S>
where
    S: Source<Item = f32>,
{
    fn current_frame_len(&self) -> Option<usize> {
        self.inner.current_frame_len()
    }

    fn channels(&self) -> u16 {
        self.inner.channels()
    }

    fn sample_rate(&self) -> u32 {
        self.inner.sample_rate()
    }

    fn total_duration(&self) -> Option<Duration> {
        self.inner.total_duration()
    }
}

#[cfg(test)]
mod tests {
    use rodio::buffer::SamplesBuffer;

    use super::*;

    fn drain(source: impl Source<Item = f32>) -> Vec<f32> {
        source.collect()
    }

    fn snapshot(tap: &SampleTap) -> (Vec<f32>, TapInfo) {
        let mut out = Vec::new();
        let info = tap.snapshot(&mut out);
        (out, info)
    }

    #[test]
    fn a_fresh_tap_is_empty() {
        let (samples, info) = snapshot(&SampleTap::new(8));
        assert!(samples.is_empty());
        assert_eq!(
            info,
            TapInfo {
                sample_rate: 0,
                written: 0
            }
        );
    }

    #[test]
    fn audio_passes_through_untouched() {
        let input = vec![0.1, -0.2, 0.3, -0.4, 0.5, -0.6];
        let tapped = Tapped::new(
            SamplesBuffer::new(2, 44_100, input.clone()),
            SampleTap::new(8),
        );
        assert_eq!(tapped.channels(), 2);
        assert_eq!(tapped.sample_rate(), 44_100);
        assert_eq!(drain(tapped), input);
    }

    #[test]
    fn stereo_is_downmixed_to_mono() {
        let tap = SampleTap::new(8);
        let source = SamplesBuffer::new(2, 48_000, vec![1.0, 0.0, 0.5, 0.5, -1.0, 1.0]);
        drain(Tapped::new(source, tap.clone()));

        let (samples, info) = snapshot(&tap);
        assert_eq!(samples, [0.5, 0.5, 0.0]);
        assert_eq!(
            info,
            TapInfo {
                sample_rate: 48_000,
                written: 3
            }
        );
    }

    #[test]
    fn only_the_newest_samples_are_kept() {
        let tap = SampleTap::new(4);
        let ramp: Vec<f32> = (0..1000).map(|i| i as f32).collect();
        drain(Tapped::new(SamplesBuffer::new(1, 8_000, ramp), tap.clone()));

        let (samples, info) = snapshot(&tap);
        assert_eq!(samples, [996.0, 997.0, 998.0, 999.0]);
        assert_eq!(info.written, 1000);
    }

    #[test]
    fn a_trailing_partial_frame_is_not_reported() {
        let tap = SampleTap::new(8);
        // Three samples of stereo: one whole frame and half of another.
        drain(Tapped::new(
            SamplesBuffer::new(2, 8_000, vec![1.0, 1.0, 0.5]),
            tap.clone(),
        ));
        assert_eq!(snapshot(&tap).0, [1.0]);
    }

    #[test]
    fn successive_sources_accumulate() {
        let tap = SampleTap::new(4);
        drain(Tapped::new(
            SamplesBuffer::new(1, 8_000, vec![1.0, 2.0]),
            tap.clone(),
        ));
        drain(Tapped::new(
            SamplesBuffer::new(1, 8_000, vec![3.0]),
            tap.clone(),
        ));

        let (samples, info) = snapshot(&tap);
        assert_eq!(samples, [1.0, 2.0, 3.0]);
        assert_eq!(info.written, 3);
    }

    #[test]
    fn clearing_forgets_the_audio_and_the_count() {
        let tap = SampleTap::new(4);
        drain(Tapped::new(
            SamplesBuffer::new(1, 8_000, vec![1.0, 2.0]),
            tap.clone(),
        ));
        tap.clear();

        let (samples, info) = snapshot(&tap);
        assert!(samples.is_empty());
        assert_eq!(info.written, 0);
    }

    #[test]
    fn a_busy_reader_costs_a_batch_not_a_stall() {
        let tap = SampleTap::new(4);
        let guard = tap.ring.lock().unwrap();
        // Must return immediately even though the lock is held.
        tap.push(&[1.0, 2.0], 8_000);
        drop(guard);

        assert!(snapshot(&tap).0.is_empty());
    }

    #[test]
    fn a_zero_capacity_tap_keeps_nothing_but_still_counts() {
        let tap = SampleTap::new(0);
        drain(Tapped::new(
            SamplesBuffer::new(1, 8_000, vec![1.0, 2.0]),
            tap.clone(),
        ));

        let (samples, info) = snapshot(&tap);
        assert!(samples.is_empty());
        assert_eq!(info.written, 2);
    }
}
