// Import one unchanged public checkpoint. Genuine Space input distinguishes
// zero-score and positive-score exits; positive manual ticks sample submits.
import { expect, test, type Page, type TestInfo } from '@playwright/test';
import { writeFile } from 'node:fs/promises';
import { freeze, importScenario, open, ready, scenario } from './helpers';
import { png, type Pixels } from './images';
import { difference, mediaWitnesses, originalSubmissionProof, pixelRecords, rectangle, sha, sourcePins,
  sourceProof, unchangedInputs, type Json, type Witness } from './firebee-submission-oracle';

const soft = expect.configure({ soft: true });
const scenarioName = 'activity-minigame-firebee-playing', terminalKind = 'firebee-gameplay-frame';
interface Reading { domain: string; presentationJson: string; ui: Json; cue: Json | null; snapshot: Json;
  controls: Json[]; audio: Json[]; audioStops: Json[]; contexts: Json[] }
interface Run { stage: string; complete: boolean; source?: Json; native?: Json; media?: Json; errors: string[]; console: Json[];
  operations: Json[]; samples: Json[]; comparisons: Json[]; transitions: Json[]; colorObservations: Json[]; limitations: string[] }
const runs = new WeakMap<Page, Run>();
const stringify = (value: unknown): string => JSON.stringify(value, (_key, item) => typeof item === 'bigint' ? item.toString() : item, 2);

test.use({ viewport: { width: 640, height: 482 }, deviceScaleFactor: 1 });
test.afterEach(async ({ page }, info) => {
  const run = runs.get(page); if (!run) return;
  const closure = !page.isClosed() ? await raw(page).catch(() => null) : null;
  const report = { schema: 'audit40-firebee-gameplay-and-reward-submission-v1', ...run, sourcePins, closure,
    errorsFromRunner: info.errors.map(error => error.message),
    identity: !page.isClosed() ? { url: page.url(), title: await page.title().catch(() => null),
      renderer: await page.locator('#game-canvas').getAttribute('data-renderer', { timeout: 1000 }).catch(() => null) } : null };
  const file = info.outputPath('firebee-submission.json'); await writeFile(file, stringify(report));
  await info.attach('firebee-submission.json', { path: file, contentType: 'application/json' });
  if (!run.complete && !page.isClosed()) {
    const stopped = info.outputPath('stopped-actual.png');
    await page.locator('#game-canvas').screenshot({ path: stopped }).then(async () => {
      await info.attach('stopped-actual.png', { path: stopped, contentType: 'image/png' });
    }).catch(() => undefined);
  }
});

