import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import type { PlaybackState } from '@desktop/bridge/audio.ts';
import { installPreviewAudio } from '@desktop/bridge/previewAudio.ts';

const CLIP = 'https://media.plaza.one/previews/52ca6275e07f20da.mp3';

const backend = {
  play: vi.fn<(url: string) => Promise<void>>(),
  stop: vi.fn<() => Promise<void>>(),
};
const nativePlay = vi.fn(() => Promise.resolve());
const nativePause = vi.fn();
let feed: (state: PlaybackState) => void;

function clip(src = CLIP): { el: HTMLAudioElement; events: string[] } {
  const el = document.createElement('audio');
  el.src = src;
  const events: string[] = [];
  for (const name of ['play', 'pause', 'timeupdate']) {
    el.addEventListener(name, () => events.push(name));
  }
  return { el, events };
}

beforeAll(() => {
  // Stand-ins for the webview's own implementation, so we can see what falls through
  HTMLMediaElement.prototype.play = nativePlay;
  HTMLMediaElement.prototype.pause = nativePause;
  feed = installPreviewAudio(backend);
});

beforeEach(() => {
  vi.useFakeTimers();
  backend.play.mockReset().mockResolvedValue();
  backend.stop.mockReset().mockResolvedValue();
  nativePlay.mockClear();
  nativePause.mockClear();
});

afterEach(() => {
  // Leave no element active for the next test
  feed('idle');
  vi.useRealTimers();
});

describe('preview audio shim', () => {
  it('plays preview clips natively and announces it', async () => {
    const { el, events } = clip();

    await el.play();

    expect(backend.play).toHaveBeenCalledWith(CLIP);
    expect(nativePlay).not.toHaveBeenCalled();
    expect(events).toEqual(['play']);
  });

  it('leaves other media to the webview', async () => {
    for (const src of ['https://example.com/a.mp3', 'https://media.plaza.one/covers/a.jpg', '']) {
      const { el } = clip(src);
      await el.play();
      el.pause();
    }
    const video = document.createElement('video');
    video.src = CLIP;
    await video.play();

    expect(backend.play).not.toHaveBeenCalled();
    expect(backend.stop).not.toHaveBeenCalled();
    expect(nativePlay).toHaveBeenCalledTimes(4);
    expect(nativePause).toHaveBeenCalledTimes(3);
  });

  it('keeps the clock at zero until audio is actually playing', async () => {
    const { el, events } = clip();
    await el.play();

    vi.advanceTimersByTime(2000);
    expect(el.currentTime).toBe(0);
    expect(events).toEqual(['play']);

    feed('loading');
    feed('playing');
    vi.advanceTimersByTime(1000);

    expect(el.currentTime).toBeCloseTo(1, 1);
    expect(events.filter(e => e === 'timeupdate')).toHaveLength(4);
  });

  it('does not restart the clock when playing is reported twice', async () => {
    const { el } = clip();
    await el.play();
    feed('playing');
    vi.advanceTimersByTime(3000);
    feed('playing');

    expect(el.currentTime).toBeCloseTo(3, 1);
  });

  it('pauses and rewinds when the clip finishes on the native side', async () => {
    const { el, events } = clip();
    await el.play();
    feed('playing');
    vi.advanceTimersByTime(500);

    feed('idle');
    const seen = events.length;
    vi.advanceTimersByTime(1000);

    expect(events.at(-1)).toBe('pause');
    expect(events).toHaveLength(seen);
    expect(el.currentTime).toBe(0);
    expect(backend.stop).not.toHaveBeenCalled();
  });

  it('stops the native player on pause', async () => {
    const { el, events } = clip();
    await el.play();
    feed('playing');

    el.pause();
    el.currentTime = 0;

    expect(backend.stop).toHaveBeenCalledOnce();
    expect(events.at(-1)).toBe('pause');
    expect(el.currentTime).toBe(0);
  });

  it('ignores a pause on a clip that is not playing', () => {
    const { el, events } = clip();

    el.pause();

    expect(backend.stop).not.toHaveBeenCalled();
    expect(events).toEqual([]);
  });

  it('hands over when a second clip starts', async () => {
    const first = clip();
    const second = clip('https://media.plaza.one/previews/other.mp3');
    await first.el.play();
    feed('playing');

    await second.el.play();
    feed('playing');
    vi.advanceTimersByTime(250);

    expect(first.events.at(-1)).toBe('pause');
    expect(first.el.currentTime).toBe(0);
    expect(second.events).toEqual(['play', 'timeupdate']);
  });

  it('rejects and resets when the native player refuses the clip', async () => {
    backend.play.mockRejectedValue('previews are only played from media.plaza.one');
    const { el, events } = clip();

    await expect(el.play()).rejects.toBe('previews are only played from media.plaza.one');

    expect(events).toEqual(['play', 'pause']);
    feed('playing');
    vi.advanceTimersByTime(1000);
    expect(events).toEqual(['play', 'pause']);
  });
});
