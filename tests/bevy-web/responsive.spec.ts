import { writeFile } from 'node:fs/promises';
import { test, expect, type Page } from '@playwright/test';
import { advancePresentationFrame, open, ready, freeze, diagnostic, control, screenPoint, inspectState, importScenario } from './helpers';

const sizes = [
  [1280, 720], [390, 844], [844, 390], [640, 480], [1024, 768],
  [768, 1024], [1920, 1080], [2560, 1080], [3840, 2160],
] as const;

async function resize(page: Page, width: number, height: number) {
  await page.setViewportSize({ width, height });
  const canvas = page.locator('#game-canvas');
  await expect.poll(() => canvas.evaluate((e: HTMLCanvasElement) => [e.width, e.height])).toEqual([width, height]);
  expect(await canvas.boundingBox()).toEqual({ x: 0, y: 0, width, height });
  await ready(page);
}
test('responsive menu, profile and map use the entire viewport and retain the saved game', async ({ page }, info) => {
  test.setTimeout(180_000);
  await page.setViewportSize({ width: 390, height: 844 });
  const errors = await open(page);
  await freeze(page);
  const shot = (name: string) => page.screenshot({ path: info.outputPath(name + '.png') });
  await shot('menu-phone');
  await control(page, '开始新游戏');
  await shot('profile-phone');
  expect((await diagnostic(page)).screen).toBe('Profile');
  await control(page, '姓名');
  await page.getByRole('textbox', { name: '角色姓名' }).fill('自适应');
  await page.getByRole('textbox', { name: '角色姓名' }).press('Enter');
  await ready(page);
  await control(page, '返回');
  await resize(page, 1280, 720);
  await shot('menu-wide');
  await importScenario(page, 'map-play');
  const before = (await inspectState(page)).state;
  for (const [width, height] of sizes) {
    await resize(page, width, height);
    await shot(`map-${width}x${height}`);
    expect((await inspectState(page)).state).toEqual(before);
    const state = await diagnostic(page);
    for (const c of state.controls.filter(c => c.enabled && c.bounds.width)) {
      const p = await screenPoint(page, c);
      expect(p.x, c.id).toBeGreaterThanOrEqual(0);
      expect(p.x, c.id).toBeLessThan(width);
      expect(p.y, c.id).toBeGreaterThanOrEqual(0);
      expect(p.y, c.id).toBeLessThan(height);
    }
    if (width === 390 || width === 1280) {
      await control(page, '地图浏览');
      await shot('overview-' + width);
      await control(page, '关闭地图浏览');
      await control(page, '综合帮助');
      await shot('help-' + width);
      await control(page, '关闭帮助');
      await control(page, '系统操作');
      await shot('options-' + width);
      await control(page, '返回');
      expect((await diagnostic(page)).screen).toBe('Game');
    }
  }
  expect(errors).toEqual([]);
});

for (const scene of [
  'activity-minigame-hammer-playing', 'activity-battle-ordinary-playing', 'activity-event-choice', 'status',
  'activity-native-item-shop-browse', 'activity-relationship-main', 'activity-native-fortune-question',
  'activity-native-housing-purchase',
]) {
  test('portrait and wide activity layout ' + scene, async ({ page }, info) => {
    const errors = await open(page); await freeze(page);
    await importScenario(page, scene);
    const state = (await inspectState(page)).state;
    for (const [w, h] of [[390, 844], [1280, 720]] as const) {
      await resize(page, w, h);
      await page.screenshot({ path: info.outputPath(`${scene}-${w}.png`) });
      expect((await inspectState(page)).state).toEqual(state);
    }
    expect(errors).toEqual([]);
  });
}

