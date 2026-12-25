// Real NewGame/prologue and an unchanged public fire-ready save reach the two
// native light cues. Only the existing AudioContext is suspended/resumed.
// Light advances once per presentation update; enter alone has a final 100 ms
// hold. Neither cue waits for the 3.778 s WAV or for the audio device to finish.
import { expect, test, type Page } from '@playwright/test';
import { createHash } from 'node:crypto';
import { readFile, writeFile } from '../support/resources';
import path from 'node:path';
import { control, diagnostic, open, ready } from './helpers';

type Mode = 'enter' | 'leave';
const sourcePath = path.resolve('tests/fixtures/browser-light-departure-public.json');
const sourceSha256 = 'd6f93f2a3e1dad6835f94dd6382012822eff15004aa6853e6bf35fe675853934';
const payloadSha256 = '1b47caf1a18bbc53be13d632983dc807a984de36c7fd84778cd01963029162b7';
const targetId = 'map-light';
const resource = 'install/wav/light.wav';
const decoderDurationMs = 3777; // Original PCM: 3777.778 ms; AudioTrack floors milliseconds.
const soft = expect.configure({ soft: true });

interface Track {
  id: string; entity: string; serial: number; resource: string; originMs: number; durationMs: number;
  paused: boolean | null; positionMs: number | null; expectedPositionMs: number | null; preserveCursor: boolean | null;
}
interface Stop extends Omit<Track, 'expectedPositionMs' | 'preserveCursor'> {
  empty: boolean | null; reason: string; appTimeMs: number;
}
interface DeviceClock { identity: number; state: AudioContextState; timeMs: number }
interface Cue {
  kind: string; elapsedMs: number; frame: number; serial: number; started: boolean;
  clockStarted: boolean; stepMs: number; soundStartedMs: number | null; data: Record<string, unknown>;
}
interface Sample {
  requestedAt: number; completedAt: number; requestedStage: string; completedStage: string;
  appTimeMs: number; frameNumber: number; screen: string; loading: boolean;
  revision: number | null; lastSeq: number | null; turn: number | null;
  publicLife: { stage: number; stageTurn: number; traveling: boolean } | null;
  mapId: string | null; hostActivity: string | null; publicGame: string | null;
  fire: { phase: string; clockMs: number; failed: boolean; finished: boolean; lossFrame: number } | null;
  cue: Cue | null; queuedCues: Cue[]; contexts: DeviceClock[]; audio: Track[];
}
interface DeviceMark {
  requestedAt: number; completedAt: number; contexts: DeviceClock[];
  verifiedAt?: number; verifiedCueKind?: string | null; verifiedFirePhase?: string | null;
}
interface InputMark {
  label: string; action: string; requestedAt: number; completedAt?: number;
  sampleCount: number; contexts: DeviceClock[]; latestSample: Sample | null;
}
interface Source {
  kind: 'real-new-game' | 'unchanged-public-save'; path: string | null; sha256: string | null;
  bytes: number | null; importEnvelopeJson: string | null; importEnvelopeSha256: string | null;
  payloadSha256: string | null; payloadBytes: number | null;
  shellCatalogSha256: string; prologueCatalogSha256: string; prologueNominalMs: number;
}
interface Observation {
  schema: 'light-audio-device-v1'; mode: Mode; running: boolean; stage: string; error: string | null;
  source: Source; samplingLimit: string; samples: Sample[]; stops: Stop[];
  stopJournal: { firstObservedAt: number; stop: Stop }[]; inputs: InputMark[];
  suspended?: DeviceMark; resumed?: DeviceMark; result?: unknown;
}
declare global {
  interface Window {
    __lightAudioDevice?: Observation;
    __lightDeviceClocks?: () => DeviceClock[];
  }
}
const errorsByPage = new WeakMap<Page, string[]>();
const identity = (track: Track | Stop): string => `${track.resource}|${track.id}|${track.entity}|${track.serial}|${track.originMs}`;
const isTarget = (sample: Sample, kind: string, serial: number): boolean => sample.cue?.kind === kind && sample.cue.serial === serial;

