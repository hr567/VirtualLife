// Real browser pointer and keyboard edges. The explicit clock only waits for
// native animation phases; it does not select answers or change domain state.
import { readFileSync } from '../support/resources';
import { test, expect, type Page } from './reference';
import { control, diagnostic, freeze, importScenario, inspectState, open, ready } from './helpers';
import { differingPixels, keyedBmp, png } from './images';

test.use({ viewport: { width: 640, height: 480 } });
async function pending(page: Page): Promise<any> { return (await diagnostic(page)).snapshot.pending; }
async function step(page: Page, frameMs: number): Promise<void> {
  // A time step submitted during resource loading is deliberately discarded.
  await ready(page);
  const clock = (await pending(page)).state.clockMs;
  await page.evaluate(frameMs => window.__virtualLifeBevy!.input!({ frameMs }), frameMs);
  await expect.poll(async () => (await pending(page)).state.clockMs).toBe(clock + frameMs);
  await ready(page);
}
async function question(page: Page): Promise<void> {
  await importScenario(page, 'competition'); await control(page, '智力大赛');
  // The menu click can already supply the first buffered release on the welcome screen.
  if ((await pending(page)).state.phase === 'quizIntro') await control(page, '继续比赛');
  await expect.poll(async () => (await pending(page)).state.phase).toBe('quizQuestion');
  await step(page, 600); // Let the preceding mouse release expire.
}
async function answerPoint(page: Page, index: number): Promise<{ x: number; y: number }> {
  const target = (await diagnostic(page)).controls.find(c => c.id === `competition-answer-${index}` && c.enabled)!;
  expect(target).toBeDefined();
  const box = (await page.locator('#game-canvas').boundingBox())!;
  return { x: box.x + (target.bounds.x + 8) * box.width / 640, y: box.y + (target.bounds.y + 8) * box.height / 480 };
}
async function click(page: Page): Promise<void> {
  await page.mouse.down(); await ready(page); await page.mouse.up(); await ready(page);
}
async function selected(page: Page): Promise<number> {
  return (await inspectState(page)).presentation.profile._competitionAnswer ?? 0;
}
async function nextQuestion(page: Page): Promise<void> {
  for (let frames = 0; frames < 100 && (await pending(page)).state.phase === 'quizFeedback'; frames++) await step(page, 100);
  expect((await pending(page)).state.phase).toBe('quizQuestion');
  expect(await selected(page)).toBe(0);
}

test('quiz cursor shows both source cels and pressing empty space leaves the quiz intact', async ({ page }, info) => {
  const errors = await open(page);
  await freeze(page); await question(page);
  const manifest = JSON.parse(readFileSync('assets/manifest.json', 'utf8'));
  const hash = manifest.resources['install/harvest/f_mouse.bmp'].sha256;
  const cursor = readFileSync(manifest.objects.find((object: { sha256: string }) => object.sha256 === hash).path);
  const box = { x: 610, y: 440, width: 24, height: 24 };
  const capture = async (name: string) => {
    await ready(page);
    return png(await page.screenshot({ clip: box, path: info.outputPath(name + '.png') }));
  };
  await page.mouse.move(639, 479);
  const background = await capture('cursor-background');
  const before = (await inspectState(page)).state;
  await page.mouse.move(box.x, box.y);
  const normal = await capture('cursor-normal');
  await page.mouse.down();
  const pressed = await capture('cursor-pressed');
  expect(differingPixels(normal, keyedBmp(background, cursor, 0, 0, 0, 24))).toBe(0);
  expect(differingPixels(pressed, keyedBmp(background, cursor, 0, 0, 24, 24))).toBe(0);
  expect(differingPixels(normal, pressed)).toBeGreaterThan(0);
  await page.mouse.up(); await ready(page);
  expect((await inspectState(page)).state).toEqual(before);
  expect(errors).toEqual([]);
});

test('competition mouse selects on release, repeats or double clicks to answer, and resets the next choice', async ({ page }, info) => {
  const errors = await open(page);
  page.on('console', message => { if (message.type() === 'error') errors.push(message.text()); });
  await freeze(page); await question(page);
  await expect(page.locator('#game-canvas')).toHaveAttribute('data-renderer', 'webgpu');
  const before = (await pending(page)).state.exam.answered;
  const b = await answerPoint(page, 1);
  await page.mouse.move(b.x, b.y); await ready(page);
  expect(await selected(page)).toBe(0);
  await click(page);
  expect(await selected(page)).toBe(1);
  expect((await pending(page)).state.exam.answered).toBe(before);
  await step(page, 600); // A second ordinary click also commits the selected row.
  await click(page);
  await step(page, 1); // Keep presentation running for the committed answer.
  expect((await pending(page)).state.exam.answered).toBe(before + 1);
  expect((await pending(page)).state.phase).toBe('quizFeedback');
  expect(await selected(page)).toBe(0);
  await nextQuestion(page);
  const c = await answerPoint(page, 2);
  await page.mouse.dblclick(c.x, c.y, { delay: 80 }); await ready(page);
  expect((await pending(page)).state.exam.answered).toBe(before + 2);
  await page.screenshot({ path: info.outputPath('competition-mouse-feedback.png') });
  expect(errors).toEqual([]);
});

test('competition keyboard changes answers on release and sounds on press', async ({ page }, info) => {
  const errors = await open(page);
  page.on('console', message => { if (message.type() === 'error') errors.push(message.text()); });
  await freeze(page); await question(page);
  await expect(page.locator('#game-canvas')).toHaveAttribute('data-renderer', 'webgpu');
  await page.keyboard.down('KeyC'); await step(page, 1);
  expect(await selected(page)).toBe(0);
  await page.keyboard.up('KeyC'); await step(page, 1);
  expect(await selected(page)).toBe(2);
  expect((await inspectState(page)).presentation.runtime.one_shots.some((cue: any) => cue.id.startsWith('competition-answer-'))).toBe(false);
  await page.keyboard.down('ArrowUp'); await step(page, 1);
  expect(await selected(page)).toBe(2);
  expect((await inspectState(page)).presentation.runtime.one_shots.some((cue: any) => cue.id === 'competition-answer-select' && cue.resource_id === 'install/sound/a0/a0s03.wav')).toBe(true);
  await page.keyboard.up('ArrowUp'); await step(page, 1);
  expect(await selected(page)).toBe(1);
  const before = (await pending(page)).state.exam.answered;
  await page.keyboard.down('Enter'); await step(page, 1);
  expect((await pending(page)).state.exam.answered).toBe(before);
  expect((await inspectState(page)).presentation.runtime.one_shots.some((cue: any) => cue.id === 'competition-answer-confirm' && cue.resource_id === 'install/sound/a0/a0s04.wav')).toBe(true);
  await page.keyboard.up('Enter');
  // Observe the real release command before waiting for its feedback assets.
  await expect.poll(async () => (await pending(page)).state.exam.answered).toBe(before + 1);
  await step(page, 1);
  expect((await pending(page)).state.exam.answered).toBe(before + 1);
  expect(await selected(page)).toBe(0);
  await nextQuestion(page);
  await page.screenshot({ path: info.outputPath('competition-next-question.png') });
  expect(errors).toEqual([]);
});
