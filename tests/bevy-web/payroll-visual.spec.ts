// AUDIT35: three single-entry cases, run once on BEFORE Canvas and once on each
// Canvas 2D regression (3 cases; runner uses workers=1/retries=0). Browser plugin
// not available. Manual visual clock, real import/controls, no injected steps.
import { expect, test, type Page, type TestInfo } from '@playwright/test';
import { readFile, writeFile } from 'node:fs/promises';
import path from 'node:path';
import { control, diagnostic, freeze, open, ready } from './helpers';
import { png, type Pixels } from './images';
import { ANIMATIONS, COUNTER, PANELS, controlledBundle, countMask, difference, indexed, layerMask, original,
  originalFrames, publicBundle, sha, shifted, sourcePins, terrainWitness, unchangedInputs, type Json } from './payroll-visual-oracle';

const soft = expect.configure({ soft: true });
interface Reading { domain: string; presentationJson: string; ui: Json; cue: Json | null; step: Json | null }
interface Run { mode: number; stage: string; complete: boolean; source?: Json; domain?: string; serial?: number;
  errors: string[]; console: Json[]; operations: Json[]; samples: Json[]; comparisons: Json[]; limitations: string[] }
const runs = new WeakMap<Page, Run>();
const stopFile = (info: TestInfo): string => path.join(info.project.outputDir, 'payroll-visual-precondition-stop.json');
const names = ['public-stable', 'controlled-promotion', 'controlled-demotion'];
const stringify = (value: unknown): string => JSON.stringify(value, (_key, item) => typeof item === 'bigint' ? item.toString() : item, 2);

test.use({ viewport: { width: 640, height: 482 }, deviceScaleFactor: 1 });
test.afterEach(async ({ page }, info) => {
  const run = runs.get(page);
  try {
    const closure = !page.isClosed() ? await raw(page).catch(() => null) : null;
    if (run) {
      const report = { schema: 'audit35-payroll-visual-v1', ...run, sourcePins, closure,
        identity: !page.isClosed() ? { url: page.url(), title: await page.title(), renderer: await page.locator('#game-canvas').getAttribute('data-renderer') } : null };
      const file = info.outputPath('payroll-visual.json'); await writeFile(file, stringify(report));
      await info.attach('payroll-visual.json', { path: file, contentType: 'application/json' });
    }
  } finally {
    // Route/hash/renderer/decoder failures stop later cases in this run. Product
    // assertions are soft and complete all their declared screenshot points.
    if (!run?.complete && info.status !== 'passed' && info.status !== 'skipped') {
      const reason = { test: info.title, stage: run?.stage, errors: info.errors.map(error => error.message),
        policy: 'Hard precondition failed; stop this run. No automatic retry, replacement source, or changed mask.' };
      const file = info.outputPath('precondition-failure.json'); await writeFile(file, stringify(reason));
      await info.attach('precondition-failure.json', { path: file, contentType: 'application/json' });
      try { await writeFile(stopFile(info), stringify(reason), { flag: 'wx' }); }
      catch (error) { if ((error as NodeJS.ErrnoException).code !== 'EEXIST') throw error; }
    }
  }
});

