// Controlled original-.n2 diagnostics, not natural playthroughs. The public
// decoder accepts the selected stage/career combinations. Every load and
// screen change uses the real UI; only the presentation clock is controlled.
// Pixel expectations are original BMP indices plus fixed offscreen GDI
// observations, never pixels or palette values read from the app renderer.
import { test, expect, type Page, type TestInfo } from './reference';
import { createHash } from 'node:crypto';
import { readFileSync } from '../support/resources';
import { control, diagnostic, freeze, inspectState, loadSelected, open, ready } from './helpers';
import { png } from './images';

type Json = Record<string, any>;
interface Context { palette: number; observation: number; indexMap: number }
interface Evidence {
  sourceSha256: string;
  maps: Record<string, { initial: Context; nativeLoad: Context[]; ready: Context[] }>;
  observations: { targetPalette: number; indexMap: [number, number][] }[];
  palettes: { rgba: number[] }[];
  tiles: Record<string, { sha256: string }>;
}
interface Case {
  name: string; save: string; map: string; stage: number; female: number; profession: number;
  character: number; tile: number; camera: [number, number];
  resource: string; construction: 'initial' | 'nativeLoad';
  // A small unobstructed rectangle, in original source-BMP coordinates.
  region: [number, number, number, number]; rare: [number, number, number];
  retainedIndex: number; reconstructedIndex: number; readyRgb: [number, number, number];
}

test.use({ viewport: { width: 640, height: 480 } });
const manifest = JSON.parse(readFileSync('assets/manifest.json', 'utf8')) as Json;
const maps = JSON.parse(readFileSync('assets/catalog/maps.json', 'utf8')).maps as Json[];
const saves = JSON.parse(readFileSync('tests/fixtures/original-save.json', 'utf8')) as Json;
const fixtureBytes = readFileSync('tests/fixtures/original-map-gdi.json');
const evidence = JSON.parse(fixtureBytes.toString()) as Evidence;
const hash = (bytes: Buffer) => createHash('sha256').update(bytes).digest('hex');
const cases: Case[] = [
  { name: 'initial study tile retains its pre-actor translation', save: 'stage-3', map: 'study',
    stage: 3, female: 0, profession: 24, character: 27, tile: 0, camera: [200, 0],
    resource: 'cd/data/map/study/study.m00', construction: 'initial',
    region: [535, 65, 30, 25], rare: [545, 75, 1], retainedIndex: 1,
    reconstructedIndex: 201, readyRgb: [255, 0, 127] },
  { name: 'native-load park tile retains its pre-portrait translation', save: 'stage-2', map: 'park',
    stage: 2, female: 1, profession: 15, character: 48, tile: 1, camera: [200, 0],
    resource: 'cd/data/map/park/park.m00', construction: 'nativeLoad',
    region: [583, 283, 20, 20], rare: [593, 293, 162], retainedIndex: 197,
    reconstructedIndex: 215, readyRgb: [32, 40, 144] },
];

function input(record: Case): { bytes: Buffer; sourceSha256: string; edits: Json[]; tile: number } {
  const source = Buffer.from(saves.cases.find((row: Json) => row.name === record.save).bytesHex, 'hex');
  const bytes = Buffer.from(source), edits: Json[] = [];
  expect(bytes.length).toBe(7980);
  const change = (offset: number, width: number, value: number, field: string) => {
    edits.push({ offset, width, before: width === 2 ? bytes.readInt16LE(offset) : bytes.readInt32LE(offset), value, field });
    if (width === 2) bytes.writeInt16LE(value, offset); else bytes.writeInt32LE(value, offset);
  };
  change(0x74, 2, record.female, 'sex');
  change(0x7e, 2, record.profession, 'profession');
  change(0x82, 2, 1, 'profession rank');
  change(0x104, 4, record.camera[0], 'camera x');
  change(0x108, 4, record.camera[1], 'camera y');
  change(0x10c, 4, 0, 'facing');
  const map = maps.find(map => map.id === record.map)!;
  const tile = record.tile;
  const chip = map.chips[tile], node = map.legacySections[`Chip_${chip.row}_${chip.column}`];
  const keys = ['Event', 'NextChip1Row', 'NextChip1Column', 'NextChip2Row', 'NextChip2Column',
    'Map1Row', 'Map2Row', 'Map3Row', 'Map4Row', 'Map1Column', 'Map2Column', 'Map3Column', 'Map4Column'];
  keys.forEach((key, index) => change(0xd0 + index * 4, 4, node[key].signed[0], key));
  change(0x110, 4, chip.row, 'current map row');
  change(0x114, 4, chip.column, 'current map column');
  return { bytes, sourceSha256: hash(source), edits, tile };
}

