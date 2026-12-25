// An unchanged public fire-ready checkpoint reaches expiry through real Space
// and normal game time. Only the existing AudioContext is suspended/resumed.
// Frame > 0 selects native_map_events' spirit-departing compose branch; inspect
// does not expose SceneFrame sprites, so this is explicitly a derived branch.
import { expect, test, type Page } from '@playwright/test';
import { createHash } from 'node:crypto';
import { readFile, writeFile } from '../support/resources';
import path from 'node:path';
import { control, diagnostic, open, ready } from './helpers';

const fixturePath = path.resolve('tests/fixtures/browser-spirit-departure-public.json');
const fixtureSha256 = '17256aa9f0bd714563c5b085d2ca01f1a467cbf78407f60a3aac71b26149d16a';
const payloadSha256 = '5fb01fc0e51002ba6091378890de608661cd83fc341637fc32a610e2bc6cafa5';
const resource = 'cd/data/spirit/gdg01.wav';
const targetId = 'spirit-departure';
const voiceMs = 2785; // Catalog ceiling; PCM 30702 / 11025 s = 2784.7619 ms.
const decoderDurationMs = 2784; // AudioTrack Duration::as_millis() floors it.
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
  data: Record<string, unknown>; audio: { position_ms: number; finished: boolean } | null;
}
interface Sample {
  requestedAt: number; completedAt: number; requestedStage: string; completedStage: string;
  appTimeMs: number; revision: number | null; lastSeq: number | null; turn: number | null;
  hostActivity: string | null; publicGame: string | null;
  fire: { phase: string; clockMs: number; failed: boolean; finished: boolean; duration: number; lossFrame: number } | null;
  spirits: { active: number | null; expiresTurn: number } | null;
  publicStage: number | null; mapFacing: number | null; loading: boolean;
  cue: Cue | null; queuedCues: Cue[]; spiritDepartingBranchDerived: boolean;
  contexts: DeviceClock[]; audio: Track[];
}
interface InputMark {
  label: string; key: string; requestedAt: number; completedAt?: number; sampleCount: number;
  contexts: DeviceClock[]; latestSample: Sample | null;
}
interface DeviceMark {
  requestedAt: number; completedAt: number; contexts: DeviceClock[];
  verifiedAt?: number; verifiedHostActivity?: string | null; verifiedFirePhase?: string | null;
  verifiedCueKind?: string | null;
}
interface Observation {
  schema: 'spirit-departure-audio-device-v1'; running: boolean; stage: string; error: string | null;
  source: { path: string; sha256: string; bytes: number; payloadSha256: string; payloadBytes: number;
    catalogSha256: string; catalogIndex: number; catalogFrames: number; voiceMs: number; decoderDurationMs: number };
  samplingLimit: string; samples: Sample[]; stops: Stop[]; stopJournal: { firstObservedAt: number; stop: Stop }[];
  inputs: InputMark[]; suspended?: DeviceMark; resumed?: DeviceMark; result?: unknown;
}
declare global {
  interface Window {
    __spiritDepartureAudio?: Observation;
    __spiritDepartureDeviceClocks?: () => DeviceClock[];
  }
}
const errorsByPage = new WeakMap<Page, string[]>();
const identity = (track: Track | Stop): string => `${track.resource}|${track.id}|${track.entity}|${track.serial}|${track.originMs}`;
const departure = (sample: Sample, serial: number): boolean => sample.cue?.kind === 'spirit-leave' && sample.cue.serial === serial;

test.use({ viewport: { width: 640, height: 480 } });
test.afterEach(async ({ page }, info) => {
  if (page.isClosed()) return;
  try {
    const captured = await page.evaluate(() => {
      const observation = window.__spiritDepartureAudio;
      if (observation) observation.running = false;
      return { observation, diagnostic: window.__virtualLifeBevy?.diagnostics };
    });
    const sourceAfterSha256 = captured.observation
      ? createHash('sha256').update(await readFile(captured.observation.source.path)).digest('hex') : null;
    const jsonPath = info.outputPath('spirit-departure-audio-device-final.json');
    await writeFile(jsonPath, JSON.stringify({ ...captured, sourceAfterSha256, errors: errorsByPage.get(page) ?? [] }));
    await info.attach('spirit-departure-audio-device-final.json', { path: jsonPath, contentType: 'application/json' });
    const imagePath = info.outputPath('spirit-departure-audio-device-final.png');
    await page.screenshot({ path: imagePath });
    await info.attach('spirit-departure-audio-device-final.png', { path: imagePath, contentType: 'image/png' });
  } finally {
    // Cleanup is after observation/artifact capture and is not tested resume evidence.
    if (!page.isClosed()) await page.evaluate(async () => {
      const contexts = Array.from((globalThis as unknown as Record<symbol, Set<AudioContext>>)[Symbol.for('virtual-life-bevy.audio-contexts')] ?? []);
      await Promise.all(contexts.filter(context => context.state === 'suspended').map(context => context.resume()));
    });
  }
});

