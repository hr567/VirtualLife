// Unmodified public-command battle capture, then real canvas card/attack input.
// The oracle uses separately observed Windows GDI constructor indices and the
// active original effect palette; it never reads the runtime mapping catalog.
import { expect, test, type Page, type TestInfo } from './reference';
import { createHash } from 'node:crypto';
import { readFileSync } from '../support/resources';
import { control, diagnostic, freeze, importScenario, inspectState, open, ready, scenario } from './helpers';
import { png } from './images';

test.use({ viewport: { width: 640, height: 480 } });

interface OriginalObservation {
  sourceSha256: string;
  contexts: Record<string, { palette: number; observations: Record<string, number> }>;
  images: Record<string, { sourceSha256: string; width: number; height: number; sourcePalette: number }>;
  observations: Array<{ indexMap: number }>;
  indexMaps: number[][];
  palettes: Array<{ rgba: number[] }>;
  effectPalettes: Record<string, { sourceSha256: string; first: number; last: number; rgba: number[] }>;
}
const fixturePath = 'tests/fixtures/original-battle-portraits-gdi.json';
const originalBytes = readFileSync(fixturePath);
const original = JSON.parse(originalBytes.toString('utf8')) as OriginalObservation;
const manifest = JSON.parse(readFileSync('assets/manifest.json', 'utf8'));
const rules = JSON.parse(readFileSync('assets/catalog/rules.json', 'utf8')).battle;
const objects = new Map<string, { path: string }>(manifest.objects.map((row: { sha256: string; path: string }) => [row.sha256, row]));
const sha256 = (bytes: Uint8Array): string => createHash('sha256').update(bytes).digest('hex');
const captureName = 'recorded-battle-ordinary-playing';

function publicCaptureEvidence(): { source: string; sourceSha256: string; exportedSha256: string } {
  const catalog = JSON.parse(readFileSync('output/bevy-scenarios/manifest.json', 'utf8'));
  const entry = catalog.scenarios.find((row: { id: string }) => row.id === captureName);
  expect(entry.source).toBe('tests/fixtures/public-captures/battle-ordinary-playing.state.json');
  const sourceBytes = readFileSync(entry.source), exported = readFileSync(scenario(captureName));
  expect(sha256(sourceBytes)).toBe(entry.sourceSha256);
  expect(JSON.parse(exported.toString('utf8')).payload).toBe(sourceBytes.toString('utf8'));
  return { source: entry.source, sourceSha256: entry.sourceSha256, exportedSha256: sha256(exported) };
}

