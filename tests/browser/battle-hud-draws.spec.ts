// Public battle commands and real mouse input. Original device calls determine
// which HUD drawing belongs to the frame; original indexed art/GDI supplies RGB.
import { expect, test, type Page, type TestInfo } from './reference';
import { createHash } from 'node:crypto';
import { readFileSync } from '../support/resources';
import { control, diagnostic, freeze, importScenario, inspectState, open, ready, scenario } from './helpers';
import { png } from './images';

test.use({ viewport: { width: 640, height: 480 } });
const sha256 = (bytes: Uint8Array | string): string => createHash('sha256').update(bytes).digest('hex');
const captureName = 'recorded-battle-ordinary-playing';
const captureSource = 'tests/fixtures/public-captures/battle-ordinary-playing.state.json';
const captureSha256 = 'f4e491728a4c30e949779b177622c2e2b4a900e8ffbbf0818110f82e6f18eb33';
const nativePath = 'tests/fixtures/original-battle-hud-draws.json';
const gdiPath = 'tests/fixtures/original-battle-retained-gdi.json';
const gdiBytes = readFileSync(gdiPath), gdi = JSON.parse(gdiBytes.toString('utf8'));
const manifest = JSON.parse(readFileSync('assets/manifest.json', 'utf8'));
const buttonResource = 'install/pm0e/attack.bmp';
const buttonSha256 = 'e3c042e82a1962508745ca508d59d76bb87e341d210af998d2ab23a572ad7e2c';
const context = '6:1:27:0';
const cooldownResource = 'install/pm0e/pm0e07.bmp';
const cooldownSha256 = 'bc389156ff2dacb8254977c77b1a583233b0165fc3e84396b3fae5a8246eb3b4';
const hpResource = 'install/pm0e/pm0e03a.bmp';
const hpSha256 = '9ea106703a5bc4622914a76cb0fcca6baa7d9c9179af025ed7ded66625e18b97';

function publicCaptureEvidence(): unknown {
  const bytes = readFileSync(captureSource), exported = readFileSync(scenario(captureName));
  expect(sha256(bytes)).toBe(captureSha256);
  const envelope = JSON.parse(exported.toString('utf8'));
  expect(envelope.payload).toBe(bytes.toString('utf8'));
  expect(envelope.checksum).toBe(captureSha256);
  return { source: captureSource, sourceSha256: captureSha256, exportedSha256: sha256(exported) };
}

function bitmap(resource: string, expectedSha256: string): {
  width: number; height: number; indices: Uint8Array; mapping: number[]; palette: number[];
} {
  const meta = gdi.images[resource];
  expect(meta.sourceSha256).toBe(expectedSha256);
  expect(manifest.resources[resource].sha256).toBe(expectedSha256);
  const bytes = readFileSync(manifest.objects.find((entry: { sha256: string }) => entry.sha256 === expectedSha256).path);
  expect(sha256(bytes)).toBe(expectedSha256);
  expect(bytes.toString('ascii', 0, 2)).toBe('BM');
  expect([bytes.readUInt16LE(28), bytes.readUInt32LE(30)]).toEqual([8, 0]);
  const width = bytes.readInt32LE(18), height = bytes.readInt32LE(22), start = bytes.readUInt32LE(10), stride = Math.ceil(width / 4) * 4;
  expect([width, height]).toEqual([meta.width, meta.height]);
  const indices = new Uint8Array(width * height);
  for (let y = 0; y < height; y++) indices.set(bytes.subarray(start + (height - 1 - y) * stride, start + (height - 1 - y) * stride + width), y * width);
  const observation = gdi.observations[gdi.contexts[context].observations[String(meta.sourcePalette)]];
  expect(observation.sourcePalette).toBe(meta.sourcePalette); expect(observation.palette).toBe(gdi.contexts[context].palette);
  const mapping = gdi.indexMaps[observation.indexMap], palette = gdi.palettes[observation.palette].rgba;
  expect(mapping).toHaveLength(256); expect(palette).toHaveLength(1024); expect(mapping[1]).toBe(1);
  return { width, height, indices, mapping, palette };
}

async function battle(page: Page): Promise<any> {
  const pending = (await diagnostic(page)).snapshot.pending as any;
  expect(pending).toMatchObject({ kind: 'battle', game: 'ordinary' });
  return pending.state;
}

async function step(page: Page, milliseconds: number): Promise<void> {
  await ready(page);
  const before = await battle(page);
  await page.evaluate(frameMs => window.__virtualLifeBevy!.input!({ frameMs }), milliseconds);
  await expect.poll(async () => (await battle(page)).clockMs).toBe(before.clockMs + milliseconds);
  await ready(page);
}

