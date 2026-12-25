// Real pointer/keyboard input; frame-time input only controls the original clock.
import { test, expect, type Page } from './reference';
import { readFileSync } from '../support/resources';
import { noMidSave, loadSelected, control, diagnostic, freeze, importScenario, inspectState, open, ready, scenario } from './helpers';
import { png, type Pixels } from './images';

interface RelationshipSnapshot {
  lastSeq: number;
  pending: { kind: string; state: { phase: string; clockMs: number; questionIndex: number; hoveredOffer: number | null } };
}
async function frames(page: Page): Promise<void> {
  await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
}
function thumbMask(resource: string): Array<[number, number]> {
  const manifest = JSON.parse(readFileSync('assets/manifest.json', 'utf8'));
  const object = manifest.objects.find((object: { sha256: string }) => object.sha256 === manifest.resources[resource].sha256);
  const bytes = readFileSync(object.path), width = bytes.readInt32LE(18), height = bytes.readInt32LE(22);
  expect([width, height, bytes.readUInt16LE(28)]).toEqual([10, 24, 8]);
  const points: Array<[number, number]> = [], offset = bytes.readUInt32LE(10), stride = Math.ceil(width / 4) * 4;
  for (let y = 0; y < height; y++) for (let x = 0; x < width; x++) {
    if (bytes[offset + (height - 1 - y) * stride + x] !== 1) points.push([x, y]);
  }
  expect(points.length).toBeGreaterThan(100);
  return points;
}
function thumbMismatches(actual: Pixels, initial: Pixels, x: number, initialX: number, y: number, mask: Array<[number, number]>): number {
  expect([actual.width, actual.height]).toEqual([640, 480]);
  return mask.filter(([dx, dy]) => {
    const a = ((y + dy) * actual.width + x + dx) * 4, b = ((y + dy) * initial.width + initialX + dx) * 4;
    return [0, 1, 2].some(channel => actual.rgba[a + channel] !== initial.rgba[b + channel]);
  }).length;
}
test.afterEach(async ({ page }) => {
  await expect(page.locator('#game-canvas')).toHaveAttribute('data-renderer', 'webgpu');
});
async function move(page: Page, x: number, y: number): Promise<void> {
  const canvas = await page.locator('#game-canvas').boundingBox();
  expect(canvas).not.toBeNull();
  // Invert Bevy's uniform letterboxed transform. Independent width/height
  // scaling misses 1px slider controls on a non-4:3 window (258 became 257).
  const scale = Math.min(canvas!.width / 640, canvas!.height / 480);
  const left = (canvas!.width - 640 * scale) / 2, top = (canvas!.height - 480 * scale) / 2;
  await page.mouse.move(canvas!.x + left + (Math.floor(x) + 0.5) * scale, canvas!.y + top + (Math.floor(y) + 0.5) * scale);
  await frames(page);
}
async function stored(page: Page, store: 'settings' | 'saves', key: string): Promise<unknown> {
  return page.evaluate(({ store, key }) => new Promise((resolve, reject) => {
    const opening = indexedDB.open('virtual-life-bevy', 3);
    opening.onerror = () => reject(opening.error);
    opening.onsuccess = () => {
      const db = opening.result, reading = db.transaction(store).objectStore(store).get(key);
      reading.onsuccess = () => { db.close(); resolve(reading.result); };
      reading.onerror = () => reject(reading.error);
    };
  }), { store, key });
}
async function openVolume(page: Page): Promise<void> {
  if((await diagnostic(page)).screen==='Menu'){await control(page,'继续游戏');await loadSelected(page);}
  await control(page, '系统操作');
  await expect.poll(async () => (await diagnostic(page)).screen).toBe('Options');
  await control(page, '音量设置');
  await expect.poll(async () => (await diagnostic(page)).controls.filter(control => control.enabled && control.id.startsWith('volume-')).length).toBe(155);
  // The volume page introduces its background, track and thumb after release.
  // A fixed number of RAFs does not acknowledge their foreground asset loads.
  await ready(page);
}
async function relationship(page: Page): Promise<RelationshipSnapshot> {
  return (await diagnostic(page)).snapshot as unknown as RelationshipSnapshot;
}
async function enterQuestion(page: Page): Promise<void> {
  await importScenario(page, 'relationship');
  const beforeMeet = await relationship(page);
  await control(page, '结识新朋友');
  await expect.poll(async () => {
    const state = await relationship(page);
    return { sequence: state.lastSeq, phase: state.pending.state.phase };
  }).toEqual({ sequence: beforeMeet.lastSeq + 1, phase: 'meet' });
  // Meet introduces portraits and the board. Wait for their foreground loads
  // before supplying a single clock frame: loading consumes manual time as 0.
  await ready(page);
  const candidate = (await diagnostic(page)).controls.find(control => control.id === 'relationship-offer-0' && control.enabled);
  expect(candidate).toBeDefined();
  await move(page, candidate!.bounds.x + candidate!.bounds.width / 2, candidate!.bounds.y + candidate!.bounds.height / 2);
  await ready(page);
  const beforeHover = await relationship(page);
  // Original introductions consume their RNG when hovered in a visible frame.
  await page.evaluate(() => window.__virtualLifeBevy!.input!({ frameMs: 1 }));
  await expect.poll(async () => (await relationship(page)).lastSeq).toBe(beforeHover.lastSeq + 1);
  expect((await relationship(page)).pending.state).toMatchObject({ hoveredOffer: 0, clockMs: beforeHover.pending.state.clockMs + 1 });
  await control(page, '选择第 1 位人物');
  await expect.poll(async () => (await relationship(page)).pending.state.phase).toBe('question');
  expect((await relationship(page)).pending.state.questionIndex).toBe(0);
}

