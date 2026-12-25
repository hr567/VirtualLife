// Compare BMP and font bytes with the recorded GDI index conversions.
import { test, expect, type Page } from './reference';
import { readFileSync, sourcePath } from '../support/resources';
import { png, differingPixels, type Pixels } from './images';
import { control, diagnostic, freeze, inspectState, open, ready } from './helpers';

interface Graphic { resource: string; x: number; y: number; width: number; height: number; frameHeight?: number; transparent: number | null; bloodType?: string; index?: number }
interface Creator {
  background: Graphic; buttons: (Graphic & { id: string })[]; blood: Graphic[]; zodiac: Graphic[];
  gdiIndexMaps: Record<string, [number, number][]>;
  gdiObservation: { targetPalette: number[]; images: Record<string, { sourceSha256: string }> };
  defaultName: string;
}
interface Manifest { resources: Record<string, { sha256: string }>; objects: { sha256: string; path: string }[] }
const manifest = JSON.parse(readFileSync('assets/manifest.json', 'utf8')) as Manifest;
const metadata = JSON.parse(readFileSync('assets/catalog/native-profile.json', 'utf8')) as Creator;
const shell = JSON.parse(readFileSync('assets/catalog/native-shell.json', 'utf8'));
function bytes(resource: string): Buffer {
  const hash = manifest.resources[resource]!.sha256;
  const object = manifest.objects.find(object => object.sha256 === hash);
  if (!object) throw new Error(`Missing original creator resource: ${resource}`);
  return readFileSync(object.path);
}
function draw(target: Pixels, graphic: Graphic, frame = 0, mappings = metadata.gdiIndexMaps): void {
  const source = bytes(graphic.resource), width = source.readInt32LE(18), signedHeight = source.readInt32LE(22);
  expect(source.readUInt16LE(28)).toBe(8); expect(source.readUInt32LE(30)).toBe(0);
  const height = Math.abs(signedHeight), stride = Math.ceil(width / 4) * 4, start = source.readUInt32LE(10);
  const map = new Map<number,number>(mappings[graphic.resource] ?? []), palette = metadata.gdiObservation.targetPalette;
  for (let y = 0; y < (graphic.frameHeight ?? graphic.height); y++) for (let x = 0; x < width; x++) {
    const sy = y + frame * (graphic.frameHeight ?? graphic.height);
    const raw = source[start + (signedHeight > 0 ? height - 1 - sy : sy) * stride + x]!;
    const index = map.get(raw) ?? raw;
    if (index === graphic.transparent) continue;
    const to = ((y + graphic.y) * target.width + x + graphic.x) * 4;
    target.rgba.set([palette[index * 4]!, palette[index * 4 + 1]!, palette[index * 4 + 2]!, 255], to);
  }
}
function cursor(target: Pixels, x: number, y: number, frame: number): Pixels {
  const image={...target,rgba:target.rgba.slice()};
  draw(image,{...shell.cursors.profile,x,y,frameHeight:24},frame,shell.gdi.profileCursor.indexMaps);
  return image;
}
const gb2312 = new Map<string, number>();
const decoder = new TextDecoder('gbk');
for (let high = 0xa1; high <= 0xf7; high++) for (let low = 0xa1; low <= 0xfe; low++) {
  const ch = decoder.decode(Uint8Array.of(high, low));
  if (ch !== '\ufffd') gb2312.set(ch, ((high - 0xa1) * 94 + low - 0xa1) * 32);
}
function label(target: Pixels, value: string, x: number, y: number): void {
  const ascii = bytes('install/font/ascfont.16'), chinese = bytes('install/font/stdfont.16');
  const palette = metadata.gdiObservation.targetPalette, color = palette.slice(31 * 4, 31 * 4 + 4);
  for (const ch of value) {
    const wide = ch.codePointAt(0)! >= 128, font = wide ? chinese : ascii;
    const start = wide ? gb2312.get(ch) : ch.codePointAt(0)! * 16;
    if (start === undefined) throw new Error(`Missing original font glyph ${ch}`);
    for (let gy = 0; gy < 16; gy++) for (let gx = 0; gx < (wide ? 16 : 8); gx++) {
      if (font[start + gy * (wide ? 2 : 1) + (gx >> 3)]! & (128 >> (gx & 7))) target.rgba.set(color, ((y + gy) * target.width + x + gx) * 4);
    }
    x += wide ? 16 : 8;
  }
}
function expected(name: string, overrides: Record<string, number> = {}, blood = 'A', zodiacIndex = 9, month = 1, day = 1): Pixels {
  const image: Pixels = { width: 640, height: 480, rgba: new Uint8Array(640 * 480 * 4) };
  draw(image, metadata.background);
  for (const button of metadata.buttons) draw(image, button, overrides[button.id] ?? (button.id === 'male' ? 2 : 0));
  draw(image, metadata.zodiac[zodiacIndex]!);
  draw(image, metadata.blood.find(row => row.bloodType === blood)!);
  label(image, String(month), 296, 135); label(image, String(day), 296, 184);
  const byteLength = [...name].reduce((sum, ch) => sum + (ch.codePointAt(0)! < 128 ? 1 : 2), 0);
  label(image, name, 92 + (11 - byteLength) * 4, 128);
  return image;
}
function region(image: Pixels, x: number, y: number, width: number, height: number): Pixels {
  const rgba = new Uint8Array(width * height * 4);
  for (let row = 0; row < height; row++) rgba.set(image.rgba.subarray(((y + row) * image.width + x) * 4, ((y + row) * image.width + x + width) * 4), row * width * 4);
  return { width, height, rgba };
}
async function frames(page: Page): Promise<void> {
  await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
}
async function canvas(page: Page): Promise<Pixels> { await frames(page); return png(await page.locator('#game-canvas').screenshot()); }
async function creator(page: Page): Promise<void> { await control(page, '开始新游戏'); await freeze(page); await ready(page); await page.mouse.move(5.5, 5.5); await frames(page); }
async function advance(page: Page, frameMs: number): Promise<void> {
  await page.evaluate(frameMs => window.__virtualLifeBevy!.input!({ frameMs }), frameMs);
  await ready(page);
}

