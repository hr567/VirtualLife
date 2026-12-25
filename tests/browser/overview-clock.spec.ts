// Public map entry with deterministic time to exercise the marker animation.
import { test, expect, type Page } from './reference';
import { readFileSync } from '../support/resources';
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

test('overview keeps a visible fixed border while markers advance and reset', async ({ page }, info) => {
  const errors = await open(page); await freeze(page); await importScenario(page, 'map-seed-1');
  const domain = (await inspectState(page)).state;
  const object = manifest.objects.find((entry: Record<string, any>) =>
    entry.sha256 === manifest.resources['install/bmp/pm06a010.bmp'].sha256);
  const original = readFileSync(object.path), palette = 14 + original.readUInt32LE(14);
  await control(page, '地图浏览'); await ready(page); await page.mouse.move(620, 450); await ready(page);
  await expect(page.locator('#game-canvas')).toHaveAttribute('data-renderer', 'webgpu');
  const markerFrame = async () => (await inspectState(page)).presentation.runtime.overview_frame;
  expect(await markerFrame()).toBe(0);
  const first = png(await page.locator('#game-canvas').screenshot({ path: info.outputPath('overview-first-frame.png') }));
  const colorOffset = palette + 242 * 4;
  const borderColor = [original[colorOffset + 2], original[colorOffset + 1], original[colorOffset]].join(',');
  const border = Array.from({ length: first.width * first.height }, (_, i) => i)
    .filter(pixel => rgb(first, pixel) === borderColor);
  expect(border.length).toBeGreaterThan(100);
  await step(page, 100);
  expect(await markerFrame()).toBe(0);
  await step(page, 1);
  expect(await markerFrame()).toBe(1);
  const next = png(await page.locator('#game-canvas').screenshot({ path: info.outputPath('overview-marker-advanced.png') }));
  expect(border.filter(pixel => rgb(next, pixel) === borderColor).length).toBeGreaterThan(100);
  expect((await inspectState(page)).state).toEqual(domain);
  await page.keyboard.down('Escape');
  try {
    await expect.poll(async () => (await diagnostic(page)).screen).toBe('Game');
  } finally {
    await page.keyboard.up('Escape');
  }
  await control(page, '地图浏览'); await ready(page); await page.mouse.move(620, 450); await ready(page);
  expect(await markerFrame()).toBe(0);
  const reentered = png(await page.locator('#game-canvas').screenshot({ path: info.outputPath('overview-reentered-frame-zero.png') }));
  expect(border.filter(pixel => rgb(reentered, pixel) !== borderColor)).toEqual([]);
  expect(errors).toEqual([]);
});
