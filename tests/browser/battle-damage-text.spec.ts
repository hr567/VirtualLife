// Actual native TextOutA order plus approved bundled WQY glyphs. This does not
// claim Windows GDI font rasterization, which the native fixture does not run.
import { expect, test, type Page, type TestInfo } from './reference';
import { createHash } from 'node:crypto';
import { readFileSync } from '../support/resources';
import { control, diagnostic, freeze, importScenario, inspectState, open, ready, scenario } from './helpers';
import { png } from './images';

test.use({ viewport: { width: 640, height: 480 } });
const sha256 = (value: Uint8Array | string): string => createHash('sha256').update(value).digest('hex');
const routePath = 'tests/fixtures/browser-battle-damage-text-route.json';
const routeBytes = readFileSync(routePath), route = JSON.parse(routeBytes.toString('utf8'));
const audioPath = 'tests/fixtures/browser-battle-damage-audio-calls.json';
const audioBytes = readFileSync(audioPath), audio = JSON.parse(audioBytes.toString('utf8'));
const nativePath = 'tests/fixtures/original-battle-damage-text.json';
const nativeBytes = readFileSync(nativePath), native = JSON.parse(nativeBytes.toString('utf8'));
const manifest = JSON.parse(readFileSync('assets/manifest.json', 'utf8'));
const atlasPath = 'assets/catalog/glyphs.json', atlasBytes = readFileSync(atlasPath);
const atlas = JSON.parse(atlasBytes.toString('utf8'));
const glyphSha256 = '5e6618436a56285e96362f78246039aaa9290dde05cdf114490aeff202fcff16';

function sourceEvidence(): unknown {
  expect(sha256(routeBytes)).toBe('dd07705ebb769f4f9c1dbb0483aa29939cfce115ae6d43db15af62c3382c86fd');
  expect(route.commands).toHaveLength(13353);
  expect(route.commands[0]).toMatchObject({ type: 'newGame', seed: 6, seq: 1,
    profile: { name: '神助回归', sex: 'female' } });
  for (const [index, command] of route.commands.entries()) {
    expect(command.seq).toBe(index + 1); expect(command.type).not.toBe('cheat');
    if (command.type === 'rollDice') expect(command.value ?? null).toBeNull();
  }
  for (const record of [route.source, route.checkpoint, route.target.before, route.target.after]) {
    expect(sha256(record.payload)).toBe(record.sha256);
  }
  expect(route.source.sha256).toBe('f1320f0e0eebfc7516bbb7b19e6b6a438eb18583c0c33235f9161f5539d44dbc');
  expect(route.checkpoint.commandPrefixLength).toBe(13233);
  expect(route.checkpoint.sha256).toBe('801cb771e1b8661decee2584995ec70e82cde5756e6026241f56d06a9be95159');
  expect(route.target.overlap).toEqual({ oldDamage: 17, newDamage: 135, oldFrames: 49,
    newFrames: 60, oldAttackPhase: 9, newAttackPhase: 0, godEffect: 1 });
  // This is independent historical Rust compatibility evidence, not native x86
  // audio evidence. Each expected serial counts actual old tick calls; retained
  // arrays on selectCard/attack and the two Intro bridge ticks add no calls.
  expect(sha256(audioBytes)).toBe('153e8a8d9c7e9e41dc911d7e7a804bfadabbbe147ab5a81e39f2c7dffd084dac');
  expect(audio).toMatchObject({ formatVersion: 1, sourceKind: 'pre-audit28-rust-game-session-replay',
    routePath, routeSha256: sha256(routeBytes), routeCommands: 13353,
    sourcePayloadSha256: route.source.sha256, checkpointPayloadSha256: route.checkpoint.sha256,
    checkpointCommandPrefix: 13233,
    sourceImplementation: { sha256: 'd19f417eb8e2d71188cd77972b28e07bfe1a1548ef99ea7efdd82cf520fa18ff' },
    checks: { sourcePayloadUnchanged: true, checkpointPayloadUnchanged: true,
      oldOrdinarySnapshotsWithoutSerial: 2075, visibleMatchedEndpoints: 93 } });
  expect(audio.endpoints).toHaveLength(93); expect(audio.visibleBridgeRows).toHaveLength(2);
  for (const bridge of audio.visibleBridgeRows) expect(bridge).toMatchObject({ sounds: [], soundStops: [], added: 0, expectedSerial: null });
  let serial = 0;
  for (const [index, endpoint] of audio.endpoints.entries()) {
    const seq = 13261 + index, command = route.commands[seq - 1];
    const added = command.type === 'battleTick' ? endpoint.sounds.length + endpoint.soundStops.length : 0;
    serial = (serial + added) >>> 0;
    expect(endpoint).toMatchObject({ seq, command, added, expectedSerial: serial });
  }
  expect(audio.endpoints.slice(-2).map((endpoint: any) => endpoint.expectedSerial)).toEqual([106, 107]);
  const bytes = readFileSync(scenario(route.checkpoint.scenario)), envelope = JSON.parse(bytes.toString('utf8'));
  expect(envelope.payload, 'Import the exact naturally generated opening; never rewrite a saved field').toBe(route.checkpoint.payload);
  expect(envelope.checksum).toBe(route.checkpoint.sha256);
  return { fixture: routePath, fixtureSha256: sha256(routeBytes), sourceSha256: route.source.sha256,
    checkpointSha256: route.checkpoint.sha256, sourceCommands: 13353, replayedPrefix: 13233,
    visibleSuffix: 120, scenarioSha256: sha256(bytes), method: route.method,
    audioSerialEvidence: { fixture: audioPath, fixtureSha256: sha256(audioBytes), sourceKind: audio.sourceKind,
      sourceImplementation: audio.sourceImplementation, matchedEndpoints: 93, targetSerials: [106, 107] } };
}

