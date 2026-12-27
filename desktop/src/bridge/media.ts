import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';

// Mirrors `NowPlaying` and `MediaCommand` in src-tauri/src/media.rs

export interface NowPlaying {
  title: string;
  artist: string;
  album: string;
  /** Cover art URL */
  artwork: string;
  /** Song length in seconds */
  length: number;
  playing: boolean;
}

export type MediaCommand = 'play' | 'stop' | 'toggle';

/** Updates the system's now-playing display */
export function updateNowPlaying(nowPlaying: NowPlaying): Promise<void> {
  return invoke('media_update', { nowPlaying });
}

/** Media keys, and anything else that drives the system's media controls */
export function onMediaCommand(handler: (command: MediaCommand) => void): Promise<UnlistenFn> {
  return listen<MediaCommand>('media:command', event => handler(event.payload));
}
