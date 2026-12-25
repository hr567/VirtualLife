// Native submission order and viewport geometry, independently rendered with
// the approved WQY atlas. Inert native GDI metrics are not pixel expectations.
import { expect, test, type Page, type TestInfo } from './reference';
import { createHash } from 'node:crypto';
import { readFileSync } from '../support/resources';
import { diagnostic, freeze, importScenario, inspectState, open, ready, scenario } from './helpers';
import { png } from './images';

test.use({ viewport: { width: 640, height: 480 } });
const sha256 = (value: Uint8Array | string): string => createHash('sha256').update(value).digest('hex');
const manifest = JSON.parse(readFileSync('assets/manifest.json', 'utf8'));
const nativePath = 'tests/fixtures/original-battle-phase-draws.json';
const palettePath = 'tests/fixtures/original-battle-retained-gdi.json';
const paletteBytes = readFileSync(palettePath), gdi = JSON.parse(paletteBytes.toString('utf8'));
const atlasPath = 'assets/catalog/glyphs.json', atlasBytes = readFileSync(atlasPath);
const atlas = JSON.parse(atlasBytes.toString('utf8'));
const glyphSha256 = '5e6618436a56285e96362f78246039aaa9290dde05cdf114490aeff202fcff16';
const panel = 'install/pm0e/pm0e11.bmp';
const introText = '让你侥幸得手一次，可别太得意了，接招吧！';
const resultText = '啊，天色不早了，我有夜盲症，今天只好放过你，下次我再收拾你。';
const sources = {
  intro: { scenario: 'battle-damage-text-opening', context: '3:1:4:8', text: introText,
    payloadSha256: '801cb771e1b8661decee2584995ec70e82cde5756e6026241f56d06a9be95159',
    scenarioSha256: 'a01bd4d6b8de47d0afff235176d1b6f4051b99022bc9a2abc51d01b8cab32153',
    background: 'install/pm0e/pm0e01d.bmp', foreground: 'install/pm0e/pm0e01d1.bmp' },
  result: { scenario: 'recorded-battle-ordinary-result', context: '6:1:27:0', text: resultText,
    payloadSha256: '975c1fe68054c3211dd69f1667b3a76a4709863d8211f5656618efa616f08960',
    scenarioSha256: 'd69b3d357d5c5125b14fc2ab97572d32022100700f54f65178846149ece4b951',
    background: 'install/pm0e/pm0e01f.bmp', foreground: null },
} as const;
type Kind = keyof typeof sources;
type Sample = { at: number; rgba: number[] };

function resourceBytes(resource: string, expectedSha256: string): Buffer {
  expect(manifest.resources[resource].sha256).toBe(expectedSha256);
  const bytes = readFileSync(manifest.objects.find((entry: { sha256: string }) => entry.sha256 === expectedSha256).path);
  expect(sha256(bytes)).toBe(expectedSha256); return bytes;
}

function sourceEvidence(kind: Kind): { state: Record<string, any>; evidence: unknown } {
  const source = sources[kind], bytes = readFileSync(scenario(source.scenario));
  expect(sha256(bytes)).toBe(source.scenarioSha256);
  const envelope = JSON.parse(bytes.toString('utf8'));
  expect(envelope.checksum).toBe(source.payloadSha256); expect(sha256(envelope.payload)).toBe(source.payloadSha256);
  let provenance: unknown;
  if (kind === 'intro') {
    const path = 'tests/fixtures/browser-battle-damage-text-route.json', routeBytes = readFileSync(path);
    expect(sha256(routeBytes)).toBe('dd07705ebb769f4f9c1dbb0483aa29939cfce115ae6d43db15af62c3382c86fd');
    const route = JSON.parse(routeBytes.toString('utf8'));
    expect(route.checkpoint.payload).toBe(envelope.payload); expect(route.checkpoint.commandPrefixLength).toBe(13233);
    expect(route.commands).toHaveLength(13353);
    for (const [index, command] of route.commands.entries()) {
      expect(command.seq).toBe(index + 1); expect(command.type).not.toBe('cheat');
      if (command.type === 'rollDice') expect(command.value ?? null).toBeNull();
    }
    provenance = { path, sha256: sha256(routeBytes), replayedPublicPrefix: 13233, routeCommands: 13353 };
  } else {
    const path = 'tests/fixtures/public-captures/battle-ordinary-result.state.json', raw = readFileSync(path);
    expect(sha256(raw)).toBe(source.payloadSha256); expect(raw.toString('utf8')).toBe(envelope.payload);
    provenance = { path, sha256: sha256(raw), method: 'Unmodified naturally reached life-probe activity checkpoint' };
  }
  const state = JSON.parse(envelope.payload).state;
  expect(state.pending).toMatchObject({ kind: 'battle', game: 'ordinary', state: { text: source.text, help: false } });
  return { state, evidence: { scenario: source.scenario, scenarioSha256: sha256(bytes), payloadSha256: envelope.checksum, provenance } };
}