function originalTextEvidence(): { impact: any; following: any } {
  expect(sha256(nativeBytes)).toBe('6f6fc73af17286591e571a60a2488191fbdb5fdc44d2d1cc2351461077740ab3');
  expect(native.sourceSha256).toBe('e725c9c7dd9de766cd1bf66dba18260858e447980c65efbd292a9cd3687ef4c0');
  const sequence = native.cases.find((entry: { sequenceIndex: number }) => entry.sequenceIndex === 8);
  const frame = (index: number): any => sequence.frames.find((entry: { index: number }) => entry.index === index);
  const impact = frame(122), following = frame(123);
  expect(impact.before).toMatchObject({ enemyDamage: 38, enemyDamageFrames: 38, attackPhase: 9 });
  expect(impact.after).toMatchObject({ enemyDamage: 75, enemyDamageFrames: 60, attackPhase: 0 });
  for (const [row, text] of [[impact, 'HP减去38点!'], [following, 'HP减去75点!']] as const) {
    const draws = row.draws.filter((draw: { side: string }) => draw.side === 'enemy');
    expect(draws).toHaveLength(1);
    expect(draws[0]).toMatchObject({ text, x: 100, y: 2, color: 255, returnSite: '004313AE',
      font: { face: '宋体', height: 16, width: 0, weight: 700, createFontArguments: { charSet: 134 } },
      gdi: { backgroundMode: 1, color: 255, x: 100, y: 2, returnSite: '00458CD5' } });
  }
  const god = impact.animations.find((draw: { resource: string }) => draw.resource === 'install/pm0e/dx2.flc');
  expect(god).toMatchObject({ frame: 11, x: 0, y: 0 });
  expect(god.order).toBeGreaterThan(impact.draws[0].order);
  return { impact, following };
}

