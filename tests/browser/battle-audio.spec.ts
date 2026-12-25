// Real time and real pointer input; the inspector only observes Bevy sinks.
import { test, expect, type Page } from '@playwright/test';
import { writeFile } from 'node:fs/promises';
import { control, diagnostic, importScenario, open, ready } from './helpers';
import { useReferenceProjection } from './reference';

interface Track {
  id: string; entity: string; serial: number; resource: string; paused: boolean | null; positionMs: number | null;
  originMs: number; durationMs: number; expectedPositionMs: number | null; preserveCursor: boolean | null;
}
interface AudioStop {
  id: string; entity: string; serial: number; resource: string; originMs: number; durationMs: number;
  positionMs: number | null; empty: boolean | null; paused: boolean | null; reason: string; appTimeMs: number;
}
interface Sample {
  time: number; requestedAt: number; audioClocks: { timeMs: number; state: AudioContextState }[];
  sounds: string[]; audio: Track[]; loading: boolean; phase?: string; round?: number;
}
interface AudioObservation {
  running: boolean; samples: Sample[]; stops: AudioStop[];
  pollingGap?: { startedAt: number; endedAt?: number };
}
declare global { interface Window { __battleAudioObservation?: AudioObservation } }
test.use({ viewport: { width: 640, height: 480 } });
test.afterEach(async ({ page }, info) => {
  if (page.isClosed()) return;
  const observation = await page.evaluate(() => {
    const data = window.__battleAudioObservation;
    if (data) data.running = false;
    return { samples: data?.samples ?? [], stops: data?.stops ?? [], pollingGap: data?.pollingGap, diagnostic: window.__virtualLifeBevy?.diagnostics };
  });
  const path = info.outputPath('audio-observation-final.json');
  await writeFile(path, JSON.stringify(observation));
  await info.attach('audio-observation-final.json', { path, contentType: 'application/json' });
});

async function observe(page: Page, running: boolean, skipTailSamples = false): Promise<void> {
  await page.evaluate(({ running, skipTailSamples }) => {
    const observation: AudioObservation = { running: true, samples: [], stops: [] };
    window.__battleAudioObservation = observation;
    void (async () => {
      // inspect() is resolved on a game update. Queue the next sample without
      // an extra RAF so the next round can be observed on software adapters.
      while (observation.running) {
        const requestedAt = performance.now();
        const inspected = await window.__virtualLifeBevy!.inspect!() as unknown as { audio: Track[]; audioStops: AudioStop[] };
        observation.stops = inspected.audioStops;
        const diagnostic = window.__virtualLifeBevy!.diagnostics;
        const pending = diagnostic.snapshot.pending as any;
        const contexts = (globalThis as unknown as Record<symbol, Set<AudioContext>>)[Symbol.for('virtual-life-bevy.audio-contexts')];
        const audioClocks = Array.from(contexts ?? [], context => ({ timeMs: context.currentTime * 1000, state: context.state }));
        observation.samples.push({ time: performance.now(), requestedAt, audioClocks, sounds: (running ? pending?.state?.running?.sounds : pending?.state?.sounds) ?? [], audio: inspected.audio, loading: diagnostic.loading, phase: pending?.state?.phase, round: pending?.state?.round });
        if (skipTailSamples && !observation.pollingGap) {
          const first = observation.samples.find(sample => sample.audio.some(track =>
            track.id === 'tracking-feedback-correct' && track.paused === false && typeof track.positionMs === 'number'));
          const firstTrack = first?.audio.find(track => track.id === 'tracking-feedback-correct');
          const continued = first && firstTrack && observation.samples.some(later => {
            const track = later.audio.find(track => track.id === firstTrack.id);
            return later.phase === 'reveal' && later.round === 2 && later.time - first.time >= 150 &&
              track?.entity === firstTrack.entity && track.serial === firstTrack.serial && track.paused === false &&
              (track.positionMs ?? 0) >= firstTrack.positionMs! + 100;
          });
          if (continued && inspected.audio.some(track =>
            track.id === 'tracking-feedback-correct' && (track.expectedPositionMs ?? 0) >= 1400)) {
            // Record the complete required continuation before deliberately
            // hiding tail samples. Otherwise this gap can erase the only
            // cross-round witness while the same player naturally exhausts.
            // Game, RAFs, device and player continue without a manual clock.
            observation.pollingGap = { startedAt: performance.now() };
            await new Promise(resolve => setTimeout(resolve, 900));
            observation.pollingGap.endedAt = performance.now();
          }
        }
      }
    })();
  }, { running, skipTailSamples });
}

