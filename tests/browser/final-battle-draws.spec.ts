// The imported legacy fixture has a controlled final-battle entry, not a natural
// full-life route. Its bytes stay unchanged; the suffix uses actual mouse input.
// Original numeric helpers request no font: WQY14 is an explicit pixel condition.
import { expect, test, type Page, type TestInfo } from './reference';
import { createHash } from 'node:crypto';
import { readFileSync } from '../support/resources';
import { control, diagnostic, freeze, importScenario, inspectState, open, ready, scenario } from './helpers';
import { png } from './images';

test.use({ viewport: { width: 640, height: 480 } });
const sha256 = (value: Uint8Array | string): string => createHash('sha256').update(value).digest('hex');
const canonical = (value: any): string => JSON.stringify(value, (_key, item) =>
  item && !Array.isArray(item) && typeof item === 'object'
    ? Object.fromEntries(Object.keys(item).sort().map(key => [key, item[key]])) : item);
const rules = JSON.parse(readFileSync('assets/catalog/rules.json', 'utf8')).finalBattle;
const nativePath = 'tests/fixtures/original-final-battle-draws.json';
const nativeBytes = readFileSync(nativePath), native = JSON.parse(nativeBytes.toString('utf8'));
const oldBytes = readFileSync('tests/fixtures/original-final-battle.json'), oldNative = JSON.parse(oldBytes.toString('utf8'));
const rawPath = 'tests/fixtures/browser-final-combat.json';
const rawBytes = readFileSync(rawPath), raw = JSON.parse(rawBytes.toString('utf8'));
interface Rng { state: number; draws: number }
interface Card { kind: number; attack: number; defense: number; selected: boolean; x: number }
interface Track { frame: number; lastTick: number; first: boolean }
interface Draw { kind: 'number' | 'hand' | 'selectedAnimation'; x: number; y: number;
  resource?: string; frame?: number; sourceRect?: [number, number, number, number] | null; value?: number; text?: string; color?: number }
const key = (address: number): string => '0x' + address.toString(16).padStart(8, '0');
const freshTracks = (): Track[] => Array.from({ length: 5 }, () => ({ frame: 0, lastTick: 0, first: true }));
const signed16 = (value: number): number => (value << 16) >> 16;

function sourceEvidence(): { state: Record<string, any>; evidence: unknown } {
  expect(sha256(rawBytes)).toBe('cf5a7bc30e49fb1a1cba53e77eff96470ddd8c06bf262fc74ebbe577588d9da3');
  const bytes = readFileSync(scenario('final-combat')), envelope = JSON.parse(bytes.toString('utf8'));
  expect(sha256(bytes)).toBe('dcd90b0e6e3a05cba20d23b1865c180c6308c0e52f5cbe5d2362e325934c8f3f');
  expect(sha256(envelope.payload)).toBe('31096d75ee815573b62689fc5af1c5247e3ed195d2f0181bc5ca6c5de10e2b9b');
  expect(envelope.checksum).toBe(sha256(envelope.payload));
  const state = JSON.parse(envelope.payload).state;
  expect(state, 'Current envelope retains every original controlled-source state field').toEqual(raw.state);
  expect(state).toMatchObject({ lastSeq: 189, revision: 189, turn: 0, rng: { state: 1292271196, draws: 29 } });
  expect(state.pending.state).toMatchObject({ phase: 'playing', clockMs: 7819, combatState: 0,
    attack: 0, defense: 0, power: 15, pendingCard: null, pendingAttack: false, cardsMoving: false });
  expect(state.pending.state.cards).toEqual([
    { kind: 1, attack: 156, defense: 93, selected: false, x: 29 },
    { kind: 2, attack: 98, defense: 141, selected: false, x: 94 },
    { kind: 3, attack: 39, defense: 217, selected: false, x: 159 },
    { kind: 1, attack: 143, defense: 93, selected: false, x: 224 },
    { kind: 1, attack: 153, defense: 100, selected: false, x: 289 },
  ]);
  return { state, evidence: { raw: rawPath, rawSha256: sha256(rawBytes), scenarioSha256: sha256(bytes),
    payloadSha256: envelope.checksum, provenance: 'Controlled legacy final-battle entry: engine/evidence_tests.rs sets player career/life/money fields, calls begin_final_battle, then dispatches continue/tick. This is not a natural full-life route.',
    suffix: 'Unchanged imported payload; actual pointer selection/attack and positive frameMs; no controlId injection.' } };
}

function expectedImportedState(source: Record<string, any>): Record<string, any> {
  // engine/save.rs validate_save removes exactly these repaired legacy labels.
  // Keep sourceEvidence's complete original state and payload unchanged.
  expect(source.blockers).toEqual([
    'fortune_records_32_33_37_uninitialized_original_memory',
    'final_bonus_cards_37_and_above_overwrite_original_heap_pointers',
    'original_event_nonadvancing_opcode_zero',
  ]);
  const imported = structuredClone(source);
  imported.blockers = [];
  return imported;
}

function advance(track: Track, now: number, count: number, period: number): void {
  if (((now - track.lastTick) >>> 0) <= period) return;
  track.lastTick = now;
  if (track.first) track.first = false; else track.frame = (track.frame + 1) % count;
}
function queue(game: Record<string, any>, action: 'selectCard' | 'attack', index?: number): void {
  expect(game).toMatchObject({ phase: 'playing', combatState: 0, cardsMoving: false });
  if (action === 'selectCard') { expect(index).toBeLessThan(game.cards.length); game.pendingCard = index; }
  else game.pendingAttack = true;
}