// Read the approved atlas directly, without calling the application renderer or
// any browser/system font. The native bold request is one-pixel right dilation.
function glyphPixels(text: string): Set<number> {
  expect(atlas).toMatchObject({ formatVersion: 2, pixelFormat: 'mono1', resource: 'derived/font/wqy-bitmaps.bin' });
  expect(manifest.resources[atlas.resource].sha256).toBe(glyphSha256);
  const bytes = readFileSync(manifest.objects.find((entry: { sha256: string }) => entry.sha256 === glyphSha256).path);
  expect(sha256(bytes)).toBe(glyphSha256); expect(bytes.length).toBe(atlas.bytes);
  const characters = Array.from(atlas.characters as string), half = new Set(Array.from(atlas.halfWidthCharacters as string));
  const narrow = new Set(Array.from(atlas.narrowCharacters as string));
  const strike = atlas.strikes.find((entry: { height: number }) => entry.height === 16);
  expect(strike).toMatchObject({ offset: 378250, rowBytes: 2, bytesPerGlyph: 32 });
  const positions = new Set<number>(); let x = 100;
  for (const ch of text) {
    const index = characters.indexOf(ch); expect(index, `Approved bundled glyph: ${ch}`).toBeGreaterThanOrEqual(0);
    const width = narrow.has(ch) ? 7 : half.has(ch) ? 8 : 16;
    const sample = (column: number, row: number): boolean => column >= 0 && column < width
      && (bytes[strike.offset + index * strike.bytesPerGlyph + row * strike.rowBytes + Math.floor(column / 8)]! & (128 >> (column % 8))) !== 0;
    for (let row = 0; row < 16; row++) for (let column = 0; column <= width; column++) {
      if (sample(column, row) || sample(column - 1, row)) positions.add((2 + row) * 640 + x + column);
    }
    x += width + 1;
  }
  return positions;
}

function transparentGodStrip(): unknown {
  const resource = 'install/pm0e/dx2.flc';
  const sourceSha256 = '18fe0ee227c4d4010dcf7c737436246065b744dc5b2b41a9c2ce11b29b5580c0';
  expect(manifest.resources[resource].sha256).toBe(sourceSha256);
  const bytes = readFileSync(manifest.objects.find((entry: { sha256: string }) => entry.sha256 === sourceSha256).path);
  expect(sha256(bytes)).toBe(sourceSha256);
  const width = bytes.readUInt16LE(8), height = bytes.readUInt16LE(10);
  expect([bytes.readUInt16LE(4), bytes.readUInt16LE(6), width, height]).toEqual([0xaf12, 12, 640, 480]);
  const pixels = Buffer.alloc(width * height); let frameAt = bytes.readUInt32LE(80);
  expect(frameAt).toBe(2906);
  // Independent BRUN/SS2 index decoder. Palette/postage chunks cannot affect
  // transparency; each unchanged frame updates the same retained index plane.
  for (let frame = 0; frame <= 11; frame++) {
    let p = frameAt + 16; const end = frameAt + bytes.readUInt32LE(frameAt);
    expect(bytes.readUInt16LE(frameAt + 4)).toBe(0xf1fa);
    for (let chunk = 0; chunk < bytes.readUInt16LE(frameAt + 6); chunk++) {
      const start = p, size = bytes.readUInt32LE(p), kind = bytes.readUInt16LE(p + 4); p += 6;
      if (kind === 15) {
        for (let y = 0; y < height; y++) {
          p++; let x = 0;
          while (x < width) {
            const count = bytes.readInt8(p++); expect(count).not.toBe(0);
            if (count > 0) { pixels.fill(bytes[p++]!, y * width + x, y * width + x + count); x += count; }
            else { bytes.copy(pixels, y * width + x, p, p - count); p -= count; x -= count; }
          }
          expect(x).toBe(width);
        }
      } else if (kind === 7) {
        let lines = bytes.readUInt16LE(p), y = 0; p += 2;
        while (lines > 0) {
          const opcode = bytes.readInt16LE(p); p += 2;
          if ((opcode & 0xc000) === 0xc000) { y -= opcode; continue; }
          if ((opcode & 0xc000) === 0x8000) { pixels[y * width + width - 1] = opcode & 255; continue; }
          let x = 0;
          for (let packet = 0; packet < opcode; packet++) {
            x += bytes[p++]!; const count = bytes.readInt8(p++);
            if (count >= 0) { bytes.copy(pixels, y * width + x, p, p + count * 2); p += count * 2; x += count * 2; }
            else { const a = bytes[p++]!, b = bytes[p++]!;
              for (let pair = 0; pair < -count; pair++) { pixels[y * width + x++] = a; pixels[y * width + x++] = b; } }
          }
          expect(x).toBeLessThanOrEqual(width); y++; lines--; expect(y).toBeLessThanOrEqual(height);
        }
      } else expect([4, 18]).toContain(kind);
      expect(p).toBeLessThanOrEqual(start + size); p = start + size;
    }
    expect(p).toBe(end); frameAt = end;
  }
  expect(sha256(pixels)).toBe('bfae911af8a133b022b2f575605667045e532b71e0ad5f27a6c949fe25b61182');
  const strip = Buffer.concat(Array.from({ length: 16 }, (_, y) => pixels.subarray((2 + y) * width + 100, (2 + y) * width + 205)));
  expect(strip).toHaveLength(1680); expect(strip.every(value => value === 1)).toBe(true);
  expect(sha256(strip)).toBe('974b95d0c46e77d9297b165bc37e61d432e1508885f6107f3ab268029fcf940d');
  return { resource, sourceSha256, frame: 11, indicesSha256: sha256(pixels), bounds: [100, 2, 105, 16],
    stripSha256: sha256(strip), pixels: 1680, transparencyKey: 1,
    method: 'Direct independent BRUN/SS2 decode of the original asset. Full frame agrees with separately executed native decoder and Pillow; all text-strip indices are transparent.' };
}