function nativeEvidence(kind: Kind): unknown {
  const bytes = readFileSync(nativePath), native = JSON.parse(bytes.toString('utf8'));
  expect(sha256(bytes)).toBe('95c43aca0b629f5c3274fdb88c8c17637f258304e26e4b13dc21d30943d7fdd8');
  expect(native.sourceSha256).toBe('e725c9c7dd9de766cd1bf66dba18260858e447980c65efbd292a9cd3687ef4c0');
  expect(native.textMeasurementContract).toMatchObject({ tmHeight: 16, fullWidthAdvance: 16, asciiAdvance: 8 });
  expect(native.textLayoutAlgorithm).toMatchObject({ wrap: 'x + GetTextExtentPoint32A.cx > object.width; equality fits',
    lineHeight: 'GetTextMetricsA.tmHeight', extraCharacterSpacing: 0 });
  const selected = kind === 'intro'
    ? native.introCases.find((entry: any) => entry.name === 'timeout-equality-and-exit')
    : native.resultCases.find((entry: any) => entry.sequenceIndex === 3);
  expect(selected).toBeDefined();
  expect(selected.textObject).toMatchObject({ x: 120, y: 360, width: 400, viewportHeight: 100, backingHeight: 400,
    color: 0xffffff, scrollY: 0, font: { face: '宋体', width: 0, height: 16, weight: 700, createFontArguments: { charSet: 134 } } });
  const frames = kind === 'intro' ? selected.frames.slice(-2) : selected.frames.slice(-1);
  if (kind === 'intro') {
    expect(frames.map((frame: any) => [frame.time, frame.exitAccepted])).toEqual([[10000, false], [10001, true]]);
  } else {
    expect(selected.finished).toBe(true);
    expect(frames[0]).toMatchObject({ index: selected.executedPrefixLength - 1, time: 84000 });
    expect(selected.firstReward).toMatchObject({ afterFrameIndex: frames[0].index, time: frames[0].time, clockDeltaAfterFinalResult: 0 });
    expect(selected.firstReward.draws.map((draw: any) => draw.category)).toEqual(['background', 'bonusBoundary', 'submit']);
  }
  for (const frame of frames) {
    const talk = frame.draws.filter((draw: any) => draw.category === 'talk'); expect(talk).toHaveLength(1);
    expect(talk[0]).toMatchObject({ kind: 'bitmap', x: 120, y: 360, width: 400, height: 100,
      crop: [0, 0, 400, 100], returnSite: '0045BAA7', textObject: { color: 0xffffff, scrollY: 0 } });
    if (kind === 'result') expect(talk[0].text).toBe('哎，刚才我又想起伤心事，我没心情和你打了，就让你多活几天吧。');
    const submit = frame.draws.find((draw: any) => draw.category === 'submit'); expect(submit.order).toBeGreaterThan(talk[0].order);
    const bottom = frame.draws.filter((draw: any) => draw.resource === panel); expect(bottom.length).toBeGreaterThan(0);
    for (const draw of bottom) {
      expect(draw).toMatchObject({ x: 0, y: 356, width: 640, height: 104, crop: [0, 0, 640, 104] });
      expect(draw.order).toBeLessThan(talk[0].order);
    }
  }
  return { path: nativePath, sha256: sha256(bytes), exeSha256: native.sourceSha256, case: kind === 'intro' ? selected.name : selected.sequenceIndex,
    textObject: selected.textObject, frames: frames.map((frame: any) => ({ index: frame.index, time: frame.time, exitAccepted: frame.exitAccepted,
      draws: frame.draws.filter((draw: any) => ['talk', 'submit', 'background', 'foreground'].includes(draw.category) || draw.resource === panel) })),
    firstReward: selected.firstReward, textMeasurementContract: native.textMeasurementContract, layout: native.textLayoutAlgorithm,
    distinction: 'Native cases prove common helper geometry and submission boundaries. Natural checkpoint text is preserved independently; native Intro and randomized timeout Result use different exact strings. No inert GDI line positions or native RNG are reused as browser expectations.' };
}