test.use({ viewport: { width: 640, height: 480 } });
test.afterEach(async ({ page }, info) => {
  if (page.isClosed()) return;
  try {
    const captured = await page.evaluate(() => {
      const observation = window.__lightAudioDevice;
      if (observation) observation.running = false;
      return { observation, diagnostic: window.__virtualLifeBevy?.diagnostics };
    });
    const sourceAfterSha256 = captured.observation?.source.path
      ? createHash('sha256').update(await readFile(captured.observation.source.path)).digest('hex') : null;
    const jsonPath = info.outputPath('light-audio-device-final.json');
    await writeFile(jsonPath, JSON.stringify({ ...captured, sourceAfterSha256, errors: errorsByPage.get(page) ?? [] }));
    await info.attach('light-audio-device-final.json', { path: jsonPath, contentType: 'application/json' });
    const imagePath = info.outputPath('light-audio-device-final.png');
    await page.screenshot({ path: imagePath });
    await info.attach('light-audio-device-final.png', { path: imagePath, contentType: 'image/png' });
    if (captured.observation?.source.importEnvelopeJson) await info.attach('unchanged-public-source-import.json', {
      body: captured.observation.source.importEnvelopeJson, contentType: 'application/json',
    });
  } finally {
    // Cleanup runs after artifact capture and is never counted as tested resume.
    if (!page.isClosed()) await page.evaluate(async () => {
      const contexts = Array.from((globalThis as unknown as Record<symbol, Set<AudioContext>>)[Symbol.for('virtual-life-bevy.audio-contexts')] ?? []);
      await Promise.all(contexts.filter(context => context.state === 'suspended').map(context => context.resume()));
    });
  }
});

async function prepareSource(mode: Mode): Promise<Source> {
  const shellBytes = await readFile('assets/catalog/native-shell.json');
  const prologueBytes = await readFile('assets/catalog/native-events.json');
  const shell = JSON.parse(shellBytes.toString('utf8')).light;
  const prologue = JSON.parse(prologueBytes.toString('utf8')).prologue as {
    movieMetadata: { durationMs: number }; subtitles: { durationMs: number }[];
  };
  expect(shell).toMatchObject({ sound: resource, enter: { frameCount: 32 }, leave: { frameCount: 32 } });
  const source: Source = {
    kind: mode === 'enter' ? 'real-new-game' : 'unchanged-public-save', path: null, sha256: null, bytes: null,
    importEnvelopeJson: null, importEnvelopeSha256: null,
    payloadSha256: null, payloadBytes: null,
    shellCatalogSha256: createHash('sha256').update(shellBytes).digest('hex'),
    prologueCatalogSha256: createHash('sha256').update(prologueBytes).digest('hex'),
    // Subtitles use ordinary game time, strict comparisons and at most one row
    // per update. This is a lower-bound estimate, not a wall-clock deadline.
    prologueNominalMs: prologue.movieMetadata.durationMs + 200 + prologue.subtitles.reduce((sum, row) => sum + row.durationMs, 0),
  };
  if (mode === 'enter') return source;
  const bytes = await readFile(sourcePath), envelopeJson = bytes.toString('utf8'), envelope = JSON.parse(envelopeJson);
  const payload = envelope.payload as string, saved = JSON.parse(payload);
  expect(createHash('sha256').update(bytes).digest('hex')).toBe(sourceSha256);
  expect(createHash('sha256').update(payload).digest('hex'), 'The transfer payload matches every original source byte').toBe(payloadSha256);
  expect(envelope).toMatchObject({ format: 'virtual-life-bevy-save', version: 1, contentId: saved.contentHash, checksum: payloadSha256 });
  expect(envelope.presentation).toBeUndefined();
  expect(saved.presentation).toBeUndefined();
  expect(saved.state).toMatchObject({ lastSeq: 8418, turn: 14, mapId: 'park', turnInProgress: true,
    pending: { kind: 'minigame', game: 'fire', state: { phase: 'ready', clockMs: 71, failed: false, finished: false } } });
  return { ...source, path: sourcePath, sha256: sourceSha256, bytes: bytes.length,
    importEnvelopeJson: envelopeJson, importEnvelopeSha256: sourceSha256,
    payloadSha256, payloadBytes: Buffer.byteLength(payload) };
}