async function battle(page: Page): Promise<any> {
  const pending = (await diagnostic(page)).snapshot.pending as any;
  expect(pending).toMatchObject({ kind: 'battle', game: 'ordinary' }); return pending.state;
}

async function step(page: Page, milliseconds: number): Promise<void> {
  await ready(page); const before = await battle(page);
  await page.evaluate(frameMs => window.__virtualLifeBevy!.input!({ frameMs }), milliseconds);
  await expect.poll(async () => (await battle(page)).clockMs).toBe(before.clockMs + milliseconds);
  await ready(page);
}

async function pointerAway(page: Page): Promise<void> {
  const canvas = (await page.locator('#game-canvas').boundingBox())!;
  await page.mouse.move(canvas.x + 620 * canvas.width / 640, canvas.y + 470 * canvas.height / 480);
  await ready(page);
}

function compareRecordedAudio(state: Record<string, any>, recordedSeq: number): void {
  const endpoint = audio.endpoints[recordedSeq - 13261];
  expect(endpoint.seq).toBe(recordedSeq);
  for (const game of [state.pending.state, state.hostActivity.game]) {
    expect(game, `Exact historical audio calls and serial at recorded endpoint ${recordedSeq}`).toMatchObject({
      clockMs: endpoint.clockMs, phase: endpoint.phase, sounds: endpoint.sounds,
      soundStops: endpoint.soundStops, soundSerial: endpoint.expectedSerial });
  }
}

