// A naturally reached BG3 encounter: replayed public commands create the
// checkpoint; the browser visibly stops the spirit reel and advances real ticks.
import { expect, test, type Page, type TestInfo } from './reference';
import { createHash } from 'node:crypto';
import { readFileSync } from '../support/resources';
import { control, diagnostic, freeze, importScenario, inspectState, open, ready, scenario } from './helpers';
import { png } from './images';

test.use({ viewport: { width: 640, height: 480 } });
const sha256 = (value: Uint8Array | string): string => createHash('sha256').update(value).digest('hex');
const routePath = 'tests/fixtures/browser-battle-retained-route.json';
const routeBytes = readFileSync(routePath), route = JSON.parse(routeBytes.toString('utf8'));
const originalPath = 'tests/fixtures/original-battle-retained-gdi.json';
const originalBytes = readFileSync(originalPath), original = JSON.parse(originalBytes.toString('utf8'));
const manifest = JSON.parse(readFileSync('assets/manifest.json', 'utf8'));
const panelResource = 'install/pm0e/pm0e11.bmp';
const panelSha256 = '2823cec4b78e5b381ecf5c377be849a8e05356234824acab48fbf3636ad5638e';
const cardDrawsPath = 'tests/fixtures/original-battle-card-draws.json';
const cardDrawsBytes = readFileSync(cardDrawsPath), cardDraws = JSON.parse(cardDrawsBytes.toString('utf8'));

function sourceBytes(resource: string, expectedSha256: string): Buffer {
  expect(manifest.resources[resource].sha256).toBe(expectedSha256);
  const bytes = readFileSync(manifest.objects.find((entry: { sha256: string }) => entry.sha256 === expectedSha256).path);
  expect(sha256(bytes)).toBe(expectedSha256);
  return bytes;
}

// Decode only the first original selection-border frame, independently of the
// application. Its BRUN plane proves every sampled card highlight is uncovered.
function firstSelectionBorder(): { width: number; height: number; indices: Uint8Array; sha256: string } {
  const resource = 'install/pm0e/ktb.flc';
  const hash = '3e1aa815959a54f4ba594f6c1cdc0d71be48f194d822a427c5809cea16f3be8e';
  const bytes = sourceBytes(resource, hash), width = bytes.readUInt16LE(8), height = bytes.readUInt16LE(10);
  expect([bytes.readUInt16LE(4), bytes.readUInt16LE(6), width, height]).toEqual([0xaf12, 2, 68, 83]);
  const indices = new Uint8Array(width * height), chunks: number[] = [];
  let frame = 128;
  while (bytes.readUInt16LE(frame + 4) !== 0xf1fa) frame += bytes.readUInt32LE(frame);
  for (let chunk = frame + 16; chunk < frame + bytes.readUInt32LE(frame); chunk += bytes.readUInt32LE(chunk)) {
    const kind = bytes.readUInt16LE(chunk + 4); chunks.push(kind);
    if (kind !== 15) { expect([4, 18]).toContain(kind); continue; }
    let at = chunk + 6;
    for (let y = 0; y < height; y++) {
      const packets = bytes[at++]!; let x = 0;
      for (let packet = 0; packet < packets; packet++) {
        const count = bytes.readInt8(at++);
        if (count >= 0) {
          const value = bytes[at++]!; indices.fill(value, y * width + x, y * width + x + count); x += count;
        } else for (let pixel = 0; pixel < -count; pixel++) indices[y * width + x++] = bytes[at++]!;
      }
      expect(x).toBe(width);
    }
    expect(at).toBeLessThanOrEqual(chunk + bytes.readUInt32LE(chunk));
  }
  expect(chunks).toEqual([18, 4, 15]); expect(indices[0]).toBe(1);
  // Independent Pillow 13.0.0 palette-mode decode of the unchanged frame
  // chunks agrees byte-for-byte (the non-image Autodesk prefix was skipped).
  expect(sha256(indices)).toBe('fc00e9abb6fd0f70ed78e09ad1f79e7779c6de2961e49706c8bc3f5ae87805cb');
  return { width, height, indices, sha256: hash };
}

async function battleStep(page: Page): Promise<void> {
  const before = (await diagnostic(page)).snapshot.pending as { state: { clockMs: number } };
  await page.evaluate(() => window.__virtualLifeBevy!.input!({ frameMs: 1 }));
  await expect.poll(async () => ((await diagnostic(page)).snapshot.pending as typeof before).state.clockMs).toBe(before.state.clockMs + 1);
  await ready(page);
}

