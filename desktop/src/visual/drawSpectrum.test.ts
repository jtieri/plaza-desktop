import { describe, expect, it } from 'vitest';
import { drawSpectrum, type SpectrumSurface } from '@desktop/visual/drawSpectrum.ts';

type Rect = [x: number, y: number, w: number, h: number];

function surface(): SpectrumSurface & { cleared: Rect[]; filled: Rect[] } {
  const cleared: Rect[] = [];
  const filled: Rect[] = [];
  return {
    cleared,
    filled,
    fillStyle: '',
    clearRect: (...rect: Rect) => cleared.push(rect),
    fillRect: (...rect: Rect) => filled.push(rect),
  };
}

describe('drawSpectrum', () => {
  it('scales bar heights to the canvas and stands them on the bottom edge', () => {
    const s = surface();

    drawSpectrum(s, 4, 100, [0, 255, 128, 1]);

    expect(s.cleared).toEqual([[0, 0, 4, 100]]);
    expect(s.filled).toEqual([
      [0, 100, 1, 0],
      [1, 0, 1, 100],
      [2, 49, 1, 51],
      [3, 99, 1, 1],
    ]);
    expect(s.fillStyle).toBe('rgba(255,255,255,0.6)');
  });

  it('covers the full width with no gaps or overlaps when bars are wider than a pixel', () => {
    const s = surface();

    drawSpectrum(s, 10, 10, [255, 255, 255]);

    let edge = 0;
    for (const [x, , w] of s.filled) {
      expect(x).toBe(edge);
      edge = x + w;
    }
    expect(edge).toBe(10);
  });

  it('keeps every bar at least a pixel wide when there are more bars than pixels', () => {
    const s = surface();

    drawSpectrum(s, 3, 10, Array.from({ length: 12 }, () => 255));

    expect(s.filled).toHaveLength(12);
    expect(s.filled.every(([, , w]) => w === 1)).toBe(true);
  });

  it('only clears when there is nothing to draw', () => {
    const s = surface();

    drawSpectrum(s, 50, 20, []);

    expect(s.cleared).toEqual([[0, 0, 50, 20]]);
    expect(s.filled).toEqual([]);
  });
});
