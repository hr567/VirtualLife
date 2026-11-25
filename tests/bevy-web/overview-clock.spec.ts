// Original VS loop draws the border before advancing its colour, but updates
// each marker before drawing it. Public map entry; only time is test-controlled.
import { test, expect, type Page } from '@playwright/test';
import { readFileSync } from 'node:fs';
import { control, diagnostic, freeze, importScenario, inspectState, open, ready } from './helpers';
import { png, type Pixels } from './images';

test.use({ viewport: { width: 640, height: 480 } });
const manifest = JSON.parse(readFileSync('assets/manifest.json', 'utf8'));
function rgb(image: Pixels, pixel: number): string {
  return [...image.rgba.subarray(pixel * 4, pixel * 4 + 3)].join(',');
}
async function step(page: Page, frameMs: number): Promise<void> {
  await ready(page);
  const before = (await inspectState(page)).presentation;
  await page.evaluate(frameMs => window.__virtualLifeBevy!.input!({ frameMs }), frameMs);
  await expect.poll(async () => {
    const after = (await inspectState(page)).presentation;
    return [after.time_ms, after.runtime.frame_number];
  }).toEqual([before.time_ms + frameMs, before.runtime.frame_number + 1]);
  await ready(page);
}

test('overview border colour follows the original draw order independently of marker frames', async ({ page }, info) => {
  const errors = await open(page); await freeze(page); await importScenario(page, 'map-seed-1');
  const domain = (await inspectState(page)).state;
  // 004083E9 installs HUD indices 222..254 before opening the overview.
  // Its m00 terrain bitmap has blue placeholders at these same indices.
  const object = manifest.objects.find((entry: Record<string, any>) =>
    entry.sha256 === manifest.resources['install/bmp/pm06a010.bmp'].sha256);
  const original = readFileSync(object.path), palette = 14 + original.readUInt32LE(14);
  const colours = [242, 243, 244].map(index => [original[palette + index * 4 + 2], original[palette + index * 4 + 1], original[palette + index * 4]].join(','));
  expect(new Set(colours).size).toBe(3);
  await control(page, '地图浏览'); await ready(page); await page.mouse.move(620, 450); await ready(page);
  await expect(page.locator('#game-canvas')).toHaveAttribute('data-renderer', 'canvas2d');
  const state = async () => {
    const runtime = (await inspectState(page)).presentation.runtime;
    return [runtime.overview_color, runtime.overview_frame];
  };
  expect(await state()).toEqual([0, 0]);
  const first = png(await page.locator('#game-canvas').screenshot({ path: info.outputPath('overview-first-frame.png') }));
  // The first submission arms the colour for the next iteration while
  // the marker still waits for its own 100 ms threshold.
  await step(page, 1);
  expect(await state()).toEqual([1, 0]);
  const second = png(await page.locator('#game-canvas').screenshot({ path: info.outputPath('overview-border-advanced-marker-zero.png') }));
  const border = Array.from({ length: first.width * first.height }, (_, i) => i)
    .filter(pixel => rgb(first, pixel) === colours[0] && rgb(second, pixel) === colours[1]);
  expect(border.length).toBeGreaterThan(100);
  await step(page, 99);
  expect(await state()).toEqual([1, 0]);
  await step(page, 1);
  expect(await state()).toEqual([1, 1]);
  const markerAdvanced = png(await page.locator('#game-canvas').screenshot({ path: info.outputPath('overview-marker-before-next-border.png') }));
  expect(border.filter(pixel => rgb(markerAdvanced, pixel) !== colours[1])).toEqual([]);
  await step(page, 1);
  expect(await state()).toEqual([2, 1]);
  const next = png(await page.locator('#game-canvas').screenshot());
  expect(border.filter(pixel => rgb(next, pixel) !== colours[2])).toEqual([]);
  expect((await inspectState(page)).state).toEqual(domain);
  await page.keyboard.down('Escape');
  try {
    await expect.poll(async () => (await diagnostic(page)).screen).toBe('Game');
  } finally {
    await page.keyboard.up('Escape');
  }
  await control(page, '地图浏览'); await ready(page); await page.mouse.move(620, 450); await ready(page);
  expect(await state()).toEqual([0, 0]);
  const reentered = png(await page.locator('#game-canvas').screenshot({ path: info.outputPath('overview-reentered-frame-zero.png') }));
  expect(border.filter(pixel => rgb(reentered, pixel) !== colours[0])).toEqual([]);
  expect(errors).toEqual([]);
});
