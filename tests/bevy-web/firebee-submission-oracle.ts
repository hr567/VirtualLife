// Read-only original-media witnesses. No product renderer, runtime draw list,
// or reconstructed animation schedule supplies these expected pixels.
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
const resources = {
  death: ['install/firebee/jb.flc', 'f5084841fdb78064e138fdae4304a403b92b4eff18374b7f1239be4ab1516ee5'],
  plane: ['install/firebee/plane.bmp', '9c9a6868978a9b07d063276f3e6e4c3f6b481e784c20141b001d36a5c47e1e12'],
  board: ['install/firebee/back.bmp', 'f253d3d07069f0234c7e113c1673cc427097a6ec6c0fc869e2b7ab815a836cde'],
  background: ['install/firebee/bg06.bmp', 'f1fa98a41780a2f28e694129a48834bc7e4964f3ddb072a3aaf0f480a3a2a917'],
} as const;
function asset(name: keyof typeof resources): Buffer {
  const [resource, hash] = resources[name]; expect(manifest.resources[resource]?.sha256).toBe(hash);
  const row = objects.get(hash); expect(row, resource).toBeDefined();
  const value = bytes(row!.path); expect(sha(value), resource).toBe(hash); return value;
}

interface Indexed { width: number; height: number; indices: Uint8Array; palette: Uint8Array }
function bmp(name: 'plane' | 'board' | 'background'): Indexed {
  const data = asset(name), width = data.readInt32LE(18), signedHeight = data.readInt32LE(22), height = Math.abs(signedHeight);
  expect([data.toString('ascii', 0, 2), data.readUInt16LE(28), data.readUInt32LE(30)]).toEqual(['BM', 8, 0]);
  expect(data.readUInt32LE(46) || 256).toBe(256);
  const stride = Math.ceil(width / 4) * 4, start = data.readUInt32LE(10), colors = 14 + data.readUInt32LE(14);
  const indices = new Uint8Array(width * height), palette = new Uint8Array(768);
  assert.ok(width > 0 && start + stride * height <= data.length && colors + 1024 <= start);
  for (let color = 0; color < 256; color++) palette.set([data[colors + color * 4 + 2]!, data[colors + color * 4 + 1]!, data[colors + color * 4]!], color * 3);
  for (let y = 0; y < height; y++) indices.set(data.subarray(start + (signedHeight > 0 ? height - 1 - y : y) * stride,
    start + (signedHeight > 0 ? height - 1 - y : y) * stride + width), y * width);
  return { width, height, indices, palette };
}
function deathFrames(): Indexed[] {
  const data = asset('death'), width = data.readUInt16LE(8), height = data.readUInt16LE(10);
  expect([data.readUInt16LE(4), data.readUInt16LE(6), width, height, data.readUInt16LE(12)]).toEqual([0xaf12, 20, 80, 80, 8]);
  const indices = new Uint8Array(width * height), palette = new Uint8Array(768), frames: Indexed[] = [];
  let oddByteCommands = 0;
  for (let at = 128; at + 16 <= data.length && frames.length < 20;) {
    const size = data.readUInt32LE(at), magic = data.readUInt16LE(at + 4);
    assert.ok(size >= 16 && at + size <= data.length, 'JB outer frame bounds');
    if (magic === 0xf1fa) {
      const chunks = data.readUInt16LE(at + 6); let chunk = at + 16;
      for (let item = 0; item < chunks; item++) {
        const length = data.readUInt32LE(chunk), kind = data.readUInt16LE(chunk + 4), end = chunk + length;
        assert.ok(length >= 6 && end <= at + size, 'JB chunk bounds'); let p = chunk + 6;
        const byte = (): number => { assert.ok(p < end); return data.readUInt8(p++); };
        const signed = (): number => { assert.ok(p < end); return data.readInt8(p++); };
        const word = (): number => { assert.ok(p + 2 <= end); const value = data.readUInt16LE(p); p += 2; return value; };
        if (kind === 4) {
          const packets = word(); let color = 0;
          for (let packet = 0; packet < packets; packet++) {
            color += byte(); const count = byte() || 256; assert.ok(color + count <= 256);
            for (let i = 0; i < count * 3; i++) palette[color * 3 + i] = byte(); color += count;
          }
        } else if (kind === 15) {
          for (let y = 0; y < height; y++) {
            const packets = byte(); let x = 0;
            for (let packet = 0; packet < packets; packet++) {
              const count = signed(); assert.notEqual(count, 0); assert.ok(x + Math.abs(count) <= width);
              if (count > 0) { const value = byte(); indices.fill(value, y * width + x, y * width + x + count); x += count; }
              else for (let i = 0; i < -count; i++) indices[y * width + x++] = byte();
            }
            assert.equal(x, width, 'JB complete BRUN row');
          }
        } else if (kind === 7) {
          const lines = word(); let y = 0;
          for (let line = 0; line < lines; line++) {
            let command = word(); while ((command & 0xc000) === 0xc000) { y += 65536 - command; command = word(); }
            let last: number | null = null;
            if ((command & 0xc000) === 0x8000) { oddByteCommands++; last = command & 255; command = word(); }
            assert.equal(command & 0xc000, 0); assert.ok(y < height); let x = 0;
            for (let packet = 0; packet < command; packet++) {
              x += byte(); const count = signed(); assert.ok(x + Math.abs(count) * 2 <= width);
              if (count < 0) { const a = byte(), b = byte(); for (let i = 0; i < -count; i++) { indices[y * width + x++] = a; indices[y * width + x++] = b; } }
              else for (let i = 0; i < count * 2; i++) indices[y * width + x++] = byte();
            }
            if (last !== null) indices[y * width + width - 1] = last; y++;
          }
        } else assert.equal(kind, 18, 'JB only postage stamp metadata is ignored');
        assert.ok(p <= end); chunk = end;
      }
      assert.ok(chunk <= at + size); frames.push({ width, height, indices: indices.slice(), palette: palette.slice() });
    } else assert.equal(magic, 0xf100, 'JB prefix frame');
    at += size;
  }
  expect(frames).toHaveLength(20); expect(oddByteCommands).toBe(0);
  expect(sha(frames[18]!.indices)).toBe('a30e94398f784e260b0aa551bad7b88edee2331457c15bd1b9311256949515c4');
  expect(sha(frames[19]!.indices)).toBe('308aaf765dffc2210d1104c1b7e56f9c1dc4e76503cb5c8a424cc4e7c52a2949');
  expect(sha(frames[18]!.palette)).toBe('9337aa438c0b256240af469561fffa552043c474d6ae73cf36c719a3ce1ee35b');
  expect(sha(frames[19]!.palette)).toBe(sha(frames[18]!.palette)); return frames;
}

