// Browser plugin not available. Exercise original input semantics with real
// pointer/keyboard events; inspection is read-only and never changes game state.
import { test, expect, type Page } from '@playwright/test';
import { readFileSync } from 'node:fs';
import { advancePresentationFrame, control, create, diagnostic, freeze, importScenario, inspectState, loadSelected, open as openGame, openSaves, ready, saveSelected, setMapFps, waitForSaveReturn } from './helpers';
import { bmp, differingPixels, keyedBmp, png, type Pixels } from './images';

test.use({ viewport: { width: 640, height: 480 } });

type GameKey = readonly [code: string, down: boolean];
type FireHands = readonly [gauge: number, hand: boolean, bodyRest: number, mouseArmed: boolean];

async function minigameKeyPoll(page: Page, keys: readonly GameKey[], frameMs = 1) {
  const before = (await inspectState(page)).state;
  await page.locator('#game-canvas').evaluate((canvas, { keys, frameMs }) => {
    for (const [code, down] of keys) {
      canvas.dispatchEvent(new KeyboardEvent(down ? 'keydown' : 'keyup', { code, bubbles: true }));
    }
    window.__virtualLifeBevy!.input!({ frameMs });
  }, { keys, frameMs });
  await expect.poll(async () => (await inspectState(page)).state.pending.state.clockMs)
    .toBe(before.pending.state.clockMs + frameMs);
  return { before, after: (await inspectState(page)).state };
}

async function firePoll(page: Page, expected: FireHands, keys: readonly GameKey[] = []) {
  const { before, after } = await minigameKeyPoll(page, keys);
  const { gauge, hand, bodyRest, mouseArmed } = after.pending.state;
  expect([gauge, hand, bodyRest, mouseArmed]).toEqual(expected);
  expect(after.rng).toEqual(before.rng);
}

test('fire polls physical mouse buttons without using the pointer position', async ({ page }) => {
  const errors = await open(page);
  await freeze(page);
  await importScenario(page, 'activity-minigame-fire-playing');
  await ready(page);
  await page.mouse.move(32, 45);
  await page.mouse.down({ button: 'left' });
  await firePoll(page, [10, true, 1, false]);
  await page.mouse.move(428, 210);
  await firePoll(page, [10, true, 1, false]);
  await page.mouse.down({ button: 'right' });
  await firePoll(page, [10, true, 1, false]);
  await page.mouse.up({ button: 'left' });
  await firePoll(page, [20, false, 2, false]);
  await firePoll(page, [20, false, 2, false]);
  await page.mouse.up({ button: 'right' });
  await firePoll(page, [20, false, 0, true]);
  await page.mouse.down({ button: 'left' });
  await firePoll(page, [30, true, 1, false]);
  await page.mouse.up({ button: 'left' });
  expect(errors).toEqual([]);
});

test('fire gives the last native key record priority over held mouse buttons', async ({ page }) => {
  const errors = await open(page);
  await freeze(page);
  await importScenario(page, 'activity-minigame-fire-playing');
  await ready(page);
  await page.locator('#game-canvas').focus();
  await firePoll(page, [0, false, 0, true], [['ArrowLeft', true], ['ArrowRight', true]]);
  await firePoll(page, [0, false, 0, true], [['ArrowRight', false]]);
  await page.mouse.move(32, 45);
  await page.mouse.down({ button: 'left' });
  await firePoll(page, [0, false, 0, true], [['Space', true]]);
  await firePoll(page, [10, true, 1, false], [['KeyP', true]]);
  await firePoll(page, [20, false, 2, false], [['ArrowRight', true]]);
  await firePoll(page, [20, false, 2, false], [['ArrowLeft', true], ['F1', true]]);
  await firePoll(page, [20, false, 2, false], [['Escape', false]]);
  await firePoll(page, [30, true, 1, false]);
  await page.mouse.up({ button: 'left' });
  expect(errors).toEqual([]);
});

for (const game of ['fist', 'firebee'] as const) {
  test(`${game} reads held directions and only the last firing key record`, async ({ page }) => {
    const errors = await open(page);
    await freeze(page);
    await importScenario(page, `activity-minigame-${game}-playing`);
    await ready(page);
    await page.locator('#game-canvas').focus();
    const at = (await inspectState(page)).state.pending.state.playerX;
    const left = (await minigameKeyPoll(page, [
      ['ArrowLeft', true], ['Space', true], ['KeyQ', true],
    ])).after.pending.state;
    expect(left.playerX).toBe(at - 2);
    if (game === 'fist') expect(left.strikeFrame).toBe(-1);
    else expect(left.playerShots).toHaveLength(0);

    const right = (await minigameKeyPoll(page, [
      ['ArrowLeft', false], ['ArrowRight', true], ['Space', false], ['KeyQ', true],
    ])).after.pending.state;
    expect(right.playerX).toBe(at);
    if (game === 'fist') expect(right.playerState).toBe(0);
    else expect(right.playerShots).toHaveLength(0);

    const attack = (await minigameKeyPoll(page, [
      ['ArrowRight', false], ['KeyQ', true], ['Space', true],
    ])).after.pending.state;
    expect(attack.playerX).toBe(at);
    if (game === 'fist') {
      expect(attack.playerState).toBe(3);
    } else {
      expect(attack.playerShots).toHaveLength(1);
      const next = (await minigameKeyPoll(page, [['Space', false], ['Space', true]])).after.pending.state;
      expect(next.playerShots).toHaveLength(2);
    }
    expect(errors).toEqual([]);
  });
}

test('gas only throws when Space or Enter release is the last key record', async ({ page }) => {
  const errors = await open(page);
  await freeze(page);
  await importScenario(page, 'activity-minigame-gas-playing');
  await ready(page);
  await page.locator('#game-canvas').focus();
  await page.keyboard.down('Space');
  const suppressed = await minigameKeyPoll(page, [['Space', false], ['KeyQ', true]]);
  expect(suppressed.after.pending.state.phase).toBe('playing');
  expect(suppressed.after.pending.state.attempts).toBe(suppressed.before.pending.state.attempts);
  await page.keyboard.down('Enter');
  const accepted = await minigameKeyPoll(page, [['KeyQ', true], ['Enter', false]]);
  expect(accepted.after.pending.state.phase).toBe('miss');
  expect(errors).toEqual([]);
});

test('spirit slots uses the last input record and finishes spinning before slowing', async ({ page }) => {
  const errors = await open(page);
  await freeze(page);
  await importScenario(page, 'activity-minigame-spirit-slots-spinning');
  await ready(page);
  await page.locator('#game-canvas').focus();
  const suppressed = await minigameKeyPoll(page, [['Enter', true], ['KeyQ', true]]);
  expect(suppressed.after.pending.state.phase).toBe('spinning');
  expect(suppressed.after.rng).toEqual(suppressed.before.rng);
  await minigameKeyPoll(page, [], 111 - suppressed.after.pending.state.clockMs);
  const accepted = await minigameKeyPoll(page, [['KeyQ', true], ['Space', true]], 1);
  expect(accepted.after.pending.state.phase).toBe('stopping');
  expect(accepted.after.pending.state).toMatchObject({ clockMs: 112, changes: 0, delay: 0 });
  expect(accepted.after.pending.state.digits.map((digit: { value: number }) => digit.value)).toEqual([5, 8, 4, 2]);
  expect(accepted.after.pending.state.digits.map((digit: { interval: number }) => digit.interval)).toEqual([40, 40, 40, 40]);
  expect(accepted.after.rng).toEqual({ draws: accepted.before.rng.draws + 1, state: 1817207833 });
  const next = (await minigameKeyPoll(page, [], 11)).after;
  expect(next.pending.state).toMatchObject({ clockMs: 123, changes: 0, delay: 0 });
  expect(next.pending.state.digits).toEqual(accepted.after.pending.state.digits);
  expect(errors).toEqual([]);
});

test('minigame reward reads Escape release only as the last key record', async ({ page }) => {
  const errors = await open(page);
  await freeze(page);
  await importScenario(page, 'activity-minigame-gas-reward');
  await ready(page);
  let state = (await inspectState(page)).state;
  const { value, remainingDelta } = state.pending.state.reward;
  // The first 10-point pulse must leave a partial amount for Escape.
  expect(remainingDelta).toBeGreaterThan(10);
  expect(remainingDelta).toBeLessThan(20);
  for (let i = 0; i < 6 && state.pending.state.reward.valuePhase !== 2; i++) {
    state = (await minigameKeyPoll(page, [], state.pending.state.reward.valuePhase === 0 ? 1 : 1601)).after;
  }
  expect(state.pending.state.reward).toMatchObject({ valuePhase: 2, value, remainingDelta });
  const nextRng = (Math.imul(state.rng.state, 214013) + 2531011) >>> 0;
  const covered = (await minigameKeyPoll(page, [['Escape', false], ['KeyQ', true]], 11)).after;
  expect(covered.pending.state.reward).toMatchObject({ valuePhase: 2, value: value + 10,
    remainingDelta: remainingDelta - 10, valueUnits: ((nextRng >>> 16) & 0x7fff) % 10 });
  expect(covered.rng).toEqual({ draws: state.rng.draws + 1, state: nextRng });
  const skipped = (await minigameKeyPoll(page, [['KeyQ', true], ['Escape', false]], 11)).after;
  expect(skipped.pending.state.reward).toMatchObject({ valuePhase: 3, value: value + remainingDelta, increment: 0 });
  expect(skipped.rng).toEqual(covered.rng);
  expect(errors).toEqual([]);
});

test('inventory confirmation accepts original Y N while Escape only closes the confirmation', async ({ page }, info) => {
  const errors = await open(page);
  await freeze(page);
  await importScenario(page, 'inventory');
  await page.locator('#game-canvas').focus();
  const initial = await inspectState(page);
  await page.keyboard.press('Escape');
  await ready(page);
  expect((await inspectState(page)).state).toEqual(initial.state);
  for (const cancel of ['n', 'Escape']) {
    await control(page, '丢弃选中道具');
    expect((await diagnostic(page)).controls.some(c => c.id === 'inventory-confirm-no' && c.enabled)).toBe(true);
    const dialog = await inspectState(page);
    await page.keyboard.down(cancel);
    await ready(page);
    expect((await diagnostic(page)).controls.some(c => c.id === 'inventory-confirm-no')).toBe(false);
    const cancelled = await inspectState(page);
    expect(cancelled.state.inventory).toEqual(initial.state.inventory);
    expect(cancelled.state.lastSeq).toBe(dialog.state.lastSeq + 1);
    await page.keyboard.up(cancel);
    await ready(page);
    expect((await inspectState(page)).state.lastSeq).toBe(cancelled.state.lastSeq);
  }
  for (const confirm of ['y', 'Enter']) {
    const before = await inspectState(page);
    const selected = before.state.pending.state.entries[before.state.pending.state.selectedIndex].id;
    await control(page, '丢弃选中道具');
    await page.keyboard.down(confirm);
    await ready(page);
    const dropped = await inspectState(page);
    expect(dropped.state.pending.state.confirmDrop).toBe(false);
    expect(dropped.state.inventory.ordinary[selected]).toBe(before.state.inventory.ordinary[selected] - 1);
    await page.keyboard.up(confirm);
    await ready(page);
    expect((await inspectState(page)).state.inventory).toEqual(dropped.state.inventory);
  }
  await page.screenshot({ path: info.outputPath('inventory-keyboard-confirmation.png') });
  await control(page, '返回地图');
  expect((await diagnostic(page)).snapshot.pending).toBeNull();
  expect(errors).toEqual([]);
});

test('status and its lists use the original pointer Back without an extra Escape shortcut', async ({ page }, info) => {
  const errors = await open(page);
  await freeze(page);
  await importScenario(page, 'status');
  for (const label of [null, '职业记录', '技能一览']) {
    if (label) await control(page, label);
    const before = await inspectState(page);
    await page.locator('#game-canvas').focus();
    await page.keyboard.press('Escape');
    await ready(page);
    expect((await inspectState(page)).state).toEqual(before.state);
    const back = (await diagnostic(page)).controls.find(c => c.id === 'panel-back' && c.enabled);
    expect(back).toBeDefined();
    if (label) {
      await control(page, back!.label);
      expect((await inspectState(page)).state.pending.state.page).toBe('overview');
    }
  }
  await page.screenshot({ path: info.outputPath('status-original-pointer-back.png') });
  await control(page, (await diagnostic(page)).controls.find(c => c.id === 'panel-back')!.label);
  expect((await diagnostic(page)).snapshot.pending).toBeNull();
  expect(errors).toEqual([]);
});

test('status overview restores the complete map directly', async ({ page }) => {
  const errors = await open(page); await freeze(page); await importScenario(page, 'map-seed-1');
  await control(page, '参数一览');
  await expect.poll(async () => (await diagnostic(page)).controls.some(c => c.id === 'panel-back')).toBe(true);
  await page.mouse.move(585, 414);
  await page.mouse.down(); await ready(page);
  const before = (await inspectState(page)).state;
  expect(before.pending.kind).toBe('status');
  const submissions = await page.evaluateHandle(() => {
    const prototype = CanvasRenderingContext2D.prototype;
    const put = prototype.putImageData;
    const frames: number[] = [];
    prototype.putImageData = function (data: ImageData, ...args: number[]) {
      if (data.width === 640 && data.height === 480) {
        let nonBlack = 0;
        for (let i = 0; i < data.data.length; i += 4) {
          if (data.data[i] || data.data[i + 1] || data.data[i + 2] || data.data[i + 3] !== 255) nonBlack++;
        }
        frames.push(nonBlack);
      }
      Reflect.apply(put, this, [data, ...args]);
    };
    return { frames, stop: () => { prototype.putImageData = put; } };
  });
  try {
    await page.mouse.up();
    await expect.poll(async () => (await diagnostic(page)).controls.some(c => c.id === 'hud-0' && c.enabled)).toBe(true);
    await ready(page);
    const frames = await submissions.evaluate(({ frames }) => frames);
    expect(frames).toHaveLength(1);
    expect(frames[0]).toBeGreaterThan(290_000);
    const after = (await inspectState(page)).state;
    expect(after.pending).toBeNull();
    expect(after.turn).toBe(before.turn);
    expect(after.rng).toEqual(before.rng);
    expect(errors).toEqual([]);
  } finally {
    await submissions.evaluate(({ stop }) => stop());
    await submissions.dispose();
  }
});

test('status lists draw the complete destination on their first submission', async ({ page }) => {
  const errors = await open(page); await freeze(page); await importScenario(page, 'map-seed-1');
  await control(page, '参数一览');
  const release = async (x: number, y: number, targetPage: string) => {
    await page.mouse.move(x, y); await page.mouse.down(); await ready(page);
    const submissions = await page.evaluateHandle(() => {
      const prototype = CanvasRenderingContext2D.prototype;
      const put = prototype.putImageData;
      const frames: { nonBlack: number; sample: number[] }[] = [];
      prototype.putImageData = function (image: ImageData, ...args: number[]) {
        if (image.width === 640 && image.height === 480) {
          const pixels = new Uint32Array(image.data.buffer, image.data.byteOffset, 640 * 480);
          let nonBlack = 0;
          for (const pixel of pixels) if (pixel !== 0xff000000) nonBlack++;
          const offset = (32 * 640 + 13) * 4;
          frames.push({ nonBlack,
            sample: [...image.data.subarray(offset, offset + 4)] });
        }
        Reflect.apply(put, this, [image, ...args]);
      };
      return { frames, stop: () => { prototype.putImageData = put; } };
    });
    try {
      await page.mouse.up();
      await expect.poll(async () => {
        const current = await diagnostic(page);
        const pending = current.snapshot.pending as { state: { page: string } } | null;
        return [pending?.state.page, current.controls.some(c => c.id === 'panel-back' && c.enabled)];
      }).toEqual([targetPage, true]);
      await ready(page);
      return await submissions.evaluate(({ frames }) => frames);
    } finally {
      await submissions.evaluate(({ stop }) => stop());
      await submissions.dispose();
    }
  };
  const before = (await inspectState(page)).state;
  for (const [list, y] of [['skills', 230], ['careerHistory', 176]] as const) {
    const entering = await release(582, y, list);
    expect(entering).toHaveLength(1);
    expect(entering[0]!.sample).toEqual([155, 176, 218, 255]);
    expect(entering[0]!.nonBlack).toBeGreaterThan(290_000);

    const leaving = await release(584, 414, 'overview');
    expect(leaving).toHaveLength(1);
    expect(leaving[0]!.sample).toEqual([162, 183, 223, 255]);
    expect(leaving[0]!.nonBlack).toBeGreaterThan(290_000);
  }
  const after = (await inspectState(page)).state;
  expect(after.turn).toBe(before.turn);
  expect(after.rng).toEqual(before.rng);
  expect(errors).toEqual([]);
});

