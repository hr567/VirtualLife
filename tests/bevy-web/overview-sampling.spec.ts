// Terrain pixels come from original BMP indices, observed DirectDraw source
// coordinates and an independent GDI palette probe, never the app's renderer.
import { test, expect } from '@playwright/test';
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { control, diagnostic, freeze, importScenario, inspectState, loadSelected, open, ready } from './helpers';
import { png } from './images';

type Json = Record<string, any>;
interface Indexed { width: number; height: number; indices: Uint8Array }
interface Sampling { source: number[]; destination: number[]; destinationOrigin: number[]; sourceX: number[]; sourceY: number[] }
interface GdiContext { palette: number; observation: number }
interface GdiMap { dimensions: [number, number]; tiles: string[]; characters: GdiContext[] }
interface GdiEvidence {
  samplingFixtureSha256: string;
  maps: Record<string, GdiMap>;
  palettes: { rgba: number[] }[];
  observations: { targetPalette: number; indexMap: [number, number][] }[];
  tiles: Record<string, { sha256: string }>;
}

test.use({ viewport: { width: 640, height: 480 } });
const manifest = JSON.parse(readFileSync('assets/manifest.json', 'utf8')) as Json;
const maps = JSON.parse(readFileSync('assets/catalog/maps.json', 'utf8')).maps as Json[];
const samplingBytes = readFileSync('tests/fixtures/original-overview-sampling.json');
const sampling = JSON.parse(samplingBytes.toString()).cases as Sampling[];
const gdi = JSON.parse(readFileSync('tests/fixtures/original-native-overview-gdi.json', 'utf8')) as GdiEvidence;
const markerResources = ['splay01', 'shappy01', 'sfight01', 'smoney01', 'smum01', 'spig01']
  .map(name => `install/ani/${name}.flc`);

function original(resource: string): Buffer {
  const sha = manifest.resources[resource]?.sha256;
  if (!sha) throw new Error(`Missing original resource ${resource}`);
  const object = manifest.objects.find((entry: Json) => entry.sha256 === sha);
  if (!object) throw new Error(`Missing original object ${resource}`);
  return readFileSync(object.path);
}

function terrain(resource: string): Indexed {
  const bytes = original(resource);
  expect(createHash('sha256').update(bytes).digest('hex'), resource).toBe(gdi.tiles[resource]!.sha256);
  expect(bytes.toString('ascii', 0, 2)).toBe('BM');
  expect([bytes.readUInt16LE(28), bytes.readUInt32LE(30)]).toEqual([8, 0]);
  const width = bytes.readInt32LE(18), signedHeight = bytes.readInt32LE(22), height = Math.abs(signedHeight);
  expect([width, height]).toEqual([640, 480]);
  const start = bytes.readUInt32LE(10), stride = Math.ceil(width / 4) * 4;
  const indices = new Uint8Array(width * height);
  for (let y = 0; y < height; y++) {
    const from = start + (signedHeight > 0 ? height - 1 - y : y) * stride;
    indices.set(bytes.subarray(from, from + width), y * width);
  }
  return { width, height, indices };
}

