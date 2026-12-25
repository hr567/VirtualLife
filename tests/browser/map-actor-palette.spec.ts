// Browser plugin unavailable: use the repository's real Playwright UI flow.
// This controlled original-.n2 diagnostic is not a natural playthrough. It
// imports through the file picker; only the presentation clock is controlled.
import { test, expect, type Page, type TestInfo } from './reference';
import { createHash } from 'node:crypto';
import { readFileSync } from '../support/resources';
import { control, diagnostic, freeze, inspectState, loadSelected, open, ready } from './helpers';
import { png } from './images';

type Json = Record<string, any>;
test.use({ viewport: { width: 640, height: 480 } });
const actorId = 'cd/data/charani/w25/w25w1b.flc';
const manifest = JSON.parse(readFileSync('assets/manifest.json', 'utf8')) as Json;
const originalSaves = JSON.parse(readFileSync('tests/fixtures/original-save.json', 'utf8')) as Json;
const hash = (bytes: Buffer) => createHash('sha256').update(bytes).digest('hex');

function diagnosticSave(): { bytes: Buffer; sourceSha256: string; edits: Json[] } {
  const record = originalSaves.cases.find((entry: Json) => entry.name === 'stage-6');
  const source = Buffer.from(record.bytesHex, 'hex'), bytes = Buffer.from(source);
  expect(bytes.length).toBe(7980);
  const edits = [
    { offset: 0x74, width: 2, value: 1, field: 'female' },
    { offset: 0x7e, width: 2, value: 24, field: 'profession' },
    { offset: 0x82, width: 2, value: 5, field: 'profession rank' },
    // The source fixture deliberately has an extreme saved camera. Zero
    // selects the existing automatic camera so the complete actor is visible.
    { offset: 0x104, width: 4, value: 0, field: 'camera x' },
    { offset: 0x108, width: 4, value: 0, field: 'camera y' },
    { offset: 0x10c, width: 4, value: 1, field: 'facing' },
  ];
  for (const edit of edits) {
    if (edit.width === 2) bytes.writeInt16LE(edit.value, edit.offset);
    else bytes.writeInt32LE(edit.value, edit.offset);
  }
  return { bytes, sourceSha256: hash(source), edits };
}

// Independently decode the original frame-zero COLOR_256/COLOR_64 and BRUN
// packets. No app decoder, scene pixels or screenshot-generated oracle is used.
function originalActor(): { indices: Uint8Array; rgba: Uint8Array; sha256: string } {
  const sha256 = manifest.resources[actorId].sha256;
  const object = manifest.objects.find((entry: Json) => entry.sha256 === sha256);
  const bytes = readFileSync(object.path);
  expect(hash(bytes)).toBe(sha256);
  const width = bytes.readUInt16LE(8), height = bytes.readUInt16LE(10);
  expect([width, height, bytes.readUInt16LE(6)]).toEqual([200, 200, 24]);
  const indices = new Uint8Array(width * height), colors = new Uint8Array(768);
  let at = 128;
  while (at + 16 <= bytes.length && bytes.readUInt16LE(at + 4) !== 0xf1fa) {
    const size = bytes.readUInt32LE(at);
    if (size < 16) throw new Error('Invalid original FLC frame header');
    at += size;
  }
  const end = at + bytes.readUInt32LE(at);
  let pixelsDecoded = false, paletteDecoded = false;
  for (let chunk = at + 16; chunk < end;) {
    const size = bytes.readUInt32LE(chunk), kind = bytes.readUInt16LE(chunk + 4);
    if (size < 6 || chunk + size > end) throw new Error('Invalid original FLC chunk');
    let p = chunk + 6;
    if (kind === 4 || kind === 11) {
      const packets = bytes.readUInt16LE(p); p += 2;
      let index = 0;
      for (let packet = 0; packet < packets; packet++) {
        index += bytes[p++]!;
        const count = bytes[p++]! || 256;
        expect(index + count).toBeLessThanOrEqual(256);
        for (let color = 0; color < count * 3; color++) {
          const value = bytes[p++]!;
          colors[index * 3 + color] = kind === 11 ? value << 2 : value & 0xfc;
        }
        index += count;
      }
      paletteDecoded = true;
    } else if (kind === 15) {
      for (let y = 0; y < height; y++) {
        const packets = bytes[p++]!;
        let x = 0;
        for (let packet = 0; packet < packets; packet++) {
          const count = bytes.readInt8(p++);
          if (count >= 0) {
            const value = bytes[p++]!;
            indices.fill(value, y * width + x, y * width + x + count); x += count;
          } else {
            indices.set(bytes.subarray(p, p - count), y * width + x); p -= count; x -= count;
          }
          expect(x).toBeLessThanOrEqual(width);
        }
        expect(x).toBe(width);
      }
      pixelsDecoded = true;
    } else if (kind !== 18) throw new Error(`Unexpected frame-zero chunk ${kind}`);
    expect(p).toBeLessThanOrEqual(chunk + size);
    chunk += size;
  }
  expect(paletteDecoded && pixelsDecoded).toBe(true);
  expect(indices[0]).toBe(10);
  expect(Math.max(...indices)).toBeLessThanOrEqual(40);
  const rgba = new Uint8Array(width * height * 4);
  indices.forEach((index, pixel) => {
    rgba.set(colors.subarray(index * 3, index * 3 + 3), pixel * 4); rgba[pixel * 4 + 3] = 255;
  });
  return { indices, rgba, sha256 };
}

