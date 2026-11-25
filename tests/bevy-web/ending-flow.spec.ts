// Winning machine-code evidence re-encoded as a fresh save. This exercises the
// public ending UI; it is separate from the full-life probes' defeat routes.
import { test, expect, type Page } from '@playwright/test';
import { readFileSync } from 'node:fs';
import { noMidSave, control, diagnostic, freeze, importScenario, open, ready, scenario } from './helpers';
import { bmp, blit, differingPixels, png, type Pixels } from './images';

test.afterEach(async ({ page }, info) => {
  const expected = 'canvas2d';
  const canvas = page.locator('#game-canvas');
  await expect(canvas).toHaveAttribute('data-renderer', expected);
  await info.attach('verified-renderer', { body: JSON.stringify({ expected, actual: await canvas.getAttribute('data-renderer') }), contentType: 'application/json' });
});

interface Credits {
  clockMs: number; offset: number; speed: number; brightness: number;
  fadingIn: boolean; fadingOut: boolean; sPressed: boolean; sReleased: boolean;
}
interface EndingSnapshot {
  phase: string; life: { incarnation: number };
  pending: { kind: string; state: { phase: string; victory: boolean; credits?: Credits } } | null;
}
async function snapshot(page: Page): Promise<EndingSnapshot> {
  return (await diagnostic(page)).snapshot as unknown as EndingSnapshot;
}
async function phase(page: Page): Promise<string | undefined> {
  return (await snapshot(page)).pending?.state.phase;
}
async function frame(page: Page, milliseconds: number): Promise<void> {
  await ready(page);
  await page.evaluate(frameMs => window.__virtualLifeBevy!.input!({ frameMs }), milliseconds);
  await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
  await ready(page);
}
async function credits(page: Page): Promise<Credits> {
  const value = (await snapshot(page)).pending?.state.credits;
  expect(value, 'The real ending must have reached its credits state').toBeDefined();
  return value!;
}
function endImage(): Pixels {
  const manifest = JSON.parse(readFileSync('assets/manifest.json', 'utf8')) as {
    resources: Record<string, { sha256: string }>; objects: { sha256: string; path: string }[];
  };
  const hash = manifest.resources['cd/data/proepi/end.bmp']!.sha256;
  const object = manifest.objects.find(object => object.sha256 === hash);
  expect(object).toBeDefined();
  const image = bmp(readFileSync(object!.path));
  expect([image.width, image.height]).toEqual([200, 70]);
  const expected: Pixels = { width: 640, height: 480, rgba: new Uint8Array(640 * 480 * 4) };
  for (let alpha = 3; alpha < expected.rgba.length; alpha += 4) expected.rgba[alpha] = 255;
  blit(expected, image, (640 - image.width) / 2, (480 - image.height) / 2);
  return expected;
}

type EndSubmission = 'clear' | 'dark' | 'restored' | 'palette' | 'other';

async function observeEndSubmissions(page: Page, image: Pixels, exiting = false): Promise<() => Promise<EndSubmission[][]>> {
  const original = new Uint8Array(200 * 70 * 4);
  for (let row = 0; row < 70; row++) {
    const start = ((205 + row) * 640 + 220) * 4;
    original.set(image.rgba.subarray(start, start + 200 * 4), row * 200 * 4);
  }
  await page.evaluate(({ encoded, exiting }) => {
    const original = Uint8Array.from(atob(encoded), channel => channel.charCodeAt(0));
    // The final 00457050 write can leave nonzero channels only for 252..255.
    const dark = original.map((channel, i) => i % 4 === 3 ? channel : channel >= 252 ? channel - 249 : 0);
    const batches: EndSubmission[][] = [];
    let batch: EndSubmission[] | undefined;
    let step = 0;
    const record = (submission: EndSubmission) => {
      if (!batch) {
        batch = [];
        batches.push(batch);
        queueMicrotask(() => { batch = undefined; });
      }
      batch.push(submission);
    };
    const prototype = CanvasRenderingContext2D.prototype;
    const putImageData = prototype.putImageData;
    prototype.putImageData = function (data, ...args: number[]) {
      if (data.width === 200 && data.height === 70 && args[0] === 220 && args[1] === 205) {
        step++;
        const matches = data.data.every((value, i) => {
          const from = (exiting ? original : dark)[i]!;
          const to = exiting ? 0 : original[i]!;
          if (i % 4 === 3) return value === from;
          const approach = Math.ceil(Math.max(0, Math.abs(to - from) - 5) / 3);
          return value === (step > approach ? to : from + Math.sign(to - from) * 3 * step);
        });
        record(matches ? 'palette' : 'other');
      } else if (data.width === 640 && data.height === 480) {
        let isClear = true, isDark = true, isRestored = true;
        for (let y = 0; y < 480; y++) for (let x = 0; x < 640; x++) {
          const at = (y * 640 + x) * 4;
          const inside = x >= 220 && x < 420 && y >= 205 && y < 275;
          const source = ((y - 205) * 200 + x - 220) * 4;
          for (let channel = 0; channel < 4; channel++) {
            const value = data.data[at + channel];
            const background = channel === 3 ? 255 : 0;
            isClear &&= value === background;
            isDark &&= value === (inside ? dark[source + channel] : background);
            isRestored &&= value === (inside ? original[source + channel] : background);
          }
        }
        record(isClear ? 'clear' : isDark ? 'dark' : isRestored ? 'restored' : 'other');
      }
      Reflect.apply(putImageData, this, [data, ...args]);
    };
    Object.assign(window, { finishEndSubmissionCapture() {
      prototype.putImageData = putImageData;
      return batches;
    } });
  }, { encoded: Buffer.from(original).toString('base64'), exiting });
  return () => page.evaluate(() => (window as unknown as {
    finishEndSubmissionCapture(): EndSubmission[][];
  }).finishEndSubmissionCapture());
}