function expectedDrawnCombat(draws: readonly Draw[], cards: readonly Card[]): {
  powers: number[]; hand: { slot: number; kind: number; selected: boolean; x: number }[];
} {
  const powers = draws.filter(draw => draw.kind === 'number').map(draw => draw.value!);
  expect(powers).toHaveLength(2);
  const hand = draws.filter(draw => draw.kind === 'hand').map(draw => {
    const selected = draw.sourceRect === null;
    const kind = [0, 1, 2, 3].find(index =>
      rules.resourcesByAddress[key((selected ? 0x4960f0 : 0x496128) + index * 4)].resource === draw.resource);
    expect(kind, 'The submitted original bitmap identifies its card kind').toBeDefined();
    const candidates = cards.map((card, slot) => ({ card, slot })).filter(({ card, slot }) =>
      card.kind === kind && (selected ? rules.selectedCardPositions[slot][0] : card.x) === draw.x);
    expect(candidates, 'Each actual draw identifies exactly one source hand slot').toHaveLength(1);
    const { card, slot } = candidates[0]!;
    expect(draw.y).toBe(selected ? 389 : 392);
    return { slot, kind: kind!, selected, x: card.x };
  });
  return { powers, hand };
}

// Restricted scalar model: idle selection and the first ordinary attack frames.
// Every original recorded field, RNG output and scoped draw below is checked
// against 34 consecutive x86 frames before this model is used in the browser.
function referenceTick(game: Record<string, any>, rng: Rng, elapsed: number, selected: Track[]): Draw[] {
  expect([0, 2]).toContain(game.combatState);
  expect(game).toMatchObject({ phase: 'playing', finished: false, shield: 0, itemUsed: false,
    hpDelta: 0, enemyHpDelta: 0, selectedItem: null, activeItem: -1 });
  expect(game.hp).toBe(game.displayedHp); expect(game.enemyHp).toBe(game.displayedEnemyHp);
  expect(game.itemScroll).toBe(0); expect(game.items.length).toBeLessThanOrEqual(16);
  expect(game.pendingUse).toBe(false); expect(game.pendingItem).toBeNull();
  const next = (): number => { rng.state = (Math.imul(rng.state, 214013) + 2531011) >>> 0; rng.draws++; return (rng.state >>> 16) & 0x7fff; };
  const sound = (address: number, stop = false): void => {
    const meta = rules.runtimeObjects[key(address)], resource = meta.sexResources?.[game.sex] ?? meta.assetPath;
    (stop ? game.soundStops : game.sounds).push(resource); game.soundSerial = (game.soundSerial + 1) >>> 0;
  };
  const layer = (address: number, frame: number, opaque = false): void => {
    const meta = rules.runtimeObjects[key(address)];
    game.layers.push({ assetPath: meta.assetPath, frame, x: meta.x ?? 0, y: meta.y ?? 0,
      transparentIndex: opaque ? null : meta.transparentIndex ?? null,
      firstPixelTransparent: !opaque && (meta.firstPixelTransparent ?? false) });
  };
  const hand = (card: Card, slot: number, selectedCard: boolean): Draw => ({ kind: 'hand',
    resource: rules.resourcesByAddress[key((selectedCard ? 0x4960f0 : 0x496128) + card.kind * 4)].resource,
    x: selectedCard ? rules.selectedCardPositions[slot][0] : card.x,
    y: selectedCard ? 389 : 392, sourceRect: selectedCard ? null : [0, 0, 55, 66] });
  game.clockMs = (game.clockMs + elapsed) >>> 0; game.sounds = []; game.soundStops = []; game.layers = [];
  const background = rules.resourcesByAddress['0x004961fc'];
  advance(game.backgroundTrack, game.clockMs, background.frameCount, background.frameDurationMs);
  layer(0x4e6558, game.backgroundTrack.frame, true);
  const draws: Draw[] = [game.attack, game.defense].map((value, i) => ({ kind: 'number', value,
    text: String(value), x: 403, y: 440 + i * 16, color: 255 }));
  if (game.cards.length < 5) sound(0x4e67cc);
  while (game.cards.length < 5) {
    const kind = next() % 4, row = rules.cardKinds[kind];
    game.cards.push({ kind, attack: next() % (row[1] - row[0] + 1) + row[0],
      defense: next() % (row[3] - row[2] + 1) + row[2], selected: false, x: 580 });
  }
  game.cardsMoving = false;
  for (const [slot, card] of (game.cards as Card[]).entries()) {
    const target = rules.cardPositions[slot][0];
    if (card.x !== target) { game.cardsMoving = true; card.x = Math.max(target, card.x - 80); draws.push(hand(card, slot, false)); break; }
  }
  // Native 443260 submits the moved strip first and then the settled prefix;
  // the moved strip is submitted twice if that step has just reached its slot.
  for (const [slot, card] of (game.cards as Card[]).entries()) {
    if (card.x !== rules.cardPositions[slot][0]) break;
    const isSelected = card.selected && !game.cardsMoving;
    draws.push(hand(card, slot, isSelected));
    if (isSelected) {
      advance(selected[slot]!, game.clockMs, 2, 85);
      draws.push({ kind: 'selectedAnimation', resource: 'install/endfight/xtb.flc',
        frame: selected[slot]!.frame, x: rules.selectedCardPositions[slot][0], y: 389 });
    }
  }
  game.drawnCombat = {
    ...expectedDrawnCombat(draws, game.cards),
    health: {
      playerHp: game.displayedHp,
      enemyHp: game.displayedEnemyHp,
      playerDelta: null,
      enemyDamage: game.enemyTextY > 0 ? 0 : null,
    },
    itemHud: { arrows: [null, null], preview: null },
  };
  if (!game.cardsMoving) sound(0x4e67cc, true);
  if (!game.cardsMoving && game.combatState === 0 && game.pendingCard !== null) {
    const chosen = game.cards[game.pendingCard]; sound(0x4e67d0);
    for (const card of game.cards) if (card.selected && card.kind !== chosen.kind) card.selected = false;
    chosen.selected = true; game.pendingCard = null; game.selectionChanged = true;
  }
  if (game.combatState === 0) {
    let attack = 0, defense = 0, count = 0;
    for (const card of game.cards) if (card.selected) {
      game.shield = card.kind === 3 ? 1 : 0; attack = signed16(attack + signed16(card.attack));
      defense = signed16(defense + signed16(card.defense)); count++;
    }
    if (count > 1) { attack = signed16(Math.trunc(attack * rules.comboMultipliers[count] / 10)); defense = signed16(Math.trunc(defense * rules.comboMultipliers[count] / 10)); }
    if (game.shield === 1 && count > 2) game.shield = 2;
    game.attack = signed16(Math.trunc(attack * game.power / 10)); game.defense = signed16(Math.trunc(defense * game.power / 10));
  }
  if (game.pendingAttack && game.combatState === 0 && game.selectionChanged) {
    expect(game.shield).toBe(0);
    game.selectionChanged = false;
    game.cards = game.cards.map((card: Card, i: number) => ({ ...card, x: rules.cardPositions[i][0] })).filter((card: Card) => !card.selected);
    game.combatState = 2; game.attackSerial = (game.attackSerial + 1) >>> 0;
    sound(0x4e66cc); game.playerAnimation = next() % 3; sound(0x4e6700 + game.playerAnimation * 4);
    game.enemyAnimation = 21; game.playerTracks[game.playerAnimation].frame = 0;
  }
  game.pendingAttack = false;
  const enemy = game.combatState === 0 ? 0 : game.enemyAnimation;
  advance(game.enemyTracks[enemy], game.clockMs, rules.enemyAnimations[enemy].frameCount, 0);
  layer(0x4e6664 + enemy * 4, game.enemyTracks[enemy].frame);
  if (game.combatState === 2) {
    const index = game.playerAnimation, meta = rules.playerAnimations[index];
    advance(game.playerTracks[index], game.clockMs, meta.frameCount, 0);
    expect(game.playerTracks[index].frame + 1, 'The reference window ends before impact').toBeLessThan(meta.frameCount);
    layer(0x4e6574 + index * 4, game.playerTracks[index].frame);
  }
  return draws;
}