function compareRecordedState(actual: Record<string, any>, recorded: any, extraPointerCommands: number, introBridgeCommands: number): void {
  const expected = JSON.parse(recorded.payload).state;
  const comparable = structuredClone(actual);
  // The real pointer enters and leaves the card, producing two normal public
  // hoverCard commands absent from the command-only discovery run. They consume
  // no clock or RNG; no hover animation ticks while the pointer stays there.
  // The visible Intro and accepted-input bridges each contribute one command.
  const extraCommands = extraPointerCommands + introBridgeCommands;
  expected.lastSeq += extraCommands; expected.revision += extraCommands;
  expect([9116, 9217]).toContain(expected.pending.state.clockMs);
  const wantedPowers = expected.pending.state.clockMs === 9116 ? [17, 19] : [0, 0];
  for (const game of [comparable.pending.state, comparable.hostActivity.game]) {
    expect(game.drawnHud.powers, 'The new HUD history has the independently recorded powers at this exact endpoint').toEqual(wantedPowers);
    expect(game).not.toHaveProperty('drawnScene'); expect(game).not.toHaveProperty('pendingStart');
    delete game.drawnHud.powers;
  }
  for (const game of [expected.pending.state, expected.hostActivity.game]) {
    expect([game.attackPower, game.defensePower]).toEqual(wantedPowers);
    expect(game.drawnHud).not.toHaveProperty('powers');
    expect(game).not.toHaveProperty('soundSerial');
    game.soundSerial = audio.endpoints[recorded.summary.lastSeq - 13261].expectedSerial;
  }
  for (const state of [comparable, expected]) {
    if (state.pending?.state?.drawnHud) delete state.pending.state.drawnHud.damage;
    if (state.hostActivity?.game?.drawnHud) delete state.hostActivity.game.drawnHud.damage;
  }
  expect(comparable, 'Every saved business, RNG, animation and input field matches the recorded route, with exact independently derived audio serials; only the added damage and explicitly verified power draw histories and actual pointer/Intro command sequence differ').toEqual(expected);
}

async function sampleText(page: Page, info: TestInfo, name: string, expectedText: string,
  nativeEvidence: unknown, progression: unknown, transparency: unknown): Promise<void> {
  await ready(page); const before = await inspectState(page), state = before.state.pending.state;
  const expected = glyphPixels(expectedText), other = glyphPixels(expectedText === 'HP减去17点!' ? 'HP减去135点!' : 'HP减去17点!');
  expect(expected.size).toBe(expectedText === 'HP减去17点!' ? 414 : 458);
  const distinguishing = [...expected].filter(at => !other.has(at));
  expect(distinguishing).toHaveLength(expectedText === 'HP减去17点!' ? 80 : 124);
  expect(state).toMatchObject({ phase: 'playing', help: false, enemyDamage: 135, godEffect: 1,
    enemy: 8, playerClass: 4, background: 3, drawnTitles: [0, 0], text: '', hoveredCard: null,
    input: { god: 1, traveling: false, sex: 1, stage: 6 } });
  // The cursor and ordinary actors are entirely below the glyph row. The native
  // dx2 decoder's transparent top strip is independently checked below.
  expect(before.presentation.pointer).toEqual([620, 470]);
  for (const layer of state.layers) {
    if (layer.resource === 'install/pm0e/dx2.flc') {
      expect(layer).toMatchObject({ frame: 11, x: 0, y: 0 });
    } else expect(layer.y).toBeGreaterThanOrEqual(18);
  }
  const actual = png(await page.locator('#game-canvas').screenshot({ path: info.outputPath(name + '.png') }));
  expect([actual.width, actual.height]).toEqual([640, 480]);
  let differences = 0, distinguishingDifferences = 0; let firstDifference: unknown;
  for (const at of expected) {
    const pixel = Array.from(actual.rgba.slice(at * 4, at * 4 + 4));
    if (pixel.some((value, channel) => value !== [255, 0, 0, 255][channel])) {
      differences++; if (!other.has(at)) distinguishingDifferences++;
      firstDifference ??= { x: at % 640, y: Math.floor(at / 640), expected: [255, 0, 0, 255], actual: pixel };
    }
  }
  expect((await inspectState(page)).state, 'Taking the screenshot leaves every saved field and RNG untouched').toEqual(before.state);
  const renderer = await page.locator('#game-canvas').getAttribute('data-renderer');
  expect(renderer).toBe('webgpu');
  await info.attach(name + '-native-text-and-approved-glyphs', { body: JSON.stringify({ renderer,
    route: routePath, routeSha256: sha256(routeBytes), nativeFixture: nativePath, nativeFixtureSha256: sha256(nativeBytes),
    originalExeSha256: native.sourceSha256, nativeEvidence, progression, transparency, expectedText, expectedRgba: [255, 0, 0, 255],
    atlas: atlasPath, atlasSha256: sha256(atlasBytes), glyphResource: atlas.resource, glyphSha256,
    glyphPixelCount: expected.size, distinguishingPixels: distinguishing.length, differences, distinguishingDifferences,
    firstDifference, stateUnchanged: true, sourceUnchanged: true,
    state: { clockMs: state.clockMs, lastSeq: before.state.lastSeq, rng: before.state.rng,
      enemyDamage: state.enemyDamage, enemyDamageFrames: state.enemyDamageFrames, attackPhase: state.attackPhase,
      drawnHud: state.drawnHud, layers: state.layers },
    method: 'Native TextOutA proves damage is submitted before the impact; the independent public route supplies the pre-impact value 17 and later value 135. Direct mono1 atlas reads test the approved WQY glyphs, not Windows GDI rasterization.',
  }), contentType: 'application/json' });
  expect.soft(differences, `${name}: all approved glyph pixels must match the original text submission timing`).toBe(0);
}