// Only the frozen first marker frame is needed. Decode its original BRUN
// packets so transparent marker holes remain part of the terrain assertion.
function marker(resource: string): Indexed {
  const bytes = original(resource), width = bytes.readUInt16LE(8), height = bytes.readUInt16LE(10);
  expect([width, height]).toEqual([48, 48]);
  const indices = new Uint8Array(width * height);
  let at = 128, decoded = false;
  while (at + 16 <= bytes.length && bytes.readUInt16LE(at + 4) !== 0xf1fa) {
    const length = bytes.readUInt32LE(at);
    if (length < 16) throw new Error(`Invalid original FLC frame ${resource}`);
    at += length;
  }
  const end = at + bytes.readUInt32LE(at);
  for (let chunk = at + 16; chunk < end;) {
    const size = bytes.readUInt32LE(chunk), kind = bytes.readUInt16LE(chunk + 4);
    if (size < 6 || chunk + size > end) throw new Error(`Invalid original FLC chunk ${resource}`);
    let p = chunk + 6;
    if (kind === 15) {
      for (let y = 0; y < height; y++) {
        const packets = bytes[p++]!;
        let x = 0;
        for (let packet = 0; packet < packets; packet++) {
          const count = bytes.readInt8(p++);
          if (count >= 0) {
            const value = bytes[p++]!;
            indices.fill(value, y * width + x, y * width + x + count);
            x += count;
          } else {
            indices.set(bytes.subarray(p, p - count), y * width + x);
            p -= count; x -= count;
          }
        }
        expect(x, `${resource} BRUN row ${y}`).toBe(width);
      }
      decoded = true;
      expect(p).toBeLessThanOrEqual(chunk + size);
    } else if (![4, 11, 18].includes(kind)) {
      throw new Error(`Unexpected original marker frame-zero chunk ${kind}: ${resource}`);
    }
    chunk += size;
  }
  expect(decoded, `Independent first-frame decoder: ${resource}`).toBe(true);
  return { width, height, indices };
}

function overlayMask(snapshot: Json, presentation: Json, map: Json, columns: number, rows: number): Uint8Array {
  const mask = new Uint8Array(640 * 480);
  const set = (x: number, y: number) => { if (x >= 0 && x < 640 && y >= 0 && y < 480) mask[y * 640 + x] = 1; };
  const cell = map.chips[snapshot.tileId], column = cell.column + 1, row = cell.row + 1;
  const actorX = map.chipOrigin.x + Math.floor(map.chipSize.width * column / 2) - Math.floor(column / 2);
  const actorY = map.chipOrigin.y + Math.floor(map.chipSize.height * row / 2);
  const camera = presentation.camera as [number, number];
  const auto = camera[0] === 0 && camera[1] === 0 && !presentation.profile._cameraManual;
  const x = Math.trunc((auto ? actorX - 320 : camera[0]) / columns);
  const y = Math.trunc((auto ? actorY - 245 : camera[1]) / rows);
  const width = Math.trunc(640 / columns), height = Math.trunc(480 / rows);
  const edge = (x: number, y: number) => {
    const offset = y * 640 + x; // 00458D70: direct 8-bit surface write.
    if (offset >= 0 && offset < mask.length) mask[offset] = 1;
  };
  for (let dx = 0; dx <= width; dx++) { edge(x + dx, y); edge(x + dx, y + height); }
  for (let dy = 0; dy <= height; dy++) { edge(x, y + dy); edge(x + width, y + dy); }
  const coverMarker = (resource: string, left: number, top: number) => {
    const image = marker(resource), key = image.indices[0];
    for (let sy = 0; sy < image.height; sy++) for (let sx = 0; sx < image.width; sx++) {
      if (image.indices[sy * image.width + sx] !== key) set(left + sx, top + sy);
    }
  };
  const playerX = x + Math.trunc(width / 2) - 24, playerY = y + Math.trunc(height / 2) - 48;
  coverMarker(markerResources[0]!, playerX, playerY);
  if (snapshot.life.stage !== 2 && !snapshot.life.traveling) {
    (snapshot.spirits.positions as Json[]).slice(0, 5).forEach((position, index) => {
      const attached = snapshot.spirits.active === index;
      const worldX = Math.trunc((map.chipSize.width - 100) / 2)
        + Math.trunc(position.column * map.chipSize.width / 2) + map.chipOrigin.x;
      const worldY = Math.trunc(position.row * map.chipSize.height / 2) - 50 + map.chipOrigin.y;
      coverMarker(markerResources[index + 1]!, attached ? playerX : Math.trunc(worldX / columns),
        attached ? y + Math.trunc(height / 2) - 72 : Math.trunc(worldY / rows));
    });
  }
  return mask;
}