async function observe(page: Page, mode: Mode, source: Source): Promise<void> {
  await page.evaluate(({ mode, source }) => {
    const contextIds = new Map<AudioContext, number>();
    window.__lightDeviceClocks = () => {
      const contexts = Array.from((globalThis as unknown as Record<symbol, Set<AudioContext>>)[Symbol.for('virtual-life-bevy.audio-contexts')] ?? []);
      return contexts.map(context => {
        if (!contextIds.has(context)) contextIds.set(context, contextIds.size);
        return { identity: contextIds.get(context)!, state: context.state, timeMs: context.currentTime * 1000 };
      });
    };
    const data: Observation = {
      schema: 'light-audio-device-v1', mode, running: true, stage: 'before-public-flow', error: null, source,
      samplingLimit: 'inspect is asynchronous. Frames 1..32 derive the light-column compose branch; sprites are not directly exposed. Device and decoder observations are not a physical waveform. Individual frames can be missed; frame_number and stepMs bound the terminal interval without assuming a fixed frame rate.',
      samples: [], stops: [], stopJournal: [], inputs: [],
    };
    window.__lightAudioDevice = data;
    const seenStops = new Set<string>();
    void (async () => {
      try {
        while (data.running) {
          const requestedAt = performance.now(), requestedStage = data.stage;
          const inspected = await window.__virtualLifeBevy!.inspect!() as unknown as {
            domain: string | null; presentationJson: string; audio: Track[]; audioStops: Stop[];
          };
          const state = inspected.domain ? JSON.parse(inspected.domain).state : null;
          const ui = JSON.parse(inspected.presentationJson);
          const diagnostics = window.__virtualLifeBevy!.diagnostics;
          const snapshot = diagnostics.snapshot as {
            life?: { stage: number; stageTurn: number; traveling: boolean }; pending?: { game?: string };
          };
          const cues: Cue[] = (ui.runtime.sequence?.cues ?? []).map((cue: {
            kind: string; elapsed_ms: number; frame: number; serial: number; started: boolean;
            data: Record<string, unknown>;
          }) => ({ kind: cue.kind, elapsedMs: cue.elapsed_ms, frame: cue.frame, serial: cue.serial, started: cue.started,
            clockStarted: cue.data?.clockStarted === true, stepMs: Number(cue.data?.stepMs ?? 0),
            soundStartedMs: typeof cue.data?.soundStartedMs === 'number' ? cue.data.soundStartedMs : null, data: cue.data }));
          const game = state?.hostActivity?.kind === 'fire' ? state.hostActivity.game : null;
          const completedAt = performance.now();
          data.stops = inspected.audioStops;
          for (const stop of inspected.audioStops) {
            const key = JSON.stringify(stop);
            if (!seenStops.has(key)) { seenStops.add(key); data.stopJournal.push({ firstObservedAt: completedAt, stop }); }
          }
          data.samples.push({ requestedAt, completedAt, requestedStage, completedStage: data.stage,
            appTimeMs: ui.time_ms, frameNumber: ui.runtime.frame_number, screen: diagnostics.screen, loading: diagnostics.loading,
            revision: state?.revision ?? null, lastSeq: state?.lastSeq ?? null, turn: state?.turn ?? null,
            publicLife: snapshot.life ?? null, mapId: state?.mapId ?? null,
            hostActivity: state?.hostActivity?.kind ?? null, publicGame: snapshot.pending?.game ?? null,
            fire: game ? { phase: game.phase, clockMs: game.clockMs, failed: game.failed, finished: game.finished, lossFrame: game.lossFrame } : null,
            cue: cues[0] ?? null, queuedCues: cues, contexts: window.__lightDeviceClocks!(), audio: inspected.audio });
          await new Promise(requestAnimationFrame);
        }
      } catch (error) {
        data.error = error instanceof Error ? error.message : String(error); data.running = false;
      }
    })();
  }, { mode, source });
}