function terrain(resource: string): Uint8Array {
  const sha256 = manifest.resources[resource].sha256;
  const object = manifest.objects.find((entry: Json) => entry.sha256 === sha256);
  const bytes = readFileSync(object.path);
  expect(hash(bytes)).toBe(evidence.tiles[resource]!.sha256);
  expect(hash(bytes)).toBe(sha256);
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
  return indices;
}

function construction(record: Case): Context {
  const map = evidence.maps[record.map]!;
  return record.construction === 'initial' ? map.initial : map.nativeLoad[record.character]!;
}

async function compare(page: Page, info: TestInfo, record: Case, label: string,
  phase: 'nativeLoad' | 'ready', indices: Uint8Array): Promise<void> {
  const context = construction(record), observation = evidence.observations[context.observation]!;
  expect(observation.targetPalette).toBe(context.palette);
  expect(observation.indexMap.map(pair => pair[0])).toEqual(Array.from({ length: 256 }, (_, i) => i));
  const indexMap = observation.indexMap.map(pair => pair[1]);
  const display = evidence.maps[record.map]![phase][record.character]!;
  const palette = evidence.palettes[display.palette]!.rgba;
  const current = evidence.maps[record.map]!.ready[record.character]!;
  const reconstructed = evidence.observations[current.observation]!.indexMap.map(pair => pair[1]);
  const [rareX, rareY, rareIndex] = record.rare;
  expect(indices[rareY * 640 + rareX]).toBe(rareIndex);
  expect(indexMap[rareIndex]).toBe(record.retainedIndex);
  expect(reconstructed[rareIndex]).toBe(record.reconstructedIndex);
  expect(record.retainedIndex).not.toBe(record.reconstructedIndex);
  if (phase === 'ready') expect(palette.slice(record.retainedIndex * 4, record.retainedIndex * 4 + 3)).toEqual(record.readyRgb);
  const bytes = await page.locator('#game-canvas').screenshot({ path: info.outputPath(`${record.map}-${label}.png`) });
  await info.attach(`${record.map}-${label}`, { body: bytes, contentType: 'image/png' });
  const actual = png(bytes);
  expect([actual.width, actual.height]).toEqual([640, 480]);
  const [left, top, width, height] = record.region;
  // 0041A025 and 0041A10A draw the viewport restored by the native save.
  const camera = record.camera;
  expect(left - camera[0]).toBeGreaterThanOrEqual(0);
  expect(top - camera[1]).toBeGreaterThanOrEqual(0);
  expect(left + width - camera[0]).toBeLessThanOrEqual(640);
  expect(top + height - camera[1]).toBeLessThanOrEqual(480);
  let checked = 0, mismatches = 0, rareChecked = 0;
  const examples: Json[] = [];
  for (let y = top; y < top + height; y++) for (let x = left; x < left + width; x++) {
    const sourceIndex = indices[y * 640 + x]!, destination = indexMap[sourceIndex]!;
    const screenX = x - camera[0], screenY = y - camera[1];
    const from = (screenY * 640 + screenX) * 4, expected = palette.slice(destination * 4, destination * 4 + 4);
    const rendered = [...actual.rgba.slice(from, from + 4)];
    checked++; if (sourceIndex === rareIndex) rareChecked++;
    if (rendered.some((value, channel) => value !== expected[channel])) {
      mismatches++;
      if (examples.length < 8) examples.push({ x: screenX, y: screenY, sourceIndex, destination, rendered, expected });
    }
  }
  await info.attach(`${record.map}-${label}-independent-comparison`, { body: JSON.stringify({
    source: record.resource, sourceSha256: evidence.tiles[record.resource]!.sha256,
    fixtureSha256: hash(fixtureBytes), construction: record.construction,
    observation: context.observation, constructionPalette: context.palette, displayPalette: display.palette,
    sourceRegion: record.region, camera, checked, rareChecked, mismatches, examples,
  }), contentType: 'application/json' });
  expect(checked).toBe(width * height); expect(rareChecked).toBe(1);
  expect.soft(mismatches, `${label}: ${JSON.stringify(examples)}`).toBe(0);
}