for (const scenario of ['park', 'study', 'social', 'acient', 'play', 'social-negative-camera']) {
  const negativeCamera = scenario === 'social-negative-camera';
  const mapId = negativeCamera ? 'social' : scenario;
  test(`overview terrain ${scenario} matches observed DirectDraw sampling and original GDI colours`, async ({ page }, info) => {
    const errors = await open(page);
    page.on('console', message => { if (message.type() === 'error') errors.push(message.text()); });
    await freeze(page);
    if (negativeCamera) {
      const saves = JSON.parse(readFileSync('tests/fixtures/original-save.json', 'utf8')) as Json;
      const bytes = Buffer.from(saves.cases.find((save: Json) => save.name === 'stage-6').bytesHex, 'hex');
      await control(page, '继续游戏'); await control(page, '选择槽位 1');
      const picking = page.waitForEvent('filechooser');
      await control(page, '导入 .n2');
      await (await picking).setFiles({ name: 'save0.n2', mimeType: 'application/octet-stream', buffer: bytes });
      await expect.poll(async () => (await diagnostic(page)).notice).toContain('存档已导入');
      await loadSelected(page);
    } else {
      await importScenario(page, `map-${mapId}`);
    }
    const before = await inspectState(page), snapshot = (await diagnostic(page)).snapshot as Json;
    expect(snapshot).toMatchObject({ mapId, phase: 'playing', pending: null });
    await control(page, '地图浏览'); await ready(page);
    await expect.poll(async () => (await diagnostic(page)).screen).toBe('MapOverview');
    // A real pointer exit hides the original in-canvas cursor; no terrain
    // pixels need to be discarded merely because a cursor bounding box exists.
    await page.mouse.move(-20, -20); await ready(page);
    const presentation = (await inspectState(page)).presentation;
    const [pointerX, pointerY] = presentation.pointer as [number, number];
    expect(pointerX < 0 || pointerY < 0 || pointerX >= 640 || pointerY >= 480).toBe(true);
    expect(presentation.runtime.overview_frame).toBe(0);
    const canvas = page.locator('#game-canvas');
    const expectedRenderer = 'canvas2d';
    await expect(canvas).toHaveAttribute('data-renderer', expectedRenderer);
    await info.attach('verified-renderer', { body: JSON.stringify({ expected: expectedRenderer,
      actual: await canvas.getAttribute('data-renderer') }), contentType: 'application/json' });
    const actual = png(await canvas.screenshot({ path: info.outputPath(`${mapId}-overview-terrain.png`) }));
    expect([actual.width, actual.height]).toEqual([640, 480]);

    expect(createHash('sha256').update(samplingBytes).digest('hex')).toBe(gdi.samplingFixtureSha256);
    const record = gdi.maps[mapId]!, [width, height] = record.dimensions;
    const observed = sampling.find(row => row.destination[0] === width && row.destination[1] === height
      && row.destinationOrigin[0] === 0 && row.destinationOrigin[1] === 0)!;
    expect(observed).toBeDefined();
    expect(observed.source).toEqual([640, 480]);
    const character = (snapshot.player.sex === 'female' ? 31 : 0) + snapshot.life.stage + Math.max(0, snapshot.life.profession);
    const context = record.characters[character]!, observation = gdi.observations[context.observation]!;
    expect(observation.targetPalette).toBe(context.palette);
    const palette = gdi.palettes[context.palette]!.rgba;
    expect(palette).toHaveLength(1024);
    if (negativeCamera) {
      expect(snapshot.tileId).toBe(97);
      expect(presentation.camera).toEqual([-125, 721]);
      expect(presentation.runtime.overview_color).toBe(0);
      const borderColor = palette.slice(242 * 4, 243 * 4);
      expect(borderColor).toEqual([239, 140, 49, 255]);
      // The two horizontal spans wrap across the previous rows. The
      // remainder of the left edge continues down column 615.
      const wrapped = [143, 239].flatMap(y => Array.from({ length: 25 }, (_, i) => y * 640 + 615 + i));
      wrapped.push(...Array.from({ length: 95 }, (_, i) => (144 + i) * 640 + 615));
      const mismatches = wrapped.filter(pixel => borderColor.some((value, channel) => actual.rgba[pixel * 4 + channel] !== value));
      expect(mismatches, 'All 145 pixels written across the row boundary by 00458D70').toEqual([]);
    }
    expect(observation.indexMap.map(pair => pair[0])).toEqual(Array.from({ length: 256 }, (_, i) => i));
    const indexMap = observation.indexMap.map(pair => pair[1]);
    const map = maps.find(map => map.id === mapId)!;
    const columns = map.dimensions.width / 640, rows = map.dimensions.height / 480;
    expect(record.tiles).toHaveLength(columns * rows);
    const mask = overlayMask(snapshot, presentation, map, columns, rows);
    const expected = new Uint8Array(640 * 480 * 4), rare = new Uint8Array(640 * 480);
    for (let pixel = 0; pixel < 640 * 480; pixel++) expected[pixel * 4 + 3] = 255;
    for (const resource of record.tiles) {
      const coordinate = /\.m(\d)(\d)$/.exec(resource);
      expect(coordinate, resource).not.toBeNull();
      const left = Number(coordinate![2]) * width, top = Number(coordinate![1]) * height;
      const image = terrain(resource);
      for (let dy = 0; dy < height; dy++) for (let dx = 0; dx < width; dx++) {
        const source = image.indices[observed.sourceY[dy]! * image.width + observed.sourceX[dx]!]!;
        const pixel = (top + dy) * 640 + left + dx, mapped = indexMap[source]!;
        expected.set(palette.slice(mapped * 4, mapped * 4 + 4), pixel * 4);
        if (source === 1 && ['park', 'play'].includes(mapId)) rare[pixel] = 1;
      }
    }
    let checked = 0, mismatches = 0, rareChecked = 0;
    const examples: Json[] = [];
    for (let pixel = 0; pixel < 640 * 480; pixel++) {
      if (mask[pixel]) continue;
      checked++; if (rare[pixel]) rareChecked++;
      const from = pixel * 4;
      if ([0, 1, 2, 3].some(channel => actual.rgba[from + channel] !== expected[from + channel])) {
        mismatches++;
        if (examples.length < 8) examples.push({ x: pixel % 640, y: Math.floor(pixel / 640),
          actual: [...actual.rgba.slice(from, from + 4)], expected: [...expected.slice(from, from + 4)] });
      }
    }
    expect(checked, 'Every terrain pixel outside nontransparent markers and the one-pixel border').toBeGreaterThan(290_000);
    expect(mismatches, JSON.stringify(examples)).toBe(0);
    if (mapId === 'park' || mapId === 'play') {
      const total = mapId === 'park' ? 17 : 23, mapped = mapId === 'park' ? 81 : 10;
      expect(indexMap[1]).toBe(mapped);
      expect(palette.slice(mapped * 4, mapped * 4 + 3)).toEqual(mapId === 'park' ? [16, 198, 74] : [247, 24, 231]);
      expect(rare.reduce((sum, value) => sum + value, 0)).toBe(total);
      expect(rareChecked, 'All rare opaque source-index-one GDI conversions remain visible and checked').toBe(total);
    }
    if (columns === 3) {
      expect(width * columns).toBe(639);
      for (let y = 0; y < 480; y++) {
        expect(mask[y * 640 + 639]).toBe(0);
        expect([...actual.rgba.slice((y * 640 + 639) * 4, (y * 640 + 640) * 4)]).toEqual([0, 0, 0, 255]);
      }
    }
    await info.attach('independent-terrain-comparison', { body: JSON.stringify({ mapId, character,
      dimensions: record.dimensions, checked, masked: mask.reduce((sum, value) => sum + value, 0),
      mismatches, rareChecked, sampling: 'observed sourceX/sourceY', palette: context.palette,
      gdiObservation: context.observation }), contentType: 'application/json' });
    expect((await inspectState(page)).state).toEqual(before.state);
    expect(errors).toEqual([]);
  });
}