function scopedNativeDraw(draw: any): Draw {
  if (draw.kind === 'number') return { kind: draw.kind, value: draw.value, text: draw.text, x: draw.x, y: draw.y, color: draw.color };
  if (draw.kind === 'hand') return { kind: draw.kind, resource: draw.resource, x: draw.x, y: draw.y, sourceRect: draw.sourceRect };
  expect(draw.kind).toBe('selectedAnimation');
  return { kind: draw.kind, resource: draw.resource, x: draw.x, y: draw.y, frame: draw.frame };
}
function nativeEvidence(): unknown {
  expect(sha256(nativeBytes)).toBe('cf9a5dc14bc1b72c66385453338c11cf24604ea897fe8b2777361a2c69b9458d');
  expect(sha256(oldBytes)).toBe('e4c49853d59bc36b674a027fec3c595e0be2e425530f7dfc317cfd16a104b8ee');
  expect(native.sourceSha256).toBe('e725c9c7dd9de766cd1bf66dba18260858e447980c65efbd292a9cd3687ef4c0');
  expect(native.verification).toEqual({ completeOldFramesMatched: 400, drawCalls: 2601, numberCalls: 800, handCalls: 1793, selectedAnimationCalls: 8 });
  let capturedFrames = 0, capturedHandCalls = 0;
  for (const recorded of native.cases) for (const frame of recorded.frames) {
    // Reconstruct only the pre-input source card coordinates from native calls.
    // This covers all 400 records, including item mutations and attack compaction.
    const cards: Card[] = structuredClone(frame.beforeCards);
    const hand = frame.draws.filter((draw: any) => draw.kind === 'hand');
    for (const draw of hand) {
      cards[draw.slot] ??= structuredClone(frame.after.cards[draw.slot]);
      expect(cards[draw.slot]!.kind).toBe(draw.cardKind);
      if (draw.selected) {
        expect(cards[draw.slot]!.x).toBe(rules.cardPositions[draw.slot][0]);
        expect([draw.x, draw.y]).toEqual(rules.selectedCardPositions[draw.slot]);
      } else cards[draw.slot]!.x = draw.x;
    }
    const expected = {
      powers: frame.draws.filter((draw: any) => draw.kind === 'number').map((draw: any) => draw.value),
      hand: hand.map((draw: any) => ({ slot: draw.slot, kind: draw.cardKind, selected: draw.selected,
        x: draw.selected ? frame.beforeCards[draw.slot].x : draw.x })),
    };
    expect(expected.powers).toEqual(frame.beforePowers);
    expect(expectedDrawnCombat(frame.draws.map(scopedNativeDraw), cards),
      `All captured values: original sequence ${recorded.sequenceIndex}, frame ${frame.index}`).toEqual(expected);
    capturedFrames++; capturedHandCalls += hand.length;
  }
  expect([capturedFrames, capturedHandCalls]).toEqual([400, 1793]);
  const sequence = oldNative.sequences[0], observed = native.cases.find((entry: any) => entry.sequenceIndex === 0);
  const game = structuredClone(raw.state.pending.state);
  for (const [name, value] of Object.entries(sequence.frames[0].after)) if (!['rngState', 'rngDraws'].includes(name)) game[name] = structuredClone(value);
  game.clockMs = 17; game.playerAnimation = 0; game.attackSerial = 0;
  const rng: Rng = { state: sequence.frames[0].after.rngState, draws: sequence.frames[0].after.rngDraws }, selected = freshTracks();
  let drawCount = 0, fieldCount = 0;
  for (let index = 1; index <= 34; index++) {
    const record = sequence.frames[index];
    if (record.action) queue(game, record.action, record.index);
    const draws = referenceTick(game, rng, record.elapsedMs, selected);
    for (const [name, expected] of Object.entries(record.after)) {
      expect(name === 'rngState' ? rng.state : name === 'rngDraws' ? rng.draws : game[name], `x86 frame ${index} complete field ${name}`).toEqual(expected); fieldCount++;
    }
    expect(draws, `x86 frame ${index} actual ordered submissions`).toEqual(observed.frames[index].draws.map(scopedNativeDraw));
    for (const draw of observed.frames[index].draws.filter((entry: any) => entry.kind === 'number')) {
      expect(draw.fontRequests).toEqual([]); expect(draw.fontSelections).toEqual([]);
    }
    drawCount += draws.length;
  }
  return { fixture: nativePath, fixtureSha256: sha256(nativeBytes), originalExeSha256: native.sourceSha256,
    fullFixtureFrames: 400, drawnCombatCrosscheck: { frames: capturedFrames, powers: capturedFrames * 2, handCalls: capturedHandCalls },
    scalarCrosscheck: { sequence: 0, frames: 34, completeFields: fieldCount, orderedDrawCalls: drawCount },
    limits: 'Short idle/select/ordinary-attack window; no shield, item use, impact or historical GDI font claim.' };
}

