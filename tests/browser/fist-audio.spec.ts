// Unchanged public scenario, real Space input and explicit visible-clock steps.
// Manual-clock sinks are paused: identity and Stop/Play ownership are covered,
// not uninterrupted audible PCM or a historical DirectSound device waveform.
import { expect, test, type Page, type TestInfo } from './reference';
import { createHash } from 'node:crypto';
import { readFileSync } from '../support/resources';
import { writeFile } from 'node:fs/promises';
import { diagnostic, freeze, importScenario, open, ready, scenario } from './helpers';
import { png } from './images';

const sourceName = 'activity-minigame-fist-playing';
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
const cue = (value: Json, id: string): Json | undefined => value.ui.runtime.one_shots.find((item: Json) => item.id === id);
const player = (value: Json, id: string): Json | undefined => value.audio.find((item: Json) => item.id === id);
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
async function space(page: Page, frameMs: number, label: string): Promise<Json> {
  const before = await reading(page);
  await page.evaluate(frameMs => {
    (window as any).__fistSpace = null;
    window.addEventListener('keydown', event => {
      (window as any).__fistSpace = { code: event.code, trusted: event.isTrusted, repeat: event.repeat, frameMs };
      window.__virtualLifeBevy!.input!({ frameMs });
    }, { capture: true, once: true });
  }, frameMs);
  await page.keyboard.down('Space');
  await expect.poll(async () => (await reading(page)).ui.time_ms).toBe(before.ui.time_ms + frameMs);
  await ready(page); await page.keyboard.up('Space'); await ready(page); await settleAudio(page);
  const mark = await page.evaluate(() => (window as any).__fistSpace);
  expect(mark).toEqual({ code: 'Space', trusted: true, repeat: false, frameMs });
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
  const paths = [scenario(sourceName), 'tests/fixtures/original-fist-audio.json'];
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
  const path = info.outputPath('fist-audio.json');
  await writeFile(path, JSON.stringify({ schema: 'fist-native-audio-v1', ...run, sourcesAfter,
    identity: { url: page.url(), title: await page.title(), viewport: page.viewportSize(), renderer: await page.locator('#game-canvas').getAttribute('data-renderer') },
    limitation: 'Manual clock: each action/tick includes an explicit 1ms audio dispatch step; identity and queued pause/resume only, no continuous physical audio claim',
    errorsFromRunner: info.errors.map(error => error.message) }, (_key, item) => typeof item === 'bigint' ? item.toString() : item, 2));
  await info.attach('fist-audio.json', { path, contentType: 'application/json' });
});

test('fist stops the punch buffer at impact and resumes its same player on the next real Space', async ({ page }, info) => {
  await setup(page);
  // Public fixture import has no saved presentation history. Establish its
  // idle first frame before testing a subsequent native strike transition.
  const idle = await tick(page, 1, 'first-idle-frame-after-import');
  expect(game(idle).strikeFrame).toBe(-1);
  expect(idle.ui.runtime.previous_snapshot.pending.state.strikeFrame).toBe(-1);
  const first = await space(page, 151, 'first-Space');
  expect(game(first).strikeFrame).toBe(0);
  expect(cue(first, 'fist-punch')).toBeDefined(); expect(player(first, 'fist-punch')).toBeDefined();
  let current = first;
  for (let index = 1; index <= 6; index++) current = await tick(page, 151, `strike-${index}`);
  expect(game(current).strikeFrame).toBe(6);
  soft(cue(current, 'fist-punch')?.paused, 'native Stop at the impact transition').toBe(true);
  expect(cue(current, 'fist-impact')).toBeDefined();
  soft(identity(player(current, 'fist-punch'))).toEqual(identity(player(first, 'fist-punch')));
  await screenshot(page, info, 'fist-impact-stops-punch');
  current = await tick(page, 151, 'miss');
  expect(game(current).strikeFrame).toBe(-1); expect(game(current).playerState).toBe(0);
  expect(game(current).targetState).not.toBe(6);
  current = await space(page, 151, 'second-Space');
  expect(game(current).strikeFrame).toBe(0);
  soft(cue(current, 'fist-punch')?.paused).toBe(false);
  soft(cue(current, 'fist-punch')?.restart_serial).toBe(cue(first, 'fist-punch')?.restart_serial);
  soft(identity(player(current, 'fist-punch')), 'fixed native buffer retains the actual player').toEqual(identity(player(first, 'fist-punch')));
  await screenshot(page, info, 'fist-second-punch-resumes');
  expect(runs.get(page)!.errors).toEqual([]); runs.get(page)!.complete = true;
});

test('fist retains the final gameplay punch when the countdown enters result pause', async ({ page }, info) => {
  test.setTimeout(180_000); await setup(page);
  for (let index = 0; index < 59; index++) {
    const next = await tick(page, 1000, `countdown-${59 - index}`);
    expect(game(next).remainingSeconds).toBe(59 - index);
  }
  const before = await record(page, 'one-second-before-exit');
  expect(game(before).phase).toBe('playing'); expect(game(before).remainingSeconds).toBe(1);
  expect(cue(before, 'fist-punch')).toBeUndefined();
  const terminal = await space(page, 1000, 'final-Space');
  expect(game(terminal).phase).toBe('resultPause'); expect(game(terminal).remainingSeconds).toBe(0);
  expect(game(terminal).strikeFrame).toBe(0); expect(game(terminal).playerState).toBe(3);
  soft(cue(terminal, 'fist-punch'), 'original Play precedes the zero-seconds exit test').toBeDefined();
  soft(player(terminal, 'fist-punch')).toBeDefined();
  await screenshot(page, info, 'fist-last-gameplay-punch');
  const next = await tick(page, 1, 'result-pause-retains-sound');
  soft(identity(player(next, 'fist-punch'))).toEqual(identity(player(terminal, 'fist-punch')));
  expect(game(next).phase).toBe('resultPause');
  expect(runs.get(page)!.errors).toEqual([]); runs.get(page)!.complete = true;
});