type Region = Pick<Graphic, 'x' | 'y' | 'width' | 'height'>;

async function captureProfileRegions(page: Page, regions: Region[], submit: () => Promise<void>, skipBlack = false): Promise<Pixels[]> {
  const first = await page.evaluateHandle(({ regions, skipBlack }) => {
    const prototype = window.__gpuFrames;
    const put = prototype.submit;
    const submission = { samples: [] as number[][], restore: () => { prototype.submit = put; } };
    prototype.submit = function (data: ImageData, ...args: number[]) {
      if (!submission.samples.length && data.width === 640 && data.height === 480
          && (!skipBlack || data.data.some((value, index) => index % 4 !== 3 && value !== 0))) {
        submission.samples = regions.map(rect => Array.from({ length: rect.height }, (_, row) => {
          const offset = ((rect.y + row) * data.width + rect.x) * 4;
          return Array.from(data.data.subarray(offset, offset + rect.width * 4));
        }).flat());
      }
      Reflect.apply(put, this, [data, ...args]);
    };
    return submission;
  }, { regions, skipBlack });
  try {
    await submit();
    await expect.poll(() => first.evaluate(frame => frame.samples.length)).toBe(regions.length);
    const samples = await first.evaluate(frame => frame.samples);
    return regions.map((rect, index) => ({ ...rect, rgba: Uint8Array.from(samples[index]!) }));
  } finally {
    await first.evaluate(frame => frame.restore());
    await first.dispose();
  }
}

function differencesOutsideCursor(actual: Pixels, art: Pixels, rect: Region, x: number, y: number): number {
  const target = region(art, rect.x, rect.y, rect.width, rect.height);
  const samples = { ...actual, rgba: actual.rgba.slice() };
  for (let row = 0; row < rect.height; row++) for (let col = 0; col < rect.width; col++) {
    if (rect.x + col >= x && rect.x + col < x + 24 && rect.y + row >= y && rect.y + row < y + 24) {
      const offset = (row * rect.width + col) * 4;
      samples.rgba.set(target.rgba.subarray(offset, offset + 4), offset);
    }
  }
  return differingPixels(samples, target);
}