async function observe(page: Page): Promise<void> {
  const bytes = await readFile(fixturePath), envelope = JSON.parse(bytes.toString('utf8'));
  const payload = JSON.parse(envelope.payload), catalogBytes = await readFile('assets/catalog/native-map-events.json');
  const catalog = JSON.parse(catalogBytes.toString('utf8')).leave[54];
  expect(createHash('sha256').update(bytes).digest('hex')).toBe(fixtureSha256);
  expect(createHash('sha256').update(envelope.payload).digest('hex')).toBe(payloadSha256);
  expect(envelope.checksum).toBe(payloadSha256);
  expect(envelope.presentation).toBeUndefined(); expect(payload.presentation).toBeUndefined();
  expect(payload.state).toMatchObject({ lastSeq: 22345, turn: 35, mapId: 'social', mapFacing: 2,
    spirits: { active: 3, expiresTurn: 35 }, hostActivity: { kind: 'fire', game: { phase: 'ready', clockMs: 0 } } });
  expect(catalog).toMatchObject({ stage: 6, spirit: 3, facing: 2, sounds: [{ resource, durationMs: voiceMs }] });
  expect(catalog.frames).toHaveLength(20);
  expect(catalog.frames[0].layers[0]).toMatchObject({ resource: 'cd/data/spirit/3fd3c.flc', x: 270, y: 90 });
  const source = { path: fixturePath, sha256: fixtureSha256, bytes: bytes.length, payloadSha256,
    payloadBytes: Buffer.byteLength(envelope.payload), catalogSha256: createHash('sha256').update(catalogBytes).digest('hex'),
    catalogIndex: 54, catalogFrames: catalog.frames.length as number, voiceMs, decoderDurationMs };
  await page.evaluate(source => {
    const contextIds = new Map<AudioContext, number>();
    window.__spiritDepartureDeviceClocks = () => {
      const contexts = Array.from((globalThis as unknown as Record<symbol, Set<AudioContext>>)[Symbol.for('virtual-life-bevy.audio-contexts')] ?? []);
      return contexts.map(context => {
        if (!contextIds.has(context)) contextIds.set(context, contextIds.size);
        return { identity: contextIds.get(context)!, state: context.state, timeMs: context.currentTime * 1000 };
      });
    };
    const data: Observation = {
      schema: 'spirit-departure-audio-device-v1', running: true, stage: 'before-import', error: null, source,
      samplingLimit: 'Domain, presentation, diagnostics and audio snapshots are asynchronous. Cue frame >0 derives the spirit-departing compose branch; sprites are not directly exposed. Decoder evidence is not a physical waveform. Individual animation frames can be missed.',
      samples: [], stops: [], stopJournal: [], inputs: [],
    };
    window.__spiritDepartureAudio = data;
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
          const snapshot = window.__virtualLifeBevy!.diagnostics.snapshot as {
            life?: { stage?: number }; mapFacing?: number; pending?: { game?: string };
          };
          const cues: Cue[] = (ui.runtime.sequence?.cues ?? []).map((cue: {
            kind: string; elapsed_ms: number; frame: number; serial: number; started: boolean;
            data: Record<string, unknown>; audio?: { position_ms: number; finished: boolean };
          }) => ({ kind: cue.kind, elapsedMs: cue.elapsed_ms, frame: cue.frame, serial: cue.serial,
            started: cue.started, data: cue.data, audio: cue.audio ?? null }));
          const cue = cues[0] ?? null, game = state?.hostActivity?.kind === 'fire' ? state.hostActivity.game : null;
          const completedAt = performance.now();
          data.stops = inspected.audioStops;
          for (const stop of inspected.audioStops) {
            const key = JSON.stringify(stop);
            if (!seenStops.has(key)) { seenStops.add(key); data.stopJournal.push({ firstObservedAt: completedAt, stop }); }
          }
          data.samples.push({
            requestedAt, completedAt, requestedStage, completedStage: data.stage,
            appTimeMs: ui.time_ms, revision: state?.revision ?? null, lastSeq: state?.lastSeq ?? null, turn: state?.turn ?? null,
            hostActivity: state?.hostActivity?.kind ?? null, publicGame: snapshot.pending?.game ?? null,
            fire: game ? { phase: game.phase, clockMs: game.clockMs, failed: game.failed, finished: game.finished,
              duration: game.duration, lossFrame: game.lossFrame } : null,
            spirits: state?.spirits ? { active: state.spirits.active, expiresTurn: state.spirits.expiresTurn } : null,
            publicStage: snapshot.life?.stage ?? null, mapFacing: snapshot.mapFacing ?? null,
            loading: window.__virtualLifeBevy!.diagnostics.loading,
            cue, queuedCues: cues, spiritDepartingBranchDerived: cue?.kind === 'spirit-leave' && cue.frame > 0,
            contexts: window.__spiritDepartureDeviceClocks!(), audio: inspected.audio,
          });
          await new Promise(requestAnimationFrame);
        }
      } catch (error) {
        data.error = error instanceof Error ? error.message : String(error); data.running = false;
      }
    })();
  }, source);
}

