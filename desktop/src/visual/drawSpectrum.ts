const BAR_COLOR = 'rgba(255,255,255,0.6)';

/** The slice of a 2D canvas context the drawing needs */
export type SpectrumSurface = Pick<CanvasRenderingContext2D, 'clearRect' | 'fillRect' | 'fillStyle'>;

/**
 * Draws one frame of the spectrum as bars rising from the bottom edge.
 * Same geometry as the website's visualizer: bars share the width evenly, each at
 * least a pixel wide, with heights scaled from 0-255 to the canvas height
 */
export function drawSpectrum(
  surface: SpectrumSurface,
  width: number,
  height: number,
  bars: readonly number[],
): void {
  surface.clearRect(0, 0, width, height);
  if (bars.length === 0) {
    return;
  }

  const step = width / bars.length;
  surface.fillStyle = BAR_COLOR;
  for (let i = 0; i < bars.length; i++) {
    const barHeight = Math.ceil((height * (bars[i] ?? 0)) / 255);
    const x = Math.floor(i * step);
    const barWidth = Math.max(1, Math.floor((i + 1) * step) - x);
    surface.fillRect(x, height - barHeight, barWidth, barHeight);
  }
}