test.describe('creator asset loading', () => {
  test.use({ serviceWorkers: 'block' });

  test('the creator retains the complete menu until its background is ready', async ({ page }) => {
    await page.setViewportSize({ width: 640, height: 480 });
    const background = manifest.objects.find(object => object.sha256 === manifest.resources[metadata.background.resource]!.sha256)!;
    const match = (url: URL) => url.pathname.endsWith(`/${background.path}`);
    let requested = false;
    let release!: () => void;
    const gate = new Promise<void>(resolve => { release = resolve; });
    await page.route(match, async route => {
      requested = true;
      await gate;
      await route.fulfill({ path: sourcePath(background.path) });
    });

    try {
      const errors = await open(page);
      await freeze(page);
      await page.mouse.move(310, 154);
      await page.mouse.down();
      await ready(page);
      const menu = await canvas(page);
      await page.mouse.up();
      await expect.poll(async () => (await diagnostic(page)).screen).toBe('Profile');
      await expect.poll(() => requested).toBe(true);
      expect((await diagnostic(page)).loading).toBe(true);

      const waiting = png(await page.locator('#game-canvas').screenshot({
        style: '#notification { visibility: hidden; }',
      }));
      expect(differingPixels(waiting, menu)).toBe(0);

      release();
      await ready(page);
      expect((await diagnostic(page)).controls.some(c => c.label === '姓名' && c.enabled)).toBe(true);
      expect(differingPixels(await canvas(page), waiting)).toBeGreaterThan(100_000);
      expect(errors).toEqual([]);
    } finally {
      release();
      await page.unroute(match);
    }
  });
});

test('name dialog pauses the character animation until editing is complete', async ({ page }, info) => {
  await page.setViewportSize({ width: 640, height: 480 });
  const errors = await open(page); await creator(page);
  const actor = async () => region(await canvas(page), 15, 151, 159, 200);
  await advance(page, 1);
  const beforeDialog = await actor();
  const clock = async () => (await inspectState(page)).presentation.runtime.animations['profile-actor-0'];
  const beforeClock = await clock();
  await control(page, '姓名');
  const input = page.getByRole('textbox', { name: '角色姓名' });
  await expect(input).toBeFocused();
  await input.fill('复核姓名');
  for (let iteration = 0; iteration < 3; iteration++) {
    await advance(page, 201);
    expect(await clock()).toEqual(beforeClock);
    expect(differingPixels(await actor(), beforeDialog)).toBe(0);
  }
  await page.locator('#game-canvas').screenshot({ path: info.outputPath('paused-name-dialog.png') });

  await input.press('Enter');
  await expect(input).toHaveCount(0);
  expect(differingPixels(await actor(), beforeDialog)).toBe(0);
  expect(await clock()).toEqual(beforeClock);
  await advance(page, 101);
  expect(differingPixels(await actor(), beforeDialog)).toBeGreaterThan(0);
  expect(errors).toEqual([]);
});

test('cancelling composition in the name dialog leaves the next edit usable', async ({ page }) => {
  const errors = await open(page); await creator(page);
  const input = page.getByRole('textbox', { name: '角色姓名' });
  await control(page, '姓名');
  await input.dispatchEvent('compositionstart');
  // Exercise cancellation on browsers that discard a pending composition
  // when its editor disappears without delivering compositionend.
  await control(page, '取消');
  await expect(input).toHaveCount(0);

  await control(page, '姓名');
  await input.fill('重新命名');
  await input.press('Enter');
  await expect(input).toHaveCount(0);
  await control(page, '确定');
  expect((await diagnostic(page)).snapshot.player).toMatchObject({ name: '重新命名' });
  expect(errors).toEqual([]);
});

