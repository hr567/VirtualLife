// Existing validated legacy captures: the male fixture is a controlled battle,
// while the female activity fixture comes from a public-command route. Neither
// is edited here. Pixels use original BMPs and independent GDI observations.
import { test, expect, type Page } from '@playwright/test';
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { diagnostic, freeze, importScenario, inspectState, open, ready } from './helpers';
import type { Pixels } from './images';

test.use({ viewport: { width: 640, height: 480 } });

interface ImageObservation {
  sourceSha256: string; width: number; height: number;
  indexMap: [number, number][]; directSharedDifferencePixels: number;
}
interface OriginalObservation {
  sourceSha256: string;
  palette: { resource: string; sourceSha256: string; rgba: number[] };
  selection: { doors: string[]; enemies: string[]; players: string[][] };
  images: Record<string, ImageObservation>;
}
const originalBytes = readFileSync('tests/fixtures/original-battle-versus-gdi.json');
const original = JSON.parse(originalBytes.toString('utf8')) as OriginalObservation;
const manifest = JSON.parse(readFileSync('assets/manifest.json', 'utf8'));
const objects = new Map<string, { path: string }>(manifest.objects.map((row: { sha256: string; path: string }) => [row.sha256, row]));
const sha256 = (bytes: Uint8Array): string => createHash('sha256').update(bytes).digest('hex');

function source(resource: string): { bytes: Buffer; width: number; height: number; indices: Uint8Array } {
  const expected = original.images[resource]!;
  const hash = manifest.resources[resource].sha256;
  const bytes = readFileSync(objects.get(hash)!.path);
  expect(sha256(bytes)).toBe(hash);
  expect(hash).toBe(expected.sourceSha256);
  expect(bytes.toString('ascii', 0, 2)).toBe('BM');
  expect(bytes.readUInt16LE(28)).toBe(8);
  expect(bytes.readUInt32LE(30)).toBe(0);
  const width = bytes.readInt32LE(18), signedHeight = bytes.readInt32LE(22), height = Math.abs(signedHeight);
  expect({ width, height }).toEqual({ width: expected.width, height: expected.height });
  const start = bytes.readUInt32LE(10), stride = Math.ceil(width / 4) * 4;
  const indices = new Uint8Array(width * height);
  for (let y = 0; y < height; y++) {
    indices.set(bytes.subarray(start + (signedHeight > 0 ? height - 1 - y : y) * stride,
      start + (signedHeight > 0 ? height - 1 - y : y) * stride + width), y * width);
  }
  return { bytes, width, height, indices };
}

function blitOriginal(target: Pixels, resource: string, x: number, y: number): void {
  const image = source(resource), mapping = new Map(original.images[resource]!.indexMap);
  for (const index of new Set(image.indices)) expect(mapping.has(index), `Observed source index ${index}: ${resource}`).toBe(true);
  for (let row = 0; row < image.height; row++) for (let col = 0; col < image.width; col++) {
    const tx = x + col, ty = y + row;
    if (tx < 0 || tx >= target.width || ty < 0 || ty >= target.height) continue;
    const index = mapping.get(image.indices[row * image.width + col]!);
    if (index === 1) continue;
    target.rgba.set(original.palette.rgba.slice(index! * 4, index! * 4 + 4), (ty * target.width + tx) * 4);
  }
}

async function versus(page: Page): Promise<any> {
  const pending = (await diagnostic(page)).snapshot.pending as any;
  expect(pending).toMatchObject({ kind: 'battle', game: 'ordinary' });
  return pending.state;
}
async function step(page: Page): Promise<void> {
  const before = await versus(page);
  await page.evaluate(() => window.__virtualLifeBevy!.input!({ frameMs: 1 }));
  await expect.poll(async () => (await versus(page)).clockMs).toBe(before.clockMs + 1);
  await ready(page);
}