test('original system slider follows held pointer and persists its exact native travel', async ({ page }, info) => {
  test.setTimeout(180_000);
  await page.setViewportSize({ width: 640, height: 480 });
  const errors = await open(page); await freeze(page);
  await importScenario(page,'map-seed-1');
  const domain = (await diagnostic(page)).snapshot;
  await openVolume(page);
  await move(page, 620, 450);
  expect((await inspectState(page)).presentation.volume).toBe(50);
  const initial = png(await page.locator('#game-canvas').screenshot());
  const mask = thumbMask('install/bmp/pm06e02_1.bmp');
  // 0045A6D0 polls the held pointer every frame, even when the press began
  // outside the slider; entering its track must immediately set the volume.
  await move(page, 200, 100); await page.mouse.down(); await frames(page);
  await move(page, 258, 230);
  await expect.poll(() => stored(page, 'settings', 'volume')).toBe(17);
  await move(page, 343, 230);
  await expect.poll(() => stored(page, 'settings', 'volume')).toBe(75);
  await move(page, 343, 100);
  expect(await stored(page, 'settings', 'volume')).toBe(75);
  const rawThumb = png(await page.locator('#game-canvas').screenshot({ path: info.outputPath('volume-raw-pixel-343.png') }));
  expect(thumbMismatches(rawThumb, initial, 343, 305, 218, mask)).toBe(0);
  expect(thumbMismatches(rawThumb, initial, 341, 305, 218, mask), 'Native raw position must not be rounded back from 75 percent').toBeGreaterThan(0);
  await move(page, 280, 218); // 004599E0 excludes the top boundary.
  expect(await stored(page, 'settings', 'volume')).toBe(75);
  await move(page, 378, 230);
  await expect.poll(() => stored(page, 'settings', 'volume')).toBe(100);
  await page.mouse.up(); await frames(page);
  expect(await stored(page, 'settings', 'volume')).toBe(100);
  expect((await diagnostic(page)).snapshot).toEqual(domain);
  await page.screenshot({ path: info.outputPath('original-volume-slider.png') });
  await page.reload(); await ready(page); await freeze(page);
  expect(await stored(page, 'settings', 'volume')).toBe(100);
  await openVolume(page);
  await page.screenshot({ path: info.outputPath('original-volume-restored.png') });
  expect(errors).toEqual([]);
});

