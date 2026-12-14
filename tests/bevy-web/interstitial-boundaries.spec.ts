// AUDIT36: one FINAL execution per Canvas 2D, workers=1/retries=0.
// Browser plugin not available. Only real file import and visible controls;
// controlled domain input is declared in the frozen fixture, never UI steps.
import { expect, test, type Page, type TestInfo } from '@playwright/test';
import { writeFile } from 'node:fs/promises';
import { control, diagnostic, freeze, open, ready } from './helpers';
import { png, type Pixels } from './images';
import { bottomRows, bundle, countMask, difference, effectBoundary, envelope, paletteEvidence,
  levelCursor, missionButton, rectangle, retainedScreen, sha, sourcePins, unchangedInputs, zhan, type Json, type Witness } from './interstitial-boundaries-oracle';

const soft = expect.configure({ soft: true });
interface Reading { domain: string; presentationJson: string; ui: Json; cue: Json | null }
interface Run { stage: string; complete: boolean; domain?: string; errors: string[]; console: Json[];
  sources: Json[]; operations: Json[]; samples: Json[]; comparisons: Json[]; limitations: string[] }
const runs = new WeakMap<Page, Run>();
const stringify = (value: unknown): string => JSON.stringify(value, (_key, item) => typeof item === 'bigint' ? item.toString() : item, 2);
test.use({ viewport: { width: 640, height: 482 }, deviceScaleFactor: 1 });
test.afterEach(async ({ page }, info) => {
  const run = runs.get(page); if (!run) return;
  const closure = !page.isClosed() ? await raw(page).catch(() => null) : null;
  const report = { schema: 'audit36-interstitial-boundaries-v1', browserAvailability: 'Browser plugin not available',
    ...run, sourcePins, paletteEvidence, closure, errorsFromRunner: info.errors.map(error => error.message),
    identity: !page.isClosed() ? { url: page.url(), title: await page.title(),
      renderer: await page.locator('#game-canvas').getAttribute('data-renderer') } : null };
  const file = info.outputPath('interstitial-boundaries.json'); await writeFile(file, stringify(report));
  await info.attach('interstitial-boundaries.json', { path: file, contentType: 'application/json' });
  if (!run.complete && !page.isClosed()) {
    const file = info.outputPath('stopped-actual.png');
    await page.locator('#game-canvas').screenshot({ path: file }).then(async () => {
      await info.attach('stopped-actual.png', { path: file, contentType: 'image/png' });
    }).catch(() => undefined);
  }
});
async function raw(page: Page): Promise<Reading> {
  const value = await page.evaluate(async () => {
    const result = await window.__virtualLifeBevy!.inspect!();
    return { domain: result.domain, presentationJson: result.presentationJson };
  });
  const ui = JSON.parse(value.presentationJson);
  return { ...value, ui, cue: ui.runtime.sequence?.cues[0] ?? null };
}
function mapDisplay(value: Reading): Json {
  const map = structuredClone(value.ui.runtime.map); delete map.clock; return map;
}
function state(value: Reading, kind: string, frame: number): void {
  soft(value.cue?.kind).toBe(kind); soft(value.cue?.frame).toBe(frame);
}
async function tick(page: Page, milliseconds: number, label: string): Promise<Reading> {
  // frameMs=0 freezes the browser host, including zero-Sleep native submits.
  // Each such submit therefore receives one positive millisecond explicitly.
  expect(milliseconds).toBeGreaterThan(0);
  const run = runs.get(page)!, before = await raw(page);
  await ready(page); await page.evaluate(ms => window.__virtualLifeBevy!.input!({ frameMs: ms }), milliseconds);
  await ready(page); const after = await raw(page);
  run.operations.push({ label, milliseconds, before, after });
  if (run.domain) soft(after.domain, label + ': visual time cannot change domain/RNG').toBe(run.domain);
  return after;
}
async function park(page: Page): Promise<void> {
  const box = await page.locator('#game-canvas').boundingBox(); expect(box).not.toBeNull();
  await page.mouse.move(box!.x + 639, box!.y + 479); await ready(page);
}
async function capture(page: Page, info: TestInfo, label: string): Promise<{ pixels: Pixels; reading: Reading }> {
  const run = runs.get(page)!, reading = await raw(page), canvas = page.locator('#game-canvas');
  const box = await canvas.boundingBox(); expect(box && [box.width, box.height]).toEqual([640, 480]);
  const file = info.outputPath(label + '.png'), bytes = await canvas.screenshot({ path: file }), pixels = png(bytes);
  expect([pixels.width, pixels.height]).toEqual([640, 480]);
  let nonblack = 0; for (let i = 0; i < pixels.rgba.length; i += 4) if (pixels.rgba[i] || pixels.rgba[i + 1] || pixels.rgba[i + 2]) nonblack++;
  soft(nonblack, label + ': meaningful canvas').toBeGreaterThan(100);
  const after = await raw(page); soft(after.domain).toBe(reading.domain);
  soft(after.cue?.kind).toBe(reading.cue?.kind); soft(after.cue?.frame).toBe(reading.cue?.frame);
  run.samples.push({ label, pngSha256: sha(bytes), rgbaSha256: sha(pixels.rgba), nonblack, ...reading, after });
  await info.attach(label + '.png', { path: file, contentType: 'image/png' });
  return { pixels, reading };
}
function compare(page: Page, label: string, actual: Pixels, expected: Pixels, mask: Uint8Array, equal = true): void {
  const result = difference(actual, expected, mask); runs.get(page)!.comparisons.push({ label, equal, ...result });
  if (equal) soft(result.mismatched, label + ': exact RGB witness').toBe(0);
  else soft(result.mismatched, label + ': visible difference').toBeGreaterThan(0);
}
function original(page: Page, label: string, actual: Pixels, expected: Witness): void {
  runs.get(page)!.comparisons.push({ label: label + '-source', resource: expected.resource, frame: expected.frame,
    count: expected.count, maskSha256: expected.maskSha256 });
  compare(page, label, actual, expected.pixels, expected.mask);
}
async function clickId(page: Page, id: string): Promise<void> {
  const selected = (await diagnostic(page)).controls.find(row => row.id === id && row.enabled);
  expect(selected, 'Real enabled control ' + id).toBeDefined();
  await control(page, selected!.label); await park(page);
  runs.get(page)!.operations.push({ label: 'real-pointer-release', id, reading: await raw(page) });
}
async function prime(page: Page, kind: string): Promise<Reading> {
  let value = await raw(page); expect(value.cue?.kind, 'Expected production cue, without seeking or swallowing extra effects').toBe(kind);
  if (!value.cue?.started) value = await tick(page, 1, 'prime-' + kind);
  state(value, kind, 0); return value;
}
function sourceChecks(): void {
  expect(bundle.format).toBe('virtual-life-interstitial-boundary-entrypoints');
  expect(bundle.expectedEffects).toEqual(['spiritEncounterFinished', 'missionAccepted', 'experienceLevelChanged']);
  expect(sourcePins['tests/fixtures/interstitial-boundary-entrypoints.json']!.bytes).toBe(16504);
  const base = JSON.parse(JSON.parse(bundle.source.envelope).payload).state;
  const changed = JSON.parse(JSON.parse(bundle.controlled.envelope).payload).state;
  expect(bundle.controlled.changes.map((entry: Json) => entry.path)).toEqual([
    '/hostActivity', '/legacyPlayer/memory/16', '/legacyPlayer/memory/17', '/legacyPlayer/memory/94', '/pending',
    '/pendingMissionLetter', '/phase', '/scene/backgroundResource', '/spirits/active', '/spirits/expiresTurn', '/stats/experience', '/turnInProgress',
  ]);
  const reconstructed = structuredClone(base);
  for (const change of bundle.controlled.changes as Json[]) {
    const parts = change.path.slice(1).split('/'), key = parts.pop()!;
    const owner = parts.reduce((current: Json, part: string) => current[part], reconstructed);
    if (change.beforeAbsent) expect(Object.hasOwn(owner, key)).toBe(false); else expect(owner[key]).toEqual(change.before);
    owner[key] = change.after;
  }
  expect(changed, 'Only the twelve frozen domain preconditions differ').toEqual(reconstructed);
  expect(changed).toMatchObject({ revision: 16255, lastSeq: 16255, phase: 'event', mapId: 'social', tileId: 97,
    hostActivity: { kind: 'spiritEncounter', spirit: 0 }, stats: { experience: 450 }, turnInProgress: true,
    pending: { kind: 'choice', spirit: 0 }, pendingMissionLetter: { index: 11 } });
}
async function importEntry(page: Page, info: TestInfo, name: 'source' | 'controlled'): Promise<Reading> {
  const run = runs.get(page)!, entry = bundle[name], envelopeJson = entry.envelope as string;
  const expected = name === 'source'
    ? ['e9fe371b0b6e0ed9e7c1b2153bf91a057ddb166b1e0156e2433a839bc7fd92cb', 5377]
    : ['2db004e48314654a9a19cebaa458010da45883411593acddb477c0365801d685', 5745];
  expect([sha(envelopeJson), Buffer.byteLength(envelopeJson)]).toEqual(expected);
  const imported = JSON.parse(envelopeJson), domain = JSON.parse(imported.payload);
  expect(imported.checksum).toBe(sha(imported.payload)); expect(imported.presentation).toBeUndefined();
  expect(domain.presentation).toBeUndefined(); expect(domain.state.presentation).toBeUndefined();
  expect(domain.state.rng).toEqual({ state: 1346541642, draws: 5518 });
  run.sources.push({ name, envelopeJson, envelopeSha256: sha(envelopeJson), domainSha256: sha(imported.payload), scope: bundle.scope });
  await info.attach(name + '-envelope.json', { body: envelopeJson, contentType: 'application/json' });
  run.stage = name + '-real-import'; run.domain = undefined;
  await open(page);

  await expect(page.locator('#game-canvas')).toHaveAttribute('data-renderer', 'canvas2d');
  expect(new URL(page.url()).hostname).toBe('127.0.0.1'); expect(new URL(page.url()).pathname).toBe('/VirtualLife/');
  expect(await page.evaluate(() => devicePixelRatio)).toBe(1);
  await freeze(page); await control(page, '继续游戏'); await control(page, '选择槽位 ' + (name === 'source' ? 1 : 2));
  const chooser = page.waitForEvent('filechooser'); await control(page, '导入 .n2');
  await (await chooser).setFiles({ name: `interstitial-${name}.vlsave.json`, mimeType: 'application/json', buffer: Buffer.from(envelopeJson) });
  await expect.poll(async () => (await diagnostic(page)).screen).toBe('Game'); await ready(page); await park(page);
  const value = await raw(page); expect(value.domain).toBe(imported.payload); run.domain = value.domain;
  expect(value.ui.runtime.sequence?.cues?.length ?? 0).toBe(0);
  expect((await diagnostic(page)).snapshot).toMatchObject({ mapId: 'social', tileId: 97,
    player: { sex: 'female' }, life: { stage: 6, profession: 4 } });
  run.operations.push({ label: name + '-real-filechooser-import', reading: value }); return value;
}
async function review(page: Page, info: TestInfo): Promise<void> {
  const run = runs.get(page)!; await importEntry(page, info, 'source');
  const baseline = await capture(page, info, 'review-map-before-click');
  await clickId(page, 'hud-mission'); await prime(page, 'mission-open');
  run.stage = 'review-first-map-and-envelope';
  const map = await capture(page, info, 'review-first-map');
  expect(map.reading.cue?.data.releasedHud).toBe(true);
  const envelopeRect = rectangle(5, 405, 81, 67), idle = missionButton(0), released = missionButton(2);
  original(page, 'idle-mission-button', baseline.pixels, idle);
  original(page, 'released-mission-button', map.pixels, released);
  compare(page, 'release-changes-button', map.pixels, baseline.pixels, released.mask, false);
  // The two silhouettes differ. Compare the background everywhere visible
  // in both frames, including holes in the button artwork.
  for (let i = 0; i < released.mask.length; i++) if (idle.mask[i] || released.mask[i]) envelopeRect[i] = 0;
  compare(page, 'first-map-retains-actual-map-pixels', map.pixels, baseline.pixels, envelopeRect);
  state(await tick(page, 4, 'review-first-map-plus4'), 'mission-open', 0);
  const held = await capture(page, info, 'review-first-map-plus4');
  compare(page, 'first-map-held-before-Sleep5', held.pixels, map.pixels, retainedScreen());
  soft(mapDisplay(held.reading)).toEqual(mapDisplay(map.reading));
  state(await tick(page, 1, 'review-Sleep5-envelope0'), 'mission-open', 1);
  const first = await capture(page, info, 'review-envelope0'); original(page, 'envelope0-source', first.pixels, envelope(0));
  for (let frame = 1; frame < 11; frame++) {
    state(await tick(page, 10, `review-envelope${frame}`), 'mission-open', frame + 1);
    if (frame === 1 || frame === 10) {
      const value = await capture(page, info, `review-envelope${frame}`), witness = envelope(frame);
      original(page, `envelope${frame}-source`, value.pixels, witness);
      compare(page, `envelope${frame}-visible-change-from-map`, value.pixels, map.pixels, witness.mask, false);
    }
  }
  state(await tick(page, 10, 'review-moving-paper0'), 'mission-open', 12);
  for (let frame = 0; frame < 8; frame++) {
    if (frame) state(await tick(page, 5, `review-moving-paper${frame}`), 'mission-open', frame + 12);
    if (frame === 0 || frame === 7) await capture(page, info, `review-moving-paper${frame}`);
  }
  const paper = await tick(page, 5, 'review-paper-input'); state(paper, 'mission-paper', 0);
  await capture(page, info, 'review-paper-input'); await clickId(page, 'mission-continue'); await prime(page, 'mission-close');
  for (let frame = 1; frame < 6; frame++) state(await tick(page, 5, `review-close-paper${frame}`), 'mission-close', frame);
  for (let frame = 0; frame < 5; frame++) state(await tick(page, frame === 0 ? 5 : 10, `review-close-envelope${frame}`), 'mission-close', frame + 6);
  // With no queued successor, submitting the closing map empties the queue.
  soft((await tick(page, 10, 'review-closing-map')).cue).toBeNull();
  await capture(page, info, 'review-closing-map');
  soft((await diagnostic(page)).controls.some(row => row.id === 'hud-mission' && row.enabled)).toBe(true);
  soft((await raw(page)).domain).toBe(run.domain);
}
async function chain(page: Page, info: TestInfo): Promise<void> {
  const run = runs.get(page)!; await importEntry(page, info, 'controlled');
  await capture(page, info, 'controlled-spirit-description'); run.stage = 'real-spirit-continue';
  await clickId(page, 'spirit-continue'); const after = await raw(page); run.domain = after.domain;
  expect(JSON.parse(after.domain).state).toMatchObject({ revision: 16256, lastSeq: 16256, pending: null });
  // Extra effects are an entry precondition failure, not permission to seek
  // past them, alter domain state or replace this frozen route.
  expect(after.ui.runtime.sequence.cues.map((cue: Json) => cue.kind)).toEqual([
    'spirit-die-help', 'mission-paper', 'mission-close', 'level-change',
  ]);
  await prime(page, 'spirit-die-help'); run.stage = 'spirit-empty-map-and-help';
  const helpMap = await capture(page, info, 'help-preceding-map');
  state(await tick(page, 1, 'help-zero-Sleep-zhan0'), 'spirit-die-help', 1);
  const help0 = await capture(page, info, 'help-zhan0'), zhan0 = zhan(0);
  original(page, 'zhan0-source', help0.pixels, zhan0);
  compare(page, 'zhan0-visible-after-empty-map', help0.pixels, helpMap.pixels, zhan0.mask, false);
  for (let frame = 1; frame < 10; frame++) state(await tick(page, 10, `help-zhan${frame}`), 'spirit-die-help', frame + 1);
  const help9 = await capture(page, info, 'help-zhan9'); original(page, 'zhan9-source', help9.pixels, zhan(9));
  for (const [dt, label] of [[10, 'help-zhan9-plus10'], [99, 'help-zhan9-plus109']] as const) {
    await tick(page, dt, label); const value = await capture(page, info, label);
    compare(page, label + '-retained-surface', value.pixels, help9.pixels, retainedScreen());
    soft(mapDisplay(value.reading)).toEqual(mapDisplay(help9.reading));
  }
  state(await tick(page, 1, 'help-plus110-mission-paper'), 'mission-paper', 0);
  await capture(page, info, 'accepted-mission-paper'); await clickId(page, 'mission-continue'); await prime(page, 'mission-close');
  run.stage = 'mission-close-before-level'; await capture(page, info, 'accepted-close-paper0');
  for (let frame = 1; frame < 6; frame++) state(await tick(page, 5, `accepted-close-paper${frame}`), 'mission-close', frame);
  for (let frame = 0; frame < 5; frame++) state(await tick(page, frame === 0 ? 5 : 10, `accepted-close-envelope${frame}`), 'mission-close', frame + 6);
  // finish_mission_submission consumes close11 at the map Flip (0041AD51).
  // The front surface still holds the map and the next cue has not started.
  const submitted = await tick(page, 10, 'accepted-closing-map');
  expect(submitted.cue).toMatchObject({ kind: 'level-change', frame: 0, started: false });
  const closing = await capture(page, info, 'accepted-closing-map');
  expect(closing.reading.ui.runtime.sequence.cues).toHaveLength(1);
  expect(closing.reading.cue?.started).toBe(false);
  const started = await tick(page, 1, 'closing-map-zero-Sleep-level-crop0');
  expect(started.cue).toMatchObject({ kind: 'level-change', frame: 0, started: true });
  const crop0 = await capture(page, info, 'level-crop0');
  compare(page, 'closing-map-before-zero-height-level-crop', crop0.pixels, closing.pixels, rectangle(155, 463, 330, 2));
  run.stage = 'level-full-panel-before-effect';
  for (let frame = 1; frame < 9; frame++) state(await tick(page, 10, `level-crop${frame}`), 'level-change', frame);
  const crop8 = await capture(page, info, 'level-last-crop448');
  state(await tick(page, 10, 'level-complete-panel-submit'), 'level-change', 9);
  const full = await capture(page, info, 'level-complete-panel-no-effect'), bottom = bottomRows(), boundary = effectBoundary();
  original(page, 'fullpanel-bottom-two-rows', full.pixels, bottom);
  compare(page, 'fullpanel-adds-visible-bottom-two-rows', full.pixels, crop8.pixels, bottom.mask, false);
  original(page, 'fullpanel-without-effect0', full.pixels, boundary.panel);
  state(await tick(page, 1, 'level-zero-Sleep-effect0'), 'level-change', 10);
  const effect0 = await capture(page, info, 'level-effect0'); original(page, 'effect0-original-indices', effect0.pixels, boundary.effect);
  compare(page, 'effect0-visible-after-fullpanel', effect0.pixels, full.pixels, boundary.effect.mask, false);
  for (let frame = 1; frame < 14; frame++) state(await tick(page, 10, `level-effect${frame}`), 'level-change', frame + 10);
  const finalEffect = await capture(page, info, 'level-effect13'); run.stage = 'level-retained-waits';
  for (const [dt, label, frame, enabled] of [
    [9, 'effect13-plus9', 23, false], [1, 'effect13-plus10', 24, false],
    [999, 'effect13-plus1009', 24, false], [1, 'effect13-plus1010-input', 25, true],
    [4999, 'input-plus4999', 25, true], [1, 'input-equals5000', 25, true],
  ] as const) {
    state(await tick(page, dt, label), 'level-change', frame);
    const value = await capture(page, info, label);
    const retained = retainedScreen();
    if (enabled) {
      // The full-screen continue control restores the map cursor at center.
      // The long step advances its two-frame animation once, without catch-up.
      expect(value.reading.ui.pointer).toEqual([320, 240]);
      const cursor = levelCursor(label === 'effect13-plus1010-input' ? 0 : 1);
      original(page, label + '-map-cursor', value.pixels, cursor);
      for (let i = 0; i < cursor.mask.length; i++) if (cursor.mask[i]) retained[i] = 0;
    }
    compare(page, label + '-retained-front-surface', value.pixels, finalEffect.pixels, retained);
    soft(mapDisplay(value.reading), label + ': no map submission').toEqual(mapDisplay(finalEffect.reading));
    soft((await diagnostic(page)).controls.some(row => row.id === 'level-continue' && row.enabled)).toBe(enabled);
  }
  await tick(page, 1, 'input-strictly-greater-than5000');
  soft((await raw(page)).cue).toBeNull(); await capture(page, info, 'chain-map-after-timeout');
  soft((await diagnostic(page)).controls.some(row => row.id === 'hud-mission' && row.enabled)).toBe(true);
  soft((await raw(page)).domain).toBe(run.domain);
}
test('interstitial original submissions retain map, stationery, full level panel and final waits', async ({ page }, info) => {
  test.setTimeout(360_000);
  const run: Run = { stage: 'frozen-input-preconditions', complete: false, errors: [], console: [], sources: [], operations: [], samples: [], comparisons: [], limitations: [
    'Manual visual clock and two imported domain entrypoints; controlled chain is not a naturally played route or original GUI run.',
    'The first map retains the released HUD button until envelope0. Its pixels are checked separately against the original three-frame bitmap.',
    'Source indices use the fixed original shared ready palette. This does not infer unrecorded BMP GDI mappings or original font/waveform fidelity.',
    'Retained-screen comparisons exclude the parked hotspot (639,479). During level input, visible cursor pixels are checked separately against mouse00.bmp at 640x480 DPR1.',
    'Audio device timing and physical sound are outside this visual regression.',
  ] }; runs.set(page, run);
  page.on('pageerror', error => run.errors.push(error.message));
  page.on('console', message => { if (['error', 'warning'].includes(message.type())) run.console.push({ type: message.type(), text: message.text(), location: message.location() }); });
  sourceChecks(); expect(countMask(retainedScreen())).toBe(640 * 480 - 1);
  await review(page, info); await chain(page, info);
  await expect(page.locator('#boot-status')).toBeHidden(); await expect(page.locator('vite-error-overlay')).toHaveCount(0);
  soft(run.errors).toEqual([]); soft(run.console.filter(row => row.type === 'error')).toEqual([]);
  unchangedInputs(); run.complete = true; run.stage = 'complete';
});