test('winning ending continues credits without mid-activity saving and reaches original end image and reincarnation through real inputs', async ({ page }, info) => {
  test.setTimeout(180_000);
  await page.setViewportSize({ width: 640, height: 480 });
  const fixture = JSON.parse(readFileSync(scenario('ending-win'), 'utf8')) as { format: string; version: number; payload: string };
  expect(fixture).toMatchObject({ format: 'virtual-life-bevy-save', version: 1 });
  expect(JSON.parse(fixture.payload)).toMatchObject({ format: 'virtual-life-bevy-save', version: 1 });
  const errors = await open(page); await freeze(page); await importScenario(page, 'ending-win');
  const initial = await snapshot(page);
  expect(initial.pending).toMatchObject({ kind: 'ending', state: { phase: 'summary', victory: true } });
  await frame(page, 1800);
  // The original applies its first post-fade palette on the next >150ms flash.
  await frame(page, 151);
  const summary = png(await page.locator('#game-canvas').screenshot({ path: info.outputPath('winning-summary.png') }));
  expect(summary.rgba.some((value, index) => index % 4 !== 3 && value > 0), 'The restored original summary background must be visible').toBe(true);
  await page.keyboard.press('Escape'); await frame(page, 1); await frame(page, 3000); await frame(page, 1501);
  await expect.poll(() => phase(page)).toBe('movie');
  await page.screenshot({ path: info.outputPath('winning-movie.png') });
  await page.keyboard.press('Escape'); await frame(page, 1);
  await expect.poll(() => phase(page)).toBe('credits');
  await frame(page, 2500);
  expect(await credits(page)).toMatchObject({ fadingIn: false, fadingOut: false, brightness: 224, speed: -1 });
  const beforeSpeed = await credits(page);
  await page.keyboard.down('s');
  await expect.poll(async () => (await credits(page)).sPressed).toBe(true);
  await frame(page, 51);
  expect(await credits(page)).toMatchObject({ speed: -40, offset: beforeSpeed.offset - 40 });
  const accelerated = png(await page.locator('#game-canvas').screenshot({ path: info.outputPath('winning-credits-first-title.png') }));
  let titlePixels = 0;
  const titleY = 60 + (await credits(page)).offset;
  for (let y = titleY; y < Math.min(titleY + 23, 420); y++) for (let x = 200; x < 440; x++) {
    const at = (y * accelerated.width + x) * 4;
    if (accelerated.rgba[at]! + accelerated.rgba[at + 1]! + accelerated.rgba[at + 2]! > 0) titlePixels++;
  }
  expect(titlePixels, 'The original VIRTUAL LIFE title must be visible after S accelerates the list').toBeGreaterThan(0);
  await page.keyboard.up('s');
  await expect.poll(async () => (await credits(page)).sReleased).toBe(true);
  await frame(page, 1); expect((await credits(page)).speed).toBe(-1);

  const saved = (await diagnostic(page)).snapshot;
  await noMidSave(page);
  expect((await diagnostic(page)).snapshot).toEqual(saved);
  await page.screenshot({ path: info.outputPath('winning-credits-restored.png') });

  await page.keyboard.press('Escape'); await frame(page, 1);
  expect(await credits(page)).toMatchObject({ fadingOut: true, brightness: 224 });
  await frame(page, 2500); expect(await credits(page)).toMatchObject({ fadingOut: true, brightness: 0 });
  const expectedEnd = endImage();
  const entered = await observeEndSubmissions(page, expectedEnd);
  await frame(page, 1); await expect.poll(() => phase(page)).toBe('endImage');
  expect((await entered()).flat()).toEqual(['clear', 'dark', ...Array(82).fill('palette'), 'restored']);
  const actual = png(await page.locator('#game-canvas').screenshot({ path: info.outputPath('original-centered-end-bmp.png') }));
  expect(differingPixels(actual, expectedEnd), 'The original 200×70 end BMP must be centered on the black 640×480 frame').toBe(0);
  for (const type of ['keydown', 'keyup']) {
    await page.locator('#game-canvas').evaluate((canvas, type) => {
      for (const [code, key] of [['Enter', 'Enter'], ['KeyQ', 'q']]) {
        canvas.dispatchEvent(new KeyboardEvent(type, { code, key, bubbles: true }));
      }
    }, type);
    await frame(page, 1);
    expect(await phase(page)).toBe('endImage');
  }
  const departed = await observeEndSubmissions(page, expectedEnd, true);
  await page.keyboard.down('Enter');
  try {
    await expect.poll(() => phase(page)).toBe('reincarnation');
    await ready(page);
  } finally {
    await page.keyboard.up('Enter');
  }
  expect((await departed()).flat()).toEqual([...Array(83).fill('palette'), 'clear', 'other']);
  await page.mouse.move(5, 5); await page.screenshot({ path: info.outputPath('original-reincarnation-choice.png') });
  await control(page, '再次轮回');
  await expect.poll(async () => (await snapshot(page)).life.incarnation).toBe(initial.life.incarnation + 1);
  expect(await snapshot(page)).toMatchObject({ phase: 'playing', pending: null });
  expect(errors).toEqual([]);
});

