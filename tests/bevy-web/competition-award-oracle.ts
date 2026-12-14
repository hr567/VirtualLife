// Independent source-file oracle for the original competition award submits.
// No product renderer, product animation schedule, ignored audit output, or
// browser SceneSprite supplies expected pixels. No original EXE is executed.
import { expect } from '@playwright/test';
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import type { Pixels } from './images';

export type Json = Record<string, any>;
export const sha = (value: string | Uint8Array): string => createHash('sha256').update(value).digest('hex');
export const sourcePins: Record<string, { bytes: number; sha256: string }> = {};
function bytes(file: string): Buffer {
  const value = readFileSync(file); sourcePins[file] = { bytes: value.length, sha256: sha(value) }; return value;
}
function json(file: string): Json { return JSON.parse(bytes(file).toString('utf8')); }
export function unchangedInputs(): void {
  for (const [file, pin] of Object.entries(sourcePins)) expect(sha(readFileSync(file)), file).toBe(pin.sha256);
}

const manifest = json('assets/manifest.json');
expect(sourcePins['assets/manifest.json']!.sha256).toBe('b33c39ac1d58cc66f1b0a3d8d15167c3844d5ce8af03a41ca7f031d8129e441a');
const objects = new Map<string, Json>((manifest.objects as Json[]).map(row => [row.sha256, row]));
const assets = {
  third: { resource: 'install/harvest/no_3.flc', hash: '6c4a6962d6c0e9c9277bf1be3d3b4c1ce04a72c79353cc920c77e5a0c7ba4275', frames: 46, width: 320, height: 240 },
  second: { resource: 'install/harvest/no_2.flc', hash: '971b291819fbf21168a62c59f858d712d8e1f1a21f8bf84499e1aa42d8a1a585', frames: 46, width: 320, height: 240 },
  first: { resource: 'install/harvest/no_1.flc', hash: '164e4fdc26c7d5cc94d40d0a04c7a7104d84d6ba3cacecdb2f395936ac6de92c', frames: 45, width: 320, height: 240 },
  money: { resource: 'install/harvest/feng_mon.flc', hash: '7906347af5f1f0b6c9cd4bd41e285650cccbe1ba9fd0c1b69066cc2b88ac29a7', frames: 69, width: 350, height: 350 },
  opening: { resource: 'install/harvest/feng_ani.flc', hash: 'c8ffc65e2cd26b830cdc64b15a3edff99cfad379832379fe2b8a11aafca21181', frames: 43, width: 400, height: 300 },
} as const;
export const FIRST_RANK = assets.first.resource;
export const MONEY = assets.money.resource;
interface Frame { indices: Uint8Array; palette: Uint8Array }
interface Flic { resource: string; width: number; height: number; frames: Frame[]; boundedCopyTwoByteCases: number }
const cache = new Map<string, Flic>();

