// Independent source check for the 640x480 review viewport. Two matching
// screenshots could still be a match for the wrong original illustration.
import { createHash } from 'node:crypto';
import { readFile, writeFile } from 'node:fs/promises';
import sharp from 'sharp';

function reference(bmp, media, portrait, width, height) {
  const { width: w, height: h, topDown, pixelOffset, compression, bitsPerPixel } = media;
  if (compression !== 0 || bitsPerPixel !== 8 || bmp.readUInt32LE(14) !== 40)
    throw Error('Expected an uncompressed indexed Windows bitmap');
  const stride = (w + 3) & ~3;
  const read = (x, y, c) => {
    const row = Math.max(0, Math.min(h - 1, topDown ? y : h - 1 - y));
    const column = Math.max(0, Math.min(w - 1, x));
    const index = bmp[pixelOffset + row * stride + column];
    return bmp[54 + index * 4 + 2 - c];
  };
  // At 2x internal scale present.wgsl selects the lower-right subsample.
  // Average the four bilinear portrait taps as a separable 3x3 kernel.
  const weights = [3, 2, 3];
  function print(x, y, c) {
    let sum = 0;
    for (let i = 0; i < 3; i++) for (let j = 0; j < 3; j++)
      sum += read(296 + x * 2 + i, y * 2 + j, c) * weights[i] * weights[j];
    return sum / 64;
  }
  function sample(x, y, c) {
    const u = (x + 0.75) * w / width - 0.5, v = (y + 0.75) * h / height - 0.5;
    const a = Math.floor(u), b = Math.floor(v);
    const row = j => read(a, j, c) * (1 - (u - a)) + read(a + 1, j, c) * (u - a);
    return row(b) * (1 - (v - b)) + row(b + 1) * (v - b);
  }
  const pixels = Buffer.alloc(width * height * 3);
  for (let y = 0; y < height; y++) for (let x = 0; x < width; x++) {
    const rgb = [0, 1, 2].map(c => portrait ? print(x, y, c) : sample(x, y, c));
    const lum = rgb[0] * 0.28 + rgb[1] * 0.48 + rgb[2] * 0.24;
    for (let c = 0; c < 3; c++) {
      const value = portrait ? Math.pow((rgb[c] * 0.58 + lum * 0.42) / 255, 0.66) * 1.34 * 255 : rgb[c];
      pixels[(y * width + x) * 3 + c] = Math.min(255, Math.round(value));
    }
  }
  return pixels;
}

export async function checkIllustrations(dir, output, records, manifest) {
  const references = new Map(), results = [];
  for (const { file, resource, scene } of records) {
    const portrait = scene.startsWith('summary/');
    const card = resource.startsWith('install/mission/');
    if (!portrait && !card && scene !== 'event/bg254.bmp') continue;
    const [left, top, width, height] = portrait ? [418, 14, 172, 240] :
      card ? [188, 37, 264, 255] : [170, 85, 300, 161];
    const hash = manifest.resources[resource].sha256;
    if (!references.has(hash)) {
      const object = manifest.objects.find(o => o.sha256 === hash);
      const bmp = await readFile(dir + '/' + object.path);
      if (createHash('sha256').update(bmp).digest('hex') !== hash) throw Error('Bad source ' + resource);
      references.set(hash, reference(bmp, object.media, portrait, width, height));
    }
    const expected = references.get(hash);
    const pixels = await sharp(output + '/' + file).extract({ left, top, width, height }).removeAlpha().raw().toBuffer();
    let maximum = 0, sum = 0;
    for (let i = 0; i < pixels.length; i++) {
      const delta = Math.abs(expected[i] - pixels[i]);
      maximum = Math.max(maximum, delta);
      sum += delta;
    }
    results.push({ file, resource, original: hash, maximum, meanAbsError: sum / pixels.length });
  }
  await writeFile(output + '/source-comparison.json', JSON.stringify(results, null, 2));
  // Allow 8-bit rounding and differences in GPU floating-point evaluation.
  const mismatch = results.find(r => r.maximum > 2);
  if (mismatch) throw Error('Unexpected illustration pixels ' + JSON.stringify(mismatch));
  if (results.length !== 2 * (57 + 1 + 52)) throw Error('Incomplete illustration review');
  console.log(results.length, 'illustrations checked against original BMPs');
}
