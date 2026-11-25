// Native button feedback stays active even while a click cannot start an attack.
import { test, expect, type Page } from '@playwright/test';
import { control, diagnostic, freeze, importScenario, inspectState, open, ready } from './helpers';

test.use({ viewport: { width: 640, height: 480 } });

async function battle(page: Page): Promise<{ selected: boolean[]; playerAttacking: boolean; enemyAttacking: boolean }> {
  return page.evaluate(() => {
    const pending = window.__virtualLifeBevy!.diagnostics.snapshot.pending as any;
    if (pending?.kind !== 'battle' || pending.game !== 'ordinary' || pending.state.phase !== 'playing') {
      throw new Error(`Expected active ordinary battle: ${JSON.stringify({ kind: pending?.kind, game: pending?.game, phase: pending?.state?.phase })}`);
    }
    const { selected, playerAttacking, enemyAttacking } = pending.state;
    return { selected, playerAttacking, enemyAttacking };
  });
}

async function step(page: Page, frameMs: number): Promise<void> {
  // Keep frame waiting inside the browser: serializing the full battle save
  // back to Playwright twice per tick exhausted the test before the native
  // enemy cooldown's 130 individual tenths could elapse.
  const endpoint = await page.evaluate(async frameMs => {
    const api = window.__virtualLifeBevy!;
    const nextFrame = () => new Promise<void>(resolve => requestAnimationFrame(() => resolve()));
    const settled = async () => {
      const deadline = performance.now() + 20_000;
      let stable = 0;
      while (stable < 2) {
        await nextFrame();
        if (api.diagnostics.error) throw new Error(api.diagnostics.error);
        if (performance.now() >= deadline) throw new Error('Battle resources did not settle before a manual frame');
        stable = api.diagnostics.loading ? 0 : stable + 1;
      }
    };
    const clock = async (): Promise<number> => JSON.parse((await api.inspect!()).presentationJson).time_ms;
    await settled();
    const before = await clock();
    api.input!({ frameMs });
    const deadline = performance.now() + 20_000;
    let after = await clock();
    while (after === before && performance.now() < deadline) {
      await nextFrame();
      after = await clock();
    }
    await settled();
    return { before, after };
  }, frameMs);
  expect(endpoint.after, 'The requested manual frame must advance the exact clock endpoint').toBe(endpoint.before + frameMs);
  await battle(page);
}

test('ordinary battle keeps the ready button visible and animated through ineffective clicks', async ({ page }, info) => {
  test.setTimeout(180_000);
  const errors = await open(page);
  await freeze(page);
  await importScenario(page, 'activity-battle-ordinary-playing');
  await expect(page.locator('#game-canvas')).toHaveAttribute('data-renderer', 'canvas2d');
  for (let i = 0; i < 40; i++) {
    if ((await diagnostic(page)).controls.some(c => c.id === 'battle-attack')) break;
    await step(page, 100);
  }
  expect((await battle(page)).selected.some(Boolean)).toBe(false);

  async function ineffectiveClick(name: string): Promise<void> {
    const button = (await diagnostic(page)).controls.find(c => c.id === 'battle-attack');
    expect(button).toBeDefined();
    expect(button!.enabled).toBe(true);
    const canvas = (await page.locator('#game-canvas').boundingBox())!;
    const clip = {
      x: canvas.x + button!.bounds.x * canvas.width / 640,
      y: canvas.y + button!.bounds.y * canvas.height / 480,
      width: button!.bounds.width * canvas.width / 640,
      height: button!.bounds.height * canvas.height / 480,
    };
    await page.mouse.move(canvas.x + 300, canvas.y + 200); await ready(page);
    const idle = await page.screenshot({ clip });
    await page.mouse.move(clip.x + clip.width / 2, clip.y + clip.height / 2);
    await expect.poll(async () => (await inspectState(page)).presentation.hover).toBe('battle-attack');
    await ready(page);
    const hover = await page.screenshot({ clip });
    const before = await inspectState(page);
    await page.mouse.down();
    await expect.poll(async () => (await inspectState(page)).presentation.pressed).toBe('battle-attack');
    await ready(page);
    const pressed = await page.screenshot({ clip });
    await page.mouse.up(); await ready(page);
    expect((await inspectState(page)).state, `${name}: no sequence, RNG or combat mutation`).toEqual(before.state);
    expect((await battle(page)).playerAttacking).toBe(false);
    expect(hover, `${name}: original hover image`).not.toEqual(idle);
    expect(pressed, `${name}: original pressed image`).not.toEqual(hover);
    for (const [state, body] of [['idle', idle], ['hover', hover], ['pressed', pressed]] as const) {
      await info.attach(`${name}-${state}.png`, { body, contentType: 'image/png' });
    }
  }

  await ineffectiveClick('unselected');
  await control(page, '选择战斗卡片 1'); await step(page, 1);
  expect((await battle(page)).selected[0]).toBe(true);
  for (let i = 0; i < 150 && !(await battle(page)).enemyAttacking; i++) await step(page, 100);
  expect((await battle(page)).enemyAttacking).toBe(true);
  await ineffectiveClick('enemy-attacking');
  expect(errors).toEqual([]);
});