test('creator confirmation and return are driven by the canvas buttons', async ({ page }) => {
  const errors = await open(page); await creator(page);
  await page.locator('#game-canvas').focus();
  const before = await canvas(page);
  for (const key of ['Enter', 'Escape']) {
    await page.keyboard.down(key);
    try {
      await ready(page);
      expect((await diagnostic(page)).screen).toBe('Profile');
      expect(differingPixels(await canvas(page), before)).toBe(0);
    } finally {
      await page.keyboard.up(key);
    }
  }
  await control(page, '返回');
  expect((await diagnostic(page)).screen).toBe('Menu');
  await creator(page);
  await control(page, '姓名');
  const input = page.getByRole('textbox', { name: '角色姓名' });
  await input.fill('建角复核');
  await input.press('Enter');
  await expect(input).toHaveCount(0);
  expect((await diagnostic(page)).screen).toBe('Profile');
  await control(page, '确定');
  expect((await diagnostic(page)).snapshot.player).toMatchObject({ name: '建角复核' });
  expect(errors).toEqual([]);
});

test('original creator BMP palette, button states, zodiac, blood image and bitmap font match source pixels', async ({ page }, info) => {
  await page.setViewportSize({ width: 640, height: 480 });
  const errors = await open(page); await creator(page);
  expect(metadata.buttons).toHaveLength(9); expect(metadata.zodiac).toHaveLength(12); expect(metadata.blood).toHaveLength(4);
  const reference = expected(metadata.defaultName), first = await canvas(page);
  // Exclude the genuinely animated actor and two animated confirm/cancel
  // objects. All remaining sampled areas use an independent indexed oracle.
  for (const [x, y, width, height] of [[0, 0, 640, 90], [220, 90, 420, 192], [139, 91, 82, 26], [92, 128, 88, 16], [280, 282, 250, 98], [0, 380, 470, 100]]) {
    expect(Math.min(...[0,1].map(frame=>differingPixels(region(first, x!, y!, width!, height!), region(cursor(reference,5,5,frame), x!, y!, width!, height!)))), `original creator rectangle ${x},${y}`).toBe(0);
  }
  for (const [pressed, frame] of [[false, 1], [true, 2]] as const) {
    await page.mouse.move(150.5, 100.5); if (pressed) await page.mouse.down();
    const actual = await canvas(page), hovered = expected(metadata.defaultName, { name: frame });
    expect(Math.min(...[0,1].map(cursorFrame=>differingPixels(region(actual, 139, 91, 82, 26), region(cursor(hovered,150,100,cursorFrame), 139, 91, 82, 26))))).toBe(0);
  }
  await page.mouse.up(); await frames(page);
  const input = page.getByRole('textbox', { name: '角色姓名' });
  await expect(input).toHaveValue(''); await input.fill('原版回归'); await input.press('Enter');
  await expect(input).toHaveCount(0);
  await page.mouse.move(5.5, 5.5); await frames(page);
  expect(differingPixels(region(await canvas(page), 92, 128, 88, 16), region(expected('原版回归'), 92, 128, 88, 16))).toBe(0);
  await page.locator('#game-canvas').screenshot({ path: info.outputPath('original-creator-bmp-font-and-controls.png') });
  expect(errors).toEqual([]);
});

test('original creator calendar wraps, keeps February 31, cycles A AB B O, accepts IME and resets on reentry', async ({ page }, info) => {
  await page.setViewportSize({ width: 640, height: 480 });
  const errors = await open(page); await creator(page);
  await control(page, '上一日期'); // January 1 -> January 31.
  await control(page, '下一月份'); // Original month handler leaves day 31.
  await control(page, '下一血型'); await control(page, '下一血型'); // A -> AB -> B.
  await control(page, '女性');
  await control(page, '姓名'); await page.getByRole('textbox', { name: '角色姓名' }).fill('原版回归');await page.getByRole('textbox', { name: '角色姓名' }).press('Enter');
  await page.mouse.move(5.5, 5.5); await advance(page, 1); await frames(page);
  const reference = expected('原版回归', { male: 0, female: 2 }, 'B', 11, 2, 31), image = await canvas(page);
  for (const [x, y, width, height] of [[220, 90, 420, 192], [280, 282, 250, 98], [120, 391, 41, 42]]) {
    expect(differingPixels(region(image, x!, y!, width!, height!), region(reference, x!, y!, width!, height!))).toBe(0);
  }
  await page.locator('#game-canvas').screenshot({ path: info.outputPath('original-creator-female-february31-bloodB.png') });
  await control(page, '确定'); await ready(page);
  expect((await diagnostic(page)).screen).toBe('Game');
  expect((await diagnostic(page)).snapshot.player).toMatchObject({ name: '原版回归', sex: 'female', birthMonth: 2, birthDay: 31, bloodType: 'B' });
  await page.reload();await ready(page);
  await creator(page); const reset = await canvas(page), defaults = expected(metadata.defaultName);
  for (const [x, y, width, height] of [[220, 90, 420, 192], [280, 282, 250, 98], [120, 391, 41, 42], [92, 128, 88, 16]]) {
    expect(differingPixels(region(reset, x!, y!, width!, height!), region(defaults, x!, y!, width!, height!))).toBe(0);
  }
  expect(errors).toEqual([]);
});

