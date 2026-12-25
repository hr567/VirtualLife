// Browser plugin is unavailable. Use real pointer events; the inspection API
// only reads state. A manual clock keeps the five-second preview reviewable.
import { test, expect, type Page } from './reference';
import { readFileSync } from '../support/resources';
import { control, diagnostic, freeze, importScenario, inspectState, open as openGame, ready } from './helpers';

test.use({ viewport: { width: 640, height: 480 } });
async function tick(page: Page, milliseconds = 115): Promise<void> {
  await ready(page);
  const before = (await inspectState(page)).presentation;
  await page.evaluate(frameMs => window.__virtualLifeBevy!.input!({ frameMs }), milliseconds);
  // Browser RAFs do not acknowledge a software-rendered Bevy update. Wait for
  // this exact step before another request can overwrite the pending delta.
  await expect.poll(async () => {
    const current = (await inspectState(page)).presentation;
    return { time: current.time_ms, frame: current.runtime.frame_number };
  }).toEqual({ time: before.time_ms + milliseconds, frame: before.runtime.frame_number + 1 });
  await ready(page);
}

async function arrow(page: Page, delta: number): Promise<void> {
  const target = (await diagnostic(page)).controls.find(c => c.id === `allocation-intelligence-${delta}`)!;
  const { x, y, width, height } = target.bounds;
  await page.mouse.move(x + width / 2, y + height / 2);
  await page.mouse.down();
  await tick(page, 1);
  await page.mouse.up();
  await ready(page);
}

for (const phase of ['preview', 'allocate']) {
  test('allocation ' + phase + ' retains both animated confirmation states through hover and accepts release', async ({ page }, info) => {
    const errors = await openGame(page); await freeze(page); await importScenario(page, 'activity-native-allocation-preview');
    page.on('console', message => { if (message.type() === 'error') errors.push(message.text()); });
    await expect(page.locator('#game-canvas')).toHaveAttribute('data-renderer', 'webgpu');
    if (phase === 'allocate') {
      await control(page, '确定');
      await control(page, '自动分配');
    }
    const clocks = async () => {
      const all = (await inspectState(page)).presentation.runtime.animations;
      return [all['allocation-confirm-' + phase + '-0'], all['allocation-confirm-' + phase + '-1']];
    };
    // The first visible FLC call decodes frame zero. Establish an observed,
    // nonzero baseline with a bounded number of acknowledged visible frames.
    for (let attempt = 0; attempt < 4; attempt++) {
      await tick(page);
      if ((await clocks())[0]?.frame > 0) break;
    }
    const before = await inspectState(page), beforeSnapshot = (await diagnostic(page)).snapshot;
    const initialFrames = [0, 1].map(index => before.presentation.runtime.animations['allocation-confirm-' + phase + '-' + index].frame as number);
    expect(initialFrames[0]).toBeGreaterThan(0); expect(initialFrames[0]).toBe(initialFrames[1]);
    const selected = (await diagnostic(page)).controls.find(c => c.id === 'allocation-confirm' && c.enabled);
    expect(selected).toBeDefined();
    const box = (await page.locator('#game-canvas').boundingBox())!;
    const point = { x: box.x + (selected!.bounds.x + selected!.bounds.width / 2) * box.width / 640,
      y: box.y + (selected!.bounds.y + selected!.bounds.height / 2) * box.height / 480 };
    await page.mouse.move(box.x + 639 * box.width / 640, box.y + 479 * box.height / 480); await ready(page);
    const sampling = page.evaluate(async () => {
      const samples: { loading: boolean; enabled: boolean }[] = []; const start = performance.now();
      do {
        const state = window.__virtualLifeBevy!.diagnostics;
        samples.push({ loading: state.loading, enabled: state.controls.some(c => c.id === 'allocation-confirm' && c.enabled) });
        await new Promise(requestAnimationFrame);
      } while (performance.now() - start < 600);
      return samples;
    });
    await page.mouse.move(point.x, point.y);
    const samples = await sampling;
    expect(samples.length).toBeGreaterThan(1);
    expect(samples.filter(sample => sample.loading || !sample.enabled)).toEqual([]);
    expect((await inspectState(page)).presentation.hover).toBe('allocation-confirm');
    expect((await clocks()).map(clock => clock.frame)).toEqual(initialFrames);
    await tick(page);
    expect((await clocks()).map(clock => clock.frame)).toEqual(initialFrames.map(frame => (frame + 1) % 5));
    await page.mouse.move(box.x + 639 * box.width / 640, box.y + 479 * box.height / 480); await ready(page);
    await tick(page);
    expect((await clocks()).map(clock => clock.frame)).toEqual(initialFrames.map(frame => (frame + 2) % 5));
    await page.mouse.move(point.x, point.y); await ready(page);
    expect((await clocks()).map(clock => clock.frame)).toEqual(initialFrames.map(frame => (frame + 2) % 5));
    expect((await inspectState(page)).state).toEqual(before.state);
    await page.screenshot({ path: info.outputPath('allocation-' + phase + '-hover.png') });
    await page.keyboard.down('Enter');
    try {
      await ready(page);
      const unchanged = await inspectState(page);
      expect(unchanged.presentation.profile._allocation.phase).toBe(phase);
      expect(unchanged.state).toEqual(before.state);
    } finally {
      await page.keyboard.up('Enter');
    }
    await page.mouse.down();
    await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
    await page.mouse.up(); await ready(page);
    if (phase === 'preview') {
      expect((await inspectState(page)).presentation.profile._allocation.phase).toBe('allocate');
      expect((await inspectState(page)).state).toEqual(before.state);
    } else {
      const after = (await diagnostic(page)).snapshot;
      expect((after.pending as { kind?: string } | null)?.kind).not.toBe('allocation');
      expect(after.lastSeq).toBe(Number(beforeSnapshot.lastSeq) + 1);
    }
    expect(errors).toEqual([]);
  });
}

