// Browser plugin not available. Use the real import picker, pointer and keys;
// the test bridge supplies only acknowledged presentation-clock increments.
import { test, expect, type Page } from '@playwright/test';
import { control, diagnostic, freeze, importScenario, inspectState, open, ready } from './helpers';

interface Offer { index: number; category: number; price: number; purchased: boolean }
async function snapshot(page: Page): Promise<any> { return (await diagnostic(page)).snapshot; }
async function panel(page: Page): Promise<any> { return (await inspectState(page)).presentation.profile._nativePanel; }
async function resultVisible(page: Page): Promise<boolean> {
  return (await diagnostic(page)).controls.some(control => control.id === 'native-item-result-continue' && control.enabled);
}
async function canvasCrop(page: Page, x: number, y: number, width: number, height: number): Promise<number[]> {
  return page.locator('#game-canvas').evaluate((canvas: HTMLCanvasElement, [x, y, width, height]) => {
    const context = new OffscreenCanvas(width, height).getContext('2d', { willReadFrequently: true })!;
    context.drawImage(canvas, x, y, width, height, 0, 0, width, height);
    return [...context.getImageData(0, 0, width, height).data];
  }, [x, y, width, height] as const);
}
async function step(page: Page, frameMs: number): Promise<void> {
  await ready(page);
  const before = (await inspectState(page)).presentation;
  await page.evaluate(frameMs => window.__virtualLifeBevy!.input!({ frameMs }), frameMs);
  await expect.poll(async () => (await inspectState(page)).presentation.time_ms).toBe(before.time_ms + frameMs);
  await expect.poll(async () => (await inspectState(page)).presentation.runtime.frame_number).toBe(before.runtime.frame_number + 1);
  await ready(page);
}
async function clickId(page: Page, id: string): Promise<void> {
  const target = (await diagnostic(page)).controls.find(control => control.id === id && control.enabled);
  expect(target, id).toBeDefined();
  await clickPoint(page, target!.bounds.x + target!.bounds.width / 2, target!.bounds.y + target!.bounds.height / 2);
}
async function movePoint(page: Page, x: number, y: number): Promise<void> {
  const canvas = (await page.locator('#game-canvas').boundingBox())!;
  await page.mouse.move(canvas.x + x * canvas.width / 640, canvas.y + y * canvas.height / 480);
  await ready(page);
}
async function clickPoint(page: Page, x: number, y: number): Promise<void> {
  await movePoint(page, x, y); await page.mouse.down(); await ready(page); await page.mouse.up(); await ready(page);
}
async function firstPaint(
  page: Page,
  action: () => Promise<void>,
  tab?: { x: number; y: number; width: number; height: number },
) {
  const paint = await page.evaluateHandle(tab => {
    const canvas = document.querySelector<HTMLCanvasElement>('#game-canvas')!;
    const proto = window.__gpuFrames;
    const put = proto.submit;
    let first: Uint8ClampedArray | undefined;
    proto.submit = function (image, ...args: number[]) {
      if (image.width === 640 && image.height === 480) {
        first ??= image.data.slice();
      }
      Reflect.apply(put, this, [image, ...args]);
    };
    return {
      painted: () => first !== undefined,
      compare: () => {
        const current = window.__gpuFrames.read(canvas).getImageData(0, 0, 640, 480).data;
        const firstTab: number[] = [];
        let changedOutsideTab = 0;
        for (let y = 0; y < 480; y++) {
          for (let x = 0; x < 640; x++) {
            const offset = (y * 640 + x) * 4;
            if (tab && x >= tab.x && x < tab.x + tab.width && y >= tab.y && y < tab.y + tab.height) {
              firstTab.push(...first!.subarray(offset, offset + 4));
            } else if (first![offset] !== current[offset] || first![offset + 1] !== current[offset + 1]
              || first![offset + 2] !== current[offset + 2]) {
              changedOutsideTab++;
            }
          }
        }
        return { changedOutsideTab, firstTab };
      },
      stop: () => { proto.submit = put; },
    };
  }, tab);
  try {
    await action();
    await ready(page);
    await expect.poll(() => paint.evaluate(trace => trace.painted())).toBe(true);
    return await paint.evaluate(trace => trace.compare());
  } finally {
    await paint.evaluate(trace => trace.stop());
    await paint.dispose();
  }
}
async function openShop(page: Page): Promise<string[]> {
  const errors = await open(page);
  page.on('console', message => { if (message.type() === 'error' || message.type() === 'warning') errors.push(message.text()); });
  await freeze(page); await importScenario(page, 'activity-native-item-shop-browse');
  for (const key of ['Enter', 'Space']) {
    await page.keyboard.down(key); await step(page, 1); await page.keyboard.up(key);
    expect((await panel(page)).phase).toBe('greeting');
  }
  await clickId(page, 'native-item-enter');
  expect((await panel(page)).phase).toBe('menu');
  expect((await snapshot(page)).nativeView.kind).toBe('itemShop');
  await expect(page.locator('#game-canvas')).toHaveAttribute('data-renderer', 'webgpu');
  return errors;
}