// All chosen characters are GBK double-byte tokens. Preserve the original
// strict-overflow wrap test using the approved atlas advance, then clip to its
// 400x100 viewport. No application text, font or rasterization helper is used.
function glyphPixels(text: string, width = 400): { pixels: Set<number>; lines: string[]; linePixels: number[] } {
  expect(atlas).toMatchObject({ formatVersion: 2, pixelFormat: 'mono1', resource: 'derived/font/wqy-bitmaps.bin' });
  const bytes = resourceBytes(atlas.resource, glyphSha256), characters = Array.from(atlas.characters as string);
  const half = new Set(Array.from(atlas.halfWidthCharacters as string)), narrow = new Set(Array.from(atlas.narrowCharacters as string));
  const strike = atlas.strikes.find((entry: { height: number }) => entry.height === 16);
  expect(strike).toMatchObject({ offset: 378250, rowBytes: 2, bytesPerGlyph: 32 });
  const pixels = new Set<number>(), lines = [''], linePixels = [0]; let x = 0, y = 0;
  for (const ch of text) {
    const index = characters.indexOf(ch); expect(index, `Complete approved glyph: ${ch}`).toBeGreaterThanOrEqual(0);
    expect(half.has(ch) || narrow.has(ch), 'Both natural texts consist only of full-width tokens').toBe(false);
    const glyphWidth = 16, advance = glyphWidth + 1;
    if (x + advance > width) { x = 0; y += 16; lines.push(''); linePixels.push(0); }
    lines[lines.length - 1] += ch;
    const bit = (column: number, row: number): boolean => column >= 0 && column < glyphWidth
      && (bytes[strike.offset + index * strike.bytesPerGlyph + row * strike.rowBytes + Math.floor(column / 8)]! & (128 >> (column % 8))) !== 0;
    for (let row = 0; row < 16; row++) for (let column = 0; column <= glyphWidth; column++) {
      if (x + column < width && y + row < 100 && (bit(column, row) || bit(column - 1, row))) {
        pixels.add((360 + y + row) * 640 + 120 + x + column); linePixels[linePixels.length - 1]!++;
      }
    }
    x += advance;
  }
  return { pixels, lines, linePixels };
}

function mappedBitmap(resource: string, contextKey: string): { width: number; height: number; pixel: (x: number, y: number) => { index: number; rgba: number[] } | null } {
  const image = gdi.images[resource], bytes = resourceBytes(resource, image.sourceSha256);
  expect(bytes.toString('ascii', 0, 2)).toBe('BM'); expect([bytes.readUInt16LE(28), bytes.readUInt32LE(30)]).toEqual([8, 0]);
  const width = bytes.readInt32LE(18), height = bytes.readInt32LE(22), start = bytes.readUInt32LE(10), stride = Math.ceil(width / 4) * 4;
  expect([width, height]).toEqual([image.width, image.height]);
  const context = gdi.contexts[contextKey], observation = gdi.observations[context.observations[String(image.sourcePalette)]];
  expect(observation.palette).toBe(context.palette); expect(observation.sourcePalette).toBe(image.sourcePalette);
  const mapping = gdi.indexMaps[observation.indexMap], palette = gdi.palettes[observation.palette].rgba;
  return { width, height, pixel: (x, y) => {
    if (x < 0 || y < 0 || x >= width || y >= height) return null;
    const index = mapping[bytes[start + (height - 1 - y) * stride + x]!];
    return image.transparent && index === 1 ? null : { index, rgba: palette.slice(index * 4, index * 4 + 4) };
  } };
}

