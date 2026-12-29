import { useReferenceProjection } from './reference';
import { test, expect } from '@playwright/test';
import { createHash } from 'node:crypto';
import { readFileSync } from '../support/resources';
import { advancePresentationFrame, control, diagnostic, freeze, importScenario, inspectState, open, ready, scenario } from './helpers';

test.use({ viewport: { width: 640, height: 480 }, serviceWorkers: 'block' });

test('the game fits the viewport without page controls or cropped edges', async ({ page }, info) => {
  const errors = await open(page); await freeze(page);
  const canvas = page.locator('#game-canvas');
  for (const [width, height] of [[1920, 1080], [1280, 960], [390, 844], [844, 390]] as const) {
    await page.setViewportSize({ width, height });
    await ready(page);
    const box = (await canvas.boundingBox())!;
    expect(box.width).toBeCloseTo(width, 1);
    expect(box.height).toBeCloseTo(height, 1);
    expect(box.x).toBeCloseTo((width - box.width) / 2, 1);
    expect(box.y).toBeCloseTo((height - box.height) / 2, 1);
    await expect(canvas).toHaveCSS('outline-style', 'none');
    await expect(page.locator('body')).toHaveCSS('background-color', 'rgb(0, 0, 0)');
    await expect(page.locator('nav, button:not(#graphics-error > button), input, #mobile-panel')).toHaveCount(0);
    await expect(page.locator('#graphics-error')).toBeHidden();
    await expect(page.locator('#graphics-error > button')).toBeHidden();
    await expect(page.locator('#notification')).toBeHidden();
    expect(await page.evaluate(() => [document.fullscreenElement, document.documentElement.scrollWidth,
      document.documentElement.scrollHeight])).toEqual([null, width, height]);
    await page.screenshot({ path: info.outputPath(`menu-${width}x${height}.png`) });
  }
  expect(errors).toEqual([]);
});

test('slow startup shows one short notification before the first game frame', async ({ page }) => {
  let release!: () => void;
  const hold = new Promise<void>(resolve => { release = resolve; });
  await page.route('**/*.wasm', async route => { await hold; await route.continue(); });
  try {
    await page.goto('./', { waitUntil: 'commit' });
    const toast = page.locator('#notification');
    await expect(toast).toHaveText('正在载入游戏引擎…');
    await expect(toast).toBeVisible();
    await expect(page.locator('#boot-status')).toBeHidden();
    await expect(toast).toBeHidden({ timeout: 4000 });
    release();
    await ready(page, true);
    expect((await diagnostic(page)).controls.some(c => c.id === 'native-presentation-continue')).toBe(true);
  } finally {
    release();
  }
});

test('a delayed scene shows a non-interactive notice without moving the portrait canvas', async ({ page }, info) => {
  await page.setViewportSize({ width: 390, height: 844 });
  const manifest = JSON.parse(readFileSync('assets/manifest.json', 'utf8'));
  const sha = manifest.resources['install/bmp/pm0301.bmp'].sha256;
  let release!: () => void;
  const hold = new Promise<void>(resolve => { release = resolve; });
  await page.route(url => url.pathname.includes(sha), async route => {
    await hold;
    await route.continue();
  });
  try {
    const errors = await open(page);
    await freeze(page);
    const canvas = page.locator('#game-canvas');
    const bounds = await canvas.boundingBox();
    const toast = page.locator('#notification');
    await control(page, '开始新游戏', false);
    await expect.poll(async () => (await diagnostic(page)).loading).toBe(true);
    await expect(toast).toHaveText('正在准备下一幕…');
    await expect(toast).toBeVisible();
    await expect(toast).toHaveCSS('pointer-events', 'none');
    await expect(canvas).toBeFocused();
    expect(await canvas.boundingBox()).toEqual(bounds);
    const message = (await toast.boundingBox())!;
    expect(message.y).toBe(12);
    expect(message.x + message.width).toBeCloseTo(378);
    await page.screenshot({ path: info.outputPath('portrait-loading.png') });
    release();
    await ready(page);
    await expect(toast).toBeHidden();
    expect((await diagnostic(page)).screen).toBe('Profile');
    await control(page, '姓名');
    await expect(page.getByRole('textbox', { name: '角色姓名' })).toBeFocused();
    expect(errors).toEqual([]);
  } finally {
    release();
  }
});