async function markInput(page: Page, label: string, action: string): Promise<void> {
  await page.evaluate(({ label, action }) => {
    const data = window.__lightAudioDevice!; data.stage = label;
    data.inputs.push({ label, action, requestedAt: performance.now(), sampleCount: data.samples.length,
      contexts: window.__lightDeviceClocks!(), latestSample: data.samples.at(-1) ?? null });
  }, { label, action });
}

async function finishInput(page: Page): Promise<void> {
  await page.evaluate(() => { window.__lightAudioDevice!.inputs.at(-1)!.completedAt = performance.now(); });
}

async function suspendBeforeTarget(page: Page, mode: Mode): Promise<void> {
  await page.evaluate(async mode => {
    const data = window.__lightAudioDevice!;
    const contexts = Array.from((globalThis as unknown as Record<symbol, Set<AudioContext>>)[Symbol.for('virtual-life-bevy.audio-contexts')] ?? []);
    if (!contexts.length || contexts.some(context => context.state !== 'running')) throw new Error('The public gesture did not unlock an existing audio device');
    const requestedAt = performance.now();
    await Promise.all(contexts.map(context => context.suspend()));
    data.suspended = { requestedAt, completedAt: performance.now(), contexts: window.__lightDeviceClocks!() };
    data.stage = mode === 'enter' ? 'suspended-through-natural-prologue' : 'suspended-through-natural-fire-birthday';
    const inspected = await window.__virtualLifeBevy!.inspect!();
    const state = inspected.domain ? JSON.parse(inspected.domain).state : null;
    const ui = JSON.parse(inspected.presentationJson);
    data.suspended.verifiedAt = performance.now();
    data.suspended.verifiedCueKind = ui.runtime.sequence?.cues[0]?.kind ?? null;
    data.suspended.verifiedFirePhase = state?.hostActivity?.kind === 'fire' ? state.hostActivity.game.phase : null;
  }, mode);
  const mark = await page.evaluate(() => window.__lightAudioDevice!.suspended!);
  expect(mark.contexts.length).toBeGreaterThan(0);
  expect(mark.contexts.every(context => context.state === 'suspended')).toBe(true);
  if (mode === 'enter') expect(mark.verifiedCueKind, 'Device suspension precedes the natural prologue-to-light handoff').toBe('prologue');
  else {
    expect(mark.verifiedFirePhase, 'Device suspension completes while the real fire game is still playing').toBe('playing');
    expect(mark.verifiedCueKind).not.toBe('light-leave');
  }
}

async function realNewGame(page: Page): Promise<void> {
  await markInput(page, 'open-create-character', 'mouse:开始新游戏');
  await control(page, '开始新游戏'); await finishInput(page);
  await markInput(page, 'name-character', 'mouse:姓名; textbox:光柱回归; Enter');
  await control(page, '姓名');
  await page.getByRole('textbox', { name: '角色姓名' }).fill('光柱回归');
  await page.getByRole('textbox', { name: '角色姓名' }).press('Enter'); await finishInput(page);
  await markInput(page, 'confirm-new-game', 'mouse:确定');
  await control(page, '确定'); await finishInput(page);
  await expect.poll(() => page.evaluate(() => window.__lightAudioDevice!.samples.at(-1)?.cue?.kind),
    { timeout: 30_000, intervals: [20, 40, 80] }).toBe('prologue');
  expect((await diagnostic(page)).snapshot.player).toMatchObject({ name: '光柱回归' });
  await suspendBeforeTarget(page, 'enter');
}

