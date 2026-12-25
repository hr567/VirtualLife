// Controlled visible clock steps, real Escape input and actual Bevy audio sinks.
// This verifies call/player identity and logical PCM lifetime, not a real-time
// audible waveform while the manual clock pauses between observations.
import { expect, test, type Page, type TestInfo } from '@playwright/test';
import { createHash } from 'node:crypto';
import { readFileSync } from '../support/resources';
import { diagnostic, freeze, importScenario, open, ready, scenario } from './helpers';

test.use({ viewport: { width: 640, height: 480 } });
const sha256 = (value: Uint8Array | string): string => createHash('sha256').update(value).digest('hex');
const canonical = (value: any): string => JSON.stringify(value, (_key, item) =>
  item && !Array.isArray(item) && typeof item === 'object'
    ? Object.fromEntries(Object.keys(item).sort().map(key => [key, item[key]])) : item);
const resource = 'install/public/bonus/bonus.wav';
const waveHash = '43dcbdcb99d80b5a75acdd9edbf3227831899de5a50b83249ba2ffb56ba5105e';
const nativePath = 'tests/fixtures/original-bonus-audio.json';
const nativeHash = '7c6fcf4cb697dec89ac9ee7ec6243b1dd2b9f5ca3ffbbf76d3c0a411acd872ee';
const sources = {
  ordinary: { scenario: 'recorded-battle-ordinary-reward', raw: 'tests/fixtures/public-captures/battle-ordinary-reward.state.json',
    payloadHash: '4f982b806703b29ee2dabc07317c305646bfba98bb7825c1da9eaae4496215b3',
    scenarioHash: 'cc0bc0f75520787655e1c8f34700930090efb1cda0c28c674d41dd353adf7037',
    clock: 90738, field: 'bonus', skip: 'pendingSkip', cue: 'battle-bonus-count' },
  tracking: { scenario: 'recorded-minigame-tracking-reward', raw: 'tests/fixtures/public-captures/minigame-tracking-reward.state.json',
    payloadHash: '6002d44bd0450807fb148f412b6cccc34d7512898693bc1fc8f5a32e9a1f632d',
    scenarioHash: '84ba9b60238ef36a866adcb2bec0b5f89c1bd2e12b8d1affa8a51463243e089f',
    clock: 108488, field: 'reward', skip: 'rewardSkip', cue: 'bonus-counter' },
} as const;
type Kind = keyof typeof sources;
interface Rng { state: number; draws: number }
interface Bonus {
  value: number; remainingDelta: number; valueLastTick: number; valuePhase: number;
  increment: number; incrementLastTick: number; incrementPhase: number; stepInterval: number;
  digitCount: number; valueUnits: number | null; incrementUnits: number | null; visible: boolean; finished: boolean;
}
interface Track {
  id: string; entity: string; serial: number; resource: string; paused: boolean | null; positionMs: number | null;
  originMs: number; durationMs: number; expectedPositionMs: number | null; preserveCursor: boolean | null;
}
interface AudioStop extends Omit<Track, 'expectedPositionMs' | 'preserveCursor'> { empty: boolean | null; reason: string; appTimeMs: number }
interface QueueSound { id: string; resource_id: string; restart_serial: number; position_ms: number | null; paused: boolean; looped: boolean }
interface Inspection {
  state: Record<string, any>; presentation: any; audio: Track[]; audioStops: AudioStop[];
}
interface PulseResult { active: boolean; pulse: boolean; units: number[] }

function newBonus(value: number, delta: number): Bonus {
  let maximum = Math.max(value, delta, (value + delta) | 0), digits = 0;
  do { maximum = Math.trunc(maximum / 10); digits++; } while (maximum !== 0 && digits < 10);
  return { value, remainingDelta: delta, valueLastTick: 0, valuePhase: 0, increment: delta, incrementLastTick: 0,
    incrementPhase: 0, stepInterval: 10, digitCount: digits, valueUnits: null, incrementUnits: null, visible: false, finished: false };
}