async function compareCardHighlights(page: Page, info: TestInfo, selected: boolean): Promise<void> {
  const before = await inspectState(page), state = before.state.pending.state;
  expect(state).toMatchObject({ phase: 'playing', background: 3, playerClass: 30, enemy: 1,
    input: { sex: 1, stage: 5, career: -1 }, help: false, showOpening: false,
    dealing: false, cardCount: 5, cardCapacity: 5, resultStarted: false, playerAttacking: false,
    enemyAttacking: false, hoveredCard: null, text: '', selected: [selected, false, false, false, false] });
  expect(state.cards[0]).toEqual({ kind: 4, attack: 0, defense: 0 });
  expect(state.cardX).toEqual([129, 196, 263, 330, 397]);
  expect(state.drawnBitmaps.hand.filter((draw: { slot: number }) => draw.slot === 0))
    .toEqual([{ slot: 0, kind: 4, selected, x: 129 }]);
  // Both normal and enlarged positions are also observed native virtual blits.
  // That earlier native run supplies geometry, not this public route's state.
  const native = cardDraws.cases.find((entry: { sequence: number }) => entry.sequence === 0).frames[selected ? 16 : 5];
  const geometry = native.draws.find((draw: { category: string; slot: number; selected: boolean; x: number }) =>
    draw.category === 'hand' && draw.slot === 0 && draw.selected === selected && draw.x === (selected ? 125 : 129));
  expect(geometry).toMatchObject({ x: selected ? 125 : 129, y: selected ? 372 : 378 });
  const x = geometry.x, y = geometry.y;
  const resource = selected ? 'install/pm0e/kbe11a.bmp' : 'install/pm0e/kbe11.bmp';
  const hash = selected ? '8c1e08cbdd0db8791957fd5602fabec6bccccfb1d2cbfad7477c48a1f90eea75'
    : '63eba5990fb934f1a6af7d62682e7fb9ed27c231bd02cccbf6b13492a01fd0cd';
  const bytes = sourceBytes(resource, hash), image = original.images[resource];
  expect(image.sourceSha256).toBe(hash); expect(bytes.toString('ascii', 0, 2)).toBe('BM');
  expect([bytes.readUInt16LE(28), bytes.readUInt32LE(30)]).toEqual([8, 0]);
  const width = bytes.readInt32LE(18), height = bytes.readInt32LE(22), start = bytes.readUInt32LE(10), stride = Math.ceil(width / 4) * 4;
  expect([width, height]).toEqual(selected ? [62, 77] : [53, 64]);
  const context = original.contexts['3:1:30:1'];
  const observation = original.observations[context.observations[String(image.sourcePalette)]];
  expect(observation.sourcePalette).toBe(image.sourcePalette); expect(observation.palette).toBe(context.palette);
  const mapping = original.indexMaps[observation.indexMap], palette = original.palettes[context.palette].rgba;
  expect(mapping[255]).toBe(45); expect(palette.slice(180, 184)).toEqual([254, 254, 252, 255]);
  const border = selected ? firstSelectionBorder() : null;
  if (selected) {
    expect(native.animationDraws.find((draw: { name: string }) => draw.name === 'selected0'))
      .toMatchObject({ resource: 'install/pm0e/ktb.flc', frame: 0, x: 122, y: 369 });
    expect(state.layers.filter((layer: { resource: string }) => layer.resource === 'install/pm0e/ktb.flc'))
      .toMatchObject([{ resource: 'install/pm0e/ktb.flc', frame: 0, x: 122, y: 369 }]);
  }
  expect(state.layers.some((layer: { resource: string }) => layer.resource === 'install/pm0e/ktl.flc')).toBe(false);
  const name = selected ? 'natural-bg3-selected-card' : 'natural-bg3-dealt-card';
  const actual = png(await page.locator('#game-canvas').screenshot({ path: info.outputPath(name + '.png') }));
  expect([actual.width, actual.height]).toEqual([640, 480]);
  let checkedPixels = 0, differences = 0; let firstDifference: unknown;
  for (let row = 0; row < height; row++) for (let column = 0; column < width; column++) {
    if (bytes[start + (height - 1 - row) * stride + column] !== 255) continue;
    // Do not exclude any highlights using the actual screenshot. Every original
    // source-255 pixel is visible, including beneath the selected border's key.
    if (border) expect(border.indices[(y + row - 369) * border.width + x + column - 122]).toBe(1);
    const expected = palette.slice(mapping[255] * 4, mapping[255] * 4 + 4);
    const pixel = actual.rgba.slice(((y + row) * 640 + x + column) * 4, ((y + row) * 640 + x + column) * 4 + 4);
    checkedPixels++;
    if (pixel.some((value, channel) => value !== expected[channel])) {
      differences++; firstDifference ??= { x: x + column, y: y + row, sourceIndex: 255,
        destinationIndex: 45, expected, actual: Array.from(pixel) };
    }
  }
  expect(checkedPixels).toBe(selected ? 1484 : 911);
  expect((await inspectState(page)).state, 'Card pixel inspection preserves the exact natural battle state').toEqual(before.state);
  const renderer = await page.locator('#game-canvas').getAttribute('data-renderer');
  expect(renderer).toBe('webgpu');
  await info.attach(name, { body: JSON.stringify({ renderer, context: '3:1:30:1', selected,
    sourceSha256: route.source.sha256, routeSha256: sha256(routeBytes), resource, resourceSha256: hash,
    originalFixture: originalPath, originalFixtureSha256: sha256(originalBytes), originalExeSha256: original.sourceSha256,
    geometry: { fixture: cardDrawsPath, fixtureSha256: sha256(cardDrawsBytes), sequence: 0, frame: native.index,
      draw: geometry, use: 'Native common slot geometry; this is not the naturally reached route.' },
    x, y, width, height, kind: 4, handSlot: 0, sourceIndex: 255, destinationIndex: 45,
    expectedRgba: [254, 254, 252, 255], checkedPixels, differences, firstDifference,
    border: border ? { resource: 'install/pm0e/ktb.flc', sourceSha256: border.sha256, frame: 0,
      x: 122, y: 369, key: 1, indicesSha256: sha256(border.indices), uncoveredHighlights: checkedPixels,
      independentDecoder: 'Pillow 13.0.0; unchanged frame chunks after skipping only the non-image Autodesk prefix',
      independentCheckSha256: '2dba0628656460578fa886ffdbfa62160f458fb0c3ab158f9c2960af683bb6ff' } : null,
    stateUnchanged: true, sourceUnchanged: true, lastSeq: before.state.lastSeq, clockMs: state.clockMs,
    cardCount: state.cardCount, cardX: state.cardX, drawnHand: state.drawnBitmaps.hand,
    method: 'Normal start/deal/select commands after the natural Intro; every original card source-255 pixel is checked against independent constructor GDI. First selected-border source frame independently proves all sampled pixels remain visible.',
  }), contentType: 'application/json' });
  expect(differences, `${name}: all original source-255 highlights must retain GDI construction colors`).toBe(0);
}