test('main options volume retains held raw pixels and resets to saved percentage on reentry', async ({ page }, info) => {
  await page.setViewportSize({ width: 640, height: 480 });
  const errors = await open(page); await freeze(page);
  await control(page, '游戏选项'); await move(page, 620, 450);
  const initial = png(await page.locator('#game-canvas').screenshot());
  const mask = thumbMask('install/bmp/pm0503.bmp');
  await move(page, 350, 326);
  await page.locator('#game-canvas').evaluate(canvas => {
    const box = canvas.getBoundingClientRect();
    for (const [type, buttons] of [['pointerdown', 1], ['pointerup', 0]] as const) {
      canvas.dispatchEvent(new PointerEvent(type, {
        pointerId: 1, isPrimary: true, pointerType: 'mouse', button: 0, buttons, bubbles: true,
        clientX: box.left + 350, clientY: box.top + 326,
      }));
    }
    window.__virtualLifeBevy?.input?.({ frameMs: 1 });
  });
  await frames(page);
  const afterTap = (await inspectState(page)).presentation;
  expect(afterTap.volume).toBe(50);
  expect(afterTap.runtime.volume_thumb_pixel).toBeUndefined();
  await move(page, 200, 100); await page.mouse.down(); await frames(page);
  await move(page, 357, 327);
  await expect.poll(() => stored(page, 'settings', 'volume')).toBe(76);
  await move(page, 620, 450); await page.mouse.up(); await ready(page);
  const raw = png(await page.locator('#game-canvas').screenshot({ path: info.outputPath('main-volume-raw-pixel-357.png') }));
  expect(thumbMismatches(raw, initial, 357, 319, 315, mask)).toBe(0);
  expect(thumbMismatches(raw, initial, 356, 319, 315, mask)).toBeGreaterThan(0);
  await control(page, '返回'); await control(page, '游戏选项'); await move(page, 620, 450);
  const restored = png(await page.locator('#game-canvas').screenshot({ path: info.outputPath('main-volume-reopened-percentage.png') }));
  expect(thumbMismatches(restored, initial, 356, 319, 315, mask)).toBe(0);
  expect((await inspectState(page)).presentation.runtime.volume_thumb_pixel).toBeUndefined();
  expect(errors).toEqual([]);
});

test.describe('volume touch ownership', () => {
  test.use({ hasTouch: true, viewport: { width: 640, height: 480 } });
  test('volume capture cannot survive leaving and reentering the same options subpage', async ({ page, context }, info) => {
    const errors = await open(page); await freeze(page); await importScenario(page, 'map-seed-1');
    const domain = (await inspectState(page)).state;
    await openVolume(page);
    // Exercise a prior round trip as well. Scene asset retention can still
    // trigger loading, which independently clears existing touch captures.
    await control(page, '返回'); await control(page, '音量设置'); await ready(page);
    const cdp = await context.newCDPSession(page);
    const canvas = (await page.locator('#game-canvas').boundingBox())!;
    const point = (id: number, x: number, y: number) => ({ id, x: canvas.x + x, y: canvas.y + y });
    const held = point(7, 258.5, 230.5);
    const tap = async (label: string) => {
      const target = (await diagnostic(page)).controls.find(control => control.enabled && control.label === label)!;
      expect(target, label).toBeDefined();
      const tapped = point(8, target.bounds.x + target.bounds.width / 2, target.bounds.y + target.bounds.height / 2);
      await cdp.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [held, tapped] }); await ready(page);
      // Chromium names the released contact, rather than the remaining one.
      await cdp.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [tapped] }); await ready(page);
    };
    await cdp.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [held] }); await ready(page);
    await expect.poll(() => stored(page, 'settings', 'volume')).toBe(17);
    await tap('返回');
    expect((await inspectState(page)).presentation.profile._optionsPage).toBe('menu');
    await tap('音量设置');
    expect((await inspectState(page)).presentation.profile._optionsPage).toBe('volume');
    await cdp.send('Input.dispatchTouchEvent', { type: 'touchMove', touchPoints: [point(7, 378.5, 230.5)] }); await ready(page);
    expect(await stored(page, 'settings', 'volume')).toBe(17);
    await cdp.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] }); await ready(page);
    await cdp.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [point(7, 378.5, 230.5)] }); await ready(page);
    await expect.poll(() => stored(page, 'settings', 'volume')).toBe(100);
    await cdp.send('Input.dispatchTouchEvent', { type: 'touchCancel', touchPoints: [] }); await ready(page);
    expect((await inspectState(page)).state).toEqual(domain);
    await page.screenshot({ path: info.outputPath('volume-new-touch-after-reentry.png') });
    expect(errors).toEqual([]);
  });
});