async function importPublicCheckpoint(page: Page): Promise<void> {
  // Same real file chooser flow as importScenario, with this fixed fixture path.
  // Fresh Menu is required: there is no reload/manual-clock helper branch.
  expect((await diagnostic(page)).screen).toBe('Menu');
  await control(page, '继续游戏');
  await expect.poll(async () => (await diagnostic(page)).screen).toBe('Saves');
  await control(page, '选择槽位 1');
  const picking = page.waitForEvent('filechooser');
  await control(page, '导入 .n2');
  await (await picking).setFiles(fixturePath);
  await expect.poll(async () => (await diagnostic(page)).screen, { timeout: 30_000 }).toBe('Game');
  await ready(page);
}

async function startFireAndSuspend(page: Page): Promise<void> {
  await expect.poll(async () => (await diagnostic(page)).controls.some(value =>
    value.id === 'minigame-start' && value.label === '开始钻木取火' && value.enabled)).toBe(true);
  await expect.poll(() => page.evaluate(() => {
    const data = window.__spiritDepartureAudio!, last = data.samples.at(-1), contexts = window.__spiritDepartureDeviceClocks!();
    return last?.hostActivity === 'fire' && last.fire?.phase === 'ready' && last.turn === 35 &&
      last.spirits?.active === 3 && contexts.length > 0 && contexts.every(value => value.state === 'running');
  })).toBe(true);
  await page.evaluate(() => {
    const data = window.__spiritDepartureAudio!; data.stage = 'real-fire-start';
    data.inputs.push({ label: 'fire-start', key: 'Space', requestedAt: performance.now(), sampleCount: data.samples.length,
      contexts: window.__spiritDepartureDeviceClocks!(), latestSample: data.samples.at(-1) ?? null });
  });
  // minigame-start uses the original held-key contract. Keep a real press
  // through rendered frames, without requesting any synthetic frame delta.
  await page.keyboard.down('Space');
  await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
  await page.keyboard.up('Space');
  await page.evaluate(() => { window.__spiritDepartureAudio!.inputs.at(-1)!.completedAt = performance.now(); });
  await expect.poll(() => page.evaluate(() => window.__spiritDepartureAudio!.samples.at(-1)?.fire?.phase),
    { intervals: [20, 40, 80], message: 'The actual Space starts the public fire game' }).toBe('playing');
  await page.evaluate(async () => {
    const data = window.__spiritDepartureAudio!;
    const contexts = Array.from((globalThis as unknown as Record<symbol, Set<AudioContext>>)[Symbol.for('virtual-life-bevy.audio-contexts')] ?? []);
    if (!contexts.length || contexts.some(value => value.state !== 'running')) throw new Error('No existing running device after the actual start gesture');
    const requestedAt = performance.now();
    await Promise.all(contexts.map(value => value.suspend()));
    data.suspended = { requestedAt, completedAt: performance.now(), contexts: window.__spiritDepartureDeviceClocks!() };
    data.stage = 'suspended-during-natural-fire-failure';
    const inspected = await window.__virtualLifeBevy!.inspect!();
    const state = JSON.parse(inspected.domain).state, ui = JSON.parse(inspected.presentationJson);
    data.suspended.verifiedAt = performance.now();
    data.suspended.verifiedHostActivity = state.hostActivity?.kind ?? null;
    data.suspended.verifiedFirePhase = state.hostActivity?.game?.phase ?? null;
    data.suspended.verifiedCueKind = ui.runtime.sequence?.cues[0]?.kind ?? null;
  });
  const suspended = await page.evaluate(() => window.__spiritDepartureAudio!.suspended!);
  expect(suspended).toMatchObject({ verifiedHostActivity: 'fire', verifiedFirePhase: 'playing' });
  expect(suspended.verifiedCueKind).not.toBe('spirit-leave');
  expect(suspended.contexts.length).toBeGreaterThan(0);
  expect(suspended.contexts.every(value => value.state === 'suspended')).toBe(true);
}