function provenance(): unknown {
  expect(route.source.sha256).toBe('7936afca27694d9e7e2c4cacb39ab21e0ddc9d17cfbe3fecaa173eee32f31035');
  expect(sha256(route.source.payload)).toBe(route.source.sha256);
  expect(route.commands).toHaveLength(1004);
  for (const command of route.commands) {
    expect(command.type).not.toBe('cheat');
    if (command.type === 'rollDice') expect(command.value).toBeNull();
  }
  expect(route.checkpoint.commandPrefixLength).toBe(942);
  const bytes = readFileSync(scenario(route.checkpoint.scenario)), envelope = JSON.parse(bytes.toString('utf8'));
  expect(sha256(envelope.payload)).toBe(route.checkpoint.sha256);
  expect(envelope.checksum).toBe(route.checkpoint.sha256);
  expect(route.checkpoint.sha256).toBe('fed26e0347f3365aad719bb49ad6a1cf829e6a067b33b7425a4d57eda6a25b76');
  return { source: route.source.path, sourceSha256: route.source.sha256, route: routePath,
    routeSha256: sha256(routeBytes), commands: route.commands.length, prefixCommandsReplayed: 942,
    checkpointSha256: route.checkpoint.sha256, scenarioSha256: sha256(bytes), method: route.method };
}