async function tick(page: Page, frameMs: number): Promise<void> {
  await page.evaluate(frameMs => window.__virtualLifeBevy!.input!({ frameMs }), frameMs);
  await ready(page);
}

async function compareActor(page: Page, info: TestInfo, label: string, source: ReturnType<typeof originalActor>): Promise<void> {
  const shot = await page.locator('#game-canvas').screenshot({ path: info.outputPath(`${label}.png`) });
  await info.attach(`${label}-screenshot`, { body: shot, contentType: 'image/png' });
  const actual = png(shot);
  expect([actual.width, actual.height]).toEqual([640, 480]);
  let checked = 0, mismatches = 0;
  const examples: Json[] = [];
  for (let pixel = 0; pixel < source.indices.length; pixel++) {
    if (source.indices[pixel] === 10) continue;
    const x = 220 + pixel % 200, y = 96 + Math.floor(pixel / 200), to = (y * 640 + x) * 4;
    checked++;
    if ([0, 1, 2, 3].some(channel => actual.rgba[to + channel] !== source.rgba[pixel * 4 + channel])) {
      mismatches++;
      if (examples.length < 8) examples.push({ x, y, index: source.indices[pixel],
        actual: [...actual.rgba.slice(to, to + 4)], expected: [...source.rgba.slice(pixel * 4, pixel * 4 + 4)] });
    }
  }
  await info.attach(`${label}-independent-actor-comparison`, { body: JSON.stringify({
    resource: actorId, sourceSha256: source.sha256, frame: 0, transparentKey: 10,
    position: [220, 96], checked, mismatches, examples,
  }), contentType: 'application/json' });
  expect(checked).toBeGreaterThan(3000);
  expect.soft(mismatches, `${label}: ${JSON.stringify(examples)}`).toBe(0);
}

test('native load and ordinary map preserve the approved w25 source-palette exception', async ({ page }, info) => {
  const consoleErrors: string[] = [];
  page.on('console', message => { if (message.type() === 'error') consoleErrors.push(message.text()); });
  const errors = await open(page); await freeze(page);
  const canvas = page.locator('#game-canvas');
  const expectedRenderer = 'webgpu';
  await expect(canvas).toHaveAttribute('data-renderer', expectedRenderer);
  await info.attach('verified-renderer', { body: JSON.stringify({ expected: expectedRenderer,
    actual: await canvas.getAttribute('data-renderer') }), contentType: 'application/json' });
  const input = diagnosticSave(), source = originalActor();
  await info.attach('controlled-native-input', { body: JSON.stringify({ source: 'original-save.json stage-6',
    sourceSha256: input.sourceSha256, importedSha256: hash(input.bytes), edits: input.edits,
    scope: 'Controlled diagnostic accepted by the public native decoder; not a natural playthrough.',
  }), contentType: 'application/json' });
  await control(page, '继续游戏'); await control(page, '选择槽位 1');
  const picking = page.waitForEvent('filechooser'); await control(page, '导入 .n2');
  await (await picking).setFiles({ name: 'w25-controlled.n2', mimeType: 'application/octet-stream', buffer: input.bytes });
  await expect.poll(async () => (await diagnostic(page)).notice).toContain('存档已导入');
  // Import acknowledges the write before its asynchronous slot-list refresh.
  // Wait for the real load control to be enabled after that refresh.
  await expect.poll(async () => (await diagnostic(page)).controls.some(c => c.id === 'load-selected' && c.enabled)).toBe(true);
  await loadSelected(page, false);
  expect((await diagnostic(page)).snapshot).toMatchObject({ phase: 'playing', mapId: 'social', tileId: 97,
    mapFacing: 1, player: { sex: 'female' }, life: { stage: 6, profession: 24 } });
  const baseline = await inspectState(page);
  expect(baseline.presentation.camera).toEqual([0, 0]);
  const frames: number[] = [];
  for (let attempt = 0; attempt < 38; attempt++) {
    const cue = (await inspectState(page)).presentation.runtime.sequence?.cues[0];
    expect(cue?.kind).toBe('light-enter');
    frames.push(cue.frame);
    if (cue.frame === 33) break;
    expect(cue.frame).toBeLessThan(33);
    await tick(page, 1);
  }
  expect(frames.at(-1)).toBe(33);
  await page.mouse.move(-20, -20); await ready(page);
  expect((await inspectState(page)).presentation.runtime.sequence.cues[0]).toMatchObject({ kind: 'light-enter', frame: 33 });
  await compareActor(page, info, 'native-load-final', source);
  expect((await inspectState(page)).state).toEqual(baseline.state);
  for (let attempt = 0; attempt < 3 && (await inspectState(page)).presentation.runtime.sequence; attempt++) await tick(page, 100);
  await expect.poll(async () => (await diagnostic(page)).controls.some(c => c.id === 'roll' && c.enabled)).toBe(true);
  expect((await inspectState(page)).presentation.runtime.sequence).toBeNull();
  await compareActor(page, info, 'ordinary-map', source);
  expect((await inspectState(page)).state).toEqual(baseline.state);
  await info.attach('observed-load-frames', { body: JSON.stringify(frames), contentType: 'application/json' });
  expect(consoleErrors).toEqual([]); expect(errors).toEqual([]);
});
