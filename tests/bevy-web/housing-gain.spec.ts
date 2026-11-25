// Browser plugin not available. Purchase with real mouse/keyboard input from a
// recorded public-command route; the test bridge only reads state/steps time.
import { expect, test, type Page, type TestInfo } from '@playwright/test';
import { createHash } from 'node:crypto';
import { control, diagnostic, freeze, importScenario, inspectState, open, ready } from './helpers';
import { differingPixels, png, type Pixels } from './images';

test.use({ viewport: { width: 640, height: 480 } });

const attributes = ['charm', 'morality', 'intelligence', 'stamina'] as const;
type Attribute = typeof attributes[number];
type Stats = Record<Attribute, number> & { money: number };
interface GainPanel {
  phase: string; selection: number; gainIndex: number; gainPhase: string; gainDigit: number;
  gainX: number; gainY: number; shownStats: Stats; oldStats: Stats;
}
const hudX: Record<Attribute, number> = { intelligence: 77, morality: 229, charm: 379, stamina: 530 };

async function panel(page: Page): Promise<GainPanel> {
  return (await inspectState(page)).presentation.profile._nativePanel;
}
async function step(page: Page, milliseconds = 115): Promise<void> {
  // RAFs do not acknowledge a software-rendered Bevy update. Send exactly one
  // frame and observe its consumption before another request may be issued.
  await ready(page);
  const before = (await inspectState(page)).presentation;
  await page.evaluate(frameMs => window.__virtualLifeBevy!.input!({ frameMs }), milliseconds);
  await expect.poll(async () => {
    const after = (await inspectState(page)).presentation;
    return { time: after.time_ms, frame: after.runtime.frame_number };
  }).toEqual({ time: before.time_ms + milliseconds, frame: before.runtime.frame_number + 1 });
  await ready(page);
}
async function until(page: Page, condition: (state: GainPanel) => boolean, limit = 70): Promise<void> {
  for (let frame = 0; frame < limit; frame++) {
    if (condition(await panel(page))) return;
    await step(page);
  }
  throw new Error('Housing presentation did not reach the expected bounded frame');
}
function crop(image: Pixels, x: number, y: number, width: number, height: number): Pixels {
  const rgba = new Uint8Array(width * height * 4);
  for (let row = 0; row < height; row++) {
    const from = ((y + row) * image.width + x) * 4;
    rgba.set(image.rgba.subarray(from, from + width * 4), row * width * 4);
  }
  return { width, height, rgba };
}
function hud(image: Pixels, attribute: Attribute): Pixels {
  return crop(image, hudX[attribute], 17, 110, 18);
}
async function screenshot(page: Page, info: TestInfo, name: string): Promise<Pixels> {
  await ready(page);
  const result = png(await page.locator('#game-canvas').screenshot({ path: info.outputPath(name + '.png') }));
  expect([result.width, result.height]).toEqual([640, 480]);
  return result;
}
async function move(page: Page, x: number, y: number): Promise<void> {
  const box = (await page.locator('#game-canvas').boundingBox())!;
  await page.mouse.move(box.x + x * box.width / 640, box.y + y * box.height / 480);
  await ready(page);
}

async function purchase(page: Page): Promise<{
  errors: string[]; consoleErrors: string[]; before: Stats; purchased: Awaited<ReturnType<typeof inspectState>>['state'];
}> {
  const consoleErrors: string[] = [];
  page.on('console', message => { if (message.type() === 'error') consoleErrors.push(message.text()); });
  const errors = await open(page);
  await expect(page.locator('#game-canvas')).toHaveAttribute('data-renderer', 'canvas2d');
  await freeze(page);
  await importScenario(page, 'housing-public');
  await control(page, '继续房产介绍');
  await page.keyboard.press('ArrowRight'); await ready(page);
  expect((await panel(page)).selection).toBe(1);
  const before = (await inspectState(page)).state;
  expect(before.stats.money).toBeGreaterThan(40_000);
  for (const attribute of attributes) expect(before.stats[attribute]).toBeLessThanOrEqual(9849);
  await control(page, '确定购买住宅');
  await expect.poll(async () => (await inspectState(page)).state.lastSeq).toBe(before.lastSeq + 1);
  const purchased = (await inspectState(page)).state;
  expect(purchased.housing).toMatchObject({ style: 1, investmentStage: 1 });
  expect(purchased.stats.money).toBe(before.stats.money - 40_000);
  for (const attribute of attributes) expect(purchased.stats[attribute]).toBe(before.stats[attribute] + 150);
  // Persist the computed gain panel while leaving the original effect active.
  await step(page, 1);
  expect(await panel(page)).toMatchObject({ phase: 'gain', gainIndex: 0, gainPhase: 'effect' });
  expect((await panel(page)).shownStats).toEqual((await panel(page)).oldStats);
  expect((await inspectState(page)).state).toEqual(purchased);
  await move(page, 620, 450);
  return { errors, consoleErrors, before: before.stats, purchased };
}

