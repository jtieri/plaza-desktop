import type { PlaybackState } from '@desktop/bridge/audio.ts';

/** The native preview player, as much of it as the shim needs */
export interface PreviewBackend {
  play(url: string): Promise<void>;
  stop(): Promise<void>;
}

const TICK_MS = 250;

function isPreviewClip(el: HTMLMediaElement): boolean {
  if (!(el instanceof HTMLAudioElement)) {
    return false;
  }
  try {
    const url = new URL(el.src);
    return url.hostname === 'media.plaza.one' && url.pathname.startsWith('/previews/');
  } catch {
    return false;
  }
}

/**
 * Makes `<audio>` elements that point at a song preview play through the native
 * audio engine instead of the webview.
 *
 * The song window in the shared UI drives a plain `<audio>` element: `play()`,
 * `pause()`, `currentTime`, and the `play`, `pause` and `timeupdate` events. That is
 * the whole surface reproduced here. Anything that is not a preview clip is left
 * to the webview.
 *
 * Returns the function to feed preview channel state changes into
 */
export function installPreviewAudio(backend: PreviewBackend): (state: PlaybackState) => void {
  const proto = HTMLMediaElement.prototype;
  const nativePlay = proto.play;
  const nativePause = proto.pause;

  let active: HTMLAudioElement | null = null;
  // When audio started coming out, or null while still loading
  let startedAt: number | null = null;
  let ticker: number | null = null;

  function elapsed(): number {
    return startedAt === null ? 0 : (performance.now() - startedAt) / 1000;
  }

  function stopClock(): void {
    startedAt = null;
    if (ticker !== null) {
      window.clearInterval(ticker);
      ticker = null;
    }
  }

  function release(el: HTMLAudioElement): void {
    if (active !== el) {
      return;
    }
    active = null;
    stopClock();
    el.dispatchEvent(new Event('pause'));
  }

  function adopt(el: HTMLAudioElement): void {
    if (Object.getOwnPropertyDescriptor(el, 'currentTime')) {
      return;
    }
    // Shadows the prototype accessor on this element only
    Object.defineProperty(el, 'currentTime', {
      configurable: true,
      get: () => (active === el ? elapsed() : 0),
      // The UI only ever rewinds to zero, and a stopped preview is already there
      set: () => {},
    });
  }

  proto.play = function play(this: HTMLMediaElement): Promise<void> {
    if (!isPreviewClip(this)) {
      return nativePlay.call(this);
    }
    const el = this as HTMLAudioElement;

    if (active && active !== el) {
      release(active);
    }
    adopt(el);
    active = el;
    stopClock();
    el.dispatchEvent(new Event('play'));

    return backend.play(el.src).catch((e: unknown) => {
      release(el);
      throw e;
    });
  };

  proto.pause = function pause(this: HTMLMediaElement): void {
    if (!isPreviewClip(this)) {
      nativePause.call(this);
      return;
    }
    if (active === this) {
      release(active);
      backend.stop().catch(() => {});
    }
  };

  return (state: PlaybackState): void => {
    const el = active;
    if (!el) {
      return;
    }

    if (state === 'playing') {
      if (startedAt === null) {
        startedAt = performance.now();
        ticker = window.setInterval(() => el.dispatchEvent(new Event('timeupdate')), TICK_MS);
      }
    } else if (state === 'idle') {
      // Finished or failed on the native side
      release(el);
    }
  };
}
