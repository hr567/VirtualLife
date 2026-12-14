// Exercise the actual Canvas 2D presenter with acceleration unavailable.
import { test, expect, type Page } from '@playwright/test';
import { readFileSync, writeFileSync } from 'node:fs';
import { bmp, png, blit, keyedBmp, differingPixels, type Pixels } from './images';
import { open, freeze, control, ready } from './helpers';

test.use({ launchOptions: { executablePath: process.env.PLAYWRIGHT_EXECUTABLE_PATH, args:  ['--disable-gpu', '--disable-webgpu', '--disable-webgl', '--disable-software-rasterizer', '--disable-accelerated-2d-canvas'] } });
declare global { interface Window { __canvasStartupAudit?: { boots: number; gpuReads: number } } }
const manifest = JSON.parse(readFileSync('assets/manifest.json', 'utf8'));
function art(id: string): Pixels {
  const object = manifest.objects.find((o: { sha256: string }) => o.sha256 === manifest.resources[id].sha256);
  return bmp(readFileSync(object.path));
}
function originalMenu(): Pixels {
  const image = art('install/bmp/pm0201.bmp');
  for (let i = 0; i < 4; i++) blit(image, art(`install/bmp/pm020${i + 2}.bmp`), 237, [143, 192, 241, 290][i]!, 0, 25);
  return image;
}
function cursorMenu(frame:number,x=5,y=5):Pixels {
  const object=manifest.objects.find((o:{sha256:string})=>o.sha256===manifest.resources['install/bmp/mpm0201.bmp'].sha256);
  return keyedBmp(originalMenu(),readFileSync(object.path),x,y,frame*24,24);
}
async function realCanvas2d(page: Page): Promise<void> {
  await expect(page.locator('#game-canvas')).toHaveAttribute('data-renderer', 'canvas2d');
  expect(await page.locator('#game-canvas').evaluate((canvas: HTMLCanvasElement) => {
    const context = canvas.getContext('2d');
    return context instanceof CanvasRenderingContext2D && context.canvas === canvas;
  })).toBe(true);
}
function exactDoubleSize(shot: Pixels, original: Pixels): void {
  expect([shot.width, shot.height]).toEqual([1280, 960]);
  for (let y = 0; y < shot.height; y++) for (let x = 0; x < shot.width; x++) {
    const actual = (y * shot.width + x) * 4, expected = (Math.floor(y / 2) * 640 + Math.floor(x / 2)) * 4;
    for (let channel = 0; channel < 4; channel++) {
      if (shot.rgba[actual + channel] !== original.rgba[expected + channel]) throw new Error(`Scaled original pixel differs at ${x},${y},${channel}`);
    }
  }
}
test('no-GPU display retains exact original menu pixels and real profile input', async ({ page }, info) => {
  await page.addInitScript(() => Object.defineProperty(navigator, 'gpu', { configurable: true, value: undefined }));
  await page.setViewportSize({ width: 640, height: 480 });
  const errors = await open(page); await freeze(page); await page.mouse.move(5.5, 5.5);
  await realCanvas2d(page);
  const actual=png(await page.locator('#game-canvas').screenshot({path:info.outputPath('no-gpu-original-menu.png')}));
  expect(Math.min(...[0,1].map(frame=>differingPixels(actual,cursorMenu(frame))))).toBe(0);
  await control(page, '开始新游戏'); await ready(page); await control(page, '姓名');
  await page.getByRole('textbox', { name: '角色姓名' }).fill('无显卡回归');
  await page.screenshot({ path: info.outputPath('no-gpu-profile.png') });
  expect(errors).toEqual([]);
});
test('a frozen Canvas scene redraws at exact double size after viewport resize', async ({ page }, info) => {
  await page.setViewportSize({ width: 640, height: 480 });
  const errors = await open(page); await freeze(page); await page.mouse.move(0.5, 0.5);
  await realCanvas2d(page);
  const first=png(await page.locator('#game-canvas').screenshot());
  const original=[cursorMenu(0,0,0),cursorMenu(1,0,0)].find(image=>differingPixels(first,image)===0);
  expect(original).toBeDefined();
  const before = await page.evaluate(async () => (await window.__virtualLifeBevy!.inspect!()).domain);
  await page.setViewportSize({ width: 1280, height: 960 });
  await expect.poll(() => page.locator('#game-canvas').evaluate((canvas: HTMLCanvasElement) => [canvas.width, canvas.height])).toEqual([1280, 960]);
  // No post-resize pointer or game-clock input may trigger this repaint.
  const shot = png(await page.locator('#game-canvas').screenshot({ path: info.outputPath('no-gpu-resized-menu.png') }));
  exactDoubleSize(shot, original!);
  expect(await page.evaluate(async () => (await window.__virtualLifeBevy!.inspect!()).domain)).toBe(before);
  expect(errors).toEqual([]);
});

