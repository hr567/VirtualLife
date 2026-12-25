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

async function record(page: Page, label: string): Promise<Json> {
  const value = await reading(page);
  runs.get(page)!.samples.push({ label, ...value });
  return value;
}
async function tick(page: Page, frameMs: number, label: string): Promise<Json> {
  const before = await reading(page);
  await page.evaluate(frameMs => window.__virtualLifeBevy!.input!({ frameMs }), frameMs);
  if (frameMs > 0) await expect.poll(async () => (await reading(page)).ui.time_ms).toBe(before.ui.time_ms + frameMs);
  await ready(page);
  return record(page, label);
}
async function screenshot(page: Page, info: TestInfo, name: string): Promise<void> {
  const bytes = await page.locator('#game-canvas').screenshot({ path: info.outputPath(`${name}.png`) });
  const image = png(bytes);
  expect([image.width, image.height]).toEqual([640, 480]);
  expect(image.rgba.some((v, i) => i % 4 !== 3 && v !== 0)).toBe(true);
  await info.attach(name, { body: bytes, contentType: 'image/png' });
}
async function setup(page: Page, sourceName = 'activity-minigame-fire-ready'): Promise<void> {
  const paths = [scenario(sourceName), 'tests/fixtures/original-fire-terminal.json'];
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
  const path = info.outputPath('fire-terminal.json');
  await writeFile(path, JSON.stringify({ schema: 'fire-terminal-v1', ...run, sourcesAfter,
    identity: { url: page.url(), title: await page.title(), viewport: page.viewportSize(), renderer: await page.locator('#game-canvas').getAttribute('data-renderer') },
    limitation: 'Manual clock with explicit dispatch steps; playback identity and submitted final-frame state, no continuous physical audio claim',
    errorsFromRunner: info.errors.map(error => error.message) }, (_key, item) => typeof item === 'bigint' ? item.toString() : item, 2));
  await info.attach('fire-terminal.json', { path, contentType: 'application/json' });
});



test('fire submits failure frame 33 before its module exits',async({page},info)=>{
  test.setTimeout(240_000);await setup(page,'activity-minigame-fire-ready');
  await page.keyboard.down('Enter');await ready(page);await page.keyboard.up('Enter');await ready(page);
  let value=await record(page,'trusted-enter-start');expect(game(value).phase).toBe('playing');
  value=await tick(page,20500-(game(value).clockMs-game(value).startedAt),'exact-deadline');expect(game(value).failed).toBe(false);
  value=await tick(page,1,'strict-timeout');expect(game(value).failed).toBe(true);
  value=await tick(page,1001,'actor-hold-expires');expect(game(value).actorType).toBe(1);
  value=await tick(page,500,'failure-animation-entry');expect(game(value).lossAnimation).toBe(true);
  for(let i=0;i<12;i++)value=await tick(page,41,'failure-animation-'+i);
  value=await tick(page,1,'banner-entry');expect(game(value).lossBanner).toBe(true);expect(game(value).lossFrame).toBe(0);
  for(let i=1;i<=32;i++)value=await tick(page,31,'loss-frame-'+i);
  expect(game(value).lossFrame).toBe(32);await screenshot(page,info,'fire-loss-32');
  value=await tick(page,31,'loss-final-submission');expect(value.state.pending?.game).not.toBe('fire');
  soft(value.ui.runtime.sequence?.cues[0]?.kind).toBe('fire-loss-frame');
  const final=value.ui.runtime.sequence?.cues[0];if(final?.kind==='fire-loss-frame')soft(final.data.snapshot.pending.state.lossFrame).toBe(33);
  await screenshot(page,info,'fire-loss-final');const settled=value.domain;
  value=await tick(page,0,'zero-time-final-observation');soft(value.domain).toBe(settled);
  value=await tick(page,1,'final-release');soft(value.domain).toBe(settled);
  soft(value.ui.runtime.sequence?.cues[0]?.kind).not.toBe('fire-loss-frame');
  soft(value.ui.runtime.one_shots.some((s:Json)=>s.id.startsWith('fire-'))).toBe(false);
  expect(runs.get(page)!.errors).toEqual([]);runs.get(page)!.complete=true;
});
