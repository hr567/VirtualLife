// Real keys and pointer events drive each original minigame. The test API only
// supplies frame time and read-only observations; fixtures are public routes.
import { test, expect, type Page } from '@playwright/test';
import { createHash } from 'node:crypto';
import { control, diagnostic, freeze, importScenario, inspectState, open, ready } from './helpers';
import { differingPixels, png } from './images';

test.use({ viewport: { width: 640, height: 480 } });
async function state(page: Page): Promise<any> { return ((await diagnostic(page)).snapshot.pending as any)?.state; }
async function step(page: Page, frameMs: number): Promise<void> {
  const before = (await inspectState(page)).presentation.time_ms;
  await page.evaluate(frameMs => window.__virtualLifeBevy!.input!({ frameMs }), frameMs);
  // Browser RAFs can run before the browser app consumes its queued frame.
  // Observe the actual application clock before inspecting the resulting cues.
  if (frameMs > 0) await expect.poll(async () => (await inspectState(page)).presentation.time_ms).toBe(before + frameMs);
  await ready(page);
}
async function setup(page: Page, game: string): Promise<string[]> {
  const errors = await open(page);
  page.on('console', message => { if (message.type() === 'error') errors.push(message.text()); });
  await freeze(page); await importScenario(page, `activity-minigame-${game}-ready`);
  await page.locator('#game-canvas').focus(); await ready(page);
  expect((await state(page)).phase).toBe('ready');
  await expect(page.locator('#game-canvas')).toHaveAttribute('data-renderer', 'canvas2d');
  return errors;
}
async function advanceUntil(page: Page, condition: 'memorize' | 'choose' | 'nextRound' | 'rewardCounter' | 'complete' | 'armour', frameMs: number, limit = 600): Promise<void> {
  const reached = await page.evaluate(async ({ condition, frameMs, limit }) => {
    const api = window.__virtualLifeBevy!;
    const matches = () => {
      const pending = api.diagnostics.snapshot.pending as any;
      const state = pending?.state;
      if (condition === 'complete') return pending?.game !== 'tracking';
      if (condition === 'nextRound') return state?.phase === 'reveal' || state?.phase === 'summary';
      if (condition === 'rewardCounter') return state?.phase === 'reward' && state.reward?.valuePhase === 2;
      if (condition === 'armour') return state?.targets?.some((target: any) => target.phase === 2 && target.kind === 1 && target.hits === 0);
      return state?.phase === condition;
    };
    for (let frames = 0; frames < limit;) {
      if (matches()) return true;
      if (!api.diagnostics.loading) { api.input!({ frameMs }); frames++; }
      await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
    }
    return matches();
  }, { condition, frameMs, limit });
  await ready(page);
  expect(reached, `Original minigame did not reach ${condition}: ${JSON.stringify(await state(page))}`).toBe(true);
}

for (const game of ['fire', 'hammer', 'fist', 'gas', 'firebee', 'tracking']) {
  test(`${game} help accepts its original key set and press or release edge`, async ({ page }, info) => {
    const errors = await setup(page, game);
    const before = await state(page);
    const invalid = ['fire', 'hammer'].includes(game) ? 'Escape' : game === 'fist' ? 'ArrowUp' : 'Space';
    await page.keyboard.press(invalid); await ready(page);
    expect(await state(page)).toEqual(before);
    const valid = game === 'fist' || game === 'tracking' ? 'Escape' : 'Enter';
    await page.keyboard.down(valid); await ready(page);
    expect((await state(page)).phase).toBe(game === 'gas' ? 'ready' : game === 'tracking' ? 'reveal' : 'playing');
    await page.keyboard.up(valid); await ready(page);
    expect((await state(page)).phase).toBe(game === 'tracking' ? 'reveal' : 'playing');
    await page.screenshot({ path: info.outputPath(`${game}-started-with-native-key.png`) });
    expect(errors).toEqual([]);
  });
}

for (const game of ['fire', 'hammer']) {
  test(`${game} help observes the held native mouse buttons at the canvas edge`, async ({ page }) => {
    const errors = await setup(page, game);
    const box = (await page.locator('#game-canvas').boundingBox())!;
    await page.mouse.move(box.x, box.y); await ready(page);
    expect((await inspectState(page)).presentation.pointer).toEqual([0, 0]);
    await page.mouse.down({ button: 'right' }); await ready(page);
    expect((await state(page)).phase).toBe('playing');
    await page.mouse.up({ button: 'right' }); await ready(page);
    expect(errors).toEqual([]);
  });
}