async function raw(page: Page): Promise<Reading> {
  const value = await page.evaluate(async () => {
    const api = window.__virtualLifeBevy!, result = await api.inspect!() as unknown as {
      domain: string; presentationJson: string; audio: Json[]; audioStops: Json[];
    };
    const contexts = (globalThis as unknown as Record<symbol, Set<AudioContext>>)[Symbol.for('virtual-life-bevy.audio-contexts')];
    return { ...result, snapshot: api.diagnostics.snapshot, controls: api.diagnostics.controls,
      contexts: [...contexts ?? []].map((context, index) => ({ index, state: context.state, timeMs: context.currentTime * 1000 })) };
  });
  const ui = JSON.parse(value.presentationJson); return { ...value, ui, cue: ui.runtime.sequence?.cues[0] ?? null };
}
function game(value: Reading): Json | null {
  const pending = JSON.parse(value.domain).state.pending;
  return pending?.kind === 'minigame' && pending.game === 'firebee' ? pending.state : null;
}
function summary(value: Reading): Json {
  const state = JSON.parse(value.domain).state, active = game(value);
  return { domainSha256: sha(value.domain), lastSeq: state.lastSeq, revision: state.revision, rng: state.rng,
    phase: active?.phase ?? null, clockMs: active?.clockMs ?? null, score: active?.score ?? null,
    drawnScore: active?.drawnScore ?? null, money: state.stats.money, failed: active?.failed ?? null,
    death: active?.death ?? null, playerX: active?.playerX ?? null, playerState: active?.playerState ?? null,
    sounds: active?.sounds ?? null, soundSerial: active?.soundSerial ?? null,
    reward: active?.reward ?? null,
    cue: value.cue ? { kind: value.cue.kind, serial: value.cue.serial, frame: value.cue.frame, started: value.cue.started,
      completed: value.cue.data?.completed, retained: value.cue.data?.snapshot?.pending?.state } : null };
}
async function tick(page: Page, milliseconds: number, label: string): Promise<Reading> {
  expect(milliseconds).toBeGreaterThan(0); const before = await raw(page);
  await ready(page); await page.evaluate(value => window.__virtualLifeBevy!.input!({ frameMs: value }), milliseconds);
  await ready(page); const after = await raw(page);
  runs.get(page)!.operations.push({ label, milliseconds, before: summary(before), after: summary(after) }); return after;
}
async function capture(page: Page, info: TestInfo, label: string, expectBlack = false): Promise<{ pixels: Pixels; reading: Reading }> {
  const run = runs.get(page)!, reading = await raw(page), canvas = page.locator('#game-canvas'), box = await canvas.boundingBox();
  expect(box && [box.width, box.height]).toEqual([640, 480]);
  const file = info.outputPath(label + '.png'), encoded = await canvas.screenshot({ path: file }), pixels = png(encoded);
  expect([pixels.width, pixels.height]).toEqual([640, 480]);
  let nonblack = 0; for (let at = 0; at < pixels.rgba.length; at += 4) if (pixels.rgba[at] || pixels.rgba[at + 1] || pixels.rgba[at + 2]) nonblack++;
  if (expectBlack) soft(nonblack, label + ': original zoom0 empty source is completely black').toBe(0);
  else soft(nonblack, label + ': meaningful canvas').toBeGreaterThan(100);
  const after = await raw(page); soft(after.domain, label + ': inspection and screenshot do not advance domain').toBe(reading.domain);
  soft(after.cue?.kind).toBe(reading.cue?.kind); soft(after.cue?.serial).toBe(reading.cue?.serial);
  soft(game(after)?.death).toEqual(game(reading)?.death);
  run.samples.push({ label, pngSha256: sha(encoded), rgbaSha256: sha(pixels.rgba), nonblack, ...reading, after: summary(after) });
  await info.attach(label + '.png', { path: file, contentType: 'image/png' }); return { pixels, reading };
}
function compare(page: Page, label: string, actual: Pixels, expected: Pixels, mask: Uint8Array, mismatches = 0): void {
  const result = difference(actual, expected, mask); runs.get(page)!.comparisons.push({ label, expectedMismatches: mismatches, ...result });
  soft(result.mismatched, label).toBe(mismatches);
}
function changed(page: Page, label: string, actual: Pixels, expected: Pixels, mask: Uint8Array): void {
  const result = difference(actual, expected, mask); runs.get(page)!.comparisons.push({ label, expectedMinimumMismatches: 1, ...result });
  soft(result.mismatched, label).toBeGreaterThan(0);
}
function original(page: Page, label: string, actual: Pixels, expected: Witness): void {
  runs.get(page)!.comparisons.push({ label: label + '-source', ...expected.source, count: expected.count, maskSha256: expected.maskSha256 });
  compare(page, label, actual, expected.pixels, expected.mask);
}
async function realKey(page: Page, key: string, label: string): Promise<Reading> {
  const before = await raw(page); await page.keyboard.down(key); const down = await tick(page, 1, label + '-down');
  await page.keyboard.up(key); const up = await tick(page, 1, label + '-up');
  runs.get(page)!.operations.push({ label, key, kind: 'real-key-down-and-up', before: summary(before), down: summary(down), up: summary(up) }); return up;
}
async function realSpaceWithOneVisibleTick(page: Page): Promise<Reading> {
  const before = await raw(page);
  // Firebee fire is a one-visible-frame pulse, not a held key. With a manual
  // clock, raw()/ready() between keydown and tick would consume true and false
  // on frozen RAFs. Queue only the clock from the genuine DOM keydown itself.
  await page.evaluate(() => {
    const target = window as Window & { __firebeeSubmissionSpace?: Json };
    target.__firebeeSubmissionSpace = undefined;
    window.addEventListener('keydown', event => {
      target.__firebeeSubmissionSpace = { code: event.code, key: event.key, repeat: event.repeat, trusted: event.isTrusted, frameMs: 1 };
      if (event.code === 'Space' && !event.repeat) window.__virtualLifeBevy!.input!({ frameMs: 1 });
    }, { capture: true, once: true });
  });
  await page.keyboard.down('Space'); await ready(page); const down = await raw(page);
  await page.keyboard.up('Space'); await ready(page); const up = await raw(page);
  const trigger = await page.evaluate(() => (window as Window & { __firebeeSubmissionSpace?: Json }).__firebeeSubmissionSpace);
  runs.get(page)!.operations.push({ label: 'single-Space', key: 'Space', kind: 'real-keydown-coupled-positive-clock',
    trigger, before: summary(before), down: summary(down), up: summary(up) });
  runs.get(page)!.transitions.push({ label: 'single-Space-real-pulse-precondition', trigger, before, down, up });
  expect(trigger).toMatchObject({ code: 'Space', repeat: false, trusted: true, frameMs: 1 });
  expect(game(down)).toMatchObject({ clockMs: game(before)!.clockMs + 1, score: 0, sounds: [4] });
  expect(game(down)?.playerShots).toHaveLength(1); expect(game(down)?.drawnPlayerShots).toHaveLength(1);
  expect(game(up)?.clockMs).toBe(game(down)?.clockMs);
  expect(game(up)?.playerShots).toEqual(game(down)?.playerShots); return up;
}
function noFirebeeAudio(page: Page, label: string, value: Reading): void {
  const queue = (value.ui.runtime.one_shots ?? []) as Json[];
  const firebee = (entry: Json): boolean => String(entry.id ?? '').startsWith('firebee-')
    || String(entry.resource ?? entry.resource_id ?? '').startsWith('install/sound/gb/');
  const retainedQueue = queue.filter(firebee), retainedPlayers = value.audio.filter(firebee);
  runs.get(page)!.transitions.push({ label, reading: value, retainedQueue, retainedPlayers });
  soft(retainedQueue, label + ': released Firebee buffer queue').toEqual([]);
  soft(retainedPlayers, label + ': no Firebee effect or music/engine player').toEqual([]);
}
async function firstZoom(page: Page, info: TestInfo, candidates: Reading[], label: string): Promise<void> {
  const first = candidates.find(value => value.cue?.kind === 'zoom-leave');
  // BEFORE may already reveal zoom at the missing terminal submit. Its first
  // observed zoom remains separately recorded rather than silently skipped.
  soft(first?.cue?.kind, label + ': actual public VM continuation is zoom-leave').toBe('zoom-leave');
  if (first) {
    soft(first.cue?.frame, label + ': first observed real zoom frame').toBe(0);
    noFirebeeAudio(page, label + '-first-observed-zoom', first);
  }
  await capture(page, info, label + '-current-actual', true);
}

