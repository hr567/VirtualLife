// Public mode-0 payday, reached by the two original commands in AUDIT33
// capture29 -> capture30. No presentation injection, domain mutation or clock
// control: real workstar keys, a visible chosen-die click, normal RAF, and the
// existing AudioContext. Promotion/demotion/mastery are outside this coverage.
import { expect, test, type Page, type TestInfo } from '@playwright/test';
import { createHash } from 'node:crypto';
import { mkdir, readFile, writeFile } from '../support/resources';
import path from 'node:path';
import { control, diagnostic, open, ready } from './helpers';
import { screenPoint } from './helpers';

const sourcePath = path.resolve('output/audit34/browser/public-payday-before-workstar.json');
const sourceSha256 = 'ea6bcfd25fdba6cc7b7f2c4d5b83ab016eb82c4f430bbe1c0aae5ba86c2678fe';
const receiptPath = path.resolve('output/audit34/browser/public-payday-source-receipt.json');
const receiptSha256 = 'dd579c3f4b1014b772316cc24c78ea13a3f8eccbc385f35e01ab6ab26a7c1d81';
const sourceBundlePath = path.resolve('tests/fixtures/browser-payday-public.json');
const sourceBundleSha256 = '2828333a7a2c63d77dcd849560c679b8ed82a0c3058f638da5073773edcad11e';
const capture29Sha256 = '457c059ace9f2d30ef17d25834ca4d8c976798b6bad1842525c8b6e7def19944';
const capture30Sha256 = '40de9629c248605ed0199e66f6099c17caad1772dfa0f13469539be327c13d9f';
const domainHashes = {
  imported: '3aecdbafc8f59d3281f9f3fe64c1a447f140c17f7df2be490c7a6e0084eed4c9',
  afterWorkstar: '91e5ae98ea10cdd35b84d2f8fc19c0fca4eb2c7b5f157355366912caf60937bc',
  afterRoll: '2f8a3357f50aaded9c824e15f7c1e15d22189c64b4c55d2d5d083974ec19594c',
};
const nativeReferencePath = 'tests/fixtures/original-payroll-audio.json';
// Independently executed original caller; checked before browser navigation.
const nativeReferenceSha256 = '055fc9047441f786993550630bb4615fd8ddad9ac61ab0a44ce71ed9a023ace8';
const nativeCaseName = 'salary-stable-career0-rank1';
const waveSha256 = '2f0e2aa80a24742c0dc75fdc64d896c8e3a7cc6f1f4e1b5f33befc94178bc777';
const targetId = 'payroll-sound';
const resource = 'install/wav/money.wav';
const decoderDurationMs = 2219; // 48944 stereo PCM frames / 22050 Hz.
const exactOriginalDurationMs = 48944 * 1000 / 22050;
const expectedOutcome = { previousLevel: 1, level: 1, mastered: false, salary: 900, spouseSalary: 0, total: 900 };
const soft = expect.configure({ soft: true });
const sha = (value: string | Buffer): string => createHash('sha256').update(value).digest('hex');
type Mode = 'frozen-exit' | 'early-resume';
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
  kind: string; serial: number; frame: number; started: boolean; elapsedMs: number;
  mode: number | null; career: number | null; landed: boolean | null; outcome: Json | null;
  stepMs: number | null; stepKind: string | null; stepDelayMs: number | null;
  animationFrame: number | null; stepsLength: number | null;
  motion: { cursor: number; frames: number; started: boolean } | null;
  audio: { position_ms: number; finished: boolean } | null;
}
interface Sample {
  requestedAt: number; completedAt: number; requestedStage: string; completedStage: string;
  appTimeMs: number; frameNumber: number; loadingAtRequest: boolean; loading: boolean; screen: string;
  revision: number; lastSeq: number; turn: number; mapId: string; tileId: number;
  phase: string; hostActivity: string | null; pendingKind: string | null;
  domainStage: 'imported' | 'afterWorkstar' | 'afterRoll' | 'unexpected';
  domainExact: boolean; cue: Cue | null; queuedCues: Cue[]; audio: Track[]; contexts: Context[];
}
interface Capture { label: string; domain: string; presentationJson: string }
interface DeviceMark { requestedAt: number; completedAt: number; contexts: Context[]; sourceSample?: Sample }
interface InputMark {
  label: 'workstar' | 'roll7'; action: string; requestedAt: number; completedAt?: number;
  releasedAt?: number; keys?: { key: string; downAt: number; upAt: number }[];
  latestSample: Sample | null;
}
interface Source {
  kind: 'public-payday-original-workstar-route'; path: string; sha256: string; bytes: number; envelopeJson: string;
  receiptPath: string; receiptSha256: string; receiptJson: string;
  capture29Sha256: string; capture30Sha256: string;
  domains: { imported: string; afterWorkstar: string; afterRoll: string };
  domainHashes: typeof domainHashes; commandJson: string[]; expectedResponseJson: string[];
  nativeReferencePath: string; nativeReferenceSha256: string; nativeCaseName: string;
  nativeMode0AudioCalls: Json[]; nativeSubmissions: number; nativeExplicitSleepMs: number;
  nativeEventsSha256: string; waveSha256: string;
}
interface Observation {
  schema: 'public-payday-audio-device-v1'; mode: Mode; source: Source; running: boolean; stage: string;
  error: string | null; resumePreconditionFailed: string | null; samples: Sample[];
  stopJournal: { firstObservedAt: number; stop: Stop }[]; inputs: InputMark[]; captures: Capture[];
  suspended?: DeviceMark; resumed?: DeviceMark; targetSerial?: number; targetSteps?: Json[];
  result?: Json; executionComplete: boolean;
}
declare global {
  interface Window {
    __payrollAudioDevice?: Observation;
    __payrollDeviceClocks?: () => Context[];
  }
}
const errorsByPage = new WeakMap<Page, string[]>();
const identity = (track: Track | Stop): string => `${track.resource}|${track.id}|${track.entity}|${track.serial}|${track.originMs}`;
const target = (sample: Sample, serial: number): boolean => sample.cue?.kind === 'payroll' && sample.cue.serial === serial && sample.cue.mode === 0;
const blockPath = (info: TestInfo): string => path.join(info.project.outputDir, 'payroll-public-precondition-stop.json');