test('status Back tracks start on the first drawn frame on entry and reentry', async ({ page }) => {
  const errors = await open(page); await freeze(page); await importScenario(page, 'map-seed-1');
  const panel = async () => (await inspectState(page)).state.pending.state;
  const faces = async () => {
    const captures = [];
    for (const [x, y] of [[520, 450], [607, 437]]) {
      await page.mouse.move(x!, y!); await ready(page);
      const canvas = png(await page.locator('#game-canvas').screenshot());
      captures.push(crop(canvas, 558, 384, 48, 32));
    }
    return captures;
  };
  const tick = async (ms: number) => {
    const before = (await panel()).clockMs;
    await page.evaluate(frameMs => window.__virtualLifeBevy!.input!({ frameMs }), ms);
    await expect.poll(async () => (await panel()).clockMs).toBe(before + ms);
    await ready(page);
  };
  for (let visit = 0; visit < 2; visit++) {
    await control(page, '参数一览');
    for (const [label, kind] of [[null, 'overview'], ['技能一览', 'skills'], ['职业记录', 'careerHistory']] as const) {
      if (label) await control(page, label);
      expect((await panel()).page).toBe(kind);
      const first = await panel();
      expect(first.backTracks).toEqual(Array.from({ length: 2 }, () => ({ frame: 0, first: false, lastTick: first.clockMs })));
      const initial = await faces();
      await tick(114);
      expect((await panel()).backTracks).toEqual(first.backTracks);
      expect((await faces()).map((face, i) => differingPixels(face, initial[i]!))).toEqual([0, 0]);
      await tick(1);
      expect((await panel()).backTracks).toEqual(Array.from({ length: 2 }, () => ({ frame: 1, first: false, lastTick: first.clockMs + 115 })));
      (await faces()).forEach((face, i) => expect(differingPixels(face, initial[i]!)).toBeGreaterThan(0));
      if (label) await control(page, '返回参数一览');
    }
    await control(page, '返回地图');
    await expect.poll(async () => (await diagnostic(page)).snapshot.pending).toBeNull();
  }
  expect(errors).toEqual([]);
});

test('status overview keeps its cursor and health meter on entry and return', async ({ page }, info) => {
  const errors = await open(page); await freeze(page); await importScenario(page, 'map-social');
  const manifest = JSON.parse(readFileSync('assets/manifest.json', 'utf8'));
  const asset = (id: string) => {
    const hash = manifest.resources[id].sha256;
    return readFileSync(manifest.objects.find((object: { sha256: string }) => object.sha256 === hash).path);
  };
  const statusCursor = asset('install/bmp/mpm06g01.bmp');
  const hpFill = asset('install/bmp/pm06a05.bmp');
  const canvas = page.locator('#game-canvas');
  const x = 412, y = 344;
  const checkCursor = async (name: string) => {
    await page.mouse.move(639, 479); await ready(page);
    const background = crop(png(await canvas.screenshot()), x, y, 24, 24);
    await page.mouse.move(x, y); await ready(page);
    const image = png(await canvas.screenshot({ path: info.outputPath(`${name}-status.png`) }));
    const cursor = crop(image, x, y, 24, 24);
    expect(differingPixels(cursor, background)).toBeGreaterThan(0);
    expect(Math.min(...[0, 24].map(cel =>
      differingPixels(cursor, keyedBmp(background, statusCursor, 0, 0, cel, 24))))).toBe(0);
  };
  for (const label of ['技能一览', '职业记录']) {
    await control(page, '参数一览');
    const { hpWidth } = (await diagnostic(page)).snapshot.statusOverview as { hpWidth: number };
    expect(hpWidth).toBeGreaterThan(0);
    const status = png(await canvas.screenshot());
    const fill = crop(status, 264, 300, hpWidth, 9);
    expect(differingPixels(fill, keyedBmp(fill, hpFill, 0, 0, 0, 9))).toBe(0);
    await checkCursor(`${label}-opened`);

    const before = (await inspectState(page)).state;
    await control(page, label); await control(page, '返回参数一览');
    await checkCursor(`${label}-returned`);
    const after = (await inspectState(page)).state;
    expect(after.pending.state.page).toBe('overview');
    expect(after.turn).toBe(before.turn);
    expect(after.rng).toEqual(before.rng);
    await control(page, '返回地图');
    await expect.poll(async () => (await diagnostic(page)).snapshot.pending).toBeNull();
  }
  expect(errors).toEqual([]);
});

test('status disabled property buttons keep their outline on every pointer state', async ({ page }, info) => {
  const errors = await open(page); await freeze(page); await importScenario(page, 'map-seed-1');
  await control(page, '参数一览');
  const before = (await inspectState(page)).state;
  const sample = async () => {
    const points = [259, 313].flatMap(y => Array.from({ length: 4 }, (_, i) => [612 - i, y + 46 + i]));
    const colors = await page.evaluate(points => {
      const canvas = document.querySelector<HTMLCanvasElement>('#game-canvas')!;
      const context = canvas.getContext('2d')!;
      return points.map(([x, y]) => [...context.getImageData(x!, y!, 1, 1).data]);
    }, points);
    expect(colors).toEqual(Array.from({ length: 8 }, () => [0, 0, 0, 255]));
    const state = (await inspectState(page)).state;
    expect(state.pending.state.page).toBe('overview');
    expect(state.rng).toEqual(before.rng);
  };
  await sample();
  for (const y of [284, 338]) {
    await page.mouse.move(582, y); await ready(page); await sample();
    await page.mouse.down(); await ready(page); await sample();
    await page.mouse.up(); await ready(page); await sample();
  }
  await page.locator('#game-canvas').screenshot({ path: info.outputPath('status-disabled-outlines.png') });
  expect(errors).toEqual([]);
});

async function traceStatusListFrames(page: Page, points: readonly (readonly [number, number])[]) {
  return page.evaluateHandle(points => {
    const prototype = CanvasRenderingContext2D.prototype;
    const put = prototype.putImageData;
    const context = document.querySelector<HTMLCanvasElement>('#game-canvas')!.getContext('2d')!;
    const baseline = new Uint32Array(context.getImageData(0, 0, 640, 480).data.buffer);
    const frames: { listChanges: number; samples: number[][] }[] = [];
    prototype.putImageData = function (image: ImageData, ...args: number[]) {
      if (image.width === 640 && image.height === 480) {
        const pixels = new Uint32Array(image.data.buffer, image.data.byteOffset, 640 * 480);
        let listChanges = 0;
        for (let y = 125; y < 355; y++) {
          for (let x = 36; x < 450; x++) {
            const i = y * 640 + x;
            if (pixels[i] !== baseline[i]) listChanges++;
          }
        }
        const samples = points.map(([x, y]) => {
          const i = (y * 640 + x) * 4;
          return [...image.data.subarray(i, i + 4)];
        });
        frames.push({ listChanges, samples });
      }
      Reflect.apply(put, this, [image, ...args]);
    };
    return { frames, stop: () => { prototype.putImageData = put; } };
  }, points);
}

test('status lists display the held track position on the first frame', async ({ page }) => {
  const errors = await open(page); await freeze(page); await importScenario(page, 'status');
  const thumb = [215, 230, 236, 255];
  for (const [label, x, y, newIndex, thumbX, oldY, newY] of [
    ['技能一览', 515, 250, 13, 508, 132, 249],
    ['职业记录', 461, 215, 1, 455, 128, 213],
  ] as const) {
    await control(page, label);
    await move(page, x, y); await ready(page);
    const before = (await inspectState(page)).state;
    expect(before.pending.state.scroll).toBe(0);
    const trace = await traceStatusListFrames(page, [[thumbX, oldY], [thumbX, newY]]);
    try {
      await page.mouse.down();
      await ready(page);
      const frames = await trace.evaluate(({ frames }) => frames);
      expect(frames).toHaveLength(1);
      expect(frames[0]!.listChanges).toBeGreaterThan(1000);
      expect(frames[0]!.samples[0]).not.toEqual(thumb);
      expect(frames[0]!.samples[1]).toEqual(thumb);
      const after = (await inspectState(page)).state;
      expect(after.pending.state.scroll).toBe(newIndex);
      expect(after.rng).toEqual(before.rng);
    } finally {
      await page.mouse.up(); await ready(page);
      await trace.evaluate(({ stop }) => stop());
      await trace.dispose();
    }
    await control(page, '返回参数一览');
  }
  expect(errors).toEqual([]);
});

test('status arrows show the new rows on release', async ({ page }) => {
  const errors = await open(page); await freeze(page); await importScenario(page, 'status');
  const thumb = [215, 230, 236, 255];
  for (const [label, arrowX, upperY, thumbX, firstY, secondY] of [
    ['技能一览', 508, 113, 508, 132, 141],
    ['职业记录', 454, 109, 455, 128, 213],
  ] as const) {
    await control(page, label);
    for (const [arrowY, oldY, newY, beforeIndex, afterIndex] of [
      [upperY + 245, firstY, secondY, 0, 1], [upperY, secondY, firstY, 1, 0],
      [upperY, firstY, firstY, 0, 0],
    ] as const) {
      await move(page, arrowX + 14, arrowY + 1);
      await page.mouse.down(); await ready(page);
      const before = (await inspectState(page)).state;
      expect(before.pending.state.scroll).toBe(beforeIndex);
      const trace = await traceStatusListFrames(page, [[arrowX, arrowY], [thumbX, oldY], [thumbX, newY]]);
      try {
        await page.mouse.up();
        await ready(page);
        const frames = await trace.evaluate(({ frames }) => frames);
        expect(frames).toHaveLength(1);
        if (beforeIndex === afterIndex) expect(frames[0]!.listChanges).toBe(0);
        else expect(frames[0]!.listChanges).toBeGreaterThan(1000);
        expect(frames[0]!.samples[0]).toEqual(thumb);
        expect(frames[0]!.samples[2]).toEqual(thumb);
        const after = (await inspectState(page)).state;
        expect(after.pending.state.scroll).toBe(afterIndex);
        expect(after.rng).toEqual(before.rng);
      } finally {
        await trace.evaluate(({ stop }) => stop());
        await trace.dispose();
      }
    }
    await control(page, '返回参数一览');
  }
  expect(errors).toEqual([]);
});

test('status lists follow the held scrollbar continuously before release', async ({ page }, info) => {
  const errors = await open(page);
  await freeze(page);
  await importScenario(page, 'status');
  for (const [label, x, top, bottom, step] of [
    ['职业记录', 460, 128, 350, 85], ['技能一览', 515, 132, 353, 9],
  ] as const) {
    await control(page, label);
    const scroll = async () => (await inspectState(page)).state.pending.state.scroll as number;
    await move(page, x, top - 30);
    await page.mouse.down();
    await ready(page);
    await move(page, x, top + step + 1);
    await expect.poll(scroll).toBe(1);
    await move(page, x, top + step * 2 + 1);
    await expect.poll(scroll).toBe(2);
    await move(page, x + 30, bottom - 2);
    expect(await scroll()).toBe(2);
    await move(page, x, top + 1);
    await expect.poll(scroll).toBe(0);
    await page.mouse.up();
    await ready(page);
    expect(await scroll()).toBe(0);
    await control(page, '参数列表向下');
    expect(await scroll()).toBe(1);
    await page.screenshot({ path: info.outputPath(`status-${label}-drag.png`) });
    await control(page, '返回参数一览');
  }
  expect(errors).toEqual([]);
});

test.describe('status scrollbar touch adaptation', () => {
  test.use({ hasTouch: true, viewport: { width: 390, height: 844 } });
  test('one contact can revisit skill rows and cancellation releases its drag', async ({ page, context }, info) => {
    const errors = await open(page); await freeze(page); await importScenario(page, 'status');
    await control(page, '技能一览');
    const box = (await page.locator('#game-canvas').boundingBox())!;
    const scale = Math.min(box.width / 640, box.height / 480);
    const point = (y: number) => ({ id: 7,
      x: box.x + (box.width - 640 * scale) / 2 + 515.5 * scale,
      y: box.y + (box.height - 480 * scale) / 2 + (y + 0.5) * scale,
    });
    const cdp = await context.newCDPSession(page);
    const scroll = async () => (await inspectState(page)).state.pending.state.scroll as number;
    await cdp.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [point(142)] }); await ready(page);
    await expect.poll(scroll).toBe(1);
    for (const [y, expected] of [[340, 22], [142, 1], [250, 13]]) {
      await cdp.send('Input.dispatchTouchEvent', { type: 'touchMove', touchPoints: [point(y!)] }); await ready(page);
      await expect.poll(scroll).toBe(expected);
    }
    await cdp.send('Input.dispatchTouchEvent', { type: 'touchCancel', touchPoints: [] }); await ready(page);
    await move(page, 515, 142);
    expect(await scroll()).toBe(13);
    const outside = { ...point(142), x: point(142).x - 80 * scale };
    await cdp.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [outside] }); await ready(page);
    await cdp.send('Input.dispatchTouchEvent', { type: 'touchMove', touchPoints: [point(142)] }); await ready(page);
    await cdp.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] }); await ready(page);
    expect(await scroll()).toBe(13);
    await page.screenshot({ path: info.outputPath('skills-scrollbar-touch-portrait.png') });
    expect(errors).toEqual([]);
  });
  test('a held contact cannot drag a newly reopened status list', async ({ page, context }) => {
    const errors = await open(page); await freeze(page); await importScenario(page, 'status');
    await control(page, '技能一览'); // Warm all resources before the multi-contact path.
    const box = (await page.locator('#game-canvas').boundingBox())!;
    const scale = Math.min(box.width / 640, box.height / 480);
    const point = (id: number, x: number, y: number) => ({ id,
      x: box.x + (box.width - 640 * scale) / 2 + (x + 0.5) * scale,
      y: box.y + (box.height - 480 * scale) / 2 + (y + 0.5) * scale,
    });
    const held = point(7, 515, 250);
    const cdp = await context.newCDPSession(page);
    const tapWithSecondContact = async (id: string) => {
      const target = (await diagnostic(page)).controls.find(c => c.id === id && c.enabled)!;
      expect(target).toBeDefined();
      const tapped = point(8, target.bounds.x + target.bounds.width / 2, target.bounds.y + target.bounds.height / 2);
      await cdp.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [held, tapped] }); await ready(page);
      // Chromium's CreateWebTouchEvents releases the explicitly listed IDs.
      // Keep the first contact down and release only the button's second contact.
      await cdp.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [tapped] }); await ready(page);
    };
    await cdp.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [held] }); await ready(page);
    expect((await inspectState(page)).state.pending.state.scroll).toBe(13);
    await tapWithSecondContact('panel-back');
    expect((await inspectState(page)).state.pending.state.page).toBe('overview');
    await tapWithSecondContact('parameters-page-skills');
    expect((await inspectState(page)).state.pending.state.page).toBe('skills');
    expect((await inspectState(page)).state.pending.state.scroll).toBe(0);
    await cdp.send('Input.dispatchTouchEvent', { type: 'touchMove', touchPoints: [point(7, 515, 142)] }); await ready(page);
    await cdp.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] }); await ready(page);
    expect((await inspectState(page)).state.pending.state.scroll).toBe(0);
    expect(errors).toEqual([]);
  });
});

