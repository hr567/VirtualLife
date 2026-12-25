// Isolated presentation/device checks. A public map supplies background data;
// these tests DO NOT reach a talent market or emit a domain careerChanged event.
// Only a saved NativeSequence is injected through the existing compatibility
// file UI. Domain bytes/checksum/RNG/revision stay exact. Normal RAF advances
// presentation; the real existing AudioContext alone is suspended/resumed.
import { expect, test, type Page } from '@playwright/test';
import { createHash } from 'node:crypto';
import { readFile, writeFile } from '../support/resources';
import path from 'node:path';
import { control, diagnostic, open, openSaves, ready } from './helpers';

const sourcePath = path.resolve('output/bevy-scenarios/map-seed-1.json');
const sourceSha256 = 'f07a94d7e2451c4add335b28e27758420c13417b8b5ca41bc97b514d652e5b25';
const payloadSha256 = '3d8f5e4e88e68c202d637e985617162cefc799145a137cca60c24d0e4e8499e6';
const targetId = 'career-transformation';
const resource = 'install/wav/yy12.wav';
const waveSha256 = '2d9ed8537119588adee18625d0989cc57e0000bf9f60fc0f36b652c64d3a9015';
const nativeReferenceSha256 = '482c7e6537d722d18aca3065983e23c25fa619bc3772c3273df6b7d387325b3f';
const decoderDurationMs = 100; // Original PCM: 1105 samples / 11025 Hz.
const soft = expect.configure({ soft: true });
const sha = (value: string | Buffer): string => createHash('sha256').update(value).digest('hex');
type Mode = 'frozen-exit' | 'resume';
type Json = Record<string, any>;
interface Track {
  id: string; resource: string; entity: string; serial: number; originMs: number;
  durationMs: number; positionMs: number | null; paused: boolean | null;
  expectedPositionMs: number | null; preserveCursor: boolean | null;
}
interface Stop extends Omit<Track, 'expectedPositionMs' | 'preserveCursor'> {
  empty: boolean | null; reason: string; appTimeMs: number;
}
interface Context { identity: number; state: AudioContextState; timeMs: number }
interface Cue {
  kind: string; serial: number; frame: number; started: boolean; elapsedMs: number; clockStarted: boolean;
  beforeProfession: number | null; afterProfession: number | null;
  audio: { position_ms: number; finished: boolean } | null;
}
interface Snapshot { life?: { profession: number } }
interface Sample {
  requestedAt: number; completedAt: number; requestedStage: string; completedStage: string;
  appTimeMs: number; frameNumber: number; loading: boolean; screen: string;
  revision: number | null; lastSeq: number | null; turn: number | null; mapId: string | null;
  profession: number | null; hostActivity: string | null; enteringAdulthood: boolean | null;
  pendingKind: string | null; deferredEffects: unknown[];
  domainExact: boolean;
  panel: { phase: string; elapsed: number; selection: number } | null;
  cue: Cue | null; queuedCues: Cue[]; audio: Track[]; contexts: Context[];
}
interface Capture { label: string; domain: string; presentationJson: string }
interface DeviceMark { requestedAt: number; completedAt: number; contexts: Context[]; sourceSample?: Sample }
interface InputMark { label: string; action: string; requestedAt: number; completedAt?: number; latestSample: Sample | null }
interface Source {
  kind: 'isolated-presentation-device';
  path: string; sha256: string; payloadSha256: string; bytes: number; importEnvelopeJson: string;
  backgroundOnly: true; contentId: string; nativeShellSha256: string; nativeReferenceSha256: string; waveSha256: string;
}
interface Injection {
  kind: 'synthetic-native-sequence-only'; originalDomain: string; originalPresentationJson: string;
  originalSnapshotJson: string; injectedPresentationJson: string; envelopeJson: string;
  envelopeSha256: string; injectedPayloadSha256: string; preparationSerial: number; targetSerial: number;
  beforeProfession: 4; afterProfession: 10; syntheticStage: 6; preservedUnsafeIntegers: number;
  domainPrefixExact: boolean; onlySequenceChanged: boolean;
}
interface Observation {
  schema: 'career-audio-device-isolated-v1'; mode: Mode; source: Source; injection: Injection; running: boolean; stage: string;
  error: string | null; resumePreconditionFailed: string | null; samples: Sample[];
  stopJournal: { firstObservedAt: number; stop: Stop }[]; inputs: InputMark[]; captures: Capture[];
  suspended?: DeviceMark; resumed?: DeviceMark;
  targetSerial?: number; result?: unknown;
}
declare global {
  interface Window {
    __careerIsolatedAudioDevice?: Observation;
    __careerIsolatedDeviceClocks?: () => Context[];
  }
}
const errorsByPage = new WeakMap<Page, string[]>();
const identity = (track: Track | Stop): string => `${track.resource}|${track.id}|${track.entity}|${track.serial}|${track.originMs}`;
const target = (sample: Sample, serial: number): boolean => sample.cue?.kind === targetId && sample.cue.serial === serial;