export function sourceProof(scenarioFile: string): Json {
  const path = 'tests/fixtures/public-captures/minigame-firebee-playing.state.json', domain = bytes(path).toString('utf8');
  expect([Buffer.byteLength(domain), sha(domain)]).toEqual([23062, 'f78cc513eb1ebd4db841a61ad5cc9a14b9d60d5ee485913438e1b55945ca6c3f']);
  const envelopeJson = bytes(scenarioFile).toString('utf8'), envelope = JSON.parse(envelopeJson), parsed = JSON.parse(domain);
  expect([Buffer.byteLength(envelopeJson), sha(envelopeJson)]).toEqual([26957, 'baeaa504dab556ca7b8c15fe5278de9ba07e8518ee893152ed08bb3d1fbe5cf4']);
  expect(Object.keys(envelope).sort()).toEqual(['checksum', 'contentId', 'format', 'payload', 'savedAt', 'version']);
  expect(envelope).toMatchObject({ format: 'virtual-life-bevy-save', version: 1, payload: domain, checksum: sha(domain) });
  expect(parsed.checksum).toBe('0bea8f08b6d76143ae8ebe24d18f97252675a8e715a1bb075fdecbea5a5e28d0');
  expect(parsed.state).toMatchObject({ lastSeq: 22516, revision: 22516, mapId: 'social', turn: 47,
    rng: { state: 2337146840, draws: 5972 }, stats: { money: 4123 },
    pending: { kind: 'minigame', game: 'firebee', state: { phase: 'playing', clockMs: 142, score: 0,
      playerX: 285, playerState: 0, wave: 6, playerShots: [], enemyShots: [], failed: false } } });
  expect(parsed.presentation).toBeUndefined(); expect(parsed.state.presentation).toBeUndefined();
  const index = json('output/bevy-scenarios/manifest.json'), row = (index.scenarios as Json[]).find(value => value.id === 'recorded-minigame-firebee-playing');
  expect(row).toMatchObject({ source: path, sourceSha256: sha(domain), file: 'recorded-minigame-firebee-playing.json', lastSeq: 22516, statePhase: 'playing' });
  bytes('crates/virtual-life-core/examples/export_web_scenarios.rs');
  return { envelopeJson, envelopeSha256: sha(envelopeJson), domain, domainSha256: sha(domain), source: path,
    sourceManifestRow: row, unchangedEntireDomain: true,
    scope: 'Existing public life-probe checkpoint, unchanged wrapper import and genuine subsequent browser inputs; no phase, score, RNG, VM, frame or presentation injection.' };
}
export function originalSubmissionProof(): Json {
  const file = 'tests/fixtures/original-minigame-input.json', original = json(file);
  // audit40 appends rewardSubmission and its captured-fist-surface evidence.
  // The original firebeeSubmission group remains byte-for-byte unchanged.
  expect(sourcePins[file]!.sha256).toBe('4c8e0324876782ec34cf7b93aba54aaf87f4cd67f8a529159a8fe1629c173746');
  expect(original.source.sha256).toBe('e725c9c7dd9de766cd1bf66dba18260858e447980c65efbd292a9cd3687ef4c0');
  const groups = original.firebeeSubmission as Record<string, Json[]>, rows = Object.values(groups).flat();
  expect(rows).toHaveLength(184); expect(rows.reduce((sum, row) => sum + row.bytes.length / 2, 0)).toBe(697);
  const required: Record<string, string> = { '00446002': '0fbf05646c4e00', '0044601D': 'e8ee4a0100',
    '00446C06': 'e845190100', '00446C17': '3bd1', '00446C1B': '895c2454', '00446C4A': 'e8d1ff0000',
    '00446C4F': '8b442454', '00446C53': '85c0', '00446C55': '0f8444f3ffff' };
  for (const [address, hex] of Object.entries(required)) expect(rows.find(row => row.address === address)?.bytes, address).toBe(hex);
  const rewardRows = [...original.rewardSubmission.counterReturn, ...original.rewardSubmission.firebee] as Json[];
  const rewardRequired = { '00453C5B': '3ddc050000', '00453C65': '32c0', '00453C6B': 'c3',
    '00445D91': 'ff5204', '00445D9A': 'e861dd0000', '00445DAE': 'e86d0e0100' };
  for (const [address, hex] of Object.entries(rewardRequired)) expect(rewardRows.find(row => row.address === address)?.bytes, address).toBe(hex);
  return { source: file, sha256: sourcePins[file]!.sha256, groups: Object.keys(groups), instructions: rows.length,
    rewardSubmission: { instructions: rewardRows.length, required: rewardRequired, order: 'background; silent no-draw counter return after strictly1500ms; final Flip; cleanup' },
    bytes: 697, required, scope: 'Retained Visual Studio static disassembly cross-checked against original PE; this browser test executes neither the EXE nor original graphics helpers.',
    order: 'read and draw score; collide; draw death; test last frame; submit; check finished; optional reward; cleanup' };
}