test.use({ viewport: { width: 640, height: 480 } });
test.afterEach(async ({ page }, info) => {
  let observation: Observation | undefined;
  try {
    if (page.isClosed()) return;
    const captured = await page.evaluate(async () => {
      const observation = window.__payrollAudioDevice;
      if (observation) observation.running = false;
      const inspected = observation ? await window.__virtualLifeBevy!.inspect!() : null;
      return { observation, diagnostic: window.__virtualLifeBevy?.diagnostics,
        closure: inspected ? { domain: inspected.domain, presentationJson: inspected.presentationJson } : null };
    });
    observation = captured.observation;
    if (!observation) return;
    const output = info.outputPath('public-payday-audio-device-final.json');
    await writeFile(output, JSON.stringify({ ...captured,
      sourceAfterSha256: sha(await readFile(observation.source.path)), errors: errorsByPage.get(page) ?? [],
      closureDomainExact: captured.closure?.domain === observation.source.domains.afterRoll,
      closureDomainSha256: captured.closure ? sha(captured.closure.domain) : null,
      limitation: 'Actual public workstar keys and chosen-die release reach unchanged mode0 payday from an existing command capture. No promotion/demotion/mastery, original GUI, physical waveform, manual clock or synthetic presentation coverage is claimed. Intermediate domain flags are recorder evidence; raw checkpoints remain attached. Missing visual steps are explicitly retained.',
    }));
    await info.attach('public-payday-audio-device-final.json', { path: output, contentType: 'application/json' });
    for (const [name, body] of [
      ['public-payday-source-envelope.json', observation.source.envelopeJson],
      ['public-payday-source-receipt.json', observation.source.receiptJson],
      ['expected-imported-domain.raw.json', observation.source.domains.imported],
      ['expected-after-workstar-domain.raw.json', observation.source.domains.afterWorkstar],
      ['expected-after-roll7-domain.raw.json', observation.source.domains.afterRoll],
      ['original-workstar-response.raw.json', observation.source.expectedResponseJson[0]],
      ['original-roll7-response.raw.json', observation.source.expectedResponseJson[1]],
    ]) await info.attach(name!, { body: body!, contentType: 'application/json' });
    const screenshot = info.outputPath('public-payday-audio-device-final.png');
    await page.screenshot({ path: screenshot });
    await info.attach('public-payday-audio-device-final.png', { path: screenshot, contentType: 'image/png' });
  } finally {
    // A hard route/device precondition failure blocks the second planned case
    // in this run, including if Playwright replaces the failed worker. Soft
    // product regressions still finish their evidence capture and allow both
    // planned BEFORE cases. The runner owns a fresh outputDir for each run.
    if (!observation?.executionComplete && info.status !== 'passed' && info.status !== 'skipped') {
      const reason = { test: info.title, status: info.status, stage: observation?.stage ?? 'before-observer',
        error: observation?.error ?? null, resumePreconditionFailed: observation?.resumePreconditionFailed ?? null,
        errors: info.errors.map(error => error.message), policy: 'Stop this run after its first hard precondition failure; do not automatically retry or replace the source.' };
      const failureArtifact = info.outputPath('public-payday-precondition-failure.json');
      await writeFile(failureArtifact, JSON.stringify(reason, null, 2));
      await info.attach('public-payday-precondition-failure.json', { path: failureArtifact, contentType: 'application/json' });
      try { await writeFile(blockPath(info), JSON.stringify(reason, null, 2), { flag: 'wx' }); }
      catch (error) { if ((error as NodeJS.ErrnoException).code !== 'EEXIST') throw error; }
    }
    // Cleanup occurs after raw evidence capture and is never the tested resume.
    if (!page.isClosed()) await page.evaluate(async () => {
      const contexts = Array.from((globalThis as unknown as Record<symbol, Set<AudioContext>>)[Symbol.for('virtual-life-bevy.audio-contexts')] ?? []);
      await Promise.all(contexts.filter(context => context.state === 'suspended').map(context => context.resume()));
    });
  }
});