test.use({ viewport: { width: 640, height: 480 } });
test.afterEach(async ({ page }, info) => {
  if (page.isClosed()) return;
  try {
    const captured = await page.evaluate(async () => {
      const observation = window.__careerIsolatedAudioDevice;
      if (observation) observation.running = false;
      const inspected = observation ? await window.__virtualLifeBevy!.inspect!() : null;
      return { observation, diagnostic: window.__virtualLifeBevy?.diagnostics,
        closure: inspected ? { domain: inspected.domain, presentationJson: inspected.presentationJson } : null };
    });
    if (!captured.observation) return;
    const output = info.outputPath('career-audio-device-isolated-final.json');
    await writeFile(output, JSON.stringify({ ...captured,
      sourceAfterSha256: sha(await readFile(captured.observation.source.path)), errors: errorsByPage.get(page) ?? [],
      closureDomainExact: captured.closure?.domain === captured.observation.injection.originalDomain,
      closureDomainSha256: captured.closure ? sha(captured.closure.domain) : null,
      limitation: 'Isolated synthetic presentation with exact unchanged public domain. No naturally reached careerChanged event, talent-market route, physical waveform or original GUI is claimed. Only NativeSequence changes; normal RAF and actual decoder/context observations are retained, including missing frame numbers.',
    }));
    await info.attach('career-audio-device-isolated-final.json', { path: output, contentType: 'application/json' });
    await info.attach('unchanged-background-map-source.json', { body: captured.observation.source.importEnvelopeJson, contentType: 'application/json' });
    await info.attach('isolated-presentation-import.json', { body: captured.observation.injection.envelopeJson, contentType: 'application/json' });
    await info.attach('original-domain.raw.json', { body: captured.observation.injection.originalDomain, contentType: 'application/json' });
    await info.attach('injected-presentation.raw.json', { body: captured.observation.injection.injectedPresentationJson, contentType: 'application/json' });
    const screenshot = info.outputPath('career-audio-device-isolated-final.png');
    await page.screenshot({ path: screenshot });
    await info.attach('career-audio-device-isolated-final.png', { path: screenshot, contentType: 'image/png' });
  } finally {
    // Cleanup follows evidence capture; this is never the tested resume.
    if (!page.isClosed()) await page.evaluate(async () => {
      const contexts = Array.from((globalThis as unknown as Record<symbol, Set<AudioContext>>)[Symbol.for('virtual-life-bevy.audio-contexts')] ?? []);
      await Promise.all(contexts.filter(context => context.state === 'suspended').map(context => context.resume()));
    });
  }
});

async function prepareSource(): Promise<Source> {
  const bytes = await readFile(sourcePath), envelopeJson = bytes.toString('utf8'), envelope = JSON.parse(envelopeJson);
  const saved = JSON.parse(envelope.payload);
  expect(sha(bytes)).toBe(sourceSha256);
  expect(sha(envelope.payload)).toBe(payloadSha256);
  expect(envelope).toMatchObject({ format: 'virtual-life-bevy-save', version: 1, checksum: payloadSha256, contentId: saved.contentHash });
  expect(typeof envelope.savedAt).toBe('string'); expect(Number.isFinite(Date.parse(envelope.savedAt))).toBe(true);
  expect(saved).toMatchObject({ format: 'virtual-life-bevy-save', version: 1 });
  expect(envelope.contentId).toBe('714096cc73b463bffcfcae9a45f3166c5197068b3df432bc1bd8e8ecc3875e22');
  expect(envelope.presentation).toBeUndefined(); expect(saved.presentation).toBeUndefined();
  expect(saved.state).toMatchObject({ phase: 'playing', mapId: 'park', lastSeq: 3, revision: 3, hostActivity: null, pending: null });
  expect(saved.state).not.toHaveProperty('nativeView');
  const shellBytes = await readFile('assets/catalog/native-shell.json');
  const shell = JSON.parse(shellBytes.toString('utf8')).transformation;
  expect(shell).toMatchObject({ sound: resource, frames: 72, switchFrame: 35, animation: { frameCount: 72 } });
  const wave = await readFile(`assets/game/objects/${waveSha256.slice(0, 2)}/${waveSha256}.wav`);
  expect(sha(wave)).toBe(waveSha256); expect(wave.length).toBe(1149);
  const nativeBytes = await readFile('tests/fixtures/original-career-audio.json');
  expect(sha(nativeBytes)).toBe(nativeReferenceSha256);
  const native = JSON.parse(nativeBytes.toString('utf8')) as { cases: {
    frames: unknown[]; staticCatalogProjectionExact: boolean;
    calls: { kind: string; method?: string; resource?: string; submittedFrames: number; buffer?: number }[];
  }[] };
  expect(native.cases).toHaveLength(2);
  for (const original of native.cases) {
    expect(original.staticCatalogProjectionExact).toBe(true); expect(original.frames).toHaveLength(74);
    const calls = original.calls.filter(call => call.kind === 'COM');
    expect(calls.map(call => call.method)).toEqual(['Stop', 'Play', 'Stop', 'Release']);
    expect(calls.map(call => call.submittedFrames)).toEqual([0, 0, 74, 74]);
    expect(calls.every(call => call.resource === resource)).toBe(true);
    expect(new Set(calls.map(call => call.buffer)).size).toBe(1);
  }
  return { kind: 'isolated-presentation-device', path: sourcePath, sha256: sourceSha256, payloadSha256,
    bytes: bytes.length, importEnvelopeJson: envelopeJson, backgroundOnly: true,
    contentId: envelope.contentId, nativeShellSha256: sha(shellBytes), nativeReferenceSha256, waveSha256 };
}

