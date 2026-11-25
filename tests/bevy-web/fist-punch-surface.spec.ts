// Public checkpoint -> two real Space presses with ordinary held movement.
// No domain or presentation state is injected. Timings are explicit and fixed.
import { expect, test, type Page } from '@playwright/test';
import { readFileSync } from 'node:fs';
import { writeFile } from 'node:fs/promises';
import { diagnostic, freeze, importScenario, open, ready, scenario } from './helpers';
import { png } from './images';
import { compare, pins, unchanged } from './fist-punch-surface-oracle';

type Json = Record<string, any>;
test.use({ viewport: { width: 640, height: 480 }, deviceScaleFactor: 1 });
const soft = expect.configure({ soft: true });
async function read(page: Page): Promise<Json> {
  const value = await page.evaluate(async () => window.__virtualLifeBevy!.inspect!());
  return { ...value, state: JSON.parse(value.domain).state, ui: JSON.parse(value.presentationJson) };
}
const game = (value: Json): Json => value.state.pending.state;

test('fast second punch retains its decoded frame seven until the strict deadline', async ({ page }, info) => {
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
  async function space(label: string,ms:number): Promise<Json> {
    const before = await read(page);
    await page.evaluate(ms => {
      (window as any).__fistRetainedSpace = null;
      window.addEventListener('keydown', event => {
        (window as any).__fistRetainedSpace = { code: event.code, trusted: event.isTrusted, repeat: event.repeat };
        window.__virtualLifeBevy!.input!({ frameMs: ms });
      }, { capture: true, once: true });
    },ms);
    await page.keyboard.down('Space');
    await expect.poll(async () => game(await read(page)).clockMs).toBe(game(before).clockMs + ms);
    await ready(page); await page.keyboard.up('Space'); await ready(page);
    const event = await page.evaluate(() => (window as any).__fistRetainedSpace);
    expect(event).toEqual({ code: 'Space', trusted: true, repeat: false });
    inputs.push({ label, frameMs: ms, event }); return record(label);
  }
  async function image(label: string, value: Json, frame: 0 | 7): Promise<void> {
    const bytes = await page.locator('#game-canvas').screenshot({ path: info.outputPath(label + '.png') });
    const result = compare(png(bytes), game(value).playerX, frame);
    pixels.push({ label, playerX: game(value).playerX, expectedFrame: frame, ...result });
    await info.attach(label, { body: bytes, contentType: 'image/png' });
    soft(result.mismatches, label + ' original target pixels').toBe(0);
    soft(result.wrongFrameMismatches, label + ' wrong-frame negative control').toBeGreaterThan(0);
  }
  try {
    await freeze(page); await importScenario(page, 'activity-minigame-fist-playing'); await ready(page);
    await page.locator('#game-canvas').focus();
    const entry = await record('unchanged-public-entry');
    const original = JSON.parse(JSON.parse(readFileSync(scenario('activity-minigame-fist-playing'), 'utf8')).payload).state.pending.state;
    const { targetFrames: _cache, strikeSurfaceFrame: _punchCache, ...legacyFields } = game(entry);
    expect(legacyFields).toEqual(original);

    let value=await space('first-punch',151);expect(game(value).strikeFrame).toBe(0);await image('first-punch-0',value,0);
    for(let i=1;i<=7;i++)value=await tick(151,'first-strike-'+i);
    expect([game(value).playerState,game(value).strikeFrame,game(value).misses]).toEqual([0,-1,1]);
    value=await space('immediate-second-punch',1);expect([game(value).playerState,game(value).strikeFrame]).toEqual([3,-1]);
    await image('second-punch-retained-7',value,7);
    value=await tick(149,'strict-150ms-deadline');expect(game(value).strikeFrame).toBe(-1);await image('strict-retained-7',value,7);
    value=await tick(1,'next-actual-punch-decode');expect(game(value).strikeFrame).toBe(0);await image('newly-decoded-0',value,0);
    expect(page.url()).toBe('http://127.0.0.1:4173/VirtualLife/');
    expect(await page.title()).toBe('虚拟人生'); expect((await diagnostic(page)).error).toBeNull();
    expect(errors).toEqual([]); unchanged(); complete = true;
  } finally {
    const path = info.outputPath('fist-punch-surface.json');
    await writeFile(path, JSON.stringify({ schema: 'fist-punch-surface-v1', samples, inputs, pixels, pins, errors, complete,
      environment: { url: page.url(), title: await page.title(), viewport: page.viewportSize() },
      limits: 'Canvas source-art subset, Visual Studio static call order; no original GUI or physical device claim' },
      (_key, value) => typeof value === 'bigint' ? value.toString() : value, 2));
    await info.attach('fist-punch-surface.json', { path, contentType: 'application/json' });
  }
});
