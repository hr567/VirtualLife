// AUDIT37: import the existing competition domain fixture, then use real quiz
// controls and key releases. Manual time samples original independent submits;
// it never injects a phase, RNG, animation frame, or presentation sequence.
import { expect, test, type Page, type TestInfo } from '@playwright/test';
import { writeFile } from 'node:fs/promises';
import { control, freeze, importScenario, open, ready, scenario } from './helpers';
import { png, type Pixels } from './images';
import { FIRST_RANK, MONEY, difference, fullScreen, importedSourceProof, moneyWitnesses, rankWitness, sha,
  sourcePins, sourceProof, unchangedInputs, type Json, type Witness } from './competition-award-oracle';

const soft = expect.configure({ soft: true });
interface Reading { domain: string; presentationJson: string; ui: Json; cue: Json | null; snapshot: Json }
interface Run { stage: string; complete: boolean; source?: Json; errors: string[]; console: Json[];
  operations: Json[]; samples: Json[]; comparisons: Json[]; transitions: Json[]; limitations: string[] }
const runs = new WeakMap<Page, Run>();
const stringify = (value: unknown): string => JSON.stringify(value, (_key, item) => typeof item === 'bigint' ? item.toString() : item, 2);

test.use({ viewport: { width: 640, height: 482 }, deviceScaleFactor: 1 });

test.afterEach(async ({ page }, info) => {
  const run = runs.get(page); if (!run) return;
  const closure = !page.isClosed() ? await raw(page).catch(() => null) : null;
  const report = { schema: 'audit37-competition-award-v1', browserAvailability: 'Browser plugin not available',
    ...run, sourcePins, closure, errorsFromRunner: info.errors.map(error => error.message),
    identity: !page.isClosed() ? { url: page.url(), title: await page.title().catch(() => null),
      renderer: await page.locator('#game-canvas').getAttribute('data-renderer', { timeout: 1000 }).catch(() => null) } : null };
  const file = info.outputPath('competition-award.json'); await writeFile(file, stringify(report));
  await info.attach('competition-award.json', { path: file, contentType: 'application/json' });
  if (!run.complete && !page.isClosed()) {
    const stopped = info.outputPath('stopped-actual.png');
    await page.locator('#game-canvas').screenshot({ path: stopped }).then(async () => {
      await info.attach('stopped-actual.png', { path: stopped, contentType: 'image/png' });
    }).catch(() => undefined);
  }
});