function asset(resource: string, expectedHash: string): Buffer {
  expect(manifest.resources[resource]?.sha256, resource).toBe(expectedHash);
  const row = objects.get(expectedHash); expect(row, resource).toBeDefined();
  const value = bytes(row!.path); expect(sha(value), resource).toBe(expectedHash); return value;
}
function flic(meta: (typeof assets)[keyof typeof assets]): Flic {
  const cached = cache.get(meta.resource); if (cached) return cached;
  const data = asset(meta.resource, meta.hash), width = data.readUInt16LE(8), height = data.readUInt16LE(10);
  expect([data.readUInt16LE(4), data.readUInt16LE(6), width, height, data.readUInt16LE(12)])
    .toEqual([0xaf12, meta.frames, meta.width, meta.height, 8]);
  const indices = new Uint8Array(width * height), palette = new Uint8Array(768), frames: Frame[] = [];
  let boundedCopyTwoByteCases = 0, oddByteCommands = 0;
  // The header frame count excludes the physical ring frame at the end.
  for (let at = 128; at + 16 <= data.length && frames.length < meta.frames;) {
    const size = data.readUInt32LE(at); assert.ok(size >= 16 && at + size <= data.length, meta.resource + ' outer frame bounds');
    if (data.readUInt16LE(at + 4) === 0xf1fa) {
      const chunks = data.readUInt16LE(at + 6); let chunk = at + 16;
      for (let item = 0; item < chunks; item++) {
        const length = data.readUInt32LE(chunk), kind = data.readUInt16LE(chunk + 4); let end = chunk + length;
        assert.ok(length >= 6 && end <= at + size, meta.resource + ' chunk bounds');
        let p = chunk + 6;
        const byte = (): number => data.readUInt8(p++), signed = (): number => data.readInt8(p++);
        const word = (): number => { const value = data.readUInt16LE(p); p += 2; return value; };
        if (kind === 4 || kind === 11) {
          const packets = word(); let color = 0;
          for (let packet = 0; packet < packets; packet++) {
            color += byte(); const count = byte() || 256; assert.ok(color + count <= 256, 'Palette packet bounds');
            for (let i = 0; i < count * 3; i++) { const value = byte(); palette[color * 3 + i] = kind === 11 ? value * 4 : value & 252; }
            color += count;
          }
        } else if (kind === 15) {
          for (let y = 0; y < height; y++) {
            const packets = byte(); let x = 0;
            for (let packet = 0; packet < packets; packet++) {
              const count = signed(); assert.notEqual(count, 0); assert.ok(x + Math.abs(count) <= width, 'BRUN row bounds');
              if (count > 0) { const value = byte(); indices.fill(value, y * width + x, y * width + x + count); x += count; }
              else for (let i = 0; i < -count; i++) indices[y * width + x++] = byte();
            }
            assert.equal(x, width, meta.resource + ' complete BRUN row');
          }
        } else if (kind === 7) {
          const lines = word(); let y = 0;
          for (let line = 0; line < lines; line++) {
            let command = word(); while ((command & 0xc000) === 0xc000) { y += 65536 - command; command = word(); }
            let last: number | null = null;
            if ((command & 0xc000) === 0x8000) { oddByteCommands++; last = command & 255; command = word(); }
            assert.equal(command & 0xc000, 0); assert.ok(y < height, 'SS2 row bounds'); let x = 0;
            for (let packet = 0; packet < command; packet++) {
              x += byte(); const count = signed(); assert.ok(x + Math.abs(count) * 2 <= width, 'SS2 packet bounds');
              if (count < 0) {
                const a = byte(), b = byte(); for (let i = 0; i < -count; i++) { indices[y * width + x++] = a; indices[y * width + x++] = b; }
              } else for (let i = 0; i < count * 2; i++) indices[y * width + x++] = byte();
            }
            if (last !== null) indices[y * width + width - 1] = last; y++;
          }
        } else if (kind === 16) {
          // Nine original FENG_ANI COPY chunks omit two bytes from chunk length.
          // The complete pixel plane is present inside that same outer frame.
          if (end - p === width * height - 2 && item === chunks - 1 && at + size === end + 2) { end += 2; boundedCopyTwoByteCases++; }
          assert.equal(end - p, width * height); indices.set(data.subarray(p, end)); p = end;
        } else assert.equal(kind, 18, 'Only postage stamp remains outside the image');
        assert.ok(p <= end, 'Chunk decoder stays inside source bytes'); chunk = end;
      }
      assert.ok(chunk <= at + size); frames.push({ indices: indices.slice(), palette: palette.slice() });
    }
    at += size;
  }
  expect(frames).toHaveLength(meta.frames);
  // These five frozen assets do not require choosing between spec last-column
  // and native packet-cursor placement of an odd SS2 byte.
  expect(oddByteCommands).toBe(0);
  const result = { resource: meta.resource, width, height, frames, boundedCopyTwoByteCases }; cache.set(meta.resource, result); return result;
}

export function sourceProof(scenarioFile: string): Json {
  const oldFile = 'tests/fixtures/browser-competition.json', original = json(oldFile);
  expect(sourcePins[oldFile]!.sha256).toBe('4e5183a2f34e71abb86e9a881931ef75db7dfa957c5a720389e2a80d894cda1c');
  const envelopeJson = bytes(scenarioFile).toString('utf8'), envelope = JSON.parse(envelopeJson), domain = JSON.parse(envelope.payload);
  expect(envelope).toMatchObject({ format: 'virtual-life-bevy-save', version: 1 });
  expect(envelope.checksum).toBe(sha(envelope.payload)); expect(envelope.contentId).toBe(domain.contentHash);
  expect(domain).toMatchObject({ format: 'virtual-life-bevy-save', version: 1 });
  expect(domain.state, 'Existing exporter preserves the entire checked-in domain precondition').toEqual(original.state);
  expect(domain.state).toMatchObject({ revision: 104, lastSeq: 104, mapId: 'park', tileId: 20, turn: 7,
    rng: { state: 3250303071, draws: 14 }, hostActivity: { kind: 'competition', game: { phase: 'menu', selected: null } } });
  expect(envelope.presentation).toBeUndefined(); expect(domain.presentation).toBeUndefined(); expect(domain.state.presentation).toBeUndefined();
  const index = json('output/bevy-scenarios/manifest.json'), row = (index.scenarios as Json[]).find(value => value.id === 'competition');
  expect(row).toMatchObject({ source: oldFile, sourceSha256: sourcePins[oldFile]!.sha256, file: 'competition.json', lastSeq: 104, statePhase: 'menu' });
  bytes('crates/virtual-life-core/examples/export_web_scenarios.rs');
  return { kind: 'existing-exporter-normalized-domain-fixture', envelopeJson, envelopeSha256: sha(envelopeJson),
    domain: envelope.payload, domainSha256: sha(envelope.payload), source: oldFile, sourceSha256: sourcePins[oldFile]!.sha256,
    unchangedEntireState: true, normalization: 'export_web_scenarios.rs:648..674 save_test_state(state), then write_scenario restore and canonical save check',
    sourceManifestRow: row, scope: 'Existing controlled domain scene. Its earlier natural-play provenance is not established; no state/RNG/presentation is rewritten by this browser test.' };
}