test('relationship answers keep click selection while extra save shortcuts are ignored and accept original A B C keys', async ({ page }, info) => {
  test.setTimeout(180_000);
  const fixture = JSON.parse(readFileSync(scenario('relationship'), 'utf8')) as { payload: string };
  const initialRngDraws = JSON.parse(fixture.payload).state.rng.draws as number;
  const errors = await open(page); await freeze(page); await enterQuestion(page);
  const first = await relationship(page);
  const choice = (await diagnostic(page)).controls.find(control => control.id === 'relationship-answer-1');
  expect(choice).toBeDefined();
  await control(page, choice!.label);
  expect(await relationship(page)).toEqual(first);
  const inspected=await noMidSave(page);
  expect(inspected.presentation.profile._relationshipAnswer).toBe(1);
  expect(inspected.state.rng.draws).toBe(initialRngDraws + 4);
  expect(await relationship(page)).toEqual(first);
  await page.screenshot({ path: info.outputPath('relationship-selection-restored.png') });
  const selected = (await diagnostic(page)).controls.find(control => control.id === 'relationship-answer-1');
  await control(page, selected!.label);
  await expect.poll(async () => (await relationship(page)).pending.state.questionIndex).toBe(1);
  expect((await relationship(page)).lastSeq).toBe(first.lastSeq + 1);
  for (const key of ['a', 'b', 'c']) {
    await enterQuestion(page);
    const before = await relationship(page);
    // The native poll reads only the final buffered event. Keep a real press
    // until sampled; an instantaneous down/up may expose only the release.
    await page.keyboard.down(key);
    try {
      await expect.poll(async () => (await relationship(page)).pending.state.questionIndex).toBe(1);
    } finally {
      await page.keyboard.up(key);
    }
    await ready(page);
    expect((await relationship(page)).pending.state.questionIndex).toBe(1);
    expect((await relationship(page)).lastSeq).toBe(before.lastSeq + 1);
  }
  expect(errors).toEqual([]);
});

test('relationship rapid double release submits an unselected answer exactly once', async ({ page }, info) => {
  const errors = await open(page); await freeze(page); await enterQuestion(page);
  const before = await relationship(page);
  const answer = (await diagnostic(page)).controls.find(c => c.id === 'relationship-answer-1');
  expect(answer).toBeDefined();
  await move(page, answer!.bounds.x + answer!.bounds.width / 2, answer!.bounds.y + answer!.bounds.height / 2);
  const canvas = await page.locator('#game-canvas').boundingBox();
  const scale = Math.min(canvas!.width / 640, canvas!.height / 480);
  const x = canvas!.x + (canvas!.width - 640 * scale) / 2 + (answer!.bounds.x + 200) * scale;
  const y = canvas!.y + (canvas!.height - 480 * scale) / 2 + (answer!.bounds.y + 8) * scale;
  await page.evaluate(() => {
    const observation = { running: true, frame: 0, events: [] as { type: string; detail: number; frame: number; x: number; y: number }[] };
    (window as any).__relationshipPointerObservation = observation;
    const advance = () => { observation.frame++; if (observation.running) requestAnimationFrame(advance); };
    requestAnimationFrame(advance);
    for (const type of ['mousedown', 'mouseup', 'dblclick']) window.addEventListener(type, event => {
      const mouse = event as MouseEvent;
      observation.events.push({ type, detail: mouse.detail, frame: observation.frame, x: mouse.clientX, y: mouse.clientY });
    }, { capture: true, passive: true });
  });
  await page.mouse.dblclick(x, y, { delay: 1 });
  await ready(page);
  const input = await page.evaluate(() => {
    const observation = (window as any).__relationshipPointerObservation;
    observation.running = false; return observation.events;
  });
  await info.attach('rapid-pointer-events.json', { body: JSON.stringify(input), contentType: 'application/json' });
  expect(input.filter((event: { type: string }) => event.type === 'mouseup')).toHaveLength(2);
  expect((await relationship(page)).pending.state.questionIndex).toBe(1);
  expect((await relationship(page)).lastSeq).toBe(before.lastSeq + 1);
  await page.evaluate(() => window.__virtualLifeBevy!.input!({ frameMs: 1 })); await ready(page);
  expect((await inspectState(page)).presentation.profile._relationshipAnswer).toBe(0);
  expect(errors).toEqual([]);
});