async function preparePublicAttack(page: Page): Promise<void> {
  await importScenario(page, captureName);
  expect(await battle(page)).toMatchObject({ phase: 'playing', help: false, background: 6,
    input: { sex: 1, stage: 2, career: -1 }, playerClass: 27, enemy: 0, cardCount: 3 });
  expect((await battle(page)).cards.slice(0, 3)).toEqual([
    { kind: 4, attack: 0, defense: 0 }, { kind: 7, attack: 0, defense: 0 }, { kind: 1, attack: 27, defense: 6 },
  ]);
  for (let frame = 0; frame < 24 && (await battle(page)).dealing; frame++) await step(page, 101);
  expect((await battle(page)).dealing).toBe(false);
  for (const index of [0, 2]) {
    await control(page, `选择战斗卡片 ${index + 1}`); await step(page, 1);
    expect((await battle(page)).selected[index]).toBe(true);
  }
  expect(await battle(page)).toMatchObject({ clockMs: 4073, attackPower: 54, cardCount: 3,
    selected: [true, false, true, false, false], playerAttacking: false, enemyAttacking: false,
    resultStarted: false, playerCooldown: 7 });
  const state = await battle(page);
  expect(state.playerTenths).toBeGreaterThanOrEqual(80);
  expect(state.playerSeconds).toBeGreaterThanOrEqual(7);
}

function originalSubmissionButton(): unknown {
  const bytes = readFileSync(nativePath), native = JSON.parse(bytes.toString('utf8'));
  expect(native.sourceSha256).toBe(gdi.sourceSha256);
  const sequence = native.cases.find((entry: { sequenceIndex: number }) => entry.sequenceIndex === 0);
  const frame = sequence.frames.find((entry: { index: number }) => entry.index === 18);
  expect(frame).toMatchObject({ index: 18, time: 1900, attack: true });
  expect(frame.hudBefore.playerAttacking).toBe(0);
  expect(frame.hudAfter.playerAttacking).toBe(1);
  expect(Boolean(frame.after.playerAttacking)).toBe(true);
  expect(frame.after.attackPower).toBe(69);
  const draws = frame.draws.filter((draw: { category: string }) => draw.category === 'button');
  expect(draws).toHaveLength(1);
  const draw = draws[0];
  expect(draw).toMatchObject({ kind: 'bitmap', resource: buttonResource, x: 465, y: 373, width: 49, height: 49,
    frame: 2, inputRelease: true, returnSite: '0045A1ED' });
  expect(draw.crop).toEqual([0, 98, 49, 147]);
  return { fixture: nativePath, fixtureSha256: sha256(bytes), originalExeSha256: native.sourceSha256,
    sequence: 0, frame: 18, time: 1900, attackPower: 69, draw,
    use: 'Actual native draw before accepting attack input; geometry/order only. The browser independently reaches attackPower 54 through its unchanged public capture.' };
}

function originalDamageBoundaries(): { cooldown: unknown; hp: unknown } {
  const bytes = readFileSync(nativePath), native = JSON.parse(bytes.toString('utf8'));
  expect(native.sourceSha256).toBe(gdi.sourceSha256);
  const sequence = native.cases.find((entry: { sequenceIndex: number }) => entry.sequenceIndex === 0);
  const reset = sequence.frames.find((entry: { index: number }) => entry.index === 142);
  expect(reset.hudBefore).toMatchObject({ playerTenths: 213, playerAttacking: 1, enemyHp: 60 });
  expect(reset.hudAfter).toMatchObject({ playerTenths: 0, playerSeconds: 0, playerAttacking: 0, enemyHp: 0 });
  expect(reset.draws.filter((draw: { category: string }) => draw.category === 'cooldown')).toEqual([]);
  const panel = reset.draws.find((draw: { resource: string }) => draw.resource === cooldownResource);
  expect(panel).toMatchObject({ category: 'panel', kind: 'bitmap', x: 474, y: 43, width: 153, height: 16,
    crop: [0, 0, 153, 16], returnSite: '0042FC5A' });
  const flare = reset.draws.find((draw: { name: string }) => draw.name === 'ready1');
  expect(flare).toMatchObject({ category: 'animation', resource: 'install/pm0e/pm0e14.flc', x: 477, y: 45 });
  expect(flare.order).toBeGreaterThan(panel.order);

  const smooth = sequence.frames.find((entry: { index: number }) => entry.index === 143);
  expect(smooth.hudBefore).toMatchObject({ displayedEnemyHp: 60, enemyRemainder: 60, enemyBand: 0 });
  expect(smooth.hudAfter).toMatchObject({ displayedEnemyHp: 56, enemyRemainder: 56, enemyBand: 0 });
  const strips = smooth.draws.filter((draw: { category: string; resource: string; x: number; y: number }) =>
    draw.category === 'hp' && draw.resource === hpResource && draw.y === 23 && draw.x >= 16 && draw.x < 76);
  expect(strips).toHaveLength(60);
  expect(strips.map((draw: { x: number }) => draw.x)).toEqual(Array.from({ length: 60 }, (_, index) => index + 16));
  for (const strip of strips) expect(strip).toMatchObject({ kind: 'bitmap', width: 1, height: 10,
    crop: [0, 0, 1, 10], returnSite: '00431005' });
  expect(smooth.cachedWrites).toContainEqual(expect.objectContaining({ name: 'enemyRemainder', before: 60, after: 56,
    instruction: '00431418' }));
  const provenance = { fixture: nativePath, fixtureSha256: sha256(bytes), originalExeSha256: native.sourceSha256, sequence: 0 };
  return {
    cooldown: { ...provenance, frame: 142, time: reset.time, before: reset.hudBefore, after: reset.hudAfter, panel, flare,
      cooldownFills: [], use: 'Actual ready HUD is drawn before the attack clears its cooldown. The separate public attack deals 54 damage instead of this native attack.' },
    hp: { ...provenance, frame: 143, time: smooth.time, before: smooth.hudBefore, after: smooth.hudAfter,
      strips, cachedWrites: smooth.cachedWrites,
      use: 'Actual native calls draw the old 60-pixel bar before updating its cache to 56. The public attack below updates 60 to 57; the independently observed old-60 drawing is the same.' },
  };
}

