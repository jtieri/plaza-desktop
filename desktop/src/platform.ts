import { ref } from 'vue';
import { getVersion } from '@tauri-apps/api/app';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { definePlatform } from '@app/platform/index.ts';

const hostVersion = ref('');
const isFullscreen = ref(false);

async function toggleFullscreen(): Promise<void> {
  const window = getCurrentWindow();
  const next = !(await window.isFullscreen());
  await window.setFullscreen(next);
  isFullscreen.value = next;
}

export default definePlatform({
  features: {
    visualizer: false,
    volume: false,
    hls: true,
    rememberMe: false,
    orientationOnlyResize: false,
    windowResize: true,
  },
  hostVersion,
  // Playback moves to the Rust side; until it does, the buttons are inert
  audio: {
    play(): void {},
    stop(): void {},
  },
  auth: {
    login: () => Promise.reject(new Error('Signing in is not available yet')),
    restoreSession: () => Promise.resolve(),
    clearSession(): void {},
  },
  fullscreen: {
    supported: true,
    isFullscreen,
    toggle(): void {
      void toggleFullscreen();
    },
  },
  install(): void {
    getVersion()
      .then(version => {
        hostVersion.value = version;
      })
      .catch(() => {});
  },
});
