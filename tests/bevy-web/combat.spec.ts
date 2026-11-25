// Real canvas/keyboard commands from unmodified public-route saves.
import { test, expect, type Page } from '@playwright/test';
import { control, diagnostic, freeze, importScenario, inspectState, open, ready } from './helpers';

test.afterEach(async ({ page }) => {
  await expect(page.locator('#game-canvas')).toHaveAttribute('data-renderer', 'canvas2d');
});

interface BattleSnapshot { pending: { kind: string; game?: string; state?: { phase: string; help: boolean; helpPage: number; pendingHelp?: boolean; pendingHelpNext?: boolean; drawnHelp?: { page: number }; bonusKind: number; bonus?: { valuePhase: number }; reward?: { valuePhase: number } } } | null }
async function snapshot(page: Page): Promise<BattleSnapshot> { return (await diagnostic(page)).snapshot as unknown as BattleSnapshot; }
async function frame(page: Page, milliseconds=16): Promise<void> {
  await page.evaluate(frameMs => window.__virtualLifeBevy!.input!({ frameMs }),milliseconds);
  await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
  await ready(page);
}

test('ordinary battle help polls the last keyboard record when entering and turning a page', async ({ page }) => {
  const errors = await open(page);
  await freeze(page);
  await importScenario(page, 'activity-battle-ordinary-playing');
  const canvas = page.locator('#game-canvas');
  await canvas.focus();
  const batch = async (keys: string[]) => {
    await canvas.evaluate((target, records) => {
      for (const record of records) {
        const code = record.replace(/-up$/, '');
        target.dispatchEvent(new KeyboardEvent(record.endsWith('-up') ? 'keyup' : 'keydown', {
          code, key: code === 'KeyQ' ? 'q' : code, bubbles: true, cancelable: true,
        }));
      }
      window.__virtualLifeBevy!.input!({ frameMs: 1 });
    }, keys);
    await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
    await ready(page);
  };

  await batch(['F1', 'KeyQ']);
  expect((await snapshot(page)).pending?.state).toMatchObject({ help: false });
  expect((await snapshot(page)).pending?.state?.pendingHelp).not.toBe(true);
  await batch(['F1', 'F1-up']);
  expect((await snapshot(page)).pending?.state).toMatchObject({ help: false });
  expect((await snapshot(page)).pending?.state?.pendingHelp).not.toBe(true);
  await batch(['KeyQ', 'F1']);
  await expect.poll(async () => (await snapshot(page)).pending?.state?.help).toBe(true);

  await batch(['Enter', 'KeyQ']);
  expect((await snapshot(page)).pending?.state).toMatchObject({ help: true, helpPage: 0, drawnHelp: { page: 0 } });
  await batch(['Enter', 'Enter-up']);
  expect((await snapshot(page)).pending?.state).toMatchObject({ help: true, helpPage: 0, drawnHelp: { page: 0 } });
  await batch(['KeyQ', 'Enter']);
  expect((await snapshot(page)).pending?.state).toMatchObject({ help: true, helpPage: 1, drawnHelp: { page: 0 } });
  expect(errors).toEqual([]);
});