function pixelOracle(kind: Kind): { glyphs: ReturnType<typeof glyphPixels>; panelPixels: Sample[];
  outside: Sample[]; textUnderlay: Sample[]; rewardUnderlay: Sample[]; panelUnderlay: Sample[]; evidence: unknown } {
  const source = sources[kind], glyphs = glyphPixels(source.text);
  expect(glyphs.pixels.size).toBe(kind === 'intro' ? 1496 : 2210);
  expect(glyphs.lines).toEqual(kind === 'intro' ? [introText] : ['啊，天色不早了，我有夜盲症，今天只好放过你，下', '次我再收拾你。']);
  expect(glyphs.linePixels).toEqual(kind === 'intro' ? [1496] : [1614, 596]);
  const maskSha256 = sha256(JSON.stringify([...glyphs.pixels].sort((a, b) => a - b)));
  expect(maskSha256).toBe(kind === 'intro' ? 'bf9ebe8d8d9eed9a42afdb25260313aefe273951be1d1051d28a2f5a1aff1f5a'
    : '4b2fd0ed7ec589373864a12937d5c5610f3dddd288a619f52dda3d8fd7ab0961');
  const background = mappedBitmap(source.background, source.context), foreground = source.foreground ? mappedBitmap(source.foreground, source.context) : null;
  const bottom = mappedBitmap(panel, source.context); expect([bottom.width, bottom.height]).toEqual([640, 104]);
  const stable = (pixel: { index: number; rgba: number[] }): number[] => {
    expect(pixel.index < 62 || pixel.index > 101, 'The native dynamic palette range cannot recolor an expected sample').toBe(true);
    return pixel.rgba;
  };
  const underlay = (at: number, withPanel: boolean, withForeground = true): number[] => {
    const x = at % 640, y = Math.floor(at / 640);
    return stable((withPanel ? bottom.pixel(x, y - 356) : null) ?? (withForeground ? foreground?.pixel(x, y) : null) ?? background.pixel(x, y)!);
  };
  const panelPixels: Sample[] = [], panelUnderlay: Sample[] = [];
  for (let row = 0; row < 4; row++) for (let x = 0; x < 640; x++) {
    const value = bottom.pixel(x, row); if (!value) continue;
    const at = (356 + row) * 640 + x, rgba = stable(value), behind = underlay(at, false);
    expect(rgba).not.toEqual(behind); panelPixels.push({ at, rgba }); panelUnderlay.push({ at, rgba: behind });
  }
  expect(panelPixels).toHaveLength(1264);
  expect(sha256(Buffer.from(panelPixels.flatMap(sample => sample.rgba)))).toBe('ccf185131963bea5ae450cca118080949374b67d81c8fc0aed68dc673ef015a2');
  const outside = kind === 'result' ? [...glyphPixels(source.text, 640).pixels]
    .filter(at => at % 640 >= 520 && !glyphs.pixels.has(at)).map(at => ({ at, rgba: underlay(at, true) })) : [];
  if (kind === 'result') {
    expect(outside).toHaveLength(548);
    expect(sha256(Buffer.from(outside.flatMap(sample => sample.rgba)))).toBe('bec7901cdda6dda63460f43ec606da5d8fa753749cad89268021a0bbc0771445');
    for (const sample of outside) expect(sample.rgba).not.toEqual([255, 255, 255, 255]);
  }
  const textUnderlay = [...glyphs.pixels].map(at => ({ at, rgba: underlay(at, true) }));
  const rewardUnderlay = [...glyphs.pixels].map(at => ({ at, rgba: underlay(at, false, false) }));
  return { glyphs, panelPixels, outside, textUnderlay, rewardUnderlay, panelUnderlay,
    evidence: { text: source.text, lines: glyphs.lines, linePixels: glyphs.linePixels, glyphPixels: glyphs.pixels.size, maskSha256,
      atlas: atlasPath, atlasSha256: sha256(atlasBytes), glyphSha256, palettePath, paletteSha256: sha256(paletteBytes), context: source.context,
      background: source.background, foreground: source.foreground, panel, panelPixels: panelPixels.length, outsideClipPixels: outside.length,
      viewport: [120, 360, 400, 100], lineHeight: 16, fullWidthAdvance: 17,
      method: 'Original strict >width token wrapping and crop, approved WQY mono1 bits with one-pixel right bold dilation; independent original BMP indices and observed GDI mapping. Every expected sample is selected before reading the screenshot.' } };
}

