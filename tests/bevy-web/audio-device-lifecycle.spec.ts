// Controlled real AudioContext suspension, normal game clock and real pointer
// release. This is browser device-lifecycle evidence, not an x86 device trace.
import { expect, test, type Page } from '@playwright/test';
import { writeFile } from 'node:fs/promises';
import { diagnostic, importScenario, open, ready } from './helpers';

const cue = 'install/sound/f0/f0sd15.wav';
const targetId = `final-cue-${cue}`;
interface Track {
  id: string; entity: string; serial: number; resource: string; originMs: number; durationMs: number;
  paused: boolean | null; positionMs: number | null; expectedPositionMs: number | null;
  preserveCursor: boolean | null;
}
interface Stop extends Omit<Track, 'expectedPositionMs' | 'preserveCursor'> {
  empty: boolean | null; reason: string; appTimeMs: number;
}
interface ContextClock { index: number; state: AudioContextState; timeMs: number }
interface Sample {
  time: number; requestedAt: number; stage: string; contexts: ContextClock[];
  domainClockMs: number; appTimeMs: number; selected: boolean; sounds: string[]; loading: boolean;
  audio: Track[]; queue: { id: string; resource_id: string; restart_serial: number; position_ms: number | null; paused: boolean }[];
}
interface Observation {
  schema: 'audio-device-lifecycle-v1'; running: boolean; stage: string; error: string | null;
  samples: Sample[]; stops: Stop[];
  suspended?: { at: number; contexts: ContextClock[] };
  resumed?: { requestedAt: number; completedAt: number; contexts: ContextClock[] };
}
declare global { interface Window { __audioDeviceLifecycle?: Observation } }

test.use({ viewport: { width: 640, height: 480 } });
test.afterEach(async ({ page }, info) => {
  if (page.isClosed()) return;
  const observation = await page.evaluate(() => {
    const data = window.__audioDeviceLifecycle;
    if (data) data.running = false;
    return { observation: data, diagnostic: window.__virtualLifeBevy?.diagnostics };
  });
  const path = info.outputPath('audio-device-lifecycle-final.json');
  await writeFile(path, JSON.stringify(observation));
  await info.attach('audio-device-lifecycle-final.json', { path, contentType: 'application/json' });
});

async function observe(page: Page): Promise<void> {
  await page.evaluate(({ targetId }) => {
    const data: Observation = { schema: 'audio-device-lifecycle-v1', running: true, stage: 'baseline', error: null, samples: [], stops: [] };
    window.__audioDeviceLifecycle = data;
    void (async () => {
      try {
        while (data.running) {
          const requestedAt = performance.now();
          const inspected = await window.__virtualLifeBevy!.inspect!() as unknown as {
            domain: string; presentationJson: string; audio: Track[]; audioStops: Stop[];
          };
          const state = JSON.parse(inspected.domain).state.pending.state;
          const ui = JSON.parse(inspected.presentationJson);
          const contexts = (globalThis as unknown as Record<symbol, Set<AudioContext>>)[Symbol.for('virtual-life-bevy.audio-contexts')];
          data.stops = inspected.audioStops;
          data.samples.push({
            time: performance.now(), requestedAt, stage: data.stage,
            contexts: Array.from(contexts ?? [], (context, index) => ({ index, state: context.state, timeMs: context.currentTime * 1000 })),
            domainClockMs: state.clockMs, appTimeMs: ui.time_ms, selected: state.cards[0].selected,
            sounds: state.sounds, loading: window.__virtualLifeBevy!.diagnostics.loading, audio: inspected.audio,
            queue: ui.runtime.one_shots.filter((sound: { id: string }) => sound.id === targetId),
          });
          await new Promise(requestAnimationFrame);
        }
      } catch (error) {
        data.error = error instanceof Error ? error.message : String(error);
        data.running = false;
      }
    })();
  }, { targetId });
}

async function resumeDevice(page: Page): Promise<void> {
  await page.evaluate(async () => {
    const contexts = Array.from((globalThis as unknown as Record<symbol, Set<AudioContext>>)[Symbol.for('virtual-life-bevy.audio-contexts')] ?? []);
    const data = window.__audioDeviceLifecycle!;
    const requestedAt = performance.now();
    await Promise.all(contexts.filter(context => context.state === 'suspended').map(context => context.resume()));
    data.resumed = { requestedAt, completedAt: performance.now(), contexts: contexts.map((context, index) => ({ index, state: context.state, timeMs: context.currentTime * 1000 })) };
    data.stage = 'resumed';
  });
}