test('ordinary battle F1 opens help and Enter closes all nine pages through the core', async ({ page }, info) => {
  const errors=await open(page); await freeze(page); await importScenario(page,'activity-battle-ordinary-playing');
  expect((await snapshot(page)).pending).toMatchObject({kind:'battle',game:'ordinary',state:{phase:'playing',help:false}});
  for (let i = 0; i < 20 && !(await diagnostic(page)).controls.some(c => c.id === 'battle-card-0' && c.enabled); i++) {
    await frame(page, 1);
  }
  await page.keyboard.down('F1');
  await expect.poll(async()=>(await snapshot(page)).pending?.state?.pendingHelp).toBe(true);
  await page.keyboard.up('F1');
  await frame(page,1);
  await expect.poll(async()=>(await snapshot(page)).pending?.state?.help).toBe(true);
  await expect(page.locator('#game-canvas')).toHaveCSS('cursor', 'none');
  for(let pageIndex=1;pageIndex<=9;pageIndex++){
    // Native draws the old page, then accepts input and submits that page.
    // A following visible iteration is required to draw the new page.
    await ready(page);
    await page.locator('#game-canvas').screenshot({path:info.outputPath(`battle-help-${pageIndex}.png`)});
    if (pageIndex === 9) {
      const canvas = page.locator('#game-canvas');
      const box = (await canvas.boundingBox())!;
      await page.mouse.move(box.x + 138 * box.width / 640, box.y + 388 * box.height / 480);
    }
    await page.keyboard.down('Enter');
    await expect.poll(async()=>(await snapshot(page)).pending?.state?.pendingHelpNext).toBe(true);
    await page.keyboard.up('Enter');
    await frame(page,1);
    await expect.poll(async()=>(await snapshot(page)).pending?.state?.helpPage).toBe(pageIndex);
    expect((await snapshot(page)).pending?.state?.drawnHelp?.page).toBe(pageIndex-1);
    if(pageIndex<9)await frame(page,1);
  }
  expect((await snapshot(page)).pending).toMatchObject({kind:'battle',game:'ordinary',state:{phase:'playing',help:false}});
  expect((await inspectState(page)).state.hostActivity.game).toMatchObject({ drawnBitmaps: { hovered: { slot: 0 } } });
  await frame(page,1); // Release the last HELP submit; show its completed caller.
  expect((await diagnostic(page)).controls.some(control => control.id === 'battle-card-0' && control.enabled)).toBe(true);
  await page.locator('#game-canvas').screenshot({path:info.outputPath('battle-after-help.png')});
  expect((await diagnostic(page)).notice).not.toContain('未知的战斗操作'); expect(errors).toEqual([]);
});

for (const action of ['select', 'attack'] as const) {
  test(`ordinary battle commits a simultaneous ${action} click before opening help`, async ({ page }) => {
    const errors = await open(page);
    await freeze(page);
    await importScenario(page, 'activity-battle-ordinary-playing');
    const battle = async () => (await inspectState(page)).state.hostActivity.game;

    for (let i = 0; i < 16 && (await battle()).dealing; i++) await frame(page);
    await control(page, '选择战斗卡片 3');
    await frame(page);
    for (let i = 0; i < 20; i++) {
      if ((await diagnostic(page)).controls.some(c => c.id === 'battle-attack' && c.enabled)) break;
      await frame(page, 100);
    }
    const before = await battle();
    expect(before.selected.slice(0, 3)).toEqual([false, false, true]);
    expect(before.enemyAttacking).toBe(false);
    expect((await diagnostic(page)).controls.some(c => c.id === 'battle-attack' && c.enabled)).toBe(true);

    const targetId = action === 'select' ? 'battle-card-0' : 'battle-attack';
    const target = (await diagnostic(page)).controls.find(c => c.id === targetId && c.enabled)!;
    const canvas = page.locator('#game-canvas');
    await canvas.focus();
    const box = (await canvas.boundingBox())!;
    await page.mouse.move(box.x + (target.bounds.x + target.bounds.width / 2) * box.width / 640,
      box.y + (target.bounds.y + target.bounds.height / 2) * box.height / 480);
    await canvas.evaluate((element, bounds) => {
      const box = element.getBoundingClientRect();
      const clientX = box.left + (bounds.x + bounds.width / 2) * box.width / 640;
      const clientY = box.top + (bounds.y + bounds.height / 2) * box.height / 480;
      element.dispatchEvent(new KeyboardEvent('keydown', { code: 'F1', key: 'F1', bubbles: true, cancelable: true }));
      element.dispatchEvent(new PointerEvent('pointerup', { pointerType: 'mouse', button: 0, clientX, clientY, bubbles: true }));
      window.__virtualLifeBevy!.input!({ frameMs: 1 });
    }, target.bounds);
    await expect.poll(async () => (await battle()).pendingHelp).toBe(true);
    const committed = await battle();
    expect(committed.help).toBe(false);
    if (action === 'select') {
      expect(committed.selected[0]).toBe(true);
    } else {
      expect(committed).toMatchObject({ cardCount: before.cardCount - 1, playerAttacking: true });
    }
    await frame(page, 1);
    await expect.poll(async () => (await battle()).help).toBe(true);
    expect(await battle()).toMatchObject({ cardCount: committed.cardCount, selected: committed.selected, playerAttacking: committed.playerAttacking });
    expect(errors).toEqual([]);
  });
}