function originalBytesFor(resource: string): Buffer {
  const hash = manifest.resources[resource].sha256 as string;
  const bytes = readFileSync(objects.get(hash)!.path);
  expect(sha256(bytes), resource).toBe(hash);
  return bytes;
}
function source(resource: string): { width: number; height: number; indices: Uint8Array } {
  const observation = original.images[resource];
  expect(observation, `Independent original BMP observation: ${resource}`).toBeDefined();
  const bytes = originalBytesFor(resource);
  expect(sha256(bytes)).toBe(observation!.sourceSha256);
  expect(bytes.toString('ascii', 0, 2)).toBe('BM');
  expect(bytes.readUInt16LE(28)).toBe(8);
  expect(bytes.readUInt32LE(30)).toBe(0);
  const width = bytes.readInt32LE(18), signedHeight = bytes.readInt32LE(22), height = Math.abs(signedHeight);
  expect({ width, height }).toEqual({ width: observation!.width, height: observation!.height });
  expect({ width, height }).toEqual({ width: 48, height: 48 });
  const start = bytes.readUInt32LE(10), stride = Math.ceil(width / 4) * 4;
  const indices = new Uint8Array(width * height);
  for (let y = 0; y < height; y++) {
    const offset = start + (signedHeight > 0 ? height - 1 - y : y) * stride;
    indices.set(bytes.subarray(offset, offset + width), y * width);
  }
  return { width, height, indices };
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
async function until(page: Page, condition: (state: any) => boolean, milliseconds: number, limit: number, description: string): Promise<void> {
  for (let frame = 0; frame < limit; frame++) {
    const state = await battle(page);
    if (condition(state)) return;
    expect(state).toMatchObject({ phase: 'playing', help: false, resultStarted: false });
    await step(page, milliseconds);
  }
  expect(condition(await battle(page)), description).toBe(true);
}

async function compareVisiblePortraits(page: Page, info: TestInfo, name: string, renderer: string, expectedAttackPhase = 1): Promise<number> {
  await page.mouse.move(620, 470); await ready(page);
  const before = await inspectState(page), state = before.state.pending.state;
  expect(state).toMatchObject({ phase: 'playing', strongAttack: true, playerAttacking: true, attackPhase: expectedAttackPhase, enemyAttacking: false, resultStarted: false });
  const context = `${state.background}:${state.input.sex}:${state.playerClass}:${state.enemy}`;
  expect(context).toBe('6:1:27:0');
  const observed = original.contexts[context];
  expect(observed, 'Constructor palette for this unmodified public capture').toBeDefined();
  const palette = Uint8Array.from(original.palettes[observed!.palette]!.rgba);
  expect(palette).toHaveLength(256 * 4);
  const effect = original.effectPalettes[state.paletteResource];
  expect(effect, `Independently decoded active palette ${state.paletteResource}`).toBeDefined();
  expect(sha256(originalBytesFor(state.paletteResource))).toBe(effect!.sourceSha256);
  expect([effect!.first, effect!.last]).toEqual([62, 101]);
  expect(effect!.rgba).toHaveLength((effect!.last - effect!.first + 1) * 4);
  palette.set(effect!.rgba, effect!.first * 4);
  const actual = png(await page.locator('#game-canvas').screenshot({ path: info.outputPath(`${name}.png`) }));
  expect({ width: actual.width, height: actual.height }).toEqual({ width: 640, height: 480 });
  const portraits = rules.rendering.studentPortraits[state.input.sex][state.input.stage] as Array<{ resource: string }>;
  const results = portraits.flatMap((portrait, expression) => {
    if (state.playerPortraitTimers[expression] !== 0) return [];
    const resource = portrait.resource, image = source(resource), entry = original.images[resource]!;
    const observation = original.observations[observed!.observations[String(entry.sourcePalette)]!];
    expect(observation, `Observed constructor for ${resource}`).toBeDefined();
    const mapping = original.indexMaps[observation!.indexMap]!;
    expect(mapping).toHaveLength(256);
    const x = 300 + expression * 80, y = 100;
    let opaquePixels = 0, keyedPixels = 0, changedIndexPixels = 0, differences = 0, directSharedDifferences = 0, source70Pixels = 0;
    let firstDifference: unknown, source70Example: unknown;
    for (let row = 0; row < image.height; row++) for (let column = 0; column < image.width; column++) {
      const sourceIndex = image.indices[row * image.width + column]!, index = mapping[sourceIndex]!;
      // The native key is destination index 1 after construction. Its holes
      // reveal changing actors/background, so compare every opaque pixel and
      // report the exact independent key mask rather than borrowing actual RGB.
      if (index === 1) { keyedPixels++; continue; }
      opaquePixels++;
      if (index !== sourceIndex) changedIndexPixels++;
      const expected = palette.slice(index * 4, index * 4 + 4);
      const raw = palette.slice(sourceIndex * 4, sourceIndex * 4 + 4);
      const pixel = actual.rgba.slice(((y + row) * 640 + x + column) * 4, ((y + row) * 640 + x + column) * 4 + 4);
      const detail = { x: x + column, y: y + row, sourceIndex, destinationIndex: index,
        expected: Array.from(expected), actual: Array.from(pixel), rawShared: Array.from(raw) };
      if (sourceIndex === 70) { source70Pixels++; source70Example ??= detail; }
      if (raw.some((value, channel) => value !== expected[channel])) directSharedDifferences++;
      if (pixel.some((value, channel) => value !== expected[channel])) { differences++; firstDifference ??= detail; }
    }
    return [{ expression, resource, sourceSha256: entry.sourceSha256, x, y, pixels: image.width * image.height,
      opaquePixels, keyedPixels, changedIndexPixels, differences, directSharedDifferences, firstDifference, source70Pixels, source70Example }];
  });
  const after = await inspectState(page);
  expect(after.state, 'Screenshot and pixel inspection must preserve the domain').toEqual(before.state);
  await info.attach(`${name}-original-gdi-pixels`, { body: JSON.stringify({ renderer, scenario: captureName,
    publicCapture: publicCaptureEvidence(), originalFixture: fixturePath,
    originalFixtureSha256: sha256(originalBytes), originalExeSha256: original.sourceSha256,
    method: 'all opaque original BMP pixels through independent construction GDI indices, then active shared effect palette; destination-key holes excluded',
    context, paletteResource: state.paletteResource, effectSourceSha256: effect!.sourceSha256,
    clockMs: state.clockMs, playerPortraitTimers: state.playerPortraitTimers, results }), contentType: 'application/json' });
  expect(results.length).toBeGreaterThan(0);
  for (const result of results) {
    expect(result.opaquePixels).toBeGreaterThan(1000);
    expect(result.opaquePixels + result.keyedPixels).toBe(48 * 48);
    expect(result.source70Pixels).toBeGreaterThan(0);
    expect(result.directSharedDifferences, 'This frame must distinguish construction indices from direct shared-palette lookup').toBeGreaterThan(0);
    expect.soft(result.differences, `${name}/${result.resource}: every opaque portrait pixel must match original GDI`).toBe(0);
  }
  return results.length;
}

test('public ordinary battle keeps constructed portrait indices throughout the four-expression strong attack', async ({ page }, info) => {
  test.setTimeout(180_000);
  publicCaptureEvidence();
  const errors = await open(page); await freeze(page); await importScenario(page, captureName);
  const renderer = 'webgpu';

  await expect(page.locator('#game-canvas')).toHaveAttribute('data-renderer', renderer!);
  const initial = await battle(page);
  expect(initial).toMatchObject({ phase: 'playing', help: false, enemy: 0, background: 6, playerClass: 27,
    input: { sex: 1, stage: 2, career: -1 }, cardCount: 3 });
  expect(initial.cards.slice(0, initial.cardCount)).toMatchObject([{ kind: 4 }, { kind: 7 }, { kind: 1, attack: 27 }]);
  await until(page, state => !state.dealing, 101, 24, 'The existing public cards finish dealing');
  for (const index of [0, 2]) {
    await control(page, `选择战斗卡片 ${index + 1}`);
    await step(page, 1); // Public selectCard is applied by the next battle tick.
    expect((await battle(page)).selected[index]).toBe(true);
  }
  await until(page, state => state.playerTenths >= (state.playerCooldown + 1) * 10,
    101, 24, 'Original attack-button cooldown becomes ready');
  expect((await battle(page)).attackPower).toBe(54);
  await control(page, '出招'); await step(page, 1);
  expect(await battle(page)).toMatchObject({ playerAttacking: true, attackPhase: 0 });
  await until(page, state => state.strongAttack && state.playerAttacking && state.attackPhase === 1,
    101, 24, 'Two public cards reach the original strong-attack portrait phase');
  expect(await compareVisiblePortraits(page, info, 'strong-portraits-first', renderer!)).toBeGreaterThanOrEqual(1);
  await until(page, state => state.playerPortraitTimers.every((timer: number) => timer === 0),
    1, 4, 'The remaining original expression timers reach zero');
  expect(await compareVisiblePortraits(page, info, 'strong-portraits-four', renderer!)).toBe(4);
  await until(page, state => state.attackPhase === 2, 1, 32, 'Player actor finishes the portrait phase');
  expect(await battle(page)).toMatchObject({ phase: 'playing', playerAttacking: true, attackPhase: 2, resultStarted: false });
  expect((await battle(page)).drawnTitles[0], 'The original phase 1 to 2 tick still draws all four title glyphs').toBe(15);
  expect(await compareVisiblePortraits(page, info, 'strong-portraits-phase-boundary', renderer!, 2)).toBe(4);
  await step(page, 1);
  expect(await battle(page)).toMatchObject({ phase: 'playing', playerAttacking: true, attackPhase: 2, resultStarted: false });
  expect((await battle(page)).drawnTitles[0], 'The next original phase 2 tick clears the title drawing mask').toBe(0);
  await expect(page.locator('#game-canvas')).toHaveAttribute('data-renderer', renderer!);
  expect(errors).toEqual([]);
});