// Independent scalar translation checked against every recorded original x86
// numeric field, RNG result and actual DirectSound wrapper submission below.
function bonusTick(bonus: Bonus, now: number, rng: Rng, skip: boolean): PulseResult {
  let pulse = false;
  const next = (): number => {
    rng.state = (Math.imul(rng.state, 214013) + 2531011) >>> 0; rng.draws++;
    return ((rng.state >>> 16) & 0x7fff) % 10;
  };
  const age = (before: number): number => (now - before) >>> 0;
  if (bonus.finished) return { active: false, pulse, units: [] };
  switch (bonus.valuePhase) {
    case 0: bonus.valueLastTick = now; bonus.valuePhase = 1; return { active: true, pulse, units: [] };
    case 1: if (age(bonus.valueLastTick) > 1600) { bonus.valueLastTick = now; bonus.valuePhase = 2; } break;
    case 2:
      if (bonus.remainingDelta !== 0 && !skip) {
        if (age(bonus.valueLastTick) > bonus.stepInterval) {
          bonus.valueLastTick = now;
          const step = Math.max(-10, Math.min(10, bonus.remainingDelta));
          bonus.value = (bonus.value + step) | 0; bonus.remainingDelta = (bonus.remainingDelta - step) | 0;
          if (step < 0) bonus.value = Math.max(0, bonus.value);
        }
      } else {
        if (bonus.remainingDelta !== 0) {
          bonus.increment = 0; const delta = bonus.remainingDelta;
          if (delta > 0) bonus.value = (bonus.value + delta) | 0;
          else if (bonus.value > 0) bonus.value = Math.max(0, (bonus.value + delta) | 0);
          bonus.remainingDelta = delta > 0 ? -1 : 1;
        }
        bonus.valueLastTick = now; bonus.valuePhase = 3;
      }
      break;
    case 3: if (age(bonus.valueLastTick) > 1500) { bonus.finished = true; return { active: false, pulse, units: [] }; } break;
    default: throw new Error('Unexpected original value phase');
  }
  switch (bonus.incrementPhase) {
    case 0: bonus.incrementLastTick = now; bonus.incrementPhase = 1; return { active: true, pulse, units: [] };
    case 1: if (age(bonus.incrementLastTick) > 1400) { bonus.incrementLastTick = now; bonus.incrementPhase = 2; } break;
    case 2:
      if (bonus.increment === 0) { bonus.incrementLastTick = now; bonus.incrementPhase = 3; }
      else if (age(bonus.incrementLastTick) > bonus.stepInterval) {
        bonus.incrementLastTick = now; bonus.increment -= Math.max(-10, Math.min(10, bonus.increment)); pulse = true;
      }
      break;
    case 3: break;
    default: throw new Error('Unexpected original increment phase');
  }
  bonus.visible = true;
  bonus.valueUnits = bonus.valuePhase === 2 ? next() : null;
  bonus.incrementUnits = bonus.incrementPhase === 2 ? next() : null;
  return { active: true, pulse, units: [bonus.valueUnits, bonus.incrementUnits].filter((value): value is number => value !== null) };
}

