import { ref } from 'vue';
import { getVersion } from '@tauri-apps/api/app';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { definePlatform } from '@app/platform/index.ts';
import { addRequestInterceptor } from '@app/api/index.ts';
import { authApi } from '@app/api/auth.api.ts';
import { useAuth } from '@app/composables/useAuth.ts';
import { bridgeAdapter } from '@desktop/bridge/api.ts';
import { clearSession, hasSession } from '@desktop/bridge/session.ts';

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
    // Sessions are bearer tokens in the OS keyring and always persist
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
    // The native bridge keeps the issued token and returns the response without it
    login: form => authApi.token(form),
    async restoreSession(): Promise<void> {
      try {
        if (await hasSession()) {
          await useAuth().fetchUser();
        }
      } catch {
        // Stay signed out
      }
    },
    clearSession(): void {
      clearSession().catch(() => {});
    },
  },
  fullscreen: {
    supported: true,
    isFullscreen,
    toggle(): void {
      void toggleFullscreen();
    },
  },
  install(): void {
    addRequestInterceptor(config => {
      config.adapter = bridgeAdapter;
      // Cookies play no part here, and asking for them only invites CORS failures
      config.withCredentials = false;
      return config;
    });

    getVersion()
      .then(version => {
        hostVersion.value = version;
      })
      .catch(() => {});
  },
});