async function step(page: Page, milliseconds: number, inputs: unknown[]): Promise<void> {
  await ready(page); const before = await inspectState(page), game = before.state.pending.state;
  await page.evaluate(frameMs => window.__virtualLifeBevy!.input!({ frameMs }), milliseconds);
  await expect.poll(async () => ((await diagnostic(page)).snapshot.pending as any).state.clockMs).toBe(game.clockMs + milliseconds);
  await ready(page); const after = await inspectState(page);
  expect(after.state.lastSeq).toBe(before.state.lastSeq + 1); expect(after.state.revision).toBe(before.state.revision + 1);
  expect(after.state.rng).toEqual(before.state.rng);
  inputs.push({ type: 'battleTick', elapsedMs: milliseconds, beforeSeq: before.state.lastSeq, afterSeq: after.state.lastSeq,
    beforeClock: game.clockMs, afterClock: after.state.pending.state.clockMs, rng: after.state.rng });
}

async function sample(page: Page, info: TestInfo, name: string, groups: Record<string, Sample[]>, evidence: unknown): Promise<void> {
  await ready(page); const before = await inspectState(page);
  expect(before.presentation.pointer).toEqual([620, 470]);
  const actual = png(await page.locator('#game-canvas').screenshot({ path: info.outputPath(name + '.png') }));
  expect([actual.width, actual.height]).toEqual([640, 480]);
  const results: Record<string, unknown> = {};
  for (const [group, samples] of Object.entries(groups)) {
    let differences = 0; let firstDifference: unknown;
    for (const { at, rgba } of samples) {
      const pixel = Array.from(actual.rgba.slice(at * 4, at * 4 + 4));
      if (pixel.some((value, channel) => value !== rgba[channel])) {
        differences++; firstDifference ??= { x: at % 640, y: Math.floor(at / 640), expected: rgba, actual: pixel };
      }
    }
    results[group] = { checkedPixels: samples.length, differences, firstDifference };
    expect.soft(differences, `${name}: ${group}`).toBe(0);
  }
  expect((await inspectState(page)).state, 'Sampling changes no saved field, clock or RNG').toEqual(before.state);
  const renderer = await page.locator('#game-canvas').getAttribute('data-renderer'); expect(renderer).toBe('webgpu');
  await info.attach(name + '-native-phase-pixels', { body: JSON.stringify({ renderer, evidence, results, stateUnchanged: true,
    state: { lastSeq: before.state.lastSeq, revision: before.state.revision, rng: before.state.rng, battle: before.state.pending.state } }), contentType: 'application/json' });
}

async function start(page: Page, kind: Kind): Promise<{ errors: string[]; source: ReturnType<typeof sourceEvidence>; native: unknown; oracle: ReturnType<typeof pixelOracle> }> {
  const source = sourceEvidence(kind), native = nativeEvidence(kind), oracle = pixelOracle(kind);
  const errors = await open(page); await freeze(page); await importScenario(page, sources[kind].scenario);
  expect((await inspectState(page)).state, 'Exact natural checkpoint, with no field or RNG patch').toEqual(source.state);
  await expect(page.locator('#game-canvas')).toHaveAttribute('data-renderer', 'webgpu');
  const box = (await page.locator('#game-canvas').boundingBox())!;
  await page.mouse.move(box.x + 620 * box.width / 640, box.y + 470 * box.height / 480); await ready(page);
  expect((await inspectState(page)).state).toEqual(source.state);
  return { errors, source, native, oracle };
}