function nativeEvidence(): { matchedFrames: number; pulses: number; durationCeilMs: number; durationFloorMs: number; evidence: unknown } {
  const bytes = readFileSync(nativePath); expect(sha256(bytes)).toBe(nativeHash);
  const native = JSON.parse(bytes.toString('utf8'));
  expect(native.sourceSha256).toBe('e725c9c7dd9de766cd1bf66dba18260858e447980c65efbd292a9cd3687ef4c0');
  expect(native.matchedBaselineFrames).toBe(1529); expect(native.controlledFrames).toBe(34);
  expect(native.resource).toMatchObject({ path: resource, sha256: waveHash });
  let matchedFrames = 0, pulses = 0;
  for (const sample of [...native.cases, ...native.controlledCases]) {
    const bonus = newBonus(sample.before, sample.delta), rng = { state: 42, draws: 0 };
    for (const frame of sample.frames) {
      const result = bonusTick(bonus, frame.time, rng, sample.skipAt !== null && frame.time >= sample.skipAt);
      expect(result.active).toBe(frame.active);
      expect([bonus.value, bonus.remainingDelta, bonus.valueLastTick, bonus.valuePhase, bonus.increment,
        bonus.incrementLastTick, bonus.incrementPhase, bonus.stepInterval, bonus.digitCount]).toEqual(frame.fields);
      expect(result.units).toEqual(frame.units); expect(rng).toEqual({ state: frame.rngState, draws: frame.rngDraws });
      expect(result.pulse).toBe(frame.calls.length > 0);
      if (result.pulse) {
        const calls = frame.calls.filter((call: any) => call.kind === 'com');
        expect(calls.map((call: any) => [call.method, call.args])).toEqual([
          ['SetCurrentPosition', [0]], ['Stop', []], ['Play', [0, 0, 0]],
        ]);
        pulses++;
      }
      matchedFrames++;
    }
  }
  expect(matchedFrames).toBe(1563); expect(pulses).toBe(182);
  const manifest = JSON.parse(readFileSync('assets/manifest.json', 'utf8'));
  expect(manifest.resources[resource].sha256).toBe(waveHash);
  const wave = readFileSync(manifest.objects.find((entry: any) => entry.sha256 === waveHash).path);
  expect(sha256(wave)).toBe(waveHash); expect(wave.toString('ascii', 0, 4)).toBe('RIFF');
  let byteRate = 0, dataLength = 0;
  for (let at = 12; at + 8 <= wave.length;) {
    const length = wave.readUInt32LE(at + 4), name = wave.toString('ascii', at, at + 4);
    if (name === 'fmt ') { expect(wave.readUInt16LE(at + 8)).toBe(1); byteRate = wave.readUInt32LE(at + 16); }
    if (name === 'data') dataLength = length;
    at += 8 + length + (length & 1);
  }
  expect([byteRate, dataLength]).toEqual([44100, 11074]);
  const durationCeilMs = Math.ceil(dataLength * 1000 / byteRate), durationFloorMs = Math.floor(dataLength * 1000 / byteRate);
  expect(durationCeilMs).toBe(252); expect(durationFloorMs).toBe(251);
  return { matchedFrames, pulses, durationCeilMs, durationFloorMs, evidence: { nativePath, nativeHash, resource, waveHash,
    matchedBaselineFrames: 1529, controlledFrames: 34, totalPulses: pulses, baselinePulses: 174,
    originalComOrder: ['SetCurrentPosition(0)', 'Stop', 'Play(0)'], byteRate, dataLength,
    limits: 'Original x86 wrapper/COM requests; historical mixer waveform is not measured.' } };
}

function sourceEvidence(kind: Kind): { state: Record<string, any>; evidence: unknown } {
  const source = sources[kind], bytes = readFileSync(scenario(source.scenario));
  expect(sha256(bytes)).toBe(source.scenarioHash);
  const envelope = JSON.parse(bytes.toString('utf8')), raw = readFileSync(source.raw);
  expect(sha256(raw)).toBe(source.payloadHash); expect(sha256(envelope.payload)).toBe(source.payloadHash);
  expect(envelope.checksum).toBe(source.payloadHash); expect(envelope.payload).toBe(raw.toString('utf8'));
  const state = JSON.parse(envelope.payload).state;
  expect(state.pending.state.clockMs).toBe(source.clock); expect(state.pending.state.phase).toBe('reward');
  expect(state.hostActivity.game).toEqual(state.pending.state);
  return { state, evidence: { scenario: source.scenario, scenarioHash: source.scenarioHash, raw: source.raw,
    payloadSha256: source.payloadHash, lastSeq: state.lastSeq, clock: source.clock, rng: state.rng,
    method: 'Unmodified naturally reached life-probe reward checkpoint, imported through the file chooser' } };
}