test('tracking retains F1 instructions and automatically completes all three original feedback rounds and the summary', async ({ page }, info) => {
  test.setTimeout(360_000);
  const errors = await setup(page, 'tracking');
  const intelligence = ((await diagnostic(page)).snapshot.stats as any).intelligence as number;
  await page.keyboard.press('Enter'); await ready(page);
  const rounds: any[] = [];
  for (let round = 1; round <= 3; round++) {
    await advanceUntil(page, 'memorize', 17);
    expect((await state(page)).round).toBe(round);
    if (round === 1) {
      const before = await state(page), rng = (await inspectState(page)).state.rng;
      await page.keyboard.press('F1'); await ready(page);
      expect((await state(page)).phase).toBe('help');
      await step(page, 1000);
      expect((await state(page)).objects).toEqual(before.objects);
      expect((await inspectState(page)).state.rng).toEqual(rng);
      await page.keyboard.press('Escape'); await ready(page);
      expect((await state(page)).phase).toBe('memorize');
    }
    await control(page, '开始追踪');
    expect((await state(page)).phase).toBe('shuffleWait');
    const stationary = (await state(page)).objects;
    await step(page, 999);
    expect((await state(page)).phase).toBe('shuffleWait');
    expect((await state(page)).objects).toEqual(stationary);
    await step(page, 1);
    expect((await state(page)).phase).toBe('shuffle');
    await advanceUntil(page, 'choose', 71);
    const target = (await state(page)).target as number;
    await control(page, `选择第 ${target + 1} 个`);
    expect((await state(page)).phase).toBe('roundResult');
    expect((await state(page)).selected).toBe(target);
    expect((await diagnostic(page)).controls.some(control => control.id === 'tracking-next')).toBe(false);
    await page.keyboard.press('Enter'); await page.keyboard.press('Space'); await ready(page);
    expect((await state(page)).phase).toBe('roundResult');
    await advanceUntil(page, 'nextRound', 71);
    const entry = await state(page);
    rounds.push(entry);
    if (round < 3) {
      const firstDraw = (await inspectState(page)).presentation.runtime.tracking_actor_frame;
      expect(firstDraw).toMatchObject({ round: round + 1, phase: 'reveal', after: entry.objects });
      expect(firstDraw.before.map((actor: { x: number }) => actor.x)).toEqual(
        entry.objects.map((actor: { x: number }) => actor.x + 1),
      );
      await step(page, 17);
      const secondDraw = (await inspectState(page)).presentation.runtime.tracking_actor_frame;
      expect(secondDraw.before).toEqual(firstDraw.after);
    } else {
      expect(entry.animations[7]).toMatchObject({ frame: 0, initial: false, lastTick: entry.clockMs });
    }
  }
  expect((await state(page)).phase).toBe('summary');
  expect((await state(page)).outcomes).toEqual([true, true, true]);
  // Preserve the exact public-route snapshot for a second, manual exit branch.
  // It is restored through the normal legacy-file import without editing state.
  const summarySave = await page.evaluate(async () => (await window.__virtualLifeBevy!.inspect!()).domain);
  const summaryFile = JSON.stringify({
    format: 'virtual-life-bevy-save', version: 1, savedAt: new Date().toISOString(),
    contentId: JSON.parse(summarySave).contentHash, payload: summarySave,
    checksum: createHash('sha256').update(summarySave).digest('hex'),
  });
  await info.attach('tracking-summary-public.vlsave.json', { body: summaryFile, contentType: 'application/json' });
  await page.keyboard.press('Space'); await ready(page);
  expect((await state(page)).phase).toBe('summary');
  const emptyWin = png(await page.locator('#game-canvas').screenshot({ path: info.outputPath('tracking-original-summary.png') }));
  await step(page, 72); await step(page, 72);
  const visibleWin = png(await page.locator('#game-canvas').screenshot({ path: info.outputPath('tracking-visible-wina.png') }));
  const visibleWinPixels = differingPixels(visibleWin, emptyWin);
  expect(visibleWinPixels, 'WINA must draw nonempty graphics after its transparent initial frame').toBeGreaterThan(0);
  expect((await state(page)).animations[7].frame).toBeGreaterThan(0);
  await step(page, 1855); expect((await state(page)).phase).toBe('summary');
  const beforeExit = png(await page.locator('#game-canvas').screenshot());
  await step(page, 1); expect((await state(page)).phase).toBe('summary');
  expect((await state(page)).summaryFinished).toBe(true);
  const lastWin = png(await page.locator('#game-canvas').screenshot({ path: info.outputPath('tracking-last-wina-at-2000ms.png') }));
  expect(differingPixels(lastWin, beforeExit), 'The 2000ms exit frame still displays WINA before the original final flip').toBe(0);
  await step(page, 1); expect((await state(page)).phase).toBe('reward');
  expect(differingPixels(png(await page.locator('#game-canvas').screenshot()), lastWin)).toBeGreaterThan(0);
  await advanceUntil(page, 'rewardCounter', 1601, 20);
  await page.keyboard.press('Escape'); await ready(page);
  await step(page, 17);
  await advanceUntil(page, 'complete', 1501, 100);
  expect(((await diagnostic(page)).snapshot.stats as any).intelligence).toBe(Math.min(9999, intelligence + Math.trunc(intelligence / 10)));
  await page.reload(); await ready(page); await freeze(page);
  await control(page, '继续游戏');
  const picking = page.waitForEvent('filechooser');
  await control(page, '导入 .n2');
  await (await picking).setFiles({ name: 'tracking-summary-public.json', mimeType: 'application/json', buffer: Buffer.from(summaryFile) });
  await expect.poll(async () => (await diagnostic(page)).screen).toBe('Game'); await ready(page);
  await page.locator('#game-canvas').focus();
  expect((await state(page)).phase).toBe('summary');
  const emptyEnterWin = png(await page.locator('#game-canvas').screenshot());
  await step(page, 72); await step(page, 72);
  const beforeEnter = png(await page.locator('#game-canvas').screenshot());
  const visibleEnterWinPixels = differingPixels(beforeEnter, emptyEnterWin);
  expect(visibleEnterWinPixels, 'The Enter branch must also retain visible WINA graphics').toBeGreaterThan(0);
  expect((await state(page)).animations[7].frame).toBeGreaterThan(0);
  await page.keyboard.down('Enter'); await ready(page);
  expect((await state(page)).summaryExitRequested).toBe(true);
  expect((await state(page)).phase).toBe('summary');
  await step(page, 1);
  expect((await state(page)).summaryFinished).toBe(true);
  expect((await state(page)).phase).toBe('summary');
  const enterExit = png(await page.locator('#game-canvas').screenshot({ path: info.outputPath('tracking-last-wina-on-enter.png') }));
  expect(differingPixels(enterExit, beforeEnter), 'Enter retains the final WINA drawing through its exit flip').toBe(0);
  await page.keyboard.up('Enter'); await ready(page);
  await step(page, 1); expect((await state(page)).phase).toBe('reward');
  expect(differingPixels(png(await page.locator('#game-canvas').screenshot()), enterExit)).toBeGreaterThan(0);
  await info.attach('tracking-wina-visible-pixels.json', {
    body: JSON.stringify({ visibleWinPixels, visibleEnterWinPixels, automaticBoundaryMs: 72 + 72 + 1855 + 1 }),
    contentType: 'application/json',
  });
  await info.attach('tracking-three-rounds.json', { body: JSON.stringify(rounds), contentType: 'application/json' });
  expect(errors).toEqual([]);
});

