// Unchanged public scenario, real arrow input and explicit visible-clock steps.
// Manual-clock sinks are paused: identity and Stop/Play ownership are covered,
// not uninterrupted audible PCM or a historical DirectSound device waveform.
import { expect, test, type Page, type TestInfo } from './reference';
import { createHash } from 'node:crypto';
import { readFileSync } from '../support/resources';
import { writeFile } from 'node:fs/promises';
import { diagnostic, freeze, importScenario, open, ready, scenario } from './helpers';
import { png } from './images';

const sourceName = 'activity-minigame-fire-playing';
const soft = expect.configure({ soft: true });
type Json = Record<string, any>;
const runs = new WeakMap<Page, { sources: Json[]; samples: Json[]; input: Json[]; errors: string[]; complete: boolean }>();
const hash = (bytes: Uint8Array | string): string => createHash('sha256').update(bytes).digest('hex');
test.use({ viewport: { width: 640, height: 480 }, deviceScaleFactor: 1 });

async function reading(page: Page): Promise<Json> {
  const value = await page.evaluate(async () => {
    const api = window.__virtualLifeBevy!, value = await api.inspect!() as any;
    return { ...value, controls: api.diagnostics.controls };
  });
  return { ...value, state: JSON.parse(value.domain).state, ui: JSON.parse(value.presentationJson) };
}
const game = (value: Json): Json => value.state.pending.state;
const identity = (value?: Json): unknown => value && [value.id, value.resource, value.entity, value.serial, value.originMs];

async function record(page: Page, label: string): Promise<Json> {
  const value = await reading(page);
  runs.get(page)!.samples.push({ label, ...value });
  return value;
}
async function settleAudio(page: Page): Promise<void> {
  // The domain reply arrives after the outer Bevy presentation update. One
  // explicit 1ms frame lets sound dispatch consume it; zero-time RAFs do not.
  const before = await reading(page);
  await page.evaluate(() => window.__virtualLifeBevy!.input!({ frameMs: 1 }));
  await expect.poll(async () => (await reading(page)).ui.time_ms).toBe(before.ui.time_ms + 1);
  await ready(page);
}
async function tick(page: Page, frameMs: number, label: string): Promise<Json> {
  const before = await reading(page);
  await page.evaluate(frameMs => window.__virtualLifeBevy!.input!({ frameMs }), frameMs);
  await expect.poll(async () => (await reading(page)).ui.time_ms).toBe(before.ui.time_ms + frameMs);
  await ready(page); await settleAudio(page);
  return record(page, label);
}
async function key(page: Page, code: string, frameMs: number, label: string): Promise<Json> {
  const before = await reading(page);
  await page.evaluate(frameMs => {
    (window as any).__fireKey = null;
    window.addEventListener('keydown', event => {
      (window as any).__fireKey = { code: event.code, trusted: event.isTrusted, repeat: event.repeat, frameMs };
      window.__virtualLifeBevy!.input!({ frameMs });
    }, { capture: true, once: true });
  }, frameMs);
  await page.keyboard.down(code);
  await expect.poll(async () => (await reading(page)).ui.time_ms).toBe(before.ui.time_ms + frameMs);
  await ready(page); await page.keyboard.up(code); await ready(page); await settleAudio(page);
  const mark = await page.evaluate(() => (window as any).__fireKey);
  expect(mark).toEqual({ code, trusted: true, repeat: false, frameMs });
  runs.get(page)!.input.push({ label, ...mark, audioSettlementMs: 1 });
  return record(page, label);
}
async function screenshot(page: Page, info: TestInfo, name: string): Promise<void> {
  const bytes = await page.locator('#game-canvas').screenshot({ path: info.outputPath(`${name}.png`) });
  const image = png(bytes);
  expect([image.width, image.height]).toEqual([640, 480]);
  expect(image.rgba.some((v, i) => i % 4 !== 3 && v !== 0)).toBe(true);
  await info.attach(name, { body: bytes, contentType: 'image/png' });
}
async function setup(page: Page): Promise<void> {
  const paths = [scenario(sourceName), 'tests/fixtures/original-fire-audio.json'];
  const sources = paths.map(path => ({ path, bytes: readFileSync(path).length, sha256: hash(readFileSync(path)) }));
  const errors = await open(page);
  page.on('console', message => { if (message.type() === 'error') errors.push(message.text()); });
  runs.set(page, { sources, samples: [], input: [], errors, complete: false });
  await freeze(page); await importScenario(page, sourceName); await ready(page);
  await page.locator('#game-canvas').focus();
  const original = JSON.parse(JSON.parse(readFileSync(paths[0]!, 'utf8')).payload).state;
  const actual = await record(page, 'unchanged-public-entry');
  expect(actual.state.pending.state).toEqual(original.pending.state);
  expect(actual.state.rng).toEqual(original.rng);
  expect(page.url()).toBe('http://127.0.0.1:4173/VirtualLife/');
  expect((await diagnostic(page)).error).toBeNull();
}
test.afterEach(async ({ page }, info) => {
  const run = runs.get(page); if (!run) return;
  const sourcesAfter = run.sources.map(source => ({ ...source, sha256: hash(readFileSync(source.path)) }));
  const path = info.outputPath('fire-audio.json');
  await writeFile(path, JSON.stringify({ schema: 'fire-native-audio-v1', ...run, sourcesAfter,
    identity: { url: page.url(), title: await page.title(), viewport: page.viewportSize(), renderer: await page.locator('#game-canvas').getAttribute('data-renderer') },
    limitation: 'Manual clock: each action/tick includes an explicit 1ms audio dispatch step; identity and queued pause/resume only, no continuous physical audio claim',
    errorsFromRunner: info.errors.map(error => error.message) }, (_key, item) => typeof item === 'bigint' ? item.toString() : item, 2));
  await info.attach('fire-audio.json', { path, contentType: 'application/json' });
});