test('a final-card player survives a suspended real device and finishes after the same device resumes', async ({ page }) => {
  const errors = await open(page);
  page.on('console', message => { if (message.type() === 'error') errors.push(message.text()); });
  await expect(page.locator('#game-canvas')).toHaveAttribute('data-renderer', 'canvas2d');
  await importScenario(page, 'final-combat');
  await expect.poll(async () => (await diagnostic(page)).controls.some(control => control.id === 'final-card-0' && control.enabled)).toBe(true);
  await expect.poll(() => page.evaluate(() => {
    const contexts = Array.from((globalThis as unknown as Record<symbol, Set<AudioContext>>)[Symbol.for('virtual-life-bevy.audio-contexts')] ?? []);
    return contexts.length > 0 && contexts.every(context => context.state === 'running');
  }), { message: 'The actual Bevy audio device is already initialized and running' }).toBe(true);
  const selected = (await diagnostic(page)).controls.find(control => control.id === 'final-card-0')!;
  const canvas = await page.locator('#game-canvas').boundingBox();
  expect(canvas).not.toBeNull();
  await page.mouse.move(canvas!.x + (selected.bounds.x + selected.bounds.width / 2) * canvas!.width / 640,
    canvas!.y + (selected.bounds.y + selected.bounds.height / 2) * canvas!.height / 480);
  await ready(page);
  await observe(page);
  let held = false;
  let suspended = false;
  try {
    // The application's pointerdown handler resumes suspended contexts. Let
    // that real gesture finish, then suspend before the selecting mouseup.
    await page.mouse.down(); held = true;
    await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
    expect(((await diagnostic(page)).snapshot.pending as any).state.cards[0].selected).toBe(false);
    await page.evaluate(async () => {
      const contexts = Array.from((globalThis as unknown as Record<symbol, Set<AudioContext>>)[Symbol.for('virtual-life-bevy.audio-contexts')] ?? []);
      if (!contexts.length) throw new Error('No initialized AudioContext to suspend');
      await Promise.all(contexts.map(context => context.suspend()));
      const data = window.__audioDeviceLifecycle!;
      data.suspended = { at: performance.now(), contexts: contexts.map((context, index) => ({ index, state: context.state, timeMs: context.currentTime * 1000 })) };
      data.stage = 'suspended';
    });
    suspended = true;
    await page.mouse.up(); held = false;
    await expect.poll(() => page.evaluate(id => window.__audioDeviceLifecycle!.samples.some(sample =>
      sample.selected && sample.audio.some(track => track.id === id)), targetId),
    { message: 'The real release selects card 0 and creates its actual audio player' }).toBe(true);
    const first = await page.evaluate(id => {
      const sample = window.__audioDeviceLifecycle!.samples.find(sample => sample.audio.some(track => track.id === id))!;
      return { sample, track: sample.audio.find(track => track.id === id)! };
    }, targetId);
    expect(first.track).toMatchObject({ resource: cue, originMs: 0, durationMs: 1068, preserveCursor: true });
    // Require real domain progress beyond the WAV lifetime, not a sleep or a
    // synthetic clock. Loading may pause the domain but cannot satisfy this.
    await expect.poll(() => page.evaluate(({ clock, duration }) => {
      const sample = window.__audioDeviceLifecycle!.samples.at(-1);
      return !!sample && !sample.loading && sample.domainClockMs - clock >= duration + 250;
    }, { clock: first.sample.domainClockMs, duration: first.track.durationMs }),
    { timeout: 25_000, message: 'Normal domain time progresses beyond the WAV while the actual device remains suspended' }).toBe(true);
    const beforeResume = await page.evaluate(() => window.__audioDeviceLifecycle!);
    const last = beforeResume.samples.at(-1)!;
    const duringSuspension = beforeResume.samples.filter(sample => sample.requestedAt >= beforeResume.suspended!.at);
    expect.soft(beforeResume.error).toBeNull();
    expect.soft(duringSuspension.length).toBeGreaterThan(1);
    expect.soft(duringSuspension.every(sample => sample.contexts.length === beforeResume.suspended!.contexts.length &&
      sample.contexts.every((context, index) => context.state === 'suspended' &&
        Math.abs(context.timeMs - beforeResume.suspended!.contexts[index]!.timeMs) < 1)),
    'The actual device stays suspended; pointer release must not silently unlock it').toBe(true);
    const same = (track: Track | Stop): boolean => track.id === first.track.id && track.entity === first.track.entity && track.serial === first.track.serial;
    const beforeTrack = last.audio.find(same);
    expect.soft(beforeTrack, 'The same actual player survives domain time exceeding its entire WAV').toBeDefined();
    expect.soft(beforeResume.stops.filter(stop => stop.id === targetId), 'Suspending the device does not remove an unfinished player').toEqual([]);
    expect.soft(last.sounds).not.toContain(cue);
    const startPosition = beforeTrack?.positionMs ?? first.track.positionMs ?? 0;

    // Even a BEFORE failure continues through resume and terminal collection.
    // An already captured stop bounds waiting without weakening expectations.
    await resumeDevice(page); suspended = false;
    await expect.poll(() => page.evaluate(duration => {
      const data = window.__audioDeviceLifecycle!;
      return data.samples.some(sample => sample.requestedAt >= data.resumed!.completedAt &&
        sample.contexts.length === data.resumed!.contexts.length && sample.contexts.every((context, index) =>
          context.state === 'running' && context.timeMs - data.resumed!.contexts[index]!.timeMs >= duration + 100));
    }, first.track.durationMs),
    { timeout: 15_000, message: 'The resumed physical audio clock processes a full WAV interval, including in a failing BEFORE run' }).toBe(true);
    await expect.poll(() => page.evaluate(({ id, entity, serial, position }) => {
      const data = window.__audioDeviceLifecycle!;
      return data.stops.some(stop => stop.id === id && stop.entity === entity && stop.serial === serial) ||
        data.samples.some(sample => sample.requestedAt >= data.resumed!.completedAt && sample.audio.some(track =>
          track.id === id && track.entity === entity && track.serial === serial && track.paused === false && (track.positionMs ?? 0) >= position + 100));
    }, { id: targetId, entity: first.track.entity, serial: first.track.serial, position: startPosition }),
    { timeout: 15_000, message: 'Resume produces progression or records a terminal state for the original player' }).toBe(true);
    const resumed = await page.evaluate(() => window.__audioDeviceLifecycle!);
    expect.soft(resumed.resumed!.contexts.every(context => context.state === 'running')).toBe(true);
    expect.soft(resumed.samples.some(sample => sample.requestedAt >= resumed.resumed!.completedAt &&
      sample.audio.some(track => same(track) && track.paused === false && (track.positionMs ?? 0) >= startPosition + 100)),
    'The original player, without a new cue or restart, advances after resume').toBe(true);
    await expect.poll(() => page.evaluate(({ id, entity, serial }) => window.__audioDeviceLifecycle!.stops.some(stop =>
      stop.id === id && stop.entity === entity && stop.serial === serial),
    { id: targetId, entity: first.track.entity, serial: first.track.serial }),
    { timeout: 15_000, message: 'The original player reaches its natural terminal state' }).toBe(true);
    const final = await page.evaluate(() => window.__audioDeviceLifecycle!);
    const endpoints = final.stops.filter(same);
    expect.soft(endpoints).toHaveLength(1);
    const terminal = endpoints[0];
    expect.soft(terminal).toMatchObject({ resource: cue, originMs: 0, reason: 'scene-removed', paused: false, empty: true });
    expect.soft(terminal?.positionMs ?? 0, 'The same decoder reaches the final 100 ms before removal').toBeGreaterThanOrEqual(first.track.durationMs - 100);
    expect.soft([...new Set(final.samples.flatMap(sample => sample.audio.filter(track => track.id === targetId)
      .map(track => `${track.entity}:${track.serial}:${track.originMs}`)))]).toEqual([`${first.track.entity}:${first.track.serial}:0`]);
    expect.soft(final.error).toBeNull();
    expect.soft(errors).toEqual([]);
  } finally {
    if (held) await page.mouse.up();
    if (suspended && !page.isClosed()) await resumeDevice(page);
  }
});