async function publicFire(page: Page, source: Source): Promise<void> {
  expect((await diagnostic(page)).screen).toBe('Menu');
  await markInput(page, 'open-save-import', 'mouse:继续游戏; mouse:选择槽位 1; filechooser');
  await control(page, '继续游戏');
  await expect.poll(async () => (await diagnostic(page)).screen).toBe('Saves');
  await control(page, '选择槽位 1');
  const picking = page.waitForEvent('filechooser');
  await control(page, '导入 .n2');
  // The checked fixture adds only a browser transport envelope; its payload
  // is the original source string, with inner checksum/state untouched.
  expect(source.importEnvelopeSha256).toBe(sourceSha256);
  await (await picking).setFiles(sourcePath);
  await expect.poll(async () => (await diagnostic(page)).screen, { timeout: 30_000 }).toBe('Game');
  await ready(page); await finishInput(page);
  await expect.poll(async () => (await diagnostic(page)).controls.some(value =>
    value.id === 'minigame-start' && value.label === '开始钻木取火' && value.enabled)).toBe(true);
  await expect.poll(() => page.evaluate(() => {
    const sample = window.__lightAudioDevice!.samples.at(-1);
    return sample?.hostActivity === 'fire' && sample.fire?.phase === 'ready' && sample.turn === 14 &&
      sample.publicLife?.stage === 2 && sample.publicLife?.stageTurn === 14 && sample.publicLife?.traveling === false;
  })).toBe(true);
  await markInput(page, 'fire-start', 'Space');
  await page.keyboard.down('Space');
  await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
  await page.keyboard.up('Space'); await finishInput(page);
  await expect.poll(() => page.evaluate(() => window.__lightAudioDevice!.samples.at(-1)?.fire?.phase),
    { intervals: [20, 40, 80] }).toBe('playing');
  await suspendBeforeTarget(page, 'leave');
}

function actualSink(data: Observation, serial: number): { track: Track | Stop; at: number; classification: string } | null {
  return [
    ...data.samples.flatMap(sample => sample.audio.filter(track => track.id === targetId && track.serial === serial && track.positionMs !== null)
      .map(track => ({ track, at: sample.completedAt, classification: 'numeric-sink-in-sample' }))),
    ...data.stopJournal.filter(({ stop }) => stop.id === targetId && stop.serial === serial && stop.positionMs !== null)
      .map(({ stop, firstObservedAt }) => ({ track: stop, at: firstObservedAt, classification: 'numeric-sink-at-removal' })),
  ].sort((left, right) => left.at - right.at)[0] ?? null;
}

function assertDeviceFrozen(data: Observation, until: number): Sample[] {
  const samples = data.samples.filter(sample => sample.requestedAt >= data.suspended!.completedAt && sample.completedAt <= until);
  expect(samples.length, 'The controlled interval has actual device observations').toBeGreaterThan(1);
  expect(samples.every(sample => sample.contexts.length === data.suspended!.contexts.length && sample.contexts.every(context => {
    const baseline = data.suspended!.contexts.find(value => value.identity === context.identity);
    return baseline && context.state === 'suspended' && Math.abs(context.timeMs - baseline.timeMs) < 1;
  })), 'The same real AudioContext remains frozen while normal game/presentation clocks advance').toBe(true);
  return samples;
}