export interface Witness { pixels: Pixels; mask: Uint8Array; count: number; maskSha256: string; source: Json }
const blank = (): Pixels => ({ width: 640, height: 480, rgba: new Uint8Array(640 * 480 * 4) });
export const countMask = (mask: Uint8Array): number => mask.reduce((sum, item) => sum + item, 0);
export function rectangle(x: number, y: number, width: number, height: number): Uint8Array {
  const mask = new Uint8Array(640 * 480);
  for (let row = y; row < y + height; row++) for (let col = x; col < x + width; col++) mask[row * 640 + col] = 1;
  return mask;
}
export function difference(actual: Pixels, expected: Pixels, mask: Uint8Array): Json {
  expect([actual.width, actual.height, expected.width, expected.height]).toEqual([640, 480, 640, 480]);
  let checked = 0, mismatched = 0; const examples: Json[] = [];
  for (let i = 0; i < mask.length; i++) if (mask[i]) {
    checked++; const at = i * 4;
    if ([0, 1, 2].some(c => actual.rgba[at + c] !== expected.rgba[at + c])) {
      mismatched++; if (examples.length < 16) examples.push({ x: i % 640, y: Math.floor(i / 640),
        actual: [...actual.rgba.slice(at, at + 3)], expected: [...expected.rgba.slice(at, at + 3)] });
    }
  }
  expect(checked).toBeGreaterThan(0); return { checked, mismatched, examples, maskSha256: sha(mask) };
}
export function pixelRecords(actual: Pixels, mask: Uint8Array): Json[] {
  return Array.from(mask.entries()).filter(([, selected]) => selected !== 0).map(([i]) => ({ x: i % 640, y: Math.floor(i / 640), rgb: [...actual.rgba.slice(i * 4, i * 4 + 3)] }));
}
function witness(pixels: Pixels, mask: Uint8Array, source: Json): Witness {
  return { pixels, mask, count: countMask(mask), maskSha256: sha(mask), source };
}
export function mediaWitnesses(): { removed: Witness; retained: Uint8Array; board: Witness; rewardBackground: Witness; evidence: Json } {
  const frames = deathFrames(), before = frames[18]!, final = frames[19]!, plane = bmp('plane'), board = bmp('board'), background = bmp('background');
  expect([plane.width, plane.height, board.width, board.height, background.width, background.height]).toEqual([80, 60, 433, 348, 640, 480]);
  expect([plane.indices[0], board.indices[0]]).toEqual([1, 0]); expect(sha(plane.palette)).toBe(sha(board.palette));
  const removed = new Uint8Array(640 * 480), retained = new Uint8Array(640 * 480), boardMask = new Uint8Array(640 * 480);
  const underPixels = blank(), boardPixels = blank(), changes: Json[] = [];
  for (let i = 0; i < before.indices.length; i++) {
    const old = before.indices[i]!, next = final.indices[i]!, x = i % 80, y = Math.floor(i / 80), at = (y + 350) * 640 + x + 285;
    if (old !== next) {
      expect([old, next]).toEqual([215, 1]); expect(y).toBeLessThan(plane.height); const under = plane.indices[y * 80 + x]!;
      expect(under).not.toBe(1); removed[at] = 1; underPixels.rgba.set(plane.palette.subarray(under * 3, under * 3 + 3), at * 4);
      changes.push({ x: x + 285, y: y + 350, localX: x, localY: y, beforeIndex: old, finalIndex: next, planeIndex: under,
        planeRgb: [...plane.palette.subarray(under * 3, under * 3 + 3)] });
    } else if (next !== 1) { expect(next).toBe(215); retained[at] = 1; }
  }
  expect([countMask(removed), countMask(retained)]).toEqual([14, 7]);
  for (let y = 346; y < 348; y++) for (let x = 0; x < board.width; x++) {
    const index = board.indices[y * board.width + x]!; if (index === 0) continue;
    const at = (y + 66) * 640 + x + 103, behind = background.indices[at]!;
    const color = board.palette.subarray(index * 3, index * 3 + 3);
    expect([...color]).not.toEqual([...background.palette.subarray(behind * 3, behind * 3 + 3)]);
    boardMask[at] = 1; boardPixels.rgba.set(color, at * 4);
  }
  expect(countMask(boardMask)).toBe(9);
  const evidence = { death: { resource: resources.death[0], beforeFrame: 18, finalFrame: 19, x: 285, y: 350, colorKey: 1,
    beforeIndicesSha256: sha(before.indices), finalIndicesSha256: sha(final.indices), beforeOpaque: 21, finalOpaque: 7,
    rawRgb215: [...final.palette.subarray(645, 648)], sixBitRoundTripRgb215: [...final.palette.subarray(645, 648)].map(value => value & 252) },
    underlay: { resource: resources.plane[0], x: 285, y: 350, colorKey: 1, all14Opaque: true, paletteEqualsEntireSharedBackPalette: true },
    sharedPalette: { resource: resources.board[0], rgbSha256: sha(board.palette) }, changes,
    board: { resource: resources.board[0], screenPatch: [103, 412, 433, 2], colorKey: 0, count: 9, allDifferFromBg06: true },
    limits: 'JB raw255 and six-bit252 conventions are recorded, not asserted as an absolute display oracle. Fourteen exposed PLANE points and nine BACK points are bounded source/shared-palette witnesses, not a full GDI or historical GUI measurement.' };
  expect(evidence.death.rawRgb215).toEqual([255, 255, 204]); expect(evidence.death.sixBitRoundTripRgb215).toEqual([252, 252, 204]);
  const backgroundPixels = blank(), backgroundMask = new Uint8Array(640 * 480).fill(1);
  for (let at = 0; at < background.indices.length; at++) {
    const index = background.indices[at]!;
    backgroundPixels.rgba.set(background.palette.subarray(index * 3, index * 3 + 3), at * 4);
    backgroundPixels.rgba[at * 4 + 3] = 255;
  }
  return { removed: witness(underPixels, removed, evidence.underlay), retained,
    rewardBackground: witness(backgroundPixels, backgroundMask, { resource: resources.background[0], sha256: resources.background[1],
      width: 640, height: 480, palette: 'raw BMP palette; this checks source composition, not unobserved historical GDI conversion',
      nativeOrder: '00445D91 background copy; 00445D9A bonus returns without drawing; 00445DAE final Flip' }),
    board: witness(boardPixels, boardMask, evidence.board), evidence };
}
