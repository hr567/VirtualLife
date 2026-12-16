// Browser plugin is unavailable. Real mouse/keyboard input drives the game;
// the test-only inspector observes actual Bevy AudioSink instances and cursors.
import { test, expect, type Page } from '@playwright/test';
import { control, diagnostic, importScenario, loadSelected, open as openGame, openSaves, ready } from './helpers';
import { useReferenceProjection } from './reference';

interface AudioTrack {
  id: string; entity: string; resource: string; serial: number;
  originMs: number; paused: boolean | null; positionMs: number | null;
}
interface AudioSample { audio: AudioTrack[]; cue?: string; frame?: number; phase: string; loading: boolean }
interface AudioObservation { samples: AudioSample[]; running: boolean }
declare global { interface Window { __turnAudioObservation?: AudioObservation } }

test.use({ viewport: { width: 640, height: 480 } });
async function open(page: Page): Promise<string[]> {
  const errors = await openGame(page);
  page.on('console', message => {
    if (message.type() === 'error') errors.push(message.text());
  });
  await expect(page.locator('#game-canvas')).toHaveAttribute('data-renderer', 'webgpu');
  return errors;
}
async function tracks(page: Page): Promise<AudioTrack[]> {
  return page.evaluate(async () => (await window.__virtualLifeBevy!.inspect!() as unknown as { audio: AudioTrack[] }).audio);
}
async function mapTrack(page: Page): Promise<AudioTrack> {
  await expect.poll(async () => typeof (await tracks(page)).find(track => track.id === 'map-music')?.paused).toBe('boolean');
  const track = (await tracks(page)).find(track => track.id === 'map-music');
  expect(track).toBeDefined(); return track!;
}
async function observe(page: Page): Promise<void> {
  await page.evaluate(() => {
    const observation: AudioObservation = { samples: [], running: true };
    window.__turnAudioObservation = observation;
    void (async () => {
      while (observation.running) {
        const inspected = await window.__virtualLifeBevy!.inspect!() as unknown as { audio: AudioTrack[]; presentation: { runtime: { sequence?: { cues: { kind: string; frame: number }[] } } } };
        const cue = inspected.presentation.runtime.sequence?.cues[0];
        const state = window.__virtualLifeBevy!.diagnostics;
        observation.samples.push({ audio: inspected.audio, cue: cue?.kind, frame: cue?.frame, phase: String(state.snapshot.phase), loading: state.loading });
        await new Promise(requestAnimationFrame);
      }
    })();
  });
}
async function observations(page: Page): Promise<AudioSample[]> {
  return page.evaluate(() => {
    const observed = window.__turnAudioObservation!; observed.running = false; return observed.samples;
  });
}
async function enableChosenDie(page: Page): Promise<void> {
  await page.locator('#game-canvas').focus(); await ready(page);
  for (const letter of 'workstar') {
    await page.keyboard.down(letter); await ready(page);
    await page.keyboard.up(letter); await ready(page);
  }
  expect((await diagnostic(page)).snapshot.canChooseDie).toBe(true);
}