async function raw(page: Page): Promise<Reading> {
  const value = await page.evaluate(async () => {
    const result = await window.__virtualLifeBevy!.inspect!();
    return { domain: result.domain, presentationJson: result.presentationJson };
  });
  const ui = JSON.parse(value.presentationJson), cue = ui.runtime.sequence?.cues[0] ?? null;
  return { ...value, ui, cue, step: cue?.data?.steps?.[cue.frame] ?? null };
}
function mapDisplay(value: Reading): Json {
  const map = structuredClone(value.ui.runtime.map); delete map.clock;
  return { map, fpsFrames: value.ui.profile._fpsFrames ?? null, fps: value.ui.profile._fps ?? null };
}
async function tick(page: Page, milliseconds: number, label: string): Promise<Reading> {
  // frameMs=0 freezes this browser host, including zero-duration cues. Native
  // zero-Sleep submissions are sampled with one positive millisecond each;
  // bounce also gets a separately declared 301ms map-state stress interval.
  expect(milliseconds).toBeGreaterThan(0);
  const run = runs.get(page)!, before = await raw(page);
  await ready(page); await page.evaluate(ms => window.__virtualLifeBevy!.input!({ frameMs: ms }), milliseconds);
  await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)))); await ready(page);
  const after = await raw(page);
  run.operations.push({ label, milliseconds, before: { kind: before.cue?.kind, serial: before.cue?.serial, frame: before.cue?.frame, step: before.step },
    after: { kind: after.cue?.kind, serial: after.cue?.serial, frame: after.cue?.frame, step: after.step }, domainSha256: sha(after.domain) });
  if (run.domain) soft(after.domain, label + ': visual observation must not change domain/RNG').toBe(run.domain);
  return after;
}
async function capture(page: Page, info: TestInfo, label: string): Promise<{ pixels: Pixels; reading: Reading }> {
  const run = runs.get(page)!, reading = await raw(page), canvas = page.locator('#game-canvas');
  const box = await canvas.boundingBox(); expect(box && [box.width, box.height]).toEqual([640, 480]);
  const file = info.outputPath(label + '.png'), bytes = await canvas.screenshot({ path: file }), pixels = png(bytes);
  expect([pixels.width, pixels.height]).toEqual([640, 480]);
  let nonblack = 0; for (let i = 0; i < pixels.rgba.length; i += 4) if (pixels.rgba[i] || pixels.rgba[i + 1] || pixels.rgba[i + 2]) nonblack++;
  soft(nonblack, label + ': meaningful canvas pixels').toBeGreaterThan(100);
  const again = await raw(page); soft(again.domain).toBe(reading.domain);
  soft(again.presentationJson, label + ': screenshot and inspect do not advance frozen presentation').toBe(reading.presentationJson);
  run.samples.push({ label, pngSha256: sha(bytes), rgbaSha256: sha(pixels.rgba), nonblack, ...reading });
  await info.attach(label + '.png', { path: file, contentType: 'image/png' });
  return { pixels, reading };
}
function compare(run: Run, label: string, actual: Pixels, expected: Pixels, mask: Uint8Array, equal = true): Json {
  const result = difference(actual, expected, mask); run.comparisons.push({ label, equal, ...result });
  if (equal) soft(result.mismatched, label + ': exact RGB equality on the frozen witness').toBe(0);
  else soft(result.mismatched, label + ': the visible source makes a nonempty difference').toBeGreaterThan(0);
  return result;
}
function rectangle(x: number, y: number, width: number, height: number): Uint8Array {
  const mask = new Uint8Array(640 * 480);
  for (let row = Math.max(y, 0); row < Math.min(y + height, 480); row++) for (let col = Math.max(x, 0); col < Math.min(x + width, 640); col++) mask[row * 640 + col] = 1;
  return mask;
}
function remove(mask: Uint8Array, other: Uint8Array): Uint8Array {
  const result = mask.slice(); for (let i = 0; i < mask.length; i++) if (other[i]) result[i] = 0; return result;
}
async function importSource(page: Page, info: TestInfo, mode: number): Promise<void> {
  const run = runs.get(page)!; run.stage = 'source-preconditions';
  let envelopeJson: string, expectedImported: string;
  let domains: { imported: string; afterWorkstar: string; afterRoll: string } | undefined;
  if (mode === 0) {
    envelopeJson = publicBundle.envelopeJson;
    expect(sha(envelopeJson)).toBe('ea6bcfd25fdba6cc7b7f2c4d5b83ab016eb82c4f430bbe1c0aae5ba86c2678fe');
    const first = JSON.parse(publicBundle.originals[0].capture.utf8), second = JSON.parse(publicBundle.originals[1].capture.utf8);
    expect(sha(publicBundle.originals[0].capture.utf8)).toBe('457c059ace9f2d30ef17d25834ca4d8c976798b6bad1842525c8b6e7def19944');
    expect(sha(publicBundle.originals[1].capture.utf8)).toBe('40de9629c248605ed0199e66f6099c17caad1772dfa0f13469539be327c13d9f');
    expect(first.afterSaveJson).toBe(second.beforeSaveJson);
    domains = { imported: first.beforeSaveJson, afterWorkstar: first.afterSaveJson, afterRoll: second.afterSaveJson };
    expect([sha(domains.imported), sha(domains.afterWorkstar), sha(domains.afterRoll)]).toEqual([
      '3aecdbafc8f59d3281f9f3fe64c1a447f140c17f7df2be490c7a6e0084eed4c9', '91e5ae98ea10cdd35b84d2f8fc19c0fca4eb2c7b5f157355366912caf60937bc',
      '2f8a3357f50aaded9c824e15f7c1e15d22189c64b4c55d2d5d083974ec19594c']);
    expectedImported = domains.imported;
    run.source = { kind: 'public-workstar-chosen-die-route', domainHashes: Object.fromEntries(Object.entries(domains).map(([key, value]) => [key, sha(value)])), envelopeSha256: sha(envelopeJson) };
  } else {
    const entry = (controlledBundle.entrypoints as Json[]).find(value => value.name === `payday-${mode === 1 ? 'promotion' : 'demotion'}`)!;
    expect(entry).toBeDefined(); envelopeJson = entry.utf8;
    expect(Buffer.byteLength(envelopeJson)).toBe(mode === 1 ? 3908 : 3888);
    expect(sha(envelopeJson)).toBe(mode === 1 ? 'd16405f2c72ecf958fd7a93fdfe9c81e3b0adc1aeef51751961e11fa5ac7eb08' : '38ec97625fa62c2cdb8975a415386a63a3008881674b156af72c6fb96917a6e3');
    expectedImported = JSON.parse(envelopeJson).payload;
    const state = JSON.parse(expectedImported).state;
    expect(state).toMatchObject({ lastSeq: 1, revision: 1, mapId: 'social', tileId: 97, turn: 4,
      rng: { state: 255755822, draws: 23 }, pending: { kind: 'dialogue', dialogueId: 11040 },
      vm: { programCounter: 11019, pending: { nextNode: 20886 }, finished: false },
      actionQueue: [{ eventId: 24026, landed: true, spiritChecked: true }] });
    expect(state.careerLevels[0]).toBe(mode === 1 ? 1 : 4);
    expect(state.stats.intelligence).toBe(mode === 1 ? 9999 : 0);
    run.source = { kind: 'controlled-domain-precondition', name: entry.name, envelopeSha256: sha(envelopeJson), importedDomainSha256: sha(expectedImported), scope: entry.scope };
  }
  const envelope = JSON.parse(envelopeJson), imported = JSON.parse(expectedImported);
  expect(envelope.payload).toBe(expectedImported); expect(envelope.checksum).toBe(sha(expectedImported));
  expect(envelope.presentation).toBeUndefined(); expect(imported.presentation).toBeUndefined();
  await info.attach('source-envelope.json', { body: envelopeJson, contentType: 'application/json' });
  run.stage = 'open-and-real-import'; run.errors.push(...await open(page));
  await expect(page.locator('#game-canvas')).toHaveAttribute('data-renderer', 'canvas2d');
  expect(new URL(page.url()).hostname).toBe('127.0.0.1'); expect(new URL(page.url()).pathname).toBe('/VirtualLife/');
  expect(await page.evaluate(() => devicePixelRatio)).toBe(1);
  await freeze(page); await control(page, '继续游戏'); await control(page, '选择槽位 1');
  const chooser = page.waitForEvent('filechooser'); await control(page, '导入 .n2');
  await (await chooser).setFiles({ name: `${names[mode]}.vlsave.json`, mimeType: 'application/json', buffer: Buffer.from(envelopeJson) });
  await expect.poll(async () => (await diagnostic(page)).screen).toBe('Game'); await ready(page);
  expect((await raw(page)).domain).toBe(expectedImported);
  run.operations.push({ label: 'real-filechooser-import', domainSha256: sha(expectedImported) });
  if (mode === 0) {
    expect((await diagnostic(page)).snapshot).toMatchObject({ tileId: 142, canChooseDie: false, life: { profession: 4, professionLevel: 1 } });
    await page.locator('#game-canvas').focus();
    for (const key of 'workstar') { await page.keyboard.down(key); await ready(page); await page.keyboard.up(key); await ready(page); }
    expect((await raw(page)).domain).toBe(domains!.afterWorkstar);
    run.operations.push({ label: 'real-eight-workstar-key-edges', domainSha256: sha(domains!.afterWorkstar) });
    await control(page, '选择 7 点');
    expect((await raw(page)).domain).toBe(domains!.afterRoll); run.domain = domains!.afterRoll;
  } else {
    // Existing controlled saves resume their real dialogue command. No change
    // to the domain, RNG, effect or presentation is injected by this test.
    for (let n = 0; n < 180 && !(await diagnostic(page)).controls.some(row => row.label === '继续对话' && row.enabled); n++) await tick(page, 25, 'settle-import-dialogue');
    await control(page, '继续对话'); const result = await raw(page);
    expect(JSON.parse(result.domain).state.lastSeq).toBe(2); run.domain = result.domain;
    expect(result.domain).not.toBe(expectedImported);
  }
  run.operations.push({ label: mode === 0 ? 'real-visible-die-seven-release' : 'real-continue-dialogue-release', domainSha256: sha(run.domain!) });
  run.stage = 'seek-production-payroll';
  let first = await raw(page);
  for (let n = 0; n < 1000 && first.cue?.kind !== 'payroll'; n++) first = await tick(page, 25, 'pre-payroll-motion-or-transition');
  expect(first.cue?.kind).toBe('payroll'); expect(first.cue?.data.mode).toBe(mode); expect(first.cue?.frame).toBe(0);
  expect(first.cue?.data.career).toBe(mode === 0 ? 4 : 0);
  if (!first.cue?.started) first = await tick(page, 1, 'prime-original-first-submission');
  expect(first.cue?.frame).toBe(0); expect(first.step?.kind).toBe('open'); expect(first.cue?.data.stepMs ?? 0).toBe(0);
  run.serial = first.cue!.serial;
  if (mode === 0) expect(first.cue!.data.outcome).toEqual({ previousLevel: 1, level: 1, mastered: false, salary: 900, spouseSalary: 0, total: 900 });
  else expect(first.cue!.data.outcome.previousLevel).toBe(mode === 1 ? 1 : 4);
  await capture(page, info, 'production-payroll-first'); await page.mouse.move(639, 479); await ready(page);
}