function expectedTick(state: Record<string, any>, kind: Kind, dt: number): PulseResult {
  const spec = sources[kind], game = state.hostActivity.game;
  game.clockMs = (game.clockMs + dt) >>> 0;
  if (kind === 'ordinary') {
    game.layers = []; game.sounds = []; game.soundStops = []; game.showOpening = false;
    game.drawnTitles = [0, 0]; game.drawnBitmaps = { hand: [], used: [], comboCount: 0, godEffect: null };
    delete game.drawnHud; delete game.drawnScene;
  } else {
    game.phaseElapsedMs += dt;
    // This frozen capture has no nativeSaveBacking. The host lazily reads
    // default [1,1], then records tracking's completed instruction dialog.
    state.minigameFirstVisits = [state.minigameFirstVisits?.[0] ?? 1, 0];
  }
  const result = bonusTick(game[spec.field], game.clockMs, state.rng, game[spec.skip]);
  expect(result.active, 'The browser window stays within this reward, before VM continuation').toBe(true);
  game[spec.skip] = false;
  state.pending.state = structuredClone(game); state.lastSeq++; state.revision++;
  return result;
}

async function inspect(page: Page): Promise<Inspection> {
  return page.evaluate(async () => {
    const raw = await window.__virtualLifeBevy!.inspect!() as unknown as {
      domain: string; presentationJson: string; audio: Track[]; audioStops: AudioStop[];
    };
    return { state: JSON.parse(raw.domain).state, presentation: JSON.parse(raw.presentationJson), audio: raw.audio, audioStops: raw.audioStops };
  });
}