// PIXEL_ORACLE_INSERTION
// Scratch integration snippet. Independent byte readers; no application decoder,
// SceneSprite, PixelCanvas, browser font or screenshot supplies expected pixels.
import { strict as pixelAssert } from 'node:assert';
import { createHash as pixelCreateHash } from 'node:crypto';
import { readFileSync as pixelReadFile } from '../support/resources';

export const pixelRegions = [[25, 389, 329, 83], [403, 440, 42, 30]] as const;
const pixelHash = (bytes: Uint8Array | string): string => pixelCreateHash('sha256').update(bytes).digest('hex');
const pixelManifest = JSON.parse(pixelReadFile('assets/manifest.json', 'utf8'));
const pixelNativeBytes = pixelReadFile('tests/fixtures/original-final-battle-draws.json');
const pixelNative = JSON.parse(pixelNativeBytes.toString('utf8'));
const pixelGdiBytes = pixelReadFile('tests/fixtures/final-battle-gdi-color-map.json');
const pixelGdi = JSON.parse(pixelGdiBytes.toString('utf8'));
const pixelBitmapGdiBytes = pixelReadFile('assets/catalog/native-final-battle-gdi.json');
const pixelBitmapGdi = JSON.parse(pixelBitmapGdiBytes.toString('utf8'));
const pixelRules = JSON.parse(pixelReadFile('assets/catalog/rules.json', 'utf8')).finalBattle;
const pixelAtlasBytes = pixelReadFile('assets/catalog/glyphs.json');
const pixelAtlas = JSON.parse(pixelAtlasBytes.toString('utf8'));
interface PixelPlane { width: number; height: number; indices: Buffer; palette: Buffer }
export interface NativePixelDraw {
  kind: 'number' | 'hand' | 'selectedAnimation'; x: number; y: number;
  value?: number; text?: string; color?: number; resource?: string; frame?: number;
  sourceRect?: null | [number, number, number, number];
}

const pixelSources = new Map<string, Buffer>();
function pixelSource(resource: string): Buffer {
  let bytes = pixelSources.get(resource);
  if (!bytes) {
    const hash = pixelManifest.resources[resource].sha256;
    bytes = pixelReadFile(pixelManifest.objects.find((entry: any) => entry.sha256 === hash).path);
    pixelAssert.equal(pixelHash(bytes), hash, resource + ' source bytes');
    pixelSources.set(resource, bytes);
  }
  return bytes;
}

// Decode only the original resource formats exercised here. Each frame retains
// the prior index plane; palettes are converted through the original six-bit DAC.
const pixelAnimations = new Map<string, PixelPlane[]>();
function pixelFlc(resource: string): PixelPlane[] {
  const cached = pixelAnimations.get(resource); if (cached) return cached;
  const bytes = pixelSource(resource);
  pixelAssert.equal(bytes.readUInt16LE(4), 0xaf12);
  pixelAssert.equal(bytes.readUInt16LE(12), 8);
  const count = bytes.readUInt16LE(6), width = bytes.readUInt16LE(8), height = bytes.readUInt16LE(10);
  const indices = Buffer.alloc(width * height), palette = Buffer.alloc(1024);
  for (let color = 0; color < 256; color++) palette[color * 4 + 3] = 255;
  const frames: PixelPlane[] = []; let frameAt = bytes.readUInt32LE(80);
  for (let frame = 0; frame < count; frame++) {
    pixelAssert.equal(bytes.readUInt16LE(frameAt + 4), 0xf1fa);
    const end = frameAt + bytes.readUInt32LE(frameAt); let p = frameAt + 16;
    for (let chunk = 0; chunk < bytes.readUInt16LE(frameAt + 6); chunk++) {
      const start = p, size = bytes.readUInt32LE(p), kind = bytes.readUInt16LE(p + 4); p += 6;
      pixelAssert.ok(size >= 6 && start + size <= end);
      if (kind === 4 || kind === 11) {
        const packets = bytes.readUInt16LE(p); p += 2; let color = 0;
        for (let packet = 0; packet < packets; packet++) {
          color += bytes[p++]!; const colors = bytes[p++]! || 256;
          pixelAssert.ok(color + colors <= 256);
          for (let i = 0; i < colors; i++, color++) for (let channel = 0; channel < 3; channel++) {
            const value = bytes[p++]!;
            palette[color * 4 + channel] = kind === 4 ? value & 252 : value << 2;
          }
        }
      } else if (kind === 15) {
        for (let y = 0; y < height; y++) {
          p++; let x = 0;
          while (x < width) {
            const run = bytes.readInt8(p++); pixelAssert.notEqual(run, 0);
            if (run > 0) { indices.fill(bytes[p++]!, y * width + x, y * width + x + run); x += run; }
            else { bytes.copy(indices, y * width + x, p, p - run); p -= run; x -= run; }
          }
          pixelAssert.equal(x, width);
        }
      } else if (kind === 7) {
        let lines = bytes.readUInt16LE(p), y = 0; p += 2;
        while (lines > 0) {
          const opcode = bytes.readInt16LE(p); p += 2;
          if ((opcode & 0xc000) === 0xc000) { y -= opcode; pixelAssert.ok(y < height); continue; }
          if ((opcode & 0xc000) === 0x8000) { indices[y * width + width - 1] = opcode & 255; continue; }
          pixelAssert.ok(opcode >= 0); let x = 0;
          for (let packet = 0; packet < opcode; packet++) {
            x += bytes[p++]!; const run = bytes.readInt8(p++);
            if (run >= 0) { bytes.copy(indices, y * width + x, p, p + run * 2); p += run * 2; x += run * 2; }
            else { const a = bytes[p++]!, b = bytes[p++]!;
              for (let pair = 0; pair < -run; pair++) { indices[y * width + x++] = a; indices[y * width + x++] = b; } }
          }
          pixelAssert.ok(x <= width); y++; lines--; pixelAssert.ok(y <= height);
        }
      } else if (kind === 13) indices.fill(0);
      else if (kind === 16) { bytes.copy(indices, 0, p, p + width * height); p += width * height; }
      else pixelAssert.equal(kind, 18, resource + ': unsupported FLC chunk');
      pixelAssert.ok(p <= start + size); p = start + size;
    }
    pixelAssert.equal(p, end);
    frames.push({ width, height, indices: Buffer.from(indices), palette: Buffer.from(palette) }); frameAt = end;
  }
  pixelAnimations.set(resource, frames); return frames;
}