for (const [name, scenario, sex] of [
  ['male', 'battle', 0], ['female', 'activity-battle-ordinary-opening', 1],
] as const) test(`ordinary battle ${name} versus portraits use the original constructed GDI indices`, async ({ page }, info) => {
  const errors = await open(page);
  await freeze(page);
  await importScenario(page, scenario);
  const renderer = 'canvas2d';

  await expect(page.locator('#game-canvas')).toHaveAttribute('data-renderer', renderer!);
  await page.locator('#game-canvas').evaluate(canvas => {
    const draw = CanvasRenderingContext2D.prototype.drawImage;
    const surfaces: ImageData[] = [];
    Object.defineProperty(canvas, 'versusSurfaces', { value: surfaces });
    CanvasRenderingContext2D.prototype.drawImage = function (
      this: CanvasRenderingContext2D, source: CanvasImageSource, ...rect: number[]
    ) {
      Reflect.apply(draw, this, [source, ...rect]);
      if (this.canvas === canvas && source instanceof HTMLCanvasElement
          && source.width === 640 && source.height === 480) {
        surfaces.push(this.getImageData(0, 0, 640, 480));
        if (surfaces.length > 3) surfaces.shift();
      }
    } as CanvasRenderingContext2D['drawImage'];
  });
  for (let frame = 0; frame < 27; frame++) {
    const state = await versus(page);
    if (state.openingLeftX === 0 && state.openingRightX === 228) break;
    expect(state.showOpening).toBe(true);
    await step(page);
  }
  const state = await versus(page);
  expect(state).toMatchObject({ showOpening: true, openingLeftX: 0, openingRightX: 228, input: { sex, stage: 2, career: -1 }, enemy: 0 });
  const before = await inspectState(page);
  const submitted = await page.locator('#game-canvas').evaluate(canvas => {
    const surfaces = (canvas as HTMLCanvasElement & { versusSurfaces: ImageData[] }).versusSurfaces;
    const [versus, clear, next] = surfaces;
    if (!versus || !clear || !next) throw new Error('The versus handoff must submit three surfaces.');
    const isBlack = (image: ImageData) => image.data.every((value, index) => value === (index % 4 === 3 ? 255 : 0));
    let bytes = '';
    for (let i = 0; i < versus.data.length; i += 8192) bytes += String.fromCharCode(...versus.data.subarray(i, i + 8192));
    return { rgba: btoa(bytes), clear: isBlack(clear), next: !isBlack(next) };
  });
  expect(submitted).toMatchObject({ clear: true, next: true });
  const actual: Pixels = { width: 640, height: 480, rgba: Buffer.from(submitted.rgba, 'base64') };
  expect({ width: actual.width, height: actual.height }).toEqual({ width: 640, height: 480 });
  const expected: Pixels = { width: 640, height: 480, rgba: new Uint8Array(640 * 480 * 4) };
  for (let i = 0; i < 640 * 480; i++) expected.rgba.set(original.palette.rgba.slice(0, 4), i * 4);
  blitOriginal(expected, original.selection.doors[0]!, 0, 0);
  blitOriginal(expected, original.selection.doors[1]!, 228, 0);
  const portraits = [
    { side: 'enemy', resource: original.selection.enemies[state.enemy]!, x: 23, y: 24 },
    { side: 'player', resource: original.selection.players[sex]![26]!, x: 523, y: 347 },
  ];
  for (const portrait of portraits) blitOriginal(expected, portrait.resource, portrait.x, portrait.y);
  const results = portraits.map(portrait => {
    const image = source(portrait.resource), mapping = new Map(original.images[portrait.resource]!.indexMap);
    let differences = 0, opaquePixels = 0, changedIndexPixels = 0;
    let firstDifference: unknown;
    for (let y = 0; y < image.height; y++) for (let x = 0; x < image.width; x++) {
      const sourceIndex = image.indices[y * image.width + x]!, index = mapping.get(sourceIndex)!;
      if (index !== 1) opaquePixels++;
      if (index !== sourceIndex) changedIndexPixels++;
      const at = ((portrait.y + y) * 640 + portrait.x + x) * 4;
      if ([0, 1, 2, 3].some(channel => actual.rgba[at + channel] !== expected.rgba[at + channel])) {
        differences++;
        firstDifference ??= { x, y, sourceIndex, index, expected: Array.from(expected.rgba.slice(at, at + 4)), actual: Array.from(actual.rgba.slice(at, at + 4)) };
      }
    }
    return { ...portrait, pixels: image.width * image.height, opaquePixels, changedIndexPixels, differences, firstDifference,
      oldDirectSharedDifferences: original.images[portrait.resource]!.directSharedDifferencePixels };
  });
  await info.attach('versus-original-gdi-pixels', { body: JSON.stringify({ renderer, scenario,
    scenarioOrigin: sex === 0 ? 'controlled saved battle' : 'public-command activity capture',
    originalFixtureSha256: sha256(originalBytes), method: 'independent source BMP indices + observed GDI destination indices + observed VS palette; full portrait rectangles including keyed background',
    results }), contentType: 'application/json' });
  for (const result of results) {
    expect(result.opaquePixels).toBeGreaterThan(5000);
    expect(result.oldDirectSharedDifferences).toBeGreaterThan(1000);
    expect.soft(result.differences, `${name}/${result.side}: all portrait pixels must match original GDI`).toBe(0);
  }
  expect((await inspectState(page)).state).toEqual(before.state);
  expect((await diagnostic(page)).controls.some(control => control.enabled && control.id.startsWith('battle-'))).toBe(true);
  // The next public battle tick keeps the combat palette and controls.
  await step(page);
  expect((await versus(page)).showOpening).toBe(false);
  expect((await diagnostic(page)).controls.some(control => control.enabled && control.id.startsWith('battle-'))).toBe(true);
  expect(errors).toEqual([]);
});