test('creator field release shows the current selection and new value on its first frame', async ({ page }) => {
  await page.setViewportSize({ width: 640, height: 480 });
  const errors = await open(page);
  await creator(page);
  const scenarios = [
    ['female', { sex: 'female' }], ['male', { sex: 'male' }],
    ['month-next', { birthMonth: 2 }], ['month-previous', { birthMonth: 1 }],
    ['day-next', { birthDay: 2 }], ['day-previous', { birthDay: 1 }],
    ['blood-previous', { bloodType: 'O' }], ['blood-next', { bloodType: 'A' }],
  ] as const;
  let profile = { sex: 'male', birthMonth: 1, birthDay: 1, bloodType: 'A' };
  for (const [id, change] of scenarios) {
    profile = { ...profile, ...change };
    const button = metadata.buttons.find(button => button.id === id)!;
    const x = button.x + Math.floor(button.width / 2);
    const y = button.y + Math.floor(button.frameHeight! / 2);
    const sexChange = 'sex' in change;
    const strips = sexChange ? metadata.buttons.filter(button => ['male', 'female'].includes(button.id)) : [button];
    const regions = strips.map(strip => {
      const top = strip.id === 'male' ? 351 : strip.y;
      return { x: strip.x, y: top, width: strip.width, height: strip.y + strip.frameHeight! - top };
    });
    if ('birthMonth' in change) regions.push({ x: 296, y: 135, width: 16, height: 16 });
    if ('birthDay' in change) regions.push({ x: 296, y: 184, width: 16, height: 16 });
    if ('bloodType' in change) regions.push(metadata.blood.find(graphic => graphic.bloodType === change.bloodType)!);
    if (sexChange) regions.push({ x: 15, y: 151, width: 159, height: 197 });

    await page.mouse.move(x + 0.5, y + 0.5);
    await page.mouse.down();
    await frames(page);
    const oldActor = sexChange ? region(await canvas(page), 15, 151, 159, 197) : undefined;
    const samples = await captureProfileRegions(page, regions, () => page.mouse.up());
    const buttonFrames: Record<string, number> = { male: 0, female: 0, [profile.sex]: 2 };
    if (!sexChange) buttonFrames[id] = 1;
    const art = expected(metadata.defaultName, buttonFrames, profile.bloodType, 9, profile.birthMonth, profile.birthDay);
    for (const [index, rect] of regions.entries()) {
      const actual = samples[index]!;
      if (sexChange && index === regions.length - 1) {
        expect(differingPixels(actual, oldActor!)).toBeGreaterThan(0);
        expect(differingPixels(actual, region(await canvas(page), rect.x, rect.y, rect.width, rect.height))).toBe(0);
        continue;
      }
      expect(differencesOutsideCursor(actual, art, rect, x, y), `${id} at ${rect.x},${rect.y}`).toBe(0);
    }
    expect((await inspectState(page)).presentation.profile).toMatchObject(profile);
  }
  expect(errors).toEqual([]);
});

