// Real input exercises the original map dispatcher (00414ee0) and its eight
// always-visible controlled-die buttons (00408cfd), independently of DOM UI.
import { test, expect, type Page, type TestInfo } from '@playwright/test';
import { control, diagnostic, freeze, importScenario, inspectState, open, ready } from './helpers';

test.use({ viewport: { width: 640, height: 480 } });
async function setup(page: Page, info: TestInfo, scenario = 'controlled-dice'): Promise<string[]> {
  const errors = await open(page);
  page.on('console', message => { if (message.type() === 'error') errors.push(message.text()); });
  await freeze(page); await importScenario(page, scenario);
  await page.locator('#game-canvas').focus(); await ready(page);
  const renderer = 'canvas2d';
  await expect(page.locator('#game-canvas')).toHaveAttribute('data-renderer', renderer);
  const actual = await page.locator('#game-canvas').getAttribute('data-renderer');
  expect(actual).toBe('canvas2d');
  await info.attach('verified-renderer', { body: JSON.stringify({ expected: renderer, actual }), contentType: 'application/json' });
  return errors;
}
async function choices(page: Page): Promise<string[]> {
  return (await diagnostic(page)).controls.filter(control => control.enabled && /^dice-[0-7]$/.test(control.id)).map(control => control.label);
}
async function move(page: Page, x: number, y: number): Promise<void> {
  const canvas = await page.locator('#game-canvas').boundingBox(); expect(canvas).not.toBeNull();
  await page.mouse.move(canvas!.x + x * canvas!.width / 640, canvas!.y + y * canvas!.height / 480);
  await ready(page);
}
function dieResource(presentation: any): string | undefined {
  return presentation.runtime.sequence?.cues.flatMap((cue: any) => cue.motion?.frames ?? []).find((frame: any) => frame.die)?.die[0];
}
const labels = Array.from({ length: 8 }, (_, index) => `选择 ${index + 1} 点`);

for (const value of [1, 8]) {
  test(`attached spirit exposes eight choices immediately and ${value} commits only on pointer release`, async ({ page }, info) => {
    const errors = await setup(page, info);
    expect((await diagnostic(page)).snapshot.canChooseDie).toBe(true);
    expect(await choices(page)).toEqual(labels);
    expect((await diagnostic(page)).controls.some(control => control.id === 'roll' && control.enabled)).toBe(true);
    const before = await inspectState(page);
    // The native dispatcher handles Enter and F; these extra shortcuts never
    // open a menu or submit a roll, including while all choices are visible.
    for (const key of ['Space', '1', '2', '3', '4', '5', '6', '7', '8']) {
      await page.keyboard.down(key); await ready(page);
      expect((await inspectState(page)).state).toEqual(before.state);
      await page.keyboard.up(key); await ready(page);
      expect((await inspectState(page)).state).toEqual(before.state);
      expect(await choices(page)).toEqual(labels);
    }
    await move(page, 120 + (value - 1) * 51 + 25, 438);
    await page.mouse.down(); await ready(page);
    expect((await inspectState(page)).state).toEqual(before.state);
    await page.screenshot({ path: info.outputPath(`controlled-die-${value}-held.png`) });
    await page.mouse.up(); await ready(page);
    await expect.poll(async () => (await inspectState(page)).state.lastSeq).toBe(before.state.lastSeq + 1);
    const after = await inspectState(page);
    expect(dieResource(after.presentation)).toBe(`install/ani/pm06a${value + 14}.flc`);
    expect((await diagnostic(page)).controls.every(control => !control.enabled)).toBe(true);
    await page.keyboard.press('Enter'); await ready(page);
    expect((await inspectState(page)).state).toEqual(after.state);
    expect(errors).toEqual([]);
  });
}

for (const trigger of ['cannon', 'Enter']) {
  test(`${trigger} still rolls randomly while all eight chosen-die buttons are available`, async ({ page }, info) => {
    const errors = await setup(page, info);
    expect(await choices(page)).toEqual(labels);
    const before = await inspectState(page);
    // The independently recovered original MSVC random stream, 0045dec1.
    const nextRandom = ((Math.imul(before.state.rng.state, 0x343fd) + 0x269ec3) >>> 16) & 0x7fff;
    const rolled = nextRandom % 8 + 1;
    if (trigger === 'cannon') {
      await move(page, 585, 435);
      await page.mouse.down(); await ready(page);
      expect((await inspectState(page)).state).toEqual(before.state);
      await page.mouse.up();
    } else await page.keyboard.down('Enter');
    await ready(page);
    await expect.poll(async () => (await inspectState(page)).state.lastSeq).toBe(before.state.lastSeq + 1);
    const after = await inspectState(page);
    expect(dieResource(after.presentation)).toBe(`install/ani/pm06a${rolled + 14}.flc`);
    expect(after.state.rng.draws).toBeGreaterThan(before.state.rng.draws);
    if (trigger === 'Enter') { await page.keyboard.up('Enter'); await ready(page); }
    expect((await inspectState(page)).state).toEqual(after.state);
    await page.screenshot({ path: info.outputPath(`controlled-die-random-${trigger}.png`) });
    expect(errors).toEqual([]);
  });
}

for (const scenario of ['map-seed-1', 'map-desert']) {
  test(`workstar exposes the original choices immediately on ${scenario}`, async ({ page }, info) => {
    const errors = await setup(page, info, scenario);
    expect((await diagnostic(page)).snapshot.canChooseDie).toBe(false);
    expect(await choices(page)).toEqual([]);
    const before = await inspectState(page);
    await page.keyboard.press('Space'); await ready(page);
    expect((await inspectState(page)).state).toEqual(before.state);
    for (const letter of 'workstar') {
      await page.keyboard.down(letter); await ready(page);
      await page.keyboard.up(letter); await ready(page);
    }
    expect((await diagnostic(page)).snapshot.canChooseDie).toBe(true);
    expect(await choices(page)).toEqual(labels);
    expect((await inspectState(page)).state.turn).toBe(before.state.turn);
    expect((await inspectState(page)).state.rng).toEqual(before.state.rng);
    await page.screenshot({ path: info.outputPath(`${scenario}-workstar-choices.png`) });
    await control(page, '选择 3 点');
    expect(dieResource((await inspectState(page)).presentation)).toBe('install/ani/pm06a17.flc');
    expect(errors).toEqual([]);
  });
}

for (const value of [1, 7]) {
  test(`shared dice boundary ${value}/${value + 1} releases the lower original choice`, async ({ page }, info) => {
    const errors = await setup(page, info);
    expect(await choices(page)).toEqual(labels);
    const before = await inspectState(page);
    await move(page, 120 + value * 51, 438);
    expect((await inspectState(page)).presentation.hover).toBeNull();
    await page.mouse.down(); await ready(page);
    const held = await inspectState(page);
    expect(held.state).toEqual(before.state);
    expect(held.presentation.hover).toBeNull();
    expect(held.presentation.pressed).toBeNull();
    await page.screenshot({ path: info.outputPath(`shared-dice-${value}-${value + 1}-held.png`) });
    await page.mouse.up(); await ready(page);
    await expect.poll(async () => (await inspectState(page)).state.lastSeq).toBe(before.state.lastSeq + 1);
    const after = await inspectState(page);
    expect(dieResource(after.presentation)).toBe(`install/ani/pm06a${value + 14}.flc`);
    await page.keyboard.press('Enter'); await ready(page);
    expect((await inspectState(page)).state).toEqual(after.state);
    await page.screenshot({ path: info.outputPath(`shared-dice-${value}-${value + 1}-selected.png`) });
    expect(errors).toEqual([]);
  });
}