test('item-shop selection polls a held pointer and ignores release without a held sample', async ({ page }) => {
  const errors = await openShop(page);
  await clickId(page, 'native-category-2');
  const first = (await diagnostic(page)).controls.find(control => /^native-item-\d+$/.test(control.id))!;
  const index = Number(first.id.slice('native-item-'.length));
  const before = await snapshot(page);
  const x = first.bounds.x + first.bounds.width / 2;
  const y = first.bounds.y + first.bounds.height / 2;
  await movePoint(page, x, y);
  const canvas = await page.locator('#game-canvas').boundingBox();
  await page.locator('#game-canvas').dispatchEvent('pointerup', {
    pointerType: 'mouse', button: 0, buttons: 0,
    clientX: canvas!.x + x * canvas!.width / 640, clientY: canvas!.y + y * canvas!.height / 480,
  });
  await step(page, 1);
  expect((await panel(page)).selection).toBe(-1);
  await movePoint(page, 30, 269); await page.mouse.down(); await step(page, 1);
  expect((await panel(page)).selection).toBe(-1);
  await movePoint(page, x, y); await step(page, 1);
  expect((await panel(page)).selection).toBe(index);
  await movePoint(page, 30, 269); await page.mouse.up(); await step(page, 1);
  expect((await panel(page)).selection).toBe(index);
  expect((await diagnostic(page)).controls.some(control => control.id === 'native-yes' && control.enabled)).toBe(true);
  expect(await snapshot(page)).toEqual(before);
  expect(errors).toEqual([]);
});

