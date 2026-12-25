// Public-command capture and real card/attack clicks. Expected pixels come
// directly from the original background BMP, outside all actors/palette bands.
import { expect, test, type Page, type TestInfo } from './reference';
import { createHash } from 'node:crypto';
import { readFileSync } from '../support/resources';
import { control, diagnostic, freeze, importScenario, inspectState, open, ready, scenario } from './helpers';
import { png } from './images';

test.use({ viewport: { width: 640, height: 480 } });

const captureName = 'recorded-battle-ordinary-playing';
const captureSource = 'tests/fixtures/public-captures/battle-ordinary-playing.state.json';
const captureSha256 = 'f4e491728a4c30e949779b177622c2e2b4a900e8ffbbf0818110f82e6f18eb33';
const backgroundResource = 'install/pm0e/pm0e01f.bmp';
const backgroundSha256 = 'f4d55171385dfa54984b7ba4389c62abe1f40e333536b7f6bf08c430bcedc2a9';
const cardResource = 'install/pm0e/kbe11.bmp';
const cardSha256 = '63eba5990fb934f1a6af7d62682e7fb9ed27c231bd02cccbf6b13492a01fd0cd';
const nativeReplayPath = 'tests/fixtures/original-battle.json';
const nativeReplayBytes = readFileSync(nativeReplayPath);
const nativeReplay = JSON.parse(nativeReplayBytes.toString('utf8'));
const nativeDrawsPath = 'tests/fixtures/original-battle-card-draws.json';
const nativeDrawsBytes = readFileSync(nativeDrawsPath);
const nativeDraws = JSON.parse(nativeDrawsBytes.toString('utf8'));
const comboPixelsPath = 'tests/fixtures/original-battle-combo-pixels.json';
const comboPixelsBytes = readFileSync(comboPixelsPath);
const comboPixels = JSON.parse(comboPixelsBytes.toString('utf8'));
const manifest = JSON.parse(readFileSync('assets/manifest.json', 'utf8'));
const objects = new Map<string, { path: string }>(manifest.objects.map((row: { sha256: string; path: string }) => [row.sha256, row]));
const sha256 = (bytes: Uint8Array): string => createHash('sha256').update(bytes).digest('hex');
const crop = { x: 284, y: 187, width: 15, height: 64 };

function publicCaptureEvidence(): { source: string; sourceSha256: string; exportedSha256: string } {
  const catalog = JSON.parse(readFileSync('output/bevy-scenarios/manifest.json', 'utf8'));
  const entry = catalog.scenarios.find((row: { id: string }) => row.id === captureName);
  expect(entry.source).toBe(captureSource);
  expect(entry.sourceSha256).toBe(captureSha256);
  const source = readFileSync(captureSource), exported = readFileSync(scenario(captureName));
  expect(sha256(source)).toBe(captureSha256);
  expect(JSON.parse(exported.toString('utf8')).payload).toBe(source.toString('utf8'));
  return { source: captureSource, sourceSha256: captureSha256, exportedSha256: sha256(exported) };
}

function bitmap(resource: string, expectedSha256: string): { width: number; height: number; indices: Uint8Array; palette: Uint8Array } {
  expect(manifest.resources[resource].sha256).toBe(expectedSha256);
  const bytes = readFileSync(objects.get(expectedSha256)!.path);
  expect(sha256(bytes), resource).toBe(expectedSha256);
  expect(bytes.toString('ascii', 0, 2)).toBe('BM');
  expect(bytes.readUInt16LE(28)).toBe(8);
  expect(bytes.readUInt32LE(30)).toBe(0);
  const width = bytes.readInt32LE(18), signedHeight = bytes.readInt32LE(22), height = Math.abs(signedHeight);
  const start = bytes.readUInt32LE(10), stride = Math.ceil(width / 4) * 4;
  const paletteStart = 14 + bytes.readUInt32LE(14), palette = new Uint8Array(256 * 4);
  expect(paletteStart + palette.length).toBeLessThanOrEqual(start);
  for (let index = 0; index < 256; index++) {
    palette.set([bytes[paletteStart + index * 4 + 2]!, bytes[paletteStart + index * 4 + 1]!, bytes[paletteStart + index * 4]!, 255], index * 4);
  }
  const indices = new Uint8Array(width * height);
  for (let y = 0; y < height; y++) {
    const offset = start + (signedHeight > 0 ? height - 1 - y : y) * stride;
    indices.set(bytes.subarray(offset, offset + width), y * width);
  }
  return { width, height, indices, palette };
}

