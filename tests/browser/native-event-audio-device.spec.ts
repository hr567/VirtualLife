// Public fortune cancellation produces this birthday. Only the existing real
// AudioContext is controlled; domain/presentation clocks and cues are untouched.
// inspect() is asynchronous. A sampled player and a removal-site sink record
// are distinguished, and decoder state is not a physical speaker measurement.
import { expect, test, type Page } from './reference';
import { createHash } from 'node:crypto';
import { readFile, writeFile } from '../support/resources';
import { diagnostic, importScenario, open, scenario } from './helpers';

const sourceName = 'recorded-native-fortune-question';
const sourceSha256 = '221be6971a5a6d210fb3024cf66f943a589b36eca8cd99b1d0964c17ba095bde';
const resource = 'install/wav/yy18.wav';
const targetId = 'birthday-sound';
const soft = expect.configure({ soft: true });
type Mode = 'resume' | 'timeout' | 'skip';
interface Track {
  id: string; entity: string; serial: number; resource: string; originMs: number; durationMs: number;
  paused: boolean | null; positionMs: number | null; expectedPositionMs: number | null; preserveCursor: boolean | null;
}
interface Stop extends Omit<Track, 'expectedPositionMs' | 'preserveCursor'> {
  empty: boolean | null; reason: string; appTimeMs: number;
}
interface DeviceClock { identity: number; state: AudioContextState; timeMs: number }
interface Cue { kind: string; elapsedMs: number; frame: number; serial: number; started: boolean; resource: string | null }
interface Sample {
  requestedAt: number; completedAt: number; requestedStage: string; completedStage: string;
  appTimeMs: number; revision: number | null; pendingKind: string | null; pendingActivity: string | null;
  age: number | null; year: number | null; sex: string | null; loading: boolean; cue: Cue | null;
  contexts: DeviceClock[]; audio: Track[];
}
interface InputMark {
  label: string; key: string; requestedAt: number; completedAt?: number; sampleCount: number;
  contexts: DeviceClock[]; latestSample: Sample | null;
}
interface DeviceMark {
  requestedAt: number; completedAt: number; contexts: DeviceClock[];
  verifiedAt?: number; verifiedCue?: Cue | null;
}
interface Observation {
  schema: 'native-event-audio-device-v1'; mode: Mode; running: boolean; stage: string; error: string | null;
  source: { path: string; sha256: string; bytes: number }; samplingLimit: string;
  samples: Sample[]; stops: Stop[]; stopJournal: { firstObservedAt: number; stop: Stop }[];
  inputs: InputMark[]; suspended?: DeviceMark; resumed?: DeviceMark; result?: unknown;
}
declare global {
  interface Window {
    __nativeEventAudio?: Observation;
    __nativeEventDeviceClocks?: () => DeviceClock[];
  }
}
const errorsByPage = new WeakMap<Page, string[]>();
const identity = (track: Track | Stop): string => `${track.resource}|${track.id}|${track.entity}|${track.serial}|${track.originMs}`;
const birthday = (sample: Sample): boolean => sample.cue?.kind === 'birthday';

test.use({ viewport: { width: 640, height: 480 } });
test.afterEach(async ({ page }, info) => {
  if (page.isClosed()) return;
  try {
    const captured = await page.evaluate(() => {
      const observation = window.__nativeEventAudio;
      if (observation) observation.running = false;
      return { observation, diagnostic: window.__virtualLifeBevy?.diagnostics };
    });
    const sourceAfterSha256 = captured.observation
      ? createHash('sha256').update(await readFile(captured.observation.source.path)).digest('hex') : null;
    const path = info.outputPath('native-event-audio-device-final.json');
    await writeFile(path, JSON.stringify({ ...captured, sourceAfterSha256, errors: errorsByPage.get(page) ?? [] }));
    await info.attach('native-event-audio-device-final.json', { path, contentType: 'application/json' });
    const screenshot = info.outputPath('native-event-audio-device-final.png');
    await page.screenshot({ path: screenshot });
    await info.attach('native-event-audio-device-final.png', { path: screenshot, contentType: 'image/png' });
  } finally {
    // Artifact collection ends before cleanup; this cannot count as the tested resume.
    if (!page.isClosed()) await page.evaluate(async () => {
      const contexts = Array.from((globalThis as unknown as Record<symbol, Set<AudioContext>>)[Symbol.for('virtual-life-bevy.audio-contexts')] ?? []);
      await Promise.all(contexts.filter(context => context.state === 'suspended').map(context => context.resume()));
    });
  }
});

