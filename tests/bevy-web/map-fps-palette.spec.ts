// Original 004102EE passes palette index 1 to 00458D85, which writes that
// byte directly. The display colour comes from empty.bmp, not terrain RGB.
import { test, expect, type Page, type TestInfo } from '@playwright/test';
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { advancePresentationFrame, control, diagnostic, freeze, importScenario, inspectState, loadSelected, open, openSaves, ready, saveSelected, setMapFps, waitForSaveReturn } from './helpers';
import { png, type Pixels } from './images';

type Json = Record<string, any>;
test.use({ viewport: { width: 640, height: 480 } });
const manifest = JSON.parse(readFileSync('assets/manifest.json', 'utf8')) as Json;
const bounds = { x: 501, y: 26, width: 80, height: 16 };

function resource(id: string): { bytes: Buffer; sha256: string } {
  const sha256 = manifest.resources[id].sha256;
  const object = manifest.objects.find((entry: Json) => entry.sha256 === sha256);
  const bytes = readFileSync(object.path);
  expect(createHash('sha256').update(bytes).digest('hex')).toBe(sha256);
  return { bytes, sha256 };
}

function originalSources(): { rgba: number[]; font: Buffer; paletteSha256: string; fontSha256: string } {
  const palette = resource('install/bmp/empty.bmp'), font = resource('install/font/ascfont.16');
  expect(palette.bytes.toString('ascii', 0, 2)).toBe('BM');
  expect(palette.bytes.readUInt16LE(28)).toBe(8);
  expect(palette.bytes.readUInt32LE(30)).toBe(0);
  expect(palette.bytes.readUInt32LE(46) || 256).toBeGreaterThan(1);
  const at = 14 + palette.bytes.readUInt32LE(14) + 4; // RGBQUAD for index 1.
  const rgba = [palette.bytes[at + 2]!, palette.bytes[at + 1]!, palette.bytes[at]!, 255];
  expect(rgba).toEqual([255, 0, 127, 255]);
  expect(font.bytes.length).toBeGreaterThanOrEqual(128 * 16);
  return { rgba, font: font.bytes, paletteSha256: palette.sha256, fontSha256: font.sha256 };
}

async function capture(page: Page, info: TestInfo, label: string): Promise<Pixels> {
  await ready(page);
  const bytes = await page.locator('#game-canvas').screenshot({ path: info.outputPath(label + '.png') });
  await info.attach(label, { body: bytes, contentType: 'image/png' });
  const image = png(bytes);
  expect([image.width, image.height]).toEqual([640, 480]);
  return image;
}

function digitMask(digits: string, font: Buffer): Uint8Array {
  // ASCII source records are 16 rows of 8 bits. The original counter advances
  // eight pixels per digit; no app scene, palette or font decoder is queried.
  const mask = new Uint8Array(bounds.width * bounds.height);
  for (let digit = 0; digit < digits.length; digit++) {
    const start = digits.charCodeAt(digit) * 16;
    for (let y = 0; y < 16; y++) for (let x = 0; x < 8; x++) {
      if (font[start + y]! & (128 >> x)) mask[y * bounds.width + digit * 8 + x] = 1;
    }
  }
  return mask;
}

function compare(before: Pixels, enabled: Pixels, digits: string, source: ReturnType<typeof originalSources>): Json {
  const mask = digitMask(digits, source.font);
  let glyphPixels = 0, changedGlyphPixels = 0, mismatches = 0, changedBackgroundPixels = 0;
  const examples: Json[] = [];
  for (let y = 0; y < bounds.height; y++) for (let x = 0; x < bounds.width; x++) {
    const at = ((bounds.y + y) * enabled.width + bounds.x + x) * 4;
    const actual = [...enabled.rgba.subarray(at, at + 4)], previous = [...before.rgba.subarray(at, at + 4)];
    const changed = actual.some((value, channel) => value !== previous[channel]);
    const glyph = mask[y * bounds.width + x] === 1;
    if (glyph) { glyphPixels++; if (changed) changedGlyphPixels++; }
    else if (changed) changedBackgroundPixels++;
    const expected = glyph ? source.rgba : previous;
    if (actual.some((value, channel) => value !== expected[channel])) {
      mismatches++;
      if (examples.length < 12) examples.push({ x: bounds.x + x, y: bounds.y + y, glyph, actual, expected });
    }
  }
  return { bounds, digits, glyphPixels, changedGlyphPixels, changedBackgroundPixels, mismatches, examples,
    paletteResource: 'install/bmp/empty.bmp', paletteSha256: source.paletteSha256, paletteIndex: 1,
    expectedRgba: source.rgba, fontResource: 'install/font/ascfont.16', fontSha256: source.fontSha256 };
}