class Driver {
  readonly trace: unknown[] = [];
  readonly expected: Record<string, any>;
  private buffer: { position: number; pulseLabel: string } | null = null;
  private pulseTrack: Track | undefined;
  private lastObservedTrack: Track | undefined;
  private escapeQueued = false;
  constructor(readonly page: Page, readonly kind: Kind, source: Record<string, any>, readonly native: ReturnType<typeof nativeEvidence>) {
    this.expected = structuredClone(source);
  }
  async sample(label: string, pulse = false): Promise<void> {
    await ready(this.page);
    let sample = await inspect(this.page);
    const cue = sources[this.kind].cue;
    const queued = (): QueueSound[] => sample.presentation.runtime.one_shots.filter((sound: QueueSound) => sound.id === cue);
    // Wait only for an actually queued player. Missing expected calls stay soft
    // failures so the unchanged BEFORE binary records every later boundary too.
    if (queued().length > 0) {
      await expect.poll(async () => {
        sample = await inspect(this.page);
        return sample.audio.some(track => track.id === cue && typeof track.positionMs === 'number' && typeof track.paused === 'boolean');
      }, { timeout: 20_000, message: `${label}: the queued real Bevy sink is initialized` }).toBe(true);
    }
    expect(sample.state, `${label}: complete imported state and RNG, with only the actual command applied`).toEqual(this.expected);
    const queue = queued(), tracks = sample.audio.filter(track => track.id === cue);
    expect.soft(queue.length, `${label}: original bonus call / PCM lifetime`).toBe(this.buffer ? 1 : 0);
    expect.soft(tracks.length, `${label}: actual Bevy player presence`).toBe(this.buffer ? 1 : 0);
    if (this.buffer && queue[0] && tracks[0]) {
      const sound = queue[0], track = tracks[0];
      expect.soft(sound).toMatchObject({ resource_id: resource, position_ms: this.buffer.position, paused: false, looped: false });
      expect.soft(track).toMatchObject({ resource, originMs: 0, durationMs: this.native.durationFloorMs,
        expectedPositionMs: this.buffer.position, preserveCursor: true });
      expect.soft(track.serial).toBe(sound.restart_serial);
      expect.soft(track.positionMs).toBeGreaterThanOrEqual(0);
      if (pulse) {
        expect.soft(sound.position_ms, 'Every native SetCurrentPosition(0) creates a zero-origin request').toBe(0);
        if (this.pulseTrack) {
          expect.soft(track.serial, 'The next native rewind restarts the player').not.toBe(this.pulseTrack.serial);
          expect.soft(track.entity, 'A new decoder owns the rewound PCM').not.toBe(this.pulseTrack.entity);
          expect.soft(sample.audioStops.some(stop => stop.id === cue && stop.entity === this.pulseTrack!.entity &&
            stop.serial === this.pulseTrack!.serial && stop.reason === 'replaced')).toBe(true);
        }
        this.pulseTrack = structuredClone(track);
      } else if (this.lastObservedTrack) {
        expect.soft([track.entity, track.serial, track.originMs], `${label}: no extra rewind on a quiet frame`).toEqual([
          this.lastObservedTrack.entity, this.lastObservedTrack.serial, this.lastObservedTrack.originMs,
        ]);
      }
      this.lastObservedTrack = structuredClone(track);
    }
    if (!this.buffer) {
      if (this.lastObservedTrack) {
        const previous = this.lastObservedTrack;
        expect.soft(sample.audioStops.some(stop => stop.id === cue && stop.entity === previous.entity &&
          stop.serial === previous.serial && stop.reason === 'scene-removed'),
        `${label}: the same last player is removed at the complete PCM boundary`).toBe(true);
      }
      this.lastObservedTrack = undefined;
    }
    this.trace.push({ label, pulse, expectedBuffer: structuredClone(this.buffer),
      completeStateMatched: true, stateSha256: sha256(canonical(sample.state)), expectedStateSha256: sha256(canonical(this.expected)),
      state: sample.state, queue, tracks, stops: sample.audioStops.filter(stop => stop.id === cue),
      frameNumber: sample.presentation.runtime.frame_number,
      limits: 'Manual clock pauses between observations; sink identity/origin and logical PCM duration, not continuous wall-clock playback.' });
    expect((await inspect(this.page)).state, 'Inspection cannot alter any domain field or RNG').toEqual(this.expected);
  }
  async tick(label: string, dt: number): Promise<void> {
    expect(dt).toBeGreaterThan(0);
    const before = structuredClone(this.expected);
    // 00453B6E polls the buffered release during the first active counting
    // frame. The skip command and the tick both run before the next draw.
    if (this.escapeQueued) {
      const spec = sources[this.kind], game = this.expected.hostActivity.game;
      expect(game[spec.field].valuePhase).toBe(2);
      expect(game[spec.field].remainingDelta).not.toBe(0);
      game[spec.skip] = true;
      this.expected.lastSeq++; this.expected.revision++;
      this.escapeQueued = false;
    }
    const result = expectedTick(this.expected, this.kind, dt);
    if (this.buffer) {
      this.buffer.position += dt;
      if (this.buffer.position >= this.native.durationCeilMs) this.buffer = null;
    }
    if (result.pulse) this.buffer = { position: 0, pulseLabel: label };
    this.trace.push({ command: this.kind === 'ordinary' ? 'battleTick' : 'minigameTick', label, elapsedMs: dt,
      beforeSeq: before.lastSeq, afterSeq: this.expected.lastSeq, beforeClock: before.pending.state.clockMs,
      afterClock: this.expected.pending.state.clockMs, originalPulse: result.pulse, rng: structuredClone(this.expected.rng) });
    await this.page.evaluate(frameMs => window.__virtualLifeBevy!.input!({ frameMs }), dt);
    await expect.poll(async () => ((await diagnostic(this.page)).snapshot.pending as any)?.state?.clockMs).toBe(this.expected.pending.state.clockMs);
    await this.sample(label, result.pulse);
  }
  async escape(label: string): Promise<void> {
    await this.page.keyboard.down('Escape');
    await this.page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
    await this.page.keyboard.up('Escape');
    this.escapeQueued = true;
    this.trace.push({ command: 'actual Escape down/up', label, clockUnchanged: this.expected.pending.state.clockMs,
      unchangedSeq: this.expected.lastSeq, bufferedUntilNextTick: true });
    await this.sample(label);
  }
}