async function prepareSource(): Promise<Source> {
  expect(nativeReferenceSha256, 'The independently executed native payroll fixture must be reviewed and frozen before any browser navigation').toMatch(/^[0-9a-f]{64}$/);
  const bundleBytes = await readFile(sourceBundlePath);
  expect(sha(bundleBytes)).toBe(sourceBundleSha256);
  const bundle = JSON.parse(bundleBytes.toString('utf8')) as {
    schema: number; envelopeJson: string; receiptJson: string;
    originals: { capture: { historicalPath: string; bytes: number; sha256: string; utf8: string };
      replay: { historicalPath: string; bytes: number; sha256: string; utf8: string } }[];
  };
  expect(bundle.schema).toBe(1); expect(bundle.originals).toHaveLength(2);
  const bytes = Buffer.from(bundle.envelopeJson, 'utf8'), envelopeJson = bytes.toString('utf8'), envelope = JSON.parse(envelopeJson);
  const receiptBytes = Buffer.from(bundle.receiptJson, 'utf8'), receipt = JSON.parse(receiptBytes.toString('utf8'));
  const originalBytes = (index: number, expectedSha256: string, expectedBytes: number): Buffer => {
    const pair = bundle.originals[index]!;
    for (const kind of ['capture', 'replay'] as const) {
      const original = pair[kind], raw = Buffer.from(original.utf8, 'utf8');
      expect(original.historicalPath).toBe(`output/audit33/career-approach/${kind}-${29 + index}.json`);
      expect(original.bytes).toBe(expectedBytes); expect(raw.length).toBe(expectedBytes);
      expect(original.sha256).toBe(expectedSha256); expect(sha(raw)).toBe(expectedSha256);
    }
    const capture = Buffer.from(pair.capture.utf8, 'utf8');
    expect(Buffer.from(pair.replay.utf8, 'utf8')).toEqual(capture);
    return capture;
  };
  const capture29Bytes = originalBytes(0, capture29Sha256, 26229), capture30Bytes = originalBytes(1, capture30Sha256, 31787);
  expect(sha(bytes)).toBe(sourceSha256); expect(sha(receiptBytes)).toBe(receiptSha256);
  expect(sha(capture29Bytes)).toBe(capture29Sha256); expect(sha(capture30Bytes)).toBe(capture30Sha256);
  const capture29 = JSON.parse(capture29Bytes.toString('utf8')), capture30 = JSON.parse(capture30Bytes.toString('utf8'));
  const domains = { imported: capture29.beforeSaveJson as string, afterWorkstar: capture29.afterSaveJson as string, afterRoll: capture30.afterSaveJson as string };
  expect(capture29.afterSaveJson).toBe(capture30.beforeSaveJson);
  for (const key of ['imported', 'afterWorkstar', 'afterRoll'] as const) expect(sha(domains[key])).toBe(domainHashes[key]);
  expect(envelope.payload).toBe(domains.imported);
  const initial = JSON.parse(domains.imported), afterCheat = JSON.parse(domains.afterWorkstar), afterRoll = JSON.parse(domains.afterRoll);
  expect(envelope).toMatchObject({ format: 'virtual-life-bevy-save', version: 1, checksum: domainHashes.imported,
    contentId: '714096cc73b463bffcfcae9a45f3166c5197068b3df432bc1bd8e8ecc3875e22' });
  expect(initial.contentHash).toBe(envelope.contentId);
  expect(Number.isFinite(Date.parse(envelope.savedAt))).toBe(true);
  expect(envelope.presentation).toBeUndefined(); expect(initial.presentation).toBeUndefined();
  expect(Buffer.byteLength(domains.imported)).toBe(4578);
  expect(receipt).toMatchObject({ schema: 'audit34-public-payday-source-v1', chainExact: true, presentationAdded: false, domainBytesChanged: false,
    source: { sha256: sourceSha256, payloadSha256: domainHashes.imported, payloadBytes: 4578, innerChecksum: initial.checksum } });
  expect(initial.state).toMatchObject({ revision: 16377, lastSeq: 16377, phase: 'playing', mapId: 'social', tileId: 142, turn: 34,
    pending: null, hostActivity: null, turnInProgress: false, rng: { state: 1479849789, draws: 5575 } });
  const cheatReverted = structuredClone(afterCheat.state);
  cheatReverted.revision = initial.state.revision; cheatReverted.lastSeq = initial.state.lastSeq;
  expect(cheatReverted).toEqual(initial.state);
  expect(JSON.parse(capture29.commandJson)).toEqual({ seq: 16378, type: 'cheat', code: 'workstar' });
  expect(JSON.parse(capture30.commandJson)).toEqual({ seq: 16379, type: 'rollDice', value: 7 });
  const originalPaydays = JSON.parse(capture30.responseJson).events.filter((event: Json) => event.type === 'payday');
  expect(originalPaydays).toHaveLength(1);
  expect(originalPaydays[0]).toMatchObject({ career: 4, landed: false, outcome: expectedOutcome });
  expect(afterRoll.state).toMatchObject({ lastSeq: 16379, revision: 16379, mapId: 'social', tileId: 116, turn: 34,
    phase: 'event', pending: { kind: 'choice', spirit: 2 }, hostActivity: { kind: 'spiritEncounter', spirit: 2 } });
  const wave = await readFile(`assets/game/objects/${waveSha256.slice(0, 2)}/${waveSha256}.wav`);
  expect(sha(wave)).toBe(waveSha256); expect(wave.length).toBe(97932);
  const nativeBytes = await readFile(nativeReferencePath);
  expect(sha(nativeBytes)).toBe(nativeReferenceSha256);
  const native = JSON.parse(nativeBytes.toString('utf8')) as { schema: number; cases: Json[] };
  expect(native.schema).toBe(1);
  const original = native.cases.find(value => value.case?.name === nativeCaseName);
  expect(original).toBeDefined(); expect(original!.case.expectedModes).toEqual([0]);
  expect(original!.frames).toHaveLength(92); expect(original!.finalClock).toBe(3140);
  const moneyCalls = (original!.calls as Json[]).filter(call => call.kind === 'COM' &&
    String(call.resource).replaceAll('\\', '/').toLowerCase().endsWith('/money.wav') && ['Stop', 'Play', 'Release'].includes(call.method));
  expect(moneyCalls.map(call => call.method)).toEqual(['Stop', 'Play', 'Stop', 'Release']);
  expect(moneyCalls.map(call => call.submittedFrames)).toEqual([0, 0, 92, 92]);
  expect(new Set(moneyCalls.map(call => call.buffer)).size).toBe(1);
  expect(new Set(moneyCalls.map(call => call.object)).size).toBe(1);
  // Preserve the historical setInputFiles path, without depending on ignored output.
  const materialize = async (filename: string, originalBytes: Buffer): Promise<void> => {
    await mkdir(path.dirname(filename), { recursive: true });
    try { await writeFile(filename, originalBytes, { flag: 'wx' }); }
    catch (error) { if ((error as NodeJS.ErrnoException).code !== 'EEXIST') throw error; }
    expect(await readFile(filename), 'Existing source evidence must match the bundled original bytes').toEqual(originalBytes);
  };
  await materialize(sourcePath, bytes);
  await materialize(receiptPath, receiptBytes);
  const eventsBytes = await readFile('assets/catalog/native-events.json');
  return { kind: 'public-payday-original-workstar-route', path: sourcePath, sha256: sourceSha256, bytes: bytes.length, envelopeJson,
    receiptPath, receiptSha256, receiptJson: receiptBytes.toString('utf8'), capture29Sha256, capture30Sha256,
    domains, domainHashes, commandJson: [capture29.commandJson, capture30.commandJson],
    expectedResponseJson: [capture29.responseJson, capture30.responseJson], nativeReferencePath, nativeReferenceSha256, nativeCaseName,
    nativeMode0AudioCalls: moneyCalls, nativeSubmissions: 92, nativeExplicitSleepMs: 3140, nativeEventsSha256: sha(eventsBytes), waveSha256 };
}

