// Controlled original-vector suffixes, real file import and real pointer input.
// Browser plugin unavailable. The test clock advances ordinary production ticks;
// it never injects a phase, sprite ordinal, result, RNG or presentation object.
import { expect, test, type Page, type TestInfo } from '@playwright/test';
import { writeFile } from 'node:fs/promises';
import { control, diagnostic, freeze, open, ready } from './helpers';
import { png, type Pixels } from './images';
import { BACKGROUND, LOSS, WIN, bundle, difference, hoverWitness, lossWitness, native,
  paletteEvidence, rectangle, sha, sourcePins, unchangedInputs, vectors, winBackground,
  type Json, type Witness } from './final-ending-oracle';

const soft = expect.configure({ soft: true });
type Mode = 'loss' | 'win';
interface Reading { domain: string; presentationJson: string; ui: Json; cue: Json | null;
  audio: Json[]; audioStops: Json[]; contexts: Json[]; diagnostic: Json; observedAt: number }
interface Run { mode: Mode; stage: string; complete: boolean; domain?: string; errors: string[];
  operations: Json[]; samples: Json[]; comparisons: Json[]; limitations: string[]; audioBaseline?: Json;
  terminalAudio?: Json; entry?: Json }
const runs = new WeakMap<Page, Run>();
const fullScreen = rectangle(0, 0, 640, 480);
const text = (value: unknown): string => JSON.stringify(value, null, 2);
const canonical = (value: unknown): string => JSON.stringify(value, (_key, item) =>
  item && !Array.isArray(item) && typeof item === 'object' ?
    Object.fromEntries(Object.keys(item).sort().map(key => [key, item[key]])) : item);