test.describe('creator sex button audio', () => {
  async function poll(page: Page, elapsed = 1) {
    await frames(page);
    await advance(page, elapsed);
    const { runtime } = JSON.parse((await inspectState(page)).presentationJson) as {
      runtime: { one_shots: { id: string; resource_id: string; restart_serial: number }[] };
    };
    return {
      hover: runtime.one_shots.find(sound => sound.id === 'ui-profile-hover'),
      click: runtime.one_shots.find(sound => sound.id === 'ui-profile-click'),
    };
  }

  for (const [sex, y] of [['male', 369], ['female', 412]] as const) {
    test(`reselecting the settled ${sex} control stays silent`, async ({ page }) => {
      await page.setViewportSize({ width: 640, height: 480 });
      const errors = await open(page);
      await creator(page);
      if (sex === 'female') await control(page, '女性');
      await page.mouse.move(530, 355);
      const silent = { hover: undefined, click: undefined };
      await poll(page);
      expect(await poll(page, 800)).toEqual(silent);
      await page.mouse.move(140, y);
      expect(await poll(page)).toEqual(silent);
      await page.mouse.down();
      expect(await poll(page)).toEqual(silent);
      await page.mouse.up();
      expect(await poll(page)).toEqual(silent);
      expect((await inspectState(page)).presentation.profile.sex).toBe(sex);
      expect(errors).toEqual([]);
    });

    for (const settled of [false, true]) {
      test(`${sex} selection keeps ${settled ? 'settled' : 'fresh'} hover flags after locking`, async ({ page }) => {
        await page.setViewportSize({ width: 640, height: 480 });
        const errors = await open(page);
        await creator(page);
        if (sex === 'male') await control(page, '女性');
        await page.mouse.move(530, 355);
        await poll(page, 75);
        await poll(page, 75);
        await page.mouse.move(140, y);
        const first = (await poll(page)).hover;
        expect(first?.resource_id).toBe('install/wav/btnmove.wav');
        if (settled) await poll(page);
        await page.mouse.down();
        expect((await poll(page)).hover?.restart_serial).toBe(first?.restart_serial);
        await page.mouse.up();
        const release = await poll(page);
        expect(release.click?.resource_id).toBe('install/wav/btndown.wav');
        expect(release.hover?.restart_serial).toBe(first?.restart_serial);
        await page.mouse.move(530, 355);
        expect((await poll(page)).hover?.restart_serial).toBe(first?.restart_serial);
        const tail = (await poll(page, 75)).hover;
        if (settled) expect(tail).toBeUndefined();
        else {
          expect(tail?.resource_id).toBe('install/wav/btnmove.wav');
          expect(tail?.restart_serial).not.toBe(first?.restart_serial);
          expect((await poll(page)).hover?.restart_serial).toBe(tail?.restart_serial);
          await control(page, '姓名');
          await expect(page.getByRole('textbox', { name: '角色姓名' })).toBeVisible();
          await poll(page);
          expect((await poll(page, 75)).hover).toBeUndefined();
        }
        expect((await inspectState(page)).presentation.profile.sex).toBe(sex);
        expect(errors).toEqual([]);
      });
    }
  }
});

test.describe('creator date arrow shared edge', () => {
  for (const [part, y, invalidDay] of [['month', 143, false], ['day', 193, false], ['day', 193, true]] as const) {
    test(`${part} applies both arrows in order${invalidDay ? ' from February 31' : ''}`, async ({ page }) => {
      await page.setViewportSize({ width: 640, height: 480 });
      const errors = await open(page);
      await creator(page);
      await advance(page, 800);
      if (invalidDay) {
        await control(page, '上一日期');
        await advance(page, 1);
        await control(page, '下一月份');
        await advance(page, 1);
      }
      const before = await inspectState(page);
      if (invalidDay) expect(before.presentation.profile).toMatchObject({ birthMonth: 2, birthDay: 31 });
      const clickCue = (state: typeof before) => {
        const { runtime } = JSON.parse(state.presentationJson);
        return runtime.one_shots.filter((sound: { id: string }) => sound.id === 'ui-profile-click');
      };
      const oldCue = clickCue(before);
      const clickedBefore = before.presentation.profile._uiClickSerial as number;
      const regions = [
        { x: 344, y: y - 18, width: 21, height: 36 },
        { x: 296, y: part === 'month' ? 135 : 184, width: 16, height: 16 },
      ];
      await page.mouse.move(354.5, y + 0.5);
      await page.mouse.down();
      await frames(page);
      await page.mouse.up();
      await ready(page);
      const rendered = await canvas(page);
      const month = invalidDay ? 2 : 1;
      const day = invalidDay ? 29 : 1;
      const art = expected(metadata.defaultName, {}, 'A', 9, month, day);
      for (const rect of regions) {
        const actual = region(rendered, rect.x, rect.y, rect.width, rect.height);
        expect(differencesOutsideCursor(actual, art, rect, 354, y)).toBe(0);
      }
      await advance(page, 1);
      const after = await inspectState(page);
      expect(after.presentation.profile).toMatchObject({ birthMonth: month, birthDay: day, _uiClickSerial: clickedBefore + 2 });
      expect(clickCue(after)).toHaveLength(1);
      if (invalidDay) expect(clickCue(after)[0].restart_serial).toBe(oldCue[0].restart_serial);
      expect(errors).toEqual([]);
    });
  }
});