test.describe('original fixed-coordinate interactions',()=>{
test.beforeEach(async ({page})=>useReferenceProjection(page));

test('a delayed competition page keeps the complete front and one input batch confirms one page', async ({ page }, info) => {
  const manifest = JSON.parse(readFileSync('assets/manifest.json', 'utf8'));
  const sha = manifest.resources['install/newharvest/5.bmp'].sha256;
  let release!: () => void;
  const hold = new Promise<void>(resolve => { release = resolve; });
  await page.route(url => url.pathname.includes(sha), async route => {
    await hold;
    await route.continue();
  });
  try {
    const errors = await open(page); await freeze(page);
    await importScenario(page, 'activity-competition-menu');
    await control(page, '飞人大赛', false);
    const pending = async () => (await inspectState(page)).state.pending.state;
    await expect.poll(async () => (await diagnostic(page)).loading).toBe(true);
    const status = page.getByRole('status').filter({ hasText: '正在准备下一幕' });
    await expect(status).toBeVisible();
    const retained = await page.locator('#game-canvas').evaluate((canvas: HTMLCanvasElement) => {
      const pixels = window.__gpuFrames.read(canvas).getImageData(0, 0, 640, 320).data;
      let visible = 0;
      for (let i = 0; i < pixels.length; i += 4) visible += Number(Boolean(pixels[i]! | pixels[i + 1]! | pixels[i + 2]!));
      return visible;
    });
    expect(retained).toBeGreaterThan(150_000);
    await page.screenshot({ path: info.outputPath('waiting-on-competition-art.png') });
    release(); await ready(page); await expect(status).toBeHidden();
    const before = await pending();
    expect(before.phase).toBe('intro');
    await page.mouse.move(625, 455); await page.mouse.down(); await ready(page);
    await page.locator('#game-canvas').evaluate(target => {
      const bounds = target.getBoundingClientRect();
      target.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', code: 'Enter', bubbles: true }));
      target.dispatchEvent(new PointerEvent('pointerup', { button: 0, pointerId: 1, pointerType: 'mouse', bubbles: true,
        clientX: bounds.left + 625, clientY: bounds.top + 455 }));
      window.__virtualLifeBevy!.input!({ frameMs: 1 });
    });
    await ready(page);
    await expect.poll(async () => (await pending()).introPage).toBe(before.introPage + 1);
    expect(errors).toEqual([]);
  } finally {
    release();
  }
});

test('a tracking answer survives a simultaneous help shortcut', async ({ page }) => {
  const errors = await open(page); await freeze(page);
  await importScenario(page, 'activity-minigame-tracking-choose');
  const canvas = page.locator('#game-canvas');
  await canvas.focus(); await page.mouse.move(141, 240); await ready(page);
  await canvas.evaluate(target => target.addEventListener('pointerdown', () => {
    target.dispatchEvent(new KeyboardEvent('keydown', { key: 'F1', code: 'F1', bubbles: true }));
    window.__virtualLifeBevy!.input!({ frameMs: 1 });
  }, { once: true, capture: true }));
  await page.mouse.down(); await ready(page); await page.mouse.up();
  const tracking = (await inspectState(page)).state.pending.state;
  expect(tracking.selected).toBe(0);
  expect(tracking.phase).toBe('roundResult');
  expect(errors).toEqual([]);
});

for (const fixture of ['activity-minigame-tracking-summary', 'activity-minigame-gas-lost']) {
  test(`${fixture} draws its missed-shot markers without opaque magenta blocks`, async ({ page }) => {
    const errors = await open(page); await freeze(page);
    await importScenario(page, fixture);
    const colors = await page.locator('#game-canvas').evaluate((canvas: HTMLCanvasElement) => {
      const context = window.__gpuFrames.read(canvas);
      return [219, 295, 371].map(x => {
        const pixels = context.getImageData(x, 422, 41, 41).data;
        let pink = 0;
        const rgb = new Set<number>();
        for (let i = 0; i < pixels.length; i += 4) {
          if (pixels[i] === 255 && pixels[i + 1] === 0 && pixels[i + 2] === 127) pink++;
          rgb.add(pixels[i]! * 65_536 + pixels[i + 1]! * 256 + pixels[i + 2]!);
        }
        return { pink, colors: rgb.size };
      });
    });
    expect(colors.map(mark => mark.pink)).toEqual([0, 0, 0]);
    expect(colors.every(mark => mark.colors > 2)).toBe(true);
    expect(errors).toEqual([]);
  });
}

test('the reading panel displays the tail of long mission text and confirms exactly one page', async ({ page }, info) => {
  const errors = await open(page); await freeze(page);
  const pages = [20032, 20051, 20061, 20096, 20104];
  const dialogues = JSON.parse(readFileSync('assets/catalog/events.json', 'utf8')).dialogues.records;
  const first = dialogues.find((record: { id: number }) => record.id === pages[0]);
  const text = first.text.replace(/^／[^／]+／/, '');
  const wrapped = JSON.parse(readFileSync(scenario('map-social'), 'utf8'));
  const save = JSON.parse(wrapped.payload);
  const hash = (value: string) => createHash('sha256').update(value).digest('hex');
  save.state.phase = 'event';
  save.state.pending = { dialogueId: pages[0], kind: 'dialogue', speaker: null, text };
  save.state.scene = {};
  save.state.hostActivity = { kind: 'notice', pages, page: 0, continuation: { kind: 'native' } };
  save.checksum = hash(JSON.stringify(save.state));
  wrapped.payload = JSON.stringify(save);
  wrapped.checksum = hash(wrapped.payload);

  await control(page, '继续游戏');
  const choosing = page.waitForEvent('filechooser');
  await control(page, '导入 .n2');
  await (await choosing).setFiles({ name: 'long-mission.vlsave.json', mimeType: 'application/json', buffer: Buffer.from(JSON.stringify(wrapped)) });
  const current = async () => (await inspectState(page)).state.pending?.dialogueId;
  await expect.poll(current).toBe(pages[0]);
  const canvas = page.locator('#game-canvas');
  const readTail = () => canvas.evaluate((target: HTMLCanvasElement) => {
    const pixels = window.__gpuFrames.read(target).getImageData(80, 404, 480, 20).data;
    let ink = 0;
    for (let i = 0; i < pixels.length; i += 4) {
      if (pixels[i] === 255 && pixels[i + 1] === 249 && pixels[i + 2] === 236) ink++;
    }
    return ink;
  });
  await ready(page);
  await expect(canvas).toHaveAttribute('aria-label', /^侦探。/);
  expect(await readTail()).toBeGreaterThan(25);
  await canvas.screenshot({ path: info.outputPath('long-mission-reading-panel.png') });
  await canvas.focus(); await page.mouse.move(550, 436); await page.mouse.down(); await ready(page);
  await canvas.evaluate(target => {
    const bounds = target.getBoundingClientRect();
    target.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', code: 'Enter', bubbles: true }));
    target.dispatchEvent(new PointerEvent('pointerup', { button: 0, pointerId: 1, pointerType: 'mouse', bubbles: true,
      clientX: bounds.left + 550, clientY: bounds.top + 436 }));
    window.__virtualLifeBevy!.input!({ frameMs: 1 });
  });
  await ready(page);
  await expect.poll(current).toBe(pages[1]);
  for (const id of pages.slice(1)) {
    expect(await current()).toBe(id);
    // One page ends in a short final row containing only punctuation.
    expect(await readTail()).toBeGreaterThan(0);
    if (id !== pages.at(-1)) await control(page, '继续对话');
  }
  expect(errors).toEqual([]);
});

test('dragging over map buttons while pressed does not open a new tooltip', async ({ page }) => {
  const errors = await open(page);
  await freeze(page);
  await importScenario(page, 'map-social');
  const pointer = async () => (await inspectState(page)).presentation;

  await page.mouse.move(540, 235);
  await page.mouse.down();
  for (const [i, y] of [259, 296, 333, 370].entries()) {
    await page.mouse.move(570, y);
    await expect.poll(pointer).toMatchObject({ hover: null, pressed: `hud-${i}` });
  }
  await page.mouse.move(540, 235);
  await page.mouse.up();

  await page.mouse.move(570, 296);
  await expect.poll(pointer).toMatchObject({ hover: 'hud-1', pressed: null });
  await page.mouse.down();
  await page.mouse.move(570, 370);
  await expect.poll(pointer).toMatchObject({ hover: null, pressed: 'hud-3' });
  await page.mouse.move(540, 235);
  await page.mouse.up();
  expect((await diagnostic(page)).screen).toBe('Game');
  expect(errors).toEqual([]);
});

test('holding S keeps the evaluation fast as the actor first enters', async ({ page }, info) => {
  const errors = await open(page);
  await freeze(page);
  await importScenario(page, 'activity-ending-summary');
  await page.locator('#game-canvas').focus();
  const summary = async () => (await inspectState(page)).state.pending.state.summary;
  let result = await summary();
  expect(result.showActor).toBe(false);
  await page.keyboard.down('s');
  for (let i = 0; i < 80 && !result.showActor; i++) {
    await advancePresentationFrame(page, 41);
    result = await summary();
    expect(result.speed).toBe(-40);
  }
  expect(result.showActor).toBe(true);
  expect((await diagnostic(page)).loading).toBe(false);
  await advancePresentationFrame(page, 41);
  const fast = await summary();
  expect(fast.actorY).toBe(result.actorY - 40);
  await page.locator('#game-canvas').screenshot({ path: info.outputPath('evaluation-actor-accelerated.png') });
  await page.keyboard.up('s');
  await ready(page);
  await advancePresentationFrame(page, 41);
  expect(await summary()).toMatchObject({ speed: -1, actorY: fast.actorY - 1 });
  expect(errors).toEqual([]);
});

test('the map shows the current school stage and employment title in the same status line', async ({ page }, info) => {
  const errors = await open(page);
  await freeze(page);
  for (const [save, life, label] of [
    ['map-park', { stage: 2, profession: -1 }, 'student'],
    ['map-social', { stage: 6, profession: 4, professionLevel: 1 }, 'employed'],
  ] as const) {
    await importScenario(page, save);
    expect((await diagnostic(page)).snapshot.life).toMatchObject(life);
    const canvas = page.locator('#game-canvas');
    const whitePixels = await canvas.evaluate((target: HTMLCanvasElement) => {
      const rgba = window.__gpuFrames.read(target).getImageData(545, 187, 83, 19).data;
      let count = 0;
      for (let i = 0; i < rgba.length; i += 4) {
        if (rgba[i] === 255 && rgba[i + 1] === 255 && rgba[i + 2] === 255) count++;
      }
      return count;
    });
    expect(whitePixels).toBeGreaterThan(40);
    await canvas.screenshot({ path: info.outputPath(`${label}-map-title.png`) });
  }
  expect(errors).toEqual([]);
});

test('a promoted career shows two star frames and the mastery art covers the map numbers', async ({ page }, info) => {
  test.setTimeout(240_000);
  const errors = await open(page);
  await freeze(page);
  await importScenario(page, 'payday-mastery');
  await control(page, '继续对话');
  const canvas = page.locator('#game-canvas');
  const state = async () => (await inspectState(page)).presentation.runtime;
  for (let i = 0; i < 350 && (await state()).sequence?.cues[0]?.kind !== 'mastered'; i++) {
    await advancePresentationFrame(page, 1000);
  }
  expect((await state()).sequence?.cues[0]?.kind).toBe('mastered');
  // The presentation clock is frozen. Wait for the GPU copy of this frame
  // to finish without stepping the game or tolerating different RGB values.
  await expect.poll(() => canvas.evaluate((target: HTMLCanvasElement) =>
    [...window.__gpuFrames.read(target).getImageData(330, 13, 1, 1).data].slice(0, 3)))
    .toEqual([107, 82, 41]);
  await canvas.screenshot({ path: info.outputPath('mastery-above-map-statistics.png') });
  expect((await diagnostic(page)).snapshot.life).toMatchObject({ profession: 0, professionLevel: 5 });
  const star = () => canvas.evaluate((target: HTMLCanvasElement) =>
    [...window.__gpuFrames.read(target).getImageData(534, 188, 20, 17).data]);
  const first = await star();
  await advancePresentationFrame(page, 251);
  await expect.poll(star).not.toEqual(first);
  await canvas.screenshot({ path: info.outputPath('mastered-map-title.png') });
  expect(errors).toEqual([]);
});

test('the career intro retains its clothing colors and an unavailable preview shows no decision buttons', async ({ page }, info) => {
  const errors = await open(page);
  await freeze(page);
  await importScenario(page, 'activity-native-career-select');
  const intro = async () => (await inspectState(page)).presentation.runtime.animations['native-career-intro'];
  for (let i = 0; i < 6 && (await intro())?.frame !== 2; i++) await advancePresentationFrame(page, 72);
  expect((await intro())?.frame).toBe(2);
  const canvas = page.locator('#game-canvas');
  expect(await canvas.evaluate((target: HTMLCanvasElement) =>
    [...window.__gpuFrames.read(target).getImageData(521, 275, 1, 1).data].slice(0, 3))).toEqual([132, 132, 115]);
  await canvas.screenshot({ path: info.outputPath('career-intro-colors.png') });
  await canvas.focus();
  await page.keyboard.down('Enter');
  await ready(page);
  await page.keyboard.up('Enter');
  await control(page, '医生');
  expect((await diagnostic(page)).controls.every(control => !['native-yes', 'native-no'].includes(control.id))).toBe(true);
  await canvas.screenshot({ path: info.outputPath('career-unavailable-preview.png') });
  expect(errors).toEqual([]);
});

test('the map buttons give visual feedback during dice movement without changing the action', async ({ page }, info) => {
  const errors = await open(page);
  await freeze(page);
  await importScenario(page, 'map-social');
  await control(page, '掷骰子');
  const pose = async () => {
    const runtime = (await inspectState(page)).presentation.runtime;
    const motion = runtime.motion ?? runtime.sequence?.cues[0]?.motion;
    return motion?.frames[motion.cursor];
  };
  await expect.poll(async () => Boolean(await pose())).toBe(true);
  const canvas = page.locator('#game-canvas');
  const crop = () => canvas.evaluate((target: HTMLCanvasElement) =>
    Array.from(window.__gpuFrames.read(target).getImageData(480, 247, 130, 30).data).join(','));
  await page.mouse.move(540, 235);
  await ready(page);
  const ordinary = await crop();
  const commands = (await diagnostic(page)).snapshot.lastSeq;
  await page.mouse.move(570, 259);
  await ready(page);
  const hovered = await crop();
  expect(hovered).not.toBe(ordinary);
  await page.mouse.down();
  await ready(page);
  expect(await crop()).not.toBe(hovered);
  await canvas.screenshot({ path: info.outputPath('map-dice-hud-feedback.png') });
  await page.mouse.up();
  expect((await diagnostic(page)).snapshot.lastSeq).toBe(commands);
  expect((await diagnostic(page)).controls.some(control => control.id === 'hud-0' && control.enabled)).toBe(false);
  expect(errors).toEqual([]);
});

test.beforeEach(async ({page}) => { await page.addInitScript({path:"tests/browser/gpu-probe.js"}); });
});