function stringifyExact(value: unknown): string {
  const rawJSON = (JSON as typeof JSON & { rawJSON(value: string): unknown }).rawJSON;
  if (!rawJSON) throw Error('Exact JSON integer serialization is required for the production presentation');
  return JSON.stringify(value, (_key, item) => typeof item === 'bigint' ? rawJSON(item.toString()) : item);
}
async function prepareInjection(page: Page, source: Source): Promise<Injection> {
  const captured = await page.evaluate(async () => {
    const inspected = await window.__virtualLifeBevy!.inspect!();
    return { domain: inspected.domain, presentationJson: inspected.presentationJson, snapshot: window.__virtualLifeBevy!.diagnostics.snapshot };
  });
  const original = JSON.parse(source.importEnvelopeJson);
  expect(captured.domain, 'Public background import must preserve the complete original domain bytes').toBe(original.payload);
  expect(sha(captured.domain)).toBe(payloadSha256);
  // Recover unsafe integer tokens from the production JSON rather than passing
  // its u64 cache identities through Number. Other fields are left as decoded.
  let preservedUnsafeIntegers = 0;
  const parseExact = JSON.parse as (text: string, revive: (key: string, value: unknown, context: { source?: string }) => unknown) => Json;
  const originalUi = parseExact(captured.presentationJson, (_key, value, context) => {
    if (typeof value === 'number' && Number.isInteger(value) && !Number.isSafeInteger(value)) {
      if (!context?.source || !/^-?\d+$/.test(context.source)) throw Error('Unsafe presentation integer has no exact source token');
      preservedUnsafeIntegers++; return BigInt(context.source);
    }
    return value;
  });
  expect(originalUi.runtime.sequence?.cues ?? []).toHaveLength(0);
  expect(Number.isSafeInteger(originalUi.runtime.frame_number)).toBe(true);
  const preparationSerial = originalUi.runtime.frame_number * 1024;
  expect(Number.isSafeInteger(preparationSerial + 1)).toBe(true);
  const snapshot = structuredClone(captured.snapshot) as Json;
  expect(snapshot).toMatchObject({ mapId: 'park', lastSeq: 3, revision: 3, life: { stage: 2, profession: -1 } });
  const before = { ...structuredClone(snapshot), pending: null, scene: null,
    life: { ...structuredClone(snapshot.life), stage: 6, profession: 4 } };
  const after = { ...structuredClone(snapshot), pending: null, scene: null,
    life: { ...structuredClone(snapshot.life), stage: 6, profession: 10 } };
  const ui = structuredClone(originalUi);
  ui.runtime.sequence = { snapshot: structuredClone(snapshot), cues: [
    { kind: 'lifeNotice', scene: null, data: { index: 0, snapshot: structuredClone(snapshot) },
      frame: 0, elapsed_ms: 0, started: false, serial: preparationSerial, map_music_stopped: true },
    { kind: 'career-transformation', scene: null, data: { before, after },
      frame: 0, elapsed_ms: 0, started: false, serial: preparationSerial + 1, map_music_stopped: true },
  ] };
  const reverted = structuredClone(ui);
  if (Object.hasOwn(originalUi.runtime, 'sequence')) reverted.runtime.sequence = originalUi.runtime.sequence;
  else delete reverted.runtime.sequence;
  expect(reverted, 'The injected sequence is the only changed presentation field').toEqual(originalUi);
  const injectedPresentationJson = stringifyExact(ui);
  expect(captured.domain.endsWith('}')).toBe(true);
  const suffix = ',"presentation":' + injectedPresentationJson + '}';
  const payload = captured.domain.slice(0, -1) + suffix;
  const domainPrefixExact = payload.slice(0, -suffix.length) + '}' === captured.domain;
  expect(domainPrefixExact).toBe(true);
  const injectedDomain = JSON.parse(payload); delete injectedDomain.presentation;
  expect(injectedDomain).toEqual(JSON.parse(captured.domain));
  expect(injectedDomain.checksum).toBe(JSON.parse(original.payload).checksum);
  const envelopeJson = JSON.stringify({ ...original, payload, checksum: sha(payload) });
  return { kind: 'synthetic-native-sequence-only', originalDomain: captured.domain,
    originalPresentationJson: captured.presentationJson, originalSnapshotJson: stringifyExact(snapshot),
    injectedPresentationJson, envelopeJson, envelopeSha256: sha(envelopeJson), injectedPayloadSha256: sha(payload),
    preparationSerial, targetSerial: preparationSerial + 1, beforeProfession: 4, afterProfession: 10,
    syntheticStage: 6, preservedUnsafeIntegers, domainPrefixExact, onlySequenceChanged: true };
}