test('ordinary battle selects and draws hover on the poll that unlocks the hand', async ({ page }) => {
  const errors = await open(page);
  await freeze(page);
  await importScenario(page, 'activity-battle-ordinary-playing');
  const canvas = page.locator('#game-canvas');
  const battle = async () => (await inspectState(page)).state.hostActivity.game;
  const box = (await canvas.boundingBox())!;
  const x = box.x + 273 * box.width / 640;
  const y = box.y + 388 * box.height / 480;
  await page.mouse.move(x, y);
  for (let i = 0; i < 14; i++) await frame(page, 1);
  expect(await battle()).toMatchObject({ clockMs: 2570, dealing: true, cardX: [129, 196, 263, 580, 580] });
  await canvas.evaluate((element, { clientX, clientY }) => {
    element.dispatchEvent(new PointerEvent('pointerup', {
      clientX, clientY, pointerId: 1, button: 0, buttons: 0, pointerType: 'mouse', isPrimary: true, bubbles: true,
    }));
    window.__virtualLifeBevy!.input!({ frameMs: 1 });
  }, { clientX: x, clientY: y });
  await expect.poll(async () => (await battle()).clockMs).toBe(2571);
  await ready(page);
  const after = await battle();
  expect(after).toMatchObject({
    dealing: false, selected: [false, false, true, false, false], attackPower: 27, defensePower: 6,
    drawnBitmaps: { hovered: { slot: 2, card: { kind: 1, attack: 27, defense: 6 } } },
  });
  expect(after.sounds).toContain('card');
  expect(after.layers).toContainEqual(expect.objectContaining({ resource: 'install/pm0e/ktl.flc', frame: 0, x: 260, y: 375 }));
  expect(errors).toEqual([]);
});

test('ordinary battle carries Escape from the reward warmup and dwell into the next count', async ({ page }) => {
  const errors=await open(page); await freeze(page); await importScenario(page,'activity-battle-ordinary-reward');
  expect((await snapshot(page)).pending).toMatchObject({kind:'battle',game:'ordinary',state:{phase:'reward'}});
  await frame(page, 1);
  expect((await snapshot(page)).pending?.state?.bonus?.valuePhase).toBe(1);
  await page.keyboard.press('Escape');
  let skipped=0;
  for(let guard=0;guard<8;guard++){
    const pending=(await snapshot(page)).pending;
    if(pending?.game!=='ordinary'||pending.state?.phase!=='reward')break;
    // The original skip is effective only after the introductory value phase.
    for(let init=0;init<3&&(await snapshot(page)).pending?.state?.bonus?.valuePhase!==2;init++)await frame(page,1601);
    expect((await snapshot(page)).pending?.state?.bonus?.valuePhase).toBe(2);
    await frame(page);
    expect((await snapshot(page)).pending?.state?.bonus?.valuePhase).toBe(3);
    skipped++;
    // The dwell does not read input. The next panel can consume this release.
    await page.keyboard.press('Escape');
    await frame(page,1501);
  }
  expect(skipped).toBe(2);
  const pending=(await snapshot(page)).pending;
  expect(pending?.game!=='ordinary'||pending.state?.phase!=='reward').toBe(true);
  expect((await diagnostic(page)).notice).not.toContain('未知的战斗操作'); expect(errors).toEqual([]);
});

test('original right-click skips the gas minigame reward counting through the core',async({page})=>{
  const errors=await open(page);await freeze(page);await importScenario(page,'activity-minigame-gas-reward');
  expect((await snapshot(page)).pending).toMatchObject({kind:'minigame',game:'gas',state:{phase:'reward'}});
  let skipped=0;
  for(let guard=0;guard<8;guard++){
    const pending=(await snapshot(page)).pending;if(pending?.game!=='gas'||pending.state?.phase!=='reward')break;
    for(let init=0;init<3&&(await snapshot(page)).pending?.state?.reward?.valuePhase!==2;init++)await frame(page,1601);
    expect((await snapshot(page)).pending?.state?.reward?.valuePhase).toBe(2);
    const canvas=await page.locator('#game-canvas').boundingBox();expect(canvas).not.toBeNull();
    await page.mouse.move(canvas!.x+canvas!.width/2,canvas!.y+canvas!.height/2);
    await page.mouse.down({button:'right'});
    await frame(page);
    await page.mouse.up({button:'right'});
    expect((await snapshot(page)).pending?.state?.reward?.valuePhase).toBe(3);
    await frame(page,1501);skipped++;
  }
  expect(skipped).toBeGreaterThan(0);const pending=(await snapshot(page)).pending;
  expect(pending?.game!=='gas'||pending.state?.phase!=='reward').toBe(true);expect(errors).toEqual([]);
});
