// Independent source/retained-native oracles. Never import the app renderer,
// native-events steps, ignored output evidence, or browser SceneSprites here.
import { expect } from '@playwright/test';
import { createHash } from 'node:crypto';
import { readFileSync } from '../support/resources';
import { bmp, type Pixels } from './images';

export type Json = Record<string, any>;
export const sha = (bytes: string | Uint8Array): string => createHash('sha256').update(bytes).digest('hex');
export const sourcePins: Record<string, { bytes: number; sha256: string }> = {};
function bytes(name: string): Buffer {
  const value = readFileSync(name); sourcePins[name] = { bytes: value.length, sha256: sha(value) }; return value;
}
function json(name: string, hash?: string): Json {
  const value = bytes(name); if (hash) expect(sha(value), name).toBe(hash); return JSON.parse(value.toString('utf8'));
}
export function unchangedInputs(): void {
  for (const [name, pin] of Object.entries(sourcePins)) expect(sha(readFileSync(name)), name).toBe(pin.sha256);
}
const manifest = json('assets/manifest.json', 'b33c39ac1d58cc66f1b0a3d8d15167c3844d5ce8af03a41ca7f031d8129e441a');
const maps = json('assets/catalog/maps.json').maps as Json[];
const rules = json('assets/catalog/rules.json');
const mapGdi = json('tests/fixtures/original-map-gdi.json');
export const publicBundle = json('tests/fixtures/browser-payday-public.json', '2828333a7a2c63d77dcd849560c679b8ed82a0c3058f638da5073773edcad11e');
export const controlledBundle = json('tests/fixtures/payroll-visual-entrypoints.json', 'a64220ec2bf8418df3b9f8f1e13cedf202b6dbae55be300122b447d2ac85ea06');
const native = json('tests/fixtures/original-payroll-audio.json', '055fc9047441f786993550630bb4615fd8ddad9ac61ab0a44ce71ed9a023ace8');
const names = ['salary-stable-career0-rank1', 'promotion-career0-rank1-to2', 'demotion-career0-rank2-to1'];
export function original(mode: number): Json {
  const value = (native.cases as Json[]).find(row => row.case.name === names[mode]); expect(value).toBeDefined(); return value!;
}
export function originalFrames(mode: number): Json[] {
  const value = original(mode), phase = (value.phases as Json[]).find(row => row.kind === 'payroll' && row.mode === mode)!;
  return value.frames.slice(phase.firstFrame, phase.nextFrame);
}
export const COUNTER = 'install/ani/pm0ka03.flc';
export const PANELS = ['install/bmp/pm0ka01.bmp', 'install/bmp/pm0kb01.bmp', 'install/bmp/pm0kc01.bmp'];
export const ANIMATIONS = ['install/ani/pm0ka02.flc', 'install/ani/pm0kb02.flc', 'install/ani/pm0kc03.flc'];
function resolve(id: string): string {
  id = id.toLowerCase().replaceAll('\\', '/');
  return [id, 'install/' + id, 'cd/data/' + id, 'cd/' + id].find(key => manifest.resources[key]) ?? id;
}
function object(id: string): Json {
  id = resolve(id); const hash = manifest.resources[id]?.sha256;
  const row = (manifest.objects as Json[]).find(value => value.sha256 === hash);
  if (!row) throw Error('Unknown original resource ' + id); return { id, ...row };
}
interface Indexed extends Pixels { indices: Uint8Array }
export function indexed(id: string, frame = 0): Indexed {
  const row = object(id), data = bytes(row.path); expect(sha(data), id).toBe(row.sha256);
  if (data.toString('ascii', 0, 2) === 'BM') {
    const image = bmp(data), indices = new Uint8Array(image.width * image.height);
    const start = data.readUInt32LE(10), stride = Math.ceil(image.width / 4) * 4, signed = data.readInt32LE(22);
    for (let y = 0; y < image.height; y++) indices.set(data.subarray(start + (signed > 0 ? image.height - 1 - y : y) * stride,
      start + (signed > 0 ? image.height - 1 - y : y) * stride + image.width), y * image.width);
    return { ...image, indices };
  }
  const width = data.readUInt16LE(8), height = data.readUInt16LE(10), indices = new Uint8Array(width * height);
  const palette = new Uint8Array(768); let current = -1;
  for (let at = 128; at < data.length && current < frame;) {
    const size = data.readUInt32LE(at); if (size < 16 || at + size > data.length) throw Error('Invalid FLIC frame');
    if (data.readUInt16LE(at + 4) === 0xf1fa) {
      current++;
      for (let chunk = at + 16; chunk < at + size;) {
        const length = data.readUInt32LE(chunk), kind = data.readUInt16LE(chunk + 4), end = chunk + length;
        if (length < 6 || end > at + size) throw Error('Invalid FLIC chunk');
        let p = chunk + 6;
        const byte = (): number => data[p++]!, signed = (): number => data.readInt8(p++);
        const word = (): number => { const value = data.readUInt16LE(p); p += 2; return value; };
        if (kind === 4 || kind === 11) {
          const packets = word(); let color = 0;
          for (let packet = 0; packet < packets; packet++) {
            color += byte(); const count = byte() || 256;
            for (let i = 0; i < count * 3; i++) { const value = byte(); palette[color * 3 + i] = kind === 11 ? value * 4 : value & 252; }
            color += count;
          }
        } else if (kind === 15) {
          for (let y = 0; y < height; y++) { const packets = byte(); let to = y * width;
            for (let packet = 0; packet < packets; packet++) { const count = signed();
              if (count >= 0) { const value = byte(); indices.fill(value, to, to + count); to += count; }
              else for (let i = 0; i < -count; i++) indices[to++] = byte();
            }
          }
        } else if (kind === 7) {
          let lines = word(), y = 0;
          while (lines--) { let command = word(); while ((command & 0xc000) === 0xc000) { y += 65536 - command; command = word(); }
            const last = (command & 0x8000) ? command & 255 : null, packets = last === null ? command : word(); let to = y * width;
            for (let packet = 0; packet < packets; packet++) { to += byte(); const count = signed();
              if (count < 0) { const a = byte(), b = byte(); for (let i = 0; i < -count; i++) { indices[to++] = a; indices[to++] = b; } }
              else for (let i = 0; i < count * 2; i++) indices[to++] = byte();
            }
            if (last !== null) indices[y * width + width - 1] = last; y++;
          }
        } else if (kind === 12) {
          let y = word(); const lines = word();
          for (let line = 0; line < lines; line++, y++) { const packets = byte(); let to = y * width;
            for (let packet = 0; packet < packets; packet++) { to += byte(); const count = signed();
              if (count < 0) { const value = byte(); indices.fill(value, to, to - count); to -= count; }
              else for (let i = 0; i < count; i++) indices[to++] = byte();
            }
          }
        } else if (kind === 13) indices.fill(0);
        else if (kind === 16) {
          const stride = end - p === width * height ? width : Math.ceil(width / 4) * 4;
          for (let y = 0; y < height; y++) indices.set(data.subarray(p + y * stride, p + y * stride + width), y * width);
        } else if (kind !== 18) throw Error(`Unexpected source FLIC chunk ${kind}: ${id}`);
        if (p > end) throw Error('FLIC overread ' + id); chunk = end;
      }
    }
    at += size;
  }
  expect(current, id + ' source frame').toBe(frame);
  const rgba = new Uint8Array(width * height * 4);
  for (let i = 0; i < indices.length; i++) { rgba.set(palette.subarray(indices[i]! * 3, indices[i]! * 3 + 3), i * 4); rgba[i * 4 + 3] = 255; }
  return { width, height, rgba, indices };
}
export function layerMask(layer: Json, opaque = true): Uint8Array {
  const source = indexed(layer.resource, layer.frame ?? 0), mask = new Uint8Array(640 * 480);
  if (String(layer.resource).endsWith('.flc')) expect(source.indices[0], 'native numeric key1 equals product FirstPixel for this exact frame').toBe(1);
  for (let y = 0; y < source.height; y++) for (let x = 0; x < source.width; x++) {
    const tx = layer.x + x, ty = layer.y + y;
    if (tx >= 0 && ty >= 0 && tx < 640 && ty < 480 && (!opaque || source.indices[y * source.width + x] !== 1)) mask[ty * 640 + tx] = 1;
  }
  return mask;
}
export const countMask = (mask: Uint8Array): number => mask.reduce((sum, value) => sum + value, 0);
export function difference(actual: Pixels, expected: Pixels, mask: Uint8Array): Json {
  expect([actual.width, actual.height, expected.width, expected.height]).toEqual([640, 480, 640, 480]);
  let checked = 0, mismatched = 0; const examples: Json[] = [];
  for (let i = 0; i < mask.length; i++) if (mask[i]) {
    checked++; const at = i * 4;
    if (actual.rgba[at] !== expected.rgba[at] || actual.rgba[at + 1] !== expected.rgba[at + 1] || actual.rgba[at + 2] !== expected.rgba[at + 2]) {
      mismatched++; if (examples.length < 5) examples.push({ x: i % 640, y: Math.floor(i / 640), actual: [...actual.rgba.slice(at, at + 3)], expected: [...expected.rgba.slice(at, at + 3)] });
    }
  }
  expect(checked, 'predeclared pixel witness is nonempty').toBeGreaterThan(0);
  return { checked, mismatched, maskSha256: sha(mask), actualRgbaSha256: sha(actual.rgba), expectedRgbaSha256: sha(expected.rgba), examples };
}
export function shifted(capture: Pixels, offset: number): Pixels {
  const rgba = new Uint8Array(640 * 480 * 4);
  for (let y = 0; y < 480; y++) for (let x = 0; x < 640; x++) {
    const to = (y * 640 + x) * 4, fromY = y - offset; rgba[to + 3] = 255;
    if (fromY >= 0 && fromY < 480) rgba.set(capture.rgba.subarray((fromY * 640 + x) * 4, (fromY * 640 + x) * 4 + 4), to);
  }
  return { width: 640, height: 480, rgba };
}