async function restoreLivePresentation(page: Page, info: TestInfo, expected: GainPanel): Promise<void> {
  const captured = await page.evaluate(async () => {
    const result = await window.__virtualLifeBevy!.inspect!();
    return { domain: result.domain, presentationJson: result.presentationJson };
  });
  expect(captured.domain.endsWith('}')).toBe(true);
  // Append the exact presentation JSON without parsing/re-encoding the domain
  // or u64 animation fields. Its production inner checksum remains untouched.
  const payload = captured.domain.slice(0, -1) + ',"presentation":' + captured.presentationJson + '}';
  const file = JSON.stringify({
    format: 'virtual-life-bevy-save', version: 1, savedAt: '2026-11-16T00:00:00.000Z',
    contentId: JSON.parse(captured.domain).contentHash, payload,
    checksum: createHash('sha256').update(payload).digest('hex'),
  });
  await info.attach('housing-public-partial.vlsave.json', { body: file, contentType: 'application/json' });
  const before = (await inspectState(page)).state;
  await page.reload(); await ready(page); await freeze(page);
  await control(page, '继续游戏');
  const picking = page.waitForEvent('filechooser');
  await control(page, '导入 .n2');
  await (await picking).setFiles({ name: 'housing-public-partial.vlsave.json', mimeType: 'application/json', buffer: Buffer.from(file) });
  await expect.poll(async () => (await diagnostic(page)).screen).toBe('Game');
  await ready(page);
  expect((await inspectState(page)).state).toEqual(before);
  expect(await panel(page)).toEqual(expected);
  await move(page, 620, 450);
}

