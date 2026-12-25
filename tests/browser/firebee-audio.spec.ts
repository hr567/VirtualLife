// Real Space input and normal application/device clocks. The inspector is
// asynchronous: domain and the previous PostUpdate audio snapshot can differ
// by a tick. Removal-site audioStops, not wall time alone, prove a natural end.
import { expect, test, type Page } from './reference';
import { createHash } from 'node:crypto';
import { readFile, writeFile } from '../support/resources';
import { diagnostic, open, scenario, selectScenarioFile } from './helpers';

const resource = 'install/sound/gb/gbsg04.wav';
const scenarioName = 'activity-minigame-firebee-playing';
const soft = expect.configure({ soft: true });
interface Track {
  id: string; entity: string; serial: number; resource: string; originMs: number; durationMs: number;
  paused: boolean | null; positionMs: number | null; expectedPositionMs: number | null; preserveCursor: boolean | null;
}
interface Stop extends Omit<Track, 'expectedPositionMs' | 'preserveCursor'> {
  reason: string; empty: boolean | null; appTimeMs: number;
}
interface DeviceClock { index: number; state: AudioContextState; timeMs: number }
interface Sample {
  requestedAt: number; completedAt: number; requestedStage: string; completedStage: string;
  revision: number | null; domainClockMs: number | null; appTimeMs: number; game: string | null; phase: string | null;
  sceneKeyDerived: string; domainSounds: number[]; loading: boolean; failed: boolean;
  audio: Track[]; queue: unknown[]; contexts: DeviceClock[];
}
interface InputMark {
  label: string; requestedAt: number; completedAt?: number; sampleCount: number;
  contexts: DeviceClock[]; knownIdentities: string[];
}
interface Observation {
  schema: 'firebee-audio-before-v1'; running: boolean; stage: string; error: string | null;
  samplingLimit: string; source: { path: string; sha256: string; bytes: number };
  samples: Sample[]; stops: Stop[]; stopJournal: { firstObservedAt: number; stop: Stop }[];
  inputs: InputMark[]; result?: unknown;
}
declare global { interface Window { __firebeeAudioObservation?: Observation } }
const identity = (track: Pick<Track, 'resource' | 'id' | 'entity' | 'serial' | 'originMs'>): string =>
  `${track.resource}|${track.id}|${track.entity}|${track.serial}|${track.originMs}`;
const errorsByPage = new WeakMap<Page, string[]>();

test.use({ viewport: { width: 640, height: 480 } });
test.afterEach(async ({ page }, info) => {
  if (page.isClosed()) return;
  const captured = await page.evaluate(() => {
    const observation = window.__firebeeAudioObservation;
    if (observation) observation.running = false;
    return { observation, diagnostic: window.__virtualLifeBevy?.diagnostics };
  });
  const sourceAfterSha256 = captured.observation
    ? createHash('sha256').update(await readFile(captured.observation.source.path)).digest('hex') : null;
  const path = info.outputPath('firebee-audio-final.json');
  await writeFile(path, JSON.stringify({ ...captured, sourceAfterSha256, errors: errorsByPage.get(page) ?? [] }));
  await info.attach('firebee-audio-final.json', { path, contentType: 'application/json' });
});