test('inventory selected names keep their original highlight in all three tabs', async ({ page }, info) => {
  const errors = await open(page);
  await freeze(page);
  await importScenario(page, 'inventory');
  const rules = JSON.parse(readFileSync('assets/catalog/rules.json', 'utf8'));
  const manifest = JSON.parse(readFileSync('assets/manifest.json', 'utf8'));
  for (const [tabIndex, label] of ['一般道具', '特殊道具', '装备道具'].entries()) {
    if (tabIndex) await control(page, label);
    await ready(page);
    const meta = rules.inventory.rendering.backgrounds[tabIndex];
    const sha = manifest.resources[meta.resource].sha256;
    const bytes = readFileSync(manifest.objects.find((o: {sha256: string}) => o.sha256 === sha).path);
    const palette = 14 + bytes.readUInt32LE(14);
    const rgb = (index: number) => [bytes[palette + index * 4 + 2], bytes[palette + index * 4 + 1], bytes[palette + index * 4]];
    for (const selected of [0, 1]) {
      if (selected) {
        const entry = (await diagnostic(page)).controls.find(c => c.id === 'inventory-entry-1');
        expect(entry).toBeDefined();
        await control(page, entry!.label);
      }
      const snapshot = (await diagnostic(page)).snapshot;
      const panel = snapshot.pending as unknown as {state: {selectedIndex: number; entries: {id:number; equipped:boolean}[]}; equipped: number[]};
      expect(panel.state.selectedIndex).toBe(selected);
      expect(panel.state.entries.length).toBeGreaterThanOrEqual(2);
      const image = png(await page.locator('#game-canvas').screenshot());
      for (const row of [0, 1]) {
        const entry = panel.state.entries[row]!;
        const colorIndex = row === selected ? 1 : tabIndex === 2 && (entry.equipped || panel.equipped.includes(entry.id)) ? 211 : 255;
        const color = rgb(colorIndex);
        const x = tabIndex === 2 ? 49 : 50, y = tabIndex === 2 ? 100 + row * 29 : 86 + row * 38;
        let colored = 0;
        for (let py = y; py < y + 16; py++) for (let px = x; px < x + 96; px++) {
          const at = (py * image.width + px) * 4;
          if (color.every((v, i) => image.rgba[at + i] === v)) colored++;
        }
        expect(colored, `${label} row ${row}, selected ${selected}, original palette index ${colorIndex}`).toBeGreaterThan(10);
      }
      await page.screenshot({ path: info.outputPath(`inventory-tab-${tabIndex}-selected-${selected}.png`) });
    }
  }
  expect(errors).toEqual([]);
});

test('inventory shows the new HP in the first frame after using a healing item', async ({ page }) => {
  const errors = await open(page);
  await freeze(page);
  await importScenario(page, 'inventory');
  const before = (await inspectState(page)).state;
  const use = (await diagnostic(page)).controls.find(control => control.id === 'inventory-use')!;
  await move(page, use.bounds.x + 5, use.bounds.y + 5);
  await page.mouse.down();
  await ready(page);
  const frames = await canvasSubmissions(page, [{ x: 69, y: 430, width: 260, height: 12 }], async () => {
    await page.mouse.up();
    await ready(page);
  });
  const after = (await inspectState(page)).state;
  expect(after.stats.hp).toBe(before.stats.hp + 10);
  expect(after.inventory.ordinary[0]).toBe(before.inventory.ordinary[0] - 1);
  expect(frames[0]?.[0]).toBeGreaterThan(0);
  expect(errors).toEqual([]);
});

test.describe('inventory tab loading', () => {
  test.use({ serviceWorkers: 'block' });

  test('inventory holds the full list while loading another tab', async ({ page }, info) => {
    const errors = await open(page);
    await freeze(page);
    await importScenario(page, 'inventory');
    const manifest = JSON.parse(readFileSync('assets/manifest.json', 'utf8'));
    const rules = JSON.parse(readFileSync('assets/catalog/rules.json', 'utf8'));
    const resource = rules.inventory.rendering.backgrounds[1].resource;
    const asset = manifest.objects.find((entry: { sha256: string }) => entry.sha256 === manifest.resources[resource].sha256);
    const pattern = '**/' + asset.path;
    let release!: () => void;
    const blocked = new Promise<void>(resolve => { release = resolve; });
    let active: Promise<void> | undefined;
    await page.route(pattern, route => {
      active = blocked.then(() => route.continue());
      return active;
    });
    try {
      const tab = (await diagnostic(page)).controls.find(control => control.id === 'inventory-tab-special')!;
      await move(page, tab.bounds.x + 5, tab.bounds.y + 5);
      await page.mouse.down();
      await ready(page);
      const canvas = page.locator('#game-canvas');
      const picture = () => canvas.evaluate((canvas: HTMLCanvasElement) => canvas.toDataURL());
      const before = await picture();
      await page.mouse.up();
      await expect.poll(() => active !== undefined).toBe(true);
      expect((await diagnostic(page)).loading).toBe(true);
      expect(await picture() === before, 'the waiting canvas matches the previous list').toBe(true);
      release();
      await ready(page);
      expect((await inspectState(page)).state.pending.state.tab).toBe('special');
      expect(await picture() === before, 'the ready canvas shows the selected tab').toBe(false);
      await canvas.screenshot({ path: info.outputPath('inventory-special-tab.png') });
      expect(errors).toEqual([]);
    } finally {
      release();
      await active;
      await page.unroute(pattern);
    }
  });
});

test('idle map arrow keys leave the original fixed camera unchanged', async ({ page }, info) => {
  const errors = await open(page);
  await freeze(page);
  await importScenario(page, 'map-park');
  await page.locator('#game-canvas').focus();
  await ready(page);
  const before = await inspectState(page);
  const pixels = png(await page.locator('#game-canvas').screenshot());
  // 00414EE0 only checks Enter, F and the secret-code dispatcher. The only
  // calls to 0045B350/0045B3D0 are in the character's walking sequence.
  for (const key of ['ArrowLeft', 'ArrowRight', 'ArrowUp', 'ArrowDown']) {
    await page.keyboard.down(key);
    await ready(page);
    await page.keyboard.down(key); // Repeated key-down must not pan either.
    await page.keyboard.up(key);
    await ready(page);
    const after = await inspectState(page);
    expect(after.presentation.camera, key).toEqual(before.presentation.camera);
    expect(after.state).toEqual(before.state);
    expect(differingPixels(png(await page.locator('#game-canvas').screenshot()), pixels), key).toBe(0);
  }
  await page.screenshot({ path: info.outputPath('native-map-ignores-direction-keys.png') });
  expect(errors).toEqual([]);
});

async function open(page: Page): Promise<string[]> {
  const errors = await openGame(page);
  page.on('console', message => {
    if (message.type() === 'error') {
      errors.push(`${message.location().url}: ${message.text()}`);
    }
  });
  await expect(page.locator('#game-canvas')).toHaveAttribute('data-renderer', 'canvas2d');
  return errors;
}

async function move(page: Page, x: number, y: number): Promise<void> {
  const canvas = await page.locator('#game-canvas').boundingBox();
  expect(canvas).not.toBeNull();
  const scale = Math.min(canvas!.width / 640, canvas!.height / 480);
  await page.mouse.move(canvas!.x + (canvas!.width - 640 * scale) / 2 + (x + 0.1) * scale,
    canvas!.y + (canvas!.height - 480 * scale) / 2 + (y + 0.1) * scale);
  await ready(page);
}

async function clickAt(page: Page, x: number, y: number): Promise<void> {
  await move(page, x, y);
  await page.mouse.down();
  await ready(page);
  await page.mouse.up();
  await ready(page);
}

type MouseRecord = 'press' | 'release' | 'wheel' | 'move';

async function keyBatch(page: Page, codes: string[]): Promise<void> {
  const dispatch = async (type: 'keydown' | 'keyup') => page.locator('#game-canvas').evaluate((canvas, { codes, type }) => {
    for (const code of codes) {
      const key = code.startsWith('Key') ? code.slice(3).toLowerCase() : code;
      canvas.dispatchEvent(new KeyboardEvent(type, { code, key, bubbles: true, cancelable: true }));
    }
    window.__virtualLifeBevy!.input!({ frameMs: 1 });
  }, { codes, type });
  await dispatch('keydown');
  await ready(page);
  await dispatch('keyup');
  await ready(page);
}

async function openSaveRoute(page: Page, mode: 'main-load' | 'save' | 'load', slots = [1]): Promise<string[]> {
  const errors = await open(page);
  await freeze(page);
  for (const slot of slots) await importScenario(page, 'map-seed-1', slot);
  if (mode === 'main-load') await leaveToMenu(page);
  await openSaves(page, mode === 'save' ? 'save' : 'load');
  await page.locator('#game-canvas').focus();
  return errors;
}

async function saveConfirmationVisible(page: Page): Promise<boolean> {
  return (await diagnostic(page)).controls.some(c => c.id === 'native-confirm-yes');
}

type CanvasSample = { x: number; y: number; width: number; height: number; rgba?: number[] };

async function canvasSubmissions(page: Page, samples: CanvasSample[], release: () => Promise<void>): Promise<number[][]> {
  const submissions = await page.evaluateHandle(samples => {
    const proto = CanvasRenderingContext2D.prototype;
    const put = proto.putImageData;
    const context = document.querySelector<HTMLCanvasElement>('#game-canvas')!.getContext('2d')!;
    const regions = samples.map(({ x, y, width, height, rgba }) => ({
      x, y, width, height, pixels: rgba ?? context.getImageData(x, y, width, height).data,
    }));
    const differences: number[][] = [];
    proto.putImageData = function (data: ImageData, ...args: number[]) {
      if (data.width === 640 && data.height === 480) {
        differences.push(regions.map(({ x: left, y: top, width, height, pixels }) => {
          let count = 0;
          for (let y = 0; y < height; y++) {
            for (let x = 0; x < width; x++) {
              const a = (y * width + x) * 4;
              const b = ((top + y) * 640 + left + x) * 4;
              if (pixels[a] !== data.data[b] || pixels[a + 1] !== data.data[b + 1] || pixels[a + 2] !== data.data[b + 2]) count++;
            }
          }
          return count;
        }));
      }
      Reflect.apply(put, this, [data, ...args]);
    };
    return { differences, stop: () => { proto.putImageData = put; } };
  }, samples);
  try {
    await release();
    return await submissions.evaluate(({ differences }) => differences);
  } finally {
    await submissions.evaluate(({ stop }) => stop());
    await submissions.dispose();
  }
}

async function dialogSubmissions(page: Page, release: () => Promise<void>): Promise<number[]> {
  return (await canvasSubmissions(page, [{ x: 212, y: 152, width: 208, height: 182 }], release)).map(frame => frame[0]!);
}

test.describe('save confirmation loading', () => {
  test.use({ serviceWorkers: 'block' });

  for (const [mode, resource] of [
    ['main-load', 'install/bmp/pm0801_x.bmp'],
    ['save', 'install/bmp/y01.bmp'],
    ['load', 'install/bmp/y01.bmp'],
  ] as const) {
    test(`save confirmation holds the complete list while its assets load in ${mode}`, async ({ page }) => {
      const manifest = JSON.parse(readFileSync('assets/manifest.json', 'utf8'));
      const hash = manifest.resources[resource].sha256;
      let release!: () => void;
      const held = new Promise<void>(resolve => { release = resolve; });
      let requested = false;
      await page.route(url => url.pathname.endsWith(`/${hash}.bmp`), async route => {
        requested = true;
        await held;
        await route.continue();
      });
      const canvas = page.locator('#game-canvas');
      try {
        const errors = await openSaveRoute(page, mode);
        const list = png(await canvas.screenshot());
        const waiting = await dialogSubmissions(page, async () => {
          await page.keyboard.down('Enter');
          try {
            await expect.poll(async () => [requested, (await diagnostic(page)).loading,
              await saveConfirmationVisible(page)]).toEqual([true, true, true]);
            await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
          } finally {
            await page.keyboard.up('Enter');
          }
        });
        expect(waiting).toEqual([]);
        expect(differingPixels(list, png(await canvas.screenshot()))).toBe(0);
        release();
        await ready(page);
        expect(await saveConfirmationVisible(page)).toBe(true);
        expect(differingPixels(list, png(await canvas.screenshot()))).toBeGreaterThan(0);
        expect(errors).toEqual([]);
      } finally {
        release();
      }
    });
  }
});

for (const mode of ['main-load', 'save', 'load'] as const) {
  test(`save confirmation pauses the list animation and clears inactive button feedback in ${mode}`, async ({ page }) => {
    const errors = await openSaveRoute(page, mode);
    const before = (await inspectState(page)).state;
    const advance = async (frameMs: number) => {
      const start = (await inspectState(page)).presentation.time_ms;
      await page.evaluate(frameMs => window.__virtualLifeBevy!.input!({ frameMs }), frameMs);
      await expect.poll(async () => (await inspectState(page)).presentation.time_ms).toBe(start + frameMs);
      await ready(page);
    };
    const sample = async (x: number, y: number, width: number, height: number) =>
      crop(png(await page.locator('#game-canvas').screenshot()), x, y, width, height);
    const main = mode === 'main-load';
    const back = async () => sample(main ? 563 : 566, main ? 381 : 376, 35, 52);
    const activation = async () => sample(280, 367, 56, 22);
    const idleButton = await activation();
    const frames = async () => (await inspectState(page)).presentation.runtime.options_frames;

    await advance(1);
    await advance(115);
    await advance(115);
    expect(await frames()).toEqual([2, 2]);
    await move(page, main ? 537 : 540, main ? 377 : 372);
    const hovered = await back();
    await keyBatch(page, ['Enter']);
    await expect.poll(() => saveConfirmationVisible(page)).toBe(true);
    const pausedBack = await back();
    expect(differingPixels(hovered, pausedBack)).toBeGreaterThan(0);
    for (const elapsed of [114, 1, 115, 350]) {
      await move(page, 30, 30);
      await advance(elapsed);
      expect(differingPixels(pausedBack, await back())).toBe(0);
      expect(await frames()).toEqual([2, 2]);
    }
    await keyBatch(page, ['KeyN']);
    await expect.poll(() => saveConfirmationVisible(page)).toBe(false);
    expect(await frames()).toEqual([3, 3]);

    if (!main) {
      await move(page, 255, 368);
      await page.mouse.down();
      await ready(page);
      const pressed = await activation();
      expect(differingPixels(pressed, idleButton)).toBeGreaterThan(0);
      await page.mouse.up();
      await expect.poll(() => saveConfirmationVisible(page)).toBe(true);
      await ready(page);
      expect(differingPixels(idleButton, await activation())).toBe(0);
      await move(page, 277, 312);
      await advance(230);
      expect(differingPixels(idleButton, await activation())).toBe(0);
      await keyBatch(page, ['KeyN']);
      await expect.poll(() => saveConfirmationVisible(page)).toBe(false);
    }

    expect((await inspectState(page)).state).toEqual(before);
    expect(errors).toEqual([]);
  });

  test(`slot list samples the final keyboard record in ${mode}`, async ({ page }) => {
    const errors = await openSaveRoute(page, mode);
    await move(page, 639, 479);
    const slotTwo = async () => crop(png(await page.locator('#game-canvas').screenshot()),
      mode === 'main-load' ? 138 : 148, mode === 'main-load' ? 156 : 110, 65, 16);
    const original = await slotTwo();
    await keyBatch(page, ['ArrowDown', 'KeyQ']);
    expect(differingPixels(original, await slotTwo())).toBe(0);
    await keyBatch(page, ['KeyQ', 'ArrowDown']);
    const selected = await slotTwo();
    expect(differingPixels(original, selected)).toBeGreaterThan(0);
    await keyBatch(page, ['ArrowUp', 'KeyQ']);
    expect(differingPixels(selected, await slotTwo())).toBe(0);
    await keyBatch(page, ['KeyQ', 'ArrowUp']);
    expect(differingPixels(original, await slotTwo())).toBe(0);

    const before = (await inspectState(page)).state;
    await keyBatch(page, ['Enter', 'KeyQ']);
    expect(await saveConfirmationVisible(page)).toBe(false);
    await keyBatch(page, ['KeyQ', 'Enter']);
    expect(await saveConfirmationVisible(page)).toBe(true);
    expect((await inspectState(page)).state).toEqual(before);

    await keyBatch(page, ['Escape']);
    expect(await saveConfirmationVisible(page)).toBe(false);
    await page.keyboard.down('Escape');
    try {
      await ready(page);
      expect((await diagnostic(page)).screen).toBe('Saves');
    } finally {
      await page.keyboard.up('Escape');
    }
    await ready(page);
    expect((await diagnostic(page)).screen).toBe('Saves');
    expect(differingPixels(original, await slotTwo())).toBe(0);
    await control(page, '返回');
    expect((await diagnostic(page)).screen).toBe(mode === 'main-load' ? 'Menu' : 'Options');
    expect(errors).toEqual([]);
  });

  test(`slot confirmation samples the final native shortcut in ${mode}`, async ({ page }) => {
    const errors = await openSaveRoute(page, mode);
    const show = async () => {
      await keyBatch(page, ['Enter']);
      expect(await saveConfirmationVisible(page)).toBe(true);
    };
    await show();
    const before = (await inspectState(page)).state;
    for (const key of ['KeyN', 'KeyY']) {
      await keyBatch(page, [key, 'KeyQ']);
      expect(await saveConfirmationVisible(page)).toBe(true);
    }
    await keyBatch(page, ['KeyQ', 'KeyN']);
    expect(await saveConfirmationVisible(page)).toBe(false);
    expect((await inspectState(page)).state).toEqual(before);

    await show();
    await keyBatch(page, ['Escape', 'KeyQ']);
    expect(await saveConfirmationVisible(page)).toBe(false);
    await show();
    await keyBatch(page, ['KeyQ', 'KeyY']);
    if (mode === 'save') {
      await expect.poll(async () => (await diagnostic(page)).notice).toContain('进度已保存');
    } else {
      await expect.poll(async () => (await diagnostic(page)).screen).toBe('Game');
    }
    expect(errors).toEqual([]);
  });
}

