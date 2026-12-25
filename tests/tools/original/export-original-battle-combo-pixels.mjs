// Independent original combo-card pixel oracle. --check re-observes actual
// Windows GDI through the companion helper before recomputing FLC/BMP masks.
// No product renderer, game logic, or runtime palette catalog is imported.
import { readFileSync, writeFileSync } from 'node:fs';
import { createHash } from 'node:crypto';
import { execFileSync } from 'node:child_process';
import assert from 'node:assert/strict';

const check = process.argv.includes('--check');
const pythonOption = process.argv.indexOf('--python');
const python = pythonOption < 0 ? (process.platform === 'win32' ? 'python' : 'python3') : process.argv[pythonOption + 1];
assert.ok(python, '--python requires an executable path');
const gdiTool = 'tests/tools/original/export-original-battle-combo-gdi.py';
const gdiPath = 'tests/fixtures/original-battle-combo-gdi.json';
execFileSync(python, [gdiTool, ...(check ? ['--check'] : [])], { encoding: 'utf8', maxBuffer: 1024 * 1024 });
const gdiBytes = readFileSync(gdiPath), gdi = JSON.parse(gdiBytes);
assert.equal(gdi.context, '6:1:27:0');
assert.equal(gdi.sourceSha256, 'e725c9c7dd9de766cd1bf66dba18260858e447980c65efbd292a9cd3687ef4c0');
const manifest = JSON.parse(readFileSync('framework/data/manifest.json', 'utf8'));
const objects = new Map(manifest.objects.map(value => [value.sha256, value]));
const hash = value => createHash('sha256').update(value).digest('hex');
function raw(resource) {
  const wanted = manifest.resources[resource].sha256;
  const bytes = readFileSync('graphics-2d/'+objects.get(wanted).path);
  assert.equal(hash(bytes), wanted, resource);
  return bytes;
}
function bmp(resource) {
  const bytes = raw(resource), width = bytes.readInt32LE(18), signedHeight = bytes.readInt32LE(22), height = Math.abs(signedHeight);
  assert.equal(bytes.toString('ascii', 0, 2), 'BM'); assert.equal(bytes.readUInt16LE(28), 8); assert.equal(bytes.readUInt32LE(30), 0);
  const start = bytes.readUInt32LE(10), stride = (width + 3) & ~3, indices = new Uint8Array(width * height);
  const paletteAt = 14 + bytes.readUInt32LE(14);
  const palette = Array.from({ length: 256 }, (_, index) => [bytes[paletteAt + index * 4 + 2], bytes[paletteAt + index * 4 + 1], bytes[paletteAt + index * 4], 255]);
  for (let y = 0; y < height; y++) {
    const row = start + (signedHeight > 0 ? height - 1 - y : y) * stride;
    indices.set(bytes.subarray(row, row + width), y * width);
  }
  return { resource, sourceSha256: hash(bytes), width, height, indices, palette };
}