async function observe(page: Page): Promise<void> {
  const path = scenario(scenarioName);
  const bytes = await readFile(path);
  const source = { path, sha256: createHash('sha256').update(bytes).digest('hex'), bytes: bytes.length };
  await page.evaluate(source => {
    const data: Observation = {
      schema: 'firebee-audio-before-v1', running: true, stage: 'before-import', error: null, source,
      samplingLimit: 'inspect is asynchronous; domain and previous PostUpdate audio are not one atomic tick; sink cursor is not a physical speaker measurement',
      samples: [], stops: [], stopJournal: [], inputs: [],
    };
    window.__firebeeAudioObservation = data;
    const seenStops = new Set<string>();
    void (async () => {
      try {
        // inspect() already waits for a game update. Capture consecutive
        // ticks so Space can be repeated while the first sink is playing.
        while (data.running) {
          const requestedAt = performance.now(), requestedStage = data.stage;
          const inspected = await window.__virtualLifeBevy!.inspect!() as unknown as {
            domain: string | null; presentationJson: string; audio: Track[]; audioStops: Stop[];
          };
          const domain = inspected.domain ? JSON.parse(inspected.domain).state : null;
          const pending = domain?.pending;
          const ui = JSON.parse(inspected.presentationJson);
          const completedAt = performance.now();
          const contexts = (globalThis as unknown as Record<symbol, Set<AudioContext>>)[Symbol.for('virtual-life-bevy.audio-contexts')];
          data.stops = inspected.audioStops;
          for (const stop of inspected.audioStops) {
            const key = JSON.stringify(stop);
            if (!seenStops.has(key)) {
              seenStops.add(key);
              data.stopJournal.push({ firstObservedAt: completedAt, stop });
            }
          }
          data.samples.push({
            requestedAt, completedAt, requestedStage, completedStage: data.stage,
            revision: domain?.revision ?? null, domainClockMs: pending?.state?.clockMs ?? null,
            appTimeMs: ui.time_ms, game: pending?.game ?? null, phase: pending?.state?.phase ?? null,
            sceneKeyDerived: `${ui.screen}:${pending?.kind ?? ''}:${pending?.game ?? ''}:${pending?.state?.phase ?? ''}`,
            domainSounds: pending?.game === 'firebee' ? pending.state.sounds : [],
            failed: pending?.state?.failed === true,
            loading: window.__virtualLifeBevy!.diagnostics.loading,
            audio: inspected.audio,
            queue: ui.runtime.one_shots.filter((sound: { resource_id: string }) => sound.resource_id === 'install/sound/gb/gbsg04.wav'),
            contexts: Array.from(contexts ?? [], (context, index) => ({ index, state: context.state, timeMs: context.currentTime * 1000 })),
          });
        }
      } catch (error) {
        data.error = error instanceof Error ? error.message : String(error);
        data.running = false;
      }
    })();
  }, source);
}

async function space(page: Page, label: string, playing?: Track | Stop): Promise<void> {
  // The import file chooser can leave focus outside the Bevy canvas. Check
  // the live input gate, not just a previously completed inspector sample.
  await page.waitForFunction(({ label, playing }) => {
    const state = window.__virtualLifeBevy!.diagnostics;
    if (document.activeElement !== document.querySelector('#game-canvas') ||
        state.loading || !state.controls.some(control => control.id === 'firebee-fire' && control.enabled)) return false;
    const data = window.__firebeeAudioObservation!;
    const key = (track: Pick<Track, 'resource' | 'id' | 'entity' | 'serial' | 'originMs'>): string =>
      `${track.resource}|${track.id}|${track.entity}|${track.serial}|${track.originMs}`;
    // Loading can consume the initial 250 ms or pause the previous audio
    // snapshot. Check and record the repeat request in the same browser tick.
    // Keep a premature stop observable by the assertions below.
    if (playing) {
      const current = data.samples.at(-1)?.audio.find(track => key(track) === key(playing));
      if (!(current?.paused === false && (current.positionMs ?? 0) > 0) &&
          !data.stopJournal.some(({ stop }) => key(stop) === key(playing))) return false;
    }
    const contexts = (globalThis as unknown as Record<symbol, Set<AudioContext>>)[Symbol.for('virtual-life-bevy.audio-contexts')];
    data.stage = label;
    data.inputs.push({
      label, requestedAt: performance.now(), sampleCount: data.samples.length,
      contexts: Array.from(contexts ?? [], (context, index) => ({ index, state: context.state, timeMs: context.currentTime * 1000 })),
      knownIdentities: [...new Set([...data.samples.flatMap(sample => sample.audio.map(key)), ...data.stopJournal.map(({ stop }) => key(stop))])],
    });
    return true;
  }, { label, playing }, { timeout: 30_000 });
  await page.keyboard.down('Space');
  try {
    // Firebee polls only the last key edge per tick. Browser animation frames
    // can run while the game is loading, so wait for a fresh game tick before
    // releasing Space. Keep the device clock and the audio assertions independent.
    const pressedAt = await page.evaluate(() => performance.now());
    await page.waitForFunction(pressedAt => {
      const { samples, error } = window.__firebeeAudioObservation!;
      if (error) throw new Error(error);
      const prior = samples.at(-2), last = samples.at(-1);
      return prior && last && prior.requestedAt >= pressedAt && !last.loading &&
        last.game === 'firebee' && last.phase === 'playing' && last.domainClockMs !== prior.domainClockMs;
    }, pressedAt, { timeout: 10_000 });
  } finally {
    await page.keyboard.up('Space');
  }
  await page.evaluate(label => {
    window.__firebeeAudioObservation!.inputs.find(input => input.label === label)!.completedAt = performance.now();
  }, label);
}

