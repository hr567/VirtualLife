// Real browser input against saved public-command activities. The test bridge
// only advances time and reads state; no private state is injected.
import { expect, test, type Page } from '@playwright/test';
import { diagnostic, freeze, importScenario, inspectState, open, ready } from './helpers';

async function openActivity(page: Page): Promise<string[]> {
  const errors = await open(page);
  await expect(page.locator('#game-canvas')).toHaveAttribute('data-renderer', 'webgpu');
  return errors;
}

async function clock(page: Page, frameMs: number): Promise<void> {
  await page.evaluate(frameMs => window.__virtualLifeBevy!.input!({ frameMs }), frameMs);
  await ready(page);
}
async function move(page: Page, x: number, y: number): Promise<void> {
  const box = (await page.locator('#game-canvas').boundingBox())!;
  await page.mouse.move(box.x + x * box.width / 640, box.y + y * box.height / 480);
  await ready(page);
}
async function click(page: Page, id: string): Promise<void> {
  const control = (await diagnostic(page)).controls.find(control => control.id === id && control.enabled);
  expect(control, id).toBeDefined();
  await move(page, control!.bounds.x + control!.bounds.width / 2, control!.bounds.y + control!.bounds.height / 2);
  await page.mouse.down(); await ready(page);
  await page.mouse.up(); await ready(page);
}
async function kind(page: Page): Promise<string | undefined> {
  return ((await diagnostic(page)).snapshot.nativeView as { kind?: string } | undefined)?.kind;
}
async function panel(page: Page): Promise<Record<string, any>> {
  return (await inspectState(page)).presentation.profile._nativePanel;
}
async function school(page: Page): Promise<Record<string, any>> {
  return (await inspectState(page)).presentation.profile._nativeSchool ?? {};
}
async function question(page: Page): Promise<void> {
  await importScenario(page, 'activity-native-school-exam-question');
  // Manual 0 freezes presentation as well as domain time; 1 renders one frame.
  for (let frame = 0; frame < 112 && (await school(page)).phase !== 'question'; frame++) await clock(page, 1);
  expect((await school(page)).phase).toBe('question');
  // The native double-click clock covers consecutive releases across controls.
  // Let the import dialog's last release expire before the first answer click.
  await clock(page, 600);
}
async function equipmentConfirmation(page: Page): Promise<void> {
  await importScenario(page, 'activity-native-equipment-workshop-purchase');
  await clock(page, 10000);
  await clock(page, 10000);
  expect((await diagnostic(page)).controls.some(control => control.id === 'native-no' && control.enabled)).toBe(true);
}

test('housing arrows and Back act on key release without buying a house', async ({ page }, info) => {
  await page.setViewportSize({ width: 640, height: 480 });
  const errors = await openActivity(page); await freeze(page);
  await importScenario(page, 'activity-native-housing-purchase');
  await click(page, 'native-housing-intro');
  const before = (await inspectState(page)).state;
  expect((await panel(page)).selection).toBe(0);
  for (const [key, selected] of [['ArrowRight', 1], ['ArrowRight', 2], ['ArrowLeft', 1]] as const) {
    const old = (await panel(page)).selection;
    await page.keyboard.down(key); await ready(page);
    expect((await panel(page)).selection).toBe(old);
    if (old === 0) {
      const submissions = await page.evaluateHandle(() => {
        const proto = window.__gpuFrames;
        const put = proto.submit;
        const canvas = document.querySelector<HTMLCanvasElement>('#game-canvas')!;
        const hash = (image: ImageData) => image.data.reduce((value, byte) =>
          Math.imul(value ^ byte, 16777619), 2166136261);
        let first: number | undefined;
        proto.submit = function (image, ...args: number[]) {
          if (image.width === 640 && image.height === 480) first ??= hash(image);
          Reflect.apply(put, this, [image, ...args]);
        };
        return {
          first: () => first,
          current: () => hash(window.__gpuFrames.read(canvas).getImageData(0, 0, 640, 480)),
          stop: () => { proto.submit = put; },
        };
      });
      try {
        await page.keyboard.up(key);
        await expect.poll(async () => (await panel(page)).selection).toBe(selected);
        await ready(page);
        const result = await submissions.evaluate(trace => ({ first: trace.first(), current: trace.current() }));
        expect(result.first, 'the new preview and both available arrows are drawn together').toBe(result.current);
      } finally {
        await submissions.evaluate(trace => trace.stop());
        await submissions.dispose();
      }
    } else {
      await page.keyboard.up(key); await ready(page);
    }
    expect((await panel(page)).selection).toBe(selected);
  }
  expect((await inspectState(page)).state).toEqual(before);
  await page.locator('#game-canvas').screenshot({ path: info.outputPath('housing-key-release.png') });
  await page.keyboard.down('Escape'); await ready(page);
  expect(await kind(page)).toBe('housing');
  await page.keyboard.up('Escape'); await ready(page);
  await expect.poll(() => kind(page)).not.toBe('housing');
  expect(errors).toEqual([]);
});

