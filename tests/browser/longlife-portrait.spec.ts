// Browser plugin not available: real keyboard/menu input in the repository
// Playwright harness. Original BMP masks and HUD colours are read independently.
import { test, expect, type Page, type TestInfo } from './reference';
import { readFileSync } from '../support/resources';
import { control, create, diagnostic, freeze, importScenario, loadSelected, open, openSaves, ready } from './helpers';
import { png, type Pixels } from './images';

test.use({ viewport: { width: 640, height: 480 } });
const manifest = JSON.parse(readFileSync('assets/manifest.json', 'utf8'));
const characters = JSON.parse(readFileSync('tests/fixtures/original-native-overview-gdi.json', 'utf8')).characters;
function indexedBmp(id: string): { width: number; height: number; indices: number[]; palette: number[][] } {
  const hash = manifest.resources[id].sha256;
  const bytes = readFileSync(manifest.objects.find((row: { sha256: string }) => row.sha256 === hash).path);
  expect(bytes.toString('ascii', 0, 2)).toBe('BM');
  expect(bytes.readUInt16LE(28)).toBe(8); expect(bytes.readUInt32LE(30)).toBe(0);
  const width = bytes.readInt32LE(18), height = bytes.readInt32LE(22), start = bytes.readUInt32LE(10);
  const stride = (width + 3) & ~3, paletteAt = 14 + bytes.readUInt32LE(14);
  return { width, height,
    indices: Array.from({ length: width * height }, (_, i) => bytes[start + (height - 1 - Math.floor(i / width)) * stride + i % width]!),
    palette: Array.from({ length: 256 }, (_, i) => [bytes[paletteAt + i * 4 + 2]!, bytes[paletteAt + i * 4 + 1]!, bytes[paletteAt + i * 4]!]),
  };
}
interface Point { x: number; y: number; rgb: number[] }
function facebackPoints(snapshot: Record<string, unknown>): Point[] {
  const life = snapshot.life as { stage: number; profession: number };
  const player = snapshot.player as { sex: string };
  const character = (player.sex === 'female' ? 31 : 0) + life.stage + Math.max(0, life.profession);
  const back = indexedBmp('install/bmp/faceback.bmp'), hud = indexedBmp('install/bmp/pm06a012.bmp');
  const face = indexedBmp(characters[character].face), palette = indexedBmp('install/bmp/pm06a010.bmp').palette;
  const result: Point[] = [];
  for (let y = 0; y < back.height; y++) for (let x = 0; x < back.width; x++) {
    // 00408BD0 draws the opaque backing before the keyed right HUD. The
    // portrait has already been blitted into that HUD at (29,35).
    if (hud.indices[(y + 34) * hud.width + x + 29] !== 1) continue;
    if (y >= 1 && y - 1 < face.height && x < face.width && face.indices[(y - 1) * face.width + x] !== 1) continue;
    result.push({ x: 541 + x, y: 34 + y, rgb: palette[back.indices[y * back.width + x]!]! });
  }
  expect(result.length).toBeGreaterThanOrEqual(1280);
  expect(result.length).toBeLessThanOrEqual(2562);
  return result;
}
function mismatches(image: Pixels, points: Point[]): number {
  expect([image.width, image.height]).toEqual([640, 480]);
  return points.filter(({ x, y, rgb }) => rgb.some((value, channel) => image.rgba[(y * 640 + x) * 4 + channel] !== value)).length;
}
async function cheat(page: Page, code: string): Promise<void> {
  await page.locator('#game-canvas').focus();
  for (const letter of code) {
    await page.keyboard.down(letter); await ready(page);
    await page.keyboard.up(letter); await ready(page);
  }
  await page.mouse.move(639, 479); await ready(page);
}
async function screenshot(page: Page, info: TestInfo, name: string): Promise<Pixels> {
  return png(await page.locator('#game-canvas').screenshot({ path: info.outputPath(name + '.png') }));
}

for (const scenario of ['map-seed-1', 'map-desert']) {
  test(`longlife shows its original portrait backing and retains the selector through native load on ${scenario}`, async ({ page }, info) => {
    test.setTimeout(240_000);
    const errors = await open(page);
    page.on('console', message => { if (message.type() === 'error') errors.push(message.text()); });
    await freeze(page); await importScenario(page, scenario); await page.mouse.move(639, 479); await ready(page);
    const expected = 'webgpu';
    await expect(page.locator('#game-canvas')).toHaveAttribute('data-renderer', expected);
    const actual = await page.locator('#game-canvas').getAttribute('data-renderer');
    await info.attach('verified-renderer', { body: JSON.stringify({ expected, actual }), contentType: 'application/json' });
    const before = await diagnostic(page), points = facebackPoints(before.snapshot);
    const disabled = await screenshot(page, info, 'longlife-disabled');
    expect(mismatches(disabled, points)).toBeGreaterThan(1000);
    await cheat(page, 'longlife');
    const enabled = await screenshot(page, info, 'longlife-enabled');
    expect(mismatches(enabled, points), 'all exposed source backing pixels use the original shared HUD palette').toBe(0);
    expect((await diagnostic(page)).snapshot.cheatMode).toBe(2);
    expect((await diagnostic(page)).snapshot.turn).toBe(before.snapshot.turn);

    await openSaves(page, 'load'); await loadSelected(page); await page.mouse.move(639, 479); await ready(page);
    expect((await diagnostic(page)).snapshot.cheatMode).toBe(2);
    expect(mismatches(await screenshot(page, info, 'longlife-after-native-load'), points)).toBe(0);

    await cheat(page, 'workstar');
    expect((await diagnostic(page)).snapshot.cheatMode).toBe(0);
    const replaced = await screenshot(page, info, 'longlife-replaced-by-workstar');
    expect(mismatches(replaced, points), 'replacing the single cheat selector removes the backing').toBeGreaterThan(1000);
    if (scenario === 'map-seed-1') {
      await cheat(page, 'longlife');
      await control(page, '系统操作'); await control(page, '离开游戏'); await control(page, '确定离开游戏');
      await create(page); await freeze(page);
      expect((await diagnostic(page)).snapshot.cheatMode).toBeNull();
      expect(mismatches(await screenshot(page, info, 'longlife-cleared-for-new-life'), facebackPoints((await diagnostic(page)).snapshot))).toBeGreaterThan(1000);
    }
    await info.attach('original-faceback-pixels', { body: JSON.stringify({ scenario, pixels: points.length, enabledMismatches: 0, loadMismatches: 0 }), contentType: 'application/json' });
    expect(errors).toEqual([]);
  });
}