test.describe('creator first buffered mouse poll', () => {
  test.use({ serviceWorkers: 'block' });
  for (const [kind, sampleX, y] of [
    ['female', 160, 392], ['month', 364, 126], ['replaced release', 364, 126], ['held', 364, 126],
    ['name', 150, 100], ['confirm', 510, 446], ['return', 575, 446],
  ] as const) {
    test(`uses the ${kind} record on the first ready frame`, async ({ page }) => {
      await page.setViewportSize({ width: 640, height: 480 });
      const actor = 'install/ani/pm0317.flc';
      const object = manifest.objects.find(object => object.sha256 === manifest.resources[actor]!.sha256)!;
      const match = (url: URL) => url.pathname.endsWith(`/${object.path}`);
      let requested = false;
      let allow!: () => void;
      const gate = new Promise<void>(resolve => allow = resolve);
      await page.route(match, async route => {
        requested = true;
        await gate;
        await route.fulfill({ path: sourcePath(object.path) });
      });
      try {
        const errors = await open(page);
        await freeze(page);
        await control(page, '开始新游戏', false);
        await expect.poll(() => requested).toBe(true);
        expect(await diagnostic(page)).toMatchObject({ screen: 'Profile', loading: true });
        const female = kind === 'female';
        let x: number = sampleX;
        await page.mouse.move(x + 0.5, y + 0.5);
        await page.mouse.down();
        await frames(page);
        if (kind !== 'held') {
          await page.mouse.up();
          await frames(page);
        }
        if (kind === 'replaced release') {
          x--;
          await page.mouse.move(x + 0.5, y + 0.5);
          await frames(page);
        }
        if (kind === 'confirm' || kind === 'return') {
          allow();
          await expect.poll(async () => (await diagnostic(page)).screen).toBe(kind === 'confirm' ? 'Game' : 'Menu');
          await ready(page);
          if (kind === 'confirm') expect((await diagnostic(page)).snapshot.player).toMatchObject({ name: '丁马克' });
          expect(errors).toEqual([]);
          return;
        }
        const regions = female ? [{ x: 120, y: 351, width: 41, height: 82 }]
          : kind === 'name' ? [{ x: 139, y: 91, width: 82, height: 26 }]
          : [{ x: 344, y: 125, width: 21, height: 18 }, { x: 296, y: 135, width: 16, height: 16 }];
        const samples = await captureProfileRegions(page, regions, async () => {
          allow();
          await ready(page);
        }, true);
        const month = kind === 'month' ? 2 : 1;
        const buttonFrames: Record<string, number> = female ? { male: 0, female: 2 }
          : kind === 'name' ? { name: 2 } : { 'month-next': kind === 'held' ? 2 : 1 };
        const art = expected(metadata.defaultName, buttonFrames, 'A', 9, month);
        for (const [index, rect] of regions.entries()) {
          expect(differencesOutsideCursor(samples[index]!, art, rect, x, y)).toBe(0);
        }
        const { presentation } = await inspectState(page);
        expect(presentation.profile).toMatchObject({ sex: female ? 'female' : 'male', birthMonth: month });
        if (kind === 'name') await expect(page.getByRole('textbox', { name: '角色姓名' })).toBeFocused();
        if (kind === 'held') {
          await page.mouse.move(530, 355);
          await page.mouse.up();
        }
        expect(errors).toEqual([]);
      } finally {
        allow();
        await page.unroute(match);
      }
    });
  }
});

test.beforeEach(async ({page}) => { await page.addInitScript({path:"tests/browser/gpu-probe.js"}); });