export function importedSourceProof(source: Json, importedDomain: string): Json {
  const requested = JSON.parse(source.domain), imported = JSON.parse(importedDomain), expectedState = structuredClone(requested.state);
  const retiredBlockers = [
    'fortune_records_32_33_37_uninitialized_original_memory',
    'final_bonus_cards_37_and_above_overwrite_original_heap_pointers',
    'original_event_nonadvancing_opcode_zero',
  ];
  expect(expectedState.blockers).toEqual(retiredBlockers);
  // The real legacy-import path authenticates the save and then removes these
  // three resolved markers. This describes expected output only; the browser
  // receives the existing unmodified file, including its original blockers.
  expectedState.blockers = [];
  expect(imported.state, 'The complete imported state differs only by the three explicit retired blockers').toEqual(expectedState);
  expect(Object.keys(imported).sort()).toEqual(['checksum', 'contentHash', 'format', 'state', 'version']);
  expect([imported.format, imported.version, imported.contentHash]).toEqual([requested.format, requested.version, requested.contentHash]);
  expect(imported.checksum, 'Canonical Rust struct order is retained in the returned domain JSON')
    .toBe(sha(JSON.stringify(imported.state)));
  bytes('crates/virtual-life-core/src/engine/save.rs');
  return { inputDomainSha256: sha(source.domain), importedDomain, importedDomainSha256: sha(importedDomain),
    exactStateChanges: [{ path: '/state/blockers', before: retiredBlockers, after: [] }],
    derivedEnvelopeChanges: ['/checksum'], rule: 'parse_legacy_save removes only the three retired markers after authentication; competition/RNG remain unchanged.' };
}

export interface Witness { pixels: Pixels; mask: Uint8Array; count: number; maskSha256: string; source: Json }
function blank(): Pixels { const rgba = new Uint8Array(640 * 480 * 4); for (let i = 3; i < rgba.length; i += 4) rgba[i] = 255; return { width: 640, height: 480, rgba }; }
export function fullScreen(): Uint8Array { return new Uint8Array(640 * 480).fill(1); }
export const countMask = (mask: Uint8Array): number => mask.reduce((sum, item) => sum + item, 0);
export function difference(actual: Pixels, expected: Pixels, mask: Uint8Array): Json {
  expect([actual.width, actual.height, expected.width, expected.height]).toEqual([640, 480, 640, 480]);
  let checked = 0, mismatched = 0; const examples: Json[] = [];
  for (let i = 0; i < mask.length; i++) if (mask[i]) {
    checked++; const at = i * 4;
    if ([0, 1, 2].some(c => actual.rgba[at + c] !== expected.rgba[at + c])) {
      mismatched++; if (examples.length < 8) examples.push({ x: i % 640, y: Math.floor(i / 640),
        actual: [...actual.rgba.slice(at, at + 3)], expected: [...expected.rgba.slice(at, at + 3)] });
    }
  }
  expect(checked).toBeGreaterThan(0); return { checked, mismatched, examples, maskSha256: sha(mask) };
}