// This public-command fixture was produced by NewGame/OpenStatus/close.
// Actual sink pause/play and position are read against the running wall clock.
test('a public map turn stops the same music player at landing and resumes it after N1', async ({ page }, info) => {
  test.setTimeout(420_000);
  await useReferenceProjection(page);
  const errors = await open(page); await importScenario(page, 'map-seed-1');
  await enableChosenDie(page);
  await expect.poll(async () => (await mapTrack(page)).paused).toBe(false);
  const initial = await mapTrack(page);
  await observe(page);
  await control(page, '选择 1 点');
  await expect.poll(async () => {
    const state = await diagnostic(page), track = await mapTrack(page);
    const cue = await page.evaluate(async () => ((await window.__virtualLifeBevy!.inspect!()).presentation as { runtime: { sequence?: { cues: { kind: string }[] } } }).runtime.sequence?.cues[0]?.kind);
    return !state.loading && cue !== 'motion' && state.snapshot.phase === 'event' && track.paused;
  }, { timeout: 30_000 }).toBe(true);
  const stopped = await mapTrack(page);
  expect(stopped.entity).toBe(initial.entity); expect(stopped.serial).toBe(initial.serial);
  await page.waitForTimeout(350);
  expect((await mapTrack(page)).positionMs).toBe(stopped.positionMs);
  await page.screenshot({ path: info.outputPath('landing-stopped-map-music.png') });
  // Finish the event with controls actually exposed by the running game.
  for (let action = 0; action < 30; action++) {
    const actionable = ['event-continue', 'choice-0', 'minigame-start', 'tracking-next', 'tracking-choose-0', 'spirit-continue', 'level-continue', 'mission-continue', 'allocation-confirm', 'allocation-auto', 'native-presentation-continue'];
    // Original tracking feedback and summary now advance automatically. F1
    // remains visible during those phases and is not a request to proceed.
    // Each real-time shuffle and settling sequence can span many software
    // frames. Wait for the actual next choice without advancing the game clock.
    await expect.poll(async () => (await diagnostic(page)).controls.some(c => c.enabled && (c.label === '掷骰子' || actionable.includes(c.id))), {
      timeout: 100_000, message: 'The turn exposes the next action or returns to the roll control',
    }).toBe(true);
    const state = await diagnostic(page);
    if (state.controls.some(c => c.enabled && c.label === '掷骰子')) break;
    const next = actionable
      .map(id => state.controls.find(c => c.enabled && c.id === id)).find(Boolean);
    expect(next, JSON.stringify(state.controls)).toBeDefined();
    const pending = state.snapshot.pending as { options?: { nodeId?: number }[] } | null;
    if (next!.id === 'choice-0' && pending?.options?.some(option => option.nodeId !== undefined)) {
      await page.keyboard.down('Enter');
      try {
        await expect.poll(async () => (await diagnostic(page)).snapshot.lastSeq).not.toBe(state.snapshot.lastSeq);
      } finally {
        await page.keyboard.up('Enter');
      }
      await ready(page);
    } else if (next!.bounds.width > 0) await control(page, next!.label);
    else { await page.keyboard.press('Escape'); await ready(page); }
  }
  await expect.poll(async () => (await diagnostic(page)).controls.some(c => c.enabled && c.label === '掷骰子')).toBe(true);
  await expect.poll(async () => (await mapTrack(page)).paused).toBe(false);
  const resumed = await mapTrack(page);
  expect(resumed.entity).toBe(initial.entity); expect(resumed.serial).toBe(initial.serial);
  await expect.poll(async () => (await mapTrack(page)).positionMs).toBeGreaterThan(stopped.positionMs!);
  const samples = await observations(page);
  expect(samples.some(sample => sample.cue === 'motion' && sample.audio.some(track => track.id === 'map-music' && track.entity === initial.entity && track.paused === false))).toBe(true);
  expect(samples.some(sample => sample.phase === 'event' && sample.audio.some(track => track.id === 'map-music' && track.entity === initial.entity && track.paused === true))).toBe(true);
  await info.attach('map-turn-audio.json', { body: JSON.stringify({ initial, stopped, resumed, samples }), contentType: 'application/json' });
  expect(errors).toEqual([]);
});

test('same-map native load creates a fresh paused player until the original ingress finishes', async ({ page }, info) => {
  const errors = await open(page); await importScenario(page, 'map-seed-1');
  await expect.poll(async () => (await mapTrack(page)).paused).toBe(false);
  await expect.poll(async () => (await mapTrack(page)).positionMs).toBeGreaterThan(0);
  const old = await mapTrack(page);
  await openSaves(page, 'load');
  expect((await mapTrack(page)).entity).toBe(old.entity);
  expect((await mapTrack(page)).paused).toBe(false);
  await observe(page);
  await loadSelected(page, false);
  await expect.poll(async () => (await diagnostic(page)).controls.some(c => c.enabled && c.label === '掷骰子'), { timeout: 30_000 }).toBe(true);
  await expect.poll(async () => (await mapTrack(page)).paused).toBe(false);
  const loaded = await mapTrack(page), samples = await observations(page);
  expect(loaded.entity).not.toBe(old.entity); expect(loaded.serial).not.toBe(old.serial);
  expect(loaded.resource).toBe(old.resource); expect(loaded.originMs).toBe(0);
  const ingress = samples.filter(sample => sample.cue === 'light-enter' && (sample.frame ?? 0) > 1 && !sample.loading)
    .flatMap(sample => sample.audio.filter(track => track.id === 'map-music' && track.serial === loaded.serial && track.paused !== null));
  expect(ingress.length).toBeGreaterThan(0);
  expect(ingress.every(track => track.entity === loaded.entity && track.paused === true)).toBe(true);
  await info.attach('native-load-audio.json', { body: JSON.stringify({ old, loaded, samples }), contentType: 'application/json' });
  await page.screenshot({ path: info.outputPath('native-load-music-resumed.png') });
  expect(errors).toEqual([]);
});

for (const map of ['desert', 'play', 'business', 'acient']) {
  test('travel map ' + map + ' retains its own audio player through system and save pages', async ({ page }, info) => {
    const errors = await open(page); await importScenario(page, 'map-' + map);
    await expect.poll(async () => (await mapTrack(page)).paused).toBe(false);
    const before = await mapTrack(page);
    expect(before.resource).toBe('cd/data/music/' + map + '.wav');
    await control(page, '系统操作');
    expect(await mapTrack(page)).toMatchObject({ entity: before.entity, resource: before.resource, serial: before.serial, paused: false });
    await control(page, '保存游戏');
    expect(await mapTrack(page)).toMatchObject({ entity: before.entity, resource: before.resource, serial: before.serial, paused: false });
    await control(page, '返回'); await control(page, '返回');
    expect(await mapTrack(page)).toMatchObject({ entity: before.entity, resource: before.resource, serial: before.serial, paused: false });
    await page.screenshot({ path: info.outputPath('travel-' + map + '-audio.png') });
    expect(errors).toEqual([]);
  });
}