async function observe(page: Page, mode: Mode): Promise<void> {
  const path = scenario(sourceName), bytes = await readFile(path);
  const source = { path, sha256: createHash('sha256').update(bytes).digest('hex'), bytes: bytes.length };
  expect(source.sha256, 'Use the unchanged public fortune checkpoint').toBe(sourceSha256);
  await page.evaluate(({ source, mode }) => {
    const knownContexts = new Map<AudioContext, number>();
    window.__nativeEventDeviceClocks = () => {
      const contexts = Array.from((globalThis as unknown as Record<symbol, Set<AudioContext>>)[Symbol.for('virtual-life-bevy.audio-contexts')] ?? []);
      return contexts.map(context => {
        if (!knownContexts.has(context)) knownContexts.set(context, knownContexts.size);
        return { identity: knownContexts.get(context)!, state: context.state, timeMs: context.currentTime * 1000 };
      });
    };
    const data: Observation = {
      schema: 'native-event-audio-device-v1', mode, running: true, stage: 'before-import', error: null, source,
      samplingLimit: 'Asynchronous domain/presentation/audio snapshots; sink cursor and removal-site empty are decoder evidence, not a physical waveform.',
      samples: [], stops: [], stopJournal: [], inputs: [],
    };
    window.__nativeEventAudio = data;
    const seenStops = new Set<string>();
    void (async () => {
      try {
        // inspect() already waits for a game update. An extra RAF here can
        // skip the last visible frame before the strict birthday timeout.
        while (data.running) {
          const requestedAt = performance.now(), requestedStage = data.stage;
          const inspected = await window.__virtualLifeBevy!.inspect!() as unknown as {
            domain: string | null; presentationJson: string; audio: Track[]; audioStops: Stop[];
          };
          const state = inspected.domain ? JSON.parse(inspected.domain).state : null;
          const ui = JSON.parse(inspected.presentationJson), cue = ui.runtime.sequence?.cues[0];
          // The saved domain retains packed legacyPlayer bytes; derived life
          // fields are published by GameSession::snapshot(), not in state.life.
          const snapshot = window.__virtualLifeBevy!.diagnostics.snapshot as { life?: { year?: number } };
          const completedAt = performance.now();
          data.stops = inspected.audioStops;
          for (const stop of inspected.audioStops) {
            const key = JSON.stringify(stop);
            if (!seenStops.has(key)) { seenStops.add(key); data.stopJournal.push({ firstObservedAt: completedAt, stop }); }
          }
          data.samples.push({
            requestedAt, completedAt, requestedStage, completedStage: data.stage,
            appTimeMs: ui.time_ms, revision: state?.revision ?? null,
            pendingKind: state?.pending?.kind ?? null, pendingActivity: state?.hostActivity?.kind ?? null,
            age: state?.stats?.age ?? null, year: snapshot.life?.year ?? null, sex: state?.player?.sex ?? null,
            loading: window.__virtualLifeBevy!.diagnostics.loading,
            cue: cue ? { kind: cue.kind, elapsedMs: cue.elapsed_ms, frame: cue.frame, serial: cue.serial,
              started: cue.started, resource: cue.data?.resource ?? null } : null,
            contexts: window.__nativeEventDeviceClocks!(), audio: inspected.audio,
          });
        }
      } catch (error) {
        data.error = error instanceof Error ? error.message : String(error); data.running = false;
      }
    })();
  }, { source, mode });
}

async function markInput(page: Page, label: string, key: string): Promise<void> {
  await page.evaluate(({ label, key }) => {
    const data = window.__nativeEventAudio!;
    data.stage = label;
    data.inputs.push({ label, key, requestedAt: performance.now(), sampleCount: data.samples.length,
      contexts: window.__nativeEventDeviceClocks!(), latestSample: data.samples.at(-1) ?? null });
  }, { label, key });
}