for (const mapId of ['park', 'study']) {
  test(`${mapId} F counter uses original shared palette index 1 for every original glyph pixel`, async ({ page }, info) => {
    const consoleErrors: string[] = [];
    page.on('console', message => { if (message.type() === 'error') consoleErrors.push(message.text()); });
    const errors = await open(page); await freeze(page);
    const canvas = page.locator('#game-canvas'), renderer = 'canvas2d';
    await expect(canvas).toHaveAttribute('data-renderer', renderer);
    await info.attach('verified-renderer', { body: JSON.stringify({ expected: renderer,
      actual: await canvas.getAttribute('data-renderer') }), contentType: 'application/json' });
    const source = originalSources();
    await importScenario(page, `map-${mapId}`);
    // Legacy import's warning covers y=8..47. Public native save/load clears
    // that banner; its success notice remains diagnostic-only on the map.
    await openSaves(page, 'save'); await saveSelected(page);
    await waitForSaveReturn(page); await control(page, '读取游戏'); await loadSelected(page);
    await freeze(page); await page.mouse.move(639, 479); await canvas.focus(); await ready(page);
    expect(await diagnostic(page)).toMatchObject({ screen: 'Game', notice: '已读取进度。', snapshot: { mapId, phase: 'playing', pending: null } });
    const before = await inspectState(page);
    expect(Boolean(before.presentation.profile._showFps)).toBe(false);
    const hidden = await capture(page, info, `${mapId}-fps-hidden`);

    await setMapFps(page, true);
    const toggleOn = await capture(page, info, `${mapId}-fps-toggle-on`);
    expect(compare(hidden, toggleOn, '', source).mismatches).toBe(0);
    await advancePresentationFrame(page, 1);
    const enabledState = await inspectState(page);
    expect(enabledState.presentation.profile._showFps).toBe(true);
    const digits = String(enabledState.presentation.profile._fps ?? 0);
    expect(digits).toMatch(/^\d{1,10}$/);
    const enabled = await capture(page, info, `${mapId}-fps-enabled`);
    const report = compare(hidden, enabled, digits, source);
    await info.attach(`${mapId}-independent-fps-pixels`, { body: JSON.stringify(report), contentType: 'application/json' });
    expect(report.glyphPixels).toBeGreaterThan(0);
    expect(report.changedGlyphPixels).toBeGreaterThan(0);
    expect.soft(report.changedBackgroundPixels).toBe(0);
    expect.soft(report.mismatches, JSON.stringify(report.examples)).toBe(0);
    expect(enabledState.state).toEqual(before.state);

    await setMapFps(page, false);
    expect((await inspectState(page)).presentation.profile._showFps).toBe(false);
    const toggleOff = await capture(page, info, `${mapId}-fps-toggle-off`);
    expect(compare(enabled, toggleOff, '', source).mismatches).toBe(0);
    await advancePresentationFrame(page, 1);
    const disabled = await capture(page, info, `${mapId}-fps-disabled`);
    let restoredDifferences = 0;
    for (let y = bounds.y; y < bounds.y + bounds.height; y++) for (let x = bounds.x; x < bounds.x + bounds.width; x++) {
      const at = (y * hidden.width + x) * 4;
      if ([0, 1, 2, 3].some(channel => hidden.rgba[at + channel] !== disabled.rgba[at + channel])) restoredDifferences++;
    }
    expect(restoredDifferences).toBe(0);
    expect((await inspectState(page)).state).toEqual(before.state);
    expect(consoleErrors).toEqual([]); expect(errors).toEqual([]);
  });
}