test('declining equipment waits and then accepts a release outside the text panel', async ({ page }, info) => {
  const errors = await openActivity(page); await freeze(page); await equipmentConfirmation(page);
  const before = (await inspectState(page)).state;
  await click(page, 'native-no');
  expect((await panel(page)).phase).toBe('cancelled');
  expect((await inspectState(page)).state).toEqual(before);
  await clock(page, 9999);
  expect(await kind(page)).toBe('equipmentWorkshop');
  await page.locator('#game-canvas').screenshot({ path: info.outputPath('equipment-farewell.png') });
  await move(page, 20, 20);
  await page.mouse.down(); await ready(page);
  expect(await kind(page)).toBe('equipmentWorkshop');
  await page.mouse.up(); await ready(page);
  await expect.poll(() => kind(page)).not.toBe('equipmentWorkshop');
  expect(errors).toEqual([]);
});

test('equipment purchase results accept a full screen release and ignore Space', async ({ page }, info) => {
  const errors = await openActivity(page); await freeze(page); await equipmentConfirmation(page);
  await click(page, 'native-yes');
  const after = (await inspectState(page)).state;
  expect((await diagnostic(page)).controls.some(control => control.id === 'native-equipment-continue')).toBe(true);
  await page.keyboard.press('Space'); await ready(page);
  expect((await inspectState(page)).state).toEqual(after);
  await page.locator('#game-canvas').screenshot({ path: info.outputPath('equipment-result.png') });
  await move(page, 20, 20);
  await page.mouse.down(); await ready(page);
  expect(await kind(page)).toBe('equipmentWorkshop');
  await page.mouse.up(); await ready(page);
  await expect.poll(() => kind(page)).not.toBe('equipmentWorkshop');
  expect(errors).toEqual([]);
});

test('equipment confirmation settles before Enter exits in the same input poll', async ({ page }) => {
  const errors = await openActivity(page); await freeze(page); await equipmentConfirmation(page);
  const before = (await inspectState(page)).state;
  const { workshop, definitions } = before.hostActivity;
  const offer = definitions.find((item: { id: number }) => item.id === workshop.offeredId);
  expect(before.stats.money).toBeGreaterThanOrEqual(offer.price);
  const yes = (await diagnostic(page)).controls.find(control => control.id === 'native-yes' && control.enabled)!;
  const { bounds } = yes;
  const point = { x: bounds.x + bounds.width / 2, y: bounds.y + bounds.height / 2 };
  await move(page, point.x, point.y);
  await page.mouse.down();
  await ready(page);
  await page.locator('#game-canvas').evaluate((canvas, { x, y }) => {
    const rect = canvas.getBoundingClientRect();
    canvas.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', code: 'Enter', bubbles: true }));
    canvas.dispatchEvent(new PointerEvent('pointerup', {
      clientX: rect.x + x * rect.width / 640, clientY: rect.y + y * rect.height / 480,
      pointerType: 'mouse', pointerId: 1, isPrimary: true, button: 0, buttons: 0, bubbles: true,
    }));
    window.__virtualLifeBevy!.input!({ frameMs: 1 });
  }, point);
  await expect.poll(() => kind(page)).not.toBe('equipmentWorkshop');
  await ready(page);
  const after = (await inspectState(page)).state;
  expect(after.knownEquipment[offer.id].learned).toBe(true);
  expect(after.stats.money).toBe(before.stats.money - offer.price);
  expect(after.lastSeq).toBe(before.lastSeq + 2);
  expect(after.rng).toEqual(before.rng);
  expect(errors).toEqual([]);
});

