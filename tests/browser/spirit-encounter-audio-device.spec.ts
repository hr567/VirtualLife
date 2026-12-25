// The unchanged public spirit2 description is imported through the real UI.
// inspect captures production serialization; the compatibility envelope below
// adds those exact, unedited presentation bytes to the captured domain. This
// is a legacy web-snapshot restore test, NOT an available mid-encounter native
// save feature, and does not establish the earlier appearance animation route.
import { expect, test, type Page } from '@playwright/test';
import { createHash } from 'node:crypto';
import { readFile, writeFile } from '../support/resources';
import { control, diagnostic, importScenario, open, ready, scenario } from './helpers';

const sourceName = 'recorded-event-choice';
const sourceHash = 'fb46188810698d5f0bd3b1d3bd6f513f875f06855c10d69b1c347f204dddb64c';
const domainHash = '7936afca27694d9e7e2c4cacb39ab21e0ddc9d17cfbe3fecaa173eee32f31035';
const ids = ['spirit-appearance', 'spirit-description'];
const resources = ['cd/data/spirit/ghost1.wav', 'cd/data/spirit/gac01.wav'];
const sha = (value: string | Buffer): string => createHash('sha256').update(value).digest('hex');
const soft = expect.configure({ soft: true });
interface Track {
  id: string; resource: string; entity: string; serial: number; originMs: number;
  durationMs: number; positionMs: number | null; paused: boolean | null;
  expectedPositionMs: number | null; preserveCursor: boolean | null;
}
interface Stop extends Track { reason: string; empty: boolean | null; appTimeMs: number }
interface Capture { domain: string; presentationJson: string; audio: Track[]; audioStops: Stop[] }
interface Evidence {
  mode: string; errors: string[]; samples: unknown[]; captured?: Capture; restored?: Capture;
  source?: { path: string; sha256: string }; envelope?: string; closure?: Capture;
}
const evidence = new WeakMap<Page, Evidence>();

test.use({ viewport: { width: 640, height: 480 } });
test.afterEach(async ({ page }, info) => {
  const data = evidence.get(page);
  if (!data) return;
  const out = info.outputPath('spirit-encounter-audio.json');
  await writeFile(out, JSON.stringify({ ...data,
    sourceAfterSha256: data.source ? sha(await readFile(data.source.path)) : null,
    limitation: 'Actual decoder observations and compatibility serialization; no physical waveform, appearance entry route or mid-event native save claim.',
  }));
  await info.attach('spirit-encounter-audio.json', { path: out, contentType: 'application/json' });
  if (!page.isClosed()) {
    const picture = info.outputPath('spirit-encounter-final.png');
    await page.screenshot({ path: picture });
    await info.attach('spirit-encounter-final.png', { path: picture, contentType: 'image/png' });
  }
});

async function capture(page: Page, label: string): Promise<Capture> {
  const result = await page.evaluate(async () => {
    const requestedAt = performance.now();
    const inspected = await window.__virtualLifeBevy!.inspect!() as unknown as Capture;
    // The optional decoded presentation tree contains BigInt values. Retain
    // production's exact JSON string and only the requested observation fields.
    const value: Capture = { domain: inspected.domain, presentationJson: inspected.presentationJson,
      audio: inspected.audio, audioStops: inspected.audioStops };
    const contexts = Array.from((globalThis as unknown as Record<symbol, Set<AudioContext>>)[Symbol.for('virtual-life-bevy.audio-contexts')] ?? []);
    return { value, requestedAt, completedAt: performance.now(),
      contexts: contexts.map(context => ({ state: context.state, timeMs: context.currentTime * 1000 })) };
  });
  const ui = JSON.parse(result.value.presentationJson);
  evidence.get(page)!.samples.push({ label, requestedAt: result.requestedAt, completedAt: result.completedAt,
    contexts: result.contexts, appTimeMs: ui.time_ms, spiritAudio: ui.runtime.spirit_audio ?? null,
    audio: result.value.audio.filter(track => ids.includes(track.id)),
    stops: result.value.audioStops.filter(track => ids.includes(track.id)),
  });
  return result.value;
}

async function importEnvelope(page: Page, buffer: Buffer): Promise<void> {
  await control(page, '继续游戏');
  await control(page, '选择槽位 2');
  const choosing = page.waitForEvent('filechooser');
  await control(page, '导入 .n2');
  await (await choosing).setFiles({ name: 'captured-web-presentation.json', mimeType: 'application/json', buffer });
  await expect.poll(async () => (await diagnostic(page)).screen).toBe('Game');
  await ready(page);
}