async function start(page: Page, kind: Kind): Promise<{ driver: Driver; errors: string[]; evidence: unknown }> {
  const source = sourceEvidence(kind), native = nativeEvidence();
  const errors = await open(page);
  page.on('console', message => { if (message.type() === 'error') errors.push(message.text()); });
  await freeze(page); await importScenario(page, sources[kind].scenario);
  expect((await inspect(page)).state, 'Import the exact natural payload without state, clock, RNG or checksum edits').toEqual(source.state);
  const renderer = 'webgpu';
  await expect(page.locator('#game-canvas')).toHaveAttribute('data-renderer', renderer!);
  return { driver: new Driver(page, kind, source.state, native), errors,
    evidence: { source: source.evidence, native: native.evidence, renderer,
      schedule: 'Positive manual frameMs values and real Escape; frameMs:0 is used only to freeze, never as a game tick.' } };
}

async function attach(info: TestInfo, evidence: unknown, driver: Driver): Promise<void> {
  await info.attach('bonus-audio-native-and-actual-players.json', {
    body: JSON.stringify({ evidence, trace: driver.trace }), contentType: 'application/json',
  });
}

test('ordinary reward rewinds only on actual strict counting pulses and keeps the skipped tail', async ({ page }, info) => {
  test.setTimeout(300_000);
  const { driver, errors, evidence } = await start(page, 'ordinary');
  try {
    await driver.sample('imported-natural-reward-no-counting-sound');
    for (const [label, dt] of [
      ['main-number-initialization-silent', 1], ['increment-initialization-silent', 1],
      ['enter-increment-phase2-silent', 1401], ['exact-ten-ms-silent', 10], ['first-eleven-ms-rewind', 1],
      ['exact-ten-ms-retains-player', 10], ['second-eleven-ms-rewind', 1],
      ['enter-main-phase2-and-third-counting-pulse', 177],
    ] as const) await driver.tick(label, dt);
    expect(driver.expected.pending.state.bonus).toMatchObject({ valuePhase: 2, incrementPhase: 2, increment: 2370, value: 24000 });
    await driver.escape('real-escape-queues-skip-without-playing');
    await driver.tick('skip-settles-value-without-new-pulse', 1);
    expect(driver.expected.pending.state.bonus).toMatchObject({ value: 26400, remainingDelta: -1, increment: 0,
      valuePhase: 3, incrementPhase: 3 });
    await driver.tick('same-player-survives-to-250ms', 249);
    await driver.tick('same-player-survives-final-251ms', 1);
    await driver.tick('original-252ms-pcm-complete', 1);
    await driver.tick('following-frame-has-no-stale-player', 1);
    expect(errors).toEqual([]);
  } finally { await attach(info, evidence, driver); }
});

test('tracking reward Escape cannot invent a counting sound when it clears the increment', async ({ page }, info) => {
  test.setTimeout(300_000);
  const { driver, errors, evidence } = await start(page, 'tracking');
  try {
    await driver.sample('imported-natural-tracking-reward-silent');
    await driver.tick('initialize-increment-silent', 1);
    await driver.tick('legal-large-clock-enters-both-phase2-without-counting', 1601);
    expect(driver.expected.pending.state.reward).toMatchObject({ value: 340, remainingDelta: 10, increment: 10,
      valuePhase: 2, incrementPhase: 2 });
    await driver.escape('real-escape-queues-tracking-skip');
    await driver.tick('skip-clears-ten-without-any-native-play', 1);
    expect(driver.expected.pending.state.reward).toMatchObject({ value: 350, remainingDelta: -1, increment: 0,
      valuePhase: 3, incrementPhase: 3 });
    await driver.tick('following-frame-remains-silent', 1);
    expect(errors).toEqual([]);
  } finally { await attach(info, evidence, driver); }
});