const pixelBitmaps = new Map<string, PixelPlane>();
function pixelBmp(resource: string): PixelPlane {
  const cached = pixelBitmaps.get(resource); if (cached) return cached;
  const bytes = pixelSource(resource);
  pixelAssert.equal(bytes.subarray(0, 2).toString(), 'BM'); pixelAssert.equal(bytes.readUInt16LE(28), 8);
  pixelAssert.equal(bytes.readUInt32LE(30), 0);
  const width = bytes.readInt32LE(18), signedHeight = bytes.readInt32LE(22), height = Math.abs(signedHeight);
  pixelAssert.ok(width > 0 && height > 0); const stride = (width + 3) & ~3;
  const offset = bytes.readUInt32LE(10), indices = Buffer.alloc(width * height), palette = Buffer.alloc(1024);
  for (let y = 0; y < height; y++) {
    const sourceY = signedHeight < 0 ? y : height - 1 - y;
    bytes.copy(indices, y * width, offset + sourceY * stride, offset + sourceY * stride + width);
  }
  const paletteAt = 14 + bytes.readUInt32LE(14), colors = bytes.readUInt32LE(46) || 256;
  pixelAssert.equal(colors, 256);
  for (let i = 0; i < colors; i++) {
    palette[i * 4] = bytes[paletteAt + i * 4 + 2]!; palette[i * 4 + 1] = bytes[paletteAt + i * 4 + 1]!;
    palette[i * 4 + 2] = bytes[paletteAt + i * 4]!; palette[i * 4 + 3] = 255;
  }
  const image = { width, height, indices, palette }; pixelBitmaps.set(resource, image); return image;
}

function pixelBlit(rgba: Buffer, image: PixelPlane, x: number, y: number, palette: Buffer,
  key: number | null, source: readonly number[] = [0, 0, image.width, image.height]): void {
  const [sx0, sy0, width, height] = source;
  pixelAssert.ok(sx0! >= 0 && sy0! >= 0 && sx0! + width! <= image.width && sy0! + height! <= image.height);
  for (let sy = 0; sy < height!; sy++) for (let sx = 0; sx < width!; sx++) {
    const px = x + sx, py = y + sy, color = image.indices[(sy0! + sy) * image.width + sx0! + sx]!;
    if (color === key || px < 0 || px >= 640 || py < 0 || py >= 480) continue;
    palette.copy(rgba, (py * 640 + px) * 4, color * 4, color * 4 + 4);
  }
}

// Existing WQY14 adaptation condition: nearest strike is 13 px, ASCII halfwidth
// is 7 px, source 7 px, and rows are nearest-neighbor floor(y * 13 / 14).
// Native 0045AB10 requested no font: this is not historical default-DC evidence.
function pixelNumber(rgba: Buffer, text: string, x: number, y: number, color: number, palette: Buffer): void {
  // Literal COLORREF -> measured destination index on the recorded modern
  // offscreen host. WQY14 geometry stays explicit; Win9x/fonts are not inferred.
  const colorref = (color >>> 0).toString(16).padStart(8, '0');
  const mapping = (Object.values(pixelGdi.mappings) as { colorref: string; index: number; rgba: number[] }[])
    .find(entry => entry.colorref === colorref);
  pixelAssert.ok(mapping, 'Original numeric COLORREF requires a fixed GDI observation');
  pixelAssert.ok(Number.isInteger(mapping.index) && mapping.index >= 0 && mapping.index <= 255);
  const colorAt = mapping.index * 4;
  pixelAssert.deepEqual([...palette.subarray(colorAt, colorAt + 4)], mapping.rgba);
  const raw = pixelSource(pixelAtlas.resource);
  pixelAssert.equal(pixelHash(raw), '5e6618436a56285e96362f78246039aaa9290dde05cdf114490aeff202fcff16');
  const strike = pixelAtlas.strikes.find((entry: any) => entry.height === 13);
  pixelAssert.deepEqual(strike, { height: 13, offset: 181560, rowBytes: 2, bytesPerGlyph: 26 });
  const characters = Array.from(pixelAtlas.characters as string);
  for (const ch of text) {
    pixelAssert.match(ch, /^[0-9-]$/); pixelAssert.ok(pixelAtlas.halfWidthCharacters.includes(ch));
    const index = characters.indexOf(ch); pixelAssert.ok(index >= 0);
    for (let row = 0; row < 14; row++) for (let column = 0; column < 7; column++) {
      const at = strike.offset + index * strike.bytesPerGlyph + Math.floor(row * 13 / 14) * strike.rowBytes;
      if ((raw[at]! & (128 >> column)) === 0) continue;
      const destination = ((y + row) * 640 + x + column) * 4;
      palette.copy(rgba, destination, colorAt, colorAt + 4);
    }
    x += 7;
  }
}