for (const mode of ['playing', 'finished'] as const) test(`public spirit description restores both ${mode} buffers from unedited presentation serialization`, async ({ page }, info) => {
  const errors = await open(page);
  page.on('console', message => { if (message.type() === 'error') errors.push(message.text()); });
  const data: Evidence = { mode, errors, samples: [] };
  evidence.set(page, data);
  const bytes = await readFile(scenario(sourceName));
  expect(sha(bytes)).toBe(sourceHash);
  const source = JSON.parse(bytes.toString());
  expect(sha(source.payload)).toBe(domainHash);
  data.source = { path: scenario(sourceName), sha256: sha(bytes) };
  await importScenario(page, sourceName);
  await expect(page.locator('#game-canvas')).toHaveAttribute('data-renderer', 'webgpu');
  await expect.poll(async () => (await diagnostic(page)).controls.some(row => row.id === 'spirit-continue')).toBe(true);
  let first: Capture | undefined;
  await expect.poll(async () => {
    const state = await capture(page, 'initial-play');
    const playing = ids.map(id => state.audio.find(track => track.id === id));
    if (playing.every(track => track && typeof track.positionMs === 'number' && track.positionMs >= 700 && !track.paused)) {
      first = state; return true;
    }
    return false;
  }, { timeout: 20_000, intervals: [50, 100] }).toBe(true);
  expect(first!.audio.filter(track => ids.includes(track.id)).map(track => track.resource).sort()).toEqual([...resources].sort());
  if (mode === 'finished') {
    const initialTime = JSON.parse(first!.presentationJson).time_ms;
    const longest = Math.max(...first!.audio.filter(track => ids.includes(track.id)).map(track => track.durationMs));
    await expect.poll(async () => {
      const state = await capture(page, 'wait-natural-finish');
      return JSON.parse(state.presentationJson).time_ms >= initialTime + longest + 500;
    }, { timeout: 25_000, intervals: [100, 200] }).toBe(true);
  }
  await page.evaluate(async () => {
    const contexts = Array.from((globalThis as unknown as Record<symbol, Set<AudioContext>>)[Symbol.for('virtual-life-bevy.audio-contexts')] ?? []);
    if (!contexts.length || contexts.some(context => context.state !== 'running')) throw Error('Expected real running device before capture');
    await Promise.all(contexts.map(context => context.suspend()));
  });
  const captured = data.captured = await capture(page, 'captured-suspended');
  expect(sha(captured.domain), 'No gameplay commands or hidden state edits precede this capture').toBe(domainHash);
  const savedUi = JSON.parse(captured.presentationJson);
  const savedAudio = savedUi.runtime.spirit_audio;
  soft(savedAudio, 'Both native buffers need persistent position and completion state').toBeDefined();
  if (mode === 'playing') {
    for (const id of ids) {
      const track = captured.audio.find(track => track.id === id)!;
      expect(track?.positionMs).toBeGreaterThanOrEqual(700);
      expect(track.positionMs).toBeLessThan(track.durationMs - 300);
    }
  }
  // Assemble only the supported compatibility envelope. The raw domain and
  // presentation are retained as evidence; no state field or clock is edited.
  const payload = captured.domain.slice(0, -1) + ',"presentation":' + captured.presentationJson + '}';
  const restoredDomain = JSON.parse(payload); delete restoredDomain.presentation;
  expect(restoredDomain).toEqual(JSON.parse(captured.domain));
  const envelope = JSON.stringify({ ...source, payload, checksum: sha(payload) });
  data.envelope = envelope;
  await info.attach('captured-compatibility-envelope.json', { body: envelope, contentType: 'application/json' });
  const beforePicture = info.outputPath(`spirit-${mode}-captured.png`);
  await page.screenshot({ path: beforePicture });
  await info.attach(`spirit-${mode}-captured.png`, { path: beforePicture, contentType: 'image/png' });
  if (mode === 'finished') {
    // This real input releases any old-version empty players and gives a
    // removal-site empty observation; it does not alter the earlier capture.
    await page.keyboard.press('Enter');
    await expect.poll(async () => {
      data.closure = await capture(page, 'confirmed-natural-finish');
      return ids.every(id => data.closure!.audioStops.some(stop => stop.id === id && stop.empty === true));
    }, { timeout: 15_000, intervals: [50, 100] }).toBe(true);
  }
  // open() reloads from the real URL and dismisses only the menu opening.
  await open(page);
  await importEnvelope(page, Buffer.from(envelope));
  await expect.poll(async () => (await diagnostic(page)).controls.some(row => row.id === 'spirit-continue')).toBe(true);
  const start = await capture(page, 'restored-first');
  const startTime = JSON.parse(start.presentationJson).time_ms;
  await expect.poll(async () => {
    data.restored = await capture(page, 'restored-running');
    return JSON.parse(data.restored.presentationJson).time_ms >= startTime + 700;
  }, { timeout: 15_000, intervals: [50, 100] }).toBe(true);
  expect(sha(data.restored!.domain), 'Compatibility restore retains the exact source domain').toBe(domainHash);
  const restoredAudio = JSON.parse(data.restored!.presentationJson).runtime.spirit_audio;
  if (mode === 'playing') {
    for (const [index, id] of ids.entries()) {
      const original = captured.audio.find(track => track.id === id)!;
      const track = data.restored!.audio.find(track => track.id === id);
      soft(track?.resource).toBe(resources[index]);
      soft(track?.originMs, 'The new device starts at the captured decoder cursor, not zero').toBeGreaterThanOrEqual(original.positionMs! - 50);
      soft(track?.originMs).toBeLessThanOrEqual(original.positionMs! + 50);
      soft(track?.positionMs).toBeGreaterThanOrEqual(100);
      soft(track?.preserveCursor).toBe(true);
    }
  } else {
    soft(data.restored!.audio.filter(track => ids.includes(track.id)), 'Naturally completed buffers must not replay when restoring the description').toEqual([]);
    soft(restoredAudio?.appearance.finished).toBe(true);
    soft(restoredAudio?.description?.finished).toBe(true);
  }
  expect(errors).toEqual([]);
  expect(sha(await readFile(data.source.path))).toBe(sourceHash);
});