function nativeReplayEvidence(): unknown {
  const decode = (index: number): any => {
    const row = nativeReplay.sequences[0].frames[index];
    return { time: row.time, select: row.select, attack: row.attack,
      ...Object.fromEntries(nativeReplay.frameFields.map((field: string, at: number) => [field, row.after[at]])) };
  };
  const selected = decode(17), submitted = decode(18), firstCombo = decode(19);
  expect(selected).toMatchObject({ time: 1800, select: 2, attackPower: 69, selected: [true, false, true, false, false] });
  expect(submitted).toMatchObject({ time: 1900, attack: true, cardCount: 1, comboCount: 2, attackPhase: 0, playerAttacking: 1, attackPower: 69 });
  expect(firstCombo).toMatchObject({ time: 2000, cardCount: 3, comboCount: 2, attackPhase: 0, playerAttacking: 1 });
  const comboLayer = (row: any): any[] => row.layers.filter((layer: number[]) => nativeReplay.trackNames[layer[0]!] === 'combo2');
  expect(comboLayer(submitted)).toEqual([]);
  expect(comboLayer(firstCombo)).toEqual([[nativeReplay.trackNames.indexOf('combo2'), 0, 233, 154]]);
  const nativeCase = nativeDraws.cases.find((entry: { sequence: number }) => entry.sequence === 0);
  expect(nativeDraws.sourceSha256).toBe('e725c9c7dd9de766cd1bf66dba18260858e447980c65efbd292a9cd3687ef4c0');
  for (const field of ['seed', 'input', 'persistent', 'step', 'mode']) {
    expect(nativeCase[field], `The independently traced original case preserves ${field}`).toEqual(nativeReplay.sequences[0][field]);
  }
  const submissionDraws = nativeCase.frames[18], firstComboDraws = nativeCase.frames[19];
  expect(submissionDraws).toMatchObject({ index: 18, time: 1900 });
  expect(firstComboDraws).toMatchObject({ index: 19, time: 2000 });
  const byCategory = (row: any, category: string): any[] => row.draws.filter((draw: { category: string }) => draw.category === category);
  expect(byCategory(submissionDraws, 'used'), 'Original virtual blits draw no combo cards on the attack-submission tick').toEqual([]);
  expect(byCategory(submissionDraws, 'hand')).toHaveLength(3);
  expect(byCategory(firstComboDraws, 'used')).toMatchObject([
    { slot: 0, kind: 0, x: 246, y: 187, returnSite: '00431F2F' },
    { slot: 2, kind: 6, x: 367, y: 187, returnSite: '00431F2F' },
  ]);
  return { fixture: nativeReplayPath, fixtureSha256: sha256(nativeReplayBytes), sequence: 0,
    submissionFrame: 18, submissionTime: submitted.time, firstComboFrame: 19,
    replayAttackPower: 69, publicCaptureAttackPower: 54,
    virtualBlits: { fixture: nativeDrawsPath, fixtureSha256: sha256(nativeDrawsBytes), originalExeSha256: nativeDraws.sourceSha256,
      submission: submissionDraws.draws, firstCombo: firstComboDraws.draws },
    scope: 'The unchanged original sequence and its independently traced virtual blits prove the corresponding input/draw boundary; its seeded hand differs from the public capture.' };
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
async function until(page: Page, condition: (state: any) => boolean, limit: number, description: string): Promise<void> {
  for (let frame = 0; frame < limit; frame++) {
    const state = await battle(page);
    if (condition(state)) return;
    expect(state).toMatchObject({ phase: 'playing', help: false, resultStarted: false, playerAttacking: false, enemyAttacking: false });
    await step(page, 101);
  }
  expect(condition(await battle(page)), description).toBe(true);
}

async function compareComboCard(page: Page, info: TestInfo, name: string, frameIndex: number, attackPhase: number): Promise<void> {
  await page.mouse.move(620, 470); await ready(page);
  const before = await inspectState(page), state = before.state.pending.state;
  expect(state).toMatchObject({ phase: 'playing', background: 6, enemy: 0, playerClass: 27,
    input: { sex: 1, stage: 2, career: -1 }, playerAttacking: true, enemyAttacking: false,
    attackPower: 54, comboCount: 2, cardCount: 3, attackPhase, resultStarted: false,
    usedSelected: [true, false, true, false, false] });
  expect(state.usedCards[2]).toEqual({ kind: 1, attack: 27, defense: 6 });
  expect(state.layers.filter((layer: { resource: string }) => layer.resource === 'install/pm0e/2t.flc'))
    .toMatchObject([{ resource: 'install/pm0e/2t.flc', x: 233, y: 154, frame: frameIndex }]);
  expect(comboPixels.gdi.context).toBe('6:1:27:0');
  expect(sha256(readFileSync(comboPixels.gdi.fixture))).toBe(comboPixels.gdi.fixtureSha256);
  expect(comboPixels.card).toMatchObject({ resource: 'install/pm0e/kbb01.bmp',
    sourceSha256: '6d0046a061256555e394b6105b714fda860a7628b1b6fb8275638ade6675bd4a',
    width: 53, height: 64, x: 367, y: 187, kind: 1, originalHandSlot: 2 });
  expect(comboPixels.combo).toMatchObject({ resource: 'install/pm0e/2t.flc',
    sourceSha256: 'eca6824531eb71f3e9cc4148851b5d75a0e3c2c9b1c7a24c9d2557949491508e',
    width: 208, height: 135, frameCount: 13, x: 233, y: 154 });
  expect(manifest.resources[comboPixels.combo.resource].sha256).toBe(comboPixels.combo.sourceSha256);
  expect(sha256(readFileSync(objects.get(comboPixels.combo.sourceSha256)!.path))).toBe(comboPixels.combo.sourceSha256);
  const sample = comboPixels.samples.find((entry: { frame: number }) => entry.frame === frameIndex);
  expect(sample).toBeDefined();
  expect(sample.visibleCardPixels).toBe(frameIndex === 0 ? 3363 : 3273);
  expect(sample.transparencyKey).toBe(1);
  expect(sample.frameIndicesSha256).toBe(comboPixels.combo.decodedFrames[frameIndex].indicesSha256);
  const mask = Buffer.from(sample.visibleMaskHex, 'hex');
  expect(mask).toHaveLength(Math.ceil(53 * 64 / 8));
  expect(sha256(mask)).toBe(sample.visibleMaskSha256);
  const card = bitmap(comboPixels.card.resource, comboPixels.card.sourceSha256);
  const observation = comboPixels.images[comboPixels.card.resource];
  expect(observation.sourceSha256).toBe(comboPixels.card.sourceSha256);
  const mapping = new Map<number, number>(observation.indexMap);
  const palette = Uint8Array.from(comboPixels.palette.rgba as number[]);
  expect(palette).toHaveLength(1024); expect(sha256(palette)).toBe(comboPixels.palette.sha256);
  const mappedIndices = Uint8Array.from(card.indices, index => {
    expect(mapping.has(index), `Independent GDI observation for card index ${index}`).toBe(true);
    return mapping.get(index)!;
  });
  expect(sha256(mappedIndices)).toBe(observation.mappedIndicesSha256);
  const actual = png(await page.locator('#game-canvas').screenshot({ path: info.outputPath(`${name}.png`) }));
  expect({ width: actual.width, height: actual.height }).toEqual({ width: 640, height: 480 });
  let checkedPixels = 0, differences = 0;
  let firstDifference: unknown;
  const expectedRgba: number[] = [];
  for (let row = 0; row < card.height; row++) for (let column = 0; column < card.width; column++) {
    const at = row * card.width + column;
    if ((mask[at >> 3]! & (1 << (at & 7))) === 0) continue;
    const sourceIndex = card.indices[at]!, destinationIndex = mappedIndices[at]!;
    expect(destinationIndex).not.toBe(1);
    expect(destinationIndex < 62 || destinationIndex > 101, 'Later effects cannot recolor the observed card indices').toBe(true);
    const x = comboPixels.card.x + column, y = comboPixels.card.y + row;
    const expected = palette.slice(destinationIndex * 4, destinationIndex * 4 + 4);
    expectedRgba.push(...expected); checkedPixels++;
    const pixel = actual.rgba.slice((y * 640 + x) * 4, (y * 640 + x) * 4 + 4);
    if (pixel.some((value, channel) => value !== expected[channel])) {
      differences++;
      firstDifference ??= { x, y, sourceIndex, destinationIndex, expected: Array.from(expected), actual: Array.from(pixel) };
    }
  }
  expect(checkedPixels).toBe(sample.visibleCardPixels);
  expect(sha256(Uint8Array.from(expectedRgba))).toBe(sample.expectedRgbaSha256);
  const after = await inspectState(page);
  expect(after.state, 'Combo pixel inspection preserves the exact domain frame').toEqual(before.state);
  const renderer = await page.locator('#game-canvas').getAttribute('data-renderer');
  expect(renderer).toBe('webgpu');
  await info.attach(`${name}-original-combo-card-pixels`, { body: JSON.stringify({
    renderer, publicCapture: publicCaptureEvidence(), originalPixelFixture: comboPixelsPath,
    originalPixelFixtureSha256: sha256(comboPixelsBytes), originalExeSha256: comboPixels.sourceSha256,
    gdi: comboPixels.gdi, combo: { resource: comboPixels.combo.resource, sourceSha256: comboPixels.combo.sourceSha256,
      frame: frameIndex, frameIndicesSha256: sample.frameIndicesSha256, transparencyKey: sample.transparencyKey },
    card: comboPixels.card, method: comboPixels.method, boundsEvidence: comboPixels.boundsEvidence,
    visibleMaskSha256: sample.visibleMaskSha256, expectedRgbaSha256: sample.expectedRgbaSha256,
    checkedPixels, differences, firstDifference, stateUnchanged: true,
    state: { clockMs: state.clockMs, attackPhase: state.attackPhase, attackPower: state.attackPower,
      comboCount: state.comboCount, cardCount: state.cardCount, usedSelected: state.usedSelected,
      paletteResource: state.paletteResource, layers: state.layers },
  }), contentType: 'application/json' });
  expect.soft(differences, `${name}: every independently visible original card pixel must match GDI`).toBe(0);
}

test('public ordinary battle does not draw combo cards before the first original combo draw', async ({ page }, info) => {
  test.setTimeout(180_000);
  const publicCapture = publicCaptureEvidence(), nativeReplayEvidenceValue = nativeReplayEvidence();
  const background = bitmap(backgroundResource, backgroundSha256), card = bitmap(cardResource, cardSha256);
  expect({ width: background.width, height: background.height }).toEqual({ width: 640, height: 480 });
  expect({ width: card.width, height: card.height }).toEqual({ width: 53, height: 64 });
  const errors = await open(page); await freeze(page); await importScenario(page, captureName);
  const renderer = 'webgpu';

  await expect(page.locator('#game-canvas')).toHaveAttribute('data-renderer', renderer!);
  expect(await battle(page)).toMatchObject({ phase: 'playing', help: false, enemy: 0, background: 6, playerClass: 27,
    input: { sex: 1, stage: 2, career: -1 }, cardCount: 3 });
  expect((await battle(page)).cards.slice(0, 3)).toEqual([
    { kind: 4, attack: 0, defense: 0 }, { kind: 7, attack: 0, defense: 0 }, { kind: 1, attack: 27, defense: 6 },
  ]);
  await until(page, state => !state.dealing, 24, 'The public hand finishes dealing');
  for (const index of [0, 2]) {
    await control(page, `选择战斗卡片 ${index + 1}`);
    await step(page, 1);
    expect((await battle(page)).selected[index]).toBe(true);
  }
  await until(page, state => state.playerTenths >= (state.playerCooldown + 1) * 10, 24, 'Original attack cooldown becomes ready');
  expect(await battle(page)).toMatchObject({ attackPower: 54, selected: [true, false, true, false, false] });
  await control(page, '出招'); await step(page, 1);
  await page.mouse.move(620, 470); await ready(page);
  const before = await inspectState(page), state = before.state.pending.state;
  expect(state).toMatchObject({ phase: 'playing', help: false, enemy: 0, background: 6,
    playerAttacking: true, enemyAttacking: false, attackPhase: 0, comboCount: 2, cardCount: 1,
    attackPower: 54, resultStarted: false, usedSelected: [true, false, true, false, false] });
  expect(state.usedCards[0]).toEqual({ kind: 4, attack: 0, defense: 0 });
  expect(state.usedCards[2]).toEqual({ kind: 1, attack: 27, defense: 6 });
  expect(state.cards[0]).toEqual({ kind: 7, attack: 0, defense: 0 });
  expect(state.layers.some((layer: { resource: string }) => layer.resource === 'install/pm0e/2t.flc')).toBe(false);
  // This crop is right of the entire enemy sprite (last x=283), left of the
  // player (first x=428), above the bottom panel, and below all top panels.
  // The attack-submission frame has no combo FLC layer over the background.
  const actual = png(await page.locator('#game-canvas').screenshot({ path: info.outputPath('attack-submission.png') }));
  expect({ width: actual.width, height: actual.height }).toEqual({ width: 640, height: 480 });
  let differences = 0, distinguishingPixels = 0, matchingPrematureCardPixels = 0;
  let firstDifference: unknown;
  const expectedCrop = new Uint8Array(crop.width * crop.height * 4), backgroundIndices = new Set<number>();
  for (let row = 0; row < crop.height; row++) for (let column = 0; column < crop.width; column++) {
    const x = crop.x + column, y = crop.y + row, index = background.indices[y * 640 + x]!;
    // 0..61 remains the original background band throughout this battle.
    expect(index).toBeGreaterThanOrEqual(2); expect(index).toBeLessThan(62); backgroundIndices.add(index);
    const expected = background.palette.slice(index * 4, index * 4 + 4);
    expectedCrop.set(expected, (row * crop.width + column) * 4);
    const pixel = actual.rgba.slice((y * 640 + x) * 4, (y * 640 + x) * 4 + 4);
    const cardIndex = card.indices[(y - 187) * 53 + x - 246]!;
    const earlyCard = card.palette.slice(cardIndex * 4, cardIndex * 4 + 4);
    if (cardIndex !== 1 && earlyCard.some((value, channel) => value !== expected[channel])) {
      distinguishingPixels++;
      if (pixel.every((value, channel) => value === earlyCard[channel])) matchingPrematureCardPixels++;
    }
    if (pixel.some((value, channel) => value !== expected[channel])) {
      differences++;
      firstDifference ??= { x, y, sourceBackgroundIndex: index, expected: Array.from(expected), actual: Array.from(pixel), prematureCardIndex: cardIndex, prematureCard: Array.from(earlyCard) };
    }
  }
  expect(distinguishingPixels, 'This original crop distinguishes the premature first card').toBe(948);
  const after = await inspectState(page);
  expect(after.state, 'Screenshot and independent pixel inspection preserve the domain').toEqual(before.state);
  expect(publicCaptureEvidence()).toEqual(publicCapture);
  const actualRenderer = await page.locator('#game-canvas').getAttribute('data-renderer');
  expect(actualRenderer).toBe(renderer);
  await info.attach('attack-submission-original-background', { body: JSON.stringify({
    renderer: actualRenderer, publicCapture, originalReplay: nativeReplayEvidenceValue,
    method: 'Independent original BMP background palette at an unoccluded crop; no product decoder, runtime scene, or actual screenshot supplies expected pixels.',
    background: { resource: backgroundResource, sourceSha256: backgroundSha256 },
    prematureCard: { resource: cardResource, sourceSha256: cardSha256, kind: 4, sourceSlot: 0, x: 246, y: 187 },
    crop, pixels: crop.width * crop.height, expectedCropSha256: sha256(expectedCrop),
    backgroundIndices: [...backgroundIndices].sort((a, b) => a - b), differences, firstDifference,
    distinguishingPixels, matchingPrematureCardPixels, stateUnchanged: true, sourceUnchanged: true,
    state: { clockMs: state.clockMs, attackPhase: state.attackPhase, attackPower: state.attackPower,
      comboCount: state.comboCount, cardCount: state.cardCount, usedSelected: state.usedSelected, usedCards: state.usedCards,
      paletteResource: state.paletteResource, layers: state.layers },
  }), contentType: 'application/json' });
  await step(page, 1);
  await compareComboCard(page, info, 'combo-first-frame', 0, 0);
  for (let frame = 0; frame < 32 && (await battle(page)).attackPhase === 0; frame++) {
    expect(await battle(page)).toMatchObject({ phase: 'playing', playerAttacking: true, enemyAttacking: false, resultStarted: false });
    await step(page, 101);
  }
  expect(await battle(page)).toMatchObject({ attackPhase: 1, playerAttacking: true, strongAttack: true });
  await compareComboCard(page, info, 'combo-final-transition-frame', 12, 1);
  expect(errors).toEqual([]);
  expect(differences, 'The native attack-submission frame must preserve every background pixel before any combo card draw').toBe(0);
});