for (const positive of [false, true]) test(`Firebee ${positive ? 'one-shot positive' : 'no-shot zero'} score retains the final gameplay and reward submissions before its real exit`, async ({ page }, info) => {
  test.setTimeout(360_000);
  const run: Run = { stage: 'frozen-input-preconditions', complete: false, errors: [], console: [], operations: [], samples: [], comparisons: [], transitions: [], colorObservations: [], limitations: [
    'An existing public checkpoint is imported unchanged. Only subsequent no-fire or one-Space browser play is exercised; no boss path is claimed.',
    'The manual presentation clock samples submissions; a positive1ms consumption is not an original Sleep duration or physical framerate measurement.',
    'JB raw255 and six-bit252 palette conventions are recorded without selecting either as an absolute historical RGB oracle.',
    'Fourteen exposed PLANE pixels, seven retained JB points and nine BACK pixels are bounded witnesses; full BMP GDI, historical GUI, fonts and physical sound are not proved.',
    'Inspect domain and previous PostUpdate audio are asynchronous snapshots. Audio absence is checked after ready at the first observed real zoom, not as a historical waveform claim.',
    'The original83-step palette darkening and subsequent surface clears are outside this terminal-submit repair.',
    'The reward terminal picture is compared with all307200 raw BG06 BMP pixels as a composition check; this does not establish historical GDI palette conversion.',
  ] }; runs.set(page, run);
  page.on('pageerror', error => run.errors.push(error.message));
  page.on('console', message => { if (['error', 'warning'].includes(message.type())) run.console.push({ type: message.type(), text: message.text(), location: message.location() }); });
  run.source = sourceProof(scenario(scenarioName)); run.native = originalSubmissionProof();
  const media = mediaWitnesses(); run.media = media.evidence;
  await info.attach('unchanged-source-envelope.json', { body: run.source.envelopeJson, contentType: 'application/json' });
  await open(page);
  await expect(page.locator('#game-canvas')).toHaveAttribute('data-renderer', 'canvas2d');
  expect(new URL(page.url()).hostname).toBe('127.0.0.1'); expect(new URL(page.url()).pathname).toBe('/VirtualLife/');
  expect(await page.evaluate(() => devicePixelRatio)).toBe(1);
  await freeze(page); await importScenario(page, scenarioName); await ready(page);
  const box = (await page.locator('#game-canvas').boundingBox())!; await page.mouse.move(box.x + 639, box.y + 479); await ready(page);
  const imported = await raw(page); expect(imported.domain, 'Entire imported domain remains byte-identical').toBe(run.source.domain);
  expect(game(imported)).toMatchObject({ phase: 'playing', clockMs: 142, score: 0, playerX: 285, playerState: 0, failed: false });
  expect(imported.ui.runtime.sequence?.cues?.length ?? 0).toBe(0);
  run.operations.push({ label: 'unchanged-public-wrapper-real-filechooser-import', reading: imported });
  const initial = await capture(page, info, 'public-playing-initial'); original(page, 'initial-board-nine-source-points', initial.pixels, media.board);
  const initialMoney = JSON.parse(imported.domain).state.stats.money as number;

  if (positive) {
    run.stage = 'one-real-Space-to-first-ten-points'; let value = await realSpaceWithOneVisibleTick(page);
    for (let steps = 0; steps < 20 && game(value)?.phase === 'playing' && game(value)?.score === 0; steps++) value = await tick(page, 16, 'first-shot-toward-hit');
    expect(game(value)).toMatchObject({ phase: 'playing', score: 10, failed: false, playerX: 285, playerState: 0 });
    const hit = await capture(page, info, 'first-hit-domain-ten-current-submit');
    const scoreBox = rectangle(480, 432, 120, 16);
    compare(page, 'first-hit-keeps-pre-collision-zero-score-pixels', hit.pixels, initial.pixels, scoreBox);
    const following = await tick(page, 16, 'first-score-next-gameplay-submit'); expect(game(following)?.score).toBe(10);
    const next = await capture(page, info, 'following-submit-ten-visible');
    changed(page, 'following-submit-visibly-draws-updated-score', next.pixels, initial.pixels, scoreBox);
    run.transitions.push({ label: 'ordinary-hit-score-submit-order', hit: hit.reading, next: next.reading });
  }

  run.stage = 'public-gameplay-toward-death18'; let value = await raw(page);
  for (let steps = 0; steps < 4096 && game(value)?.phase === 'playing' && !(game(value)?.failed && game(value)?.death?.frame === 18); steps++) {
    value = await tick(page, 72, 'ordinary-gameplay-to-death18');
  }
  expect(game(value), 'The public route must genuinely reach the penultimate death frame').toMatchObject({ phase: 'playing', score: positive ? 10 : 0,
    failed: true, playerX: 285, playerState: 0, death: { x: 285, y: 350, frame: 18 } });
  const previous = await capture(page, info, 'death18-before-terminal');
  original(page, 'death18-board-nine-source-points', previous.pixels, media.board);
  compare(page, 'death18-all14-witness-points-still-cover-the-plane', previous.pixels, media.removed.pixels, media.removed.mask, 14);
  run.colorObservations.push({ label: 'death18', removed: pixelRecords(previous.pixels, media.removed.mask), retained: pixelRecords(previous.pixels, media.retained),
    sourceConventions: media.evidence.death });

  run.stage = 'terminal-death19-independent-submit'; const boundary = await tick(page, 72, 'death19-domain-transition-same-tick');
  // All target failures remain soft, preserving BEFORE actual screenshots and
  // the ordinary reward/VM continuation even if the final cue is missing.
  soft(boundary.cue?.kind, 'Final gameplay draw precedes reveal of the next domain phase').toBe(terminalKind);
  soft(boundary.cue?.data?.completed).toBe(!positive);
  soft(boundary.cue?.data?.snapshot?.pending).toMatchObject({ kind: 'minigame', game: 'firebee', state: {
    phase: 'playing', score: positive ? 10 : 0, drawnScore: positive ? 10 : 0, failed: true,
    playerX: 285, playerState: 0, death: { x: 285, y: 350, frame: 19 } } });
  soft(boundary.controls.some(control => control.enabled && String(control.id).startsWith('firebee-')),
    'Retained terminal frame does not accept another gameplay command').toBe(false);
  if (positive) soft(game(boundary)).toMatchObject({ phase: 'reward', score: 10, failed: true });
  else soft(game(boundary)).toBeNull();
  soft(JSON.parse(boundary.domain).state.stats.money, 'The terminal boundary preserves the original settlement phase').toBe(initialMoney);
  const terminal = await capture(page, info, 'death19-terminal-actual');
  original(page, 'terminal-retains-board-nine-source-points', terminal.pixels, media.board);
  original(page, 'terminal-reveals-plane-at-all14-removed-JB-points', terminal.pixels, media.removed);
  compare(page, 'terminal-changes-all14-removed-JB-points', terminal.pixels, previous.pixels, media.removed.mask, 14);
  compare(page, 'terminal-retains-seven-surviving-JB-points', terminal.pixels, previous.pixels, media.retained);
  run.colorObservations.push({ label: 'death19-terminal-actual', removed: pixelRecords(terminal.pixels, media.removed.mask), retained: pixelRecords(terminal.pixels, media.retained),
    sourceConventions: media.evidence.death });

  const consumed = await tick(page, 1, 'consume-terminal-submit-presentation-only');
  soft(consumed.domain, 'Consuming the terminal submit cannot tick gameplay, RNG, reward or VM').toBe(boundary.domain);
  soft(JSON.parse(consumed.domain).state.rng).toEqual(JSON.parse(boundary.domain).state.rng);
  soft(consumed.cue?.kind).not.toBe(terminalKind);
  run.transitions.push({ label: 'terminal-consumption', before: boundary, after: consumed });
  await capture(page, info, 'after-terminal-consumption', !positive);

  if (positive) {
    run.stage = 'real-reward-completion-before-zoom'; expect(game(consumed)?.phase).toBe('reward');
    value = await realKey(page, 'Escape', 'real-reward-Escape-release');
    for (let steps = 0; steps < 160 && game(value)?.phase === 'reward' && game(value)?.reward?.valuePhase !== 3; steps++) {
      value = await tick(page, 72, 'ordinary-reward-toward-final-hold');
    }
    expect(game(value)?.reward?.valuePhase).toBe(3);
    const heldFor = game(value)!.clockMs - game(value)!.reward.valueLastTick;
    expect(heldFor).toBeLessThanOrEqual(1500);
    if (heldFor < 1500) value = await tick(page, 1500 - heldFor, 'strict-1500ms-reward-hold');
    expect(game(value)?.phase).toBe('reward');
    const heldReward = await capture(page, info, 'reward-visible-at-exact-1500ms');
    changed(page, 'held-bonus-is-visible-over-background', heldReward.pixels, media.rewardBackground.pixels, media.rewardBackground.mask);
    value = await tick(page, 1, 'reward-counter-returns-and-caller-submits');
    soft(game(value)).toBeNull();
    soft(JSON.parse(value.domain).state.stats.money, 'The actual reward settles ten points times eleven once').toBe(initialMoney + 110);
    soft(value.cue?.kind).toBe('minigame-reward-frame');
    soft(value.controls.some(control => control.enabled), 'No input can overtake the final reward surface').toBe(false);
    const rewardTerminal = await capture(page, info, 'reward-terminal-background');
    original(page, 'all-source-background-pixels-on-terminal-reward', rewardTerminal.pixels, media.rewardBackground);
    const identity = (track: Json): Json => ({ id: track.id, entity: track.entity, serial: track.serial, originMs: track.originMs, resource: track.resource });
    for (const id of ['firebee-music', 'firebee-engine']) {
      const old = heldReward.reading.audio.find(track => track.id === id), retained = rewardTerminal.reading.audio.find(track => track.id === id);
      soft(Boolean(old), id + ' existed before counter return').toBe(true);
      soft(retained && identity(retained), id + ' retains its original player through the last submission').toEqual(old && identity(old));
    }
    const exit = await tick(page, 1, 'consume-final-reward-submit-before-zoom');
    soft(exit.domain, 'Consuming reward submission does not repeat settlement, RNG or VM').toBe(value.domain);
    await firstZoom(page, info, [value, exit], 'positive-reward-return');
  } else {
    run.stage = 'zero-score-real-zoom'; await firstZoom(page, info, [boundary, consumed], 'zero-score-return');
  }
  await expect(page.locator('#boot-status')).toBeHidden(); await expect(page.locator('vite-error-overlay')).toHaveCount(0);
  soft(run.errors).toEqual([]); soft(run.console.filter(row => row.type === 'error')).toEqual([]);
  unchangedInputs(); run.complete = true; run.stage = 'complete';
});