test('natural Intro timeout submits its complete final talk before the first Playing drawing', async ({ page }, info) => {
  test.setTimeout(300_000);
  const { errors, source, native, oracle } = await start(page, 'intro'), inputs: unknown[] = [];
  expect(source.state).toMatchObject({ lastSeq: 13233, rng: { state: 4044568682, draws: 22980 },
    pending: { state: { phase: 'opening', clockMs: 0, background: 3, enemy: 8, playerClass: 4, showOpening: true } } });
  for (let index = 0; index < 26; index++) await step(page, 1, inputs);
  expect((await inspectState(page)).state.pending.state).toMatchObject({ phase: 'intro', clockMs: 26, phaseSince: 26, showOpening: true });
  await step(page, 1, inputs);
  expect((await inspectState(page)).state.pending.state).toMatchObject({ phase: 'intro', clockMs: 27, showOpening: false, text: introText });
  const white = [...oracle.glyphs.pixels].map(at => ({ at, rgba: [255, 255, 255, 255] }));
  await step(page, 9999, inputs);
  expect((await inspectState(page)).state.pending.state).toMatchObject({ phase: 'intro', clockMs: 10026, phaseSince: 26, text: introText });
  await sample(page, info, 'intro-at-timeout-equality', { completeTalk: white, bottomPanel: oracle.panelPixels },
    { source: source.evidence, native, oracle: oracle.evidence, inputs });
  await step(page, 1, inputs);
  expect((await inspectState(page)).state.pending.state).toMatchObject({ phase: 'playing', clockMs: 10027, text: '' });
  await sample(page, info, 'intro-final-submit-after-domain-exit', { completeTalk: white, bottomPanel: oracle.panelPixels },
    { source: source.evidence, native, oracle: oracle.evidence, inputs });
  await step(page, 1, inputs);
  expect((await inspectState(page)).state.pending.state).toMatchObject({ phase: 'playing', clockMs: 10028, text: '' });
  await sample(page, info, 'first-playing-no-old-talk', { noOldTalk: oracle.textUnderlay, bottomPanel: oracle.panelPixels },
    { source: source.evidence, native, oracle: oracle.evidence, inputs });
  expect(inputs).toHaveLength(30); expect((await inspectState(page)).state.lastSeq).toBe(13263); expect(errors).toEqual([]);
});

test('natural timeout Result wraps all text inside 400 pixels and submits its last panel before Reward', async ({ page }, info) => {
  test.setTimeout(300_000);
  const { errors, source, native, oracle } = await start(page, 'result'), inputs: unknown[] = [];
  expect(source.state).toMatchObject({ lastSeq: 1263, rng: { state: 1955181207, draws: 97 }, pending: { state: {
    phase: 'result', clockMs: 86691, phaseSince: 86691, background: 6, enemy: 0, playerClass: 27,
    resultStarted: true, remaining: 0, won: false, lost: false, text: resultText, bonus: null } } });
  const white = [...oracle.glyphs.pixels].map(at => ({ at, rgba: [255, 255, 255, 255] }));
  await step(page, 3999, inputs);
  expect((await inspectState(page)).state.pending.state).toMatchObject({ phase: 'result', clockMs: 90690, text: resultText });
  await sample(page, info, 'result-before-final-submit', { completeWrappedTalk: white, outsideTextViewport: oracle.outside, bottomPanel: oracle.panelPixels },
    { source: source.evidence, native, oracle: oracle.evidence, inputs });
  await step(page, 1, inputs);
  expect((await inspectState(page)).state.pending.state).toMatchObject({ phase: 'reward', clockMs: 90691,
    bonus: { valuePhase: 0, visible: false } });
  await sample(page, info, 'result-final-submit-after-domain-exit', { completeWrappedTalk: white, outsideTextViewport: oracle.outside, bottomPanel: oracle.panelPixels },
    { source: source.evidence, native, oracle: oracle.evidence, inputs });
  await step(page, 1, inputs);
  expect((await inspectState(page)).state.pending.state).toMatchObject({ phase: 'reward', clockMs: 90692,
    bonus: { valuePhase: 1, visible: false } });
  await sample(page, info, 'first-reward-no-result-talk-or-panel', { noOldTalk: oracle.rewardUnderlay, noOldPanel: oracle.panelUnderlay },
    { source: source.evidence, native, oracle: oracle.evidence, inputs,
      rewardBoundary: 'The first native reward submit immediately follows the last Result submit at the same native clock. These are separate submitted images; the Bevy driver requests one next 1ms frame. Bonus pixels remain absent in this independent natural state.' });
  expect(inputs).toHaveLength(3); expect((await inspectState(page)).state.lastSeq).toBe(1266); expect(errors).toEqual([]);
});