test.use({ viewport: { width: 640, height: 482 }, deviceScaleFactor: 1 });
test.afterEach(async ({ page }, info) => {
  const run = runs.get(page); if (!run) return;
  const closure = !page.isClosed() ? await raw(page).catch(() => null) : null;
  const report = { schema: 'audit39-final-ending-v1', browserAvailability: 'Browser plugin unavailable',
    ...run, sourcePins, paletteEvidence, closure, runnerErrors: info.errors.map(error => error.message),
    identity: !page.isClosed() ? { url: page.url(), title: await page.title(),
      renderer: await page.locator('#game-canvas').getAttribute('data-renderer') } : null };
  const file = info.outputPath('final-ending.json'); await writeFile(file, text(report));
  await info.attach('final-ending.json', { path: file, contentType: 'application/json' });
  if (!run.complete && !page.isClosed()) {
    const file = info.outputPath('stopped-actual.png');
    await page.locator('#game-canvas').screenshot({ path: file }).then(async () =>
      info.attach('stopped-actual.png', { path: file, contentType: 'image/png' })).catch(() => undefined);
  }
});
async function raw(page: Page): Promise<Reading> {
  const value = await page.evaluate(async () => {
    const result = await window.__virtualLifeBevy!.inspect!() as unknown as {
      domain: string; presentationJson: string; audio: Json[]; audioStops: Json[] };
    const contexts = (globalThis as unknown as Record<symbol, Set<AudioContext>>)[Symbol.for('virtual-life-bevy.audio-contexts')];
    return { domain: result.domain, presentationJson: result.presentationJson, audio: result.audio,
      audioStops: result.audioStops, contexts: Array.from(contexts ?? [], (context, index) =>
        ({ index, state: context.state, timeMs: context.currentTime * 1000 })),
      diagnostic: window.__virtualLifeBevy!.diagnostics, observedAt: performance.now() };
  });
  const ui = JSON.parse(value.presentationJson); return { ...value, ui, cue: ui.runtime.sequence?.cues[0] ?? null };
}
async function move(page: Page, x: number, y: number): Promise<void> {
  const box = await page.locator('#game-canvas').boundingBox(); expect(box && [box.width, box.height]).toEqual([640, 480]);
  await page.mouse.move(box!.x + x, box!.y + y); await ready(page);
}
async function tick(page: Page, milliseconds: number, label: string): Promise<Reading> {
  expect(milliseconds).toBeGreaterThan(0); const before = await raw(page), run = runs.get(page)!;
  await ready(page); await page.evaluate(frameMs => window.__virtualLifeBevy!.input!({ frameMs }), milliseconds);
  await ready(page); const after = await raw(page);
  run.operations.push({ label, milliseconds, before, after });
  if (run.domain) soft(after.domain, label + ': presentation preserves the complete terminal domain/RNG').toBe(run.domain);
  return after;
}
async function capture(page: Page, info: TestInfo, label: string): Promise<{ pixels: Pixels; reading: Reading }> {
  const run = runs.get(page)!, reading = await raw(page), file = info.outputPath(label + '.png');
  const bytes = await page.locator('#game-canvas').screenshot({ path: file }), pixels = png(bytes);
  expect([pixels.width, pixels.height]).toEqual([640, 480]); const after = await raw(page);
  soft(after.domain, label + ': screenshot did not advance the domain').toBe(reading.domain);
  soft(after.cue?.kind).toBe(reading.cue?.kind); soft(after.cue?.frame).toBe(reading.cue?.frame);
  run.samples.push({ label, pngSha256: sha(bytes), rgbaSha256: sha(pixels.rgba), reading, after });
  await info.attach(label + '.png', { path: file, contentType: 'image/png' }); return { pixels, reading };
}
function compare(page: Page, label: string, actual: Pixels, expected: Pixels, mask: Uint8Array, equal = true): void {
  const result = difference(actual, expected, mask); runs.get(page)!.comparisons.push({ label, equal, ...result });
  if (equal) soft(result.mismatched, label + ': exact predeclared RGB witness').toBe(0);
  else soft(result.mismatched, label + ': source-bound frames remain distinguishable').toBeGreaterThan(0);
}
function original(page: Page, label: string, actual: Pixels, expected: Witness): void {
  runs.get(page)!.comparisons.push({ label: label + '-source', resource: expected.resource, frame: expected.frame,
    round: expected.round, count: expected.count, maskSha256: expected.maskSha256 });
  compare(page, label, actual, expected.pixels, expected.mask);
}
function sourceChecks(mode: Mode): Json {
  expect(bundle.formatVersion).toBe(1); expect(native.source.sha256).toBe(vectors.sourceSha256);
  const row = bundle.cases[mode], sequence = mode === 'loss' ? 2 : 3, vector = vectors.sequences[sequence];
  expect(row.nativeSequence).toBe(sequence); expect(row.nativeFrameCount).toBe(mode === 'loss' ? 273 : 1260);
  expect(row.initialGraftPaths).toEqual(['/hostActivity/game', '/pending/state', '/rng']);
  const normalized = JSON.parse(row.normalizedOwnerPayload).state, initial = JSON.parse(row.initialPayload).state;
  const rawSource = JSON.parse(bundle.source.rawText).state;
  expect(rawSource.blockers).toEqual(['fortune_records_32_33_37_uninitialized_original_memory',
    'final_bonus_cards_37_and_above_overwrite_original_heap_pointers', 'original_event_nonadvancing_opcode_zero']);
  expect(normalized).toEqual({ ...rawSource, blockers: [] });
  const unaffected = structuredClone(initial);
  unaffected.hostActivity.game = normalized.hostActivity.game; unaffected.pending.state = normalized.pending.state;
  unaffected.rng = normalized.rng; expect(unaffected).toEqual(normalized);
  expect(initial.pending.state).toEqual(initial.hostActivity.game); expect(initial.hostActivity.game.finished).toBe(false);
  expect(row.initialInput.nativeOverrides).toEqual(vector.initial); expect(row.initialInput.seed).toBe(vector.seed);
  for (const entry of [row.browserEntry, row.penultimate]) {
    expect(sha(entry.payload)).toBe(entry.sha256); expect(sha(entry.envelopeText)).toBe(entry.envelopeSha256);
    expect(JSON.parse(entry.envelopeText)).toEqual(entry.envelope);
    expect(entry.envelope).toMatchObject({ format: 'virtual-life-bevy-save', version: 1, payload: entry.payload, checksum: entry.sha256 });
    expect(entry.envelope.presentation).toBeUndefined(); const saved = JSON.parse(entry.payload).state;
    expect(saved.presentation).toBeUndefined(); expect(saved.pending.state).toEqual(saved.hostActivity.game);
    expect(saved.rng).toEqual(entry.rng); expect(sha(canonical(saved.hostActivity.game))).toBe(entry.gameSha256);
    expect([saved.lastSeq, saved.revision]).toEqual([entry.lastSeq, entry.revision]);
  }
  expect(row.browserEntry.warmupFrames).toHaveLength(8);
  for (const [offset, frame] of (row.browserEntry.warmupFrames as Json[]).entries()) {
    expect(frame.nativeFrameIndex).toBe(row.browserEntry.nativeFrameIndex + offset + 1);
    expect(frame.elapsedMs).toBe(17); expect(frame.after).toEqual(vector.frames[frame.nativeFrameIndex].after);
    expect(vector.frames[frame.nativeFrameIndex].action).toBeUndefined();
  }
  expect(row.terminal.nativeInput).toEqual({ elapsedMs: 17 });
  expect(row.terminal.nativeAfter).toEqual(vector.frames[row.terminal.nativeFrameIndex].after);
  expect(sha(row.terminal.expectedDomainPayload)).toBe(row.terminal.expectedDomainSha256);
  expect(row.terminal.rng).toEqual(row.penultimate.rng);
  return row;
}
async function importEntry(page: Page, info: TestInfo, mode: Mode, row: Json): Promise<Reading> {
  const run = runs.get(page)!, entry = row.browserEntry;
  run.errors.push(...await open(page)); page.on('console', message => { if (message.type() === 'error') run.errors.push(message.text()); });
  await expect(page.locator('#game-canvas')).toHaveAttribute('data-renderer', 'webgpu');
  expect(new URL(page.url()).hostname).toBe('127.0.0.1'); expect(new URL(page.url()).pathname).toBe('/VirtualLife/');
  expect(await page.evaluate(() => devicePixelRatio)).toBe(1);
  await freeze(page); await control(page, '继续游戏'); await control(page, '选择槽位 1');
  const chooser = page.waitForEvent('filechooser'); await control(page, '导入 .n2');
  await (await chooser).setFiles({ name: `final-ending-${mode}.vlsave.json`, mimeType: 'application/json', buffer: Buffer.from(entry.envelopeText) });
  await expect.poll(async () => (await diagnostic(page)).screen).toBe('Game'); await ready(page);
  const imported = await raw(page); expect(imported.domain, 'The entire controlled envelope is imported unchanged').toBe(entry.payload);
  expect(imported.cue).toBeNull(); run.entry = { payloadSha256: entry.sha256, envelopeSha256: entry.envelopeSha256,
    nativeFrameIndex: entry.nativeFrameIndex, provenance: row.provenance, input: row.initialInput,
    domainReferenceScope: row.terminal.domainReferenceScope };
  await info.attach('unchanged-import-envelope.json', { body: entry.envelopeText, contentType: 'application/json' });
  const card = imported.diagnostic.controls.find((item: Json) => item.id === 'final-card-0');
  expect(card).toBeDefined(); expect(card.bounds).toEqual({ x: 29, y: 392, width: 48, height: 60 });
  expect(card.enabled, 'Native click is disabled during terminal combat; hover remains allowed').toBe(false);
  await move(page, 40, 410); const hovered = await raw(page);
  soft(hovered.ui.hover, 'Real disabled-card pointer hit supplies original hover').toBe('final-card-0');
  expect(hovered.domain).toBe(entry.payload);
  for (const frame of row.browserEntry.warmupFrames as Json[]) {
    const value = await tick(page, frame.elapsedMs, 'native-warmup-' + frame.nativeFrameIndex), saved = JSON.parse(value.domain).state;
    const actual = saved.hostActivity.game; expect(actual).toBeDefined();
    for (const [field, expected] of Object.entries(frame.after)) expect(field === 'rngState' ? saved.rng.state :
      field === 'rngDraws' ? saved.rng.draws : actual[field], 'Native warmup ' + frame.nativeFrameIndex + ': ' + field).toEqual(expected);
  }
  const penultimate = await raw(page);
  const expected = JSON.parse(row.penultimate.payload);
  const observed = JSON.parse(penultimate.domain);
  // The historical entrypoint predates the recorded combat health and item HUD.
  const previous = row.browserEntry.warmupFrames.at(-2).after;
  for (const game of [expected.state.pending.state, expected.state.hostActivity.game]) {
    game.drawnCombat.health = {
      playerHp: previous.displayedHp, enemyHp: previous.displayedEnemyHp,
      playerDelta: previous.hpTextY > 300 && previous.hpDelta !== 0 ? previous.hpDelta : null,
      enemyDamage: previous.enemyTextY > 0 ? previous.enemyHpDelta : null,
    };
    game.drawnCombat.itemHud = { arrows: [null, null], preview: null };
  }
  expect(observed.checksum).toBe(sha(JSON.stringify(observed.state)));
  expected.checksum = observed.checksum;
  expect(observed).toEqual(expected);
  soft(penultimate.ui.profile._finalCardClocks?.hover[0].frame, 'Eight genuine display ticks advance the visible hover').toBe(1);
  soft(penultimate.ui.hover).toBe('final-card-0');
  run.operations.push({ label: 'penultimate-actual-submission', reading: penultimate });
  run.audioBaseline = penultimate.audio.find(item => item.id === 'final-music');
  soft(run.audioBaseline, 'A real looping final-music player exists before the terminal tick').toBeDefined();
  return penultimate;
}
function barrier(page: Page, value: Reading, frame: number): void {
  const run = runs.get(page)!; soft(value.domain).toBe(run.domain);
  soft(value.cue?.kind, 'Native final submission owns the visible scene').toBe('final-battle-ending');
  soft(value.cue?.frame).toBe(frame); soft(value.diagnostic.screen).toBe('Game');
  soft(value.diagnostic.controls, 'Ending controls are not exposed before native cleanup').toEqual([]);
  if (run.audioBaseline) {
    const music = value.audio.find(item => item.id === 'final-music');
    soft(music, 'Final music remains owned throughout palette/terminal submissions').toBeDefined();
    if (music) soft([music.entity, music.serial, music.originMs]).toEqual([
      run.audioBaseline.entity, run.audioBaseline.serial, run.audioBaseline.originMs]);
  }
}
function retainedMetadata(value: Reading, mode: Mode, beforeClocks: Json): void {
  const owned = value.cue?.final_ending, resource = mode === 'loss' ? LOSS : WIN;
  const front = owned?.front, back = owned?.back;
  soft(front?.sprites?.find((sprite: Json) => sprite.resource_id === resource)?.frame).toBe(mode === 'loss' ? 23 : 61);
  soft(back?.sprites?.find((sprite: Json) => sprite.resource_id === resource)?.frame).toBe(mode === 'loss' ? 24 : 62);
  soft(back?.sprites?.find((sprite: Json) => sprite.resource_id === BACKGROUND)?.frame).toBe(mode === 'loss' ? 2 : 1);
  for (const frame of [front, back]) {
    soft(frame?.controls).toEqual([]); soft(frame?.tick ?? null).toBeNull();
    soft(frame?.sprites?.some((sprite: Json) => sprite.playback != null)).toBe(false);
    const cursor = frame?.sprites?.find((sprite: Json) => sprite.id === 'shell-cursor');
    soft(cursor && [cursor.x, cursor.y], 'Both retained submitted images own their latched cursor').toEqual([40, 410]);
  }
  soft(owned?.pointer).toEqual([40, 410]); soft(owned?.hover).toBe('final-card-0');
  const clocks = value.ui.profile._finalCardClocks;
  soft(clocks?.clock).toBe(beforeClocks.clock + 17);
  soft(clocks?.hover).toEqual(beforeClocks.hover);
}
async function blockedInput(page: Page, info: TestInfo, frozen: { pixels: Pixels; reading: Reading }): Promise<void> {
  const run = runs.get(page)!, before = await raw(page); run.stage = 'frozen-front-real-input';
  await move(page, 620, 470); await page.mouse.down();
  await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
  const held = await capture(page, info, 'loss-red1-pointer-held');
  compare(page, 'pointer-down-cannot-redraw-frozen-front', held.pixels, frozen.pixels, fullScreen);
  await page.mouse.up();
  for (const key of ['F6', 'F10']) await page.keyboard.press(key);
  await ready(page); const released = await capture(page, info, 'loss-red1-pointer-released-and-keys');
  compare(page, 'pointer-release-and-keys-cannot-redraw-frozen-front', released.pixels, frozen.pixels, fullScreen);
  soft(released.reading.domain).toBe(before.domain); soft(released.reading.ui.profile._finalCardClocks).toEqual(before.ui.profile._finalCardClocks);
  barrier(page, released.reading, 1);
  run.operations.push({ label: 'real-pointer-and-blocked-keys', pointer: [620, 470], keys: ['F6', 'F10'], before, after: released.reading });
}
async function cleanup(page: Page, info: TestInfo, terminal: Reading): Promise<void> {
  const run = runs.get(page)!; run.stage = 'cleanup-and-dispose';
  const submissions = await page.evaluateHandle(() => {
    const prototype = window.__gpuFrames;
    const put = prototype.submit;
    const counts: number[] = [];
    let current = -1;
    prototype.submit = function (data, ...args: number[]) {
      if (data.width === 640 && data.height === 480) {
        if (current === -1) {
          current = counts.length;
          counts.push(0);
          queueMicrotask(() => { current = -1; });
        }
        counts[current]!++;
      }
      Reflect.apply(put, this, [data, ...args]);
    };
    return { counts, stop: () => { prototype.submit = put; } };
  });
  const value = await tick(page, 1, 'one-positive-cleanup-pass');
  await ready(page);
  const counts = await submissions.evaluate(log => { log.stop(); return log.counts; });
  await submissions.dispose();
  expect(counts.length).toBeGreaterThan(0);
  expect(counts.every(count => count === 1)).toBe(true);
  soft(value.cue?.kind).not.toBe('final-battle-ending');
  soft(value.audio.filter(item => item.id.startsWith('final-'))).toEqual([]);
  soft(value.ui.runtime.one_shots.filter((item: Json) => item.id.startsWith('final-'))).toEqual([]);
  soft(value.diagnostic.controls.some((item: Json) => item.id.startsWith('ending-'))).toBe(true);
  await capture(page, info, 'ending-after-final-cleanup');
  if (run.audioBaseline) {
    const baseline = run.audioBaseline;
    const stops = value.audioStops.filter(item => item.id === baseline.id && item.entity === baseline.entity && item.serial === baseline.serial);
    soft(stops, 'The retained music player is destroyed exactly once at cleanup').toHaveLength(1);
    if (stops[0]) soft(stops[0].reason).toBe('scene-removed');
  }
  for (const live of terminal.audio.filter(item => item.id.startsWith('final-'))) {
    const stopped = value.audioStops.filter(item => item.id === live.id && item.entity === live.entity && item.serial === live.serial);
    soft(stopped, live.id + ': an extant terminal player is released once').toHaveLength(1);
  }
  run.domain = undefined;
  const ending = await tick(page, 1, 'first-ordinary-ending-tick');
  soft(ending.domain, 'Only the next ordinary update advances Ending').not.toBe(value.domain);
  soft(JSON.parse(ending.domain).state.rng).toEqual(JSON.parse(value.domain).state.rng);
  soft(ending.audio.filter(item => item.id.startsWith('final-'))).toEqual([]);
  soft(ending.ui.runtime.one_shots.filter((item: Json) => item.id.startsWith('final-'))).toEqual([]);
}