async function readRaw(page: Page): Promise<Capture> {
  return page.evaluate(async () => {
    const inspected = await window.__virtualLifeBevy!.inspect!();
    return { label: '', domain: inspected.domain, presentationJson: inspected.presentationJson };
  });
}
async function captureDomain(page: Page, label: string, expected: string): Promise<Capture> {
  const captured = await readRaw(page); captured.label = label;
  await page.evaluate(captured => { window.__payrollAudioDevice!.captures.push(captured); }, captured);
  expect(captured.domain, label + ' preserves the complete original captured domain bytes').toBe(expected);
  return captured;
}

async function observe(page: Page, source: Source, mode: Mode): Promise<void> {
  await page.evaluate(({ source, mode }) => {
    const targetId = 'payroll-sound';
    const expectedOutcome = { previousLevel: 1, level: 1, mastered: false, salary: 900, spouseSalary: 0, total: 900 };
    const contextIds = new Map<AudioContext, number>();
    window.__payrollDeviceClocks = () => Array.from((globalThis as unknown as Record<symbol, Set<AudioContext>>)[Symbol.for('virtual-life-bevy.audio-contexts')] ?? [])
      .map(context => {
        if (!contextIds.has(context)) contextIds.set(context, contextIds.size);
        return { identity: contextIds.get(context)!, state: context.state, timeMs: context.currentTime * 1000 };
      });
    const data: Observation = { schema: 'public-payday-audio-device-v1', source, mode, running: true, stage: 'before-real-workstar',
      error: null, resumePreconditionFailed: null, samples: [], stopJournal: [], inputs: [], captures: [], executionComplete: false };
    window.__payrollAudioDevice = data;
    const seenStops = new Set<string>();
    let priorDomainIndex = 0;
    const isExpectedPayday = (cue: Json): boolean => cue?.kind === 'payroll' && cue.data?.mode === 0 && cue.data?.career === 4 &&
      cue.data?.landed === false && Object.entries(expectedOutcome).every(([key, value]) => cue.data?.outcome?.[key] === value);
    const pendingPayday = (queue: Json[]): Json | undefined => queue.find(cue => cue.kind === 'payroll');
    const verifyPending = (queue: Json[], serial?: number): Json => {
      const target = pendingPayday(queue);
      if (queue[0]?.kind !== 'motion' || !target || !isExpectedPayday(target) ||
        (serial !== undefined && target.serial !== serial) || target.started || target.frame !== 0 || target.elapsed_ms !== 0 ||
        queue.filter(cue => cue.kind === 'payroll').length !== 1 || queue.some(cue => cue.kind === 'mastered')) {
        throw Error('Public payday preparation was missed or differs from the original fixed outcome');
      }
      return target;
    };
    void (async () => {
      try {
        while (data.running) {
          const requestedAt = performance.now(), requestedStage = data.stage;
          // inspect() returns the preceding PostUpdate sink snapshot. A short
          // load can start and end between successive completed inspections.
          const loadingAtRequest = window.__virtualLifeBevy!.diagnostics.loading;
          const inspected = await window.__virtualLifeBevy!.inspect!() as unknown as {
            domain: string; presentationJson: string; audio: Track[]; audioStops: Stop[];
          };
          const state = JSON.parse(inspected.domain).state, ui = JSON.parse(inspected.presentationJson);
          const queue: Json[] = ui.runtime.sequence?.cues ?? [];
          const cues: Cue[] = queue.map(cue => ({ kind: cue.kind, serial: cue.serial, frame: cue.frame, started: cue.started, elapsedMs: cue.elapsed_ms,
            mode: cue.data?.mode ?? null, career: cue.data?.career ?? null, landed: cue.data?.landed ?? null, outcome: cue.data?.outcome ?? null,
            stepMs: cue.data?.stepMs ?? null, stepKind: cue.data?.steps?.[cue.frame]?.kind ?? null,
            stepDelayMs: cue.data?.steps?.[cue.frame]?.delayMs ?? null, animationFrame: cue.data?.steps?.[cue.frame]?.frame ?? null,
            stepsLength: cue.data?.steps?.length ?? null,
            motion: cue.motion ? { cursor: cue.motion.cursor, frames: cue.motion.frames?.length ?? 0, started: cue.motion.started } : null,
            audio: cue.audio ?? null }));
          const diagnostic = window.__virtualLifeBevy!.diagnostics;
          const domainKeys = ['imported', 'afterWorkstar', 'afterRoll'] as const;
          const domainIndex = domainKeys.findIndex(key => inspected.domain === source.domains[key]);
          if (domainIndex < priorDomainIndex || domainIndex < 0) {
            data.captures.push({ label: 'unexpected-public-domain', domain: inspected.domain, presentationJson: inspected.presentationJson });
            throw Error('Public domain differs from or regresses across the original three raw checkpoints');
          }
          priorDomainIndex = domainIndex;
          const completedAt = performance.now();
          for (const stop of inspected.audioStops) {
            const key = JSON.stringify(stop);
            if (!seenStops.has(key)) { seenStops.add(key); data.stopJournal.push({ firstObservedAt: completedAt, stop }); }
          }
          const sample: Sample = { requestedAt, completedAt, requestedStage, completedStage: data.stage, loadingAtRequest,
            appTimeMs: ui.time_ms, frameNumber: ui.runtime.frame_number, loading: diagnostic.loading, screen: diagnostic.screen,
            revision: state.revision, lastSeq: state.lastSeq, turn: state.turn, mapId: state.mapId, tileId: state.tileId, phase: state.phase,
            hostActivity: state.hostActivity?.kind ?? null, pendingKind: state.pending?.kind ?? null,
            domainStage: domainKeys[domainIndex]!, domainExact: true, cue: cues[0] ?? null, queuedCues: cues,
            audio: inspected.audio, contexts: window.__payrollDeviceClocks!() };
          data.samples.push(sample);
          if (!data.captures.length) data.captures.push({ label: 'first-observed-imported-domain', domain: inspected.domain, presentationJson: inspected.presentationJson });
          const roll = data.inputs.find(input => input.label === 'roll7');
          // Actual pointer release is complete and the genuine response has
          // queued six tiles of motion before payday. No further gesture occurs.
          if (!data.suspended && roll?.releasedAt !== undefined && sample.domainStage === 'afterRoll') {
            const upcoming = verifyPending(queue);
            if (sample.audio.some(track => track.id === targetId)) throw Error('Payday audio started before verified real-device suspension');
            const contexts = Array.from((globalThis as unknown as Record<symbol, Set<AudioContext>>)[Symbol.for('virtual-life-bevy.audio-contexts')] ?? []);
            if (!contexts.length || contexts.some(context => context.state !== 'running')) throw Error('The visible die gesture did not leave the existing real device running');
            data.targetSerial = upcoming.serial; data.targetSteps = upcoming.data.steps;
            data.captures.push({ label: 'public-motion-before-suspension', domain: inspected.domain, presentationJson: inspected.presentationJson });
            const requestedAt = performance.now(); await Promise.all(contexts.map(context => context.suspend()));
            const completedAt = performance.now(), suspendedContexts = window.__payrollDeviceClocks!();
            if (suspendedContexts.some(context => context.state !== 'suspended')) throw Error('Real AudioContext suspension did not complete');
            const verified = await window.__virtualLifeBevy!.inspect!() as unknown as { domain: string; presentationJson: string; audio: Track[] };
            const verifiedQueue: Json[] = JSON.parse(verified.presentationJson).runtime.sequence?.cues ?? [];
            verifyPending(verifiedQueue, upcoming.serial);
            if (verified.domain !== source.domains.afterRoll || verified.audio.some(track => track.id === targetId)) throw Error('Payday/domain changed before suspension verification');
            data.suspended = { requestedAt, completedAt, contexts: suspendedContexts, sourceSample: sample };
            data.captures.push({ label: 'public-motion-suspension-verified', domain: verified.domain, presentationJson: verified.presentationJson });
            data.stage = 'suspended-through-public-motion';
          }
          if (sample.cue?.kind === 'payroll') {
            if (!data.suspended || sample.cue.serial !== data.targetSerial || !isExpectedPayday(queue[0]!)) throw Error('Unexpected payroll identity or unverified device preparation');
            if (!data.captures.some(capture => capture.label === 'first-public-payday')) {
              data.captures.push({ label: 'first-public-payday', domain: inspected.domain, presentationJson: inspected.presentationJson });
            }
            if (mode === 'early-resume' && !data.resumed) {
              const sink = !sample.loading && sample.audio.find(track => track.id === targetId && track.serial === data.targetSerial &&
                track.positionMs !== null && track.paused === false);
              if (sink) {
                if (sample.cue.frame > 9 || sink.positionMs !== 0) {
                  data.resumePreconditionFailed = `First ready numeric sink is too late/nonzero: step=${sample.cue.frame}, position=${sink.positionMs}`;
                  throw Error(data.resumePreconditionFailed);
                }
                const contexts = Array.from((globalThis as unknown as Record<symbol, Set<AudioContext>>)[Symbol.for('virtual-life-bevy.audio-contexts')] ?? []);
                if (!contexts.length || contexts.some(context => context.state !== 'suspended')) throw Error('Actual resume baseline is not the suspended real device');
                const requestedAt = performance.now(); await Promise.all(contexts.map(context => context.resume()));
                data.resumed = { requestedAt, completedAt: performance.now(), contexts: window.__payrollDeviceClocks!(), sourceSample: sample };
                data.stage = 'resumed-during-public-payday';
              }
            }
          }
          await new Promise(requestAnimationFrame);
        }
      } catch (error) {
        data.error = error instanceof Error ? error.message : String(error); data.running = false;
      }
    })();
  }, { source, mode });
}

