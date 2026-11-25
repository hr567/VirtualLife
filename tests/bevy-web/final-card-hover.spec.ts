// Browser plugin not available. Real pointer input exercises the final battle;
// the test clock only holds its turn while the first contact is observed.
import { test, expect } from '@playwright/test';
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { advancePresentationFrame, control, diagnostic, freeze, importScenario, inspectState, open, ready, scenario } from './helpers';

test.use({ viewport: { width: 640, height: 480 }, hasTouch: true });

for (const method of ['mouse', 'touch'] as const) {
  test(`final battle accepts the first ${method} card contact without loading its highlight`, async ({ page }, info) => {
    const errors = await open(page); await freeze(page);
    await importScenario(page, 'final-combat');
    await expect(page.locator('#game-canvas')).toHaveAttribute('data-renderer', 'canvas2d');
    await page.mouse.move(639, 479); await ready(page);
    const before = await diagnostic(page);
    const card = before.controls.find(control => control.id === 'final-card-0' && control.enabled);
    expect(card).toBeDefined();
    const box = (await page.locator('#game-canvas').boundingBox())!;
    const x = box.x + (card!.bounds.x + card!.bounds.width / 2) * box.width / 640;
    const y = box.y + (card!.bounds.y + card!.bounds.height / 2) * box.height / 480;
    const observations = page.evaluate(async () => {
      const samples: { loading: boolean; enabled: boolean }[] = [];
      const start = performance.now();
      do {
        const state = window.__virtualLifeBevy!.diagnostics;
        samples.push({ loading: state.loading, enabled: state.controls.some(control => control.id === 'final-card-0' && control.enabled) });
        await new Promise(requestAnimationFrame);
      } while (performance.now() - start < 700);
      return samples;
    });
    // No warm-up delay between entering the card and the first contact.
    if (method === 'mouse') {
      await page.mouse.move(x, y); await page.mouse.down();
      await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
      await page.mouse.up();
    } else {
      await page.touchscreen.tap(x, y);
    }
    const samples = await observations;
    await info.attach('first-contact.json', { body: JSON.stringify(samples), contentType: 'application/json' });
    await page.screenshot({ path: info.outputPath(`final-card-first-${method}.png`) });
    expect(samples.length).toBeGreaterThan(1);
    expect(samples.filter(sample => sample.loading || !sample.enabled)).toEqual([]);
    await page.evaluate(() => window.__virtualLifeBevy!.input!({ frameMs: 20 }));
    await ready(page);
    await expect.poll(async () => {
      const snapshot = (await diagnostic(page)).snapshot as { pending?: { state?: { cards?: { selected: boolean }[] } } };
      return snapshot.pending?.state?.cards?.[0]?.selected;
    }).toBe(true);
    expect(errors).toEqual([]);
  });
}

test('final battle accepts a tap as soon as the last card is in place', async ({ page }) => {
  const errors = await open(page); await freeze(page);
  await importScenario(page, 'activity-battle-final-playing');
  const rules = JSON.parse(readFileSync('assets/catalog/rules.json', 'utf8')).finalBattle;
  const battle = async () => (await inspectState(page)).state.hostActivity.game;
  let state = await battle();
  for (let i = 0; i < 50; i++) {
    await advancePresentationFrame(page, 1);
    state = await battle();
    if (state.cards.length === 5 && state.cards.every((card: { x: number }, index: number) => card.x === rules.cardPositions[index][0])) break;
    expect((await diagnostic(page)).controls.some(c => c.id === 'final-card-0' && c.enabled)).toBe(false);
  }
  expect(state.cards.map((card: { x: number }) => card.x)).toEqual(rules.cardPositions.map(([x]: number[]) => x));
  expect(state.cardsMoving).toBe(true);
  const target = (await diagnostic(page)).controls.find(c => c.id === 'final-card-0' && c.enabled);
  expect(target).toBeDefined();
  const box = (await page.locator('#game-canvas').boundingBox())!;
  await page.touchscreen.tap(box.x + (target!.bounds.x + 12) * box.width / 640, box.y + (target!.bounds.y + 12) * box.height / 480);
  await expect.poll(async () => (await battle()).pendingCard).toBe(0);
  await advancePresentationFrame(page, 1);
  const selected = await battle();
  expect(selected.cardsMoving).toBe(false);
  expect(selected.cards[0].selected).toBe(true);
  expect(selected.attack).toBeGreaterThan(0);
  expect(errors).toEqual([]);
});

test('selling from the final shop last page leaves a complete, selectable inventory', async ({ page }, info) => {
  const errors = await open(page); await freeze(page);
  const envelope = JSON.parse(readFileSync(scenario('activity-battle-final-shop'), 'utf8'));
  const save = JSON.parse(envelope.payload);
  const items = [0, ...Array<number>(10).fill(9)];
  for (const game of [save.state.hostActivity.game, save.state.pending.state]) {
    game.items = items;
    game.itemScroll = 1;
    game.shopDisplayedItemCount = items.length;
    game.shopVisibleItems = items.slice(1);
    game.shopItemPool = [...items, ...Array<number>(32 - items.length).fill(255)];
  }
  const hash = (value: string) => createHash('sha256').update(value).digest('hex');
  save.checksum = hash(JSON.stringify(save.state));
  envelope.payload = JSON.stringify(save);
  envelope.checksum = hash(envelope.payload);

  await control(page, '继续游戏');
  const chooser = page.waitForEvent('filechooser');
  await control(page, '导入 .n2');
  await (await chooser).setFiles({ name: 'shop-last-page.vlsave.json', mimeType: 'application/json', buffer: Buffer.from(JSON.stringify(envelope)) });
  await expect.poll(async () => (await diagnostic(page)).screen).toBe('Game');
  await ready(page);
  const battle = async () => (await inspectState(page)).state.hostActivity.game;
  const before = await battle();
  expect(before).toMatchObject({ phase: 'shop', itemScroll: 1, items });
  await control(page, '选择最终战道具 2');
  await advancePresentationFrame(page, 1);
  await control(page, '出售最终战道具');
  await advancePresentationFrame(page, 1);
  const after = await battle();
  expect(after).toMatchObject({ itemScroll: 0, items: [0, ...Array<number>(9).fill(9)], shopDisplayedItemCount: 10 });
  expect(after.shopVisibleItems).toEqual(after.items);
  expect((await diagnostic(page)).controls.filter(c => c.id.startsWith('final-scroll-'))).toHaveLength(0);
  await control(page, '选择最终战道具 10');
  await advancePresentationFrame(page, 1);
  expect((await battle()).shopSelectedSell).toBe(9);
  await page.locator('#game-canvas').screenshot({ path: info.outputPath('final-shop-after-sale.png') });
  expect(errors).toEqual([]);
});