test('tracking feedback keeps playing into the next round while its ambient buffer resumes', async ({ page }, info) => {
  // Exercise the original 640x480 stage on the live clock without the
  // responsive surround competing with audio for software rasterizer time.
  await useReferenceProjection(page);
  const errors = await open(page);
  page.on('console', message => { if (message.type() === 'error') errors.push(message.text()); });
  await expect(page.locator('#game-canvas')).toHaveAttribute('data-renderer', 'webgpu');
  await importScenario(page, 'activity-minigame-tracking-choose');
  await observe(page, false, true);
  const target = ((await diagnostic(page)).snapshot.pending as any).state.target as number;
  await control(page, `选择第 ${target + 1} 个`);
  await expect.poll(async () => page.evaluate(() => {
    const observations = window.__battleAudioObservation!.samples;
    const first = observations.find(sample => sample.audio.some(track =>
      track.id === 'tracking-feedback-correct' && track.paused === false && typeof track.positionMs === 'number'));
    const last = observations.at(-1);
    return first !== undefined && last !== undefined && last.time > first.time &&
      !last.audio.some(track => track.id === 'tracking-feedback-correct');
  }), { timeout: 25_000, message: 'The complete correct-answer buffer reaches its natural end' }).toBe(true);
  const { samples, stops, pollingGap } = await page.evaluate(() => {
    const data = window.__battleAudioObservation!; data.running = false;
    return { samples: data.samples, stops: data.stops, pollingGap: data.pollingGap };
  });
  const emitted = samples.flatMap(sample => sample.audio.filter(track => track.id === 'tracking-feedback-correct'));
  const firstIndex = samples.findIndex(sample => sample.audio.some(track =>
    track.id === 'tracking-feedback-correct' && track.paused === false && typeof track.positionMs === 'number'));
  expect(firstIndex).toBeGreaterThanOrEqual(0);
  const firstSample = samples[firstIndex]!;
  const first = firstSample.audio.find(track => track.id === 'tracking-feedback-correct')!;
  const lastIndex = samples.map(sample => sample.audio.some(track => track.id === first.id)).lastIndexOf(true);
  expect(firstSample.phase).toBe('roundResult'); expect(firstSample.round).toBe(1);
  expect(first.originMs).toBe(0);
  // A short surviving pair can conceal repeated rewinds between pairs. Keep
  // the identity from creation through the next round and the natural WAV tail.
  expect([...new Set(emitted.map(track => `${track.entity}:${track.serial}:${track.originMs}`))]).toEqual([
    `${first.entity}:${first.serial}:${first.originMs}`,
  ]);
  expect(emitted.every(track => track.preserveCursor === true)).toBe(true);
  const live = samples.slice(firstIndex, lastIndex + 1).map(sample => sample.audio.find(track => track.id === first.id));
  expect(live.every(track => track?.paused === false && typeof track.positionMs === 'number')).toBe(true);
  expect(live.every((track, index) => index === 0 || track!.positionMs! >= live[index - 1]!.positionMs!)).toBe(true);
  expect(samples.some(later => {
    const track = later.audio.find(track => track.id === first.id);
    return later.phase === 'reveal' && later.round === 2 && later.time - firstSample.time >= 150 &&
      track?.entity === first.entity && track.serial === first.serial && track.paused === false &&
      (track.positionMs ?? 0) >= first.positionMs! + 100;
  }), 'The first ready player survives the automatic next-round transition').toBe(true);
  const endpoints = stops.filter(stop => stop.id === first.id && stop.entity === first.entity && stop.serial === first.serial);
  expect(endpoints).toHaveLength(1);
  const terminal = endpoints[0]!;
  expect(terminal).toMatchObject({ resource: first.resource, originMs: first.originMs, reason: 'scene-removed', paused: false });
  expect(terminal.positionMs, 'The same decoder reaches the final 100ms of the WAV before despawn').toBeGreaterThanOrEqual(first.durationMs - 100);
  expect(terminal.empty, 'The same native buffer is exhausted before despawn').toBe(true);
  expect(pollingGap).toBeDefined();
  expect(pollingGap!.endedAt! - pollingGap!.startedAt).toBeGreaterThanOrEqual(900);
  expect(samples.slice(lastIndex + 1).length).toBeGreaterThan(0);
  const stopped = samples.find(sample => sample.phase === 'roundResult' && sample.audio.some(track => track.id === 'tracking-ambient' && track.paused === true));
  expect(stopped).toBeDefined();
  const ambient = stopped!.audio.find(track => track.id === 'tracking-ambient')!;
  expect(samples.some(sample => sample.phase === 'reveal' && sample.round === 2 && sample.audio.some(track => track.id === ambient.id && track.entity === ambient.entity && track.serial === ambient.serial && track.paused === false))).toBe(true);
  await info.attach('actual-tracking-audio-lifecycle.json', { body: JSON.stringify(samples), contentType: 'application/json' });
  await info.attach('tracking-audio-terminal.json', { body: JSON.stringify({ first, terminal, pollingGap }), contentType: 'application/json' });
  expect(errors).toEqual([]);
});