test('school introduction accepts a held mouse from its entrance without waiting for release', async ({ page }, info) => {
  const errors = await openActivity(page); await freeze(page);
  await importScenario(page, 'activity-native-school-exam-invitation');
  await clock(page, 1);
  const before = (await inspectState(page)).state;
  await page.keyboard.press('Space'); await ready(page);
  expect(['entrance', 'intro']).toContain((await school(page)).phase);
  await move(page, 100, 100);
  await page.mouse.down(); await ready(page);
  for (let frame = 0; frame < 12 && (await school(page)).phase !== 'invite'; frame++) await clock(page, 1);
  expect((await school(page)).phase).toBe('invite');
  expect((await inspectState(page)).state).toEqual(before);
  await page.locator('#game-canvas').screenshot({ path: info.outputPath('school-held-intro.png') });
  await page.mouse.up(); await ready(page);
  expect((await school(page)).phase).toBe('invite');
  expect(errors).toEqual([]);
});

test('school second selection click and rapid double click each submit once', async ({ page }) => {
  const errors = await openActivity(page); await freeze(page);
  for (const double of [false, true]) {
    await question(page);
    const before = (await inspectState(page)).state.lastSeq;
    if (double) {
      const row = (await diagnostic(page)).controls.find(control => control.id === 'school-answer-2')!;
      const box = (await page.locator('#game-canvas').boundingBox())!;
      await page.mouse.dblclick(box.x + (row.bounds.x + 20) * box.width / 640,
        box.y + (row.bounds.y + 8) * box.height / 480, { delay: 20 });
      await ready(page);
    } else {
      await click(page, 'school-answer-2');
      expect((await inspectState(page)).state.lastSeq).toBe(before);
      await clock(page, 600);
      await click(page, 'school-answer-2');
    }
    expect((await inspectState(page)).state.lastSeq).toBe(before + 1);
    await clock(page, 1); // Consume the answer event in the next visible frame.
    expect((await school(page)).phase).toBe('feedback');
  }
  expect(errors).toEqual([]);
});

test('school hover is read only, first click selects and keyboard acts on release', async ({ page }, info) => {
  const errors = await openActivity(page); await freeze(page); await question(page);
  const before = (await inspectState(page)).state;
  const row = (await diagnostic(page)).controls.find(control => control.id === 'school-answer-1')!;
  await move(page, row.bounds.x + 20, row.bounds.y + 8);
  expect((await school(page)).selection).toBe(0);
  await click(page, 'school-answer-1');
  expect((await school(page)).selection).toBe(1);
  expect((await inspectState(page)).state).toEqual(before);
  await page.keyboard.down('d'); await ready(page);
  expect((await school(page)).selection).toBe(1);
  await page.keyboard.up('d'); await ready(page);
  expect((await school(page)).selection).toBe(3);
  await page.keyboard.down('ArrowUp'); await ready(page);
  expect((await school(page)).selection).toBe(3);
  await page.keyboard.up('ArrowUp'); await ready(page);
  expect((await school(page)).selection).toBe(2);
  await page.locator('#game-canvas').screenshot({ path: info.outputPath('school-selected-answer.png') });
  for (const [key, code] of [['b', 'KeyB'], ['Enter', 'Enter']]) {
    await page.locator('#game-canvas').evaluate((canvas, [key, code]) => {
      canvas.dispatchEvent(new KeyboardEvent('keyup', { key, code, bubbles: true }));
      canvas.dispatchEvent(new KeyboardEvent('keydown', { key: 'q', code: 'KeyQ', bubbles: true }));
      window.__virtualLifeBevy!.input!({ frameMs: 1 });
    }, [key, code]);
    await ready(page);
    expect((await school(page)).selection).toBe(2);
    expect((await inspectState(page)).state).toEqual(before);
    await page.keyboard.up('q'); await ready(page);
  }
  await page.keyboard.down('Enter'); await ready(page);
  expect((await inspectState(page)).state).toEqual(before);
  await page.keyboard.up('Enter'); await ready(page);
  expect((await inspectState(page)).state.lastSeq).toBe(before.lastSeq + 1);
  await clock(page, 1);
  expect((await school(page)).phase).toBe('feedback');
  expect(errors).toEqual([]);
});

test.beforeEach(async ({page}) => { await page.addInitScript({path:"tests/bevy-web/gpu-probe.js"}); });
