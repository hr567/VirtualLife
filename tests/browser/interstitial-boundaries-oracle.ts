// AUDIT36 independent original-index witnesses. The decoder is read-only;
// expected pixels never come from SceneSprites, product steps or renderer code.
import { expect } from '@playwright/test';
import { readFileSync } from 'node:fs';
import { indexed, sha, sourcePins } from './payroll-visual-oracle';
import type { Pixels } from './images';

export { sha, difference, countMask, sourcePins, unchangedInputs } from './payroll-visual-oracle';
export type Json = Record<string, any>;
function source(name: string, hash: string): Json {
  const bytes = readFileSync(name); expect(sha(bytes), name).toBe(hash);
  sourcePins[name] = { bytes: bytes.length, sha256: hash };
  return JSON.parse(bytes.toString('utf8'));
}
export const bundle = source('tests/fixtures/interstitial-boundary-entrypoints.json',
  '247d1cdc24903e19ba897245e5c9e7d28d78be883f9347d8cddd216dc3af8e99');
const gdi = source('tests/fixtures/original-map-gdi.json',
  '603952137efc9a04fb457bd9f1ebea4270cf80816546adba5eff168de55bd50c');
// Both frozen entrypoints are the same adult female profession4 map context.
// The original captured ready palette is fixed independently of live inspect.
expect(gdi.maps.social.ready[41]).toEqual({ palette: 771, observation: 772, indexMap: 0 });
const palette = Uint8Array.from(gdi.palettes[771].rgba as number[]);
expect(palette.length).toBe(1024);
expect(sha(palette)).toBe('dc21edce594eba810d3ef490f0af44bc76b9c6791eb4c7d89874cbda218e5782');
export const paletteEvidence = { map: 'social', character: 41, palette: 771, observation: 772,
  rgbaSha256: sha(palette), scope: 'Current source indices under independently retained original shared ready palette; no missing BMP GDI conversion is inferred.' };
export const PANEL = 'install/bmp/pm0e11.bmp', EFFECT = 'install/ani/pm0ka03.flc';
export const ZHAN = 'cd/data/spirit/zhan.flc';
export interface Witness { pixels: Pixels; mask: Uint8Array; resource: string; frame: number; count: number; maskSha256: string }
const rgbEqual = (a: number, b: number): boolean => [0, 1, 2].every(channel => palette[a * 4 + channel] === palette[b * 4 + channel]);
function witness(resource: string, frame: number, x: number, y: number,
  accept: (sourceX: number, sourceY: number, index: number) => boolean): Witness {
  const image = indexed(resource, frame), mask = new Uint8Array(640 * 480), rgba = new Uint8Array(640 * 480 * 4);
  for (let sy = 0; sy < image.height; sy++) for (let sx = 0; sx < image.width; sx++) {
    const tx = x + sx, ty = y + sy, index = image.indices[sy * image.width + sx]!;
    if (tx < 0 || tx >= 640 || ty < 0 || ty >= 480 || index === 1 || !accept(sx, sy, index)) continue;
    mask[ty * 640 + tx] = 1; rgba.set(palette.subarray(index * 4, index * 4 + 4), (ty * 640 + tx) * 4);
  }
  const count = mask.reduce((sum, value) => sum + value, 0); expect(count).toBeGreaterThan(0);
  return { pixels: { width: 640, height: 480, rgba }, mask, resource, frame, count, maskSha256: sha(mask) };
}
export function bottomRows(): Witness {
  const result = witness(PANEL, 0, 155, 15, (_x, y) => y >= 448);
  expect(result.count).toBe(330);
  expect(result.maskSha256).toBe('2919e622cdb23addb8f2f8a4c0daafddbe8aa4c38afe4954d9a98f092e89e706');
  return result;
}
export function effectBoundary(): { panel: Witness; effect: Witness } {
  const panel = indexed(PANEL), effect = indexed(EFFECT, 0);
  expect([panel.width, panel.height, effect.width, effect.height]).toEqual([330, 450, 208, 210]);
  // Numeric native key1 applies even though effect0's first pixel is index242.
  const inWitness = (x: number, y: number, index: number): boolean => {
    const tx = x + 300, ty = y + 245;
    if (tx >= 485 || ty >= 465 || tx >= 297 && tx < 417 && ty >= 256 && ty < 272) return false;
    const behind = panel.indices[(ty - 15) * panel.width + tx - 155]!;
    return behind !== 1 && !rgbEqual(index, behind);
  };
  const expectedEffect = witness(EFFECT, 0, 300, 245, inWitness);
  expect(expectedEffect.count).toBe(17250);
  expect(expectedEffect.maskSha256).toBe('1c1b2764a6331a5cc6c36624a2ed1d0673d53ce9da9efa57f43218f04a2deac4');
  const expectedPanel = witness(PANEL, 0, 155, 15, (x, y) => expectedEffect.mask[(y + 15) * 640 + x + 155] === 1);
  expect(expectedPanel.maskSha256).toBe(expectedEffect.maskSha256);
  return { panel: expectedPanel, effect: expectedEffect };
}
export function zhan(frame: 0 | 9): Witness {
  const result = witness(ZHAN, frame, 121, 408, () => true);
  expect(result.count).toBe(frame === 0 ? 119 : 23927);
  if (frame === 0) expect(result.maskSha256).toBe('0a37a84cb3e634cf94bece55746402a9072818d837f51c9f50828dc10a262715');
  return result;
}
export function envelope(frame: 0 | 1 | 10): Witness {
  return witness('install/ani/letter.flc', frame, 5, 405, () => true);
}
export function missionButton(frame: 0 | 2): Witness {
  // 00410030(0, 1) retains the release record. The BMP stacks three 36x24
  // frames vertically, so place the final strip at the HUD origin (7,449).
  const top = frame * 24;
  return witness('install/bmp/pm06a13.bmp', frame, 7, 449 - top, (_x, y) => y >= top && y < top + 24);
}
export function levelCursor(frame: 0 | 1): Witness {
  const top = frame * 24;
  return witness('install/bmp/mouse00.bmp', frame, 320, 240 - top, (_x, y) => y >= top && y < top + 24);
}
export function rectangle(x: number, y: number, width: number, height: number): Uint8Array {
  const mask = new Uint8Array(640 * 480);
  for (let row = y; row < y + height; row++) for (let col = x; col < x + width; col++) mask[row * 640 + col] = 1;
  return mask;
}
export function retainedScreen(): Uint8Array {
  const mask = rectangle(0, 0, 640, 480);
  // The input wait restores a cursor parked at (639,479); its independent
  // hotspot is the only excluded pixel. No panel/effect pixels are excluded.
  mask[479 * 640 + 639] = 0;
  return mask;
}