test('disabled allocation confirmation holds its current frame until the next enabled loop', async ({ page }) => {
  const errors = await openGame(page); await freeze(page);
  await importScenario(page, 'activity-native-allocation-preview');
  await control(page, '确定');
  await page.mouse.move(5.5, 5.5);
  await ready(page);
  const enabled = async () => (await diagnostic(page)).controls.find(c => c.id === 'allocation-confirm')?.enabled;
  const confirmation = async () => Buffer.from(await page.locator('#game-canvas').evaluate((canvas: HTMLCanvasElement) =>
    Array.from(window.__gpuFrames.read(canvas).getImageData(326, 300, 62, 62).data)));
  const first = await confirmation();
  expect(await enabled()).toBe(false);
  for (let i = 0; i < 4; i++) {
    await tick(page);
    expect(await enabled()).toBe(false);
    expect(first.equals(await confirmation())).toBe(true);
  }

  await control(page, '自动分配');
  expect(await enabled()).toBe(true);
  await tick(page, 1);
  expect(first.equals(await confirmation())).toBe(true);
  await tick(page, 114);
  expect(first.equals(await confirmation())).toBe(true);
  await tick(page, 1);
  const second = await confirmation();
  expect(second.equals(first)).toBe(false);

  await arrow(page, -1);
  expect(await enabled()).toBe(false);
  await tick(page, 345);
  expect(second.equals(await confirmation())).toBe(true);
  await arrow(page, 1);
  expect(await enabled()).toBe(true);
  await tick(page, 1);
  const clocks = (await inspectState(page)).presentation.runtime.animations;
  expect(clocks['allocation-confirm-allocate-0'].frame).toBe(2);
  expect(clocks['allocation-confirm-allocate-1'].frame).toBe(2);
  expect(errors).toEqual([]);
});