async function raw(page: Page): Promise<Reading> {
  const value = await page.evaluate(async () => {
    const api = window.__virtualLifeBevy!, result = await api.inspect!();
    return { domain: result.domain, presentationJson: result.presentationJson, snapshot: api.diagnostics.snapshot };
  });
  return reading(value);
}
function reading(value: Pick<Reading, 'domain' | 'presentationJson' | 'snapshot'>): Reading {
  const ui = JSON.parse(value.presentationJson);
  return { ...value, ui, cue: ui.runtime.sequence?.cues[0] ?? null };
}
// The rank flip and payment now occupy consecutive submissions, even with a
// frozen clock. Playwright's screenshot stability wait spans both. Copy the
// canvas and request the read-only save on the unpaid frame itself.
async function captureRankFlip(page: Page, info: TestInfo, before: Reading) {
  const value = await page.evaluate(async seq => {
    const api = window.__virtualLifeBevy!;
    api.input!({ frameMs: 72 });
    const deadline = performance.now() + 20_000;
    while (api.diagnostics.snapshot.lastSeq === seq) {
      if (performance.now() > deadline) throw new Error('Rank terminal frame was not submitted');
      await new Promise(resolve => requestAnimationFrame(resolve));
    }
    const snapshot = api.diagnostics.snapshot;
    const image = window.__gpuFrames.read(document.querySelector<HTMLCanvasElement>('#game-canvas')!).canvas.toDataURL();
    const { domain, presentationJson } = await api.inspect!();
    return { snapshot, image, domain, presentationJson };
  }, before.snapshot.lastSeq);
  const frame = reading({ snapshot: value.snapshot, domain: value.domain, presentationJson: value.presentationJson });
  const bytes = Buffer.from(value.image.split(',')[1]!, 'base64'), pixels = png(bytes);
  expect([pixels.width, pixels.height]).toEqual([640, 480]);
  const label = 'rank44-terminal-actual', file = info.outputPath(label + '.png');
  await writeFile(file, bytes);
  await info.attach(label + '.png', { path: file, contentType: 'image/png' });
  const run = runs.get(page)!;
  run.operations.push({ label, milliseconds: 72, before: summary(before), after: summary(frame) });
  run.samples.push({ label, pngSha256: sha(bytes), rgbaSha256: sha(pixels.rgba), ...frame });
  return { frame, pixels };
}
function game(value: Reading): Json | null {
  return value.snapshot.pending?.kind === 'competition' ? value.snapshot.pending.state : null;
}
function summary(value: Reading): Json {
  const state = JSON.parse(value.domain).state, active = game(value);
  return { domainSha256: sha(value.domain), lastSeq: state.lastSeq, revision: state.revision, rng: state.rng,
    phase: active?.phase, clockMs: active?.clockMs, animation: active?.animation, answered: active?.exam?.answered,
    score: active?.exam?.score, money: state.stats.money, selectedAnswer: value.ui.profile._competitionAnswer ?? 0,
    cue: value.cue ? { kind: value.cue.kind, serial: value.cue.serial, frame: value.cue.frame, started: value.cue.started,
      retainedPhase: value.cue.data?.snapshot?.pending?.state?.phase, retainedAnimation: value.cue.data?.snapshot?.pending?.state?.animation } : null };
}
async function tick(page: Page, milliseconds: number, label: string): Promise<Reading> {
  // The host freezes at0; an independent zero-Sleep submission is observed with
  // one positive millisecond, not represented as a new product Sleep interval.
  expect(milliseconds).toBeGreaterThan(0); const before = await raw(page);
  await ready(page); await page.evaluate(value => window.__virtualLifeBevy!.input!({ frameMs: value }), milliseconds);
  await ready(page); const after = await raw(page);
  runs.get(page)!.operations.push({ label, milliseconds, before: summary(before), after: summary(after) }); return after;
}
async function capture(page: Page, info: TestInfo, label: string): Promise<{ pixels: Pixels; reading: Reading }> {
  const run = runs.get(page)!, reading = await raw(page), canvas = page.locator('#game-canvas'), box = await canvas.boundingBox();
  expect(box && [box.width, box.height]).toEqual([640, 480]);
  const file = info.outputPath(label + '.png'), value = await canvas.screenshot({ path: file }), pixels = png(value);
  expect([pixels.width, pixels.height]).toEqual([640, 480]);
  let nonblack = 0; for (let at = 0; at < pixels.rgba.length; at += 4) if (pixels.rgba[at] || pixels.rgba[at + 1] || pixels.rgba[at + 2]) nonblack++;
  soft(nonblack, label + ': meaningful canvas').toBeGreaterThan(100);
  const after = await raw(page); soft(after.domain, label + ': reading/capture cannot advance domain').toBe(reading.domain);
  soft(after.cue?.kind).toBe(reading.cue?.kind); soft(after.cue?.serial).toBe(reading.cue?.serial);
  soft(game(after)?.animation).toEqual(game(reading)?.animation);
  run.samples.push({ label, pngSha256: sha(value), rgbaSha256: sha(pixels.rgba), nonblack, ...reading, after: summary(after) });
  await info.attach(label + '.png', { path: file, contentType: 'image/png' }); return { pixels, reading };
}
function compare(page: Page, label: string, actual: Pixels, expected: Pixels, mask: Uint8Array, mismatches = 0): void {
  const result = difference(actual, expected, mask); runs.get(page)!.comparisons.push({ label, expectedMismatches: mismatches, ...result });
  soft(result.mismatched, label + ': exact source/retention relationship').toBe(mismatches);
}
function original(page: Page, label: string, actual: Pixels, expected: Witness): void {
  runs.get(page)!.comparisons.push({ label: label + '-source', ...expected.source, count: expected.count, maskSha256: expected.maskSha256 });
  compare(page, label, actual, expected.pixels, expected.mask);
}
async function realKey(page: Page, key: string, label: string): Promise<Reading> {
  await page.keyboard.down(key); await tick(page, 1, label + '-down');
  await page.keyboard.up(key); return tick(page, 1, label + '-up');
}
async function toFrame(page: Page, phase: 'rankPrize' | 'moneyPrize', frame: number): Promise<Reading> {
  let value = await raw(page);
  for (let steps = 0; steps < 90 && game(value)?.phase === phase && game(value)?.animation?.frame < frame; steps++) {
    // Original FLC test is elapsed >71ms. One72ms update advances at most one
    // logical frame; the retained first-frame flag may consume the first update.
    value = await tick(page, 72, `${phase}-advance-toward-${frame}`);
  }
  expect(game(value)?.phase, 'Route must reach the real award before testing its terminal submit').toBe(phase);
  expect(game(value)?.animation?.frame).toBe(frame); return value;
}
test('competition keeps the rank and transparent money final submissions before revealing the next domain state', async ({ page }, info) => {
  test.setTimeout(360_000);
  const run: Run = { stage: 'source-preconditions', complete: false, errors: [], console: [], operations: [], samples: [], comparisons: [], transitions: [], limitations: [
    'Existing normalized domain fixture followed by real quiz selection and ten correct keyboard answers. The earlier natural-play provenance of that fixture is not established.',
    'Manual positive frame time samples independent submissions. This does not measure original wall-clock duration, audio output, original GUI, or historical display hardware.',
    'Rank44 is pixel-identical to rank43. A retained screenshot is combined with the explicit final resource/ordinal and unchanged-domain presentation tick.',
    'The money oracle covers208 opaque-to-transparent points on an opaque FLC underlay; no unobserved BMP GDI conversion or whole original GUI golden is inferred.',
    'The same source pins, pixel masks, assertions and real input route apply to BEFORE and FINAL; missing cues are soft failures and actual screenshots are retained.',
  ] }; runs.set(page, run);
  page.on('pageerror', error => run.errors.push(error.message));
  page.on('console', message => { if (['error', 'warning'].includes(message.type())) run.console.push({ type: message.type(), text: message.text(), location: message.location() }); });
  const rank = rankWitness(), money = moneyWitnesses(), whole = fullScreen();
  run.source = sourceProof(scenario('competition'));
  await info.attach('competition-source-envelope.json', { body: run.source.envelopeJson, contentType: 'application/json' });
  run.comparisons.push({ label: 'source-money-terminal-evidence', ...money.evidence });
  run.stage = 'real-file-import'; await open(page); await freeze(page);
  await expect(page.locator('#game-canvas')).toHaveAttribute('data-renderer', 'webgpu');
  expect(new URL(page.url()).hostname).toBe('127.0.0.1'); expect(new URL(page.url()).pathname).toBe('/VirtualLife/');
  expect(await page.evaluate(() => devicePixelRatio)).toBe(1);
  await importScenario(page, 'competition'); const imported = await raw(page);
  run.source.import = importedSourceProof(run.source, imported.domain); expect(game(imported)?.phase).toBe('menu');
  expect(imported.ui.runtime.sequence?.cues?.length ?? 0).toBe(0);
  run.operations.push({ label: 'existing-scenario-real-filechooser-import', reading: imported });

  run.stage = 'real-quiz-selection-and-ten-answers';
  await control(page, '智力大赛'); await control(page, '继续比赛');
  expect(game(await raw(page))?.phase).toBe('quizQuestion');
  const box = (await page.locator('#game-canvas').boundingBox())!;
  await page.mouse.move(box.x + 639, box.y + 479); await ready(page);
  for (let question = 0; question < 10; question++) {
    const before = await raw(page), exam = game(before)?.exam;
    expect(game(before)?.phase).toBe('quizQuestion'); expect(exam?.answered).toBe(question);
    // Inspect only the existing question's answer. Selection and confirmation
    // still travel through the native browser key-down/key-up input path.
    const answer = exam?.correct as number; expect(Number.isInteger(answer) && answer >= 0 && answer < 4).toBe(true);
    const selected = await realKey(page, ['KeyA', 'KeyB', 'KeyC', 'KeyD'][answer]!, `question-${question + 1}-letter`);
    expect(selected.ui.profile._competitionAnswer ?? 0).toBe(answer);
    const answered = await realKey(page, 'Enter', `question-${question + 1}-confirm`);
    expect(game(answered)?.phase).toBe('quizFeedback'); expect(game(answered)?.exam?.answered).toBe(question + 1);
    expect(game(answered)?.exam?.score).toBe((question + 1) * 10);
    run.operations.push({ label: 'real-correct-answer', question: question + 1, questionId: exam.current.id,
      questionText: exam.current.question, displayedOptions: exam.current.options, chosenIndex: answer,
      before: summary(before), after: summary(answered) });
    let feedback = answered;
    for (let frames = 0; frames < 12 && game(feedback)?.phase === 'quizFeedback'; frames++) feedback = await tick(page, 143, 'settle-real-quiz-feedback');
    expect(game(feedback)?.phase).toBe(question < 9 ? 'quizQuestion' : 'quizResult');
  }
  const result = await raw(page); expect(game(result)).toMatchObject({ phase: 'quizResult', place: 3, prize: 10000, exam: { score: 100, answered: 10 } });
  await control(page, '继续比赛');
  expect(game(await raw(page))).toMatchObject({ phase: 'rankPrize', animation: { resource: FIRST_RANK, frameCount: 45 } });

  run.stage = 'rank-final-submission'; await toFrame(page, 'rankPrize', 43);
  const rank43 = await capture(page, info, 'rank43-before-terminal'); original(page, 'rank43-source-pixels', rank43.pixels, rank);
  const moneyBefore = JSON.parse(rank43.reading.domain).state.stats.money;
  const rank44 = await captureRankFlip(page, info, rank43.reading), rankEnd = rank44.frame;
  // The unpaid rank is still the live competition. Only the money flip
  // needs a retained cue after the competition has already ended.
  expect(rankEnd.cue).toBeNull();
  run.transitions.push({ label: 'rankPrize-terminal-submission', ...rankEnd });
  expect(game(rankEnd)).toMatchObject({ phase: 'rankPrize', prizePaid: false, animation: { resource: FIRST_RANK, frame: 44 } });
  expect(summary(rankEnd)).toMatchObject({ lastSeq: summary(rank43.reading).lastSeq + 1, money: moneyBefore,
    clockMs: summary(rank43.reading).clockMs + 72, rng: summary(rank43.reading).rng });
  original(page, 'rank44-source-pixels', rank44.pixels, rank);
  compare(page, 'rank-final-retains-entire-preceding-surface', rank44.pixels, rank43.pixels, whole);
  await ready(page);
  const rankNext = await raw(page);
  expect(summary(rankNext)).toMatchObject({ lastSeq: summary(rankEnd).lastSeq + 1, money: moneyBefore + 10000,
    clockMs: summary(rankEnd).clockMs, rng: summary(rankEnd).rng });
  soft(rankNext.cue?.kind).not.toBe('competition-award-frame');
  soft(game(rankNext)).toMatchObject({ phase: 'moneyPrize', prizePaid: true, animation: { resource: MONEY, frame: 0 } });
  await capture(page, info, 'money0-after-rank-submit');
  run.transitions.push({ label: 'rank-terminal-consumed', before: rankEnd, after: rankNext });

  run.stage = 'money-transparent-final-submission'; await toFrame(page, 'moneyPrize', 67);
  const money67 = await capture(page, info, 'money67-before-terminal'); original(page, 'money67-source-208-visible-pixels', money67.pixels, money.before);
  const moneyEnd = await tick(page, 72, 'money68-terminal-domain-already-complete');
  expect(moneyEnd.cue?.kind).toBe('competition-award-frame');
  expect(moneyEnd.cue?.data?.snapshot?.pending).toMatchObject({ kind: 'competition',
    state: { phase: 'moneyPrize', animation: { resource: MONEY, frame: 68 } } });
  run.transitions.push({ label: 'moneyPrize-terminal-submission', ...moneyEnd });
  soft(game(moneyEnd), 'Domain completes without waiting for the retained visual submit').toBeNull();
  const money68 = await capture(page, info, 'money68-transparent-terminal-actual'); original(page, 'money68-reveals-original-opening42-at208-pixels', money68.pixels, money.final);
  compare(page, 'money-final-changes-exactly208-complete-surface-pixels', money68.pixels, money67.pixels, whole, 208);
  compare(page, 'money-final-changes-all208-independent-witness-pixels', money68.pixels, money67.pixels, money.final.mask, 208);
  const moneyNext = await tick(page, 1, 'money-terminal-presentation-only-consumption');
  soft(moneyNext.domain, 'Consuming the money submit does not add a domain clock/RNG/sequence command').toBe(moneyEnd.domain);
  soft(moneyNext.cue?.kind).not.toBe('competition-award-frame'); soft(game(moneyNext)).toBeNull();
  run.transitions.push({ label: 'money-terminal-consumed', before: moneyEnd, after: moneyNext });
  await expect.poll(async () => (await raw(page)).cue?.kind).not.toBe('competition-return-map');
  const returned = await capture(page, info, 'map-after-money-terminal-submit');
  expect(returned.reading.domain).toBe(moneyEnd.domain);
  await expect(page.locator('#boot-status')).toBeHidden(); await expect(page.locator('vite-error-overlay')).toHaveCount(0);
  soft(run.errors).toEqual([]); soft(run.console.filter(row => row.type === 'error')).toEqual([]);
  unchangedInputs(); run.complete = true; run.stage = 'complete';
});

test.beforeEach(async ({page}) => { await page.addInitScript({path:"tests/bevy-web/gpu-probe.js"}); });