const resource = 'install/pm0e/2t.flc', bytes = raw(resource);
assert.equal(hash(bytes), 'eca6824531eb71f3e9cc4148851b5d75a0e3c2c9b1c7a24c9d2557949491508e');
assert.equal(bytes.readUInt16LE(4), 0xaf12);
const width = bytes.readUInt16LE(8), height = bytes.readUInt16LE(10), frameCount = bytes.readUInt16LE(6);
assert.deepEqual([width, height, frameCount], [208, 135, 13]);
const indices = new Uint8Array(width * height), frames = [];
for (let offset = 128; offset + 16 <= bytes.length && frames.length < frameCount;) {
  const size = bytes.readUInt32LE(offset), magic = bytes.readUInt16LE(offset + 4), end = offset + size;
  assert.ok(size >= 16 && end <= bytes.length);
  if (magic === 0xf100) { offset = end; continue; } // Autodesk file prefix.
  assert.equal(magic, 0xf1fa);
  let chunkAt = offset + 16;
  const types = [];
  for (let chunk = 0; chunk < bytes.readUInt16LE(offset + 6); chunk++) {
    const length = bytes.readUInt32LE(chunkAt), type = bytes.readUInt16LE(chunkAt + 4), chunkEnd = chunkAt + length;
    assert.ok(length >= 6 && chunkEnd <= end);
    let cursor = chunkAt + 6;
    const u8 = () => { assert.ok(cursor < chunkEnd); return bytes[cursor++]; };
    const i8 = () => { const value = u8(); return value > 127 ? value - 256 : value; };
    const u16 = () => u8() | u8() << 8;
    if (type === 15) { // BYTE_RUN: each line carries complete pixel data.
      for (let y = 0; y < height; y++) {
        u8(); // Legacy packet count is not authoritative; fill the exact width.
        for (let x = 0; x < width;) {
          const count = i8(); assert.notEqual(count, 0); assert.ok(x + Math.abs(count) <= width);
          if (count > 0) { const value = u8(); indices.fill(value, y * width + x, y * width + x + count); }
          else for (let i = 0; i < -count; i++) indices[y * width + x + i] = u8();
          x += Math.abs(count);
        }
      }
    } else if (type === 7) { // DELTA_FLC / SS2: line operations and word packets.
      let lines = u16(), y = 0;
      while (lines > 0) {
        const operation = u16(), high = operation & 0xc000;
        if (high === 0xc000) { y += 65536 - operation; assert.ok(y < height); continue; }
        if (high === 0x8000) { assert.ok(y < height); indices[y * width + width - 1] = operation & 255; continue; }
        assert.equal(high, 0); assert.ok(y < height);
        let x = 0;
        for (let packet = 0; packet < operation; packet++) {
          x += u8(); const count = i8(), pixelCount = Math.abs(count) * 2;
          assert.ok(x + pixelCount <= width);
          if (count < 0) {
            const first = u8(), second = u8();
            for (let pixel = 0; pixel < pixelCount; pixel += 2) { indices[y * width + x + pixel] = first; indices[y * width + x + pixel + 1] = second; }
          } else for (let pixel = 0; pixel < pixelCount; pixel++) indices[y * width + x + pixel] = u8();
          x += pixelCount;
        }
        y++; lines--;
      }
    } else assert.ok(type === 4 || type === 18, `Unexpected chunk ${type}`); // Palette/postage stamp do not alter the index plane.
    if (type === 7 || type === 15) assert.ok(chunkEnd - cursor <= 1, `Unused image bytes: frame ${frames.length} type ${type}`);
    types.push(type); chunkAt = chunkEnd;
  }
  assert.equal(chunkAt, end);
  frames.push({ index: frames.length, types, pixels: indices.slice(), indicesSha256: hash(indices) });
  offset = end;
}
assert.equal(frames.length, 13);