for (const mode of ['enter', 'leave'] as const) test(`public light-${mode} keeps one suspended sink and stops it at its original animation boundary`, async ({ page }) => {
  test.setTimeout(300_000);
  const source = await prepareSource(mode);
  const errors = await open(page); errorsByPage.set(page, errors);
  page.on('console', message => { if (message.type() === 'error') errors.push(message.text()); });
  await expect(page.locator('#game-canvas')).toHaveAttribute('data-renderer', 'webgpu');
  await observe(page, mode, source);
  if (mode === 'enter') await realNewGame(page); else await publicFire(page, source);
  const kind = `light-${mode}`;
  await expect.poll(() => page.evaluate(kind => window.__lightAudioDevice!.samples.some(sample => sample.cue?.kind === kind), kind), {
    timeout: mode === 'enter' ? 180_000 : 120_000, intervals: [30, 60, 100],
    message: mode === 'enter' ? 'The actual full prologue ends naturally and exposes its queued light-enter'
      : 'Normal fire failure and the original birthday queue expose light-leave',
  }).toBe(true);
  const first = await page.evaluate(kind => window.__lightAudioDevice!.samples.find(sample => sample.cue?.kind === kind)!, kind);
  const serial = first.cue!.serial;
  expect(first.requestedAt).toBeGreaterThanOrEqual((await page.evaluate(() => window.__lightAudioDevice!.suspended!)).completedAt);
  // A bad implementation that waits for frozen audio must remain observable.
  // Keep this soft, then preserve its full stalled trace instead of resuming
  // early to make the animation appear to have respected its own boundary.
  await soft.poll(() => page.evaluate(({ kind, serial }) => {
    const samples = window.__lightAudioDevice!.samples;
    const start = samples.findIndex(sample => sample.cue?.kind === kind && sample.cue.serial === serial);
    return start >= 0 && samples.slice(start + 1).some(sample => !sample.loading &&
      (sample.cue?.kind !== kind || sample.cue.serial !== serial));
  }, { kind, serial }), { timeout: 20_000, intervals: [20, 40, 80], message: 'Frozen audio does not extend the finite native light animation' }).toBe(true);
  const ended = await page.evaluate(({ kind, serial }) => {
    const samples = window.__lightAudioDevice!.samples;
    const start = samples.findIndex(sample => sample.cue?.kind === kind && sample.cue.serial === serial);
    return samples.slice(start + 1).find(sample => !sample.loading &&
      (sample.cue?.kind !== kind || sample.cue.serial !== serial)) ?? null;
  }, { kind, serial });
  if (!ended) {
    const stalled = await page.evaluate(() => window.__lightAudioDevice!);
    assertDeviceFrozen(stalled, stalled.samples.at(-1)!.completedAt);
    expect(stalled.error).toBeNull(); expect(errors).toEqual([]);
    await page.evaluate(result => { window.__lightAudioDevice!.result = result; }, {
      classification: 'light-waits-past-original-finite-animation-while-device-frozen', first, expectedCueSerial: serial,
    });
    return;
  }
  // Give asynchronous removal observations time to catch up, still without
  // touching domain/presentation clocks or issuing a gesture that unlocks audio.
  await expect.poll(() => page.evaluate(at => {
    const last = window.__lightAudioDevice!.samples.at(-1);
    return !!last && !last.loading && last.appTimeMs >= at + 150;
  }, ended.appTimeMs), { timeout: 15_000, intervals: [20, 40, 80] }).toBe(true);
  const suspendedEnd = await page.evaluate(() => window.__lightAudioDevice!);
  const controlled = assertDeviceFrozen(suspendedEnd, suspendedEnd.samples.at(-1)!.completedAt);
  const primary = actualSink(suspendedEnd, serial);
  expect(primary, 'Require an actual numeric sink, not merely a pending player').not.toBeNull();

  await page.evaluate(async () => {
    const data = window.__lightAudioDevice!, requestedAt = performance.now();
    const contexts = Array.from((globalThis as unknown as Record<symbol, Set<AudioContext>>)[Symbol.for('virtual-life-bevy.audio-contexts')] ?? []);
    await Promise.all(contexts.map(context => context.resume()));
    data.resumed = { requestedAt, completedAt: performance.now(), contexts: window.__lightDeviceClocks!() };
    data.stage = 'resumed-after-light-ended';
  });
  await expect.poll(() => page.evaluate(() => {
    const data = window.__lightAudioDevice!, last = data.samples.at(-1), baseline = data.resumed!;
    return !!last && last.requestedAt >= baseline.completedAt && last.contexts.length === baseline.contexts.length &&
      last.contexts.every(context => {
        const before = baseline.contexts.find(value => value.identity === context.identity);
        return before && context.state === 'running' && context.timeMs - before.timeMs >= 300;
      });
  }), { timeout: 15_000, intervals: [20, 40, 80], message: 'The same resumed device advances after the light has already exited' }).toBe(true);
  const final = await page.evaluate(() => window.__lightAudioDevice!);
  expect(final.error, 'Observer failures invalidate the device experiment').toBeNull();
  expect(errors, 'Browser errors invalidate the normal public route').toEqual([]);
  expect((await diagnostic(page)).error).toBeNull();
  expect(final.resumed!.contexts.map(context => context.identity)).toEqual(final.suspended!.contexts.map(context => context.identity));
  const lightSamples = final.samples.filter(sample => isTarget(sample, kind, serial));
  expect(lightSamples.length, 'The actual light is sampled across multiple normal frames').toBeGreaterThan(1);
  if (mode === 'enter') {
    const prologue = final.samples.filter(sample => sample.cue?.kind === 'prologue');
    expect(prologue.length).toBeGreaterThan(1);
    expect(Math.max(...prologue.map(sample => sample.cue!.elapsedMs))).toBeGreaterThanOrEqual(source.prologueNominalMs - 1000);
    expect(final.samples.some(sample => sample.cue?.kind === 'prologue' && sample.queuedCues.some(cue => cue.kind === kind)),
      'The real NewGame queues its entry behind the full prologue').toBe(true);
    expect(final.inputs.map(input => input.label)).toEqual(['open-create-character', 'name-character', 'confirm-new-game']);
  } else {
    const failed = final.samples.find(sample => sample.fire?.failed === true);
    const birthday = final.samples.find(sample => sample.cue?.kind === 'birthday');
    expect(failed, 'Normal fire ticks actually reach the failure branch').toBeDefined();
    expect(birthday, 'The original birthday remains ahead of light-leave').toBeDefined();
    expect(birthday!.completedAt).toBeLessThan(first.completedAt);
    expect(final.samples.some(sample => sample.cue?.kind === 'birthday' && sample.queuedCues.some(cue => cue.kind === kind)),
      'The actual event queue retains birthday then light-leave').toBe(true);
    expect(first.cue!.data).toMatchObject({ snapshot: { mapId: 'park', life: { stage: 2, stageTurn: 15, traveling: false } } });
    expect(first).toMatchObject({ turn: 15, mapId: 'study', publicLife: { stage: 3, stageTurn: 0, traveling: false } });
    expect(final.inputs.map(input => input.label)).toEqual(['open-save-import', 'fire-start']);
    expect(createHash('sha256').update(await readFile(sourcePath)).digest('hex')).toBe(sourceSha256);
  }

  const track = primary!.track, key = identity(track);
  const relevant = (value: Track | Stop): boolean => value.id === targetId && value.serial === serial;
  const targetTracks = final.samples.flatMap(sample => sample.audio.filter(relevant));
  const endpoints = final.stopJournal.filter(({ stop }) => relevant(stop));
  const identities = [...new Set([...targetTracks.map(identity), ...endpoints.map(({ stop }) => identity(stop))])];
  const sceneStops = endpoints.filter(({ stop }) => stop.reason === 'scene-removed');
  const terminal = sceneStops.at(-1);
  const resyncs = endpoints.filter(({ stop }) => stop.reason === 'resynchronized');
  soft(track).toMatchObject({ id: targetId, resource, serial, originMs: 0, durationMs: decoderDurationMs });
  soft(identities, 'One original player is retained across every light frame').toEqual([key]);
  soft(targetTracks.every(value => value.preserveCursor === true), 'Light declarations preserve the actual sink cursor').toBe(true);
  soft(resyncs, 'Frozen device time must not cause animation-time audio resynchronization').toHaveLength(0);
  soft(endpoints, 'The one light sink has exactly one terminal record').toHaveLength(1);
  soft(sceneStops, 'Light stops its unfinished buffer exactly once at scene exit').toHaveLength(1);
  soft(terminal?.stop).toMatchObject({ id: targetId, resource, serial, reason: 'scene-removed', empty: false, paused: false });
  soft(terminal?.stop.positionMs ?? Infinity).toBeLessThan(100);
  soft(terminal ? identity(terminal.stop) : null, 'The stopped sink is the first actual light sink').toBe(key);
  const frozenLive = controlled.flatMap(sample => sample.audio.filter(value => relevant(value) && identity(value) === key && value.positionMs !== null));
  soft(frozenLive.length, 'The original numeric sink remains observable during the animation').toBeGreaterThan(1);
  soft(frozenLive.every(value => value.positionMs === track.positionMs), 'The original sink cursor stays frozen with its device').toBe(true);

  const reference = lightSamples.find(sample => sample.cue!.started && sample.cue!.clockStarted && sample.cue!.frame >= 1 && sample.cue!.frame <= 32);
  expect(reference, 'A started visual light frame is required for the frame-count boundary').toBeDefined();
  const frame33Number = reference!.frameNumber + 33 - reference!.cue!.frame;
  const expectedLastFrame = mode === 'enter' ? 33 : 32;
  soft(lightSamples.every(sample => sample.cue!.frame >= 0 && sample.cue!.frame <= expectedLastFrame)).toBe(true);
  soft(lightSamples.filter(sample => sample.cue!.frame >= 1 && sample.cue!.frame <= 32)
    .every(sample => sample.frameNumber - reference!.frameNumber === sample.cue!.frame - reference!.cue!.frame),
  'Each light image advances once per actual presentation update, independent of the frozen device').toBe(true);
  let boundary: Record<string, unknown>;
  if (mode === 'enter') {
    const holds = lightSamples.filter(sample => sample.cue!.frame === 33);
    const hold = holds[0];
    // No all-frames sampling claim: this explicit final hold should be visible
    // for 100 ms, but a renderer stall can still make its evidence inconclusive.
    expect(hold, 'Observe entry frame 33 to assess its final 100 ms hold').toBeDefined();
    const holdStartedAtAppMs = hold!.appTimeMs - hold!.cue!.stepMs;
    soft(holds.every(sample => sample.cue!.stepMs < 100), 'Entry exits the hold on its first eligible presentation update').toBe(true);
    soft(terminal?.stop.appTimeMs ?? -1, 'Entry keeps its unfinished sink through the final 100 ms hold').toBeGreaterThanOrEqual(holdStartedAtAppMs + 100);
    soft(ended.frameNumber).toBeGreaterThan(frame33Number);
    boundary = { kind: 'frame33-plus100ms', frame33Number, holdStartedAtAppMs, holdSamples: holds,
      exactStopAppTimeMs: terminal?.stop.appTimeMs ?? null,
      firstAbsentAppTimeMs: ended.appTimeMs, firstAbsentFrameNumber: ended.frameNumber };
  } else {
    soft(lightSamples.filter(sample => sample.cue!.started && sample.cue!.clockStarted)
      .every(sample => sample.frameNumber < frame33Number), 'Leave ends at its frame 33 update without an entry-style 100 ms hold').toBe(true);
    soft(ended.frameNumber).toBeGreaterThanOrEqual(frame33Number);
    boundary = { kind: 'frame33-with-no-final-hold', expectedExitFrameNumber: frame33Number,
      lastVisibleFrameNumber: lightSamples.at(-1)!.frameNumber, firstAbsentFrameNumber: ended.frameNumber,
      exactStopAppTimeMs: terminal?.stop.appTimeMs ?? null, firstAbsentAppTimeMs: ended.appTimeMs };
  }
  const lastVisible = lightSamples.at(-1)!;
  soft(terminal?.stop.appTimeMs ?? -1, 'The final sink is stopped at the animation boundary, not by the WAV duration').toBeGreaterThanOrEqual(lastVisible.appTimeMs);
  soft(terminal?.stop.appTimeMs ?? Infinity).toBeLessThanOrEqual(ended.appTimeMs);
  soft(final.samples.filter(sample => sample.requestedAt >= ended.completedAt + 100)
    .some(sample => sample.audio.some(relevant)), 'Light audio is absent after exit and never reappears when the device resumes').toBe(false);
  const frames = [...new Set(lightSamples.map(sample => sample.cue!.frame))];
  await page.evaluate(result => { window.__lightAudioDevice!.result = result; }, {
    classification: resyncs.length ? 'animation-clock-replaced-suspended-light-sink' : identities.length === 1 && terminal?.stop.empty === false
      ? 'one-unfinished-sink-stopped-at-animation-exit' : 'inspect-recorded-other-lifecycle',
    expectedCueKind: kind, expectedCueSerial: serial, first, primary, originalIdentity: key,
    identities, endpoints, resyncs, firstAfterLight: ended, boundary, observedFrames: frames,
    unsampledFrames: Array.from({ length: expectedLastFrame + 1 }, (_, i) => i).filter(frame => !frames.includes(frame)),
    controlledSampleCount: controlled.length, decoderDurationMs,
    boundaryLimit: 'An inspection can skip frames. The final absent sample is an upper bound; the recorded stop appTime is the actual removal clock. No fixed FPS or physical audio waveform is inferred.',
  });
});