test('ending the winning life returns to the menu without overwriting the preserved legacy source', async ({ page }, info) => {
  test.setTimeout(180_000);
  await page.setViewportSize({ width: 640, height: 480 });
  const errors = await open(page); await freeze(page); await importScenario(page, 'ending-win');
  const originalPayload = JSON.parse(readFileSync(scenario('ending-win'), 'utf8')).payload as string;
  const initial = await snapshot(page);
  expect(initial.pending).toMatchObject({ kind: 'ending', state: { phase: 'summary', victory: true } });
  await frame(page, 1800); await frame(page, 151);
  await page.keyboard.press('Escape'); await frame(page, 1); await frame(page, 3000); await frame(page, 1501);
  await expect.poll(() => phase(page)).toBe('movie');
  await page.keyboard.press('Escape'); await frame(page, 1);
  await expect.poll(() => phase(page)).toBe('credits');
  await frame(page, 2500);
  expect(await credits(page)).toMatchObject({ fadingIn: false, fadingOut: false, brightness: 224 });
  await page.keyboard.press('Escape'); await frame(page, 1);
  expect((await credits(page)).fadingOut).toBe(true);
  // 00452D90 reads the held right button. Hold it before the end image exists,
  // at the canvas boundary, so no new press edge can trigger its continuation.
  await page.mouse.move(0, 0); await page.mouse.down({ button: 'right' });
  expect(await phase(page)).toBe('credits');
  await frame(page, 2500); await frame(page, 1);
  await expect.poll(() => phase(page)).toBe('reincarnation');
  await page.mouse.up({ button: 'right' }); await ready(page);
  await page.screenshot({ path: info.outputPath('ending-no-choice.png') });
  await page.mouse.move(378, 286);
  await page.locator('#game-canvas').evaluate(canvas => {
    canvas.dispatchEvent(new PointerEvent('pointerup', {
      clientX: 378, clientY: 286, pointerType: 'mouse', pointerId: 1,
      isPrimary: true, button: 0, buttons: 0, bubbles: true,
    }));
    canvas.dispatchEvent(new KeyboardEvent('keydown', { code: 'KeyY', key: 'y', bubbles: true }));
  });
  await frame(page, 1);
  await expect.poll(async () => (await diagnostic(page)).screen).toBe('Menu');
  await page.locator('#game-canvas').evaluate(canvas => {
    canvas.dispatchEvent(new KeyboardEvent('keyup', { code: 'KeyY', key: 'y', bubbles: true }));
  });
  expect(await snapshot(page)).toMatchObject({ phase: 'completed', pending: null, life: { incarnation: initial.life.incarnation } });
  const completed = (await diagnostic(page)).snapshot;
  await expect.poll(() => page.evaluate(() => new Promise<string | undefined>((resolve, reject) => {
    const opening = indexedDB.open('virtual-life-bevy', 3);
    opening.onerror = () => reject(opening.error);
    opening.onsuccess = () => {
      const db = opening.result, reading = db.transaction('saves').objectStore('saves').getAll();
      reading.onerror = () => reject(reading.error);
      reading.onsuccess = () => {
        db.close();
        const record = (reading.result as {slot:string;payload:string}[]).find(r=>r.slot.startsWith('legacy-file-'));
        resolve(record?.payload);
      };
    };
  }))).toBe(originalPayload);
  await page.screenshot({ path: info.outputPath('completed-life-menu.png') });
  await frame(page,1000);expect((await diagnostic(page)).screen).toBe('Menu');expect((await diagnostic(page)).snapshot).toEqual(completed);
  await page.reload();await ready(page);await freeze(page);
  await importScenario(page,'ending-win');await ready(page);
  expect((await diagnostic(page)).screen).toBe('Game');expect((await diagnostic(page)).snapshot).toEqual(initial);
  await page.screenshot({path:info.outputPath('manual-save-survives-completed-life.png')});
  expect(errors).toEqual([]);
});
