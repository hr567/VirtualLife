import { test, expect, type Page } from '@playwright/test';
import { control, diagnostic, freeze, importScenario, open, ready } from './helpers';

test.use({ hasTouch: true });

async function clock(page: Page, frameMs: number): Promise<void> {
  await page.evaluate(frameMs => window.__virtualLifeBevy!.input!({ frameMs }), frameMs);
  await ready(page);
}

test('map overview ignores left clicks, short or cancelled touches, and closes on right release, Escape, or a held touch', async ({ page, context }, info) => {
  const errors = await open(page); await freeze(page); await importScenario(page, 'map-seed-1');
  const before = (await diagnostic(page)).snapshot;
  await control(page, '地图浏览');
  await expect.poll(async () => (await diagnostic(page)).screen).toBe('MapOverview');
  const renderer = await page.locator('#game-canvas').getAttribute('data-renderer');
  expect(renderer).toBe('canvas2d');
  info.annotations.push({ type: 'renderer', description: renderer! });
  const box = await page.locator('#game-canvas').boundingBox();
  const point = { x: box!.x + box!.width / 2, y: box!.y + box!.height / 2, id: 7 };
  const cdp = await context.newCDPSession(page);
  const staysOpen = async () => expect((await diagnostic(page)).screen).toBe('MapOverview');

  await page.mouse.click(point.x, point.y); await ready(page); await staysOpen();
  await page.touchscreen.tap(point.x, point.y); await ready(page);
  await clock(page, 600); await staysOpen();

  // Drive the browser's physical touch events, without calling game controls.
  for (const ending of ['touchEnd', 'touchCancel'] as const) {
    await cdp.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [point] });
    await ready(page); await clock(page, 100);
    await cdp.send('Input.dispatchTouchEvent', { type: ending, touchPoints: [] });
    await ready(page); await clock(page, 600); await staysOpen();
  }
  await cdp.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [point] });
  await ready(page);
  await cdp.send('Input.dispatchTouchEvent', { type: 'touchMove', touchPoints: [{ ...point, x: point.x + 30 }] });
  await ready(page); await clock(page, 600); await staysOpen();
  await cdp.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
  await ready(page); await clock(page, 600); await staysOpen();

  await cdp.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [point] });
  await ready(page); await clock(page, 499); await staysOpen();
  await clock(page, 1);
  await expect.poll(async () => (await diagnostic(page)).screen).toBe('Game');
  await cdp.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
  await ready(page);
  expect((await diagnostic(page)).snapshot).toEqual(before);

  await control(page, '地图浏览');
  await page.mouse.move(point.x, point.y);
  await page.mouse.down({ button: 'right' });
  await ready(page); await staysOpen();
  await page.mouse.up({ button: 'right' });
  await expect.poll(async () => (await diagnostic(page)).screen).toBe('Game');
  await control(page, '地图浏览'); await page.keyboard.down('Escape');
  await expect.poll(async () => (await diagnostic(page)).screen).toBe('Game');
  await page.keyboard.up('Escape');
  expect((await diagnostic(page)).snapshot).toEqual(before);
  expect(errors).toEqual([]);
});