function assertAnimationsOutside(state: any, bounds: { x: number; y: number; width: number; height: number }): void {
  for (const layer of state.layers) {
    const hash = manifest.resources[layer.resource].sha256;
    const media = manifest.objects.find((entry: { sha256: string }) => entry.sha256 === hash).media;
    expect(layer.x + media.width <= bounds.x || layer.x >= bounds.x + bounds.width
      || layer.y + media.height <= bounds.y || layer.y >= bounds.y + bounds.height,
      `Original animation bounds do not cover the sampled HUD: ${layer.resource}`).toBe(true);
  }
}

async function compareDamageBoundary(page: Page, info: TestInfo, mode: 'cooldown' | 'hp', nativeEvidence: unknown,
  progression: unknown): Promise<void> {
  const before = await inspectState(page), state = before.state.pending.state;
  expect(state).toMatchObject({ phase: 'playing', background: 6, enemy: 0, playerClass: 27,
    input: { sex: 1, stage: 2, career: -1 }, enemyHp: 6, enemyDamage: 54, playerAttacking: false,
    resultStarted: false, won: false, lost: false, text: '', drawnTitles: [0, 0] });
  const cooldown = mode === 'cooldown';
  expect(state.displayedEnemyHp).toBe(cooldown ? 60 : 57);
  if (cooldown) {
    expect(state.playerTenths).toBe(0); expect(state.playerSeconds).toBe(0);
    expect(state.layers.filter((layer: { resource: string }) => layer.resource === 'install/pm0e/pm0e14.flc'))
      .toMatchObject([{ resource: 'install/pm0e/pm0e14.flc', x: 477, y: 45 }]);
  }
  const bounds = cooldown ? { x: 474, y: 45, width: 3, height: 11 } : { x: 16, y: 23, width: 60, height: 10 };
  assertAnimationsOutside(state, bounds);
  const resource = cooldown ? cooldownResource : hpResource, hash = cooldown ? cooldownSha256 : hpSha256;
  const image = bitmap(resource, hash);
  expect([image.width, image.height]).toEqual(cooldown ? [153, 16] : [1, 10]);
  const name = cooldown ? 'damage-cooldown-reset' : 'first-enemy-hp-smoothing';
  const actual = png(await page.locator('#game-canvas').screenshot({ path: info.outputPath(name + '.png') }));
  expect([actual.width, actual.height]).toEqual([640, 480]);
  let checkedPixels = 0, differences = 0; let firstDifference: unknown;
  const expectedRgba: number[] = [];
  for (let y = 0; y < bounds.height; y++) for (let x = 0; x < bounds.width; x++) {
    const sourceIndex = image.indices[cooldown ? (y + 2) * image.width + x : y]!;
    const destinationIndex = image.mapping[sourceIndex]!;
    const expected = image.palette.slice(destinationIndex * 4, destinationIndex * 4 + 4);
    // All 600 HP points are opaque. The cooldown subset consists of the 27
    // nonblack opaque left-cap pixels identified solely from original artwork;
    // the ready flare begins at x477, beyond every sample at x474..476.
    if (cooldown && (destinationIndex === 1 || expected.slice(0, 3).every(value => value === 0))) continue;
    expect(destinationIndex).not.toBe(1);
    expect(destinationIndex < 62 || destinationIndex > 101, 'Attack effects cannot recolor these original HUD indices').toBe(true);
    const tx = bounds.x + x, ty = bounds.y + y;
    const pixel = actual.rgba.slice((ty * 640 + tx) * 4, (ty * 640 + tx) * 4 + 4);
    checkedPixels++; expectedRgba.push(...expected);
    if (pixel.some((value, channel) => value !== expected[channel])) {
      differences++; firstDifference ??= { x: tx, y: ty, sourceIndex, destinationIndex, expected, actual: Array.from(pixel) };
    }
  }
  expect(checkedPixels).toBe(cooldown ? 27 : 600);
  expect((await inspectState(page)).state, 'HUD sampling preserves all domain fields including RNG').toEqual(before.state);
  const renderer = await page.locator('#game-canvas').getAttribute('data-renderer');
  expect(renderer).toBe('webgpu');
  await info.attach(name + '-native-pixels', { body: JSON.stringify({ renderer, sourceEvidence: publicCaptureEvidence(),
    progression, nativeEvidence, context, originalGdi: gdiPath, originalGdiSha256: sha256(gdiBytes),
    resource, resourceSha256: hash, bounds, checkedPixels, differences, firstDifference,
    expectedRgbaSha256: sha256(Uint8Array.from(expectedRgba)), stateUnchanged: true, sourceUnchanged: true,
    state: { clockMs: state.clockMs, lastSeq: before.state.lastSeq, enemyHp: state.enemyHp, enemyDamage: state.enemyDamage,
      displayedEnemyHp: state.displayedEnemyHp, playerTenths: state.playerTenths, playerSeconds: state.playerSeconds,
      enemyTenths: state.enemyTenths, enemySeconds: state.enemySeconds, playerAttacking: state.playerAttacking,
      enemyAttacking: state.enemyAttacking, attackPhase: state.attackPhase, paletteResource: state.paletteResource, layers: state.layers },
    method: cooldown ? 'Preserve the native pre-reset cooldown panel; independently uncovered left-cap artwork precedes the flare.'
      : 'Preserve all 60 previously displayed HP columns on the first smoothing frame, matching actual native bitmap calls before the cache write.',
  }), contentType: 'application/json' });
  expect.soft(differences, `${name}: every independently visible original HUD pixel must match`).toBe(0);
}