test('item-shop category and cancel releases draw the complete shelf first', async ({ page }) => {
  await page.setViewportSize({ width: 640, height: 480 });
  const errors = await open(page);
  await freeze(page);
  await importScenario(page, 'activity-native-item-shop-browse');
  await step(page, 1);
  expect((await panel(page)).phase).toBe('greeting');
  const before = await snapshot(page);

  const releaseToShelf = async (id: string, compareTab = false) => {
    const target = (await diagnostic(page)).controls.find(control => control.id === id && control.enabled)!;
    expect(target, id).toBeDefined();
    await movePoint(page, target.bounds.x + target.bounds.width / 2, target.bounds.y + target.bounds.height / 2);
    await page.mouse.down();
    await ready(page);
    const { changedOutsideTab, firstTab } = await firstPaint(page, async () => {
      await page.mouse.up();
      await expect.poll(() => panel(page)).toMatchObject({ tab: 2, selection: -1, phase: 'menu' });
    }, compareTab ? target.bounds : undefined);
    expect(changedOutsideTab).toBe(0);
    if (compareTab) {
      const { x, y, width, height } = target.bounds;
      await page.mouse.down();
      await ready(page);
      const heldTab = await canvasCrop(page, x, y, width, height);
      expect(firstTab).not.toEqual(heldTab);
      await page.mouse.up();
      await ready(page);
    }
  };

  await releaseToShelf('native-category-2', true);
  const first = (await diagnostic(page)).controls.find(control => /^native-item-\d+$/.test(control.id) && control.enabled)!;
  await clickId(page, first.id);
  await expect.poll(async () => (await diagnostic(page)).controls.some(control => control.id === 'native-yes' && control.enabled)).toBe(true);
  await releaseToShelf('native-no');
  expect((await diagnostic(page)).controls.some(control => control.id === first.id && control.enabled)).toBe(true);
  expect(await snapshot(page)).toEqual(before);
  expect(errors).toEqual([]);
});
async function purchase(page: Page, price: number, checkSelection?: () => Promise<void>): Promise<Offer> {
  const offer = (await snapshot(page)).nativeView.offers.find((offer: Offer) => !offer.purchased && offer.price === price) as Offer;
  expect(offer, `Public shop offer priced ${price}`).toBeDefined();
  await clickId(page, `native-category-${offer.category}`);
  await clickId(page, `native-item-${offer.index}`);
  await checkSelection?.();
  await control(page, '确定购买');
  await expect.poll(() => resultVisible(page)).toBe(true);
  await step(page, 1); // Persist the response's fresh result clock before measuring it.
  expect(await panel(page)).toMatchObject({ phase: 'result', selection: offer.index, elapsed: 1 });
  return offer;
}
async function unchangedKeys(page: Page): Promise<void> {
  const before = await snapshot(page);
  for (const key of ['Enter', 'Space', 'Escape']) {
    await page.keyboard.press(key); await ready(page);
    expect(await resultVisible(page), `${key} must not dismiss the modal result`).toBe(true);
    expect(await snapshot(page)).toEqual(before);
  }
}
async function deadline(page: Page): Promise<void> {
  await step(page, 2000 - (await panel(page)).elapsed);
  expect(await resultVisible(page)).toBe(true);
  expect((await panel(page)).elapsed).toBe(2000);
  await step(page, 1);
  await expect.poll(() => resultVisible(page)).toBe(false);
  expect(await panel(page)).toMatchObject({ phase: 'menu', selection: -1, elapsed: 0 });
}

test('item-shop results wait strictly over two seconds and relay category and exit releases', async ({ page }, info) => {
  await page.setViewportSize({ width: 640, height: 480 });
  const errors = await openShop(page);
  const initial = await snapshot(page);
  const first = await purchase(page, 500);
  expect((await snapshot(page)).stats.money).toBe(initial.stats.money - first.price);
  await unchangedKeys(page); await deadline(page);
  await purchase(page, 1200);
  const before = await snapshot(page);
  const category = (await diagnostic(page)).controls.find(control => control.id === 'native-category-3')!;
  expect(category.enabled).toBe(true);
  const x = category.bounds.x + category.bounds.width / 2, y = category.bounds.y + category.bounds.height / 2;
  await movePoint(page, x, y); await page.mouse.down(); await ready(page);
  expect(await resultVisible(page)).toBe(true);
  await page.screenshot({ path: info.outputPath('shop-result-held-over-category.png') });
  await page.mouse.up(); await ready(page);
  expect(await resultVisible(page)).toBe(false);
  expect(await panel(page)).toMatchObject({ tab: 3, selection: -1, phase: 'menu' });
  expect(await snapshot(page)).toEqual(before);
  await purchase(page, 3500);
  expect((await diagnostic(page)).controls.some(control => control.id === 'native-back')).toBe(false);
  const third = await snapshot(page);
  const beforeExit = (await inspectState(page)).state;
  await movePoint(page, 550, 303);
  await page.mouse.down(); await ready(page);
  const { changedOutsideTab } = await firstPaint(page, async () => {
    await page.mouse.up();
    await expect.poll(async () => (await snapshot(page)).nativeView?.kind).not.toBe('itemShop');
  });
  expect(changedOutsideTab).toBe(0);
  const afterExit = (await inspectState(page)).state;
  expect((await snapshot(page)).stats.money).toBe(third.stats.money);
  expect(afterExit.inventory).toEqual(beforeExit.inventory);
  expect(afterExit.rng).toEqual(beforeExit.rng);
  expect(afterExit.turn).toBe(beforeExit.turn + 1);
  expect([afterExit.mapId, afterExit.tileId]).toEqual([beforeExit.mapId, beforeExit.tileId]);
  expect(errors).toEqual([]);
});