const background = bmp('install/pm0e/pm0e01f.bmp');
const card = bmp('install/pm0e/kbb01.bmp');
const cardObservation = gdi.images[card.resource];
assert.equal(cardObservation.sourceSha256, card.sourceSha256);
assert.deepEqual([cardObservation.width, cardObservation.height], [card.width, card.height]);
const observedMap = new Map(cardObservation.indexMap);
assert.equal(gdi.palette.rgba.length, 1024);
assert.equal(hash(Uint8Array.from(gdi.palette.rgba)), gdi.palette.sha256);
const mapped = Uint8Array.from(card.indices, index => {
  assert.ok(observedMap.has(index), `Missing actual GDI observation for index ${index}`);
  return observedMap.get(index);
});
assert.equal(hash(mapped), cardObservation.mappedIndicesSha256);
const mappedRgba = Uint8Array.from([...mapped].flatMap(index => [
  ...gdi.palette.rgba.slice(index * 4, index * 4 + 3), index === cardObservation.destinationColorKey ? 0 : 255,
]));
assert.equal(hash(mappedRgba), cardObservation.rgbaSha256);
const x = 367, y = 187, flcX = 233, flcY = 154;
const samples = [0, 12].map(frame => {
  const image = frames[frame], key = image.pixels[0], points = [], backgroundColors = new Set();
  const visibleMask = new Uint8Array(Math.ceil(card.width * card.height / 8));
  let opaqueCardPixels = 0, coveredCardPixels = 0, differentFromBackground = 0;
  for (let row = 0; row < card.height; row++) for (let column = 0; column < card.width; column++) {
    const cardAt = row * card.width + column, cardIndex = card.indices[cardAt], destination = observedMap.get(cardIndex);
    if (destination === 1) continue;
    opaqueCardPixels++;
    const comboIndex = image.pixels[(y + row - flcY) * width + x + column - flcX];
    if (comboIndex !== key) { coveredCardPixels++; continue; }
    const bgIndex = background.indices[(y + row) * background.width + x + column];
    const rgba = gdi.palette.rgba.slice(destination * 4, destination * 4 + 4), bgRgba = background.palette[bgIndex];
    // Every used card color is outside later effect palette replacement.
    assert.ok(destination < 62 || destination > 101);
    if (rgba.some((value, channel) => value !== bgRgba[channel])) differentFromBackground++;
    backgroundColors.add(bgIndex);
    visibleMask[cardAt >> 3] |= 1 << (cardAt & 7);
    points.push({ x: x + column, y: y + row, cardIndex, destinationIndex: destination, comboIndex, backgroundIndex: bgIndex, expected: rgba });
  }
  assert.equal(key, 1);
  assert.equal(points.length, frame === 0 ? 3363 : 3273);
  assert.equal(differentFromBackground, points.length);
  return { frame, frameIndicesSha256: image.indicesSha256, transparencyKey: key, opaqueCardPixels, coveredCardPixels,
    visibleCardPixels: points.length, differentFromBackground, backgroundIndices: [...backgroundColors].sort((a, b) => a - b),
    first: points[0], last: points.at(-1), pointsSha256: hash(Buffer.from(JSON.stringify(points))),
    visibleMaskHex: Buffer.from(visibleMask).toString('hex'), visibleMaskSha256: hash(visibleMask),
    expectedRgbaSha256: hash(Uint8Array.from(points.flatMap(point => point.expected))) };
});
const result = { sourceSha256: gdi.sourceSha256,
  method: 'Independently decode original FLC BRUN+SS2 indices and BMP rows; select GDI-converted opaque card pixels where the original combo frame is transparent. No product decoder or screenshot supplies expected pixels.',
  gdi: { fixture: gdiPath, fixtureSha256: hash(gdiBytes), observer: gdiTool, observerSha256: hash(readFileSync(gdiTool)), context: gdi.context },
  palette: gdi.palette, images: gdi.images,
  combo: { resource, sourceSha256: hash(bytes), width, height, frameCount, x: flcX, y: flcY,
    decodedFrames: frames.map(({ index, types, indicesSha256 }) => ({ index, types, indicesSha256 })) },
  background: { resource: background.resource, sourceSha256: background.sourceSha256 },
  card: { resource: card.resource, sourceSha256: card.sourceSha256, width: card.width, height: card.height, x, y, kind: 1, originalHandSlot: 2 },
  boundsEvidence: 'Entire card x367..419 is right of enemy x84..283 and left of player x428..627; y187..250 excludes panels. Combo FLC blits after the cards.',
  samples };
const outputPath = 'tests/fixtures/original-battle-combo-pixels.json', output = JSON.stringify(result) + '\n';
if (check) assert.equal(readFileSync(outputPath, 'utf8'), output, 'Original combo GDI/FLC/BMP observations changed');
else writeFileSync(outputPath, output);
console.log(JSON.stringify({ verified: check, actualGdiReobserved: true, outputPath, bytes: Buffer.byteLength(output),
  sourceFrames: frames.length, visibleCardPixels: samples.map(sample => sample.visibleCardPixels) }));