export function rankWitness(): Witness {
  for (const meta of [assets.third, assets.second, assets.first]) {
    const source = flic(meta), last = source.frames.at(-1)!, before = source.frames.at(-2)!;
    expect(sha(last.indices), meta.resource + ' final and preceding indices').toBe(sha(before.indices));
    expect(sha(last.palette), meta.resource + ' final and preceding palette').toBe(sha(before.palette));
  }
  const source = flic(assets.first), frame = source.frames[44]!, pixels = blank(), mask = new Uint8Array(640 * 480);
  expect(sha(frame.indices)).toBe('3b3c3b6933a459a1c7f4fe4d8a3868443421230e2ee95c7f410a5c8de5847156');
  for (let y = 0; y < source.height; y++) for (let x = 0; x < source.width; x++) {
    const index = frame.indices[y * source.width + x]!;
    // Original rank installs 1..255, leaving entry0 inherited. Do not invent
    // an inherited color for a source index0; key1 is explicitly transparent.
    if (index <= 1) continue;
    const at = (y + 87) * 640 + x + 183; mask[at] = 1;
    pixels.rgba.set(frame.palette.subarray(index * 3, index * 3 + 3), at * 4);
  }
  return { pixels, mask, count: countMask(mask), maskSha256: sha(mask), source: {
    resource: source.resource, frame: 44, precedingFrame: 43, indexSha256: sha(frame.indices),
    paletteRange: [1, 255], paletteCall: '0044C54D', draw: '0044C5B2', flip: '0044C5BD',
    limitation: 'The last rank frame repeats the preceding frame. Pixel equality alone cannot prove its independent submission.' } };
}

export function moneyWitnesses(): { before: Witness; final: Witness; evidence: Json } {
  const money = flic(assets.money), opening = flic(assets.opening), before = money.frames[67]!, final = money.frames[68]!, under = opening.frames[42]!;
  expect(opening.boundedCopyTwoByteCases).toBe(9);
  expect(sha(before.indices)).toBe('3712ec8cd9a5e5ffa3a76442ac320fa27aa895cf8c13ba9971f5e23b5217c959');
  expect(sha(final.indices)).toBe('e669ae72b895a133221cd2ba6f2195c716d2e79bbe308bd6b8b312bbe2a6375d');
  expect(sha(under.indices)).toBe('f3a71cf5faa3d95cbcab4cdc44b728e071e3eef47c0726b063548f4a8a614735');
  expect([...final.indices].every(value => value === 1)).toBe(true);
  expect(sha(final.palette)).toBe(sha(before.palette));
  const mask = new Uint8Array(640 * 480), beforePixels = blank(), finalPixels = blank(), usedUnder = new Set<number>();
  for (let y = 0; y < money.height; y++) for (let x = 0; x < money.width; x++) {
    const oldIndex = before.indices[y * money.width + x]!, lastIndex = final.indices[y * money.width + x]!;
    if (oldIndex === lastIndex) continue;
    expect(lastIndex).toBe(1); expect(oldIndex).toBeGreaterThanOrEqual(2); expect(oldIndex).toBeLessThanOrEqual(201);
    const screenX = x + 136, screenY = y, underX = screenX - 120, underY = screenY - 62;
    expect(underX).toBeGreaterThanOrEqual(0); expect(underX).toBeLessThan(opening.width);
    expect(underY).toBeGreaterThanOrEqual(0); expect(underY).toBeLessThan(opening.height);
    const underIndex = under.indices[underY * opening.width + underX]!; usedUnder.add(underIndex);
    expect(underIndex).toBeGreaterThanOrEqual(2); expect(underIndex).toBeLessThanOrEqual(201);
    const oldColor = before.palette.subarray(oldIndex * 3, oldIndex * 3 + 3), newColor = final.palette.subarray(underIndex * 3, underIndex * 3 + 3);
    expect([...newColor], 'This witness does not require a separate opening palette repair')
      .toEqual([...under.palette.subarray(underIndex * 3, underIndex * 3 + 3)]);
    expect([...newColor]).not.toEqual([...oldColor]);
    const at = screenY * 640 + screenX; mask[at] = 1;
    beforePixels.rgba.set(oldColor, at * 4); finalPixels.rgba.set(newColor, at * 4);
  }
  const count = countMask(mask); expect(count).toBe(208);
  expect([...usedUnder].sort((a, b) => a - b)).toEqual([22, 61, 64, 124, 177, 192, 193, 199]);
  const source = { resource: MONEY, precedingFrame: 67, finalFrame: 68, colorKey: 1, paletteRange: [2, 201],
    paletteCall: '0044C72C', backgroundDraw: '0044C76D', openingDraw: '0044C77F', moneyDraw: '0044C7AE', flip: '0044C7B9',
    underlay: { resource: assets.opening.resource, frame: 42, x: 120, y: 62 },
    screenBoundsInclusive: [346, 257, 370, 275], underlayIndices: [...usedUnder].sort((a, b) => a - b),
    all208UnderlayPixelsOpaque: true, all208ColorsDiffer: true, ownAndSharedUnderlayColorsAgree: true,
    limitation: 'All 208 points lie on an opaque FLC underlay; no unobserved BMP GDI mapping or full original GUI screenshot is inferred.' };
  const common = { mask, count, maskSha256: sha(mask), source };
  return { before: { ...common, pixels: beforePixels }, final: { ...common, pixels: finalPixels }, evidence: source };
}
