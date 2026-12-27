import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';

// Mirrors `Channel`, `PlaybackState`, `AudioEvent` and `StreamFormat` in
// src-tauri/src/audio.rs

export type AudioChannel = 'live' | 'preview';
export type PlaybackState = 'idle' | 'loading' | 'playing';
export type StreamFormat = 'hls' | 'mp3';

export interface AudioEvent {
  channel: AudioChannel;
  state: PlaybackState;
  /** Present when the channel went idle because playback failed */
  error?: string;
}

// Commands are fire-and-forget: what actually happened arrives as an event

export function playStream(format: StreamFormat, lowQuality: boolean): Promise<void> {
  return invoke('audio_play', { format, lowQuality });
}

export function stopStream(): Promise<void> {
  return invoke('audio_stop');
}

export function playPreview(url: string): Promise<void> {
  return invoke('audio_play_preview', { url });
}

export function stopPreview(): Promise<void> {
  return invoke('audio_stop_preview');
}

/** `volume` runs from 0 to 1 */
export function setVolume(volume: number): Promise<void> {
  return invoke('audio_set_volume', { volume });
}

export function onAudioEvent(handler: (event: AudioEvent) => void): Promise<UnlistenFn> {
  return listen<AudioEvent>('audio:state', event => handler(event.payload));
}

/** Turns the visualizer's spectrum frames on or off on the native side */
export function setSpectrumEnabled(enabled: boolean): Promise<void> {
  return invoke('audio_set_spectrum', { enabled });
}

/** Each frame is one bar height per frequency bin, 0 to 255 */
export function onSpectrum(handler: (bars: number[]) => void): Promise<UnlistenFn> {
  return listen<number[]>('audio:spectrum', event => handler(event.payload));
}