test('hammer emits original spawn and armour-hit sounds through one shared player per resource', async ({ page }, info) => {
  test.setTimeout(180_000);
  const errors = await setup(page, 'hammer');
  await page.keyboard.press('Enter'); await ready(page);
  await advanceUntil(page, 'armour', 71, 500);
  const before = await state(page), index = before.targets.findIndex((target: any) => target.phase === 2 && target.kind === 1 && target.hits === 0);
  const samples: any[] = [];
  for (let hit = 1; hit <= 3; hit++) {
    await page.keyboard.press('Numpad' + (index + 1)); await ready(page);
    const current = await state(page);
    expect(current.targets[index].hits).toBe(hit);
    expect(current.targets[index].phase).toBe(hit === 3 ? 4 : 2);
    expect(current.score).toBe(before.score + (hit === 3 ? 5 : 0));
    expect(current.soundEvents).toContainEqual([index, hit === 3 ? 2 : 3]);
    await step(page, 1); // The frozen clock must render the sound-producing frame.
    const inspected = await inspectState(page);
    const cues = inspected.presentation.runtime.one_shots.filter((cue: any) => cue.id.startsWith('hammer-sound-'));
    if (!cues.some((cue: any) => cue.id === `hammer-sound-${hit === 3 ? 2 : 3}`)) {
      await info.attach(`hammer-hit-${hit}-missing-cue.json`, {
        body: JSON.stringify({ hit, current, first: inspected, subsequent: await inspectState(page) }),
        contentType: 'application/json',
      });
    }
    expect(cues.filter((cue: any) => cue.id === `hammer-sound-${hit === 3 ? 2 : 3}`)).toHaveLength(1);
    expect(new Set(cues.map((cue: any) => cue.resource_id)).size).toBe(cues.length);
    const audio = await page.evaluate(async () => (await window.__virtualLifeBevy!.inspect!() as any).audio);
    expect(audio.filter((track: any) => track.id === `hammer-sound-${hit === 3 ? 2 : 3}`)).toHaveLength(1);
    if (hit === 2) {
      const firstCue = samples[0].cues.find((cue: any) => cue.id === 'hammer-sound-3');
      const firstPlayer = samples[0].audio.find((track: any) => track.id === 'hammer-sound-3');
      expect(cues.find((cue: any) => cue.id === 'hammer-sound-3').restart_serial).toBe(firstCue.restart_serial);
      const player = audio.find((track: any) => track.id === 'hammer-sound-3');
      expect(player.entity).toBe(firstPlayer.entity); expect(player.serial).toBe(firstPlayer.serial);
    }
    samples.push({ current, cues, audio });
  }
  await info.attach('hammer-shared-sound-observations.json', { body: JSON.stringify(samples), contentType: 'application/json' });
  expect(errors).toEqual([]);
});