test('natural god battle draws the old damage on impact and the new damage on the following frame', async ({ page }, info) => {
  test.setTimeout(600_000);
  const source = sourceEvidence(), original = originalTextEvidence(), transparency = transparentGodStrip();
  const errors = await open(page); await freeze(page); await importScenario(page, route.checkpoint.scenario);

  await expect(page.locator('#game-canvas')).toHaveAttribute('data-renderer', 'webgpu');
  expect(await battle(page)).toMatchObject({ phase: 'opening', clockMs: 0, showOpening: true, enemy: 8,
    playerClass: 4, background: 3, input: { god: 1, traveling: false, stage: 6 }, enemyDamageFrames: 0 });
  expect((await inspectState(page)).state).toEqual(JSON.parse(route.checkpoint.payload).state);
  const actualInputs: unknown[] = []; let extraPointerCommands = 0, introBridgeCommands = 0;
  let introAcceptanceEvidence: unknown;
  for (const command of route.commands.slice(route.checkpoint.commandPrefixLength)) {
    const before = await inspectState(page);
    const appliedMilliseconds = command.type === 'battleTick'
      ? command.seq === 13261 ? 100 : command.elapsedMs : null;
    if (command.type === 'battleTick') {
      if (command.seq === 13261) expect(command.elapsedMs).toBe(101);
      await step(page, appliedMilliseconds!);
    }
    else {
      expect(command.type).toBe('battleAction');
      if (command.action === 'continue') {
        expect(command.seq).toBe(13260);
        expect(before.state.pending.state).toMatchObject({ phase: 'intro', clockMs: 26, showOpening: true, help: false });
        // The opening handoff already submitted dialogue. A real 1ms Intro
        // iteration consumes the start request and retains its last talk.
        expect(before.state.pending.state.drawnScene?.phase).toBe('intro');
        await control(page, '开始战斗');
        const requested = await inspectState(page), expectedRequest = structuredClone(before.state);
        expectedRequest.lastSeq++; expectedRequest.revision++;
        for (const game of [expectedRequest.pending.state, expectedRequest.hostActivity.game]) game.pendingStart = true;
        expect(requested.state, 'The actual visible start control queues exactly one request without advancing the domain clock').toEqual(expectedRequest);
        expect(requested.state.pending.state).toMatchObject({ phase: 'intro', clockMs: 26, pendingStart: true });
        await step(page, 1);
        const accepted = await inspectState(page), expectedAccepted = structuredClone(requested.state);
        expectedAccepted.lastSeq++; expectedAccepted.revision++;
        expectedAccepted.pending.text = '';
        for (const game of [expectedAccepted.pending.state, expectedAccepted.hostActivity.game]) {
          game.clockMs++; game.showOpening = false; game.drawnScene = { phase: 'intro', text: game.text };
          game.phase = 'playing'; game.text = ''; game.paletteResource = game.tracks.strong.resource;
          delete game.pendingStart;
        }
        expect(accepted.state, 'The accepted Intro frame preserves every actor, card and RNG field while retaining its complete final talk').toEqual(expectedAccepted);
        expect(accepted.state.rng).toEqual(before.state.rng);
        expect(accepted.state.pending.state.tracks).toEqual(before.state.pending.state.tracks);
        expect(accepted.state.pending.state.cardX).toEqual(before.state.pending.state.cardX);
        expect(accepted.state.pending.state).toMatchObject({ phase: 'playing', clockMs: 27,
          drawnScene: { phase: 'intro', text: '让你侥幸得手一次，可别太得意了，接招吧！' } });
        expect((await diagnostic(page)).controls, 'A submitted Intro whose input was accepted cannot offer stale start/card controls').toEqual([]);
        introBridgeCommands++;
        introAcceptanceEvidence = { beforeSeq: requested.state.lastSeq, afterSeq: accepted.state.lastSeq,
          beforeClockMs: 26, afterClockMs: 27, followingRecordedTickMs: 101, followingAppliedTickMs: 100,
          rngUnchanged: true, tracksUnchanged: true, cardPositionsUnchanged: true,
          drawnScene: accepted.state.pending.state.drawnScene, command: { type: 'battleTick', elapsedMs: 1 } };
        actualInputs.push({ reason: 'accepted-intro-final-submit', ...introAcceptanceEvidence as Record<string, unknown> });
      }
      else if (command.action === 'selectCard') {
        expect(command.index).toBe(2); await control(page, '选择战斗卡片 3');
        await pointerAway(page); // Real hover enter/leave without a clock tick.
      } else { expect(command.action).toBe('attack'); await control(page, '出招'); await pointerAway(page); }
      await ready(page);
    }
    const after = await inspectState(page), delta = after.state.lastSeq - before.state.lastSeq;
    if (command.seq >= 13261) compareRecordedAudio(after.state, command.seq);
    expect(delta).toBe(command.action === 'selectCard' ? 3 : command.action === 'continue' ? 2 : 1);
    if (command.action === 'selectCard') extraPointerCommands += 2;
    actualInputs.push({ recorded: command, appliedMilliseconds, actualSeqBefore: before.state.lastSeq, actualSeqAfter: after.state.lastSeq });
    if (command.seq === 13261) {
      expect(after.state.pending.state).toMatchObject({ phase: 'playing', clockMs: 127 });
      for (const game of [after.state.pending.state, after.state.hostActivity.game]) {
        expect(game).not.toHaveProperty('drawnScene'); expect(game).not.toHaveProperty('pendingStart');
      }
    }
    if (command.seq === route.target.before.summary.lastSeq) {
      compareRecordedState(after.state, route.target.before, extraPointerCommands, introBridgeCommands);
      expect(await battle(page)).toMatchObject({ clockMs: 9116, enemyDamage: 17, enemyDamageFrames: 49, attackPhase: 9 });
    }
  }
  expect(extraPointerCommands).toBe(2); expect(introBridgeCommands).toBe(1);
  compareRecordedState((await inspectState(page)).state, route.target.after, extraPointerCommands, introBridgeCommands);
  expect(await battle(page)).toMatchObject({ clockMs: 9217, enemyDamage: 135, enemyDamageFrames: 60, attackPhase: 0 });
  const progression = { source, actualInputs, extraPointerCommands, introBridgeCommands, introAcceptanceEvidence };
  await sampleText(page, info, 'god-impact-retains-17', 'HP减去17点!', original.impact, progression, transparency);
  await step(page, 101);
  expect(await battle(page)).toMatchObject({ clockMs: 9318, enemyDamage: 135, enemyDamageFrames: 59 });
  await sampleText(page, info, 'following-frame-shows-135', 'HP减去135点!', original.following, progression, transparency);
  expect(errors).toEqual([]);
});