test('native in-game reload keeps the map FPS through the old sampling boundary', async ({ page }, info) => {
  const errors = await open(page);
  await freeze(page);
  const fixture = JSON.parse(readFileSync('tests/fixtures/original-save.json', 'utf8')).cases
    .find((entry: { name: string }) => entry.name === 'stage-6');
  const record = Buffer.from(fixture.bytesHex, 'hex');
  expect(createHash('sha256').update(record).digest('hex')).toBe('9b3eed29a4af300a2e531714aca433c0fe8c9b6345e87ad3085b0ba1aa7bd4c7');
  await control(page, '继续游戏');
  const chooser = page.waitForEvent('filechooser');
  await control(page, '导入 .n2');
  await (await chooser).setFiles({ name: 'stage-6.n2', mimeType: 'application/octet-stream', buffer: record });
  await expect.poll(async () => (await diagnostic(page)).notice).toContain('存档已导入');
  const step = (frameMs: number) => advancePresentationFrame(page, frameMs);
  const counter = async () => {
    const { presentation } = await inspectState(page);
    const { _fps, _fpsFrames, _fpsTime, _showFps } = presentation.profile;
    return { value: _fps, frames: _fpsFrames, elapsed: _fpsTime, visible: _showFps };
  };
  const source = originalSources();
  const checkGlyphs = async (label: string, digits: string) => {
    const image = await capture(page, info, label);
    const actual = new Uint8Array(bounds.width * bounds.height);
    for (let i = 0; i < actual.length; i++) {
      const x = bounds.x + i % bounds.width, y = bounds.y + Math.floor(i / bounds.width);
      const at = (y * image.width + x) * 4;
      actual[i] = Number(source.rgba.every((value, channel) => value === image.rgba[at + channel]));
    }
    expect(actual).toEqual(digitMask(digits, source.font));
  };
  const beginRead = async () => {
    await openSaves(page, 'load');
    await expect.poll(async () => (await diagnostic(page)).controls
      .some(control => control.enabled && control.id === 'load-selected')).toBe(true);
    await loadSelected(page, false);
    await page.mouse.move(639, 479);
    await ready(page);
    expect((await inspectState(page)).presentation.runtime.sequence?.cues[0]).toMatchObject({ kind: 'light-enter', frame: 0 });
  };
  const finishLight = async () => {
    for (let i = 0; i < 34; i++) await step(1);
    expect((await inspectState(page)).presentation.runtime.sequence?.cues[0]).toMatchObject({ kind: 'light-enter', frame: 33 });
    await step(99);
    expect((await inspectState(page)).presentation.runtime.sequence?.cues[0]).toMatchObject({ kind: 'light-enter', frame: 33 });
    await step(1);
    expect((await inspectState(page)).presentation.runtime.sequence).toBeFalsy();
  };

  // Establish a native slot and a known sample without injecting a counter.
  await beginRead();
  await finishLight();
  expect(await counter()).toMatchObject({ value: 1, frames: 0, elapsed: 0 });
  await setMapFps(page, true);
  await step(1000);
  for (let i = 0; i < 16; i++) await step(60);
  await step(40);
  expect(await counter()).toEqual({ value: 17, frames: 0, elapsed: 0, visible: true });
  await checkGlyphs('fps-17-before-reload', '17');
  for (let i = 0; i < 4; i++) await step(50);
  expect(await counter()).toEqual({ value: 17, frames: 4, elapsed: 200, visible: true });

  await beginRead();
  expect(await counter()).toEqual({ value: 17, frames: 4, elapsed: 200, visible: true });
  await checkGlyphs('fps-hidden-during-native-light', '');
  await finishLight();
  expect(await counter()).toEqual({ value: 17, frames: 5, elapsed: 334, visible: true });
  await checkGlyphs('fps-17-first-complete-map', '17');
  await step(1);
  expect(await counter()).toEqual({ value: 17, frames: 6, elapsed: 335, visible: true });
  await step(665);
  expect(await counter()).toEqual({ value: 7, frames: 0, elapsed: 0, visible: true });
  await checkGlyphs('fps-7-at-original-boundary', '7');

  // The list moves the sampling deadline without adding map redraws. The F
  // switch only controls the glyphs and the clock keeps running with F off.
  await step(80);
  await setMapFps(page, false);
  await openSaves(page, 'load');
  await step(786);
  expect(await counter()).toEqual({ value: 7, frames: 1, elapsed: 866, visible: false });
  await beginRead();
  await finishLight();
  expect(await counter()).toEqual({ value: 2, frames: 0, elapsed: 0, visible: false });
  await checkGlyphs('fps-hidden-at-original-boundary', '');
  await setMapFps(page, true);
  await checkGlyphs('fps-hidden-on-enable-frame', '');
  await step(1);
  await checkGlyphs('fps-2-after-enabling-display', '2');
  expect((await diagnostic(page)).snapshot).toMatchObject({ mapId: 'social', tileId: 97, turn: 57 });
  expect(errors).toEqual([]);
});
