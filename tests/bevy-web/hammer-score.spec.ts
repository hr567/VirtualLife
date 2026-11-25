// Unchanged public playing checkpoint; genuine numeric keys and explicit times.
import { expect, test, type Page } from '@playwright/test';
import { readFileSync } from 'node:fs';
import { writeFile } from 'node:fs/promises';
import { diagnostic, freeze, importScenario, open, ready, scenario } from './helpers';
import { png } from './images';
import { compare, pins, unchanged } from './hammer-score-oracle';

type Json = Record<string, any>;
const soft = expect.configure({ soft: true });
test.use({ viewport: { width: 640, height: 480 }, deviceScaleFactor: 1 });
async function read(page: Page): Promise<Json> {
  const value = await page.evaluate(async () => window.__virtualLifeBevy!.inspect!());
  return { ...value, state: JSON.parse(value.domain).state, ui: JSON.parse(value.presentationJson) };
}
const game = (v: Json): Json => v.state.pending.state;

test('a repeated earned hammer score retains its last source row until the next strict decode', async ({ page }, info) => {
  test.setTimeout(600_000); const errors = await open(page);
  page.on('console', message => { if (message.type() === 'error') errors.push(message.text()); });
  const samples: Json[] = [], inputs: Json[] = [], pixels: Json[] = []; let complete = false, clockMs = 0, targetIndex = -1;
  async function record(label: string): Promise<Json> { const value = await read(page); samples.push({ label, ...value }); return value; }
  async function tick(ms: number, label: string): Promise<Json> {
    await ready(page); clockMs += ms;
    await page.evaluate(async ({ frameMs, expected }) => {
      const api = window.__virtualLifeBevy!; api.input!({ frameMs });
      for (let frame = 0; frame < 300; frame++) {
        await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
        if (!api.diagnostics.loading && (api.diagnostics.snapshot.pending as any)?.state?.clockMs === expected) return;
      }
      throw Error('Hammer score route did not consume the requested time step');
    }, { frameMs: ms, expected: clockMs });
    inputs.push({ label, frameMs: ms }); return record(label);
  }
  async function key(code: string, label: string): Promise<Json> {
    await page.evaluate(() => { (window as any).__hammerKey = null; window.addEventListener('keydown', event => {
      (window as any).__hammerKey = { code: event.code, trusted: event.isTrusted, repeat: event.repeat };
    }, { once: true, capture: true }); });
    await page.keyboard.down(code); await ready(page); await page.keyboard.up(code); await ready(page);
    const event = await page.evaluate(() => (window as any).__hammerKey);
    expect(event).toEqual({ code, trusted: true, repeat: false }); inputs.push({ label, event });
    const value = await record(label); expect(game(value).clockMs).toBe(clockMs); return value;
  }
  async function image(label: string, row: 0 | 1): Promise<void> {
    const before = await read(page), bytes = await page.locator('#game-canvas').screenshot({ path: info.outputPath(label + '.png') });
    const after = await read(page); expect(after.domain).toBe(before.domain);
    const result = compare(png(bytes), game(before).targets[targetIndex], row); pixels.push({ label, row, ...result });
    await info.attach(label, { body: bytes, contentType: 'image/png' });
    soft(result.mismatches, label + ' original score source pixels').toBe(0);
    soft(result.wrongRowMismatches, label + ' wrong-row negative control').toBe(result.points);
  }
  try {
    await freeze(page); await importScenario(page, 'hammer-public'); await ready(page); await page.locator('#game-canvas').focus();
    const original = JSON.parse(JSON.parse(readFileSync(scenario('hammer-public'), 'utf8')).payload).state;
    let value = await record('unchanged-public-playing'); expect(game(value)).toEqual(original.pending.state); expect(value.state.rng).toEqual(original.rng);
    expect(game(value).phase).toBe('playing'); clockMs = game(value).clockMs;
    let iteration = 0, firstScored = false, previousAnimationFinished = false, repeated = false;
    while (game(value).clockMs - game(value).startedAt < 44_000 && !repeated) {
      value = await tick(17, 'playing-' + iteration++);
      if (targetIndex < 0) targetIndex = game(value).targets.findIndex((t: Json) => t.phase === 2 && t.kind !== 2);
      if (targetIndex < 0) continue;
      const target = game(value).targets[targetIndex];
      if (firstScored && target.scoreFrame === null) previousAnimationFinished = true;
      if (target.phase !== 2 || target.kind === 2 || (firstScored && !previousAnimationFinished)) continue;
      const scoreBefore = game(value).score;
      if (!firstScored) {
        const before = value;
        value = await key('Digit' + (targetIndex + 1), 'ignored-number-row');
        expect(value.domain).toBe(before.domain);
      }
      while (game(value).targets[targetIndex].phase === 2) {
        value = await key('Numpad' + (targetIndex + 1), 'strike-' + iteration + '-' + game(value).targets[targetIndex].hits);
        expect(game(value).pointer).toEqual([target.x + 38, target.y - 28]);
      }
      expect(game(value).score).toBeGreaterThan(scoreBefore); expect(game(value).targets[targetIndex].scoreFrame).toBe(0);
      if (firstScored) repeated = true; else firstScored = true;
    }
    expect(repeated, 'same hole earns a second score after its previous animation finished').toBe(true);
    await page.mouse.move(103, 60); await ready(page); inputs.push({ label: 'move-pointer-away', mouse: [103, 60] }); await record('repeated-score-pointer-away');
    await image('repeated-score-retained-row', 1);
    value = await tick(50, 'exact-fifty-ms'); expect(game(value).targets[targetIndex].scoreFrame).toBe(0); await image('strict-score-row', 1);
    value = await tick(1, 'first-score-decode'); expect(game(value).targets[targetIndex].scoreFrame).toBe(1); await image('score-frame-one', 1);
    value = await tick(51, 'second-score-decode'); expect(game(value).targets[targetIndex].scoreFrame).toBe(2); await image('score-frame-two', 0);
    expect(page.url()).toBe('http://127.0.0.1:4173/VirtualLife/'); expect(await page.title()).toBe('虚拟人生');
    expect((await diagnostic(page)).error).toBeNull(); expect(errors).toEqual([]); unchanged(); complete = true;
  } finally {
    const path = info.outputPath('hammer-score.json');
    await writeFile(path, JSON.stringify({ schema: 'hammer-score-v1', targetIndex, samples, inputs, pixels, pins, errors, complete,
      identity: { url: page.url(), title: await page.title(), viewport: page.viewportSize(), renderer: await page.locator('#game-canvas').getAttribute('data-renderer') },
      limits: 'Public checkpoint and trusted keys with manual time; original BMP source RGB and static PE cropping, no original GUI or historical device claim',
    }, (_k, v) => typeof v === 'bigint' ? v.toString() : v, 2));
    await info.attach('hammer-score.json', { path, contentType: 'application/json' });
  }
});