let pixelEvidence: Record<string, any> | undefined;
export function originalPixelEvidence(): Record<string, any> {
  if (pixelEvidence) return pixelEvidence;
  pixelAssert.equal(pixelHash(pixelNativeBytes), 'cf9a5dc14bc1b72c66385453338c11cf24604ea897fe8b2777361a2c69b9458d');
  const native = pixelNative.pixelEvidence, selected = pixelFlc(native.selectedAnimation.resource);
  pixelAssert.equal(selected.length, 2);
  for (let frame = 0; frame < 2; frame++) {
    pixelAssert.equal(pixelHash(selected[frame]!.indices), native.selectedAnimation.frames[frame].indicesSha256);
    pixelAssert.equal(selected[frame]!.indices.toString('hex'), native.selectedAnimation.frames[frame].indicesHex);
  }
  const backgrounds = pixelFlc(native.backgroundFirstFrame.resource), palette = Buffer.from(native.paletteRgba);
  pixelAssert.equal(pixelHash(pixelGdiBytes), '93e69c95c28a5c60b950b5db24b2113880e34243b97ad8f7393f70be418dfd81');
  pixelAssert.equal(pixelGdi.nativeSource.originalExe.sha256, pixelNative.sourceSha256);
  pixelAssert.equal(pixelBitmapGdi.sourceSha256, pixelNative.sourceSha256);
  pixelAssert.equal(pixelBitmapGdi.paletteRgbaSha256, pixelGdi.paletteRgbaSha256);
  pixelAssert.equal(pixelGdi.paletteRgbaSha256, 'a6e09b44dc2087a84c88167fc98aedd9eed5f834529b4a76d97ebeca6062a403');
  pixelAssert.equal(pixelHash(Buffer.from(pixelGdi.paletteRgba)), pixelGdi.paletteRgbaSha256);
  pixelAssert.equal(pixelHash(palette), pixelGdi.paletteRgbaSha256);
  pixelAssert.deepEqual(palette, Buffer.from(pixelGdi.paletteRgba));
  for (const [name, colorref, index] of [['red', '000000ff', 81], ['white', '00ffffff', 255]] as const) {
    pixelAssert.equal(pixelGdi.mappings[name].colorref, colorref);
    pixelAssert.equal(pixelGdi.mappings[name].index, index);
  }
  pixelAssert.equal(backgrounds.length, 3);
  pixelAssert.equal(pixelHash(backgrounds[0]!.indices), native.backgroundFirstFrame.frames[0].indicesSha256);
  pixelAssert.deepEqual(backgrounds[0]!.palette, palette);
  pixelAssert.equal(pixelHash(palette), native.paletteSha256);
  for (const background of backgrounds) pixelAssert.deepEqual(background.palette, palette);
  pixelEvidence = { nativeFixtureSha256: pixelHash(pixelNativeBytes), selectedSourceSha256: pixelHash(pixelSource(native.selectedAnimation.resource)),
    selectedIndexHashes: selected.map(frame => pixelHash(frame.indices)), backgroundSourceSha256: pixelHash(pixelSource(native.backgroundFirstFrame.resource)),
    backgroundIndexHashes: backgrounds.map(frame => pixelHash(frame.indices)), paletteSha256: pixelHash(palette),
    atlasSha256: pixelHash(pixelAtlasBytes), glyphResource: pixelAtlas.resource, glyphSha256: pixelHash(pixelSource(pixelAtlas.resource)),
    gdiColorMapFixtureSha256: pixelHash(pixelGdiBytes), gdiBitmapCatalogSha256: pixelHash(pixelBitmapGdiBytes),
    regions: pixelRegions, method: 'Independent scalar BMP/FLC and WQY mono1 reads; complete rectangles including all blank/background pixels. Original decoder cross-checks selected frames 0/1 and background frame 0. Static original battle palette; WQY14 held as explicit environment condition. Numeric COLORREF uses fixed modern offscreen GDI destination-index observations.',
    limits: 'Bitmap colors and numeric COLORREF use offscreen GDI observations at the recorded modern host and palette. Text rasterization uses the approved WQY glyphs.' };
  return pixelEvidence;
}

export function expectedPixels(game: Record<string, any>, draws: readonly NativePixelDraw[], remapBitmaps = true): Buffer {
  originalPixelEvidence();
  // This scenario never selects items or hovers while taking a screenshot.
  // Held item/card-count/health widgets are above y389; attack button is x375+
  // and ends before y440. The native attack/defense bitmap labels end at x400.
  pixelAssert.equal(game.selectedItem, null); pixelAssert.equal(game.itemScroll, 0);
  pixelAssert.equal(game.hpDelta, 0); pixelAssert.equal(game.enemyHpDelta, 0);
  for (let slot = 0; slot < game.items.length; slot++) {
    const [x, y] = pixelRules.heldBattlePositions[slot];
    const meta = pixelRules.resourcesByAddress['0x' + (0x495fc8 + game.items[slot] * 4).toString(16).padStart(8, '0')];
    pixelAssert.ok(y + meta.height <= 389 || x >= 445);
  }
  const palette = Buffer.from(pixelNative.pixelEvidence.paletteRgba), rgba = Buffer.alloc(640 * 480 * 4);
  const background = pixelFlc('install/endfight/xw02.flc')[game.backgroundTrack.frame]!;
  pixelBlit(rgba, background, 0, 0, palette, null);
  for (const draw of draws) {
    if (draw.kind === 'number') pixelNumber(rgba, draw.text ?? String(draw.value), draw.x, draw.y, draw.color ?? 255, palette);
    else if (draw.kind === 'hand') {
      const bitmap = pixelBmp(draw.resource!);
      let indices = bitmap.indices;
      if (remapBitmaps) {
        const changes = pixelBitmapGdi.indexMaps[draw.resource!];
        pixelAssert.ok(Array.isArray(changes));
        const map = new Map<number, number>(changes);
        indices = Buffer.from(indices.map(index => map.get(index) ?? index));
      }
      pixelBlit(rgba, { ...bitmap, indices }, draw.x, draw.y, palette, 1, draw.sourceRect ?? undefined);
    } else {
      pixelAssert.equal(draw.resource, 'install/endfight/xtb.flc');
      const selected = pixelFlc(draw.resource); pixelBlit(rgba, selected[draw.frame ?? 0]!, draw.x, draw.y, palette, selected[0]!.indices[0]!);
    }
  }
  for (const layer of game.layers) {
    const resource = layer.assetPath ?? layer.resource;
    if (resource === 'install/endfight/xw02.flc') continue;
    const animation = pixelFlc(resource), image = animation[layer.frame]!;
    const key = layer.firstPixelTransparent ? animation[0]!.indices[0]! : layer.transparentIndex;
    pixelAssert.ok(typeof key === 'number');
    // Each actual native actor is decoded and overlaid. In the selected window
    // it must have no opaque pixels in either audited plane, so order between
    // the number text and those actors cannot silently influence the assertion.
    for (const [left, top, width, height] of pixelRegions) {
      let opaque = 0;
      for (let y = top; y < top + height; y++) for (let x = left; x < left + width; x++) {
        const sx = x - layer.x, sy = y - layer.y;
        if (sx >= 0 && sx < image.width && sy >= 0 && sy < image.height && image.indices[sy * image.width + sx] !== key) opaque++;
      }
      pixelAssert.equal(opaque, 0, resource + ' frame ' + layer.frame + ' overlaps audited region');
    }
    pixelBlit(rgba, image, layer.x, layer.y, palette, key);
  }
  return rgba;
}