test('save confirmation retains the Enter shortcut with a later keyboard record', async ({ page }) => {
  const errors = await openSaveRoute(page, 'save');
  await keyBatch(page, ['Enter']);
  expect(await saveConfirmationVisible(page)).toBe(true);
  await keyBatch(page, ['Enter', 'KeyQ']);
  await expect.poll(async () => (await diagnostic(page)).notice).toContain('进度已保存');
  expect(errors).toEqual([]);
});

async function mouseBatch(page: Page, x: number, y: number, records: MouseRecord[],
  { moveFirst = true, key }: { moveFirst?: boolean; key?: 'Enter' | 'KeyY' | 'KeyN' | 'ArrowDown' } = {}): Promise<void> {
  if (moveFirst) await move(page, x, y);
  const canvas = page.locator('#game-canvas');
  const keyboard = key ? { code: key, key: key.startsWith('Key') ? key.slice(3).toLowerCase() : key, bubbles: true } : undefined;
  await canvas.evaluate((canvas, { x, y, records, keyboard }) => {
    if (keyboard) canvas.dispatchEvent(new KeyboardEvent('keydown', keyboard));
    const bounds = canvas.getBoundingClientRect();
    for (const record of records) {
      if (record === 'wheel') {
        canvas.dispatchEvent(new WheelEvent('wheel', { deltaY: 120, bubbles: true, cancelable: true }));
      } else {
        const moved = record === 'move';
        const pressed = record === 'press';
        const event = new PointerEvent(moved ? 'pointermove' : pressed ? 'pointerdown' : 'pointerup', {
          clientX: bounds.x + x + Number(moved), clientY: bounds.y + y, movementX: Number(moved),
          pointerId: 1, pointerType: 'mouse', isPrimary: true, button: moved ? -1 : 0, buttons: Number(pressed),
          bubbles: true, cancelable: true,
        });
        // Chromium reports an empty coalesced list for synthetic moves. Winit
        // reads that list when available, as it does for trusted mouse motion.
        if (moved) Object.defineProperty(event, 'getCoalescedEvents', { value: () => [event] });
        canvas.dispatchEvent(event);
      }
    }
    window.__virtualLifeBevy!.input!({ frameMs: 1 });
  }, { x, y, records, keyboard });
  await ready(page);
  if (keyboard) {
    await canvas.evaluate((canvas, keyboard) => canvas.dispatchEvent(new KeyboardEvent('keyup', keyboard)), keyboard);
    await ready(page);
  }
}

for (const mode of ['main-load', 'save', 'load'] as const) {
  test(`save slot Back switches directly to its parent in ${mode}`, async ({ page }) => {
    const errors = await openSaveRoute(page, mode);
    const before = (await inspectState(page)).state;
    const main = mode === 'main-load';
    const x = main ? 591 : 594, y = main ? 431 : 426;
    for (const key of [undefined, 'ArrowDown'] as const) {
      await move(page, x, y);
      const frames = await canvasSubmissions(page, [{ x: 20, y: 20, width: 90, height: 28 }], async () => {
        await mouseBatch(page, x, y, ['release'], { moveFirst: false, key });
        await expect.poll(async () => (await diagnostic(page)).screen).toBe(main ? 'Menu' : 'Options');
        await ready(page);
      });
      expect(frames.length).toBeGreaterThan(0);
      expect(frames.every(([difference]) => difference! > 0)).toBe(true);
      if (!key) await openSaves(page, mode === 'save' ? 'save' : 'load');
    }
    expect((await inspectState(page)).state).toEqual(before);
    expect(errors).toEqual([]);
  });

  test(`slot scan resolves Enter and a mouse release by row in ${mode}`, async ({ page }) => {
    const errors = await openSaveRoute(page, mode, [1, 2]);
    const before = (await inspectState(page)).state;
    const y = mode === 'main-load' ? 125 : 79;
    const highlighted = async () => {
      const frame = png(await page.locator('#game-canvas').screenshot());
      return [y - 5, y + 31].map(top => {
        const label = crop(frame, mode === 'main-load' ? 138 : 148, top, 65, 16);
        return label.rgba.some((value, i) => i % 4 === 0 && value === 255 && label.rgba[i + 1] === 0 && label.rgba[i + 2] === 127);
      });
    };
    const select = async (slot: number) => {
      await control(page, `选择槽位 ${slot}`);
      await page.evaluate(() => window.__virtualLifeBevy!.input!({ frameMs: 600 }));
      await ready(page);
    };

    await select(2);
    expect(await highlighted()).toEqual([false, true]);
    await mouseBatch(page, 240, y, ['release'], { key: 'Enter' });
    expect(await saveConfirmationVisible(page)).toBe(false);
    expect(await highlighted()).toEqual([true, false]);

    for (const row of [y, y + 36]) {
      await select(1);
      await mouseBatch(page, 240, row, ['release'], { key: 'Enter' });
      expect(await saveConfirmationVisible(page)).toBe(true);
      expect(await highlighted()).toEqual([true, false]);
      await control(page, '取消');
    }
    expect((await inspectState(page)).state).toEqual(before);
    expect(errors).toEqual([]);
  });

  for (const accept of [false, true]) {
    test(`save dialog handles ${accept ? 'Yes' : 'No'} without a duplicate release frame in ${mode}`, async ({ page }) => {
      const errors = await openSaveRoute(page, mode);
      const before = (await inspectState(page)).state;
      await keyBatch(page, ['Enter']);
      expect(await saveConfirmationVisible(page)).toBe(true);
      const x = accept ? 278 : 373;
      await move(page, x, 312);
      const pixels = async () => crop(png(await page.locator('#game-canvas').screenshot()), x - 26, 299, 60, 28);
      const hovered = await pixels();
      await page.mouse.down();
      await ready(page);
      expect(differingPixels(await pixels(), hovered)).toBeGreaterThan(0);
      const frames = await dialogSubmissions(page, async () => {
        await page.mouse.up();
        await expect.poll(() => saveConfirmationVisible(page)).toBe(false);
        if (accept && mode === 'save') {
          await expect.poll(async () => (await diagnostic(page)).notice).toContain('进度已保存');
        } else if (accept) {
          await expect.poll(async () => (await diagnostic(page)).screen).toBe('Game');
        }
        await ready(page);
      });
      expect(frames.length).toBeGreaterThan(0);
      expect(frames.every(difference => difference > 0)).toBe(true);
      if (!accept) {
        expect((await diagnostic(page)).screen).toBe('Saves');
        expect((await inspectState(page)).state).toEqual(before);
      } else if (mode === 'save') {
        await expect.poll(async () => (await diagnostic(page)).notice).toContain('进度已保存');
      } else {
        await expect.poll(async () => (await diagnostic(page)).screen).toBe('Game');
      }
      expect(errors).toEqual([]);
    });
  }

  test(`slot confirmation prioritizes Yes across native mouse and keyboard in ${mode}`, async ({ page }) => {
    const errors = await openSaveRoute(page, mode);
    await keyBatch(page, ['Enter']);
    expect(await saveConfirmationVisible(page)).toBe(true);
    await mouseBatch(page, 278, 312, ['release'], { key: 'KeyN' });
    if (mode === 'save') {
      const notice = async () => (await diagnostic(page)).notice;
      await expect.poll(notice).toContain('进度已保存');
      await waitForSaveReturn(page);
      await openSaves(page, 'save');
      await keyBatch(page, ['Enter']);
      expect(await saveConfirmationVisible(page)).toBe(true);
      await mouseBatch(page, 373, 312, ['press']);
      const frames = await dialogSubmissions(page, async () => {
        await mouseBatch(page, 373, 312, ['release'], { moveFirst: false, key: 'KeyY' });
        await expect.poll(() => saveConfirmationVisible(page)).toBe(false);
        await expect.poll(notice).toContain('进度已保存');
        await ready(page);
      });
      expect(frames.length).toBeGreaterThan(0);
      expect(frames.every(difference => difference > 0)).toBe(true);
    } else {
      await expect.poll(async () => (await diagnostic(page)).screen).toBe('Game');
    }
    expect(errors).toEqual([]);
  });

  test(`slot double-click confirmation preserves the release frame and selection in ${mode}`, async ({ page }) => {
    const errors = await open(page); await freeze(page); await importScenario(page, 'map-seed-1', 2);
    if (mode === 'main-load') await leaveToMenu(page);
    await openSaves(page, mode === 'save' ? 'save' : 'load');
    const confirming = async () => (await diagnostic(page)).controls.some(c => c.id === 'native-confirm-yes');

    // Load the confirmation assets before measuring the timing of submissions.
    await control(page, '选择槽位 2');
    if (mode === 'main-load') await keyBatch(page, ['Enter']);
    else await control(page, mode === 'save' ? '保存' : '读取');
    await expect.poll(confirming).toBe(true);
    await control(page, '取消');
    await control(page, '选择槽位 1');
    await page.evaluate(() => window.__virtualLifeBevy!.input!({ frameMs: 600 }));
    await ready(page);

    const x = mode === 'main-load' ? 426 : 400;
    const y = mode === 'main-load' ? 161 : 115;
    await mouseBatch(page, x, y, ['release', 'press', 'release']);
    expect(await confirming()).toBe(false);
    await page.evaluate(() => window.__virtualLifeBevy!.input!({ frameMs: 79 }));
    await ready(page);

    const slotLabels = async () => {
      const image = png(await page.locator('#game-canvas').screenshot());
      const left = mode === 'main-load' ? 138 : 148;
      const top = mode === 'main-load' ? 120 : 74;
      return [crop(image, left, top, 65, 16), crop(image, left, top + 36, 65, 16)];
    };
    const pink = ({ rgba }: Pixels) => rgba.reduce((count, channel, i) =>
      count + Number(i % 4 === 0 && channel === 255 && rgba[i + 1] === 0 && rgba[i + 2] === 127), 0);
    const listLabels = await slotLabels();
    expect(pink(listLabels[0]!)).toBeGreaterThan(0);
    expect(pink(listLabels[1]!)).toBe(0);

    const submissions = await page.evaluateHandle(() => {
      const prototype = CanvasRenderingContext2D.prototype;
      const put = prototype.putImageData;
      const context = document.querySelector<HTMLCanvasElement>('#game-canvas')!.getContext('2d')!;
      const left = 260, top = 300, width = 20, height = 20;
      const list = context.getImageData(left, top, width, height).data;
      const frames: boolean[] = [];
      prototype.putImageData = function (data: ImageData, ...args: number[]) {
        if (data.width === 640 && data.height === 480) {
          frames.push(list.some((value, i) => {
            const offset = (top + Math.floor(i / (width * 4))) * 640 * 4 + left * 4 + i % (width * 4);
            return data.data[offset] !== value;
          }));
        }
        Reflect.apply(put, this, [data, ...args]);
      };
      return { frames, stop: () => { prototype.putImageData = put; } };
    });
    try {
      // Change the software cursor in the same poll so the list submits a
      // distinct frame even though a release here cannot select the row.
      await mouseBatch(page, x + 3, y, ['press', 'release'], { moveFirst: false });
      await expect.poll(confirming).toBe(true);
      await ready(page);
      const transitions = await submissions.evaluate(({ frames }) => frames.filter((frame, i) => i === 0 || frame !== frames[i - 1]));
      expect(transitions).toEqual([false, true]);
    } finally {
      await submissions.evaluate(({ stop }) => stop());
      await submissions.dispose();
    }
    const confirmingLabels = await slotLabels();
    expect(confirmingLabels.map((label, i) => differingPixels(label, listLabels[i]!))).toEqual([0, 0]);
    await control(page, '取消');
    const cancelledLabels = await slotLabels();
    expect(pink(cancelledLabels[0]!)).toBe(0);
    expect(pink(cancelledLabels[1]!)).toBeGreaterThan(0);
    expect(errors).toEqual([]);
  });
}

test('mouse poll keeps the main menu until a release is the final record', async ({ page }) => {
  const errors = await open(page); await freeze(page);
  for (const later of ['wheel', 'move'] as const) {
    await mouseBatch(page, 300, 150, ['release', later]);
    expect((await diagnostic(page)).screen).toBe('Menu');
  }
  await mouseBatch(page, 300, 150, ['wheel', 'release']);
  expect((await diagnostic(page)).screen).toBe('Profile');
  expect(errors).toEqual([]);
});

test('mouse poll gates both creator buttons', async ({ page }) => {
  const errors = await open(page); await freeze(page); await control(page, '开始新游戏');
  for (const x of [511, 576]) {
    await mouseBatch(page, x, 447, ['release', 'wheel']);
    expect((await diagnostic(page)).screen).toBe('Profile');
  }
  await mouseBatch(page, 576, 447, ['wheel', 'release']);
  expect((await diagnostic(page)).screen).toBe('Menu');
  expect(errors).toEqual([]);
});

test('mouse poll gates help categories and system menu buttons', async ({ page }) => {
  const errors = await open(page); await freeze(page); await importScenario(page, 'map-seed-1');
  const before = (await diagnostic(page)).snapshot;
  await control(page, '综合帮助');
  await mouseBatch(page, 438, 97, ['release', 'wheel']);
  expect((await inspectState(page)).presentation.profile._help?.category ?? 0).toBe(0);
  await mouseBatch(page, 438, 97, ['wheel', 'release']);
  expect((await inspectState(page)).presentation.profile._help.category).toBe(1);
  await keyBatch(page, ['Escape', 'KeyQ']);
  expect((await diagnostic(page)).screen).toBe('Help');
  await keyBatch(page, ['KeyQ', 'Escape']);
  expect((await diagnostic(page)).screen).toBe('Game');

  await control(page, '系统操作');
  await keyBatch(page, ['Escape']);
  expect((await diagnostic(page)).screen).toBe('Options');
  await mouseBatch(page, 309, 133, ['release', 'wheel']);
  expect((await diagnostic(page)).controls.some(c => c.label === '音量设置')).toBe(true);
  await mouseBatch(page, 309, 133, ['wheel', 'release']);
  await keyBatch(page, ['Escape']);
  expect((await inspectState(page)).presentation.profile._optionsPage).toBe('volume');
  await control(page, '返回');
  await control(page, '离开游戏');
  await keyBatch(page, ['Escape']);
  expect((await inspectState(page)).presentation.profile._optionsPage).toBe('menu');
  await control(page, '返回');
  expect((await diagnostic(page)).snapshot).toEqual(before);
  expect(errors).toEqual([]);
});