async function deviceWindow(page: Page, label: string, elapsedMs: number): Promise<void> {
  await soft.poll(() => page.evaluate(({ label, elapsedMs }) => {
    const data = window.__firebeeAudioObservation!;
    const mark = data.inputs.find(input => input.label === label)!;
    const last = data.samples.at(-1);
    return !!last && !last.loading && last.contexts.length > 0 && last.contexts.every(context => {
      const before = mark.contexts.find(value => value.index === context.index);
      return before?.state === 'running' && context.state === 'running' && context.timeMs - before.timeMs >= elapsedMs;
    });
  }, { label, elapsedMs }), {
    timeout: 15_000, intervals: [20, 50, 100],
    message: `${label}: the real running AudioContext advances ${elapsedMs} ms, including a failing BEFORE run`,
  }).toBe(true);
}

function shotEvidence(data: Observation, label: string): { track?: Track | Stop; hasSink: boolean; classification: string } {
  const mark = data.inputs.find(input => input.label === label)!;
  const fresh = (track: Track | Stop): boolean => track.resource === resource && !mark.knownIdentities.includes(identity(track));
  const track = data.samples.slice(mark.sampleCount).flatMap(sample => sample.audio).find(fresh)
    ?? data.stopJournal.filter(entry => entry.firstObservedAt >= mark.requestedAt).map(entry => entry.stop).find(fresh);
  if (!track) return { hasSink: false, classification: 'no-player-observed' };
  const key = identity(track);
  const sampledSink = data.samples.some(sample => sample.audio.some(value => identity(value) === key && value.positionMs !== null));
  const terminalSink = data.stopJournal.some(({ stop }) => identity(stop) === key && stop.positionMs !== null);
  return { track, hasSink: sampledSink || terminalSink, classification: sampledSink
    ? 'sink-observed-in-samples' : terminalSink ? 'sink-observed-only-at-removal' : 'pending-player-without-observed-sink' };
}

