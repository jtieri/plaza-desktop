import { beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import { externalTarget, installExternalLinks } from '@desktop/bridge/links.ts';

const open = vi.fn<(url: string) => Promise<void>>();

function link(href: string, inner = 'text'): HTMLAnchorElement {
  const a = document.createElement('a');
  a.setAttribute('href', href);
  a.innerHTML = inner;
  document.body.appendChild(a);
  return a;
}

/** Dispatches a click and reports whether something claimed it */
function click(el: Element, type = 'click'): boolean {
  const event = new MouseEvent(type, { bubbles: true, cancelable: true });
  el.dispatchEvent(event);
  return event.defaultPrevented;
}

beforeAll(() => {
  installExternalLinks(open);
});

beforeEach(() => {
  document.body.innerHTML = '';
  open.mockReset().mockResolvedValue();
});

describe('externalTarget', () => {
  const origin = 'tauri://localhost';

  it('recognises web and mail links', () => {
    expect(externalTarget(link('https://plaza.one/lastfm'), origin)).toBe(
      'https://plaza.one/lastfm',
    );
    expect(externalTarget(link('http://radio.plaza.one/mp3'), origin)).toBe(
      'http://radio.plaza.one/mp3',
    );
    expect(externalTarget(link('mailto:mail@plaza.one'), origin)).toBe('mailto:mail@plaza.one');
  });

  it('leaves the app’s own pages alone', () => {
    expect(externalTarget(link('http://tauri.localhost/terms'), 'http://tauri.localhost')).toBeNull();
  });

  it('ignores schemes the system should not be asked to open', () => {
    for (const href of ['javascript:void(0)', 'file:///etc/passwd', 'data:text/html,hi', 'blob:x']) {
      expect(externalTarget(link(href), origin)).toBeNull();
    }
  });
});

describe('external link handling', () => {
  it('opens an outside link with the system and keeps the webview where it is', () => {
    const a = link('https://www.patreon.com/nightwaveplaza');

    expect(click(a)).toBe(true);
    expect(open).toHaveBeenCalledExactlyOnceWith('https://www.patreon.com/nightwaveplaza');
  });

  it('handles a click that lands on something inside the link', () => {
    const a = link('https://discord.gg/nightwaveplaza', '<img alt=""><span>Discord</span>');

    expect(click(a.querySelector('span')!)).toBe(true);
    expect(open).toHaveBeenCalledWith('https://discord.gg/nightwaveplaza');
  });

  it('treats a middle click the same way', () => {
    expect(click(link('https://plaza.one/privacy'), 'auxclick')).toBe(true);
    expect(open).toHaveBeenCalledOnce();
  });

  it('ignores clicks that are not on a link', () => {
    const button = document.createElement('button');
    document.body.appendChild(button);
    const bare = document.createElement('a');
    document.body.appendChild(bare);

    expect(click(button)).toBe(false);
    expect(click(bare)).toBe(false);
    expect(open).not.toHaveBeenCalled();
  });

  it('leaves a click alone when something else already handled it', () => {
    const a = link('https://plaza.one/');
    a.addEventListener('click', e => e.preventDefault());

    click(a);

    expect(open).not.toHaveBeenCalled();
  });

  it('survives the system refusing to open the link', async () => {
    open.mockRejectedValue('could not open the link');

    expect(click(link('https://plaza.one/'))).toBe(true);
    await Promise.resolve();
  });
});