test('Canvas starts once without reading GPU capabilities or reloading the document', async ({ page }) => {
  await page.addInitScript(() => {
    const boots = Number(sessionStorage.getItem('canvas-startup-count') ?? 0) + 1;
    sessionStorage.setItem('canvas-startup-count', String(boots));
    const audit = window.__canvasStartupAudit = { boots, gpuReads: 0 };
    Object.defineProperty(Navigator.prototype, 'gpu', { configurable: true, get() {
      audit.gpuReads++;
      throw new Error('Canvas startup must not read navigator.gpu');
    } });
  });
  const errors = await open(page);
  await realCanvas2d(page);
  expect(await page.evaluate(() => window.__canvasStartupAudit)).toEqual({ boots: 1, gpuReads: 0 });
  expect(errors).toEqual([]);
});

test('a frozen Canvas scene redraws after a DPR change without a CSS resize or game input', async ({ page }, info) => {
  await page.setViewportSize({ width: 640, height: 480 });
  const errors = await open(page); await freeze(page); await page.mouse.move(0.5, 0.5);
  await realCanvas2d(page);
  const canvas = page.locator('#game-canvas'), bounds = await canvas.boundingBox();
  const first = png(await canvas.screenshot());
  const original = [cursorMenu(0,0,0),cursorMenu(1,0,0)].find(image => differingPixels(first, image) === 0);
  expect(original).toBeDefined();
  const before = await page.evaluate(async () => (await window.__virtualLifeBevy!.inspect!()).domain);
  const session = await page.context().newCDPSession(page);
  try {
    await session.send('Emulation.setDeviceMetricsOverride', { width: 640, height: 480, deviceScaleFactor: 2, mobile: false });
    await expect.poll(() => page.evaluate(() => devicePixelRatio)).toBe(2);
    await expect.poll(() => canvas.evaluate((element: HTMLCanvasElement) => [element.width, element.height])).toEqual([1280, 960]);
    expect(await canvas.boundingBox()).toEqual(bounds);
    // Capture through the same CDP session that owns the temporary DPR override.
    // Playwright's separate screenshot session still has the initial DPR.
    const shot = await session.send('Page.captureScreenshot', {
      format: 'png', clip: { ...bounds!, scale: 1 }, captureBeyondViewport: false,
    });
    const bytes = Buffer.from(shot.data, 'base64');
    writeFileSync(info.outputPath('canvas-dpr-only-redraw.png'), bytes);
    exactDoubleSize(png(bytes), original!);
    expect(await page.evaluate(() => devicePixelRatio)).toBe(2);
    expect(await page.evaluate(async () => (await window.__virtualLifeBevy!.inspect!()).domain)).toBe(before);
  } finally {
    await session.send('Emulation.clearDeviceMetricsOverride');
    await session.detach();
  }
  expect(errors).toEqual([]);
});

test.describe('high-density portrait display', () => {
  test.use({ viewport: { width: 390, height: 844 }, deviceScaleFactor: 2, hasTouch: true });
  test('retina backing size and original touch coordinates stay aligned', async ({ page }, info) => {
    const errors = await open(page); await freeze(page);
    await realCanvas2d(page);
    await expect.poll(() => page.locator('#game-canvas').evaluate((canvas: HTMLCanvasElement) => [canvas.width, canvas.height])).toEqual([780, 585]);
    const canvas = await page.locator('#game-canvas').boundingBox();
    await page.touchscreen.tap(canvas!.x + 310 * canvas!.width / 640, canvas!.y + 154 * canvas!.height / 480);
    await ready(page); await control(page, '姓名');
    await page.getByRole('textbox', { name: '角色姓名' }).fill('高分屏回归');
    await page.screenshot({ path: info.outputPath('no-gpu-retina-portrait.png') });
    expect(errors).toEqual([]);
  });
});