const voice = (value: Json, number: number): Json | undefined => value.audio.find((p: Json) => p.resource === 'install/fire/sound/gbse0' + number + '.wav');
const queued = (value: Json, number: number): Json | undefined => value.ui.runtime.one_shots.find((p: Json) => p.resource_id === 'install/fire/sound/gbse0' + number + '.wav');

test('fire alternates real hands without replacing the unfinished friction player', async ({ page }, info) => {
  await setup(page); await tick(page, 1, 'first-idle-frame');
  const first = await key(page, 'ArrowLeft', 1, 'left-hand');
  expect(game(first).hand).toBe(true); expect(voice(first, 1)).toBeDefined();
  const second = await key(page, 'ArrowRight', 1, 'right-hand');
  expect(game(second).hand).toBe(false);
  soft(identity(voice(second, 1))).toEqual(identity(voice(first, 1)));
  soft(queued(second, 1)?.restart_serial).toBe(queued(first, 1)?.restart_serial);
  const third = await key(page, 'ArrowLeft', 1, 'left-hand-again');
  expect(game(third).hand).toBe(true);
  soft(identity(voice(third, 1))).toEqual(identity(voice(first, 1)));
  soft(queued(third, 1)?.restart_serial).toBe(queued(first, 1)?.restart_serial);
  await screenshot(page, info, 'fire-alternating-hands');
  expect(runs.get(page)!.errors).toEqual([]); runs.get(page)!.complete = true;
});

test('fire keeps long thunder when the other native lightning buffer plays', async ({ page }, info) => {
  test.setTimeout(240_000); await setup(page);
  let current = await tick(page, 1, 'first-idle-frame');
  let long: Json | undefined; let overlapped = false;
  for (let window = 0; window < 13 && !overlapped; window++) {
    const target = window * 1500 + 1491;
    expect(game(current).elapsed).toBeLessThan(target);
    current = await tick(page, target - game(current).elapsed, 'lightning-window-' + window);
    while (!game(current).lightningActive && game(current).elapsed < target + 7) {
      current = await tick(page, 1, 'lightning-retry-' + game(current).elapsed);
    }
    if (game(current).lightningActive) {
      const number = game(current).lightningSound;
      expect([5, 6]).toContain(number);
      expect(voice(current, number)).toBeDefined();
      if (number === 6 && !long) long = current;
      if (number === 5 && long) {
        soft(voice(current, 6), 'independent long buffer survives the short thunder').toBeDefined();
        soft(identity(voice(current, 6))).toEqual(identity(voice(long, 6)));
        soft(queued(current, 6)?.restart_serial).toBe(queued(long, 6)?.restart_serial);
        expect(voice(current, 5)).toBeDefined();
        await screenshot(page, info, 'fire-independent-thunders');
        overlapped = true;
      }
      if (!overlapped) for (let step = 0; step < 4; step++) current = await tick(page, 81, 'lightning-clear-' + window + '-' + step);
      if (!overlapped) expect(game(current).lightningActive).toBe(false);
    }
  }
  expect(overlapped, 'public checkpoint reaches a long then short thunder without state injection').toBe(true);
  expect(runs.get(page)!.errors).toEqual([]); runs.get(page)!.complete = true;
});