async function actualWorkstar(page: Page): Promise<void> {
  await page.locator('#game-canvas').focus(); await ready(page);
  await page.evaluate(() => {
    const data = window.__payrollAudioDevice!; data.stage = 'real-workstar-keys';
    data.inputs.push({ label: 'workstar', action: 'eight real letter keydowns and keyups', requestedAt: performance.now(), keys: [], latestSample: data.samples.at(-1) ?? null });
  });
  for (const key of 'workstar') {
    await page.keyboard.down(key);
    await page.evaluate(key => { window.__payrollAudioDevice!.inputs.at(-1)!.keys!.push({ key, downAt: performance.now(), upAt: -1 }); }, key);
    await ready(page); await page.keyboard.up(key);
    await page.evaluate(() => { window.__payrollAudioDevice!.inputs.at(-1)!.keys!.at(-1)!.upAt = performance.now(); });
    await ready(page);
  }
  await page.evaluate(() => { const data = window.__payrollAudioDevice!; data.inputs.at(-1)!.completedAt = performance.now(); data.stage = 'after-real-workstar'; });
}

async function actualRoll7(page: Page): Promise<void> {
  await ready(page);
  const state = await diagnostic(page), choice = state.controls.find(control => control.id === 'dice-6' && control.label === '选择 7 点' && control.enabled);
  expect(choice).toBeDefined();
  const canvas = await page.locator('#game-canvas').boundingBox(); expect(canvas).not.toBeNull();
  const targetPoint=await screenPoint(page,choice!);
  await page.mouse.move(targetPoint.x,targetPoint.y);
  await ready(page);
  await page.evaluate(() => {
    const data = window.__payrollAudioDevice!; data.stage = 'real-die-seven-release';
    data.inputs.push({ label: 'roll7', action: 'visible enabled dice-6 press and release', requestedAt: performance.now(), latestSample: data.samples.at(-1) ?? null });
  });
  await page.mouse.down();
  await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
  await page.mouse.up();
  await page.evaluate(() => {
    const input = window.__payrollAudioDevice!.inputs.at(-1)!;
    input.releasedAt = performance.now(); input.completedAt = input.releasedAt;
  });
}