for (const route of ['main', 'volume', 'exit'] as const) {
  test(`option Back samples only the final mouse record in ${route}`, async ({ page }) => {
    const errors = await open(page);
    await freeze(page);
    if (route !== 'main') {
      await importScenario(page, 'map-seed-1');
      await control(page, '系统操作');
    }
    const before = (await inspectState(page)).state;
    const openPage = () => control(page, route === 'main' ? '游戏选项' : route === 'volume' ? '音量设置' : '离开游戏');
    const stillOpen = async () => {
      const screen = (await diagnostic(page)).screen;
      return route === 'main' ? screen === 'MainOptions' : route === 'exit'
        ? screen === 'ExitConfirm' : (await inspectState(page)).presentation.profile._optionsPage === 'volume';
    };
    const [x, y] = route === 'main' ? [566, 408] as const : [536, 381] as const;
    await openPage();
    for (const later of ['wheel', 'move', 'press'] as const) {
      await mouseBatch(page, x, y, ['press', 'release', later]);
      expect(await stillOpen()).toBe(true);
      await mouseBatch(page, 25, 25, ['release']);
    }
    for (const earlier of ['wheel', 'move'] as const) {
      await mouseBatch(page, x, y, ['press', earlier, 'release']);
      expect(await stillOpen()).toBe(false);
      await openPage();
    }
    await mouseBatch(page, x, y, ['release']);
    expect(await stillOpen()).toBe(false);
    expect((await inspectState(page)).state).toEqual(before);
    expect(errors).toEqual([]);
  });
}

test('length selection samples only the final mouse record', async ({ page }) => {
  const errors = await open(page);
  await freeze(page);
  await control(page, '游戏选项');
  const length = async () => (await inspectState(page)).presentation.profile._lengthPreset ?? 150;
  for (const later of ['wheel', 'move', 'press'] as const) {
    await mouseBatch(page, 321, 172, ['press', 'release', later]);
    expect(await length()).toBe(150);
    await mouseBatch(page, 25, 25, ['release']);
  }
  await mouseBatch(page, 321, 172, ['move', 'release']);
  expect(await length()).toBe(210);
  expect(errors).toEqual([]);
});

async function exitKeyRecords(page: Page, records: readonly (readonly [string, boolean])[]) {
  await page.locator('#game-canvas').evaluate((canvas, records) => {
    for (const [code, down] of records) {
      canvas.dispatchEvent(new KeyboardEvent(down ? 'keydown' : 'keyup', {
        code, key: code.slice(3).toLowerCase(), bubbles: true, cancelable: true,
      }));
    }
  }, records);
}

for (const route of ['main', 'in-game'] as const) {
  test(`exit confirmation samples only the final Y or N record in ${route}`, async ({ page }) => {
    const errors = await open(page);
    await freeze(page);
    await page.evaluate(() => { window.close = () => {}; });
    if (route === 'in-game') {
      await importScenario(page, 'map-seed-1');
      await control(page, '系统操作');
    }
    const openExit = () => control(page, route === 'main' ? '退出游戏' : '离开游戏');
    await openExit();
    await page.locator('#game-canvas').focus();
    for (const key of ['KeyY', 'KeyN']) {
      await keyBatch(page, [key, 'KeyQ']);
      expect((await diagnostic(page)).screen).toBe('ExitConfirm');
      await exitKeyRecords(page, [[key, true], [key, false]]);
      await ready(page);
      expect((await diagnostic(page)).screen).toBe('ExitConfirm');
    }
    await keyBatch(page, ['KeyQ', 'KeyN']);
    expect((await diagnostic(page)).screen).toBe(route === 'main' ? 'Menu' : 'Options');
    await openExit();
    await keyBatch(page, ['KeyY', 'KeyN']);
    expect((await diagnostic(page)).screen).toBe(route === 'main' ? 'Menu' : 'Options');
    await openExit();
    await keyBatch(page, ['Escape', 'KeyQ']);
    expect((await diagnostic(page)).screen).toBe(route === 'main' ? 'Menu' : 'Options');
    await openExit();
    await exitKeyRecords(page, [[route === 'main' ? 'KeyQ' : 'KeyN', true], ['KeyY', true]]);
    if (route === 'main') await expect(page.locator('#game-exited')).toContainText('游戏已退出');
    else await expect.poll(async () => (await diagnostic(page)).screen).toBe('Menu');
    expect(errors).toEqual([]);
  });
}

for (const [target, x, y, key] of [
  ['cancel', 386, 249, 'KeyY'],
  ['back', 536, 381, 'KeyY'],
  ['confirm', 268, 249, 'KeyN'],
] as const) {
  test(`exit confirmation selects Yes before a competing ${target} record`, async ({ page }) => {
    const errors = await open(page);
    await freeze(page);
    await importScenario(page, 'map-seed-1');
    const before = (await inspectState(page)).state;
    await control(page, '系统操作');
    await control(page, '离开游戏');
    await mouseBatch(page, x, y, ['press']);
    await mouseBatch(page, x, y, ['release'], { moveFirst: false, key });
    expect((await diagnostic(page)).screen).toBe('Menu');
    expect((await inspectState(page)).state).toEqual(before);
    expect(errors).toEqual([]);
  });
}

test.describe('exit confirmation loading', () => {
  test.use({ serviceWorkers: 'block' });
  for (const [route, resource, x, y] of [
    ['main', 'install/bmp/pm0201_x.bmp', 314, 302],
    ['in-game', 'install/bmp/pm06e06.bmp', 309, 280],
  ] as const) {
    test(`exit confirmation holds the complete parent during loading in ${route}`, async ({ page }) => {
      const manifest = JSON.parse(readFileSync('assets/manifest.json', 'utf8'));
      const hash = manifest.resources[resource].sha256;
      let release!: () => void;
      const held = new Promise<void>(resolve => { release = resolve; });
      let requested = false;
      await page.route(url => url.pathname.endsWith(`/${hash}.bmp`), async route => {
        requested = true;
        await held;
        await route.continue();
      });
      const canvas = page.locator('#game-canvas');
      try {
        const errors = await open(page);
        await freeze(page);
        if (route === 'in-game') {
          await importScenario(page, 'map-seed-1');
          await control(page, '系统操作');
        }
        await move(page, x, y);
        await page.mouse.down();
        await ready(page);
        const captureCanvas = async () => png(await canvas.screenshot({ style: '#loading-status { visibility: hidden; }' }));
        const parent = await captureCanvas();
        const waiting = await canvasSubmissions(page, [{ x: 200, y: 145, width: 200, height: 180 }], async () => {
          await page.mouse.up();
          await expect.poll(async () => {
            const state = await diagnostic(page);
            return [requested, state.screen, state.loading];
          }).toEqual([true, 'ExitConfirm', true]);
          await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
        });
        expect(waiting).toEqual([]);
        expect(differingPixels(parent, await captureCanvas())).toBe(0);
        release();
        await ready(page);
        expect(differingPixels(parent, png(await canvas.screenshot()))).toBeGreaterThan(0);
        expect(errors).toEqual([]);
      } finally {
        release();
      }
    });
  }
});

async function exitDestination(page: Page, route: 'main' | 'in-game', accept: boolean) {
  if (route === 'main' && accept) {
    await expect(page.locator('#game-exited')).toContainText('游戏已退出');
  } else {
    const screen = route === 'main' || accept ? 'Menu' : 'Options';
    await expect.poll(async () => (await diagnostic(page)).screen).toBe(screen);
    await ready(page);
  }
}

test.describe('buffered exit confirmation', () => {
  test.use({ serviceWorkers: 'block' });
  for (const [route, resource, key, point, accept, overwritten] of [
    ['main', 'install/bmp/pm0201_x.bmp', 'y', null, true, false],
    ['main', 'install/bmp/pm0201_x.bmp', null, [374, 313], false, false],
    ['in-game', 'install/bmp/pm06e06.bmp', 'n', null, false, false],
    ['in-game', 'install/bmp/pm06e06.bmp', null, [268, 249], true, false],
    ['main', 'install/bmp/pm0201_x.bmp', 'y', null, false, true],
    ['in-game', 'install/bmp/pm06e06.bmp', null, [268, 249], false, true],
  ] as const) {
    test(`exit confirmation ${overwritten ? 'replaces' : 'applies'} input received during loading in ${route} via ${key ?? 'mouse'}`, async ({ page }) => {
      const manifest = JSON.parse(readFileSync('assets/manifest.json', 'utf8'));
      const hash = manifest.resources[resource].sha256;
      let release!: () => void;
      const held = new Promise<void>(resolve => { release = resolve; });
      let requested = false;
      await page.route(url => url.pathname.endsWith(`/${hash}.bmp`), async route => {
        requested = true;
        await held;
        await route.continue();
      });
      try {
        const errors = await open(page);
        await freeze(page);
        await page.evaluate(() => { window.close = () => {}; });
        if (route === 'in-game') {
          await importScenario(page, 'map-seed-1');
          await control(page, '系统操作');
        }
        await control(page, route === 'main' ? '退出游戏' : '离开游戏', false);
        await expect.poll(async () => {
          const state = await diagnostic(page);
          return [requested, state.screen, state.loading];
        }).toEqual([true, 'ExitConfirm', true]);
        if (key) await page.keyboard.down(key);
        else if (point) {
          await page.mouse.move(point[0], point[1]);
          await page.mouse.down();
          await page.mouse.up();
        }
        await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
        if (overwritten) {
          if (key) await page.keyboard.down('q');
          else if (point) await page.mouse.move(point[0] + 2, point[1]);
          await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
        }
        expect((await diagnostic(page)).screen).toBe('ExitConfirm');

        const frames = await canvasSubmissions(page, [{ x: 225, y: 159, width: 150, height: 66 }], async () => {
          release();
          if (overwritten) await ready(page);
          else await exitDestination(page, route, accept);
        });
        expect(frames[0]?.[0]).toBeGreaterThan(1000);
        if (overwritten) {
          expect((await diagnostic(page)).screen).toBe('ExitConfirm');
          await control(page, route === 'main' ? '取消' : '取消离开游戏');
          await exitDestination(page, route, false);
        }
        expect(errors).toEqual([]);
      } finally {
        release();
        if (overwritten && key) await page.keyboard.up('q');
        if (key) await page.keyboard.up(key);
      }
    });
  }
});

for (const [route, trigger, point, accept] of [
  ['main', 'yes', [278, 313], true],
  ['main', 'no', [374, 313], false],
  ['main', 'KeyY', null, true],
  ['main', 'KeyN', null, false],
  ['in-game', 'yes', [268, 249], true],
  ['in-game', 'no', [386, 249], false],
  ['in-game', 'back', [506, 351], false],
  ['in-game', 'KeyY', null, true],
  ['in-game', 'KeyN', null, false],
] as const) {
  test(`exit confirmation goes directly to its destination in ${route} via ${trigger}`, async ({ page }) => {
    const errors = await open(page);
    await freeze(page);
    await page.evaluate(() => { window.close = () => {}; });
    if (route === 'in-game') {
      await importScenario(page, 'map-seed-1');
      await control(page, '系统操作');
    }
    await control(page, route === 'main' ? '退出游戏' : '离开游戏');
    if (point) {
      await move(page, point[0], point[1]);
      await page.mouse.down();
      await ready(page);
    } else {
      await move(page, 18, 18);
    }

    const dialog = png(await page.locator('#game-canvas').screenshot());
    const center = { x: 225, y: 159, width: 160, height: 75 };
    const frames = await canvasSubmissions(page, [canvasSample(dialog, center)], async () => {
      if (point) await page.mouse.up();
      else await exitKeyRecords(page, [[trigger, true]]);
      await exitDestination(page, route, accept);
    });
    expect(frames.every(([difference]) => difference! > 1000)).toBe(true);
    expect(errors).toEqual([]);
  });
}

test('exit confirmation accepts a new response after the tab becomes visible', async ({ page }) => {
  const errors = await open(page);
  await freeze(page);
  await control(page, '退出游戏');
  const setHidden = async (hidden: boolean) => {
    await page.evaluate(hidden => {
      if (hidden) Object.defineProperty(document, 'hidden', { configurable: true, value: true });
      else Reflect.deleteProperty(document, 'hidden');
      document.dispatchEvent(new Event('visibilitychange'));
    }, hidden);
    await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
  };
  try {
    await setHidden(true);
    await page.keyboard.press('y');
    expect((await diagnostic(page)).screen).toBe('ExitConfirm');
    await setHidden(false);
    await exitKeyRecords(page, [['KeyN', true]]);
    await exitDestination(page, 'main', false);
    expect(errors).toEqual([]);
  } finally {
    await setHidden(false);
  }
});

for (const row of [
  { fixture: 'inventory', key: 'selectedIndex', initial: 0, next: 2, x: 132, y: 169 },
  { fixture: 'status', key: 'page', initial: 'overview', next: 'skills', x: 582, y: 230 },
  { fixture: 'relationship', key: 'phase', initial: 'main', next: 'meet', x: 401, y: 247 },
]) {
  test(`mouse poll gates the ${row.fixture} release`, async ({ page }) => {
    const errors = await open(page); await freeze(page); await importScenario(page, row.fixture);
    const current = async () => (await inspectState(page)).state.pending.state[row.key];
    expect(await current()).toBe(row.initial);
    await mouseBatch(page, row.x, row.y, ['release', 'wheel']);
    expect(await current()).toBe(row.initial);
    await mouseBatch(page, row.x, row.y, ['wheel', 'release']);
    expect(await current()).toBe(row.next);
    expect(errors).toEqual([]);
  });
}

test('mouse poll gates both status list arrows', async ({ page }) => {
  const errors = await open(page); await freeze(page); await importScenario(page, 'status');
  const scroll = async () => (await inspectState(page)).state.pending.state.scroll;
  for (const [label, x, y] of [['技能一览', 522, 359], ['职业记录', 468, 355]] as const) {
    await control(page, label);
    await mouseBatch(page, x, y, ['release', 'wheel']);
    expect(await scroll()).toBe(0);
    await mouseBatch(page, x, y, ['wheel', 'release']);
    expect(await scroll()).toBe(1);
    await control(page, '返回参数一览');
  }
  expect(errors).toEqual([]);
});

test('the skills list draws only its first tab over the original background', async ({ page }) => {
  const errors = await open(page);
  await freeze(page);
  await importScenario(page, 'status');
  await control(page, '技能一览');
  await move(page, 639, 479);

  const manifest = JSON.parse(readFileSync('assets/manifest.json', 'utf8')) as {
    objects: { sha256: string; path: string }[];
  };
  const asset = (hash: string) => readFileSync(manifest.objects.find(object => object.sha256 === hash)!.path);
  const background = bmp(asset('59496697ed7f13a868cbc7ac8c6a149c9be274947ec94b9c898d15ec38350577'));
  const firstTab = asset('ec8850d7da000498c74fa109767ed72ee62f1d3e7e83aa7ec9c26824e2d38f1d');
  const original = keyedBmp(background, firstTab, 45, 77, 52, 26);
  const screenshot = png(await page.locator('#game-canvas').screenshot());
  expect(differingPixels(crop(screenshot, 45, 77, 82, 26), crop(original, 45, 77, 82, 26))).toBe(0);
  expect(differingPixels(crop(screenshot, 130, 77, 82, 26), crop(original, 130, 77, 82, 26))).toBe(0);
  expect(errors).toEqual([]);
});

test('mouse poll gates property previews after their entrance', async ({ page }, info) => {
  const errors = await open(page); await freeze(page); await importScenario(page, 'status');
  const state = async () => (await inspectState(page)).state.pending.state;
  for (const [label, expectedPage] of [['投资一览', 'investment'], ['住宅一览', 'house']] as const) {
    await control(page, label);
    // Wait for the actual transition, since its early controls deliberately
    // exclude the stable preview's full-screen release target.
    for (let step = 0; (await state()).transition && step < 120; step++) {
      await page.evaluate(() => window.__virtualLifeBevy!.input!({ frameMs: 25 }));
      await ready(page);
    }
    expect((await state()).transition ?? null).toBeNull();
    expect((await state()).openingMosaic ?? null).toBeNull();
    const preview = png(await page.locator('#game-canvas').screenshot({ path: info.outputPath(`${expectedPage}-complete.png`) }));
    let visible = 0;
    for (let i = 0; i < preview.rgba.length; i += 4) {
      visible += Number(Boolean(preview.rgba[i]! | preview.rgba[i + 1]! | preview.rgba[i + 2]!));
    }
    expect(visible).toBeGreaterThan(40_000);
    for (const later of ['wheel', 'move'] as const) {
      await mouseBatch(page, 530, 100, ['release', later]);
      expect((await state()).page).toBe(expectedPage);
    }
    await mouseBatch(page, 530, 100, ['wheel', 'release']);
    expect((await state()).page).toBe('overview');
  }
  expect(errors).toEqual([]);
});