for (const mode of ['loss', 'win'] as const) test(`final ${mode} retains the native terminal surfaces and hands off to the ending without extra submissions`, async ({ page }, info) => {
  const run: Run = { mode, stage: 'source-preconditions', complete: false, errors: [], operations: [], samples: [], comparisons: [],
    limitations: ['Controlled vector-derived suffix, not a public natural full-life route.',
      'Absolute pixels are original FLC index witnesses under an independently parsed native display palette; historical GDI glyphs and constructor maps are not inferred.',
      'The one-submit terminal barrier is a browser presentation adaptation, not a measured native dwell time.',
      'Manual presentation time does not freeze AudioContext time; real buffer natural completion is distinguished from cleanup. Physical audio and monitor refresh are not measured.'] };
  runs.set(page, run); const row = sourceChecks(mode);
  run.stage = 'unchanged-entry-and-native-warmup'; const before = await importEntry(page, info, mode, row);
  const prior = await capture(page, info, 'penultimate-actual-front');
  original(page, 'penultimate-hover-source-frame1', prior.pixels, hoverWitness(mode));
  if (mode === 'loss') original(page, 'penultimate-bosswin23', prior.pixels, lossWitness(23));
  else original(page, 'penultimate-background0', prior.pixels, winBackground(0));
  run.stage = 'original-terminal17ms'; const first = await tick(page, 17, 'original-terminal17ms');
  soft(first.domain, 'Domain settlement is immediate and otherwise unchanged').toBe(row.terminal.expectedDomainPayload);
  run.domain = row.terminal.expectedDomainPayload;
  soft(JSON.parse(first.domain).state.rng).toEqual(row.terminal.rng);
  retainedMetadata(first, mode, before.ui.profile._finalCardClocks);
  const cueId = 'final-cue-' + (mode === 'loss' ? 'install/sound/f0/f0sb02.wav' : 'install/sound/f0/f0sd04.wav');
  run.terminalAudio = first.audio.find(item => item.id === cueId);
  soft(run.terminalAudio, 'The genuine terminal Play has a real device player').toBeDefined();
  let terminal: Reading, terminalPixels: Pixels;
  if (mode === 'loss') {
    barrier(page, first, 1); const red1 = await capture(page, info, 'loss-red1-prior-front');
    original(page, 'loss-red1-bosswin23', red1.pixels, lossWitness(23, 1));
    compare(page, 'red1-is-not-terminal-bosswin24', red1.pixels, lossWitness(24, 1).pixels, lossWitness(24, 1).mask, false);
    await blockedInput(page, info, red1);
    const clocks = first.ui.profile._finalCardClocks; let at = 0;
    for (const [next, round] of [[9, 1], [10, 2], [419, 42], [420, 43], [819, 82], [820, 83], [829, 83]] as const) {
      run.stage = 'loss-red-' + next; const value = await tick(page, next - at, 'red-boundary-' + next); at = next;
      barrier(page, value, round); soft(value.ui.profile._finalCardClocks).toEqual(clocks);
      const sample = await capture(page, info, 'loss-red-at' + next + '-round' + round);
      original(page, 'loss-prior-frame-at' + next, sample.pixels, lossWitness(23, round));
    }
    terminal = await tick(page, 1, 'red-final-wait830-terminal24'); barrier(page, terminal, 84);
    const submitted = await capture(page, info, 'loss-terminal24-after830');
    terminalPixels = submitted.pixels;
    original(page, 'loss-terminal-bosswin24-red83', submitted.pixels, lossWitness(24, 83));
    compare(page, 'red83-terminal-differs-from-prior', submitted.pixels, lossWitness(23, 83).pixels, lossWitness(23, 83).mask, false);
    soft(terminal.cue?.final_ending?.back?.sprites?.find((sprite: Json) => sprite.id === 'shell-cursor')).toMatchObject({ x: 40, y: 410 });
  } else {
    terminal = first; barrier(page, terminal, 84);
    const submitted = await capture(page, info, 'win-terminal62-immediate');
    terminalPixels = submitted.pixels;
    original(page, 'win-terminal-background1', submitted.pixels, winBackground(1));
    compare(page, 'win-terminal-background-differs-from-prior', submitted.pixels, winBackground(0).pixels, winBackground(0).mask, false);
  }
  // Holding manual time at zero must not consume a no-wait dark program.
  const held = await capture(page, info, 'terminal-still-held-at-manual-zero'); barrier(page, held.reading, 84);
  compare(page, 'terminal-submission-is-stable-at-zero', held.pixels, terminalPixels, fullScreen);
  await cleanup(page, info, terminal);
  const readings = run.operations.flatMap(operation => [operation.before, operation.after]).filter(Boolean) as Reading[];
  const terminalIndex = readings.findIndex(value => value.cue?.kind === 'final-battle-ending');
  if (run.terminalAudio && terminalIndex >= 0) {
    const live = readings.slice(terminalIndex).filter(value => value.cue?.kind === 'final-battle-ending')
      .map(value => value.audio.find(item => item.id === cueId)).filter(Boolean) as Json[];
    soft([...new Set(live.map(item => `${item.entity}:${item.serial}:${item.originMs}`))], 'Palette writes cannot replay or recreate the terminal player').toEqual([
      `${run.terminalAudio.entity}:${run.terminalAudio.serial}:${run.terminalAudio.originMs}`]);
  }
  unchangedInputs(); soft(run.errors).toEqual([]); run.complete = true; run.stage = 'complete';
});

test.beforeEach(async ({page}) => { await page.addInitScript({path:"tests/bevy-web/gpu-probe.js"}); });