function actualSink(data: Observation): { track: Track | Stop; classification: string } | null {
  const evidence = [
    ...data.samples.flatMap(sample => sample.audio.filter(track => track.id === targetId && track.positionMs !== null)
      .map(track => ({ at: sample.completedAt, track, classification: 'sink-observed-in-samples' }))),
    ...data.stopJournal.filter(({ stop }) => stop.id === targetId && stop.positionMs !== null)
      .map(({ firstObservedAt, stop }) => ({ at: firstObservedAt, track: stop, classification: 'sink-observed-only-at-removal' })),
  ].sort((left, right) => left.at - right.at);
  return evidence[0] ?? null;
}

test('public spirit departure waits for its suspended voice and starts leaving only after the same resumed sink is empty', async ({ page }, info) => {
  test.setTimeout(240_000);
  const errors = await open(page); errorsByPage.set(page, errors);
  page.on('console', message => { if (message.type() === 'error') errors.push(message.text()); });
  await expect(page.locator('#game-canvas')).toHaveAttribute('data-renderer', 'webgpu');
  await observe(page);
  await importPublicCheckpoint(page);
  await startFireAndSuspend(page);
  await expect.poll(() => page.evaluate(() => window.__spiritDepartureAudio!.samples.some(sample => sample.cue?.kind === 'spirit-leave')),
    { timeout: 120_000, intervals: [40, 80, 100], message: 'Normal fire failure and event return reach the actual spirit expiry cue' }).toBe(true);
  const initial = await page.evaluate(() => window.__spiritDepartureAudio!);
  const first = initial.samples.find(sample => sample.cue?.kind === 'spirit-leave')!;
  const serial = first.cue!.serial, startedAtAppMs = first.appTimeMs - first.cue!.elapsedMs;
  expect(first.cue).toMatchObject({ kind: 'spirit-leave', data: { index: 54, voiceMs,
    snapshot: { life: { stage: 6 }, mapFacing: 2, mapId: 'social', spirits: { active: 3 } } } });
  expect(initial.samples.some(sample => sample.fire?.failed === true), 'The original fire game really fails on normal ticks').toBe(true);
  expect(first.requestedAt).toBeGreaterThan(initial.suspended!.completedAt);
  // BEFORE may already start/finish the animation at voiceMs. Continue against
  // the application-clock anchor even if that bad implementation lost its cue.
  await expect.poll(() => page.evaluate(({ start, duration }) => {
    const last = window.__spiritDepartureAudio!.samples.at(-1);
    return !!last && !last.loading && last.appTimeMs - start >= duration + 500;
  }, { start: startedAtAppMs, duration: voiceMs }),
  { timeout: 30_000, intervals: [20, 40, 80], message: 'Normal application time exceeds the entire voice metadata by 500 ms while the device stays suspended' }).toBe(true);
  const windowData = await page.evaluate(() => window.__spiritDepartureAudio!);
  const windowSample = windowData.samples.at(-1)!;
  const controlled = windowData.samples.filter(sample => sample.requestedAt >= windowData.suspended!.completedAt && sample.completedAt <= windowSample.completedAt);
  expect(controlled.length).toBeGreaterThan(1);
  expect(controlled.every(sample => sample.contexts.length === windowData.suspended!.contexts.length && sample.contexts.every(context => {
    const baseline = windowData.suspended!.contexts.find(value => value.identity === context.identity);
    return baseline && context.state === 'suspended' && Math.abs(context.timeMs - baseline.timeMs) < 1;
  })), 'The same actual device stays suspended throughout natural game completion and the voice wait').toBe(true);
  // Internal runtime.device_audio is serde(skip), not an inspection field.
  // Actual contexts, numeric sinks and normal clocks establish this control.
  expect(windowSample.appTimeMs - startedAtAppMs).toBeGreaterThanOrEqual(voiceMs + 500);
  const primary = actualSink(windowData);
  expect(primary, 'Numeric cursor evidence from a sample or removal site is required; a pending player alone is inconclusive').not.toBeNull();
  const track = primary!.track, key = identity(track), same = (value: Track | Stop): boolean => identity(value) === key;
  const retained = windowSample.audio.find(same);
  soft(track).toMatchObject({ id: targetId, resource, originMs: 0, durationMs: decoderDurationMs });
  soft(windowSample.cue, 'An unfinished voice must retain the original spirit-leave frame 0 beyond voiceMs').toMatchObject({ kind: 'spirit-leave', serial, frame: 0 });
  soft(retained, 'The original numeric sink remains during the controlled extended wait').toBeDefined();
  soft(typeof retained?.positionMs).toBe('number'); soft(retained?.paused).toBe(false);
  soft(windowData.stopJournal.filter(({ stop }) => stop.id === targetId), 'A suspended voice is neither resynchronized nor prematurely scene-removed').toEqual([]);
  soft(windowData.samples.filter(sample => departure(sample, serial) && sample.cue!.frame > 0),
    'The spirit-departing compose branch must not begin while the voice device is suspended').toEqual([]);
  const startPosition = retained?.positionMs ?? track.positionMs ?? 0;
  await page.evaluate(result => { window.__spiritDepartureAudio!.result = result; }, { first, windowSample, primary, originalIdentity: key, startedAtAppMs });
  const pausedImage = info.outputPath('spirit-departure-audio-device-suspended.png');
  await page.screenshot({ path: pausedImage });
  await info.attach('spirit-departure-audio-device-suspended.png', { path: pausedImage, contentType: 'image/png' });

  await page.evaluate(async () => {
    const data = window.__spiritDepartureAudio!;
    const contexts = Array.from((globalThis as unknown as Record<symbol, Set<AudioContext>>)[Symbol.for('virtual-life-bevy.audio-contexts')] ?? []);
    const requestedAt = performance.now();
    await Promise.all(contexts.filter(context => context.state === 'suspended').map(context => context.resume()));
    data.resumed = { requestedAt, completedAt: performance.now(), contexts: window.__spiritDepartureDeviceClocks!() };
    data.stage = 'resumed-voice';
  });
  // Always collect a complete real device interval, including a BEFORE whose
  // original player and animation already ended while the device was paused.
  await expect.poll(() => page.evaluate(duration => {
    const data = window.__spiritDepartureAudio!, last = data.samples.at(-1), mark = data.resumed!;
    return !!last && last.requestedAt >= mark.completedAt && last.contexts.length === mark.contexts.length &&
      last.contexts.every(context => {
        const baseline = mark.contexts.find(value => value.identity === context.identity);
        return baseline && context.state === 'running' && context.timeMs - baseline.timeMs >= duration + 100;
      });
  }, decoderDurationMs), { timeout: 20_000, intervals: [20, 40, 80], message: 'The same resumed AudioContext processes a full voice interval' }).toBe(true);
  await soft.poll(() => page.evaluate(key => window.__spiritDepartureAudio!.stopJournal.some(({ stop }) =>
    `${stop.resource}|${stop.id}|${stop.entity}|${stop.serial}|${stop.originMs}` === key), key),
  { timeout: 15_000, intervals: [20, 40, 80], message: 'The original voice reaches a removal-site terminal record' }).toBe(true);
  await soft.poll(() => page.evaluate(serial => {
    const samples = window.__spiritDepartureAudio!.samples;
    const first = samples.findIndex(sample => sample.cue?.kind === 'spirit-leave' && sample.cue.serial === serial);
    return first >= 0 && samples.slice(first + 1).some(sample => !sample.loading &&
      (sample.cue?.kind !== 'spirit-leave' || sample.cue.serial !== serial));
  }, serial), { timeout: 25_000, intervals: [20, 40, 80], message: 'The recorded 20-frame departure completes on normal clocks' }).toBe(true);
  const final = await page.evaluate(() => window.__spiritDepartureAudio!);
  expect(final.resumed!.contexts.map(value => value.identity)).toEqual(final.suspended!.contexts.map(value => value.identity));
  expect(final.resumed!.contexts.every(value => value.state === 'running')).toBe(true);
  const live = final.samples.flatMap(sample => sample.audio.filter(value => same(value) && value.paused === false && value.positionMs !== null)
    .map(value => ({ sample, track: value })));
  const afterResume = live.filter(({ sample }) => sample.requestedAt >= final.resumed!.completedAt);
  soft(afterResume.some(({ track: value }) => value.positionMs! >= startPosition + 100),
    'The same original voice advances at least 100 ms after resume').toBe(true);
  soft(live.every(({ track: value }, index) => index === 0 || value.positionMs! >= live[index - 1]!.track.positionMs!),
    'The original decoder cursor does not rewind').toBe(true);
  const identities = [...new Set([
    ...final.samples.flatMap(sample => sample.audio.filter(value => value.id === targetId).map(identity)),
    ...final.stopJournal.filter(({ stop }) => stop.id === targetId).map(({ stop }) => identity(stop)),
  ])];
  soft(identities, 'One actual voice player spans the suspended and resumed intervals').toEqual([key]);
  const endpoints = final.stopJournal.filter(({ stop }) => same(stop));
  soft(endpoints).toHaveLength(1);
  const terminal = endpoints[0];
  soft(terminal?.stop).toMatchObject({ resource, reason: 'scene-removed', paused: false, empty: true });
  soft(terminal?.stop.positionMs ?? -1).toBeGreaterThanOrEqual(decoderDurationMs - 100);
  const departing = final.samples.filter(sample => departure(sample, serial) && sample.cue!.frame > 0);
  const firstDeparting = departing[0];
  soft(departing.length, 'The actual cue reaches its departure animation').toBeGreaterThan(0);
  soft(departing.every(sample => terminal?.stop.empty === true && sample.appTimeMs >= terminal.stop.appTimeMs),
    'No spirit-departing frame precedes the original sink becoming empty at the removal site').toBe(true);
  soft(firstDeparting?.requestedAt ?? -1, 'Departure starts only after the controlled device resumes').toBeGreaterThanOrEqual(final.resumed!.completedAt);
  const frames = departing.map(sample => sample.cue!.frame), distinctFrames = [...new Set(frames)];
  soft(distinctFrames.length, 'Normal animation progression has distinct observed frames').toBeGreaterThan(1);
  soft(frames.every((frame, index) => Number.isInteger(frame) && frame >= 1 && frame <= 20 && (index === 0 || frame >= frames[index - 1]!))).toBe(true);
  const firstIndex = final.samples.findIndex(sample => departure(sample, serial));
  const ended = final.samples.slice(firstIndex + 1).find(sample => !sample.loading && !departure(sample, serial));
  soft(ended, 'The spirit cue naturally leaves its 20-frame animation').toBeDefined();
  if (ended && firstDeparting) soft(ended.appTimeMs).toBeGreaterThan(firstDeparting.appTimeMs);
  if (ended) soft(final.samples.filter(sample => sample.requestedAt >= ended.completedAt)
    .some(sample => sample.audio.some(value => value.id === targetId)), 'Departure audio is absent after the cue exits').toBe(false);
  expect(final.inputs.map(input => [input.label, input.key])).toEqual([['fire-start', 'Space']]);
  soft(final.error).toBeNull(); soft(errors).toEqual([]);
  soft(createHash('sha256').update(await readFile(final.source.path)).digest('hex')).toBe(fixtureSha256);
  await page.evaluate(result => { window.__spiritDepartureAudio!.result = result; }, {
    first, windowSample, primary, originalIdentity: key, startedAtAppMs, startPosition, identities, endpoints,
    firstDeparting, firstAfterDeparture: ended, observedDepartureFrames: distinctFrames,
    catalogFrameCount: 20, unsampledCatalogFrames: Array.from({ length: 20 }, (_, i) => i + 1).filter(frame => !distinctFrames.includes(frame)),
    branchEvidence: 'Cue frame >0 selects spirit-departing in compose; SceneFrame sprites are not directly exposed by inspect.',
    classification: terminal?.stop.empty === true ? 'natural-empty-observed' : terminal?.stop.empty === false
      ? 'unfinished-sink-removed' : 'no-numeric-terminal-evidence',
  });
});
