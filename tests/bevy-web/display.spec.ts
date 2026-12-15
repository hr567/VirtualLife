import { createHash } from 'node:crypto';
import { test, expect, type Page } from '@playwright/test';
import { readFileSync, writeFileSync } from 'node:fs';
import { bmp, png, blit, keyedBmp, differingPixels, type Pixels } from './images';
import { open, freeze, control, ready } from './helpers';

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
async function realWebGpu(page: Page): Promise<void> {
  await expect(page.locator('#game-canvas')).toHaveAttribute('data-renderer', 'webgpu');
  expect(await page.locator('#game-canvas').evaluate((canvas: HTMLCanvasElement) => {
    return !!canvas.getContext('webgpu') && canvas.getContext('2d')===null;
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
test('WebGPU display retains exact original menu pixels and real profile input', async ({ page }, info) => {
  await page.setViewportSize({ width: 640, height: 480 });
  const errors = await open(page); await freeze(page); await page.mouse.move(5.5, 5.5);
  await realWebGpu(page);
  const actual=png(await page.locator('#game-canvas').screenshot({path:info.outputPath('gpu-original-menu.png')}));
  expect(Math.min(...[0,1].map(frame=>differingPixels(actual,cursorMenu(frame))))).toBe(0);
  await control(page, '开始新游戏'); await ready(page); await control(page, '姓名');
  await page.getByRole('textbox', { name: '角色姓名' }).fill('像素回归');
  await page.screenshot({ path: info.outputPath('gpu-profile.png') });
  expect(errors).toEqual([]);
});
test('a frozen WebGPU scene redraws at exact double size after viewport resize', async ({ page }, info) => {
  await page.setViewportSize({ width: 640, height: 480 });
  const errors = await open(page); await freeze(page); await page.mouse.move(0.5, 0.5);
  await realWebGpu(page);
  const first=png(await page.locator('#game-canvas').screenshot());
  const original=[cursorMenu(0,0,0),cursorMenu(1,0,0)].find(image=>differingPixels(first,image)===0);
  expect(original).toBeDefined();
  const before = await page.evaluate(async () => (await window.__virtualLifeBevy!.inspect!()).domain);
  await page.setViewportSize({ width: 1280, height: 960 });
  await expect.poll(() => page.locator('#game-canvas').evaluate((canvas: HTMLCanvasElement) => [canvas.width, canvas.height])).toEqual([1280, 960]);
  // No post-resize pointer or game-clock input may trigger this repaint.
  const shot = png(await page.locator('#game-canvas').screenshot({ path: info.outputPath('gpu-resized-menu.png') }));
  exactDoubleSize(shot, original!);
  expect(await page.evaluate(async () => (await window.__virtualLifeBevy!.inspect!()).domain)).toBe(before);
  expect(errors).toEqual([]);
});

test('missing WebGPU shows compatibility guidance and backup without loading WASM',async({page})=>{
  await page.addInitScript(()=>Object.defineProperty(navigator,'gpu',{value:undefined}));
  const wasm:string[]=[];
  page.on('request',req=>{if(req.url().endsWith('.wasm'))wasm.push(req.url());});
  await page.goto('./');
  await expect(page.getByRole('alert')).toContainText('WebGPU');
  await expect(page.getByRole('combobox',{name:'导出存档槽位'})).toBeVisible();
  await page.getByRole('button',{name:'导出本版本存档'}).click();
  await expect(page.getByRole('alert')).toContainText('尚无本版本存档');

  // Seed a different slot in this isolated browser context and check exact download bytes.
  const bytes=Buffer.from(Array.from({length:7980},(_,index)=>index%251));
  const payload=bytes.toString('hex');
  const record={format:'virtual-life-native-save',version:1,slot:'native-3',savedAt:new Date().toISOString(),
    contentId:'test',payload,checksum:createHash('sha256').update(payload).digest('hex')};
  await page.evaluate(record=>new Promise<void>((resolve,reject)=>{
    const opening=indexedDB.open('virtual-life-bevy',3);
    opening.onerror=()=>reject(opening.error);
    opening.onsuccess=()=>{
      const db=opening.result;
      const tx=db.transaction('saves','readwrite');
      tx.objectStore('saves').put(record);
      tx.oncomplete=()=>{db.close();resolve();};
      tx.onabort=()=>reject(tx.error);
    };
  }),record);
  await page.getByRole('combobox',{name:'导出存档槽位'}).selectOption(record.slot);
  const downloading=page.waitForEvent('download');
  await page.getByRole('button',{name:'导出本版本存档'}).click();
  const download=await downloading;
  expect(download.suggestedFilename()).toBe('save3.n2');
  expect(readFileSync(await download.path())).toEqual(bytes);
  expect(wasm).toEqual([]);
});

test('a frozen WebGPU scene redraws after a DPR change without a CSS resize or game input', async ({ page }, info) => {
  await page.setViewportSize({ width: 640, height: 480 });
  const errors = await open(page); await freeze(page); await page.mouse.move(0.5, 0.5);
  await realWebGpu(page);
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
    await realWebGpu(page);
    await expect.poll(() => page.locator('#game-canvas').evaluate((canvas: HTMLCanvasElement) => [canvas.width, canvas.height])).toEqual([780, 585]);
    const canvas = await page.locator('#game-canvas').boundingBox();
    await page.touchscreen.tap(canvas!.x + 310 * canvas!.width / 640, canvas!.y + 154 * canvas!.height / 480);
    await ready(page); await control(page, '姓名');
    await page.getByRole('textbox', { name: '角色姓名' }).fill('高分屏回归');
    await page.screenshot({ path: info.outputPath('gpu-retina-portrait.png') });
    expect(errors).toEqual([]);
  });
});
