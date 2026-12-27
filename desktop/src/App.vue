<template>
  <div
    class="app-desktop"
    :data-theme="themeName"
    :style="desktopBackgroundStyle"
    @pointerdown.self="clearActiveWindow"
  >
    <win-window
      v-for="window in openedWindows"
      :id="window.id"
      :key="window.id"
      :component="window.component"
    />
    <win-taskbar />
  </div>
</template>

<script setup lang="ts">
  // The web target's root view, minus the router: a desktop app has one screen, and the
  // routes upstream defines (/register, /reset, /donate) only exist to be linked to.
  import { onMounted } from 'vue';
  import { useWindows } from '@app/composables/useWindows.ts';
  import { useWindowKeyboard } from '@app/composables/useWindowKeyboard.ts';
  import { useAppSettings } from '@app/composables/useAppSettings.ts';
  import { useBackgrounds } from '@app/composables/useBackgrounds.ts';
  import { usePlayerStartup } from '@app/composables/usePlayerStartup.ts';
  import { initAppSocket } from '@app/services/initAppSocket.ts';

  const { openedWindows, clearActiveWindow } = useWindows();
  useWindowKeyboard();
  const { themeName } = useAppSettings();
  const { desktopBackgroundStyle, initBackground } = useBackgrounds();

  initAppSocket();
  usePlayerStartup();

  onMounted(() => {
    void initBackground();
  });
</script>