async function observe(page: Page, source: Source, mode: Mode, injection: Injection): Promise<void> {
  await page.evaluate(({ source, mode, injection }) => {
    const contextIds = new Map<AudioContext, number>();
    window.__careerIsolatedDeviceClocks = () => Array.from((globalThis as unknown as Record<symbol, Set<AudioContext>>)[Symbol.for('virtual-life-bevy.audio-contexts')] ?? [])
      .map(context => {
        if (!contextIds.has(context)) contextIds.set(context, contextIds.size);
        return { identity: contextIds.get(context)!, state: context.state, timeMs: context.currentTime * 1000 };
      });
    const data: Observation = { schema: 'career-audio-device-isolated-v1', source, injection, mode, running: true, stage: 'before-isolated-file-import',
      error: null, resumePreconditionFailed: null, samples: [], stopJournal: [], inputs: [], captures: [] };
    window.__careerIsolatedAudioDevice = data;
    const seenStops = new Set<string>();
    void (async () => {
      try {
        while (data.running) {
          const requestedAt = performance.now(), requestedStage = data.stage;
          const inspected = await window.__virtualLifeBevy!.inspect!() as unknown as {
            domain: string; presentationJson: string; audio: Track[]; audioStops: Stop[];
          };
          const state = JSON.parse(inspected.domain).state, ui = JSON.parse(inspected.presentationJson);
          const diagnostic = window.__virtualLifeBevy!.diagnostics;
          const snapshot = diagnostic.snapshot as Snapshot;
          const cues: Cue[] = (ui.runtime.sequence?.cues ?? []).map((cue: {
            kind: string; serial: number; frame: number; started: boolean; elapsed_ms: number;
            data?: { clockStarted?: boolean; before?: { life?: { profession: number } }; after?: { life?: { profession: number } } };
            audio?: { position_ms: number; finished: boolean };
          }) => ({ kind: cue.kind, serial: cue.serial, frame: cue.frame, started: cue.started, elapsedMs: cue.elapsed_ms,
            clockStarted: cue.data?.clockStarted === true, beforeProfession: cue.data?.before?.life?.profession ?? null,
            afterProfession: cue.data?.after?.life?.profession ?? null, audio: cue.audio ?? null }));
          const completedAt = performance.now();
          for (const stop of inspected.audioStops) {
            const key = JSON.stringify(stop);
            if (!seenStops.has(key)) { seenStops.add(key); data.stopJournal.push({ firstObservedAt: completedAt, stop }); }
          }
          const panel = ui.profile._nativePanel;
          const sample: Sample = { requestedAt, completedAt, requestedStage, completedStage: data.stage,
            appTimeMs: ui.time_ms, frameNumber: ui.runtime.frame_number, loading: diagnostic.loading, screen: diagnostic.screen,
            revision: state.revision ?? null, lastSeq: state.lastSeq ?? null, turn: state.turn ?? null, mapId: state.mapId ?? null,
            profession: snapshot.life?.profession ?? null, hostActivity: state.hostActivity?.kind ?? null,
            enteringAdulthood: state.hostActivity?.entering_adulthood ?? null, pendingKind: state.pending?.kind ?? null,
            domainExact: inspected.domain === injection.originalDomain,
            deferredEffects: state.deferredMapEffects ?? [], panel: panel ? { phase: panel.phase, elapsed: panel.elapsed, selection: panel.selection } : null,
            cue: cues[0] ?? null, queuedCues: cues, audio: inspected.audio, contexts: window.__careerIsolatedDeviceClocks!() };
          data.samples.push(sample);
          if (!data.captures.length) data.captures.push({ label: 'first-observed-background-domain', domain: inspected.domain, presentationJson: inspected.presentationJson });
          // The file-picker gesture has already finished when the injected
          // queue appears. Suspend inside this observer during its silent
          // 3000 ms lifeNotice, before any transformation frame is started.
          if (!data.suspended && sample.screen === 'Game' && sample.cue?.kind === 'lifeNotice' && sample.cue.serial === injection.preparationSerial) {
            const pendingTarget = ui.runtime.sequence.cues[1];
            if (sample.cue.elapsedMs >= 3000 || pendingTarget?.kind !== 'career-transformation' ||
              pendingTarget.serial !== injection.targetSerial || pendingTarget.started || pendingTarget.frame !== 0 || pendingTarget.elapsed_ms !== 0 ||
              sample.audio.some(track => track.id === 'career-transformation')) throw Error('Isolated preparation window was missed');
            if (!sample.domainExact) throw Error('Domain changed before isolated device suspension');
            const contexts = Array.from((globalThis as unknown as Record<symbol, Set<AudioContext>>)[Symbol.for('virtual-life-bevy.audio-contexts')] ?? []);
            if (!contexts.length || contexts.some(context => context.state !== 'running')) throw Error('File import did not leave the existing real device running');
            data.captures.push({ label: 'isolated-lifeNotice-before-suspension', domain: inspected.domain, presentationJson: inspected.presentationJson });
            const requestedAt = performance.now();
            await Promise.all(contexts.map(context => context.suspend()));
            const completedAt = performance.now(), suspendedContexts = window.__careerIsolatedDeviceClocks!();
            if (suspendedContexts.some(context => context.state !== 'suspended')) throw Error('Real device suspension did not complete');
            const verified = await window.__virtualLifeBevy!.inspect!();
            const queue = JSON.parse(verified.presentationJson).runtime.sequence?.cues;
            if (verified.domain !== injection.originalDomain || queue?.[0]?.kind !== 'lifeNotice' ||
              queue[0].serial !== injection.preparationSerial || queue[0].elapsed_ms >= 3000 ||
              queue[1]?.kind !== 'career-transformation' || queue[1].serial !== injection.targetSerial ||
              queue[1].started || queue[1].frame !== 0 || queue[1].elapsed_ms !== 0) {
              throw Error('Preparation ended or domain changed before suspension verification');
            }
            data.suspended = { requestedAt, completedAt, contexts: suspendedContexts, sourceSample: sample };
            data.captures.push({ label: 'isolated-lifeNotice-suspension-verified', domain: verified.domain, presentationJson: verified.presentationJson });
            data.stage = 'suspended-through-natural-lifeNotice';
          }
          if (sample.cue?.kind === 'career-transformation' && data.targetSerial === undefined) {
            if (sample.cue.serial !== injection.targetSerial) throw Error('Unexpected isolated target identity');
            data.targetSerial = sample.cue.serial;
            data.captures.push({ label: 'first-isolated-transformation', domain: inspected.domain, presentationJson: inspected.presentationJson });
          }
          // The 100 ms WAV is shorter than an external Playwright round trip.
          // Resume directly from this actual sink sample, without another input.
          if (mode === 'resume' && data.suspended && !data.resumed && !data.resumePreconditionFailed && sample.cue?.kind === 'career-transformation') {
            const sink = !sample.loading && sample.audio.find(track => track.id === 'career-transformation' && track.serial === data.targetSerial && track.positionMs !== null && track.paused === false);
            if (sink) {
              if (sample.cue.frame > 20) {
                data.resumePreconditionFailed = `First numeric target sink was observed too late, at frame ${sample.cue.frame}`;
              } else {
                const contexts = Array.from((globalThis as unknown as Record<symbol, Set<AudioContext>>)[Symbol.for('virtual-life-bevy.audio-contexts')] ?? []);
                if (!contexts.length || contexts.some(context => context.state !== 'suspended')) throw Error('Actual resume baseline is not suspended');
                const requestedAt = performance.now();
                await Promise.all(contexts.map(context => context.resume()));
                data.resumed = { requestedAt, completedAt: performance.now(), contexts: window.__careerIsolatedDeviceClocks!(), sourceSample: sample };
                data.stage = 'resumed-during-transformation';
              }
            }
          }
          await new Promise(requestAnimationFrame);
        }
      } catch (error) {
        data.error = error instanceof Error ? error.message : String(error); data.running = false;
      }
    })();
  }, { source, mode, injection });
}