test('property previews use the last buffered key record', async ({ page }) => {
  const errors = await open(page); await freeze(page); await importScenario(page, 'status');
  const state = async () => (await inspectState(page)).state;
  for (const [label, view] of [['投资一览', 'investment'], ['住宅一览', 'house']] as const) {
    const enter = async () => {
      await control(page, label);
      await page.evaluate(() => window.__virtualLifeBevy!.input!({ frameMs: 1000 }));
      await ready(page);
      expect((await state()).pending.state.page).toBe(view);
      expect((await state()).pending.state.transition ?? null).toBeNull();
    };
    await enter();
    const before = await state();
    await keyBatch(page, ['Enter', 'KeyQ']);
    expect((await state()).pending.state.page).toBe(view);
    await keyBatch(page, ['Escape', 'KeyQ']);
    expect((await state()).pending.state.page).toBe(view);
    await keyBatch(page, ['KeyQ', 'Escape']);
    expect((await state()).pending.state.page).toBe('overview');
    const after = await state();
    expect(after.rng).toEqual(before.rng);
    expect(after.turn).toBe(before.turn);

    await enter();
    await keyBatch(page, ['KeyQ', 'Enter']);
    expect((await state()).pending.state.page).toBe('overview');
  }
  expect(errors).toEqual([]);
});

test('house preview starts at zero and runs without a hidden cursor clock', async ({ page }) => {
  const errors = await open(page); await freeze(page); await importScenario(page, 'status');
  const panel = async () => (await inspectState(page)).state.pending.state;
  await advancePresentationFrame(page, 251);
  expect((await inspectState(page)).presentation.runtime.animations['shell-cursor']).toBeDefined();
  await control(page, '住宅一览');
  expect(await panel()).toMatchObject({ page: 'house', clockMs: 0 });

  await advancePresentationFrame(page, 740);
  expect((await panel()).transition ?? null).toBeNull();
  expect((await panel()).clockMs).toBe(740);
  expect((await inspectState(page)).presentation.runtime.animations['shell-cursor']).toBeUndefined();
  expect(errors).toEqual([]);
});

test.describe('property preview asset loading', () => {
  test.use({ serviceWorkers: 'block' });
  for (const [view, label, resource] of [
    ['house', '住宅一览', 'install/jiaju/hre02.bmp'],
    ['investment', '投资一览', 'install/pm0i/social_p.bmp'],
  ] as const) {
    test(`property preview buffers an Escape release while the ${view} assets load`, async ({ page }) => {
      const errors = await open(page); await freeze(page); await importScenario(page, 'status');
      const manifest = JSON.parse(readFileSync('assets/manifest.json', 'utf8'));
      const hash = manifest.resources[resource].sha256;
      let release!: () => void;
      const held = new Promise<void>(resolve => { release = resolve; });
      let requested = false;
      await page.route(url => url.pathname.endsWith(`/${hash}.bmp`), async route => {
        requested = true;
        await held;
        await route.continue();
      });
      const state = async () => (await inspectState(page)).state;
      const panel = async () => (await state()).pending.state;
      try {
        await control(page, label, false);
        await expect.poll(async () => [requested, (await diagnostic(page)).loading]).toEqual([true, true]);
        await page.keyboard.press('Escape');
        await page.evaluate(() => window.__virtualLifeBevy!.input!({ frameMs: 20 }));
        await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
        expect(await panel()).toMatchObject({ page: view, clockMs: 0 });
      } finally {
        release();
      }

      await ready(page);
      if (view === 'house') {
        expect((await panel()).page).toBe('house');
        await page.evaluate(() => window.__virtualLifeBevy!.input!({ frameMs: 740 }));
      }
      await expect.poll(async () => (await panel()).page).toBe('overview');
      expect((await state()).rng.draws).toBe(view === 'house' ? 21774 : 9614);
      expect(errors).toEqual([]);
    });
  }
});

for (const mode of ['main-load', 'save', 'load'] as const) {
  test(`mouse poll gates slot selection in ${mode}`, async ({ page }) => {
    const errors = await open(page); await freeze(page);
    if (mode === 'main-load') {
      await control(page, '继续游戏');
    } else {
      await importScenario(page, 'map-seed-1');
      await openSaves(page, mode);
    }
    const x = 240, y = mode === 'main-load' ? 161 : 115;
    const xText = mode === 'main-load' ? 138 : 148;
    const yText = mode === 'main-load' ? 156 : 110;
    const selectedPixels = async () => {
      const image = crop(png(await page.locator('#game-canvas').screenshot()), xText, yText, 80, 16);
      let pink = 0;
      for (let i = 0; i < image.rgba.length; i += 4) {
        if (image.rgba[i] === 255 && image.rgba[i + 1] === 0 && image.rgba[i + 2] === 127) pink++;
      }
      return pink;
    };
    await page.evaluate(() => window.__virtualLifeBevy!.input!({ frameMs: 600 }));
    await ready(page);
    const before = (await diagnostic(page)).snapshot;
    expect(await selectedPixels()).toBe(0);
    await mouseBatch(page, x, y, ['release', 'wheel']);
    expect(await selectedPixels()).toBe(0);
    await mouseBatch(page, x, y, ['wheel', 'release']);
    expect(await selectedPixels()).toBeGreaterThan(0);
    expect((await diagnostic(page)).controls.some(c => c.id === 'native-confirm-yes')).toBe(false);
    expect((await diagnostic(page)).snapshot).toEqual(before);
    expect(errors).toEqual([]);
  });
}

async function leaveToMenu(page: Page): Promise<void> {
  await control(page, '系统操作');
  await control(page, '离开游戏');
  await control(page, '确定离开游戏');
  expect((await diagnostic(page)).screen).toBe('Menu');
}

function crop(image: Pixels, x: number, y: number, width: number, height: number): Pixels {
  const rgba = new Uint8Array(width * height * 4);
  for (let row = 0; row < height; row++) {
    const from = ((y + row) * image.width + x) * 4;
    rgba.set(image.rgba.subarray(from, from + width * 4), row * width * 4);
  }
  return { width, height, rgba };
}

test('starting another life clears workstar after it visibly enabled chosen dice', async ({ page }, info) => {
  const errors = await open(page);
  await freeze(page);
  await create(page);
  await freeze(page);
  await page.locator('#game-canvas').focus();
  await ready(page);
  for (const letter of 'workstar') {
    await page.keyboard.down(letter);
    await ready(page);
    await page.keyboard.up(letter);
    await ready(page);
  }
  await ready(page);
  expect((await diagnostic(page)).snapshot.canChooseDie).toBe(true);
  expect((await diagnostic(page)).controls.filter(c => c.enabled && c.label.startsWith('选择 '))).toHaveLength(8);

  await leaveToMenu(page);
  await create(page);
  await freeze(page);
  const seq = (await diagnostic(page)).snapshot.lastSeq;
  await control(page, '掷骰子');
  expect((await diagnostic(page)).snapshot.lastSeq).not.toBe(seq);
  expect((await diagnostic(page)).controls.filter(c => c.enabled && c.label.startsWith('选择 '))).toHaveLength(0);
  await move(page, 639, 479);
  await page.screenshot({ path: info.outputPath('new-life-cleared-workstar.png') });
  expect(errors).toEqual([]);
});

for (const gesture of ['drag-in release', 'inclusive bottom-right corner']) {
  test(`original main-menu buttons accept ${gesture}`, async ({ page }) => {
    const errors = await open(page);
    await freeze(page);
    if (gesture === 'drag-in release') {
      await move(page, 200, 150);
      await page.mouse.down();
      await ready(page);
      await move(page, 300, 150);
      await page.mouse.up();
      await ready(page);
    } else {
      // Original 0x459a20/0x45aae0 use inclusive right and bottom coordinates.
      await clickAt(page, 392, 168);
    }
    expect((await diagnostic(page)).screen).toBe('Profile');
    expect(errors).toEqual([]);
  });
}

test('save slots distinguish the narrow single-click area from wide double-click activation', async ({ page }, info) => {
  const errors = await open(page);
  await freeze(page);
  await importScenario(page, 'map-seed-1');
  await leaveToMenu(page);
  await control(page, '继续游戏');
  await move(page, 639, 479);
  const firstSelected = png(await page.locator('#game-canvas').screenshot());
  // 0x4597a0 detects adjacent mouse releases by time, even across controls.
  await page.evaluate(() => window.__virtualLifeBevy!.input!({ frameMs: 600 }));
  await ready(page);
  await clickAt(page, 200, 161);
  await move(page, 639, 479);
  const secondSelected = png(await page.locator('#game-canvas').screenshot());
  expect(differingPixels(crop(firstSelected, 134, 117, 273, 21), crop(secondSelected, 134, 117, 273, 21))).toBeGreaterThan(0);
  await page.evaluate(() => window.__virtualLifeBevy!.input!({ frameMs: 600 }));
  await ready(page);

  // Original main-menu single click ends at x407; double click ends at x477.
  await clickAt(page, 450, 125);
  await move(page, 639, 479);
  const tailSelected = png(await page.locator('#game-canvas').screenshot());
  expect(differingPixels(crop(secondSelected, 134, 117, 273, 57), crop(tailSelected, 134, 117, 273, 57))).toBe(0);
  expect((await diagnostic(page)).controls.some(c => c.id === 'native-confirm-yes')).toBe(false);
  await page.screenshot({ path: info.outputPath('single-click-tail-keeps-second-slot.png') });
  await clickAt(page, 450, 125);
  expect((await diagnostic(page)).screen).toBe('Saves');
  expect((await diagnostic(page)).controls.some(c => c.id === 'native-confirm-yes' && c.enabled)).toBe(true);
  await page.screenshot({ path: info.outputPath('double-click-tail-opens-confirmation.png') });
  await control(page, '取消');
  expect((await diagnostic(page)).screen).toBe('Saves');
  await move(page, 639, 479);
  const activated = png(await page.locator('#game-canvas').screenshot());
  expect(differingPixels(crop(firstSelected, 134, 117, 273, 21), crop(activated, 134, 117, 273, 21))).toBe(0);
  expect(errors).toEqual([]);
});

test('the idle map uses only the last buffered keyboard event for F and cheat letters', async ({ page }) => {
  const errors = await open(page); await freeze(page); await create(page);
  const canvas = page.locator('#game-canvas');
  await canvas.focus(); await ready(page);
  const before = await inspectState(page);
  // Neither DOM event can be processed by Bevy before this same JS task ends.
  await canvas.evaluate(target => {
    for (const [code, key] of [['KeyF', 'f'], ['KeyX', 'x']]) {
      target.dispatchEvent(new KeyboardEvent('keydown', { code, key, bubbles: true }));
    }
  });
  await ready(page);
  expect((await inspectState(page)).presentation.profile._showFps ?? false).toBe(false);
  await canvas.evaluate(target => {
    for (const [code, key] of [['Enter', 'Enter'], ['KeyW', 'w'], ['KeyO', 'o']]) {
      target.dispatchEvent(new KeyboardEvent('keydown', { code, key, bubbles: true }));
    }
  });
  await ready(page);
  const after = await inspectState(page);
  expect(after.presentation.profile._secretBuffer ?? '').toBe('');
  expect(after.state).toEqual(before.state);
  expect(errors).toEqual([]);
});

test('a map button release wins over a keyboard command in the same poll', async ({ page }) => {
  const errors = await open(page); await freeze(page); await create(page);
  const canvas = page.locator('#game-canvas');
  await canvas.focus();
  for (const [code, key] of [['KeyF', 'f'], ['Enter', 'Enter'], ['KeyW', 'w']] as const) {
    const before = await inspectState(page);
    await page.mouse.move(584, 373);
    await page.mouse.down();
    await ready(page);
    // Send both records in one task through the production Winit event listeners.
    await canvas.evaluate((target, { code, key }) => {
      const bounds = target.getBoundingClientRect();
      target.dispatchEvent(new KeyboardEvent('keydown', { code, key, bubbles: true }));
      target.dispatchEvent(new PointerEvent('pointerup', {
        clientX: bounds.x + 584, clientY: bounds.y + 373,
        pointerId: 1, pointerType: 'mouse', button: 0, buttons: 0, bubbles: true,
      }));
    }, { code, key });
    await expect.poll(async () => (await diagnostic(page)).screen).toBe('Options');
    const after = await inspectState(page);
    expect(after.state).toEqual(before.state);
    expect(after.presentation.profile._showFps).toEqual(before.presentation.profile._showFps);
    expect(after.presentation.profile._secretBuffer).toEqual(before.presentation.profile._secretBuffer);
    await page.mouse.up();
    await page.keyboard.up(key);
    await control(page, '返回');
  }
  expect(errors).toEqual([]);
});

test('F renders the original map number at 501,26 and never overlays the system page', async ({ page }, info) => {
  const errors = await open(page);
  await freeze(page);
  await create(page);
  await freeze(page);
  await move(page, 639, 479);
  const before = png(await page.locator('#game-canvas').screenshot());
  await setMapFps(page, true);
  expect((await inspectState(page)).presentation.profile._showFps).toBe(true);
  await advancePresentationFrame(page, 1);
  const enabled = png(await page.locator('#game-canvas').screenshot({ path: info.outputPath('original-fps-map.png') }));
  expect(differingPixels(crop(before, 0, 0, 80, 16), crop(enabled, 0, 0, 80, 16))).toBe(0);
  expect(differingPixels(crop(before, 501, 26, 48, 16), crop(enabled, 501, 26, 48, 16))).toBeGreaterThan(0);

  await control(page, '系统操作');
  await move(page, 639, 479);
  const systemEnabled = png(await page.locator('#game-canvas').screenshot({ path: info.outputPath('system-without-fps-overlay.png') }));
  await control(page, '返回');
  await setMapFps(page, false);
  expect((await inspectState(page)).presentation.profile._showFps).toBe(false);
  await control(page, '系统操作');
  await move(page, 639, 479);
  const systemDisabled = png(await page.locator('#game-canvas').screenshot());
  expect(differingPixels(systemEnabled, systemDisabled)).toBe(0);
  await page.setViewportSize({ width: 390, height: 844 });
  await ready(page);
  await page.screenshot({ path: info.outputPath('system-without-fps-portrait.png') });
  expect(errors).toEqual([]);
});

test('native load preserves the current FPS switch and next-life length preference', async ({ page }, info) => {
  const errors = await open(page); await freeze(page);
  await control(page, '游戏选项'); await control(page, '游戏长度 290');
  await control(page, '返回');
  await create(page); await freeze(page);
  await page.locator('#game-canvas').focus(); await ready(page);
  await setMapFps(page, true);
  await openSaves(page, 'save'); await saveSelected(page);
  await waitForSaveReturn(page); await control(page, '读取游戏'); await loadSelected(page);
  await freeze(page);
  expect((await inspectState(page)).presentation.profile).toMatchObject({ _showFps: true, _lengthPreset: 290 });
  await move(page, 639, 479);
  const enabled = png(await page.locator('#game-canvas').screenshot({ path: info.outputPath('fps-preserved-after-load.png') }));
  await setMapFps(page, false);
  await advancePresentationFrame(page, 1);
  const disabled = png(await page.locator('#game-canvas').screenshot());
  expect(differingPixels(crop(enabled, 501, 26, 48, 16), crop(disabled, 501, 26, 48, 16))).toBeGreaterThan(0);
  await openSaves(page, 'load'); await loadSelected(page); await freeze(page);
  expect((await inspectState(page)).presentation.profile._showFps).toBe(false);
  await leaveToMenu(page); await control(page, '游戏选项');
  expect((await inspectState(page)).presentation.profile._lengthPreset).toBe(290);
  await page.setViewportSize({ width: 390, height: 844 }); await ready(page);
  await page.screenshot({ path: info.outputPath('length-preserved-after-load-portrait.png') });
  await control(page, '返回');
  await control(page, '开始新游戏');
  expect((await inspectState(page)).presentation.profile).toMatchObject({ _showFps: false, _lengthPreset: 290 });
  expect(errors).toEqual([]);
});