test('allocation arrows repeat from sampled holds and ignore a tap between polls', async ({ page }) => {
  const errors = await openGame(page); await freeze(page);
  await importScenario(page, 'activity-native-allocation-preview');
  await control(page, '确定');
  const allocated = async () => (await inspectState(page)).presentation.allocations.intelligence;
  await page.mouse.move(248.5, 146.5);
  await tick(page, 1);
  await page.locator('#game-canvas').evaluate(canvas => {
    for (const type of ['pointerdown', 'pointerup']) {
      canvas.dispatchEvent(new PointerEvent(type, {
        pointerType: 'mouse', button: 0, buttons: type === 'pointerdown' ? 1 : 0,
        clientX: 248.5, clientY: 146.5, bubbles: true,
      }));
    }
  });
  await tick(page, 1);
  expect(await allocated()).toBe(0);
  await page.mouse.down(); await tick(page, 1);
  expect(await allocated()).toBe(1);
  await tick(page, 1);
  expect(await allocated()).toBe(2);
  await page.mouse.up(); await ready(page);
  expect(await allocated()).toBe(3);
  await tick(page, 1);
  expect(await allocated()).toBe(3);
  expect(errors).toEqual([]);
});

test.describe('allocation background loading', () => {
  test.use({ serviceWorkers: 'block' });

  test('allocation keeps the complete preview until the new panel is ready', async ({ page }, info) => {
    const manifest = JSON.parse(readFileSync('assets/manifest.json', 'utf8')) as {
      resources: Record<string, { sha256: string }>;
      objects: { sha256: string; path: string }[];
    };
    const hash = manifest.resources['install/bmp/pm0mb01.bmp']!.sha256;
    const object = manifest.objects.find(entry => entry.sha256 === hash)!;
    const match = (url: URL) => url.pathname.endsWith('/' + object.path);
    let requested = false;
    let release!: () => void;
    const gate = new Promise<void>(resolve => { release = resolve; });
    await page.route(match, async route => {
      requested = true;
      await gate;
      await route.continue();
    });
    try {
      const errors = await openGame(page); await freeze(page);
      await importScenario(page, 'activity-native-allocation-preview');
      const canvas = page.locator('#game-canvas');
      const panelPixel = () => canvas.evaluate((element: HTMLCanvasElement) =>
        Array.from(window.__gpuFrames.read(element).getImageData(199, 100, 1, 1).data).slice(0, 3));
      const confirm = (await diagnostic(page)).controls.find(control => control.id === 'allocation-confirm')!;
      const { x, y, width, height } = confirm.bounds;
      const buttonEdge = async () => Buffer.from(await canvas.evaluate((element: HTMLCanvasElement, { x, y, height }) =>
        Array.from(window.__gpuFrames.read(element).getImageData(x, y, 20, height).data), { x, y, height }));
      const before = (await inspectState(page)).state;
      expect(await panelPixel()).toEqual([222, 107, 41]);
      await page.mouse.move(x + width / 2, y + height / 2);
      await ready(page);
      const beforeButton = await buttonEdge();
      await control(page, '确定', false);
      await expect.poll(() => requested).toBe(true);
      await expect.poll(async () => (await diagnostic(page)).loading).toBe(true);
      await expect.poll(async () => (await inspectState(page)).presentation.profile._allocation.phase).toBe('allocate');
      const waiting = await panelPixel();
      expect((await buttonEdge()).equals(beforeButton)).toBe(true);
      await canvas.screenshot({ path: info.outputPath('allocation-waiting.png') });

      release();
      await ready(page);
      expect(await panelPixel()).toEqual([255, 255, 206]);
      await canvas.screenshot({ path: info.outputPath('allocation-ready.png') });
      expect(waiting).toEqual([222, 107, 41]);
      expect((await inspectState(page)).state).toEqual(before);
      expect(errors).toEqual([]);
    } finally {
      release();
      await page.unrouteAll({ behavior: 'wait' });
    }
  });
});


test.beforeEach(async ({page}) => { await page.addInitScript({path:"tests/browser/gpu-probe.js"}); });