async function finishVisibleTransition(page: Page): Promise<{ frames: number; kinds: string[] }> {
  const initial = await inspectState(page);
  let current = initial, frames = 0;
  const kinds = new Set<string>();
  const blocking = (): boolean => Boolean(current.presentation.runtime.motion)
    || Boolean(current.presentation.runtime.sequence?.cues.length);
  // A settled domain command can queue native dice/walking/zoom frames. The
  // application deliberately pauses battle ticks until those visible cues end.
  // Advance only while such a blocker exists, and prove every frame leaves the
  // full domain (including RNG and the recorded command sequence) untouched.
  while (blocking() && frames < 256) {
    kinds.add(current.presentation.runtime.sequence?.cues[0]?.kind ?? 'motion');
    await page.evaluate(() => window.__virtualLifeBevy!.input!({ frameMs: 100 }));
    await ready(page);
    current = await inspectState(page);
    expect(current.state, 'Visible transition must not advance the public command route').toEqual(initial.state);
    frames++;
  }
  expect(blocking(), 'The original visible transition must finish before the next command').toBe(false);
  return { frames, kinds: [...kinds] };
}

test('natural BG3 battle preserves original GDI colors on every visible left-panel highlight', async ({ page }, info) => {
  test.setTimeout(240_000);
  const sourceEvidence = provenance();
  const errors = await open(page); await freeze(page); await importScenario(page, route.checkpoint.scenario);
  const renderer = 'webgpu';

  await expect(page.locator('#game-canvas')).toHaveAttribute('data-renderer', renderer!);
  expect((await diagnostic(page)).snapshot).toMatchObject({ lastSeq: 13273, turn: 35, cheatMode: null,
    pending: { kind: 'minigame', game: 'spiritSlots', state: { phase: 'spinning' } } });
  const visibleTransitions: { beforeSeq: number; frames: number; kinds: string[] }[] = [];
  for (const command of route.commands.slice(route.checkpoint.commandPrefixLength)) {
    const transition = await finishVisibleTransition(page);
    if (transition.frames) visibleTransitions.push({ beforeSeq: command.seq, ...transition });
    expect((await diagnostic(page)).snapshot.lastSeq).toBe(command.seq - 1);
    if (command.type === 'minigameAction') {
      expect(command).toMatchObject({ action: 'stop', index: 0 });
      await control(page, '停止神灵转盘');
    } else {
      expect(command.type).toMatch(/^(minigame|battle)Tick$/);
      await page.evaluate(frameMs => window.__virtualLifeBevy!.input!({ frameMs }), command.elapsedMs);
    }
    await expect.poll(async () => (await diagnostic(page)).snapshot.lastSeq).toBe(command.seq);
    await ready(page);
  }
  await page.mouse.move(620, 470); await ready(page);
  const before = await inspectState(page), state = before.state.pending.state;
  expect(before.state.lastSeq).toBe(route.target.lastSeq);
  // The reel now finishes on an earlier recorded tick, leaving more time in the intro.
  expect(state).toMatchObject({ phase: 'intro', clockMs: 98, background: 3, playerClass: 30, enemy: 1,
    input: { sex: 1, stage: 5, career: -1 }, help: false, showOpening: false });
  const context = `${state.background}:${state.input.sex}:${state.playerClass}:${state.enemy}`;
  expect(context).toBe('3:1:30:1');
  const observed = original.contexts[context], image = original.images[panelResource];
  expect(image.sourceSha256).toBe(panelSha256);
  expect(manifest.resources[panelResource].sha256).toBe(panelSha256);
  const object = manifest.objects.find((entry: { sha256: string }) => entry.sha256 === panelSha256);
  const bytes = readFileSync(object.path);
  expect(sha256(bytes)).toBe(panelSha256);
  expect(bytes.toString('ascii', 0, 2)).toBe('BM');
  expect(bytes.readUInt16LE(28)).toBe(8); expect(bytes.readUInt32LE(30)).toBe(0);
  const width = bytes.readInt32LE(18), height = bytes.readInt32LE(22), start = bytes.readUInt32LE(10), stride = Math.ceil(width / 4) * 4;
  expect({ width, height }).toEqual({ width: 640, height: 104 });
  const observation = original.observations[observed.observations[String(image.sourcePalette)]];
  expect(observation.sourcePalette).toBe(image.sourcePalette); expect(observation.palette).toBe(observed.palette);
  const mapping = original.indexMaps[observation.indexMap], palette = original.palettes[observed.palette].rgba;
  expect(mapping).toHaveLength(256); expect(palette).toHaveLength(1024);
  expect(mapping[255]).toBe(45);
  expect(palette.slice(45 * 4, 45 * 4 + 4)).toEqual([254, 254, 252, 255]);
  expect(palette.slice(255 * 4, 255 * 4 + 4)).toEqual([242, 242, 245, 255]);
  const actual = png(await page.locator('#game-canvas').screenshot({ path: info.outputPath('natural-bg3-intro-panel.png') }));
  expect({ width: actual.width, height: actual.height }).toEqual({ width: 640, height: 480 });
  let checkedPixels = 0, differences = 0;
  let firstDifference: unknown;
  // The native panel is at(0,356), above the actors/overlay. Intro text begins
  // at x120, so these original source highlights remain fully unobstructed.
  for (let y = 392; y <= 433; y++) for (let x = 0; x <= 104; x++) {
    const sourceIndex = bytes[start + (height - 1 - (y - 356)) * stride + x]!;
    if (sourceIndex !== 255) continue;
    checkedPixels++;
    const destinationIndex = mapping[sourceIndex], expected = palette.slice(destinationIndex * 4, destinationIndex * 4 + 4);
    const pixel = actual.rgba.slice((y * 640 + x) * 4, (y * 640 + x) * 4 + 4);
    if (pixel.some((value, channel) => value !== expected[channel])) {
      differences++;
      firstDifference ??= { x, y, sourceIndex, destinationIndex, expected, actual: Array.from(pixel) };
    }
  }
  expect(checkedPixels).toBe(724);
  const after = await inspectState(page);
  expect(after.state, 'Pixel inspection and screenshot preserve the naturally reached domain').toEqual(before.state);
  expect(provenance()).toEqual(sourceEvidence);
  await expect(page.locator('#game-canvas')).toHaveAttribute('data-renderer', renderer!);
  await info.attach('natural-bg3-intro-retained-panel', { body: JSON.stringify({ renderer, context,
    sourceSha256: route.source.sha256, routeSha256: sha256(routeBytes), sourceEvidence,
    originalFixture: originalPath, originalFixtureSha256: sha256(originalBytes), originalExeSha256: original.sourceSha256,
    resource: panelResource, resourceSha256: panelSha256, sourceIndex: 255, destinationIndex: 45,
    expectedRgba: [254, 254, 252, 255], rawSharedRgba: [242, 242, 245, 255], checkedPixels, differences, firstDifference,
    visibleTransitions,
    stateUnchanged: true, sourceUnchanged: true, clockMs: state.clockMs, phase: state.phase, showOpening: state.showOpening,
    method: 'Unmodified public source plus normal command replay; real browser stop control and ticks; original BMP indices and independently observed GDI mapping/palette supply every expected pixel.',
  }), contentType: 'application/json' });
  expect(errors).toEqual([]);
  expect(differences, 'All 724 naturally visible panel highlights must retain original construction GDI indices').toBe(0);
  await control(page, '开始战斗');
  expect((await inspectState(page)).state.pending.state).toMatchObject({ phase: 'intro', clockMs: state.clockMs, pendingStart: true });
  // Native input is consumed after the actors in the next Intro iteration.
  await battleStep(page);
  const started = (await inspectState(page)).state.pending.state;
  expect(started).toMatchObject({ phase: 'playing', clockMs: state.clockMs + 1 });
  expect(started).not.toHaveProperty('pendingStart');
  await page.mouse.move(620, 470); await ready(page);
  for (let frame = 0; frame < 40; frame++) {
    const pending = (await diagnostic(page)).snapshot.pending as { state: any }, current = pending.state;
    if (!current.dealing && current.cardCount === 5 && current.cardX.every((x: number, index: number) => x === [129, 196, 263, 330, 397][index])) break;
    expect(current).toMatchObject({ phase: 'playing', help: false, playerAttacking: false, enemyAttacking: false, resultStarted: false });
    await battleStep(page);
  }
  await compareCardHighlights(page, info, false);
  await control(page, '选择战斗卡片 1');
  await page.mouse.move(620, 470); await ready(page);
  await battleStep(page);
  await compareCardHighlights(page, info, true);
  expect(provenance()).toEqual(sourceEvidence);
  expect(errors).toEqual([]);
});