for (const sample of [
  { name: 'ordinary battle card', scenario: 'activity-battle-ordinary-playing', control: 'battle-card-0', cue: 'card', id: 'battle-cue-card' },
  { name: 'final battle card', scenario: 'final-combat', control: 'final-card-0', cue: 'install/sound/f0/f0sd15.wav', id: 'final-cue-install/sound/f0/f0sd15.wav' },
  { name: 'running launch', scenario: 'activity-competition-running', control: null, cue: 'launch', id: 'competition-running-launch' },
]) {
  test(`${sample.name} keeps the same actual player after its domain sound event clears`, async ({ page }, info) => {
    const errors = await open(page);
    page.on('console', message => { if (message.type() === 'error') errors.push(message.text()); });
    await expect(page.locator('#game-canvas')).toHaveAttribute('data-renderer', 'webgpu');
    // Capture import as well: the running launch is a natural animation cue.
    await observe(page, sample.control === null);
    await importScenario(page, sample.scenario);
    if (sample.control) {
      await expect.poll(async () => (await diagnostic(page)).controls.some(c => c.id === sample.control && c.enabled)).toBe(true);
      const target = (await diagnostic(page)).controls.find(c => c.id === sample.control)!;
      await control(page, target.label);
    }
    await expect.poll(async () => page.evaluate(({ id, cue }) => {
      const observations = window.__battleAudioObservation!.samples;
      return observations.some(first => first.audio.some(track => track.id === id && track.paused === false && typeof track.positionMs === 'number' && observations.some(later => {
        const same = later.audio.find(next => next.id === id && next.entity === track.entity && next.serial === track.serial);
        return later.time - first.time >= 150 && !later.loading && !later.sounds.includes(cue) && same?.paused === false && (same.positionMs ?? 0) >= (track.positionMs ?? 0) + 100;
      })));
    }, sample), { timeout: 25_000, message: 'The original buffer remains audible and advances after the event array clears' }).toBe(true);
    const samples = await page.evaluate(() => { const data = window.__battleAudioObservation!; data.running = false; return data.samples; });
    await info.attach('actual-audio-lifecycle.json', { body: JSON.stringify(samples), contentType: 'application/json' });
    await ready(page);
    expect(errors).toEqual([]);
  });
}
