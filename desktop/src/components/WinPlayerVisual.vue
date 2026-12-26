<template>
  <canvas ref="canvas" class="player-visual" />
</template>

<script setup lang="ts">
  // The desktop counterpart of the web target's visualizer. There the bars come from a
  // Web Audio analyser on the audio element; here the analysis runs natively and only
  // the bar heights arrive, to be drawn the same way
  import { onMounted, onUnmounted, ref, watch } from 'vue';
  import type { UnlistenFn } from '@tauri-apps/api/event';
  import { useAppSettings } from '@app/composables/useAppSettings.ts';
  import { usePlayerPlayback } from '@app/composables/player/usePlayerPlayback.ts';
  import { PlayerState } from '@app/types';
  import { onSpectrum, setSpectrumEnabled } from '@desktop/bridge/audio.ts';
  import { drawSpectrum } from '@desktop/visual/drawSpectrum.ts';

  const { visualizer } = useAppSettings();
  const { state } = usePlayerPlayback();
  const canvas = ref<HTMLCanvasElement | null>(null);

  let unlisten: UnlistenFn | null = null;
  let unmounted = false;

  function draw(bars: number[]): void {
    const el = canvas.value;
    const context = el?.getContext('2d');
    if (!el || !context || document.hidden || el.clientWidth === 0 || el.clientHeight === 0) {
      return;
    }
    // Keep the backing store matched to the layout size, or the bars blur
    if (el.width !== el.clientWidth || el.height !== el.clientHeight) {
      el.width = el.clientWidth;
      el.height = el.clientHeight;
    }
    drawSpectrum(context, el.width, el.height, bars);
  }

  function setActive(active: boolean): void {
    setSpectrumEnabled(active).catch(() => {});
    if (!active) {
      draw([]);
    }
  }

  onMounted(() => {
    onSpectrum(draw)
      .then(stop => {
        if (unmounted) {
          stop();
        } else {
          unlisten = stop;
        }
      })
      .catch(() => {});

    // Frames keep coming briefly after a stop so the bars can fall away, which is
    // the native side's doing; here it is just on while playing and wanted
    watch(
      [visualizer, state],
      () => setActive(visualizer.value && state.value === PlayerState.PLAYING),
      { immediate: true },
    );
  });

  onUnmounted(() => {
    unmounted = true;
    unlisten?.();
    setSpectrumEnabled(false).catch(() => {});
  });
</script>
