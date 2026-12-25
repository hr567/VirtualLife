// Decode original score BMPs directly; no product sprites or generated pixels.
import { expect } from '@playwright/test';
import { createHash } from 'node:crypto';
import { readFileSync } from '../support/resources';
import type { Pixels } from './images';

export const pins: Record<string, string> = {};
function bytes(path: string): Buffer {
  const data = readFileSync(path); pins[path] = createHash('sha256').update(data).digest('hex'); return data;
}
const manifest = JSON.parse(bytes('assets/manifest.json').toString('utf8'));
const hashes = [
  '5236b7a9028027e6461a8c0bdb671c2fdbfaba658c7c34fc8f3e5ab467147079',
  'a6b8dc08dca9ac288628dbe958e7a8ab5bb877b689949f150fec8bf71a38c954',
  '8822802cab053ab09b2b962a8e0c3023fe5af989d66f87f7a5a1348f2d40806c',
];
const scores = hashes.map((hash, kind) => {
  const resource = manifest.resources[`install/hammer/score0${kind + 1}.bmp`];
  expect(resource.sha256).toBe(hash);
  const object = manifest.objects.find((o: { sha256: string }) => o.sha256 === hash), data = bytes(object.path);
  expect(pins[object.path]).toBe(hash);
  expect([data.readInt32LE(18), data.readInt32LE(22), data.readUInt16LE(28), data.readUInt32LE(30)]).toEqual([43, 50, 8, 0]);
  const offset = data.readUInt32LE(10), palette = 14 + data.readUInt32LE(14), stride = 44;
  const index = (x: number, y: number): number => data[offset + (49 - y) * stride + x]!;
  const rgb = (color: number): number[] => [data[palette + color * 4 + 2]!, data[palette + color * 4 + 1]!, data[palette + color * 4]!];
  return { index, rgb };
});

export function compare(actual: Pixels, target: { x: number; y: number; kind: number }, row: 0 | 1): { points: number; mismatches: number; wrongRowMismatches: number } {
  expect([actual.width, actual.height]).toEqual([640, 480]);
  const source = scores[target.kind]!; let points = 0, mismatches = 0, wrongRowMismatches = 0;
  for (let y = 0; y < 25; y++) for (let x = 0; x < 43; x++) {
    const a = source.index(x, row * 25 + y), b = source.index(x, (1 - row) * 25 + y);
    if (a === 1 || b === 1) continue;
    const expected = source.rgb(a), wrong = source.rgb(b); if (expected.every((v, c) => v === wrong[c])) continue;
    points++; const at = ((target.y - 20 + y) * 640 + target.x + 35 + x) * 4;
    if (expected.some((v, c) => actual.rgba[at + c] !== v)) mismatches++;
    if (wrong.some((v, c) => actual.rgba[at + c] !== v)) wrongRowMismatches++;
  }
  expect(points).toBe([311, 377, 280][target.kind]);
  return { points, mismatches, wrongRowMismatches };
}
export function unchanged(): void {
  for (const [path, hash] of Object.entries(pins)) expect(createHash('sha256').update(readFileSync(path)).digest('hex')).toBe(hash);
}
