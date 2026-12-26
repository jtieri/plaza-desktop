import { ref, watch, type App } from 'vue';
import { getVersion } from '@tauri-apps/api/app';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { definePlatform } from '@app/platform/index.ts';
import { addRequestInterceptor } from '@app/api/index.ts';
import { authApi } from '@app/api/auth.api.ts';
import { useAuth } from '@app/composables/useAuth.ts';
import { useAppSettings } from '@app/composables/useAppSettings.ts';
import { useSleepTimer } from '@app/composables/useSleepTimer.ts';
import { useWindowDialogs } from '@app/composables/useWindowDialogs.ts';
import { useNowPlayingStatus } from '@app/composables/player/useNowPlayingStatus.ts';
import { usePlayerPlayback } from '@app/composables/player/usePlayerPlayback.ts';
import { useVolumeControl } from '@app/composables/player/useVolumeControl.ts';
import { PlayerState } from '@app/types';
import { i18n } from '@locales/_i18n.ts';
import WinPlayerVolume from '@web/components/WinPlayerVolume.vue';
import WinPlayerVisual from '@desktop/components/WinPlayerVisual.vue';
import { bridgeAdapter } from '@desktop/bridge/api.ts';
import {
  onAudioEvent,
  playPreview,
  playStream,
  setVolume,
  stopPreview,
  stopStream,
  type AudioEvent,
  type PlaybackState,
} from '@desktop/bridge/audio.ts';
import { installPreviewAudio } from '@desktop/bridge/previewAudio.ts';
import { clearSession, hasSession } from '@desktop/bridge/session.ts';

const APP_TITLE = 'Plaza Desktop';

const PLAYER_STATES: Record<PlaybackState, PlayerState> = {
  idle: PlayerState.IDLE,
  loading: PlayerState.LOADING,
  playing: PlayerState.PLAYING,
};

const hostVersion = ref('');
const isFullscreen = ref(false);

const { state } = usePlayerPlayback();
const { sleepTime } = useSleepTimer();
const { useHls, lowQuality } = useAppSettings();

async function toggleFullscreen(): Promise<void> {
  const window = getCurrentWindow();
  const next = !(await window.isFullscreen());
  await window.setFullscreen(next);
  isFullscreen.value = next;
}

/** Shows a native-side failure the way the UI shows its own */
function reportFailure(message: string): void {
  useWindowDialogs().showAlert(message, i18n.global.t('errors.error'));
}

function onLiveEvent(event: AudioEvent): void {
  state.value = PLAYER_STATES[event.state];
  if (event.state === 'idle') {
    sleepTime.value = 0;
  }
  if (event.error) {
    reportFailure(event.error);
  }
}

export default definePlatform({
  features: {
    visualizer: true,
    volume: true,
    hls: true,
    // Sessions are bearer tokens in the OS keyring and always persist
    rememberMe: false,
    orientationOnlyResize: false,
    windowResize: true,
  },
  hostVersion,
  audio: {
    play(): void {
      state.value = PlayerState.LOADING;
      sleepTime.value = 0;
      playStream(useHls.value ? 'hls' : 'mp3', lowQuality.value).catch((e: unknown) => {
        state.value = PlayerState.IDLE;
        reportFailure(String(e));
      });
    },
    stop(): void {
      state.value = PlayerState.IDLE;
      sleepTime.value = 0;
      stopStream().catch(() => {});
    },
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
  install(app: App): void {
    app.component('WinPlayerVolume', WinPlayerVolume);
    app.component('WinPlayerVisual', WinPlayerVisual);

    addRequestInterceptor(config => {
      config.adapter = bridgeAdapter;
      // Cookies play no part here, and asking for them only invites CORS failures
      config.withCredentials = false;
      return config;
    });

    const onPreviewState = installPreviewAudio({ play: playPreview, stop: stopPreview });
    onAudioEvent(event => {
      if (event.channel === 'live') {
        onLiveEvent(event);
      } else {
        onPreviewState(event.state);
      }
    }).catch(() => {});

    const { effectiveVolume } = useVolumeControl();
    watch(
      effectiveVolume,
      volume => {
        setVolume(volume / 100).catch(() => {});
      },
      { immediate: true },
    );

    // The website puts the current song in the tab title while it plays
    const { song } = useNowPlayingStatus();
    watch(
      [state, () => song.id],
      () => {
        const title =
          state.value === PlayerState.PLAYING && song.id
            ? `${song.artist} - ${song.title}`
            : APP_TITLE;
        getCurrentWindow()
          .setTitle(title)
          .catch(() => {});
      },
      { immediate: true },
    );

    getVersion()
      .then(version => {
        hostVersion.value = version;
      })
      .catch(() => {});
  },
});