async function finish(page: Page, info: TestInfo): Promise<void> {
  const run = runs.get(page)!; run.stage = 'finite-sequence-exit';
  for (let n = 0; n < 650 && (await raw(page)).ui.runtime.sequence?.cues?.length; n++) await tick(page, 1000, 'finite-exit');
  soft((await raw(page)).ui.runtime.sequence?.cues?.length ?? 0).toBe(0);
  soft((await diagnostic(page)).controls.some(row => row.enabled && row.bounds.width > 0)).toBe(true);
  await capture(page, info, 'after-sequence-controls-return');
  soft((await raw(page)).domain).toBe(run.domain);
  await expect(page.locator('#boot-status')).toBeHidden(); await expect(page.locator('vite-error-overlay')).toHaveCount(0);
  soft(run.errors).toEqual([]);
  // Browser warnings remain in the raw report and must be explained by
  // the root QA report. Console errors always fail; warnings never disappear.
  soft(run.console.filter(row => row.type === 'error')).toEqual([]);
  unchangedInputs(); run.complete = true; run.stage = 'complete';
}

for (const mode of [0, 1, 2]) test(`payroll visual ${names[mode]} retains original submitted pixels and capture boundaries`, async ({ page }, info) => {
  test.setTimeout(360_000);
  let blocked: string | null = null;
  try { blocked = await readFile(stopFile(info), 'utf8'); } catch (error) { if ((error as NodeJS.ErrnoException).code !== 'ENOENT') throw error; }
  test.skip(blocked !== null, 'Previous hard precondition failed; inspect this run before authorizing another execution.');
  const run: Run = { mode, stage: 'oracle-preconditions', complete: false, errors: [], console: [], operations: [], samples: [], comparisons: [], limitations: [
    'Manual visual time; no audio-device timing or original GUI claim.', 'Modes 1/2 import controlled domain preconditions, not natural promotion/demotion play.',
    'Source index masks and retained native submit relations; no payroll BMP GDI/font/waveform RGB-fidelity claim.',
    'A postfall screenshot proves capture stability relative to that submitted browser surface; it is not an original full-frame golden.',
  ] }; runs.set(page, run);
  page.on('pageerror', error => run.errors.push(error.message));
  page.on('console', message => { if (['error', 'warning'].includes(message.type())) run.console.push({ type: message.type(), text: message.text(), location: message.location() }); });
  const frames = originalFrames(mode), counterFrame = frames.find(row => row.layers.some((layer: Json) => layer.resource === COUNTER && layer.frame === 13))!;
  const counterLayer = counterFrame.layers.find((layer: Json) => layer.resource === COUNTER), counterMask = layerMask(counterLayer);
  expect(countMask(counterMask)).toBe(1584);
  const next = frames.find(row => row.index === counterFrame.index + 1)!;
  expect(next.at - counterFrame.at).toBe(525);
  const sleeps = (original(mode).calls as Json[]).filter(row => row.kind === 'Sleep' && row.at >= counterFrame.at && row.at < next.at).map(row => row.milliseconds);
  expect(sleeps).toEqual([25, 500]);
  const witness = mode === 0 ? terrainWitness() : null;
  await importSource(page, info, mode); run.stage = 'native-opening-and-counter';
  let panel: Awaited<ReturnType<typeof capture>> | undefined, counter12: Awaited<ReturnType<typeof capture>> | undefined;
  for (let i = 1; i <= counterFrame.index; i++) {
    const expected = frames[i]!, previous = frames[i - 1]!;
    await tick(page, Math.max(1, expected.at - previous.at), `native-submit-${expected.index}`);
    if (i === 9) panel = await capture(page, info, 'opening-full-panel');
    if (i === counterFrame.index - 1) counter12 = await capture(page, info, 'counter12');
  }
  expect(panel).toBeDefined(); expect(counter12).toBeDefined();
  const counter = await capture(page, info, 'counter13');
  // Establish that the reference screenshot really contains a visible stamp;
  // equality of two empty/unchanged panels cannot satisfy the wait regression.
  compare(run, 'counter13-distinguishes-panel', counter.pixels, panel!.pixels, counterMask, false);
  run.comparisons.push({ label: 'counter12-versus-counter13-diagnostic', ...difference(counter.pixels, counter12!.pixels, counterMask) });
  const map = mapDisplay(counter.reading), whole = rectangle(0, 0, 640, 480);
  run.stage = 'original-counter-no-submit-interval';
  for (const [dt, label] of [[24, 'counter-plus24'], [1, 'counter-plus25'], [499, 'counter-plus524']] as const) {
    await tick(page, dt, label); const retained = await capture(page, info, label);
    compare(run, label + '-visible-stamp', retained.pixels, counter.pixels, counterMask);
    compare(run, label + '-complete-submitted-surface', retained.pixels, counter.pixels, whole);
    soft(mapDisplay(retained.reading), label + ': no map draw during either original Sleep').toEqual(map);
  }
  await tick(page, 1, 'counter-plus525-native-next-submit');
  const transitioned = await capture(page, info, 'counter-plus525-native-next-submit');
  compare(run, '525ms-enters-next-visible-submission', transitioned.pixels, counter.pixels, whole, false);
  soft(transitioned.reading.cue?.serial).toBe(run.serial);

  if (mode < 2) {
    run.stage = 'native-main-animation';
    const animationFrames = frames.filter(row => row.layers.some((layer: Json) => layer.resource === ANIMATIONS[mode]));
    expect(animationFrames[0]!.index).toBe(next.index);
    const animation0 = animationFrames[0]!.layers.find((layer: Json) => layer.resource === ANIMATIONS[mode]);
    soft(transitioned.reading.step).toMatchObject({ kind: 'animation', frame: animation0.frame });
    if (mode === 0) {
      expect(transitioned.reading.cue?.data.snapshot).toMatchObject({ mapId: 'social', tileId: 120 });
      // A zero saved camera requests the actor-derived viewport; compose does
      // not write that derived position back into PresentationState.camera.
      const savedCamera = transitioned.reading.ui.camera as number[];
      const [actorX, actorY] = transitioned.reading.cue!.data.snapshot._actorPosition;
      const effectiveCamera = savedCamera.every(value => value === 0) && !transitioned.reading.ui.profile._cameraManual
        ? [actorX - 320, actorY - 245] : savedCamera;
      soft(effectiveCamera).toEqual(witness!.camera);
      compare(run, 'opening-panel-distinguishes-independent-terrain', panel!.pixels, witness!.pixels, witness!.mask, false);
      compare(run, 'salary-animation0-exposes-independent-terrain', transitioned.pixels, witness!.pixels, witness!.mask);
      run.comparisons.push({ label: 'terrain-witness-context', context: witness!.context, camera: witness!.camera, exclusions: witness!.exclusions });
    } else {
      const panelLayer = frames[9]!.layers.find((layer: Json) => layer.resource === PANELS[mode]);
      let reverseMask = layerMask(panelLayer); reverseMask = remove(reverseMask, layerMask(animation0, false));
      reverseMask = remove(reverseMask, layerMask(counterLayer, false)); reverseMask = remove(reverseMask, rectangle(0, 0, 640, 50));
      expect(countMask(reverseMask)).toBeGreaterThan(1000);
      compare(run, 'promotion-animation0-keeps-visible-panel', transitioned.pixels, panel!.pixels, reverseMask);
    }
    for (let i = 1; i < animationFrames.length; i++) {
      const row = animationFrames[i]!, previous = animationFrames[i - 1]!;
      await tick(page, Math.max(1, row.at - previous.at), `native-animation-submit-${row.index}`);
    }
    const last = await capture(page, info, 'last-native-animation');
    const lastLayer = animationFrames.at(-1)!.layers.find((layer: Json) => layer.resource === ANIMATIONS[mode]);
    soft(last.reading.step).toMatchObject({ kind: 'animation', frame: lastLayer.frame });
    if (mode === 0) { expect(lastLayer.frame).toBe(67); compare(run, 'salary-animation67-exposes-independent-terrain', last.pixels, witness!.pixels, witness!.mask); }
    else {
      const mapFrame = frames.at(-1)!; expect(mapFrame.layers).toEqual([{ kind: 'map', resource: 'controlled-map' }]);
      await tick(page, Math.max(1, mapFrame.at - animationFrames.at(-1)!.at), 'promotion-final-map-submit');
      const mapOnly = await capture(page, info, 'promotion-final-map'); soft(mapOnly.reading.step?.kind).toBe('map');
    }
  } else {
    run.stage = 'fall-postfall-capture';
    const bounce = (original(mode).phases as Json[]).find(row => row.kind === 'bounce')!, first = bounce.firstFrame as number;
    const postfall = frames[first - 1]!, falls = frames.filter(row => row.index >= next.index && row.index < postfall.index);
    const fallen = falls.at(-1)!.layers.find((layer: Json) => layer.kind === 'bitmap' && layer.resource !== PANELS[mode]);
    expect(fallen).toMatchObject({ x: 235, y: 240 });
    for (const row of falls.slice(1)) await tick(page, 1, `native-zero-sleep-fall-submit-${row.index}`);
    const fall = await capture(page, info, 'last-fall-y240');
    await tick(page, 1, 'native-zero-sleep-postfall-submit');
    const position = await capture(page, info, 'postfall-position-actual');
    const hasPostfall = position.reading.step?.kind === 'panel' && position.reading.cue?.serial === run.serial;
    soft(hasPostfall, 'Original submit30 must be a separate panel before bounce0').toBe(true);
    const panelLayer = postfall.layers.find((layer: Json) => layer.resource === PANELS[mode]);
    const panelMask = layerMask(panelLayer), fallImage = indexed(fallen.resource);
    let restoration = rectangle(fallen.x, fallen.y, fallImage.width, fallImage.height);
    restoration = remove(restoration, counterMask);
    for (let i = 0; i < restoration.length; i++) if (!panelMask[i]) restoration[i] = 0;
    expect(countMask(restoration)).toBeGreaterThan(1000);
    compare(run, 'fall-image-is-visible-before-postfall', fall.pixels, panel!.pixels, restoration, false);
    compare(run, 'postfall-restores-panel-under-fall-image', position.pixels, panel!.pixels, restoration);
    if (hasPostfall) {
      const captured = position.pixels, capturedHash = sha(captured.rgba), capturedMap = mapDisplay(position.reading);
      const firstBounce = frames[first]!, animation = firstBounce.layers.find((layer: Json) => layer.kind === 'animation');
      const opaque = layerMask(animation); expect(countMask(opaque)).toBe(7585);
      for (let i = 0; i < bounce.nextFrame - first; i++) {
        const row = frames[first + i]!;
        await tick(page, 301, `native-bounce-${i}-positive-time-stress`);
        const current = await raw(page); soft(mapDisplay(current), `bounce${i} must reuse captured map state`).toEqual(capturedMap);
        if (i === 0 || i === 16) {
          const screenshot = await capture(page, info, `bounce${i}`), captureLayer = row.layers.find((layer: Json) => layer.resource === 'controlled-map-capture');
          soft(screenshot.reading.step?.offsetY).toBe(captureLayer.y);
          const expected = shifted(captured, captureLayer.y), baseMask = i === 0 ? remove(whole, opaque) : whole;
          compare(run, `bounce${i}-complete-captured-surface-shift`, screenshot.pixels, expected, baseMask);
          if (i === 0) compare(run, 'bounce0-visible-overlay-distinguishes-postfall', screenshot.pixels, captured, opaque, false);
          else { expect(row.layers.some((layer: Json) => layer.kind === 'animation')).toBe(false); expect(captureLayer.y).toBe(-20); }
          expect(sha(captured.rgba)).toBe(capturedHash);
        }
      }
      await tick(page, 301, 'native-final-map-submission-resumes-map');
      const finalMap = await capture(page, info, 'demotion-final-map'); soft(finalMap.reading.step?.kind).toBe('map');
      soft(mapDisplay(finalMap.reading), 'map draw resumes after captured bounce').not.toEqual(capturedMap);
    } else {
      // BEFORE has no P. Keep its actual neighboring B and next frame, mark
      // capture invariance unavailable, and never invent a passing capture.
      run.limitations.push('Postfall missing: bounce capture comparisons are unavailable for this run; actual neighboring screenshots retained.');
      await tick(page, 301, 'missing-postfall-actual-next-submission'); await capture(page, info, 'missing-postfall-next-actual');
    }
  }
  await finish(page, info);
});