for (const stage of ['effect', 'flying', 'landed'] as const) {
  test('housing Escape release settles only the current attribute during ' + stage, async ({ page }, info) => {
    const run = await purchase(page);
    const initialImage = await screenshot(page, info, 'housing-full-reward-before-animation');
    // The first effect really animates while the complete reward is already in
    // the domain and the visible HUD still shows its pre-purchase values.
    for (let frame = 0; frame < 5; frame++) {
      const clock = (await inspectState(page)).presentation.runtime.animations['native-housing-gain-effect-0'];
      if (clock?.frame > 0) break;
      await step(page);
    }
    expect((await inspectState(page)).presentation.runtime.animations['native-housing-gain-effect-0'].frame).toBeGreaterThan(0);
    const animatedImage = await screenshot(page, info, 'housing-effect-visible');
    expect(differingPixels(crop(animatedImage, 356, 160, 75, 75), crop(initialImage, 356, 160, 75, 75))).toBeGreaterThan(0);
    for (const attribute of attributes) expect(differingPixels(hud(animatedImage, attribute), hud(initialImage, attribute))).toBe(0);

    if (stage !== 'effect') {
      await until(page, state => state.gainPhase === 'digits' && state.gainDigit === 0 && state.gainY === 230);
      const waitingDigit = await screenshot(page, info, 'housing-digit-before-flight');
      await step(page, 1);
      expect(await panel(page)).toMatchObject({ gainPhase: 'digits', gainDigit: 0, gainY: 214 });
      const movingDigit = await screenshot(page, info, 'housing-digit-in-flight');
      expect(differingPixels(crop(movingDigit, 356, 214, 32, 56), crop(waitingDigit, 356, 214, 32, 56))).toBeGreaterThan(0);
    }
    if (stage === 'landed') {
      await until(page, state => state.gainPhase === 'digits' && state.gainDigit === 1);
      expect((await panel(page)).shownStats.charm).toBe(run.before.charm + 100);
      const beforeRestore = await screenshot(page, info, 'housing-hundred-landed-before-restore');
      await restoreLivePresentation(page, info, await panel(page));
      const afterRestore = await screenshot(page, info, 'housing-hundred-landed-restored');
      for (const attribute of attributes) expect(differingPixels(hud(afterRestore, attribute), hud(beforeRestore, attribute))).toBe(0);
    }
    const active = await panel(page);
    expect(active).toMatchObject({ phase: 'gain', gainIndex: 0, gainPhase: stage === 'effect' ? 'effect' : 'digits' });
    expect(active.shownStats.charm).toBe(run.before.charm + (stage === 'landed' ? 100 : 0));
    const beforeSkip = await screenshot(page, info, 'housing-' + stage + '-before-skip');

    // Neither button is a native skip source; the keyboard-only control must
    // not become the previous whole-screen click target again.
    const skip = (await diagnostic(page)).controls.find(control => control.id === 'native-housing-settlement-skip')!;
    expect(skip.bounds).toEqual({ x: 0, y: 0, width: 0, height: 0 });
    for (const button of ['left', 'right'] as const) {
      await move(page, 320, 300);
      await page.mouse.down({ button }); await ready(page);
      await page.mouse.up({ button }); await ready(page);
      expect(await panel(page)).toEqual(active);
      expect((await inspectState(page)).state).toEqual(run.purchased);
    }
    await move(page, 620, 450);
    await page.keyboard.down('Escape'); await ready(page);
    expect(await panel(page)).toEqual(active);
    await page.keyboard.down('Escape'); await ready(page); // Browser repeat=true.
    expect(await panel(page)).toEqual(active);
    expect((await inspectState(page)).state).toEqual(run.purchased);
    await page.keyboard.up('Escape'); await ready(page);
    await expect.poll(async () => (await panel(page)).gainIndex).toBe(1);
    const afterSkip = await panel(page);
    expect(afterSkip).toMatchObject({ phase: 'gain', gainIndex: 1, gainPhase: 'effect', gainDigit: 0, gainY: 230 });
    expect(afterSkip.shownStats.charm).toBe(run.purchased.stats.charm);
    for (const attribute of attributes.slice(1)) expect(afterSkip.shownStats[attribute]).toBe(run.before[attribute]);
    expect((await inspectState(page)).state).toEqual(run.purchased);
    const firstSettled = await screenshot(page, info, 'housing-' + stage + '-only-charm-settled');
    expect(differingPixels(hud(firstSettled, 'charm'), hud(beforeSkip, 'charm'))).toBeGreaterThan(0);
    for (const attribute of attributes.slice(1)) expect(differingPixels(hud(firstSettled, attribute), hud(beforeSkip, attribute))).toBe(0);

    // The following attribute continues its own animation instead of ending
    // the entire housing result. Its clock and pixels advance with no command.
    const followingBefore = await screenshot(page, info, 'housing-next-effect-start');
    for (let frame = 0; frame < 5; frame++) {
      const clock = (await inspectState(page)).presentation.runtime.animations['native-housing-gain-effect-1'];
      if (clock?.frame > 0) break;
      await step(page);
    }
    expect(await panel(page)).toMatchObject({ phase: 'gain', gainIndex: 1, gainPhase: 'effect' });
    const followingAfter = await screenshot(page, info, 'housing-next-effect-continued');
    expect(differingPixels(crop(followingAfter, 206, 160, 75, 75), crop(followingBefore, 206, 160, 75, 75))).toBeGreaterThan(0);
    expect((await inspectState(page)).state).toEqual(run.purchased);

    const settledImages = [firstSettled];
    for (let index = 1; index < attributes.length; index++) {
      await page.keyboard.press('Escape'); await ready(page);
      await expect.poll(async () => (await panel(page)).gainIndex).toBe(index + 1);
      const current = await panel(page);
      for (let attributeIndex = 0; attributeIndex < attributes.length; attributeIndex++) {
        const attribute = attributes[attributeIndex]!;
        expect(current.shownStats[attribute]).toBe(attributeIndex <= index ? run.purchased.stats[attribute] : run.before[attribute]);
      }
      expect((await inspectState(page)).state).toEqual(run.purchased);
      settledImages.push(await screenshot(page, info, 'housing-settled-' + attributes[index]));
    }
    const finalImage = settledImages.at(-1)!;
    for (let index = 0; index < attributes.length; index++) {
      const attribute = attributes[index]!;
      expect(differingPixels(hud(settledImages[index]!, attribute), hud(finalImage, attribute))).toBe(0);
      expect(differingPixels(hud(initialImage, attribute), hud(finalImage, attribute))).toBeGreaterThan(0);
    }
    await step(page, 1);
    await expect.poll(async () => (await inspectState(page)).state.lastSeq).toBe(run.purchased.lastSeq + 1);
    const completed = (await inspectState(page)).state;
    expect(completed.housing).toEqual(run.purchased.housing);
    expect(completed.stats).toEqual(run.purchased.stats);
    for (let frame = 0; frame < 3; frame++) await step(page, 1);
    expect((await inspectState(page)).state.lastSeq).toBe(completed.lastSeq);
    expect((await inspectState(page)).state.stats).toEqual(completed.stats);
    await info.attach('housing-settlement-observations.json', {
      body: JSON.stringify({ stage, before: run.before, creditedImmediately: run.purchased.stats,
        beforeSkip: active, afterCurrentSkip: afterSkip, purchaseSequence: run.purchased.lastSeq,
        completedSequence: completed.lastSeq }, null, 2), contentType: 'application/json',
    });
    expect(run.errors).toEqual([]); expect(run.consoleErrors).toEqual([]);
  });
}