test('public ordinary battle retains original button, cooldown and HP drawing boundaries', async ({ page }, info) => {
  test.setTimeout(300_000);
  const sourceEvidence = publicCaptureEvidence(), nativeEvidence = originalSubmissionButton();
  const damageEvidence = originalDamageBoundaries();
  const button = bitmap(buttonResource, buttonSha256);
  expect([button.width, button.height]).toEqual([49, 147]);
  // The original 24x24 cursor is anchored directly at the pointer. Keep the
  // real pointer inside the hitbox while proving its opaque source mask misses
  // every sampled button pixel; moving it to the center obscures the artwork.
  const pointer = { x: 513, y: 421 }, cursorResource = 'install/public/mouse01.bmp';
  const cursorSha256 = '35e0c8adf71724a5b30d985903c2057e9dc4e6c97762a94cb60b1e3eda6bd6c9';
  const shellBytes = readFileSync('assets/catalog/native-shell.json'), shell = JSON.parse(shellBytes.toString('utf8'));
  expect(shell.cursors.battle).toMatchObject({ resource: cursorResource, width: 24, height: 48, transparent: 1, static: true });
  expect(manifest.resources[cursorResource].sha256).toBe(cursorSha256);
  const cursor = readFileSync(manifest.objects.find((entry: { sha256: string }) => entry.sha256 === cursorSha256).path);
  expect(sha256(cursor)).toBe(cursorSha256);
  expect([cursor.toString('ascii', 0, 2), cursor.readUInt16LE(28), cursor.readUInt32LE(30),
    cursor.readInt32LE(18), cursor.readInt32LE(22)]).toEqual(['BM', 8, 0, 24, 48]);
  const cursorStart = cursor.readUInt32LE(10), cursorOverlap: Array<{ frame: number; samples: number; overlap: number }> = [];
  for (const frame of [1, 2]) {
    let samples = 0, overlap = 0;
    for (let y = 0; y < 49; y++) for (let x = 0; x < 49; x++) {
      if (button.mapping[button.indices[(frame * 49 + y) * 49 + x]!] === 1) continue;
      samples++;
      const cx = 465 + x - pointer.x, cy = 373 + y - pointer.y;
      if (cx >= 0 && cy >= 0 && cx < 24 && cy < 24 && cursor[cursorStart + (47 - cy) * 24 + cx] !== 1) overlap++;
    }
    expect(samples).toBe(frame === 2 ? 881 : 1055);
    expect(overlap, `Original cursor mask cannot cover any frame-${frame} button sample`).toBe(0);
    cursorOverlap.push({ frame, samples, overlap });
  }
  const cursorEvidence = { resource: cursorResource, sourceSha256: cursorSha256, sourceRect: [0, 0, 24, 24],
    anchor: '004596E0 blits directly at the input object x/y (+0x0c/+0x10); no hotspot subtraction',
    pointer, shellCatalogSha256: sha256(shellBytes), maskComparison: cursorOverlap };
  const errors = await open(page); await freeze(page); await preparePublicAttack(page);
  const renderer = 'webgpu';

  await expect(page.locator('#game-canvas')).toHaveAttribute('data-renderer', renderer!);
  await control(page, '出招');
  const canvas = (await page.locator('#game-canvas').boundingBox())!;
  await page.mouse.move(canvas.x + pointer.x * canvas.width / 640, canvas.y + pointer.y * canvas.height / 480);
  await ready(page); await step(page, 1);
  const before = await inspectState(page), state = before.state.pending.state;
  expect(before.presentation.pointer).toEqual([pointer.x, pointer.y]);
  expect(state).toMatchObject({ phase: 'playing', clockMs: 4074, background: 6, enemy: 0, playerClass: 27,
    input: { sex: 1, stage: 2, career: -1 }, playerAttacking: true, enemyAttacking: false,
    attackPower: 54, comboCount: 2, attackPhase: 0, cardCount: 1, resultStarted: false,
    usedSelected: [true, false, true, false, false], text: '', shownPlayerDamage: false, shownEnemyDamage: false });
  // No combo effect has drawn on the submission frame. Every actual animation
  // rectangle misses the entire button; foreground art/cards sit behind it.
  assertAnimationsOutside(state, { x: 465, y: 373, width: 49, height: 49 });
  const actual = png(await page.locator('#game-canvas').screenshot({ path: info.outputPath('attack-submission-button.png') }));
  expect([actual.width, actual.height]).toEqual([640, 480]);
  let checkedPixels = 0, differences = 0; let firstDifference: unknown;
  const expectedRgba: number[] = [];
  // The actual original mouse helper draws frame 2 on the successful release,
  // before the caller sets playerAttacking. Sample every non-key source pixel;
  // do not infer this frame from the post-release hover state of the modern UI.
  for (let y = 0; y < 49; y++) for (let x = 0; x < 49; x++) {
    const sourceIndex = button.indices[(98 + y) * 49 + x]!, destinationIndex = button.mapping[sourceIndex]!;
    if (destinationIndex === 1) continue;
    const expected = button.palette.slice(destinationIndex * 4, destinationIndex * 4 + 4);
    expectedRgba.push(...expected); checkedPixels++;
    const pixel = actual.rgba.slice(((373 + y) * 640 + 465 + x) * 4, ((373 + y) * 640 + 465 + x) * 4 + 4);
    if (pixel.some((value, channel) => value !== expected[channel])) {
      differences++; firstDifference ??= { x: 465 + x, y: 373 + y, sourceIndex, destinationIndex, expected, actual: Array.from(pixel) };
    }
  }
  expect(checkedPixels).toBe(881);
  expect((await inspectState(page)).state, 'HUD pixel inspection preserves all domain fields including RNG').toEqual(before.state);
  expect(publicCaptureEvidence()).toEqual(sourceEvidence);
  await expect(page.locator('#game-canvas')).toHaveAttribute('data-renderer', renderer!);
  await info.attach('attack-submission-native-button-pixels', { body: JSON.stringify({ renderer, sourceEvidence,
    nativeEvidence, cursorEvidence, context, originalGdi: gdiPath, originalGdiSha256: sha256(gdiBytes),
    resource: buttonResource, resourceSha256: buttonSha256, x: 465, y: 373, width: 49, height: 49, nativeFrame: 2,
    sourceRect: [0, 98, 49, 49], sample: 'Every original pressed-button source pixel whose GDI destination index differs from key 1',
    checkedPixels, differences, firstDifference, expectedRgbaSha256: sha256(Uint8Array.from(expectedRgba)),
    stateUnchanged: true, sourceUnchanged: true,
    state: { clockMs: state.clockMs, playerAttacking: state.playerAttacking, attackPhase: state.attackPhase,
      attackPower: state.attackPower, comboCount: state.comboCount, cardCount: state.cardCount, layers: state.layers },
  }), contentType: 'application/json' });
  expect(errors).toEqual([]);
  expect.soft(differences, 'The native button was already drawn before this attack became active').toBe(0);

  let ticksToDamage = 0, priorDamageFrame: any;
  for (; ticksToDamage < 240; ticksToDamage++) {
    const current = await battle(page);
    if (current.enemyHp === 6) break;
    expect(current).toMatchObject({ phase: 'playing', enemyHp: 60, displayedEnemyHp: 60,
      playerAttacking: true, resultStarted: false, attackPower: 54 });
    priorDamageFrame = { clockMs: current.clockMs, enemyHp: current.enemyHp, displayedEnemyHp: current.displayedEnemyHp,
      playerTenths: current.playerTenths, playerSeconds: current.playerSeconds, attackPhase: current.attackPhase };
    await step(page, 101);
  }
  expect(ticksToDamage, 'Normal animation ticks must finish the public 54-point attack').toBeLessThan(240);
  expect((await battle(page)).enemyHp).toBe(6);
  const progression = { startClockMs: 4074, ticksToDamage, millisecondsPerTick: 101, priorDamageFrame,
    input: 'No additional actions: real visible ticks advance the existing public attack to its natural damage settlement.' };
  await compareDamageBoundary(page, info, 'cooldown', damageEvidence.cooldown, progression);
  await step(page, 101);
  await compareDamageBoundary(page, info, 'hp', damageEvidence.hp, { ...progression, smoothingTicks: 1 });
  expect(publicCaptureEvidence()).toEqual(sourceEvidence);
  expect(errors).toEqual([]);
});