for (const deviceScaleFactor of [1.5, 3]) {
  test.describe('touch at DPR ' + deviceScaleFactor, () => {
    test.use({ viewport: { width: 390, height: 844 }, deviceScaleFactor, hasTouch: true });
    test('tap the portrait toolbar and rotate a live panel', async ({ page }, info) => {
      const errors = await open(page);
      await freeze(page);
      await importScenario(page, 'map-play');
      const tap = async (id: string) => {
        await ready(page);
        const target = (await diagnostic(page)).controls.find(c => c.enabled && c.id === id);
        expect(target, id).toBeDefined();
        const p = await screenPoint(page, target!);
        await page.touchscreen.tap(p.x, p.y);
        await ready(page);
      };
      const canvas = page.locator('#game-canvas');
      const check = async (width: number, height: number) => {
        await expect.poll(() => canvas.evaluate((e: HTMLCanvasElement) => [e.width, e.height]))
          .toEqual([width * deviceScaleFactor, height * deviceScaleFactor]);
        expect(await canvas.boundingBox()).toEqual({ x: 0, y: 0, width, height });
        await ready(page);
      };
      await check(390, 844);
      await tap('hud-2');
      await tap('overview-back');
      await tap('hud-0');
      expect((await inspectState(page)).state.pending.kind).toBe('status');
      await page.setViewportSize({ width: 844, height: 390 });
      await check(844, 390);
      await page.screenshot({ path: info.outputPath('touch-status.png') });
      await tap('panel-back');
      await page.setViewportSize({ width: 390, height: 844 });
      await check(390, 844);
      await tap('hud-1');
      expect((await inspectState(page)).state.pending.kind).toBe('inventory');
      await advancePresentationFrame(page, 1);
      await page.screenshot({ path: info.outputPath('touch-inventory.png') });
      await tap('panel-back');
      expect((await diagnostic(page)).controls.some(c => c.id === 'hud-0' && c.enabled)).toBe(true);
      expect(errors).toEqual([]);
    });
  });
}

for (const [style, label] of [['2dhd', '2DHD 高清'], ['3d', '3D 像素立体']] as const) {
  test(style + ' keeps the same map across portrait and ultrawide layouts', async ({ page }, info) => {
    // SwiftShader also renders the options panel and the returning map at
    // 2560x1080. Keep per-control readiness checks and bound the whole route.
    test.setTimeout(300_000);
    const errors = await open(page);
    await freeze(page);
    await control(page, '游戏选项');
    await control(page, label);
    const canvas = page.locator('#game-canvas');
    await expect(canvas).toHaveAttribute('data-graphics-style', style);
    await control(page, '返回');
    await importScenario(page, 'map-play');
    const before = (await inspectState(page)).state;
    for (const [width, height] of [[390, 844], [2560, 1080]] as const) {
      await resize(page, width, height);
      await expect(canvas).toHaveAttribute('data-graphics-status', 'ready');
      await expect(canvas).toHaveAttribute('data-graphics-style', style);
      await canvas.screenshot({ path: info.outputPath(style + '-map-' + width + '.png') });
      expect((await inspectState(page)).state).toEqual(before);
      await control(page, '系统操作');
      await control(page, '返回');
      expect((await diagnostic(page)).screen).toBe('Game');
    }
    expect(errors).toEqual([]);
  });
}

test('Blender models follow the viewport and keep the same turn at all nine sizes', async ({page},info)=>{
  test.setTimeout(210_000);
  await page.addInitScript(()=>performance.setResourceTimingBufferSize(5000));
  const errors=await open(page);
  await freeze(page);
  await control(page,'游戏选项');
  await control(page,'3D 像素立体');
  const canvas=page.locator('#game-canvas');
  await expect(canvas).toHaveAttribute('data-graphics-style','3d');
  await control(page,'返回');
  await importScenario(page,'map-play');
  await expect(canvas).toHaveAttribute('data-graphics-map','play');
  await expect(canvas).toHaveAttribute('data-graphics-status','ready');
  const before=(await inspectState(page)).state;
  const samples=[];
  for(const [width,height] of sizes){
    const start=Date.now();
    await resize(page,width,height);
    await expect(canvas).toHaveAttribute('data-graphics-status','ready');
    await expect(canvas).toHaveAttribute('data-graphics-style','3d');
    const readyMs=Date.now()-start;
    await canvas.screenshot({path:info.outputPath('blender-'+width+'x'+height+'.png')});
    expect((await inspectState(page)).state).toEqual(before);
    const metrics=await canvas.evaluate(el=>{
      const files=(performance.getEntriesByType('resource') as PerformanceResourceTiming[])
        .filter(item=>item.name.endsWith('.glb.gz'));
      return {reportedTextureBytes:Number(el.getAttribute('data-texture-bytes')),
        modelRequests:files.length,modelTransferBytes:files.reduce((n,file)=>n+file.transferSize,0)};
    });
    samples.push({width,height,readyMs,...metrics});
  }
  await writeFile(info.outputPath('viewport-loads.json'),JSON.stringify(samples,null,2));
  expect(samples[1]!.modelRequests).toBeGreaterThan(samples[0]!.modelRequests);
  expect(samples.at(-1)!.modelRequests).toBe(samples[1]!.modelRequests);
  expect(errors).toEqual([]);
});