for (const [kind, fixture] of [
  ['statShop', 'activity-native-stat-shop-browse'],
  ['itemShop', 'activity-native-item-shop-browse'],
  ['equipmentWorkshop', 'activity-native-equipment-workshop-purchase'],
  ['career', 'activity-native-career-select'],
  ['housing', 'activity-native-housing-purchase'],
] as const) {
  test(`${kind} keeps its animated back button ready throughout a real hover and exits on release`, async ({ page }, info) => {
    const errors = await open(page);
    // Keep the real clock running: entering the hovered resource used to evict
    // its idle partner, repeatedly freeze loading, and discard the click.
    await importScenario(page, fixture);
    if (kind === 'itemShop') {
      await control(page, '继续');
    } else if (kind === 'career' || kind === 'housing') {
      await page.keyboard.press('Enter'); await ready(page);
    }
    await move(page, 639, 479);
    const before = await diagnostic(page);
    expect(before.snapshot.nativeView).toMatchObject({ kind });
    const backId = kind === 'housing' ? 'native-housing-back' : 'native-back';
    const back = before.controls.find(control => control.id === backId && control.enabled);
    expect(back).toBeDefined();
    const box = (await page.locator('#game-canvas').boundingBox())!;
    const observations = page.evaluate(async backId => {
      const samples: { loading: boolean; backEnabled: boolean }[] = [];
      const start = performance.now();
      do {
        const state = window.__virtualLifeBevy!.diagnostics;
        samples.push({ loading: state.loading, backEnabled: state.controls.some(control => control.id === backId && control.enabled) });
        await new Promise(requestAnimationFrame);
      } while (performance.now() - start < 700);
      return samples;
    }, backId);
    await page.mouse.move(box.x + (back!.bounds.x + back!.bounds.width / 2) * box.width / 640,
      box.y + (back!.bounds.y + back!.bounds.height / 2) * box.height / 480);
    const samples = await observations;
    expect(samples.length).toBeGreaterThan(1);
    expect(samples.filter(sample => sample.loading || !sample.backEnabled)).toEqual([]);
    expect((await inspectState(page)).presentation.hover).toBe(backId);
    expect((await diagnostic(page)).snapshot).toEqual(before.snapshot);
    await page.screenshot({ path: info.outputPath(`${kind}-back-hover.png`) });
    await page.mouse.down();
    await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
    await page.mouse.up();
    await ready(page);
    await expect.poll(async () => ((await diagnostic(page)).snapshot.nativeView as { kind: string } | undefined)?.kind).not.toBe(kind);
    expect(errors).toEqual([]);
  });
}

test.describe('first contact with a native return button', () => {
  test.use({ hasTouch: true });
  for (const [kind, fixture, backId] of [
    ['inventory', 'inventory', 'panel-back'],
    ['housing', 'activity-native-housing-purchase', 'native-housing-back'],
  ] as const) {
    for (const method of ['mouse', 'touch'] as const) {
      test(`${kind} accepts a first ${method} release without warming its hover resource`, async ({ page }, info) => {
        const errors = await open(page); await freeze(page);
        await importScenario(page, fixture);
        if (kind === 'housing') { await page.keyboard.press('Enter'); await ready(page); }
        await move(page, 639, 479);
        const back = (await diagnostic(page)).controls.find(control => control.id === backId && control.enabled);
        expect(back).toBeDefined();
        const box = (await page.locator('#game-canvas').boundingBox())!;
        const x = box.x + (back!.bounds.x + back!.bounds.width / 2) * box.width / 640;
        const y = box.y + (back!.bounds.y + back!.bounds.height / 2) * box.height / 480;
        // No ready/hover delay between entering and pressing: the former first
        // resource load could discard this release even on the local server.
        if (method === 'mouse') {
          await page.mouse.move(x, y);
          await page.mouse.down();
          await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
          await page.mouse.up();
        } else {
          await page.touchscreen.tap(x, y);
        }
        await ready(page);
        await expect.poll(async () => (await diagnostic(page)).controls.some(control => control.id === backId)).toBe(false);
        await page.screenshot({ path: info.outputPath(`${kind}-first-${method}-return.png`) });
        expect(errors).toEqual([]);
      });
    }
  }
});

test('the original long fortune questionnaire scrolls on first click and keeps held arrows ready', async ({ page }, info) => {
  const errors = await open(page); await freeze(page);
  // Generated by NewGame(seed31), workstar, die6, shop exit and die7.
  await importScenario(page, 'activity-native-fortune-long-scroll');
  await page.keyboard.press('Enter'); await ready(page);
  await move(page, 639, 479);
  const before = (await diagnostic(page)).snapshot;
  expect(before.nativeView).toMatchObject({ kind: 'fortune', recordId: 48 });
  const arrow = (await diagnostic(page)).controls.find(control => control.id === 'fortune-scroll-down');
  expect(arrow).toBeDefined();
  const box = (await page.locator('#game-canvas').boundingBox())!;
  const x = box.x + (arrow!.bounds.x + arrow!.bounds.width / 2) * box.width / 640;
  const y = box.y + (arrow!.bounds.y + arrow!.bounds.height / 2) * box.height / 480;
  const scroll = async () => (await inspectState(page)).presentation.profile._nativeFortune.scroll;
  const loadingFrames = (duration: number) => page.evaluate(async duration => {
    let loading = 0;
    const start = performance.now();
    do {
      if (window.__virtualLifeBevy!.diagnostics.loading) loading++;
      await new Promise(requestAnimationFrame);
    } while (performance.now() - start < duration);
    return loading;
  }, duration);
  expect(await scroll()).toBe(0);
  const firstContact = loadingFrames(700);
  await page.mouse.move(x, y); await page.mouse.down();
  await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
  await page.mouse.up();
  expect(await firstContact).toBe(0);
  await expect.poll(scroll).toBe(10);
  const held = loadingFrames(400);
  await page.mouse.down();
  expect(await held).toBe(0);
  expect((await inspectState(page)).presentation.pressed).toBe('fortune-scroll-down');
  await page.mouse.up(); await ready(page);
  await expect.poll(scroll).toBe(20);
  expect((await diagnostic(page)).snapshot).toEqual(before);
  await page.screenshot({ path: info.outputPath('fortune48-first-click-and-held-arrow.png') });
  expect(errors).toEqual([]);
});

test('career scrollbar follows a held mouse, stops outside its track, and retains arrow control', async ({ page }, info) => {
  const errors = await open(page); await freeze(page);
  await importScenario(page, 'activity-native-career-select');
  await page.keyboard.press('Enter'); await ready(page);
  const before = (await diagnostic(page)).snapshot;
  const scroll = async () => (await inspectState(page)).presentation.profile._nativePanel.scroll;
  expect(await scroll()).toBe(0);
  await move(page, 157, 99); await page.mouse.down(); await ready(page);
  await move(page, 157, 219);
  await expect.poll(scroll).toBe(14);
  await move(page, 300, 95);
  expect(await scroll()).toBe(14);
  await move(page, 157, 100);
  await expect.poll(scroll).toBe(1);
  await page.mouse.up(); await ready(page);
  await move(page, 157, 219);
  expect(await scroll()).toBe(1);
  await control(page, '下一项职业');
  expect(await scroll()).toBe(2);
  await clickAt(page, 157, 219);
  await expect.poll(scroll).toBe(14);
  expect((await diagnostic(page)).snapshot).toEqual(before);
  await move(page, 639, 479);
  await page.screenshot({ path: info.outputPath('career-scrollbar-mouse.png') });
  expect(errors).toEqual([]);
});

test('career buttons use the last mouse record of the frame', async ({ page }) => {
  const errors = await open(page);
  await freeze(page);
  await importScenario(page, 'activity-native-career-select');
  await page.keyboard.press('Enter'); await ready(page);
  const panel = async () => (await inspectState(page)).presentation.profile._nativePanel;

  await mouseBatch(page, 157, 249, ['release', 'wheel']);
  expect((await panel()).scroll).toBe(0);
  await mouseBatch(page, 157, 249, ['wheel', 'release']);
  expect((await panel()).scroll).toBe(1);

  await control(page, '士兵');
  await mouseBatch(page, 487, 435, ['release', 'wheel']);
  expect((await panel()).selection).toBe(4);
  await mouseBatch(page, 487, 435, ['wheel', 'release']);
  expect((await panel()).selection).toBe(-1);

  await mouseBatch(page, 576, 415, ['release', 'wheel']);
  expect((await diagnostic(page)).controls.some(c => c.id === 'native-back' && c.enabled)).toBe(true);
  await control(page, '士兵');
  await mouseBatch(page, 422, 435, ['release', 'wheel']);
  expect(await panel()).toMatchObject({ phase: 'menu', selection: 4 });
  await mouseBatch(page, 422, 435, ['wheel', 'release']);
  expect((await panel()).phase).toBe('accepted');
  expect(errors).toEqual([]);
});

test.describe('career scrollbar touch input', () => {
  test.use({ hasTouch: true, viewport: { width: 390, height: 844 } });
  test('dragging the track works and a cancelled touch cannot keep scrolling', async ({ page, context }, info) => {
    const errors = await open(page); await freeze(page);
    await importScenario(page, 'activity-native-career-select');
    await page.keyboard.press('Enter'); await ready(page);
    const before = (await diagnostic(page)).snapshot;
    const box = (await page.locator('#game-canvas').boundingBox())!;
    const scale = Math.min(box.width / 640, box.height / 480);
    const point = (x: number, y: number) => ({
      x: box.x + (box.width - 640 * scale) / 2 + (x + 0.5) * scale,
      y: box.y + (box.height - 480 * scale) / 2 + (y + 0.5) * scale, id: 9,
    });
    const cdp = await context.newCDPSession(page);
    const scroll = async () => (await inspectState(page)).presentation.profile._nativePanel.scroll;
    await cdp.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [point(157, 99)] }); await ready(page);
    await cdp.send('Input.dispatchTouchEvent', { type: 'touchMove', touchPoints: [point(157, 219)] }); await ready(page);
    await expect.poll(scroll).toBe(14);
    await cdp.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] }); await ready(page);
    // Revisiting rows in one contact must not load a label and discard capture.
    await cdp.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [point(157, 219)] }); await ready(page);
    await cdp.send('Input.dispatchTouchEvent', { type: 'touchMove', touchPoints: [point(157, 99)] }); await ready(page);
    await expect.poll(scroll).toBe(0);
    await cdp.send('Input.dispatchTouchEvent', { type: 'touchMove', touchPoints: [point(157, 219)] }); await ready(page);
    await expect.poll(scroll).toBe(14);
    await cdp.send('Input.dispatchTouchEvent', { type: 'touchCancel', touchPoints: [] }); await ready(page);
    await move(page, 157, 100);
    expect(await scroll()).toBe(14);
    // A new touch that begins outside the track must not acquire its drag.
    await cdp.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [point(300, 95)] }); await ready(page);
    await cdp.send('Input.dispatchTouchEvent', { type: 'touchMove', touchPoints: [point(157, 100)] }); await ready(page);
    await cdp.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] }); await ready(page);
    expect(await scroll()).toBe(14);
    expect((await diagnostic(page)).snapshot).toEqual(before);
    await page.screenshot({ path: info.outputPath('career-scrollbar-touch-portrait.png') });
    expect(errors).toEqual([]);
  });
});

function mainMenuArtwork() {
  const manifest = JSON.parse(readFileSync('assets/manifest.json', 'utf8'));
  const ui = JSON.parse(readFileSync('assets/catalog/native-shell.json', 'utf8'));
  const bitmap = (resource: string) => {
    const digest = manifest.resources[`install/bmp/${resource}.bmp`].sha256;
    return readFileSync(`assets/game/objects/${digest.slice(0, 2)}/${digest}.bmp`);
  };
  const palette = bitmap('pm0201');
  return (resource: string): Buffer => {
    const strips = bitmap(resource);
    const mapped = new Map<number, number>(ui.gdi.menu.indexMaps[`install/bmp/${resource}.bmp`]);
    const colors = strips.readUInt32LE(46) || 256;
    for (let color = 0; color < colors; color++) {
      const source = 54 + 4 * (mapped.get(color) ?? color);
      palette.copy(strips, 54 + 4 * color, source, source + 4);
    }
    return strips;
  };
}

function mainMenuButtonSamples(button: number, cel = 2): CanvasSample[] {
  const artwork = mainMenuArtwork();
  return [143, 192, 241, 290].flatMap((top, index) => {
    const pixels = bmp(artwork(`pm020${index + 2}`));
    // The cursor is at (300, top + 10) for the selected button. Exclude
    // only the 24×15 area that its bitmap can cover on this strip.
    const rectangles = index === button ? [
      { x: 0, y: 0, width: 155, height: 10 },
      { x: 0, y: 10, width: 63, height: 15 },
      { x: 87, y: 10, width: 68, height: 15 },
    ] : [{ x: 0, y: 0, width: 155, height: 25 }];
    const sourceY = index === button ? cel * 25 : 0;
    return rectangles.map(({ x, y, width, height }) => ({
      x: x + 237, y: y + top, width, height,
      rgba: Array.from(crop(pixels, x, y + sourceY, width, height).rgba),
    }));
  });
}

function canvasSample(image: Pixels, rect: Omit<CanvasSample, 'rgba'> = { x: 24, y: 60, width: 128, height: 64 }): CanvasSample {
  const { x, y, width, height } = rect;
  return { ...rect, rgba: Array.from(crop(image, x, y, width, height).rgba) };
}

test.describe('main menu departure', () => {
  for (const [y, destination] of [[153, 'Profile'], [202, 'Saves'], [251, 'MainOptions']] as const) {
    test(`opens ${destination} without resubmitting the menu`, async ({ page }) => {
      const errors = await open(page);
      await freeze(page);
      await move(page, 300, y);
      await page.mouse.down();
      await ready(page);
      const menu = canvasSample(png(await page.locator('#game-canvas').screenshot()));
      const frames = await canvasSubmissions(page, [menu], async () => {
        await page.mouse.up();
        await expect.poll(async () => (await diagnostic(page)).screen).toBe(destination);
        await ready(page);
      });
      expect(frames.length).toBeGreaterThan(0);
      expect(frames.every(([difference]) => difference! > 1000)).toBe(true);
      expect(errors).toEqual([]);
    });
  }
});