test('public ordinary battle retains the released button image when attack guards reject the click', async ({ page }, info) => {
  test.setTimeout(300_000);
  const sourceEvidence = publicCaptureEvidence();
  const releasePath = 'tests/fixtures/original-battle-button-release.json';
  const releaseBytes = readFileSync(releasePath), native = JSON.parse(releaseBytes.toString('utf8'));
  expect(sha256(releaseBytes)).toBe('ed6b53cf5720e61e5b5e7ea6d699a6758d88c999b8173b8ac0c55986fc3512d6');
  expect(native.sourceSha256).toBe(gdi.sourceSha256);
  expect(native.resource).toEqual({ name: buttonResource, sourceSha256: buttonSha256,
    width: 49, height: 147, frameHeight: 49 });
  const button = bitmap(buttonResource, buttonSha256);
  expect([button.width, button.height]).toEqual([49, 147]);
  const errors = await open(page); await freeze(page); await importScenario(page, captureName);
  // The original 24x24 cursor is anchored directly at the pointer. Keep the
  // real pointer inside the hitbox while proving its opaque source mask misses
  // every sampled button pixel; moving it to the center obscures the artwork.
  const pointer = { x: 513, y: 421 }, cursorResource = 'install/public/mouse01.bmp';
  const cursorSha256 = '35e0c8adf71724a5b30d985903c2057e9dc4e6c97762a94cb60b1e3eda6bd6c9';
  const shellBytes = readFileSync('assets/catalog/native-shell.json'), shell = JSON.parse(shellBytes.toString('utf8'));
  expect(shell.cursors.battle).toMatchObject({ resource: cursorResource, width: 24, height: 48, transparent: 1, static: true });
  expect(manifest.resources[cursorResource].sha256).toBe(cursorSha256);
  const cursor = readFileSync(manifest.objects.find((entry: { sha256: string }) => entry.sha256 === cursorSha256).path);
  expect(sha256(cursor)).toBe(cursorSha256);
  expect([cursor.toString('ascii', 0, 2), cursor.readUInt16LE(28), cursor.readUInt32LE(30),
    cursor.readInt32LE(18), cursor.readInt32LE(22)]).toEqual(['BM', 8, 0, 24, 48]);
  const cursorStart = cursor.readUInt32LE(10), cursorOverlap: Array<{ frame: number; samples: number; overlap: number }> = [];
  for (const frame of [1, 2]) {
    let samples = 0, overlap = 0;
    for (let y = 0; y < 49; y++) for (let x = 0; x < 49; x++) {
      if (button.mapping[button.indices[(frame * 49 + y) * 49 + x]!] === 1) continue;
      samples++;
      const cx = 465 + x - pointer.x, cy = 373 + y - pointer.y;
      if (cx >= 0 && cy >= 0 && cx < 24 && cy < 24 && cursor[cursorStart + (47 - cy) * 24 + cx] !== 1) overlap++;
    }
    expect(samples).toBe(frame === 2 ? 881 : 1055);
    expect(overlap, `Original cursor mask cannot cover any frame-${frame} button sample`).toBe(0);
    cursorOverlap.push({ frame, samples, overlap });
  }
  const cursorEvidence = { resource: cursorResource, sourceSha256: cursorSha256, sourceRect: [0, 0, 24, 24],
    anchor: '004596E0 blits directly at the input object x/y (+0x0c/+0x10); no hotspot subtraction',
    pointer, shellCatalogSha256: sha256(shellBytes), maskComparison: cursorOverlap };
  const renderer = 'webgpu';

  await expect(page.locator('#game-canvas')).toHaveAttribute('data-renderer', renderer!);
  expect(await battle(page)).toMatchObject({ phase: 'playing', help: false, background: 6,
    input: { sex: 1, stage: 2, career: -1 }, playerClass: 27, enemy: 0, cardCount: 3 });
  for (let frame = 0; frame < 40; frame++) {
    if ((await diagnostic(page)).controls.some(control => control.id === 'battle-attack')) break;
    await step(page, 100);
  }
  expect((await battle(page)).selected.some(Boolean)).toBe(false);

  async function ineffectiveRelease(name: 'ready-unselected' | 'enemy-attacking'): Promise<void> {
    const original = native.cases.find((entry: { name: string }) => entry.name === name);
    expect(original).toMatchObject({ name, baselineButtonVisible: true, baselineAttackAccepted: false,
      release: { entry: '00433E9B', endpoint: '00434186', attackAccepted: false, ruleStateUnchanged: true },
      nextHover: { entry: '00433E9B', endpoint: '00434186', attackAccepted: false, ruleStateUnchanged: true },
      nextHoverScope: 'same controlled guard state after rejected release' });
    expect(original.release.inputQueries.map((query: { returned: number }) => query.returned)).toEqual([1]);
    expect(original.nextHover.inputQueries.map((query: { returned: number }) => query.returned)).toEqual([0, 0, 1]);
    expect(original.release.draws).toHaveLength(1); expect(original.nextHover.draws).toHaveLength(1);
    for (const [sample, frame, returnSite] of [[original.release, 2, '0045A1ED'], [original.nextHover, 1, '0045A256']] as const) {
      expect(sample.draws[0]).toMatchObject({ category: 'button', kind: 'bitmap', resource: buttonResource,
        x: 465, y: 373, width: 49, height: 49, crop: [0, frame * 49, 49, (frame + 1) * 49], frame, returnSite });
    }
    const target = (await diagnostic(page)).controls.find(control => control.id === 'battle-attack');
    expect(target).toMatchObject({ enabled: true, bounds: { x: 465, y: 373, width: 49, height: 49 } });
    const canvas = (await page.locator('#game-canvas').boundingBox())!;
    await page.mouse.move(canvas.x + pointer.x * canvas.width / 640, canvas.y + pointer.y * canvas.height / 480);
    await expect.poll(async () => (await inspectState(page)).presentation.hover).toBe('battle-attack');
    await ready(page);
    const before = await inspectState(page), state = before.state.pending.state;
    expect(before.presentation.pointer).toEqual([pointer.x, pointer.y]);
    expect(state).toMatchObject({ phase: 'playing', playerAttacking: false, enemyAttacking: name === 'enemy-attacking',
      dealing: false, resultStarted: false, won: false, lost: false });
    expect(state.selected.some(Boolean)).toBe(name === 'enemy-attacking');
    const initialFrame = before.presentation.runtime.frame_number, initialTime = before.presentation.time_ms;
    await page.evaluate(() => {
      const canvas = document.querySelector<HTMLCanvasElement>('#game-canvas')!;
      const events: Array<{ type: string; button: number; isTrusted: boolean; pointerType: string }> = [];
      const observe = (event: PointerEvent) => events.push({ type: event.type, button: event.button,
        isTrusted: event.isTrusted, pointerType: event.pointerType });
      canvas.addEventListener('pointerdown', observe, { capture: true });
      canvas.addEventListener('pointerup', observe, { capture: true });
      (window as unknown as { __hudNoopMouse: unknown }).__hudNoopMouse = { events, stop: () => {
        canvas.removeEventListener('pointerdown', observe, { capture: true });
        canvas.removeEventListener('pointerup', observe, { capture: true });
      } };
    });
    await page.mouse.down();
    await expect.poll(async () => (await inspectState(page)).presentation.pressed).toBe('battle-attack');
    await ready(page);
    await page.mouse.up();
    await expect.poll(async () => (await inspectState(page)).presentation.pressed).toBeNull();
    const events = await page.evaluate(() => {
      const holder = window as unknown as { __hudNoopMouse?: { events: unknown[]; stop: () => void } };
      holder.__hudNoopMouse!.stop();
      const events = holder.__hudNoopMouse!.events; delete holder.__hudNoopMouse;
      return events;
    });
    expect(events).toEqual([
      { type: 'pointerdown', button: 0, isTrusted: true, pointerType: 'mouse' },
      { type: 'pointerup', button: 0, isTrusted: true, pointerType: 'mouse' },
    ]);
    const released = await inspectState(page);
    expect(released.state, `${name}: an ineffective physical click changes no domain field, sequence or RNG`).toEqual(before.state);
    expect(released.presentation.runtime.frame_number).toBe(initialFrame);
    expect(released.presentation.time_ms).toBe(initialTime);
    expect(released.presentation.hover).toBe('battle-attack');

    async function pixels(phase: string, nativeFrame: 0 | 1 | 2, elapsedFrames: number): Promise<void> {
      await ready(page);
      const inspected = await inspectState(page), current = inspected.state.pending.state;
      expect(inspected.presentation.runtime.frame_number).toBe(initialFrame + elapsedFrames);
      expect(inspected.presentation.time_ms).toBe(initialTime + elapsedFrames);
      expect(inspected.presentation).toMatchObject({ hover: 'battle-attack', pressed: null });
      expect(inspected.presentation.pointer).toEqual([pointer.x, pointer.y]);
      expect(current).toMatchObject({ phase: 'playing', background: 6, playerClass: 27, enemy: 0,
        playerAttacking: false, enemyAttacking: name === 'enemy-attacking', resultStarted: false });
      if (elapsedFrames === 0) expect(inspected.state).toEqual(before.state);
      assertAnimationsOutside(current, { x: 465, y: 373, width: 49, height: 49 });
      const actual = png(await page.locator('#game-canvas').screenshot({ path: info.outputPath(`${name}-${phase}.png`) }));
      expect([actual.width, actual.height]).toEqual([640, 480]);
      let checkedPixels = 0, differences = 0; let firstDifference: unknown;
      const expectedRgba: number[] = [];
      for (let y = 0; y < 49; y++) for (let x = 0; x < 49; x++) {
        const sourceIndex = button.indices[(nativeFrame * 49 + y) * 49 + x]!, destinationIndex = button.mapping[sourceIndex]!;
        if (destinationIndex === 1) continue;
        expect(destinationIndex < 62 || destinationIndex > 101, 'Attack effect palette cannot recolor the button').toBe(true);
        const expected = button.palette.slice(destinationIndex * 4, destinationIndex * 4 + 4);
        const pixel = actual.rgba.slice(((373 + y) * 640 + 465 + x) * 4, ((373 + y) * 640 + 465 + x) * 4 + 4);
        checkedPixels++; expectedRgba.push(...expected);
        if (pixel.some((value, channel) => value !== expected[channel])) {
          differences++; firstDifference ??= { x: 465 + x, y: 373 + y, sourceIndex, destinationIndex, expected, actual: Array.from(pixel) };
        }
      }
      expect(checkedPixels).toBe(nativeFrame === 2 ? 881 : 1055);
      expect((await inspectState(page)).state, `${name}/${phase}: pixel observation changes no domain state`).toEqual(inspected.state);
      await expect(page.locator('#game-canvas')).toHaveAttribute('data-renderer', renderer!);
      await info.attach(`${name}-${phase}-native-button-pixels`, { body: JSON.stringify({ renderer, sourceEvidence,
        nativeEvidence: { fixture: releasePath, fixtureSha256: sha256(releaseBytes), originalExeSha256: native.sourceSha256,
          case: original, use: 'Controlled original device queries establish release/next-hover drawing and caller rejection. The browser reaches its separate guard states through public commands and uses physical pointer events.' },
        context, originalGdi: gdiPath, originalGdiSha256: sha256(gdiBytes), resource: buttonResource, resourceSha256: buttonSha256,
        name, phase, events, cursorEvidence, nativeFrame, initialFrame, frame: inspected.presentation.runtime.frame_number,
        initialTime, time: inspected.presentation.time_ms, elapsedFrames, x: 465, y: 373, width: 49, height: 49,
        checkedPixels, differences, firstDifference, expectedRgbaSha256: sha256(Uint8Array.from(expectedRgba)),
        clickDomainUnchanged: true, observationDomainUnchanged: true, sourceUnchanged: true,
        state: { clockMs: current.clockMs, lastSeq: inspected.state.lastSeq, selected: current.selected,
          playerAttacking: current.playerAttacking, enemyAttacking: current.enemyAttacking, attackPhase: current.attackPhase, layers: current.layers },
        schedule: 'Freeze prevents logical frame advancement during mouse down/up and screenshots. N is pending release; N+1 is the normal input-before-advance release frame; N+2 is the next no-release hover frame. RAF settling alone advances none of these logical frames.',
      }), contentType: 'application/json' });
      expect.soft(differences, `${name}/${phase}: all original button pixels match native frame ${nativeFrame}`).toBe(0);
    }

    // Moving and releasing the pointer at frozen N leaves the last submitted
    // idle bitmap intact. The native release and hover draws occur on the
    // next two logical frames, even when the attack itself is rejected.
    await pixels('pending-release', 0, 0);
    await step(page, 1); await pixels('release-frame', 2, 1);
    await step(page, 1); await pixels('next-hover', 1, 2);
  }

  await ineffectiveRelease('ready-unselected');
  await control(page, '选择战斗卡片 1'); await step(page, 1);
  expect((await battle(page)).selected[0]).toBe(true);
  for (let frame = 0; frame < 150 && !(await battle(page)).enemyAttacking; frame++) await step(page, 100);
  expect((await battle(page)).enemyAttacking).toBe(true);
  await ineffectiveRelease('enemy-attacking');
  expect(publicCaptureEvidence()).toEqual(sourceEvidence);
  expect(errors).toEqual([]);
});
