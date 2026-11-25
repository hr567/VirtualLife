// AUDIT39 independent source-index and instruction-derived scalar witnesses.
// This file does not import the application renderer, presentation clocks,
// live SceneSprites, or ignored output evidence.
import { expect } from '@playwright/test';
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import type { Pixels } from './images';

export type Json = Record<string, any>;
export const sha = (value: string | Uint8Array): string => createHash('sha256').update(value).digest('hex');
export const sourcePins: Record<string, { bytes: number; sha256: string }> = {};
function source(path: string, hash?: string): Buffer {
  const bytes = readFileSync(path), actual = sha(bytes);
  if (hash) expect(actual, path).toBe(hash);
  sourcePins[path] = { bytes: bytes.length, sha256: actual };
  return bytes;
}
function json(path: string, hash?: string): Json { return JSON.parse(source(path, hash).toString('utf8')); }
export function unchangedInputs(): void {
  for (const [path, pin] of Object.entries(sourcePins)) expect(sha(readFileSync(path)), path).toBe(pin.sha256);
}
const manifest = json('assets/manifest.json', '48b612582a918cb4e9962fed9a419e0c80d0ecec115ae344588a06d381da34a5');
export const native = json('tests/fixtures/original-final-ending.json', '7687827f2f4ea643fbfdd083fd8bcc22b18a4018d0731e886238998c7731d154');
export const vectors = json('tests/fixtures/original-final-battle.json', 'e4c49853d59bc36b674a027fec3c595e0be2e425530f7dfc317cfd16a104b8ee');
export const bundle = json('tests/fixtures/final-ending-entrypoints.json', '9d0e75a8a0e2025f9c13b6c738a768fc4946b5f898a7570f287efcf206c189f6');
source('crates/virtual-life-core/examples/export_final_ending_entrypoints.rs', '5d55141910176c6eb54c70a2c07a63e06d073abfb459b4fa41e94f81d5a57a2c');
source('tests/fixtures/browser-final-combat.json', 'cf5a7bc30e49fb1a1cba53e77eff96470ddd8c06bf262fc74ebbe577588d9da3');
export const LOSS = 'cd/data/endfight/bosswin.flc', WIN = 'cd/data/endfight/xmb09.flc';
export const BACKGROUND = 'install/endfight/xw02.flc', HOVER = 'install/endfight/xtl.flc';
const expectedResources: Record<string, string> = {
  [LOSS]: '007e1d8a4345ca849f704c8e10d781f7b22f5fb326179735c7f818a75f6986c2',
  [WIN]: '8815e8ddb0836126dff99d5a71829590db13f341000c996b88482a5ec16b1ca6',
  [BACKGROUND]: 'c68758457363ecdd8b6fce8b8622eaf883a6544fcd7ba5315b648ef5b0f38126',
  [HOVER]: 'b6131806ca448a7dd407657b932c554b199a47384effbfac4887ced244822241',
  'install/endfight/pm0x01.bmp': 'c16afef7bb64b798b6b8e1b42dc5181c2ab1d8ce977d48e4e43adda0c2eafada',
  'install/public/e2mouse.bmp': '400fcc4a082650ac5dff32bbb12a97a445d1f15db67d4ed57fcd7d66e60b0b24',
};
function asset(resource: string): Buffer {
  const hash = manifest.resources[resource].sha256;
  expect(hash, resource).toBe(expectedResources[resource]);
  const row = (manifest.objects as Json[]).find(item => item.sha256 === hash);
  expect(row).toBeDefined(); return source(row!.path, hash);
}
interface Indexed { width: number; height: number; indices: Uint8Array; palette: Uint8Array }
const decoded = new Map<string, Indexed>();
function indexed(resource: string, wanted: number): Indexed {
  const cacheKey = resource + ':' + wanted, previous = decoded.get(cacheKey);
  if (previous) return previous;
  const data = asset(resource), width = data.readUInt16LE(8), height = data.readUInt16LE(10);
  expect([data.readUInt16LE(4), data.readUInt16LE(12)]).toEqual([0xaf12, 8]);
  expect(wanted).toBeLessThan(data.readUInt16LE(6));
  const indices = new Uint8Array(width * height), palette = new Uint8Array(768); let ordinal = -1;
  for (let at = 128; at + 16 <= data.length && ordinal < wanted;) {
    const frameSize = data.readUInt32LE(at), magic = data.readUInt16LE(at + 4);
    expect(frameSize >= 16 && at + frameSize <= data.length).toBe(true);
    if (magic === 0xf1fa) {
      ordinal++; let chunk = at + 16;
      for (let n = 0; n < data.readUInt16LE(at + 6); n++) {
        const size = data.readUInt32LE(chunk), kind = data.readUInt16LE(chunk + 4), end = chunk + size;
        expect(size >= 6 && end <= at + frameSize).toBe(true); let p = chunk + 6;
        const byte = (): number => { if (p >= end) throw Error('Original FLC overread: ' + resource); return data[p++]!; };
        const signed = (): number => { const value = byte(); return value < 128 ? value : value - 256; };
        const word = (): number => byte() + byte() * 256;
        if (kind === 4 || kind === 11) {
          const packets = word(); let color = 0;
          for (let packet = 0; packet < packets; packet++) {
            color += byte(); const count = byte() || 256;
            expect(color + count).toBeLessThanOrEqual(256);
            for (let i = 0; i < count * 3; i++) {
              const value = byte(); palette[color * 3 + i] = kind === 4 ? value & 252 : (value << 2) & 255;
            }
            color += count;
          }
        } else if (kind === 15) {
          for (let y = 0; y < height; y++) {
            const packets = byte(); let x = 0;
            for (let packet = 0; packet < packets; packet++) {
              const count = signed(); assert(count !== 0 && x + Math.abs(count) <= width, 'Invalid FLC BRUN packet');
              if (count > 0) { const value = byte(); indices.fill(value, y * width + x, y * width + x + count); x += count; }
              else for (let i = 0; i < -count; i++) indices[y * width + x++] = byte();
            }
            assert.equal(x, width, 'Incomplete FLC BRUN row');
          }
        } else if (kind === 7) {
          const lines = word(); let y = 0;
          for (let line = 0; line < lines; line++) {
            let command = word();
            while ((command & 0xc000) === 0xc000) { y += 65536 - command; command = word(); }
            let last: number | null = null;
            if ((command & 0xc000) === 0x8000) { last = command & 255; command = word(); }
            assert((command & 0xc000) === 0 && y < height, 'Invalid FLC SS2 row');
            let x = 0;
            for (let packet = 0; packet < command; packet++) {
              x += byte(); const count = signed();
              assert(x + Math.abs(count) * 2 <= width, 'Invalid FLC SS2 packet');
              if (count < 0) { const a = byte(), b = byte(); for (let i = 0; i < -count; i++) { indices[y * width + x++] = a; indices[y * width + x++] = b; } }
              else for (let i = 0; i < count * 2; i++) indices[y * width + x++] = byte();
            }
            // Original 00457F7E writes at the packet cursor, which differs
            // from the published FLIC width-1 convention for xtl frame1.
            if (last !== null) { assert(x < width, 'Invalid FLC SS2 final pixel'); indices[y * width + x] = last; }
            y++;
          }
        } else if (kind === 12) {
          let y = word(); const lines = word();
          for (let line = 0; line < lines; line++, y++) {
            assert(y < height, 'Invalid FLC LC row'); const packets = byte(); let x = 0;
            for (let packet = 0; packet < packets; packet++) {
              x += byte(); const count = signed();
              assert(x + Math.abs(count) <= width, 'Invalid FLC LC packet');
              if (count < 0) { const value = byte(); indices.fill(value, y * width + x, y * width + x - count); x -= count; }
              else for (let i = 0; i < count; i++) indices[y * width + x++] = byte();
            }
          }
        } else if (kind === 13) indices.fill(0);
        else if (kind === 16) { expect(end - p).toBe(width * height); indices.set(data.subarray(p, end)); p = end; }
        else expect(kind).toBe(18);
        expect(p).toBeLessThanOrEqual(end); chunk = end;
      }
      const result = { width, height, indices: indices.slice(), palette: palette.slice() };
      decoded.set(resource + ':' + ordinal, result);
    } else expect(magic).toBe(0xf100);
    at += frameSize;
  }
  expect(ordinal, resource + ' source ordinal').toBe(wanted); return decoded.get(cacheKey)!;
}
const bmp = asset('install/endfight/pm0x01.bmp'), paletteOffset = 14 + bmp.readUInt32LE(14);
expect([bmp.toString('ascii', 0, 2), bmp.readUInt16LE(28)]).toEqual(['BM', 8]);
const backgroundPalette = indexed(BACKGROUND, 0).palette;
export const displayPalette = new Uint8Array(1024);
for (let index = 0; index < 256; index++) {
  displayPalette.set(index === 0 ? [bmp[paletteOffset + 2]!, bmp[paletteOffset + 1]!, bmp[paletteOffset]!] :
    backgroundPalette.subarray(index * 3, index * 3 + 3), index * 4); displayPalette[index * 4 + 3] = 255;
}
expect(sha(displayPalette)).toBe('a6e09b44dc2087a84c88167fc98aedd9eed5f834529b4a76d97ebeca6062a403');
expect([...displayPalette.subarray(0, 4)]).toEqual([0, 0, 0, 255]);
asset('install/public/e2mouse.bmp');
export const paletteEvidence = {
  source: ['install/endfight/pm0x01.bmp', BACKGROUND], rgbaSha256: sha(displayPalette),
  steps: '00444572 restores256 saved BMP entries;0044458B installs background indices1..255;00457100 changes1..255 only',
  limits: 'Source FLC destination indices are proven. Hover text uses original separate label/value anchors with the approved WQY12 font and the pinned modern GDI color-index observation; it does not assert historical Songti glyphs. BMP GDI constructor maps are not inferred.',
};
export function redPalette(round: number): Uint8Array {
  expect(Number.isInteger(round) && round >= 0 && round <= 83).toBe(true);
  const colors = displayPalette.slice();
  for (let step = 0; step < round; step++) for (let index = 1; index < 256; index++) for (let channel = 0; channel < 3; channel++) {
    const at = index * 4 + channel, target = channel === 0 ? 255 : 0, value = colors[at]!;
    colors[at] = value > target + 5 ? value - 3 : value < target - 5 ? value + 3 : target;
  }
  return colors;
}
export const countMask = (mask: Uint8Array): number => mask.reduce((sum, value) => sum + value, 0);
export function rectangle(x: number, y: number, width: number, height: number): Uint8Array {
  const mask = new Uint8Array(640 * 480);
  for (let row = y; row < y + height; row++) for (let col = x; col < x + width; col++) mask[row * 640 + col] = 1;
  return mask;
}
export interface Witness { pixels: Pixels; mask: Uint8Array; resource: string; frame: number; round: number; count: number; maskSha256: string }
function witness(resource: string, frame: number, round: number, mask: Uint8Array, darken = false): Witness {
  const image = indexed(resource, frame), colors = redPalette(round), rgba = new Uint8Array(640 * 480 * 4);
  expect([image.width, image.height]).toEqual([640, 480]);
  for (let i = 0; i < mask.length; i++) if (mask[i]) {
    const index = image.indices[i]!;
    const pixel = colors.subarray(index * 4, index * 4 + 4);
    rgba.set(darken && index !== 0
      ? pixel.map((value, channel) => channel === 3 ? value : value >= 252 ? value - 249 : 0)
      : pixel, i * 4);
  }
  const count = countMask(mask); expect(count).toBeGreaterThan(0);
  return { pixels: { width: 640, height: 480, rgba }, mask, resource, frame, round, count, maskSha256: sha(mask) };
}
const lossBefore = indexed(LOSS, 23), lossAfter = indexed(LOSS, 24), winBefore = indexed(WIN, 61), winAfter = indexed(WIN, 62);
expect(sha(lossBefore.indices)).toBe('b62977454b5447d63327b41e4e277d3b602895068586e2f5598a7018172f624c');
expect(sha(lossAfter.indices)).toBe('e02214e700405bfe73569c332f24ec91907dbc144e0157a2840a6ac7850ba127');
expect(sha(winBefore.indices)).toBe('6d192ac05ac291bbb57deb6ba074a791659f76d01c78de1d3b090ce44017d6ca');
expect(winAfter.indices).toEqual(winBefore.indices);
const lossMask = new Uint8Array(640 * 480);
for (let i = 0; i < lossMask.length; i++) {
  const x = i % 640, y = Math.floor(i / 640);
  // Both source images cover these pixels after all health/cards/text. The
  // predetermined pointer/hover box is excluded before seeing screenshots.
  if (lossBefore.indices[i] !== 1 && lossAfter.indices[i] !== 1 && !(x >= 40 && x < 96 && y >= 390 && y < 455)) lossMask[i] = 1;
}
expect(countMask(lossMask)).toBe(175394); expect(sha(lossMask)).toBe('4cba14694e63898123a74dda3790206250d683a75e3c82f9963058c42c031817');
export function lossWitness(frame: 23 | 24, round = 0): Witness { return witness(LOSS, frame, round, lossMask); }
const bgBefore = indexed(BACKGROUND, 0), bgAfter = indexed(BACKGROUND, 1), winMask = new Uint8Array(640 * 480);
for (let y = 40; y < 280; y++) for (let x = 0; x < 640; x++) {
  const i = y * 640 + x, a = bgBefore.indices[i]!, b = bgAfter.indices[i]!;
  if (winAfter.indices[i] === 1 && [0, 1, 2].some(channel => displayPalette[a * 4 + channel] !== displayPalette[b * 4 + channel])) winMask[i] = 1;
}
expect(countMask(winMask)).toBe(36173); expect(sha(winMask)).toBe('b1106925b5f62a21f6b0f2016c1634fa99da44c580269c701911b37ee5a5b513');
export function winBackground(frame: 0 | 1): Witness { return witness(BACKGROUND, frame, 0, winMask); }
export function darkenedTerminal(mode: 'loss' | 'win'): Witness {
  return mode === 'loss' ? witness(LOSS, 24, 83, lossMask, true) : witness(BACKGROUND, 1, 0, winMask, true);
}
export function hoverWitness(mode: 'loss' | 'win'): Witness {
  const hover = indexed(HOVER, 1), actor = mode === 'loss' ? lossBefore : winBefore;
  expect([hover.width, hover.height]).toEqual([59, 70]);
  expect(sha(hover.indices)).toBe('ec3f418a3924caaa5a30c43d7dd9c60b922123482cc34c053cc6c5e1cbed613c');
  const mask = new Uint8Array(640 * 480), rgba = new Uint8Array(640 * 480 * 4);
  for (let y = 0; y < 70; y++) for (let x = 0; x < 59; x++) {
    const tx = x + 29, ty = y + 392, index = hover.indices[y * 59 + x]!;
    if (index === 1 || actor.indices[ty * 640 + tx] !== 1 || tx >= 40 && tx < 64 && ty >= 410 && ty < 434) continue;
    mask[ty * 640 + tx] = 1; rgba.set(displayPalette.subarray(index * 4, index * 4 + 4), (ty * 640 + tx) * 4);
  }
  const count = countMask(mask), maskSha256 = sha(mask);
  expect(count).toBe(mode === 'loss' ? 82 : 174);
  expect(maskSha256).toBe(mode === 'loss' ? '273e36a809eae0beafe0753ec0e763e7c404f0f95927a405e4e9ca40e4b3e158' :
    'ff5f9df8993a0f1219fb72561eab3df326cdc1f1df62982509751dcdfb678f75');

  // 0044367A draws hover before the four red text calls. The labels at
  // 004436D8/0044372E use x+10, while the values at00443707/00443756
  // independently use x+60. Preserve every original witness pixel and
  // composite the approved WQY12 adaptation; never derive glyphs or masks
  // from the actual scene, its sprites, or captured screenshots.
  for (const [address, bytes] of [
    ['00443697', '6a0c'], ['004436C8', '83c23c'], ['004436D3', '83c00a'],
    ['004436E7', '83c03c'], ['004436ED', '83c13c'], ['0044371E', '83c048'],
    ['00443726', '83c10a'], ['0044373C', '83c148'], ['0044374E', '83c23c'],
  ]) expect(native.stationaryHandHoverAndClick.find((row: Json) => row.address === address)?.bytes).toBe(bytes);
  const glyphs = json('assets/catalog/glyphs.json', '17b1d03c7cf0d9a768a4dce5542d2c9287325a58f7219104f3cffc4fbe672335');
  expect([glyphs.formatVersion, glyphs.pixelFormat, glyphs.resource]).toEqual([2, 'mono1', 'derived/font/wqy-bitmaps.bin']);
  const fontHash = '5e6618436a56285e96362f78246039aaa9290dde05cdf114490aeff202fcff16';
  expect(glyphs.sha256).toBe(fontHash); expect(manifest.resources[glyphs.resource].sha256).toBe(fontHash);
  const fontObject = (manifest.objects as Json[]).find(item => item.sha256 === fontHash); expect(fontObject).toBeDefined();
  const fontBytes = source(fontObject!.path, fontHash), characters = [...glyphs.characters as string];
  const strike = (glyphs.strikes as Json[]).find(item => item.height === 12); expect(strike).toBeDefined();
  expect([strike!.offset, strike!.rowBytes, strike!.bytesPerGlyph]).toEqual([0, 2, 24]);
  expect(fontBytes.length).toBe(glyphs.bytes);
  const gdi = json('tests/fixtures/final-battle-gdi-color-map.json', '93e69c95c28a5c60b950b5db24b2113880e34243b97ad8f7393f70be418dfd81');
  expect(gdi.paletteRgbaSha256).toBe(sha(displayPalette));
  expect(gdi.mappings.red).toMatchObject({ index: 81, rgba: [232, 12, 12, 255] });
  const red = displayPalette.subarray(gdi.mappings.red.index * 4, gdi.mappings.red.index * 4 + 4);
  const entry = bundle.cases[mode], card = vectors.sequences[entry.nativeSequence].frames[entry.penultimate.nativeFrameIndex].after.cards[0];
  expect([card.x, card.attack, card.defense]).toEqual(mode === 'loss' ? [29, 41, 203] : [29, 145, 98]);
  function drawText(value: string, x: number, y: number): void {
    for (const ch of value) {
      const ordinal = characters.indexOf(ch); expect(ordinal).toBeGreaterThanOrEqual(0);
      const width = (glyphs.halfWidthCharacters as string).includes(ch) ? 6 :
        (glyphs.narrowCharacters as string).includes(ch) ? 5 : 12;
      const start = strike!.offset + ordinal * strike!.bytesPerGlyph;
      for (let gy = 0; gy < 12; gy++) for (let gx = 0; gx < width; gx++) {
        if (!(fontBytes[start + gy * strike!.rowBytes + Math.floor(gx / 8)]! & (0x80 >> (gx % 8)))) continue;
        const at = (y + gy) * 640 + x + gx;
        if (mask[at]) rgba.set(red, at * 4);
      }
      x += width;
    }
  }
  drawText('攻击力', card.x + 10, 392 + 60);
  drawText(String(card.attack), card.x + 60, 392 + 60);
  drawText('防御力', card.x + 10, 392 + 72);
  drawText(String(card.defense), card.x + 60, 392 + 72);
  return { pixels: { width: 640, height: 480, rgba }, mask, resource: HOVER, frame: 1, round: 0, count, maskSha256 };
}
export function difference(actual: Pixels, expected: Pixels, mask: Uint8Array): Json {
  expect([actual.width, actual.height, expected.width, expected.height]).toEqual([640, 480, 640, 480]);
  let checked = 0, mismatched = 0; const examples: Json[] = [];
  for (let i = 0; i < mask.length; i++) if (mask[i]) {
    checked++; const at = i * 4;
    if ([0, 1, 2].some(channel => actual.rgba[at + channel] !== expected.rgba[at + channel])) {
      mismatched++; if (examples.length < 8) examples.push({ x: i % 640, y: Math.floor(i / 640), actual: [...actual.rgba.slice(at, at + 3)], expected: [...expected.rgba.slice(at, at + 3)] });
    }
  }
  expect(checked).toBeGreaterThan(0);
  return { checked, mismatched, maskSha256: sha(mask), actualRgbaSha256: sha(actual.rgba), expectedRgbaSha256: sha(expected.rgba), examples };
}