// Fixed original-data terrain witness for the public mode0 context. Source BMP
// indices use the original measured terrain GDI index maps and ready palette.
// Panel alternative colors below only establish current-index distinction;
// payroll BMP GDI mapping is unknown and is not claimed as an original RGB oracle.
export function terrainWitness(): { mask: Uint8Array; pixels: Pixels; context: Json; camera: number[]; exclusions: Json[] } {
  const capture = JSON.parse(publicBundle.originals[1].capture.utf8), response = JSON.parse(capture.responseJson);
  const context = (response.events as Json[]).find(row => row.type === 'payday')!.afterContext;
  const map = maps.find(row => row.id === context.mapId)!; expect([context.mapId, context.tileId]).toEqual(['social', 120]);
  expect(Object.keys(map.legacySections).some(key => key.startsWith('PalCycling_'))).toBe(false);
  // Payroll retains the last walking pose. The six north-east steps advance
  // 68 pixels each, while projecting the destination chip rounds alternate
  // columns down. Reconstruct the camera from the recorded public walk.
  const walk = (response.events as Json[]).find(row => row.type === 'moved')!;
  expect(walk).toMatchObject({ fromTileId: 142, tiles: [139, 136, 133, 129, 124, 120], facing: 2 });
  const origin = map.chips[walk.fromTileId], chip = map.chips[context.tileId];
  const camera = [
    map.chipOrigin.x + Math.floor(map.chipSize.width * (origin.column + 1) / 2)
      - Math.floor((origin.column + 1) / 2) + walk.tiles.length * (map.chipSize.width / 2) - 320,
    map.chipOrigin.y + Math.floor(map.chipSize.height * (origin.row + 1) / 2)
      - walk.tiles.length * (map.chipSize.height / 2) - 245,
  ];
  const character = (context.player.sex === 'female' ? 31 : 0) + context.life.stage + Math.max(0, context.life.profession);
  expect(camera).toEqual([2247, 1436]); expect(character).toBe(41);
  const exclusions: Json[] = [{ id: 'native-hud-top', rect: [0, 0, 640, 30] }, { id: 'native-hud-right', rect: [512, 0, 128, 480] },
    { id: 'native-hud-left', rect: [0, 0, 4, 480] }, { id: 'native-hud-bottom', rect: [0, 476, 640, 4] }, { id: 'chosen-dice-strip', rect: [120, 407, 408, 63] }];
  const add = (id: string, x: number, y: number): void => { const row = object(id); exclusions.push({ id: row.id, rect: [x, y, row.media.width, row.media.height], sourceSha256: row.sha256 }); };
  const directory = rules.characters.directories[character].toLowerCase(), model = directory.split('/').filter(Boolean).at(-1);
  add('cd/data/' + directory + rules.characters.animationSuffixes[context.mapFacing].toLowerCase().replace('m00', model), 220, 96);
  const mapDirectory = map.sourceResource.slice(0, map.sourceResource.lastIndexOf('/'));
  for (const [name, value] of Object.entries(map.legacySections) as [string, Json][]) if (/^(Spirit_|Floater_)/.test(name)) add(mapDirectory + '/' + value.File, value.Pos.signed[0] - camera[0]!, value.Pos.signed[1] - camera[1]!);
  const age = [1, 1, 1, 2, 2, 4, 3][context.life.stage];
  context.spirits.positions.forEach((cell: Json, i: number) => {
    const attached = context.spirits.active === i, id = resolve(`spirit/${age}${['xr', 'dl', 'sa', 'fd', 'yb'][i]}${attached ? ['3a', '3b', '3c', '3d'][context.mapFacing] : '3a'}.flc`), width = object(id).media.width;
    add(id, attached ? 270 : Math.trunc((map.chipSize.width - width) / 2) + Math.trunc(cell.column * map.chipSize.width / 2) + map.chipOrigin.x - camera[0]!,
      attached ? 90 : Math.trunc(cell.row * map.chipSize.height / 2) - 50 + map.chipOrigin.y - camera[1]!);
  });
  const contexts = [mapGdi.maps.social.initial, mapGdi.maps.social.nativeLoad[character], mapGdi.maps.social.ready[character]];
  const mappings = contexts.map(row => {
    const observation = mapGdi.observations[row.observation]; expect(observation.targetPalette).toBe(row.palette); expect(observation.indexMap).toHaveLength(256);
    return observation.indexMap.map((pair: number[], i: number) => { expect(pair[0]).toBe(i); return pair[1]; });
  });
  const palette = mapGdi.palettes[contexts[2].palette], colors = palette.rgba as number[];
  expect(sha(Uint8Array.from(colors))).toBe(palette.sha256);
  const panel = indexed(PANELS[0]!), cache = new Map<string, Indexed>(), mask = new Uint8Array(640 * 480), rgba = new Uint8Array(640 * 480 * 4);
  const inside = (x: number, y: number, rect: number[]): boolean => x >= rect[0]! && y >= rect[1]! && x < rect[0]! + rect[2]! && y < rect[1]! + rect[3]!;
  for (let y = 350; y < 413; y++) for (let x = 175; x < 464; x++) {
    if (exclusions.some(row => inside(x, y, row.rect))) continue;
    const pi = panel.indices[(y - 66) * panel.width + x - 175]!; if (pi === 1) continue;
    const wx = x + camera[0]!, wy = y + camera[1]!, tile = (map.backgroundTiles as Json[]).find(row => inside(wx, wy, [row.x, row.y, row.width, row.height]))!;
    expect(chip.backgroundCells.some((cell: Json) => cell.row === tile.row && cell.column === tile.column)).toBe(true);
    let terrain = cache.get(tile.resourceId);
    if (!terrain) { terrain = indexed(tile.resourceId); expect(object(tile.resourceId).sha256).toBe(mapGdi.tiles[tile.resourceId].sha256); cache.set(tile.resourceId, terrain); }
    const index = terrain.indices[(wy - tile.y) * terrain.width + wx - tile.x]!, mapped = mappings.map(mapping => mapping[index]);
    if (mapped.some(value => value !== mapped[0])) continue;
    const expected = colors.slice(mapped[0] * 4, mapped[0] * 4 + 4), alternative = colors.slice(pi * 4, pi * 4 + 4);
    if (expected.every((value, i) => value === alternative[i])) continue;
    mask[y * 640 + x] = 1; rgba.set(expected, (y * 640 + x) * 4);
  }
  expect(countMask(mask)).toBe(15988); expect(sha(mask)).toBe('f632c89d5d3342598f9dab870e39f4512cd1c0a7cbafa6be8c13eb7018a49574');
  expect(sha(rgba)).toBe('bf9c3dc4604cd705ae7c52bf9c3ba931b644f01e5a9ae5ff091d09273d1f469c');
  return { mask, pixels: { width: 640, height: 480, rgba }, context, camera, exclusions };
}
