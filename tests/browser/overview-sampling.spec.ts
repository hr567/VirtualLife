// Terrain uses each original bitmap's decoded RGB with standard nearest sampling.
import { test, expect } from './reference';
import { readFileSync } from '../support/resources';
import { control, diagnostic, freeze, importScenario, inspectState, loadSelected, open, ready } from './helpers';
import { bmp, png } from './images';

type Json = Record<string, any>;
interface Indexed { width: number; height: number; indices: Uint8Array }
test.use({ viewport: { width: 640, height: 480 } });
const manifest = JSON.parse(readFileSync('assets/manifest.json', 'utf8')) as Json;
const maps = JSON.parse(readFileSync('assets/catalog/maps.json', 'utf8')).maps as Json[];
const layouts = JSON.parse(readFileSync('assets/catalog/rules.json', 'utf8')).mapOverview.maps as Json[];
const markerResources = ['splay01', 'shappy01', 'sfight01', 'smoney01', 'smum01', 'spig01']
  .map(name => `install/ani/${name}.flc`);

function original(resource: string): Buffer {
  const sha = manifest.resources[resource]?.sha256;
  if (!sha) throw new Error(`Missing original resource ${resource}`);
  const object = manifest.objects.find((entry: Json) => entry.sha256 === sha);
  if (!object) throw new Error(`Missing original object ${resource}`);
  return readFileSync(object.path);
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
  for (let dx = 0; dx <= width; dx++) { set(x + dx, y); set(x + dx, y + height); }
  for (let dy = 0; dy <= height; dy++) { set(x, y + dy); set(x + width, y + dy); }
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
  test(`overview terrain ${scenario} uses source colours and a clipped camera outline`, async ({ page }, info) => {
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
    const expectedRenderer = 'webgpu';
    await expect(canvas).toHaveAttribute('data-renderer', expectedRenderer);
    await info.attach('verified-renderer', { body: JSON.stringify({ expected: expectedRenderer,
      actual: await canvas.getAttribute('data-renderer') }), contentType: 'application/json' });
    const actual = png(await canvas.screenshot({ path: info.outputPath(`${mapId}-overview-terrain.png`) }));
    expect([actual.width, actual.height]).toEqual([640, 480]);

    const layout = layouts.find(row => row.mapId === mapId && row.special === snapshot.life.traveling
      && (row.special || row.index === snapshot.life.stage))!;
    expect(layout).toBeDefined();
    const { tileWidth: width, tileHeight: height, columns, rows } = layout;
    if (negativeCamera) {
      expect(snapshot.tileId).toBe(97);
      expect(presentation.camera).toEqual([-125, 721]);
      const offset = (144 * 640 + 100) * 4;
      expect([...actual.rgba.subarray(offset, offset + 4)]).toEqual([239, 140, 49, 255]);
    }
    const map = maps.find(map => map.id === mapId)!;
    const mask = overlayMask(snapshot, presentation, map, columns, rows);
    const expected = new Uint8Array(640 * 480 * 4);
    for (let pixel = 0; pixel < 640 * 480; pixel++) expected[pixel * 4 + 3] = 255;
    for (const tile of layout.tiles) {
      const image = bmp(original(tile.resource));
      expect([image.width, image.height]).toEqual([640, 480]);
      for (let dy = 0; dy < height; dy++) for (let dx = 0; dx < width; dx++) {
        const source = (Math.floor(dy * image.height / height) * image.width + Math.floor(dx * image.width / width)) * 4;
        const target = ((tile.y + dy) * 640 + tile.x + dx) * 4;
        expected.set(image.rgba.subarray(source, source + 4), target);
      }
    }
    let checked = 0, mismatches = 0;
    const examples: Json[] = [];
    for (let pixel = 0; pixel < 640 * 480; pixel++) {
      if (mask[pixel]) continue;
      checked++;
      const from = pixel * 4;
      if ([0, 1, 2, 3].some(channel => actual.rgba[from + channel] !== expected[from + channel])) {
        mismatches++;
        if (examples.length < 8) examples.push({ x: pixel % 640, y: Math.floor(pixel / 640),
          actual: [...actual.rgba.slice(from, from + 4)], expected: [...expected.slice(from, from + 4)] });
      }
    }
    expect(checked, 'Every terrain pixel outside nontransparent markers and the one-pixel border').toBeGreaterThan(290_000);
    expect(mismatches, JSON.stringify(examples)).toBe(0);
    if (columns === 3) {
      expect(width * columns).toBe(639);
      for (let y = 0; y < 480; y++) {
        expect(mask[y * 640 + 639]).toBe(0);
        expect([...actual.rgba.slice((y * 640 + 639) * 4, (y * 640 + 640) * 4)]).toEqual([0, 0, 0, 255]);
      }
    }
    expect((await inspectState(page)).state).toEqual(before.state);
    expect(errors).toEqual([]);
  });
}