async function markInput(page: Page, label: string, action: string): Promise<void> {
  await page.evaluate(({ label, action }) => {
    const data = window.__careerIsolatedAudioDevice!; data.stage = label;
    data.inputs.push({ label, action, requestedAt: performance.now(), latestSample: data.samples.at(-1) ?? null });
  }, { label, action });
}
async function finishInput(page: Page): Promise<void> {
  await page.evaluate(() => { window.__careerIsolatedAudioDevice!.inputs.at(-1)!.completedAt = performance.now(); });
}
function assertFrozen(data: Observation, until: number): Sample[] {
  const mark = data.suspended!;
  const samples = data.samples.filter(sample => sample.requestedAt >= mark.completedAt && sample.completedAt <= until);
  expect(samples.length, 'The controlled real-device interval was directly observed').toBeGreaterThan(1);
  expect(mark.contexts.length).toBeGreaterThan(0);
  expect(samples.every(sample => sample.contexts.length === mark.contexts.length && sample.contexts.every(context => {
    const baseline = mark.contexts.find(value => value.identity === context.identity);
    return baseline && context.state === 'suspended' && Math.abs(context.timeMs - baseline.timeMs) < 1;
  })), 'The same real contexts stay suspended without consuming device time').toBe(true);
  return samples;
}
async function resumeAfterExit(page: Page): Promise<void> {
  await page.evaluate(async () => {
    const data = window.__careerIsolatedAudioDevice!;
    const contexts = Array.from((globalThis as unknown as Record<symbol, Set<AudioContext>>)[Symbol.for('virtual-life-bevy.audio-contexts')] ?? []);
    if (!contexts.length || contexts.some(context => context.state !== 'suspended')) throw Error('Exit baseline is not the same suspended device');
    const requestedAt = performance.now(); await Promise.all(contexts.map(context => context.resume()));
    data.resumed = { requestedAt, completedAt: performance.now(), contexts: window.__careerIsolatedDeviceClocks!() };
    data.stage = 'resumed-after-transformation-exit';
  });
}

