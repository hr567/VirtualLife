// Public checkpoint -> two real Space presses with ordinary held movement.
// No domain or presentation state is injected. Timings are explicit and fixed.
import { expect, test, type Page } from '@playwright/test';
import { readFileSync } from 'node:fs';
import { writeFile } from 'node:fs/promises';
import { diagnostic, freeze, importScenario, open, ready, scenario } from './helpers';
import { png } from './images';
import { compare, pins, unchanged } from './fist-retained-oracle';

type Json = Record<string, any>;
test.use({ viewport: { width: 640, height: 480 }, deviceScaleFactor: 1 });
const soft = expect.configure({ soft: true });
async function read(page: Page): Promise<Json> {
  const value = await page.evaluate(async () => window.__virtualLifeBevy!.inspect!());
  return { ...value, state: JSON.parse(value.domain).state, ui: JSON.parse(value.presentationJson) };
}
const game = (value: Json): Json => value.state.pending.state;

test('second fist hit retains the decoded target until its next timer update', async ({ page }, info) => {
  test.setTimeout(240_000);
  const errors = await open(page); page.on('console', value => { if (value.type() === 'error') errors.push(value.text()); });
  const samples: Json[] = [], inputs: Json[] = [], pixels: Json[] = []; let complete = false;
  async function record(label: string): Promise<Json> { const value = await read(page); samples.push({ label, ...value }); return value; }
  async function tick(frameMs: number, label: string): Promise<Json> {
    const before = await read(page);
    await page.evaluate(frameMs => window.__virtualLifeBevy!.input!({ frameMs }), frameMs);
    await expect.poll(async () => game(await read(page)).clockMs).toBe(game(before).clockMs + frameMs);
    await ready(page); inputs.push({ label, frameMs }); return record(label);
  }
  async function space(label: string): Promise<Json> {
    const before = await read(page);
    await page.evaluate(() => {
      (window as any).__fistRetainedSpace = null;
      window.addEventListener('keydown', event => {
        (window as any).__fistRetainedSpace = { code: event.code, trusted: event.isTrusted, repeat: event.repeat };
        window.__virtualLifeBevy!.input!({ frameMs: 151 });
      }, { capture: true, once: true });
    });
    await page.keyboard.down('Space');
    await expect.poll(async () => game(await read(page)).clockMs).toBe(game(before).clockMs + 151);
    await ready(page); await page.keyboard.up('Space'); await ready(page);
    const event = await page.evaluate(() => (window as any).__fistRetainedSpace);
    expect(event).toEqual({ code: 'Space', trusted: true, repeat: false });
    inputs.push({ label, frameMs: 151, event }); return record(label);
  }
  async function image(label: string, value: Json, frame: 0 | 3): Promise<void> {
    const bytes = await page.locator('#game-canvas').screenshot({ path: info.outputPath(label + '.png') });
    const result = compare(png(bytes), game(value).targetX, frame);
    pixels.push({ label, targetX: game(value).targetX, expectedFrame: frame, ...result });
    await info.attach(label, { body: bytes, contentType: 'image/png' });
    soft(result.mismatches, label + ' original target pixels').toBe(0);
    soft(result.wrongFrameMismatches, label + ' wrong-frame negative control').toBeGreaterThan(0);
  }
  try {
    await freeze(page); await importScenario(page, 'activity-minigame-fist-playing'); await ready(page);
    await page.locator('#game-canvas').focus();
    const entry = await record('unchanged-public-entry');
    const original = JSON.parse(JSON.parse(readFileSync(scenario('activity-minigame-fist-playing'), 'utf8')).payload).state.pending.state;
    expect(original).toMatchObject({ targetFrames: [0, 0, 0, 0], strikeSurfaceFrame: 0 });
    expect(game(entry)).toEqual(original);
    for (let i = 0; i < 49; i++) await tick(51, `approach-${i}`);
    let value = await space('first-Space'); expect(game(value).strikeFrame).toBe(0);
    for (let i = 1; i <= 7; i++) value = await tick(151, `first-strike-${i}`);
    expect([game(value).combo, game(value).targetState, game(value).targetFrame]).toEqual([1, 6, 0]);
    for (let i = 1; i <= 4; i++) value = await tick(101, `first-stunned-${i}`);
    expect(game(value).targetState).toBe(1);
    await page.keyboard.down('ArrowRight'); await ready(page);
    for (let i = 0; i < 30; i++) await tick(1, `move-right-${i}`);
    await page.keyboard.up('ArrowRight'); await ready(page);
    value = await space('second-Space'); expect(game(value).playerX).toBe(318);
    for (let i = 1; i <= 6; i++) value = await tick(151, `second-strike-${i}`);
    expect(game(value).strikeFrame).toBe(6);
    value = await tick(101, 'target-updates-before-hit');
    expect([game(value).targetState, game(value).targetFrame, game(value).strikeFrame]).toEqual([1, 0, 6]);
    value = await tick(50, 'second-hit-at-strict-target-boundary');
    expect([game(value).combo, game(value).targetState, game(value).targetFrame]).toEqual([2, 6, -1]);
    expect(game(value).clockMs - game(value).targetLastTick).toBe(50);
    await image('fist-retained-target-3', value, 3);
    value = await tick(1, 'first-new-target-decode');
    expect([game(value).targetState, game(value).targetFrame]).toEqual([6, 0]);
    await image('fist-new-target-0', value, 0);
    expect(page.url()).toBe('http://127.0.0.1:4173/VirtualLife/');
    expect(await page.title()).toBe('虚拟人生'); expect((await diagnostic(page)).error).toBeNull();
    expect(errors).toEqual([]); unchanged(); complete = true;
  } finally {
    const path = info.outputPath('fist-retained.json');
    await writeFile(path, JSON.stringify({ schema: 'fist-retained-target-v1', samples, inputs, pixels, pins, errors, complete,
      environment: { url: page.url(), title: await page.title(), viewport: page.viewportSize() },
      limits: 'Canvas source-art subset, Visual Studio static call order; no original GUI or physical device claim' },
      (_key, value) => typeof value === 'bigint' ? value.toString() : value, 2));
    await info.attach('fist-retained.json', { path, contentType: 'application/json' });
  }
});