function assertFrozen(data: Observation, until: number): Sample[] {
  const mark = data.suspended!;
  const samples = data.samples.filter(sample => sample.requestedAt >= mark.completedAt && sample.completedAt <= until);
  expect(samples.length, 'The actual controlled-device interval has more than one directly observed sample').toBeGreaterThan(1);
  expect(mark.contexts.length).toBeGreaterThan(0);
  expect(samples.every(sample => sample.contexts.length === mark.contexts.length && sample.contexts.every(context => {
    const baseline = mark.contexts.find(value => value.identity === context.identity);
    return baseline && context.state === 'suspended' && context.timeMs === baseline.timeMs;
  })), 'The same real AudioContexts stay suspended with exactly zero device-time drift').toBe(true);
  return samples;
}
async function resumeAfterExit(page: Page): Promise<void> {
  await page.evaluate(async () => {
    const data = window.__payrollAudioDevice!;
    const contexts = Array.from((globalThis as unknown as Record<symbol, Set<AudioContext>>)[Symbol.for('virtual-life-bevy.audio-contexts')] ?? []);
    if (!contexts.length || contexts.some(context => context.state !== 'suspended')) throw Error('Finite exit did not retain the suspended real device');
    const requestedAt = performance.now(); await Promise.all(contexts.map(context => context.resume()));
    data.resumed = { requestedAt, completedAt: performance.now(), contexts: window.__payrollDeviceClocks!() };
    data.stage = 'resumed-after-public-payday-exit';
  });
}

