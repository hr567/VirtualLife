// Unchanged public scenarios, trusted key releases and visible-clock steps.
// Manual-clock sinks are paused: identity and Stop/Play ownership are covered,
// not uninterrupted audible PCM or a historical DirectSound device waveform.
import { expect, test, type Page, type TestInfo } from './reference';
import { createHash } from 'node:crypto';
import { readFileSync } from '../support/resources';
import { writeFile } from 'node:fs/promises';
import { diagnostic, freeze, importScenario, open, ready, scenario } from './helpers';
import { png } from './images';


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
    (window as any).__gasKey = null;
    window.addEventListener('keyup', event => {
      (window as any).__gasKey = { code: event.code, trusted: event.isTrusted, release: true, frameMs };
      window.__virtualLifeBevy!.input!({ frameMs });
    }, { capture: true, once: true });
  }, frameMs);
  await page.keyboard.down(code); await ready(page); await page.keyboard.up(code);
  await expect.poll(async () => (await reading(page)).ui.time_ms).toBe(before.ui.time_ms + frameMs);
  await ready(page); await settleAudio(page);
  const mark = await page.evaluate(() => (window as any).__gasKey);
  expect(mark).toEqual({ code, trusted: true, release: true, frameMs });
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
async function setup(page: Page, sourceName = 'activity-minigame-gas-playing'): Promise<void> {
  const paths = [scenario(sourceName), 'tests/fixtures/original-gas-audio.json'];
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
  const path = info.outputPath('gas-audio.json');
  await writeFile(path, JSON.stringify({ schema: 'gas-native-audio-v1', ...run, sourcesAfter,
    identity: { url: page.url(), title: await page.title(), viewport: page.viewportSize(), renderer: await page.locator('#game-canvas').getAttribute('data-renderer') },
    limitation: 'Manual clock: each action/tick includes an explicit 1ms audio dispatch step; identity and queued pause/resume only, no continuous physical audio claim',
    errorsFromRunner: info.errors.map(error => error.message) }, (_key, item) => typeof item === 'bigint' ? item.toString() : item, 2));
  await info.attach('gas-audio.json', { path, contentType: 'application/json' });
});


const voice = (value: Json, number: number): Json | undefined => value.audio.find((p: Json) => p.resource === 'install/sound/gb/gbsb' + String(number).padStart(2, '0') + '.wav');
const queued = (value: Json, number: number): Json | undefined => value.ui.runtime.one_shots.find((p: Json) => p.resource_id === 'install/sound/gb/gbsb' + String(number).padStart(2, '0') + '.wav');


test('gas retains the swimming buffer through help and a real missed throw', async ({ page }, info) => {
  test.setTimeout(240_000); await setup(page);
  const initial = await tick(page, 1, 'first-idle-frame');
  expect(game(initial).phase).toBe('playing'); expect(voice(initial, 11)).toBeDefined();
  soft(queued(initial, 11)?.looped).toBe(false);
  const help = await key(page, 'F1', 1, 'help-release'); expect(game(help).phase).toBe('help');
  soft(identity(voice(help, 11))).toEqual(identity(voice(initial, 11)));
  const resumed = await key(page, 'Enter', 1, 'resume-release'); expect(game(resumed).phase).toBe('playing');
  soft(identity(voice(resumed, 11))).toEqual(identity(voice(initial, 11)));
  let current = await key(page, 'Space', 1, 'throw-release'); expect(game(current).phase).toBe('miss');
  soft(identity(voice(current, 11))).toEqual(identity(voice(initial, 11)));
  for (let i = 0; i < 7; i++) current = await tick(page, 72, 'miss-animation-' + i);
  expect(game(current).phase).toBe('miss'); expect(voice(current, 10)).toBeDefined();
  soft(queued(current, 10)?.looped).toBe(false); soft(queued(current, 10)?.paused).toBe(false);
  soft(identity(voice(current, 11))).toEqual(identity(voice(initial, 11)));
  await screenshot(page, info, 'gas-miss-retained-swimming');
  for (let i = 0; i < 12 && game(current).phase === 'miss'; i++) current = await tick(page, 72, 'miss-finish-' + i);
  expect(game(current).phase).toBe('playing'); soft(queued(current, 10)?.paused).toBe(true);
  expect(runs.get(page)!.errors).toEqual([]); runs.get(page)!.complete = true;
});

test('gas hit completion stops its buffer and keeps music through the reward', async ({ page }, info) => {
  test.setTimeout(240_000); await setup(page, 'activity-minigame-gas-hit');
  let current = await record(page, 'hit-entry'); expect(game(current).attempts).toBe(2);
  for (let i = 0; i < 12; i++) current = await tick(page, 72, 'hit-animation-' + i);
  expect(game(current).phase).toBe('hit'); expect(voice(current, 2)).toBeDefined(); soft(queued(current, 2)?.looped).toBe(false);
  for (let i = 0; i < 12 && game(current).phase === 'hit'; i++) current = await tick(page, 72, 'hit-finish-' + i);
  expect(['playing', 'won']).toContain(game(current).phase); soft(queued(current, 2)?.paused).toBe(true);
  if (game(current).phase === 'playing') current = await tick(page, 1, 'begin-win');
  expect(game(current).phase).toBe('won'); expect(voice(current, 6)).toBeDefined();
  current = await tick(page, 4001, 'win-pause'); expect(game(current).phase).toBe('wonWait');
  current = await tick(page, 1001, 'reward-entry'); expect(game(current).phase).toBe('reward');
  // The original 1,853ms WAV already ended on this manual clock, before the
  // five-second win/wait boundary. The unfinished-device Stop case is in Rust.
  expect(queued(current, 6)).toBeUndefined(); expect(voice(current, 6)).toBeUndefined();
  soft(voice(current, 7), 'background music survives the bonus call before module destruction').toBeDefined();
  await screenshot(page, info, 'gas-reward-music');
  expect(runs.get(page)!.errors).toEqual([]); runs.get(page)!.complete = true;
});