for (const mode of ['frozen-exit', 'resume'] as const) test(`isolated career presentation ${mode === 'frozen-exit' ? 'stops one unfinished frozen buffer at its finite exit' : 'finishes its original short buffer after device resume without replay'}`, async ({ page }, info) => {
  test.setTimeout(120_000);
  const source = await prepareSource();
  const errors = await open(page); errorsByPage.set(page, errors);
  page.on('console', message => { if (message.type() === 'error') errors.push(message.text()); });
  await expect(page.locator('#game-canvas')).toHaveAttribute('data-renderer', 'webgpu');
  // Both imports use the real file UI; no clock-control helper is involved.
  await control(page, '继续游戏'); await control(page, '选择槽位 1');
  const baseChoosing = page.waitForEvent('filechooser'); await control(page, '导入 .n2');
  await (await baseChoosing).setFiles(sourcePath);
  await expect.poll(async () => (await diagnostic(page)).screen).toBe('Game'); await ready(page);
  await page.mouse.move(639, 479); await ready(page);
  const injection = await prepareInjection(page, source);
  await observe(page, source, mode, injection);
  await expect.poll(() => page.evaluate(() => window.__careerIsolatedAudioDevice!.samples.length)).toBeGreaterThan(0);
  await markInput(page, 'import-isolated-sequence', 'real-system-menu/load/file-picker; synthetic presentation only');
  await openSaves(page, 'load');
  const choosing = page.waitForEvent('filechooser'); await control(page, '导入 .n2');
  await (await choosing).setFiles({ name: 'isolated-career-presentation.json', mimeType: 'application/json', buffer: Buffer.from(injection.envelopeJson) });
  await finishInput(page);
  // The observer performs suspension immediately when the imported preparation
  // cue appears. Waiting for ready() here could consume its finite 3 s window.
  await expect.poll(() => page.evaluate(() => {
    const data = window.__careerIsolatedAudioDevice!;
    return data.error ?? (data.suspended ? 'suspended' : 'waiting');
  }), { timeout: 30_000, intervals: [20, 40, 80], message: 'Real device suspension is verified while the synthetic silent lifeNotice is still active' }).toBe('suspended');
  const preparation = await page.evaluate(() => window.__careerIsolatedAudioDevice!.captures.filter(capture => capture.label.startsWith('isolated-lifeNotice-')));
  expect(preparation).toHaveLength(2);
  expect(preparation.map(capture => capture.domain), 'Both sides of actual suspension preserve the exact original domain').toEqual([injection.originalDomain, injection.originalDomain]);
  await expect.poll(() => page.evaluate(() => window.__careerIsolatedAudioDevice!.targetSerial), {
    timeout: 30_000, intervals: [20, 40, 80], message: 'Normal RAF naturally completes the preparation cue and starts the explicitly isolated transformation',
  }).not.toBeUndefined();
  const first = await page.evaluate(() => window.__careerIsolatedAudioDevice!.samples.find(sample => sample.cue?.kind === 'career-transformation')!);
  const serial = first.cue!.serial;
  expect(serial).toBe(injection.targetSerial);
  expect(first.cue).toMatchObject({ beforeProfession: 4, afterProfession: 10 });
  const screenshot = info.outputPath(`career-isolated-${mode}-observed.png`);
  await page.screenshot({ path: screenshot });
  await info.attach(`career-isolated-${mode}-observed.png`, { path: screenshot, contentType: 'image/png' });
  await soft.poll(() => page.evaluate(serial => {
    const data = window.__careerIsolatedAudioDevice!;
    const index = data.samples.findIndex(sample => sample.cue?.kind === 'career-transformation' && sample.cue.serial === serial);
    return index >= 0 && data.samples.slice(index + 1).some(sample => !sample.loading &&
      (sample.cue?.kind !== 'career-transformation' || sample.cue.serial !== serial));
  }, serial), { timeout: 20_000, intervals: [20, 40, 80], message: 'The finite 74-submission animation ends independently of the audio device' }).toBe(true);
  const ended = await page.evaluate(serial => {
    const samples = window.__careerIsolatedAudioDevice!.samples;
    const index = samples.findIndex(sample => sample.cue?.kind === 'career-transformation' && sample.cue.serial === serial);
    return samples.slice(index + 1).find(sample => !sample.loading &&
      (sample.cue?.kind !== 'career-transformation' || sample.cue.serial !== serial)) ?? null;
  }, serial);
  if (!ended) {
    const stalled = await page.evaluate(() => window.__careerIsolatedAudioDevice!);
    if (!stalled.resumed) assertFrozen(stalled, stalled.samples.at(-1)!.completedAt);
    expect(stalled.error).toBeNull(); expect(errors).toEqual([]);
    expect(stalled.samples.every(sample => sample.domainExact)).toBe(true);
    await page.evaluate(result => { window.__careerIsolatedAudioDevice!.result = result; }, { classification: 'isolated-transformation-did-not-reach-finite-exit', first, serial });
    return;
  }
  if (mode === 'frozen-exit') {
    const frozen = await page.evaluate(() => window.__careerIsolatedAudioDevice!);
    assertFrozen(frozen, ended.completedAt);
    await resumeAfterExit(page);
  } else {
    const resumed = await page.evaluate(() => window.__careerIsolatedAudioDevice!);
    expect(resumed.resumePreconditionFailed).toBeNull();
    expect(resumed.resumed, 'An actual numeric sink was observed early enough to resume during this same cue').toBeDefined();
    assertFrozen(resumed, resumed.resumed!.requestedAt);
  }
  await expect.poll(() => page.evaluate(endedAt => {
    const data = window.__careerIsolatedAudioDevice!, last = data.samples.at(-1), mark = data.resumed;
    return !!last && !!mark && last.requestedAt >= mark.completedAt && last.appTimeMs >= endedAt + 300 &&
      last.contexts.length === mark.contexts.length && last.contexts.every(context => {
        const before = mark.contexts.find(value => value.identity === context.identity);
        return before && context.state === 'running' && context.timeMs - before.timeMs >= 300;
      });
  }, ended.appTimeMs), { timeout: 15_000, intervals: [20, 40, 80], message: 'The same resumed real device advances beyond the completed animation' }).toBe(true);
  const closure = await page.evaluate(async () => {
    const inspected = await window.__virtualLifeBevy!.inspect!();
    const value = { label: 'after-isolated-animation-and-device-resume', domain: inspected.domain, presentationJson: inspected.presentationJson };
    window.__careerIsolatedAudioDevice!.captures.push(value);
    return value;
  });
  expect(closure.domain, 'The complete domain remains byte-for-byte identical after the isolated animation').toBe(injection.originalDomain);
  const final = await page.evaluate(() => window.__careerIsolatedAudioDevice!);
  expect(final.error).toBeNull(); expect(errors).toEqual([]); expect((await diagnostic(page)).error).toBeNull();
  expect(final.samples.every(sample => sample.domainExact), 'Every inspected domain matches the unedited public background payload').toBe(true);
  expect(final.captures.every(capture => capture.domain === injection.originalDomain)).toBe(true);
  expect(final.inputs.map(input => input.label)).toEqual(['import-isolated-sequence']);
  const preparationFrame = final.samples.find(sample => sample.cue?.kind === 'lifeNotice' &&
    sample.cue.serial === injection.preparationSerial && sample.cue.started);
  expect(preparationFrame, 'The silent preparation is observed running under normal RAF').toBeDefined();
  const preparationStartedAt = preparationFrame!.appTimeMs - preparationFrame!.cue!.elapsedMs;
  expect(first.appTimeMs - preparationStartedAt, 'The preparation expires only after its natural strict 3000 ms threshold').toBeGreaterThan(3000);
  expect(final.resumed!.contexts.map(context => context.identity)).toEqual(final.suspended!.contexts.map(context => context.identity));
  expect(sha(await readFile(sourcePath))).toBe(sourceSha256);
  const frames = final.samples.filter(sample => target(sample, serial));
  const relevant = (track: Track | Stop): boolean => track.id === targetId && track.serial === serial;
  const tracks = frames.flatMap(sample => sample.audio.filter(relevant));
  const endpoints = final.stopJournal.filter(({ stop }) => relevant(stop));
  const live = tracks.find(track => track.positionMs !== null);
  const primary = live ?? endpoints.find(({ stop }) => stop.positionMs !== null)?.stop;
  expect(primary, 'The real device creates a sink, directly observed alive or at its removal site').toBeDefined();
  const key = identity(primary!);
  const identities = [...new Set([...tracks.map(identity), ...endpoints.map(({ stop }) => identity(stop))])];
  soft(primary).toMatchObject({ id: targetId, resource, serial, originMs: 0, durationMs: decoderDurationMs });
  soft(identities, 'One original buffer identity spans this transformation').toEqual([key]);
  soft(tracks.length, 'An empty list does not prove cursor preservation').toBeGreaterThan(0);
  soft(tracks.every(track => track.preserveCursor === true)).toBe(true);
  soft(endpoints.filter(({ stop }) => stop.reason === 'resynchronized'), 'Presentation time never replaces the actual device cursor').toHaveLength(0);
  soft(endpoints, 'The original target instance has one terminal record').toHaveLength(1);
  const terminal = endpoints.find(({ stop }) => identity(stop) === key);
  soft(terminal?.stop.reason).toBe('scene-removed');
  const reference = frames.find(sample => sample.cue!.started && sample.cue!.clockStarted);
  expect(reference).toBeDefined();
  const expectedExitFrame = reference!.frameNumber + 74 - reference!.cue!.frame;
  soft(frames.filter(sample => sample.cue!.started && sample.cue!.clockStarted).every(sample =>
    sample.cue!.frame >= 0 && sample.cue!.frame < 74 && sample.frameNumber - reference!.frameNumber === sample.cue!.frame - reference!.cue!.frame),
  'Transformation advances once per actual presentation update, without an audio-duration gate').toBe(true);
  soft(ended.frameNumber).toBeGreaterThanOrEqual(expectedExitFrame);
  if (mode === 'frozen-exit') {
    const frozenTracks = final.samples.filter(sample => sample.requestedAt >= final.suspended!.completedAt && sample.completedAt <= ended.completedAt)
      .flatMap(sample => sample.audio.filter(track => relevant(track) && identity(track) === key && track.positionMs !== null));
    soft(frozenTracks.length, 'The same live numeric sink is observed across the animation').toBeGreaterThan(1);
    soft(frozenTracks.every(track => track.positionMs === 0), 'Suspension consumes no PCM samples').toBe(true);
    soft(ended.appTimeMs - first.appTimeMs).toBeGreaterThan(decoderDurationMs);
    soft(terminal?.stop).toMatchObject({ empty: false, paused: false, positionMs: 0 });
    soft(terminal?.stop.appTimeMs ?? -1).toBeGreaterThanOrEqual(frames.at(-1)!.appTimeMs);
    soft(terminal?.stop.appTimeMs ?? Infinity).toBeLessThanOrEqual(ended.appTimeMs);
  } else {
    const mark = final.resumed!;
    const resumedSink = mark.sourceSample!.audio.find(track => relevant(track) && track.positionMs !== null)!;
    expect(mark.sourceSample!.cue!.frame).toBeLessThanOrEqual(20);
    expect(identity(resumedSink)).toBe(key);
    soft(resumedSink.positionMs).toBe(0);
    soft(terminal?.stop.empty, 'The same original short PCM genuinely completes after device resume').toBe(true);
    soft(terminal?.stop.positionMs ?? 0).toBeGreaterThan(0);
    soft(terminal?.stop.positionMs ?? Infinity).toBeLessThanOrEqual(decoderDurationMs + 20);
    soft(terminal?.stop.appTimeMs ?? Infinity).toBeLessThan(ended.appTimeMs);
    soft(frames.some(sample => sample.requestedAt >= mark.completedAt && !!terminal && sample.appTimeMs >= terminal.stop.appTimeMs &&
      !sample.audio.some(relevant)), 'An active transformation frame is observed after its original buffer finishes').toBe(true);
    soft(frames.filter(sample => !!terminal && sample.appTimeMs > terminal.stop.appTimeMs).some(sample => sample.audio.some(relevant)),
      'Completion does not recreate the short sound on later transformation frames').toBe(false);
  }
  soft(final.samples.filter(sample => sample.requestedAt >= ended.completedAt + 100).some(sample => sample.audio.some(relevant)),
    'The sound remains absent after animation exit and real device resume').toBe(false);
  const observedFrames = [...new Set(frames.map(sample => sample.cue!.frame))];
  await page.evaluate(result => { window.__careerIsolatedAudioDevice!.result = result; }, {
    classification: mode === 'frozen-exit' ? 'isolated-finite-exit-with-frozen-device' : 'isolated-short-pcm-completion-during-transformation',
    first, serial, primary, originalIdentity: key, identities, endpoints, firstAfterTransformation: ended,
    expectedExitFrame, observedFrames, unsampledFrames: Array.from({ length: 74 }, (_, frame) => frame).filter(frame => !observedFrames.includes(frame)),
    decoderDurationMs, exactOriginalDurationMs: 1105 * 1000 / 11025,
    originalDomainSha256: sha(injection.originalDomain), afterDomainSha256: sha(closure.domain), domainBytesExact: closure.domain === injection.originalDomain,
    syntheticContext: { stage: 6, beforeProfession: 4, afterProfession: 10 }, preparationStartedAt,
    boundaryLimit: 'The first absent inspection is an upper bound. Observed frame deltas and the removal-site clock establish the checked interval; no fixed FPS or every-frame capture is claimed.',
  });
});