async function cancelFortuneAndSuspend(page: Page): Promise<void> {
  await markInput(page, 'fortune-cancel', 'Escape');
  // A release in the same game tick can overwrite the cancel edge. Hold it
  // through the actual transition, then suspend before the birthday appears.
  await page.keyboard.down('Escape');
  try {
    await page.waitForFunction(() => !window.__virtualLifeBevy!.diagnostics.controls
      .some(control => control.id === 'fortune-exit' && control.enabled));
  } finally {
    await page.keyboard.up('Escape');
  }
  // keydown unlocks the device. Suspend after that real gesture, immediately,
  // while the original outgoing transition still precedes the birthday.
  await page.evaluate(async () => {
    const data = window.__nativeEventAudio!;
    data.inputs.at(-1)!.completedAt = performance.now();
    const contexts = Array.from((globalThis as unknown as Record<symbol, Set<AudioContext>>)[Symbol.for('virtual-life-bevy.audio-contexts')] ?? []);
    if (!contexts.length || contexts.some(context => context.state !== 'running')) throw new Error('No already-running device to suspend');
    const requestedAt = performance.now();
    await Promise.all(contexts.map(context => context.suspend()));
    data.suspended = { requestedAt, completedAt: performance.now(), contexts: window.__nativeEventDeviceClocks!() };
    data.stage = 'suspended-before-birthday';
    const inspected = await window.__virtualLifeBevy!.inspect!();
    const cue = JSON.parse(inspected.presentationJson).runtime.sequence?.cues[0];
    data.suspended.verifiedAt = performance.now();
    data.suspended.verifiedCue = cue ? { kind: cue.kind, elapsedMs: cue.elapsed_ms, frame: cue.frame,
      serial: cue.serial, started: cue.started, resource: cue.data?.resource ?? null } : null;
  });
  const mark = await page.evaluate(() => window.__nativeEventAudio!.suspended!);
  expect(mark.contexts.length).toBeGreaterThan(0);
  expect(mark.contexts.every(context => context.state === 'suspended')).toBe(true);
  expect(mark.verifiedCue?.kind, 'Suspension completes before the birthday starts; otherwise this control attempt is invalid').not.toBe('birthday');
}