test('item-shop waits with a clear product area and forwards a sold-out shelf to the category menu', async ({ page }, info) => {
  await page.setViewportSize({ width: 640, height: 480 });
  const errors = await openShop(page);
  await expect.poll(() => page.locator('#game-canvas').evaluate((canvas: HTMLCanvasElement) =>
    [canvas.width, canvas.height])).toEqual([640, 480]);
  const emptyShelf = await canvasCrop(page, 60, 48, 93, 43);
  const categoryPrompt = await canvasCrop(page, 128, 371, 400, 49);
  await clickId(page, 'native-category-0');
  const noHouse = await canvasCrop(page, 128, 371, 400, 49);
  await clickId(page, 'native-category-1');
  const noEquipment = await canvasCrop(page, 128, 371, 400, 49);
  expect(noHouse).not.toEqual(categoryPrompt);
  expect(noEquipment).not.toEqual(categoryPrompt);
  expect(noEquipment).not.toEqual(noHouse);
  for (const price of [500, 1200, 4500]) {
    await purchase(page, price, price === 500 ? async () => {
      await step(page, 17);
      await expect.poll(() => canvasCrop(page, 60, 48, 93, 43)).not.toEqual(emptyShelf);
    } : undefined);
    await step(page, 16);
    expect(await canvasCrop(page, 60, 48, 93, 43)).toEqual(emptyShelf);
    if (price === 500) {
      await page.locator('#game-canvas').screenshot({ path: info.outputPath('shop-result.png') });
    }
    await clickPoint(page, 24, 260);
  }
  expect((await snapshot(page)).stats.money).toBe(3800);
  await expect.poll(() => panel(page)).toMatchObject({ tab: -1, selection: -1, phase: 'menu' });
  await ready(page);
  expect(await canvasCrop(page, 128, 371, 400, 49)).toEqual(categoryPrompt);
  await clickId(page, 'native-category-2');
  expect((await diagnostic(page)).controls.some(control => /^native-item-\d+$/.test(control.id))).toBe(false);
  expect(await canvasCrop(page, 128, 371, 400, 49)).not.toEqual(categoryPrompt);
  expect(errors).toEqual([]);
});

test('item-shop insufficient funds uses the original timed message and a failed offer remains purchasable', async ({ page }, info) => {
  const errors = await openShop(page);
  await purchase(page, 4500); await clickPoint(page, 8, 8);
  await purchase(page, 3500); await clickPoint(page, 8, 8);
  const before = await snapshot(page);
  expect(before.stats.money).toBe(2000);
  const failed = await purchase(page, 2600);
  const rejected = await snapshot(page);
  expect(rejected.stats).toEqual(before.stats);
  expect(rejected.nativeView.offers).toEqual(before.nativeView.offers);
  expect(rejected.nativeView.offers.find((offer: Offer) => offer.index === failed.index).purchased).toBe(false);
  expect((await inspectState(page)).presentation.profile._nativeError).toBe('持有金不足。');
  await unchangedKeys(page);
  await page.screenshot({ path: info.outputPath('shop-insufficient-original-message.png') });
  await deadline(page);
  expect((await inspectState(page)).presentation.profile._nativeError).toBeNull();
  expect((await diagnostic(page)).controls.some(control => control.id === `native-item-${failed.index}` && control.enabled)).toBe(true);
  await purchase(page, 2600);
  const repeated = await snapshot(page);
  await clickPoint(page, 8, 8);
  expect(await resultVisible(page)).toBe(false);
  expect((await inspectState(page)).presentation.profile._nativeError).toBeNull();
  expect(await snapshot(page)).toEqual(repeated);
  expect(errors).toEqual([]);
});

test.beforeEach(async ({page}) => { await page.addInitScript({path:"tests/bevy-web/gpu-probe.js"}); });