test.describe('main menu first buffered poll', () => {
  test.use({ serviceWorkers: 'block' });

  async function holdMenuBitmap(page: Page, filename: string) {
    const { resources } = JSON.parse(readFileSync('assets/manifest.json', 'utf8'));
    const hash = resources[`install/bmp/${filename}.bmp`].sha256;
    let allow!: () => void;
    const gate = new Promise<void>(resolve => { allow = resolve; });
    let requested = false;
    await page.route(url => url.pathname.endsWith(`/${hash}.bmp`), async route => {
      requested = true;
      await gate;
      await route.continue();
    });
    return { allow, requested: () => requested };
  }

  async function startWhileMenuIsLoading(page: Page, requested: () => boolean) {
    await page.goto('./');
    await expect.poll(async () => (await diagnostic(page)).controls.some(control =>
      control.id === 'native-presentation-continue'), { timeout: 90_000 }).toBe(true);
    await page.keyboard.down('Escape');
    try {
      await expect.poll(async () => (await diagnostic(page)).controls.some(control => control.id === 'menu-0')).toBe(true);
    } finally {
      await page.keyboard.up('Escape');
    }
    await expect.poll(async () => [requested(), (await diagnostic(page)).loading]).toEqual([true, true]);
  }

  async function samplePointer(page: Page) {
    await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
  }

  const center = { x: 225, y: 159, width: 160, height: 75 };
  function exitDialogCenter(): CanvasSample {
    const pixels = bmp(mainMenuArtwork()('pm0201_x'));
    return { ...center, rgba: Array.from(crop(pixels, 13, 7, center.width, center.height).rgba) };
  }

  function hoveredExitButton(): CanvasSample {
    const artwork = mainMenuArtwork();
    const pixels = keyedBmp(bmp(artwork('pm0201_x')), artwork('pm0201_y'), 37, 149, 25, 25);
    // At (300, 302) the cursor can cover the right edge of Yes.
    return { x: 249, y: 301, width: 50, height: 25, rgba: Array.from(crop(pixels, 37, 149, 50, 25).rgba) };
  }

  for (const [index, y, destination] of [[0, 153, 'Profile'], [1, 202, 'Saves'], [2, 251, 'MainOptions'], [3, 302, 'ExitConfirm']] as const) {
    test(`honors the initial release before displaying ${destination}`, async ({ page }) => {
      const held = await holdMenuBitmap(page, 'pm0201');
      try {
        await startWhileMenuIsLoading(page, held.requested);
        await page.mouse.click(300, y);
        await samplePointer(page);
        const samples = index === 3 ? [exitDialogCenter(), hoveredExitButton()]
          : [canvasSample(bmp(mainMenuArtwork()('pm0201')))];
        const frames = await canvasSubmissions(page, samples, async () => {
          held.allow();
          await expect.poll(async () => (await diagnostic(page)).screen).toBe(destination);
          await ready(page);
        });
        if (index === 3) expect(frames[0]).toEqual(samples.map(() => 0));
        else {
          expect(frames.length).toBeGreaterThan(0);
          expect(frames.every(([difference]) => difference! > 1000)).toBe(true);
        }
      } finally {
        held.allow();
      }
    });
  }

  for (const later of ['move', 'wheel', 'other release'] as const) {
    test(`uses a later ${later} instead of the first release`, async ({ page }) => {
      const held = await holdMenuBitmap(page, 'pm0201');
      try {
        await startWhileMenuIsLoading(page, held.requested);
        await page.mouse.click(300, 153);
        await samplePointer(page);
        if (later === 'move') await page.mouse.move(500, 390);
        else if (later === 'wheel') await page.mouse.wheel(0, 120);
        else await page.mouse.click(300, 251);
        await samplePointer(page);
        const samples = later === 'other release' ? [canvasSample(bmp(mainMenuArtwork()('pm0201')))]
          : later === 'move' ? mainMenuButtonSamples(-1) : mainMenuButtonSamples(0, 1);
        const frames = await canvasSubmissions(page, samples, async () => {
          held.allow();
          const screen = later === 'other release' ? 'MainOptions' : 'Menu';
          await expect.poll(async () => (await diagnostic(page)).screen).toBe(screen);
          await ready(page);
        });
        if (later === 'other release') {
          expect(frames.length).toBeGreaterThan(0);
          expect(frames.every(([difference]) => difference! > 1000)).toBe(true);
        } else expect(frames[0]).toEqual(samples.map(() => 0));
      } finally {
        held.allow();
      }
    });
  }

  for (const decision of ['n', 'y'] as const) {
    test(`keeps the black canvas until the first confirmation is ready for ${decision}`, async ({ page }) => {
      const menu = await holdMenuBitmap(page, 'pm0201');
      const dialog = await holdMenuBitmap(page, 'pm0201_x');
      try {
        await startWhileMenuIsLoading(page, menu.requested);
        await page.evaluate(() => { window.close = () => {}; });
        await page.mouse.click(300, 302);
        await samplePointer(page);
        const blank = { ...center, rgba: Array(center.width * center.height * 4).fill(0) };
        const frames = await canvasSubmissions(page, [exitDialogCenter(), blank], async () => {
          menu.allow();
          await expect.poll(async () => {
            const state = await diagnostic(page);
            return [state.screen, state.loading, dialog.requested()];
          }).toEqual(['ExitConfirm', true, true]);
          await page.mouse.move(39, 41);
          await page.keyboard.down(decision);
          await samplePointer(page);
          dialog.allow();
          await exitDestination(page, 'main', decision === 'y');
        });
        expect(frames[0]?.[0]).toBe(0);
        expect(frames.slice(1).every(([dialogDifference]) => dialogDifference! > 1000)).toBe(true);
        if (decision === 'n') expect(frames[1]?.[1]).toBeGreaterThan(1000);
      } finally {
        menu.allow();
        dialog.allow();
      }
    });
  }
});

test.describe('main menu hover audio', () => {
  const id = 'ui-profile-hover';
  const wave = 'install/wav/btnmove.wav';

  async function audio(page: Page) {
    return page.evaluate(id => window.__virtualLifeBevy!.inspect!().then(result => {
      const runtime = JSON.parse(result.presentationJson).runtime as {
        frame_number: number;
        one_shots: { id: string; resource_id: string; restart_serial: number; position_ms: number }[];
      };
      const { audio: tracks } = result as unknown as {
        audio: { id: string; entity: string; resource: string; serial: number; originMs: number }[];
      };
      return {
        frame: runtime.frame_number,
        cue: runtime.one_shots.find(sound => sound.id === id),
        tracks: tracks.filter(track => track.id === id),
      };
    }), id);
  }

  async function poll(page: Page, elapsed = 1) {
    const before = (await audio(page)).frame;
    await page.evaluate(frameMs => window.__virtualLifeBevy!.input!({ frameMs }), elapsed);
    await expect.poll(async () => (await audio(page)).frame).toBe(before + 1);
    return audio(page);
  }

  for (const [index, y, label] of [[0, 153, 'new game'], [2, 251, 'game options']] as const) {
    test(`dragging onto ${label} keeps the pressed art silent`, async ({ page }) => {
      const errors = await open(page);
      await freeze(page);
      await page.mouse.move(100, 100);
      await page.mouse.down();
      expect((await poll(page)).cue).toBeUndefined();
      const samples = mainMenuButtonSamples(index);
      const frames = await canvasSubmissions(page, samples, async () => {
        await page.mouse.move(300, y);
        for (let i = 0; i < 2; i++) {
          const state = await poll(page);
          expect(state.cue).toBeUndefined();
          expect(state.tracks).toEqual([]);
        }
      });
      expect(frames[0]).toEqual(samples.map(() => 0));
      await page.mouse.move(100, 100);
      await poll(page);
      await page.mouse.up();
      expect((await poll(page)).cue).toBeUndefined();
      await page.mouse.move(300, y);
      const entered = (await poll(page)).cue;
      expect(entered).toMatchObject({ resource_id: wave, position_ms: 0 });
      expect((await poll(page)).cue?.restart_serial).toBe(entered?.restart_serial);
      expect((await poll(page, 75)).cue).toBeUndefined();
      expect(errors).toEqual([]);
    });

    for (const extraHover of [false, true]) {
      test(`${label} ${extraHover ? 'settled' : 'fresh'} hover preserves its buffer while held`, async ({ page }) => {
        const errors = await open(page);
        await freeze(page);
        await page.mouse.move(100, 100);
        await poll(page);
        await page.mouse.move(300, y);
        const first = (await poll(page)).cue;
        expect(first).toMatchObject({ resource_id: wave, position_ms: 0 });
        await expect.poll(async () => (await audio(page)).tracks[0]?.serial).toBe(first?.restart_serial);
        const entity = (await audio(page)).tracks[0]?.entity;
        if (extraHover) await poll(page);
        const samples = mainMenuButtonSamples(index);
        const frames = await canvasSubmissions(page, samples, async () => {
          await page.mouse.down();
          for (let i = 0; i < 3; i++) {
            const state = await poll(page);
            expect(state.cue?.restart_serial).toBe(first?.restart_serial);
            expect(state.tracks.map(track => track.entity)).toEqual([entity]);
          }
        });
        expect(frames[0]).toEqual(samples.map(() => 0));
        const afterTail = (await poll(page, 75)).cue;
        if (extraHover) expect(afterTail).toBeUndefined();
        else {
          expect(afterTail).toMatchObject({ resource_id: wave, position_ms: 0 });
          expect(afterTail?.restart_serial).not.toBe(first?.restart_serial);
          await expect.poll(async () => (await audio(page)).tracks[0]?.serial).toBe(afterTail?.restart_serial);
          expect((await audio(page)).tracks).toHaveLength(1);
        }
        await page.mouse.move(100, 100);
        await page.mouse.up();
        await poll(page);
        expect((await diagnostic(page)).screen).toBe('Menu');
        expect(errors).toEqual([]);
      });
    }
  }
});

test.describe('profile departure', () => {
  for (const [buttonX, destination] of [[480, 'Game'], [545, 'Menu']] as const) {
    test(`opens ${destination} without resubmitting the creator`, async ({ page }) => {
      const errors = await open(page);
      await freeze(page);
      await control(page, '开始新游戏');
      await move(page, buttonX + 30, 446);
      await page.mouse.down();
      await ready(page);
      const creator = canvasSample(png(await page.locator('#game-canvas').screenshot()));
      const frames = await canvasSubmissions(page, [creator], async () => {
        await page.mouse.up();
        await expect.poll(async () => (await diagnostic(page)).screen).toBe(destination);
        await ready(page);
      });
      expect(frames.every(([difference]) => difference! > 1000)).toBe(true);
      if (destination === 'Game') expect((await diagnostic(page)).snapshot.player).toMatchObject({ name: '丁马克' });
      expect(errors).toEqual([]);
    });
  }
});

function mainOptionsSamples(
  pressed: readonly number[], point: readonly [number, number],
  options: { hover?: number; thumb?: number } = {},
): CanvasSample[] {
  const manifest = JSON.parse(readFileSync('assets/manifest.json', 'utf8'));
  const shell = JSON.parse(readFileSync('assets/catalog/native-shell.json', 'utf8'));
  type Bitmap = { resource: string; x: number; y: number; width: number; height: number };
  const main = shell.mainOptions as {
    background: Bitmap;
    buttons: (Bitmap & { length: number; frameHeight: number })[];
    track: Bitmap; thumb: Bitmap; back: Bitmap[];
  };
  const load = (name: string) => {
    const digest = manifest.resources[name].sha256;
    return readFileSync(`assets/game/objects/${digest.slice(0, 2)}/${digest}.bmp`);
  };
  const palette = load(main.background.resource);
  const paletteOffset = 14 + palette.readUInt32LE(14);
  const image = bmp(palette);
  const blit = (rect: Bitmap, sourceY = 0) => {
    const bytes = load(rect.resource);
    const map = new Map<number, number>(shell.gdi.mainOptions.indexMaps[rect.resource]);
    const height = bytes.readInt32LE(22);
    const stride = (rect.width + 3) & ~3;
    const start = bytes.readUInt32LE(10);
    for (let y = 0; y < rect.height; y++) for (let x = 0; x < rect.width; x++) {
      const row = height > 0 ? height - 1 - sourceY - y : sourceY + y;
      const raw = bytes[start + row * stride + x]!;
      const index = map.get(raw) ?? raw;
      if (index === 1) continue;
      const color = paletteOffset + 4 * index;
      image.rgba.set([palette[color + 2]!, palette[color + 1]!, palette[color]!, 255],
        4 * ((y + rect.y) * image.width + x + rect.x));
    }
  };
  const rectangles: Omit<CanvasSample, 'rgba'>[] = [];
  for (const button of main.buttons) {
    const rect = { ...button, height: button.frameHeight };
    const frame = pressed.includes(button.length) ? 2 : button.length === options.hover ? 1 : 0;
    blit(rect, frame * button.frameHeight);
    rectangles.push(rect);
  }
  blit(main.track);
  const thumbY = main.track.y - (main.thumb.height - main.track.height) / 2;
  blit({ ...main.thumb, x: options.thumb ?? 319, y: thumbY });
  rectangles.push({ x: main.track.x, y: thumbY, width: main.track.width, height: main.thumb.height });
  return rectangles.flatMap(({ x, y, width, height }) => {
    const left = Math.max(x, point[0]);
    const right = Math.min(x + width, point[0] + 24);
    const top = Math.max(y, point[1]);
    const bottom = Math.min(y + height, point[1] + 24);
    const visible = left < right && top < bottom ? [
      { x, y, width, height: top - y },
      { x, y: bottom, width, height: y + height - bottom },
      { x, y: top, width: left - x, height: bottom - top },
      { x: right, y: top, width: x + width - right, height: bottom - top },
    ] : [{ x, y, width, height }];
    return visible.filter(rect => rect.width && rect.height).map(rect => ({
      ...rect, rgba: Array.from(crop(image, rect.x, rect.y, rect.width, rect.height).rgba),
    }));
  });
}

test.describe('main options selection and return', () => {
  for (const [x, selected] of [[321, 210], [265, 130], [345, 210], [385, 250]] as const) {
    test(`draws only the selected length ${selected} after releasing at ${x}`, async ({ page }) => {
      const errors = await open(page);
      await freeze(page);
      await control(page, '游戏选项');
      await move(page, x, 176);
      await page.mouse.down();
      await ready(page);
      const samples = mainOptionsSamples([selected], [x, 176]);
      const frames = await canvasSubmissions(page, samples, async () => {
        await page.mouse.up();
        await ready(page);
      });
      expect(frames[0]).toEqual(samples.map(() => 0));
      expect((await inspectState(page)).presentation.profile._lengthPreset).toBe(selected);
      const settled = mainOptionsSamples([selected], [500, 300]);
      const next = await canvasSubmissions(page, settled, () => move(page, 500, 300));
      expect(next.at(-1)).toEqual(settled.map(() => 0));
      expect(errors).toEqual([]);
    });
  }

  test('main options Back returns directly to the menu', async ({ page }) => {
    const errors = await open(page);
    await freeze(page);
    await control(page, '游戏选项');
    await move(page, 566, 408);
    await page.mouse.down();
    await ready(page);
    const options = canvasSample(png(await page.locator('#game-canvas').screenshot()));
    const frames = await canvasSubmissions(page, [options], async () => {
      await page.mouse.up();
      await expect.poll(async () => (await diagnostic(page)).screen).toBe('Menu');
      await ready(page);
    });
    expect(frames.length).toBeGreaterThan(0);
    expect(frames.every(([difference]) => difference! > 1000)).toBe(true);
    expect(errors).toEqual([]);
  });
});

test.describe('main options first buffered poll', () => {
  test.use({ serviceWorkers: 'block' });
  for (const kind of ['length release', 'return release', 'later wheel', 'held length', 'held volume'] as const) {
    test(`uses the ${kind} on the first ready frame`, async ({ page }) => {
      const assets = JSON.parse(readFileSync('assets/manifest.json', 'utf8'));
      const digest = assets.resources['install/bmp/pm0501.bmp'].sha256;
      const match = (url: URL) => url.pathname.endsWith(`/${digest}.bmp`);
      let requested = false;
      let allow!: () => void;
      const gate = new Promise<void>(resolve => { allow = resolve; });
      await page.route(match, async route => {
        requested = true;
        await gate;
        await route.fulfill({ path: `assets/game/objects/${digest.slice(0, 2)}/${digest}.bmp` });
      });
      try {
        const errors = await open(page);
        await freeze(page);
        await control(page, '游戏选项', false);
        await expect.poll(() => requested).toBe(true);
        expect(await diagnostic(page)).toMatchObject({ screen: 'MainOptions', loading: true });
        const back = kind === 'return release';
        const volume = kind === 'held volume';
        const held = kind === 'held length' || volume;
        const point = back ? [566, 408] as const : volume ? [367, 326] as const : [321, 172] as const;
        await page.mouse.move(point[0], point[1]);
        await page.mouse.down();
        await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
        if (!held) await page.mouse.up();
        if (kind === 'later wheel') await page.mouse.wheel(0, 120);
        await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
        const pressed = kind === 'length release' ? [210] : kind === 'held length' ? [150, 210] : [150];
        const samples = back ? [canvasSample(bmp(readFileSync(`assets/game/objects/${digest.slice(0, 2)}/${digest}.bmp`)))]
          : mainOptionsSamples(pressed, point, { hover: kind === 'later wheel' ? 210 : undefined, thumb: volume ? 367 : 319 });
        const frames = await canvasSubmissions(page, samples, async () => {
          allow();
          await ready(page);
          await expect.poll(async () => (await diagnostic(page)).screen).toBe(back ? 'Menu' : 'MainOptions');
        });
        if (back) {
          expect(frames.length).toBeGreaterThan(0);
          expect(frames.every(([difference]) => difference! > 1000)).toBe(true);
        } else expect(frames[0]).toEqual(samples.map(() => 0));
        const { presentation } = await inspectState(page);
        expect(presentation.profile._lengthPreset).toBe(kind === 'length release' ? 210 : 150);
        if (volume) expect(presentation.volume).toBe(83);
        if (held) {
          await move(page, 500, 300);
          await page.mouse.up();
        }
        expect(errors).toEqual([]);
      } finally {
        allow();
        await page.unroute(match);
      }
    });
  }
});