async function resumeDevice(page: Page): Promise<void> {
  await page.evaluate(async () => {
    const contexts = Array.from((globalThis as unknown as Record<symbol, Set<AudioContext>>)[Symbol.for('virtual-life-bevy.audio-contexts')] ?? []);
    const requestedAt = performance.now();
    await Promise.all(contexts.filter(context => context.state === 'suspended').map(context => context.resume()));
    const data = window.__nativeEventAudio!;
    data.resumed = { requestedAt, completedAt: performance.now(), contexts: window.__nativeEventDeviceClocks!() };
    data.stage = 'resumed';
  });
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

function suspendedWindow(data: Observation, until: number): Sample[] {
  return data.samples.filter(sample => sample.requestedAt >= data.suspended!.completedAt && sample.completedAt <= until);
}

function assertSuspended(data: Observation, samples: Sample[]): void {
  expect(samples.length, 'The controlled interval has actual samples').toBeGreaterThan(1);
  expect(samples.every(sample => sample.contexts.length === data.suspended!.contexts.length && sample.contexts.every(context => {
    const baseline = data.suspended!.contexts.find(value => value.identity === context.identity);
    return baseline && context.state === 'suspended' && Math.abs(context.timeMs - baseline.timeMs) < 1;
  })), 'The same real device stays suspended while the game advances').toBe(true);
}

async function waitBirthdayEnd(page: Page, serial: number): Promise<Sample | null> {
  await soft.poll(() => page.evaluate(serial => {
    const samples = window.__nativeEventAudio!.samples;
    const start = samples.findIndex(sample => sample.cue?.kind === 'birthday' && sample.cue.serial === serial);
    return start >= 0 && samples.slice(start + 1).some(sample => !sample.loading &&
      (sample.cue?.kind !== 'birthday' || sample.cue.serial !== serial));
  }, serial), { timeout: 25_000, intervals: [20, 40, 80], message: 'The real birthday notification ends without a synthetic clock' }).toBe(true);
  const ended = await page.evaluate(serial => {
    const samples = window.__nativeEventAudio!.samples;
    const start = samples.findIndex(sample => sample.cue?.kind === 'birthday' && sample.cue.serial === serial);
    return start < 0 ? null : samples.slice(start + 1).find(sample => !sample.loading &&
      (sample.cue?.kind !== 'birthday' || sample.cue.serial !== serial)) ?? null;
  }, serial);
  if (!ended) return null;
  // Collect a following normal application tick so removal-site observations
  // can catch up with the asynchronous presentation snapshot.
  const at = await page.evaluate(() => window.__nativeEventAudio!.samples.at(-1)!.appTimeMs);
  await expect.poll(() => page.evaluate(at => {
    const last = window.__nativeEventAudio!.samples.at(-1);
    return !!last && !last.loading && last.appTimeMs >= at + 100;
  }, at), { timeout: 15_000, intervals: [20, 40, 80] }).toBe(true);
  return ended;
}

const titles: Record<Mode, string> = {
  resume: 'public birthday keeps its suspended player and naturally finishes after the same device resumes',
  timeout: 'public birthday timeout stops its unfinished suspended player without extending the notification',
  skip: 'public birthday real Enter skip stops its unfinished suspended player',
};
for (const mode of ['resume', 'timeout', 'skip'] as const) test(titles[mode], async ({ page }) => {
  const errors = await open(page); errorsByPage.set(page, errors);
  page.on('console', message => { if (message.type() === 'error') errors.push(message.text()); });
  await expect(page.locator('#game-canvas')).toHaveAttribute('data-renderer', 'webgpu');
  expect((await diagnostic(page)).screen).toBe('Menu');
  await observe(page, mode);
  await importScenario(page, sourceName);
  await expect.poll(async () => {
    const state = await diagnostic(page);
    return !state.loading && state.controls.some(control => control.id === 'fortune-exit' && control.enabled);
  }).toBe(true);
  await expect.poll(() => page.evaluate(() => {
    const contexts = window.__nativeEventDeviceClocks!();
    return contexts.length > 0 && contexts.every(context => context.state === 'running');
  })).toBe(true);
  await cancelFortuneAndSuspend(page);
  await expect.poll(() => page.evaluate(() => {
    const last = window.__nativeEventAudio!.samples.at(-1);
    return !!last && !last.loading && last.cue?.kind === 'birthday' && last.cue.elapsedMs >= 1200;
  }), { timeout: 30_000, intervals: [10, 20, 40], message: 'Normal birthday time reaches the suspended-device window beyond its 985 ms WAV' }).toBe(true);
  const windowData = await page.evaluate(() => window.__nativeEventAudio!);
  const windowSample = windowData.samples.at(-1)!;
  expect(windowSample.cue!.elapsedMs, 'The observation window must leave time to resume before the 3000 ms deadline').toBeLessThan(1500);
  expect(windowSample).toMatchObject({ sex: 'female', age: 13, year: 2017,
    cue: { kind: 'birthday', resource: 'install/bmp/jm001.bmp' }, loading: false });
  expect(windowData.samples.some(sample => birthday(sample) && sample.completedAt <= windowData.suspended!.completedAt)).toBe(false);
  assertSuspended(windowData, suspendedWindow(windowData, windowSample.completedAt));
  const primary = actualSink(windowData);
  expect(primary, 'A sampled or removal-site numeric decoder cursor is required; a queued player alone is inconclusive').not.toBeNull();
  const track = primary!.track, key = identity(track), serial = windowSample.cue!.serial;
  const same = (value: Track | Stop): boolean => identity(value) === key;
  const retained = windowSample.audio.find(same);
  soft(track).toMatchObject({ id: targetId, resource, durationMs: 985, originMs: 0 });
  soft(retained, 'The original birthday sink survives past WAV metadata duration while its device is suspended').toBeDefined();
  soft(retained?.paused, 'The retained sink exists even though only its real device is suspended').toBe(false);
  soft(typeof retained?.positionMs, 'A pending player alone cannot prove suspended-sink retention').toBe('number');
  soft(windowData.stopJournal.filter(({ stop }) => stop.id === targetId), 'Device suspension must not resynchronize or truncate the birthday player').toEqual([]);
  soft([...new Set(windowData.samples.flatMap(sample => sample.audio.filter(value => value.id === targetId).map(identity)))]).toEqual([key]);
  const startPosition = retained?.positionMs ?? track.positionMs ?? 0;
  await page.evaluate(result => { window.__nativeEventAudio!.result = result; },
    { primary, windowSample, expectedCueSerial: serial, originalIdentity: key, startPosition });

  let resumeSampleCount = 0;
  if (mode === 'resume') {
    await resumeDevice(page);
    await expect.poll(() => page.evaluate(() => {
      const data = window.__nativeEventAudio!, last = data.samples.at(-1), mark = data.resumed!;
      return !!last && last.requestedAt >= mark.completedAt && last.contexts.length === mark.contexts.length &&
        last.contexts.every(context => {
          const baseline = mark.contexts.find(value => value.identity === context.identity);
          return baseline && context.state === 'running' && context.timeMs - baseline.timeMs >= 1085;
        });
    }), { timeout: 15_000, intervals: [20, 40, 80], message: 'The same resumed device processes a full birthday WAV interval, even in BEFORE' }).toBe(true);
    // Keep the exact observation boundary, but transfer the full journal only
    // after the notice closes. Serializing every sample here stalls the page clock.
    resumeSampleCount = await page.evaluate(() => window.__nativeEventAudio!.samples.length);
  } else if (mode === 'skip') {
    await markInput(page, 'birthday-skip', 'Enter');
    await page.keyboard.down('Enter');
    try {
      await page.evaluate(() => { window.__nativeEventAudio!.inputs.at(-1)!.completedAt = performance.now(); });
      await page.waitForFunction(() => window.__nativeEventAudio!.samples.at(-1)?.cue?.kind !== 'birthday');
    } finally {
      await page.keyboard.up('Enter');
    }
  }
  const ended = await waitBirthdayEnd(page, serial);
  const final = await page.evaluate(() => window.__nativeEventAudio!);
  if (mode === 'resume') {
    expect(final.resumed!.contexts.map(context => context.identity)).toEqual(final.suspended!.contexts.map(context => context.identity));
    soft(final.samples.slice(0, resumeSampleCount).some(sample => sample.requestedAt >= final.resumed!.completedAt &&
      sample.audio.some(value => same(value) && value.paused === false && (value.positionMs ?? 0) >= startPosition + 100)),
    'The original sink advances after resume without a replacement or a new cue').toBe(true);
  }
  if (!ended) {
    await page.evaluate(result => { window.__nativeEventAudio!.result = result; }, {
      primary, windowSample, expectedCueSerial: serial, originalIdentity: key,
      classification: 'birthday-did-not-end-within-observation-window',
    });
    soft(final.error).toBeNull(); soft(errors).toEqual([]);
    return;
  }
  const firstIndex = final.samples.findIndex(sample => birthday(sample) && sample.cue!.serial === serial);
  const first = final.samples[firstIndex]!;
  const birthSamples = final.samples.filter(sample => birthday(sample) && sample.cue!.serial === serial);
  const endpoints = final.stopJournal.filter(({ stop }) => same(stop));
  const allIdentities = [...new Set([
    ...final.samples.flatMap(sample => sample.audio.filter(value => value.id === targetId).map(identity)),
    ...final.stopJournal.filter(({ stop }) => stop.id === targetId).map(({ stop }) => identity(stop)),
  ])];
  soft(endpoints, 'The original birthday sink has exactly one terminal observation').toHaveLength(1);
  soft(allIdentities, 'No replacement birthday player is created').toEqual([key]);
  const terminal = endpoints[0];
  if (mode === 'resume') {
    soft(terminal?.stop).toMatchObject({ resource, reason: 'scene-removed', empty: true, paused: false });
    soft(terminal?.stop.positionMs ?? -1).toBeGreaterThanOrEqual(track.durationMs - 100);
    // The original birthday does not query GetStatus: its explicit release is
    // at notification closure. An empty sink may therefore remain until then.
    // Keep the actual empty endpoint and the still-visible notice as separate
    // observations, without requiring an earlier resource release.
    soft(final.samples.some(sample => birthday(sample) && sample.cue!.serial === serial && sample.cue!.elapsedMs < 3000 &&
      sample.requestedAt >= final.resumed!.completedAt && sample.contexts.length === final.resumed!.contexts.length &&
      sample.contexts.every(context => {
        const baseline = final.resumed!.contexts.find(value => value.identity === context.identity);
        return baseline && context.state === 'running' && context.timeMs - baseline.timeMs >= track.durationMs + 100;
      })), 'The birthday notification remains visible after the resumed device processes its complete WAV interval').toBe(true);
  } else {
    soft(terminal?.stop, 'Timeout or explicit skip is allowed to stop this still-unfinished decoder').toMatchObject({
      resource, reason: 'scene-removed', empty: false,
    });
    soft(terminal?.stop.positionMs ?? Infinity).toBeLessThan(track.durationMs - 100);
    if (mode === 'timeout') {
      assertSuspended(final, suspendedWindow(final, ended.completedAt));
      soft(terminal?.stop.appTimeMs ?? -1, 'The original sink is stopped at notification closure, not earlier by WAV metadata').toBeGreaterThanOrEqual(
        first.appTimeMs - first.cue!.elapsedMs + 3000);
    } else {
      const skip = final.inputs.find(input => input.label === 'birthday-skip')!;
      expect(skip.latestSample?.cue).toMatchObject({ kind: 'birthday', serial });
      expect(skip.latestSample!.cue!.elapsedMs).toBeLessThan(2000);
      assertSuspended(final, suspendedWindow(final, skip.requestedAt));
      expect(final.samples.some(sample => sample.requestedAt >= skip.completedAt! && sample.contexts.length === skip.contexts.length &&
        sample.contexts.every(context => context.state === 'running' && skip.contexts.some(value => value.identity === context.identity))),
      'The actual Enter gesture unlocks the same device').toBe(true);
      soft(terminal?.firstObservedAt ?? -1, 'The unfinished sink is stopped only after the actual skip input').toBeGreaterThanOrEqual(skip.requestedAt);
      soft(ended.appTimeMs - (first.appTimeMs - first.cue!.elapsedMs), 'Real Enter ends the notice before its timeout').toBeLessThan(3000);
    }
  }
  if (mode !== 'skip') {
    const elapsedAtFirstAbsentSample = ended.appTimeMs - (first.appTimeMs - first.cue!.elapsedMs);
    soft(Math.max(...birthSamples.map(sample => sample.cue!.elapsedMs)), 'The notice remains visible close to its original deadline').toBeGreaterThanOrEqual(2800);
    soft(elapsedAtFirstAbsentSample, 'The original strict >3000 ms timeout is retained').toBeGreaterThan(3000);
    soft(elapsedAtFirstAbsentSample, 'An unfinished device must not extend the notice to finish its audio').toBeLessThanOrEqual(3300);
    expect(final.inputs.map(input => input.label)).toEqual(['fortune-cancel']);
  }
  soft(final.samples.filter(sample => sample.requestedAt >= ended.completedAt).some(sample => sample.audio.some(value => value.id === targetId)),
    'Birthday audio does not continue into the following scene').toBe(false);
  soft(final.error).toBeNull(); soft(errors).toEqual([]);
  soft(createHash('sha256').update(await readFile(final.source.path)).digest('hex')).toBe(sourceSha256);
  await page.evaluate(result => { window.__nativeEventAudio!.result = result; }, {
    primary, windowSample, expectedCueSerial: serial, originalIdentity: key, startPosition,
    firstBirthday: first, firstAfterBirthday: ended, endpoints, allIdentities,
    classification: terminal?.stop.empty === true ? 'natural-empty-observed' : terminal?.stop.empty === false
      ? 'unfinished-sink-removed' : 'no-numeric-terminal-evidence',
  });
});