test('Firebee keeps its shooting buffer across empty event ticks and repeated real Space until natural empty', async ({ page }) => {
  const errors = await open(page);
  errorsByPage.set(page, errors);
  page.on('console', message => { if (message.type() === 'error') errors.push(message.text()); });
  await expect(page.locator('#game-canvas')).toHaveAttribute('data-renderer', 'webgpu');
  // A fresh Menu avoids the scenario helper's reload/freeze branch. The existing
  // saved scenario is imported byte-for-byte through the real file chooser.
  expect((await diagnostic(page)).screen).toBe('Menu');
  await observe(page);
  // The ordinary import helper polls with increasing delays. On a real clock
  // the player can already be in the loss animation while phase is still
  // "playing". Observe readiness every frame from the moment the file is selected.
  await selectScenarioFile(page, scenarioName);
  await page.locator('#game-canvas').focus();
  await page.waitForFunction(() => {
    const last = window.__firebeeAudioObservation!.samples.at(-1);
    return last?.game === 'firebee' && last.phase === 'playing' && !last.failed &&
      last.contexts.length > 0 && last.contexts.every(context => context.state === 'running');
  }, undefined, { timeout: 30_000 });

  await space(page, 'first-shot');
  await deviceWindow(page, 'first-shot', 250);
  let data = await page.evaluate(() => window.__firebeeAudioObservation!);
  const firstShot = shotEvidence(data, 'first-shot');
  let primaryLabel = 'first-shot';
  let primary = firstShot;
  // A cold first shot may never obtain a sink. Preserve that result and allow
  // one additional real shot; warming is not a prerequisite of this test.
  if (!firstShot.hasSink) {
    await space(page, 'optional-followup-after-no-sink');
    await deviceWindow(page, 'optional-followup-after-no-sink', 250);
    data = await page.evaluate(() => window.__firebeeAudioObservation!);
    primaryLabel = 'optional-followup-after-no-sink';
    primary = shotEvidence(data, primaryLabel);
  }
  await space(page, 'repeat-shot', primary.hasSink ? primary.track : undefined);
  // Continue even when BEFORE already removed the primary sink. Waiting out
  // the actual device interval cannot by itself satisfy natural completion.
  await deviceWindow(page, 'repeat-shot', (primary.track?.durationMs ?? 1654) + 300);
  if (primary.track) {
    await soft.poll(() => page.evaluate(key => window.__firebeeAudioObservation!.stopJournal.some(({ stop }) =>
      `${stop.resource}|${stop.id}|${stop.entity}|${stop.serial}|${stop.originMs}` === key), identity(primary.track!)),
    { timeout: 10_000, message: 'The original shooting player reaches a recorded terminal state' }).toBe(true);
  }
  data = await page.evaluate(() => window.__firebeeAudioObservation!);
  const mark = data.inputs.find(input => input.label === primaryLabel)!;
  const repeat = data.inputs.find(input => input.label === 'repeat-shot')!;
  const beforeRepeat = data.samples.filter(sample => sample.completedAt <= repeat.requestedAt).at(-1);
  const key = primary.track ? identity(primary.track) : null;
  const same = (track: Track | Stop): boolean => key !== null && identity(track) === key;
  const samples = data.samples.slice(mark.sampleCount);
  const live = samples.flatMap(sample => sample.audio.filter(track => same(track) && track.paused === false && track.positionMs !== null)
    .map(track => ({ sample, track })));
  const endpoints = data.stopJournal.map(entry => entry.stop).filter(same);
  const afterRepeat = live.filter(({ sample }) => sample.requestedAt >= (repeat.completedAt ?? repeat.requestedAt));
  const emptyFrames = afterRepeat.filter(({ sample }) =>
    sample.game === 'firebee' && sample.phase === 'playing' && !sample.loading && sample.domainSounds.length === 0);
  const identities = [...new Set([
    ...samples.flatMap(sample => sample.audio.filter(track => track.resource === resource).map(identity)),
    ...data.stopJournal.filter(entry => entry.firstObservedAt >= mark.requestedAt && entry.stop.resource === resource).map(entry => identity(entry.stop)),
  ])].filter(value => !mark.knownIdentities.includes(value));
  const result = {
    firstShot, primaryLabel, primary, beforeRepeat, repeat, identities, endpoints,
    domainCueSampled: samples.some(sample => sample.domainSounds.includes(4)),
    emptyEventSampleCount: emptyFrames.length,
    classification: !primary.hasSink ? 'no-sink-observed-after-real-inputs'
      : endpoints.some(stop => stop.empty === false) ? 'unfinished-sink-removed'
      : endpoints.some(stop => stop.empty === true) ? 'natural-empty-observed' : 'terminal-empty-not-observed',
  };
  await page.evaluate(result => { window.__firebeeAudioObservation!.result = result; }, result);

  soft(primary.hasSink, `Primary lifecycle is classifiable; first shot remains separately recorded as ${firstShot.classification}`).toBe(true);
  soft(live.length, 'Actual unpaused sink samples must support playback, not just a queued player').toBeGreaterThan(0);
  soft(beforeRepeat?.audio.some(track => same(track) && track.paused === false && (track.positionMs ?? 0) > 0),
    'The original sink is still playing when the repeat input is requested').toBe(true);
  soft(identities, 'The repeated Play keeps the original buffer identity and never creates a replacement player').toEqual(key ? [key] : []);
  soft(new Set(emptyFrames.map(({ sample }) => sample.domainClockMs)).size,
    'The same sink survives more than one normal domain tick with an empty sound event array').toBeGreaterThanOrEqual(2);
  soft(live.every(({ track }, index) => index === 0 || track.positionMs! >= live[index - 1]!.track.positionMs!),
    'The same sink cursor never rewinds').toBe(true);
  soft(afterRepeat.length > 0 && emptyFrames.some(({ track }) => track.positionMs! >= afterRepeat[0]!.track.positionMs! + 100),
    'The original sink advances at least 100 ms after the events clear and repeated Space').toBe(true);
  soft(endpoints, 'The original sink has one terminal record').toHaveLength(1);
  soft(endpoints[0]).toMatchObject({ resource, originMs: 0, reason: 'scene-removed', paused: false, empty: true });
  soft(endpoints[0]?.positionMs ?? -1, 'The same decoder reaches the last 100 ms of its WAV before removal')
    .toBeGreaterThanOrEqual((primary.track?.durationMs ?? 1654) - 100);
  soft(data.error).toBeNull();
  soft(errors).toEqual([]);
  soft(createHash('sha256').update(await readFile(data.source.path)).digest('hex'), 'The imported source remains unchanged').toBe(data.source.sha256);
});