async function tick(page: Page, frameMs: number): Promise<void> {
  await page.evaluate(frameMs => window.__virtualLifeBevy!.input!({ frameMs }), frameMs);
  await ready(page);
}

for (const record of cases) test(record.name, async ({ page }, info) => {
  const errors = await open(page); await freeze(page);
  page.on('console', message => { if (message.type() === 'error') errors.push(message.text()); });
  const canvas = page.locator('#game-canvas'), renderer = 'webgpu';
  await expect(canvas).toHaveAttribute('data-renderer', renderer);
  await info.attach('verified-renderer', { body: JSON.stringify({ expected: renderer,
    actual: await canvas.getAttribute('data-renderer') }), contentType: 'application/json' });
  const save = input(record), source = terrain(record.resource);
  await info.attach('controlled-native-input', { body: JSON.stringify({ source: `original-save.json ${record.save}`,
    sourceSha256: save.sourceSha256, importedSha256: hash(save.bytes), edits: save.edits,
    scope: 'Controlled stage/career combination accepted by the public native decoder; not a natural playthrough.',
  }), contentType: 'application/json' });
  await control(page, '继续游戏'); await control(page, '选择槽位 1');
  const picking = page.waitForEvent('filechooser'); await control(page, '导入 .n2');
  await (await picking).setFiles({ name: `${record.map}-terrain-controlled.n2`, mimeType: 'application/octet-stream', buffer: save.bytes });
  await expect.poll(async () => (await diagnostic(page)).notice).toContain('存档已导入');
  await expect.poll(async () => (await diagnostic(page)).controls.some(c => c.id === 'load-selected' && c.enabled)).toBe(true);
  await loadSelected(page, false);
  expect((await diagnostic(page)).snapshot).toMatchObject({ phase: 'playing', mapId: record.map, tileId: save.tile,
    player: { sex: record.female ? 'female' : 'male' }, life: { stage: record.stage, profession: record.profession } });
  const baseline = await inspectState(page);
  expect(baseline.presentation.camera).toEqual(record.camera);
  for (let attempt = 0; attempt < 38; attempt++) {
    const cue = (await inspectState(page)).presentation.runtime.sequence?.cues[0];
    expect(cue?.kind).toBe('light-enter');
    if (cue.frame === 33) break;
    expect(cue.frame).toBeLessThan(33); await tick(page, 1);
  }
  expect((await inspectState(page)).presentation.runtime.sequence.cues[0]).toMatchObject({ kind: 'light-enter', frame: 33 });
  await page.mouse.move(-20, -20); await ready(page);
  await compare(page, info, record, 'native-load-final', 'nativeLoad', source);
  for (let attempt = 0; attempt < 3 && (await inspectState(page)).presentation.runtime.sequence; attempt++) await tick(page, 100);
  await expect.poll(async () => (await diagnostic(page)).controls.some(c => c.id === 'roll' && c.enabled)).toBe(true);
  const ordinary = await inspectState(page);
  expect(ordinary.presentation.runtime.sequence).toBeNull();
  await compare(page, info, record, 'ordinary-map', 'ready', source);
  const cache = ordinary.presentation.runtime.terrain;
  // These observations supplement the independent pixel oracle. They never
  // drive expected indices, choose a test region, or mutate presentation state.
  await info.attach('observed-terrain-cache', { body: JSON.stringify(cache ?? null), contentType: 'application/json' });
  expect.soft(cache?.map_id).toBe(record.map);
  expect.soft(cache?.slots?.length).toBe(9);
  expect.soft(cache?.slots?.find((slot: Json | null) => slot?.row === 0 && slot?.column === 0)?.index_map)
    .toBe(construction(record).indexMap);
  expect(ordinary.state).toEqual(baseline.state);
  await control(page, '地图浏览'); await ready(page);
  expect((await diagnostic(page)).screen).toBe('MapOverview');
  await page.keyboard.down('Escape');
  await expect.poll(async () => (await diagnostic(page)).screen).toBe('Game');
  await page.keyboard.up('Escape'); await ready(page);
  await page.mouse.move(-20, -20); await ready(page);
  expect((await diagnostic(page)).screen).toBe('Game');
  await compare(page, info, record, 'overview-return', 'ready', source);
  const returned = await inspectState(page);
  expect(returned.state).toEqual(baseline.state);
  expect.soft(returned.presentation.runtime.terrain).toEqual(cache);
  expect(errors).toEqual([]);
});