for (const mode of ['frozen-exit', 'early-resume'] as const) test(`public payday ${mode === 'frozen-exit' ? 'retains one frozen money buffer until its finite exit' : 'finishes its original money buffer after early device resume without replay'}`, async ({ page }, info) => {
  test.setTimeout(360_000);
  let priorFailure: string | null = null;
  try { priorFailure = await readFile(blockPath(info), 'utf8'); }
  catch (error) { if ((error as NodeJS.ErrnoException).code !== 'ENOENT') throw error; }
  test.skip(priorFailure !== null, 'A previous hard public-route/device precondition failed in this run; inspect payroll-public-precondition-stop.json before a separately approved execution.');
  const source = await prepareSource();
  const errors = await open(page); errorsByPage.set(page, errors);
  page.on('console', message => { if (message.type() === 'error') errors.push(message.text()); });
  await expect(page.locator('#game-canvas')).toHaveAttribute('data-renderer', 'webgpu');
  await control(page, '继续游戏'); await control(page, '选择槽位 1');
  const choosing = page.waitForEvent('filechooser'); await control(page, '导入 .n2');
  await (await choosing).setFiles(sourcePath);
  await expect.poll(async () => (await diagnostic(page)).screen).toBe('Game'); await ready(page);
  const imported = await readRaw(page);
  expect(imported.domain).toBe(source.domains.imported);
  expect((await diagnostic(page)).snapshot).toMatchObject({ lastSeq: 16377, revision: 16377, phase: 'playing', mapId: 'social', tileId: 142,
    canChooseDie: false, cheatMode: null, life: { stage: 6, profession: 4, professionLevel: 1 } });
  expect((JSON.parse(imported.presentationJson).runtime.sequence?.cues ?? []).length).toBe(0);
  await observe(page, source, mode);
  await expect.poll(() => page.evaluate(() => window.__payrollAudioDevice!.error ?? (window.__payrollAudioDevice!.samples.length ? 'ready' : 'waiting'))).toBe('ready');
  await captureDomain(page, 'imported-public-source-exact', source.domains.imported);
  await actualWorkstar(page);
  await captureDomain(page, 'after-real-workstar-exact', source.domains.afterWorkstar);
  expect((await diagnostic(page)).snapshot).toMatchObject({ lastSeq: 16378, revision: 16378, canChooseDie: true, cheatMode: 0 });
  expect((await diagnostic(page)).controls.filter(control => /^dice-[0-7]$/.test(control.id) && control.enabled).map(control => control.label))
    .toEqual(Array.from({ length: 8 }, (_, index) => `选择 ${index + 1} 点`));
  await actualRoll7(page);
  await expect.poll(() => page.evaluate(() => {
    const data = window.__payrollAudioDevice!;
    return data.error ?? (data.suspended ? 'suspended' : 'waiting');
  }), { timeout: 30_000, intervals: [20, 40, 80], message: 'Real device suspension is verified during the actual six-tile public motion before payday' }).toBe('suspended');
  await captureDomain(page, 'after-real-roll7-exact', source.domains.afterRoll);
  await expect.poll(() => page.evaluate(() => {
    const data = window.__payrollAudioDevice!;
    return data.error ?? (data.samples.some(sample => sample.cue?.kind === 'payroll') ? 'payday' : 'waiting');
  }), { timeout: 150_000, intervals: [20, 40, 80], message: 'Complete all 144 public motion frames before payday' }).toBe('payday');
  const first = await page.evaluate(() => window.__payrollAudioDevice!.samples.find(sample => sample.cue?.kind === 'payroll')!);
  const serial = first.cue!.serial;
  expect(first.cue).toMatchObject({ kind: 'payroll', mode: 0, career: 4, landed: false, outcome: expectedOutcome, stepsLength: 93 });
  const screenshot = info.outputPath(`public-payday-${mode}-observed.png`);
  await page.screenshot({ path: screenshot });
  await info.attach(`public-payday-${mode}-observed.png`, { path: screenshot, contentType: 'image/png' });
  await soft.poll(() => page.evaluate(serial => {
    const data = window.__payrollAudioDevice!;
    if (data.error) return data.error;
    const index = data.samples.findIndex(sample => sample.cue?.kind === 'payroll' && sample.cue.serial === serial);
    return index >= 0 && data.samples.slice(index + 1).some(sample => !sample.loading &&
      (sample.cue?.kind !== 'payroll' || sample.cue.serial !== serial)) ? 'ended' : 'waiting';
  }, serial), { timeout: 100_000, intervals: [20, 40, 80], message: 'The finite public payroll visual sequence completes independently of the device clock' }).toBe('ended');
  const ended = await page.evaluate(serial => {
    const samples = window.__payrollAudioDevice!.samples;
    const index = samples.findIndex(sample => sample.cue?.kind === 'payroll' && sample.cue.serial === serial);
    return samples.slice(index + 1).find(sample => !sample.loading &&
      (sample.cue?.kind !== 'payroll' || sample.cue.serial !== serial)) ?? null;
  }, serial);
  if (!ended) {
    const stalled = await page.evaluate(() => window.__payrollAudioDevice!);
    expect(stalled.error).toBeNull(); expect(errors).toEqual([]);
    expect(stalled.samples.some(sample => sample.audio.some(track => track.id === targetId && track.serial === serial &&
      track.positionMs !== null && track.paused === false)), 'A stalled visual case still needs an actually observed ready numeric sink').toBe(true);
    if (mode === 'early-resume') expect(stalled.resumed, 'The early-resume precondition must have occurred even if visuals stall').toBeDefined();
    if (!stalled.resumed) assertFrozen(stalled, stalled.samples.at(-1)!.completedAt);
    await page.evaluate(result => {
      const data = window.__payrollAudioDevice!; data.result = result; data.executionComplete = true;
    }, { classification: 'public-payroll-did-not-reach-finite-exit', first, serial });
    return;
  }
  if (mode === 'frozen-exit') {
    const frozen = await page.evaluate(() => window.__payrollAudioDevice!);
    expect(frozen.error).toBeNull(); assertFrozen(frozen, ended.completedAt);
    await resumeAfterExit(page);
  } else {
    const resumed = await page.evaluate(() => window.__payrollAudioDevice!);
    expect(resumed.error).toBeNull(); expect(resumed.resumePreconditionFailed).toBeNull();
    expect(resumed.resumed, 'An actual numeric sink was observed early enough for this same payday').toBeDefined();
    assertFrozen(resumed, resumed.resumed!.requestedAt);
  }
  await expect.poll(() => page.evaluate(endedAt => {
    const data = window.__payrollAudioDevice!, last = data.samples.at(-1), mark = data.resumed;
    if (data.error) return data.error;
    return !!last && !!mark && last.requestedAt >= mark.completedAt && last.appTimeMs >= endedAt + 300 &&
      last.contexts.length === mark.contexts.length && last.contexts.every(context => {
        const before = mark.contexts.find(value => value.identity === context.identity);
        return before && context.state === 'running' && context.timeMs - before.timeMs >= 300;
      }) ? 'advanced' : 'waiting';
  }, ended.appTimeMs), { timeout: 15_000, intervals: [20, 40, 80] }).toBe('advanced');
  const closure = await captureDomain(page, 'after-payday-and-real-device-resume-exact', source.domains.afterRoll);
  const final = await page.evaluate(() => window.__payrollAudioDevice!);
  expect(final.error).toBeNull(); expect(errors).toEqual([]); expect((await diagnostic(page)).error).toBeNull();
  expect(final.inputs.map(input => input.label)).toEqual(['workstar', 'roll7']);
  expect(final.inputs[0]!.keys!.map(value => value.key).join('')).toBe('workstar');
  expect(final.samples.every(sample => sample.domainExact)).toBe(true);
  expect(final.samples.filter(sample => sample.requestedAt >= final.suspended!.completedAt).every(sample => sample.domainStage === 'afterRoll')).toBe(true);
  expect(final.resumed!.contexts.map(context => context.identity)).toEqual(final.suspended!.contexts.map(context => context.identity));
  expect(sha(await readFile(sourcePath))).toBe(sourceSha256);
  const frames = final.samples.filter(sample => target(sample, serial));
  const steps = final.targetSteps!;
  expect(steps).toHaveLength(93);
  expect(steps.slice(0, 9).map(step => step.kind)).toEqual(Array(9).fill('open'));
  expect(steps[9]).toEqual({ kind: 'panel', delayMs: 500 });
  expect(steps.slice(10, 24).map(step => [step.kind, step.frame, step.delayMs])).toEqual(Array.from({ length: 14 }, (_, index) => ['counter', index, 25]));
  expect(steps[24]).toEqual({ kind: 'panel', delayMs: 500 });
  expect(steps.slice(25).map(step => [step.kind, step.frame, step.delayMs])).toEqual(Array.from({ length: 68 }, (_, index) => ['animation', index, 25]));
  expect(steps.reduce((sum, step) => sum + step.delayMs, 0)).toBe(3140);
  soft(ended.appTimeMs - (first.appTimeMs - first.cue!.elapsedMs), 'Finite visual exit cannot precede the original explicit-delay total').toBeGreaterThanOrEqual(3140);
  soft(frames.every((sample, index) => sample.cue!.frame >= 0 && sample.cue!.frame < steps.length &&
    sample.cue!.stepKind === steps[sample.cue!.frame]!.kind && sample.cue!.stepDelayMs === steps[sample.cue!.frame]!.delayMs &&
    (index === 0 || sample.cue!.frame >= frames[index - 1]!.cue!.frame)), 'The observed finite visual steps retain their original ordering and delays').toBe(true);
  const relevant = (track: Track | Stop): boolean => track.id === targetId;
  const tracks = final.samples.flatMap(sample => sample.audio.filter(relevant));
  const endpoints = final.stopJournal.filter(({ stop }) => relevant(stop));
  const live = tracks.find(track => track.positionMs !== null);
  expect(live, 'A real target sink is directly observed alive; empty samples cannot prove device fidelity').toBeDefined();
  const key = identity(live!);
  const identities = [...new Set([...tracks.map(identity), ...endpoints.map(({ stop }) => identity(stop))])];
  soft(live).toMatchObject({ id: targetId, resource, serial, originMs: 0, durationMs: decoderDurationMs });
  soft(identities, 'One original money buffer identity spans this public payday').toEqual([key]);
  soft(tracks.length).toBeGreaterThan(0);
  soft(tracks.every(track => track.preserveCursor === true)).toBe(true);
  soft(endpoints.filter(({ stop }) => stop.reason === 'resynchronized')).toHaveLength(0);
  soft(endpoints).toHaveLength(1);
  const terminal = endpoints.find(({ stop }) => identity(stop) === key);
  soft(terminal?.stop.reason).toBe('scene-removed');
  let pausedFrozenSamples: Json[] = [];
  let stableReadyCount: number | null = null;
  if (mode === 'frozen-exit') {
    const numeric = final.samples.flatMap((sample, index) => sample.requestedAt >= final.suspended!.completedAt && sample.completedAt <= ended.completedAt
      ? sample.audio.filter(track => relevant(track) && track.positionMs !== null).map(track => ({ sample, track, index })) : []);
    soft(numeric.length).toBeGreaterThan(1);
    soft(numeric.every(({ track }) => track.positionMs === 0)).toBe(true);
    const stableReady = numeric.filter(({ sample, track }) => !sample.loadingAtRequest && !sample.loading && track.paused === false);
    stableReadyCount = stableReady.length;
    soft(stableReady.length).toBeGreaterThan(1);
    soft(stableReady.length > 1 ? stableReady.at(-1)!.sample.appTimeMs - stableReady[0]!.sample.appTimeMs : 0,
      'Actual unpaused ready sink observations span longer than the original money PCM').toBeGreaterThan(decoderDurationMs);
    pausedFrozenSamples = numeric.filter(({ track }) => track.paused === true).map(({ sample, track, index }) => {
      const previous = final.samples[index - 1];
      const sameLoadingFrame = !!previous && previous.loading && previous.appTimeMs === sample.appTimeMs &&
        previous.frameNumber === sample.frameNumber && previous.cue?.frame === sample.cue?.frame &&
        previous.audio.some(value => identity(value) === identity(track) && value.paused === true && value.positionMs === 0);
      const loadingBoundary = !sample.loading && (sample.loadingAtRequest || sameLoadingFrame);
      return { index, appTimeMs: sample.appTimeMs, frameNumber: sample.frameNumber, cueFrame: sample.cue?.frame,
        loadingAtRequest: sample.loadingAtRequest, loading: sample.loading, loadingBoundary, positionMs: track.positionMs, identity: identity(track) };
    });
    soft(pausedFrozenSamples.every(sample => sample.loading || sample.loadingBoundary), 'Only loading or a documented exact loading boundary can explain a paused ready snapshot').toBe(true);
    soft(ended.appTimeMs - first.appTimeMs).toBeGreaterThan(decoderDurationMs);
    soft(terminal?.stop).toMatchObject({ empty: false, paused: false, positionMs: 0 });
    soft(terminal?.stop.appTimeMs ?? -1).toBeGreaterThanOrEqual(frames.at(-1)!.appTimeMs);
    soft(terminal?.stop.appTimeMs ?? Infinity).toBeLessThanOrEqual(ended.appTimeMs);
  } else {
    const mark = final.resumed!;
    const resumedSink = mark.sourceSample!.audio.find(track => relevant(track) && track.positionMs !== null)!;
    expect(mark.sourceSample!.cue!.frame).toBeLessThanOrEqual(9);
    expect(mark.sourceSample!.loading).toBe(false); expect(resumedSink.paused).toBe(false);
    expect(identity(resumedSink)).toBe(key); expect(resumedSink.positionMs).toBe(0);
    soft(terminal?.stop.empty).toBe(true);
    soft(terminal?.stop.positionMs ?? 0).toBeGreaterThan(0);
    soft(terminal?.stop.positionMs ?? Infinity).toBeLessThanOrEqual(decoderDurationMs + 20);
    soft(terminal?.stop.appTimeMs ?? Infinity).toBeLessThan(ended.appTimeMs);
    soft(frames.some(sample => sample.requestedAt >= mark.completedAt && !!terminal && sample.appTimeMs >= terminal.stop.appTimeMs &&
      !sample.audio.some(relevant)), 'The original money buffer genuinely finishes while public payroll remains visible').toBe(true);
    soft(final.samples.filter(sample => !!terminal && sample.appTimeMs > terminal.stop.appTimeMs).some(sample => sample.audio.some(relevant)),
      'Natural completion does not recreate the money buffer').toBe(false);
  }
  soft(final.samples.filter(sample => sample.requestedAt >= ended.completedAt).some(sample => sample.audio.some(relevant)),
    'The money buffer remains absent after finite exit and actual device resume').toBe(false);
  const observedSteps = [...new Set(frames.map(sample => sample.cue!.frame))].sort((left, right) => left - right);
  await page.evaluate(result => {
    const data = window.__payrollAudioDevice!; data.result = result; data.executionComplete = true; data.stage = 'complete';
  }, { classification: mode === 'frozen-exit' ? 'public-payday-finite-exit-with-frozen-device' : 'public-payday-original-pcm-completion-before-visual-exit',
    first, serial, primary: live, originalIdentity: key, identities, endpoints, firstAfterPayday: ended,
    expectedLogicalSteps: 93, nativeVisualSubmissions: source.nativeSubmissions, nativeExplicitSleepMs: source.nativeExplicitSleepMs,
    observedSteps, unsampledSteps: Array.from({ length: 93 }, (_, step) => step).filter(step => !observedSteps.includes(step)),
    decoderDurationMs, exactOriginalDurationMs, stableReadyCount, pausedFrozenSamples,
    afterDomainSha256: sha(closure.domain), domainBytesExact: closure.domain === source.domains.afterRoll,
    boundaryLimit: 'The first absent inspection is an upper bound. Logical payroll steps, original submits and browser samples are distinct; no fixed FPS, every-step capture or physical waveform is claimed.' });
});
