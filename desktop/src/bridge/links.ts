import { invoke } from '@tauri-apps/api/core';

const EXTERNAL_PROTOCOLS = ['https:', 'http:', 'mailto:'];

/** Opens a web or mail link with the system's handler for it */
export function openExternal(url: string): Promise<void> {
  return invoke('open_external', { url });
}

/** The link's address if it leads out of the app, otherwise null */
export function externalTarget(anchor: HTMLAnchorElement, appOrigin: string): string | null {
  let url: URL;
  try {
    url = new URL(anchor.href);
  } catch {
    return null;
  }
  if (!EXTERNAL_PROTOCOLS.includes(url.protocol) || url.origin === appOrigin) {
    return null;
  }
  return url.href;
}

/**
 * Sends clicks on outside links to the system's browser instead of the webview.
 *
 * The shared UI uses ordinary `<a target="_blank">` links. In a browser they open a
 * tab; here there are no tabs, and the webview must not leave the bundled UI.
 * One listener on the document covers every link, including ones rendered later
 */
export function installExternalLinks(open: (url: string) => Promise<void> = openExternal): void {
  // The app is served from one origin for as long as it runs
  const appOrigin = window.location.origin;

  const onClick = (event: MouseEvent): void => {
    if (event.defaultPrevented || !(event.target instanceof Element)) {
      return;
    }
    const anchor = event.target.closest('a[href]');
    if (!(anchor instanceof HTMLAnchorElement)) {
      return;
    }
    const target = externalTarget(anchor, appOrigin);
    if (target === null) {
      return;
    }
    event.preventDefault();
    open(target).catch(() => {});
  };

  document.addEventListener('click', onClick);
  // Middle click, which would otherwise ask for a new window
  document.addEventListener('auxclick', onClick);
}