class Driver {
  readonly trace: unknown[] = [];
  readonly expected: Record<string, any>;
  readonly selected = freshTracks();
  constructor(readonly page: Page, state: Record<string, any>, readonly info: TestInfo) { this.expected = structuredClone(state); }
  private sync(): void { this.expected.pending.state = structuredClone(this.expected.hostActivity.game); this.expected.lastSeq++; this.expected.revision++; }
  async pointerAway(): Promise<void> {
    const box = (await this.page.locator('#game-canvas').boundingBox())!;
    await this.page.mouse.move(box.x + 620 * box.width / 640, box.y + 470 * box.height / 480); await ready(this.page);
    expect((await inspectState(this.page)).state, 'Pointer motion has no final-battle domain command').toEqual(this.expected);
  }
  async click(action: 'selectCard' | 'attack'): Promise<void> {
    const before = structuredClone(this.expected);
    queue(this.expected.hostActivity.game, action, action === 'selectCard' ? 0 : undefined); this.sync();
    await control(this.page, action === 'selectCard' ? '选择最终战卡片 1' : '最终战出招');
    await expect.poll(async () => (await inspectState(this.page)).state.lastSeq).toBe(this.expected.lastSeq);
    expect((await inspectState(this.page)).state, 'A real click only queues the original action, preserving all other fields and RNG').toEqual(this.expected);
    this.trace.push({ actualMouse: action, before: before.lastSeq, after: this.expected.lastSeq, state: structuredClone(this.expected) });
    await this.pointerAway();
  }
  async tick(label: string, elapsed = 1): Promise<void> {
    expect(elapsed).toBeGreaterThan(0);
    const before = structuredClone(this.expected), draws = referenceTick(this.expected.hostActivity.game, this.expected.rng, elapsed, this.selected);
    this.sync();
    await this.page.evaluate(frameMs => window.__virtualLifeBevy!.input!({ frameMs }), elapsed);
    await expect.poll(async () => ((await diagnostic(this.page)).snapshot.pending as any)?.state.clockMs).toBe(this.expected.pending.state.clockMs);
    await ready(this.page);
    const actual = await inspectState(this.page);
    expect(actual.state, `${label}: complete state, original RNG and every pending/host field`).toEqual(this.expected);
    expect(actual.presentation.pointer).toEqual([620, 470]);
    this.trace.push({ label, elapsed, beforeClock: before.pending.state.clockMs, clock: this.expected.pending.state.clockMs,
      stateSha256: sha256(canonical(actual.state)), state: actual.state, draws });
    const wanted = expectedPixels(this.expected.pending.state, draws);
    const image = png(await this.page.locator('#game-canvas').screenshot({ path: this.info.outputPath(label + '.png') }));
    expect([image.width, image.height]).toEqual([640, 480]);
    const regions = pixelRegions.map(([x, y, width, height]) => {
      let differences = 0; let first: unknown;
      const actualPixels: number[] = [], expectedPlane: number[] = [];
      for (let row = y; row < y + height; row++) for (let column = x; column < x + width; column++) {
        const offset = (row * 640 + column) * 4;
        const expected = Array.from(wanted.subarray(offset, offset + 4)), actual = Array.from(image.rgba.slice(offset, offset + 4));
        actualPixels.push(...actual); expectedPlane.push(...expected);
        if (actual.some((channel, i) => channel !== expected[i])) { differences++; first ??= { x: column, y: row, expected, actual }; }
      }
      return { bounds: [x, y, width, height], comparedPixels: width * height, differences, first,
        actualSha256: sha256(Buffer.from(actualPixels)), expectedSha256: sha256(Buffer.from(expectedPlane)) };
    });
    expect((await inspectState(this.page)).state, 'Screenshot and inspection preserve all saved fields and RNG').toEqual(this.expected);
    this.trace.push({ label, screenshot: label + '.png', pixelEvidence: originalPixelEvidence(), regions,
      cursor: { position: [620, 470], intersectsEitherRegion: false }, sourceUnchanged: true, stateUnchanged: true });
    for (const region of regions) expect.soft(region.differences, `${label}: full ${region.bounds.join(',')} original draw plane`).toBe(0);
  }
}

test('controlled final battle keeps the submitted hand and powers through real selection and attack', async ({ page }, info) => {
  test.setTimeout(300_000);
  const source = sourceEvidence(), nativeProof = nativeEvidence();
  const imported = expectedImportedState(source.state);
  const errors = await open(page); await freeze(page); await importScenario(page, 'final-combat');
  const renderer = 'webgpu';
  await expect(page.locator('#game-canvas')).toHaveAttribute('data-renderer', renderer!);
  expect((await inspectState(page)).state, 'Import only removes the three explicitly repaired blocker labels').toEqual(imported);
  const driver = new Driver(page, imported, info);
  try {
    await driver.pointerAway();
    await driver.click('selectCard');
    await driver.tick('selection-frame-old-powers-and-hand');
    expect(driver.expected.pending.state).toMatchObject({ attack: 234, defense: 139 });
    await driver.tick('following-frame-new-powers-and-selected-flc');
    await driver.click('attack');
    await driver.tick('accepted-attack-retains-five-submitted-cards');
    expect(driver.expected.pending.state.cards).toHaveLength(4);
    await driver.tick('refill-draws-moved-card-and-settled-prefix');
    await driver.tick('next-refill-draws-second-moved-card-and-prefix');
    expect(errors).toEqual([]);
  } finally {
    await info.attach('final-draw-native-source-and-inputs.json', { body: JSON.stringify({ renderer, source: source.evidence,
      native: nativeProof, trace: driver.trace }), contentType: 'application/json' });
  }
});

