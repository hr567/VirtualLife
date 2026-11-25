// Real browser input against saved public-command activities. The test bridge
// only advances time and reads state; no private state is injected.
import { expect, test, type Page } from '@playwright/test';
import { diagnostic, freeze, importScenario, inspectState, open, ready } from './helpers';

async function openActivity(page: Page): Promise<string[]> {
  const errors = await open(page);
  await expect(page.locator('#game-canvas')).toHaveAttribute('data-renderer', 'canvas2d');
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
  const errors = await openActivity(page); await freeze(page);
  await importScenario(page, 'activity-native-housing-purchase');
  await click(page, 'native-housing-intro');
  const before = (await inspectState(page)).state;
  expect((await panel(page)).selection).toBe(0);
  for (const [key, selected] of [['ArrowRight', 1], ['ArrowRight', 2], ['ArrowLeft', 1]] as const) {
    const old = (await panel(page)).selection;
    await page.keyboard.down(key); await ready(page);
    expect((await panel(page)).selection).toBe(old);
    await page.keyboard.up(key); await ready(page);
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