test('legacy final battle selection clock starts at the restored original time', async ({ page }, info) => {
  test.setTimeout(300_000);
  const source = sourceEvidence(), nativeProof = nativeEvidence(), imported = expectedImportedState(source.state);
  const constructor = native.constructorObjects['0x004e64b4'];
  expect(constructor.constructorArguments).toMatchObject({ frameCount: 2, frameDurationMs: 85 });
  expect(constructor.initializedFields).toEqual({ frame: 0, previousFrame: 0, lastTick: 0, first: true });
  // Explicitly identify the frozen BEFORE binary's known schema. Only this
  // added test uses the switch; never infer a schema from observed output or
  // remove a field from actual state to make a comparison pass.
  const historyMode = process.env.PLAYWRIGHT_FINAL_DRAW_HISTORY ?? 'captured';
  expect(['absent', 'captured']).toContain(historyMode);
  const errors = await open(page); await freeze(page); await importScenario(page, 'final-combat');
  const renderer = 'webgpu';
  await expect(page.locator('#game-canvas')).toHaveAttribute('data-renderer', renderer!);
  expect((await inspectState(page)).state).toEqual(imported);
  const driver = new Driver(page, imported, info);
  const clockTrace: unknown[] = [];
  try {
    await driver.pointerAway(); await driver.click('selectCard');
    for (const [label, elapsed] of [
      ['clock-selection-frame', 1], ['clock-first-selected-submission', 1], ['clock-selected-strict-86ms', 86],
    ] as const) {
      const draws = referenceTick(driver.expected.hostActivity.game, driver.expected.rng, elapsed, driver.selected);
      if (historyMode === 'absent') delete driver.expected.hostActivity.game.drawnCombat;
      driver.expected.pending.state = structuredClone(driver.expected.hostActivity.game);
      driver.expected.lastSeq++; driver.expected.revision++;
      await page.evaluate(frameMs => window.__virtualLifeBevy!.input!({ frameMs }), elapsed);
      await expect.poll(async () => ((await diagnostic(page)).snapshot.pending as any)?.state.clockMs)
        .toBe(driver.expected.pending.state.clockMs);
      await ready(page);
      const actual = await inspectState(page);
      expect(actual.state, `${label}: complete state/RNG under explicitly selected ${historyMode} draw-history schema`).toEqual(driver.expected);
      if (historyMode === 'absent') {
        expect(actual.state.hostActivity.game).not.toHaveProperty('drawnCombat');
        expect(actual.state.pending.state).not.toHaveProperty('drawnCombat');
      }
      expect(actual.presentation.pointer).toEqual([620, 470]);
      const wanted = expectedPixels(driver.expected.pending.state, draws, historyMode === 'captured');
      const image = png(await page.locator('#game-canvas').screenshot({ path: info.outputPath(label + '.png') }));
      expect([image.width, image.height]).toEqual([640, 480]);
      const regions = pixelRegions.map(([x, y, width, height]) => {
        let differences = 0; let first: unknown;
        const actualPixels: number[] = [], expectedPlane: number[] = [];
        for (let row = y; row < y + height; row++) for (let column = x; column < x + width; column++) {
          const offset = (row * 640 + column) * 4;
          const expected = Array.from(wanted.subarray(offset, offset + 4)), received = Array.from(image.rgba.slice(offset, offset + 4));
          actualPixels.push(...received); expectedPlane.push(...expected);
          if (received.some((channel, i) => channel !== expected[i])) { differences++; first ??= { x: column, y: row, expected, actual: received }; }
        }
        return { bounds: [x, y, width, height], comparedPixels: width * height, differences, first,
          actualSha256: sha256(Buffer.from(actualPixels)), expectedSha256: sha256(Buffer.from(expectedPlane)) };
      });
      expect((await inspectState(page)).state, 'Taking a clock-boundary screenshot leaves the complete state/RNG unchanged').toEqual(driver.expected);
      const selectedDraw = draws.find(draw => draw.kind === 'selectedAnimation');
      clockTrace.push({ label, elapsedMs: elapsed, clockMs: driver.expected.pending.state.clockMs,
        completeStateMatched: true, stateSha256: sha256(canonical(actual.state)), state: actual.state, draws, regions,
        originalSelectedTrack: structuredClone(driver.selected[0]), presentationClocks: actual.presentation.profile?._finalCardClocks,
        sourceUnchanged: true, historyMode, cursor: [620, 470] });
      for (const region of regions) expect.soft(region.differences, `${label}: full original ${region.bounds.join(',')} plane`).toBe(0);
      if (elapsed === 86) {
        expect(driver.expected.pending.state.clockMs).toBe(7907);
        expect(selectedDraw).toMatchObject({ frame: 1, resource: 'install/endfight/xtb.flc', x: 25, y: 389 });
        expect(driver.selected[0]).toEqual({ frame: 1, lastTick: 7907, first: false });
        expect.soft(actual.presentation.profile?._finalCardClocks?.selected?.[0]?.frame,
          'The real selected FLC reaches original frame 1 after its strict 85ms interval').toBe(1);
      }
    }
    expect(errors).toEqual([]);
  } finally {
    await info.attach('final-selection-clock-native-and-visible.json', { body: JSON.stringify({ renderer, historyMode,
      source: source.evidence, native: nativeProof, constructor, pixelEvidence: originalPixelEvidence(),
      actualInputs: driver.trace, clockTrace }), contentType: 'application/json' });
  }
});
