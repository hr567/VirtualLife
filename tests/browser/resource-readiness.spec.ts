import { test, expect, type Page } from './reference';
import { createHash } from 'node:crypto';
import { readFileSync } from '../support/resources';
import { control, diagnostic, freeze, importScenario, inspectState, open, ready, scenario } from './helpers';

test.use({ serviceWorkers: 'block', viewport: { width: 640, height: 480 } });

const { resources } = JSON.parse(readFileSync('assets/manifest.json', 'utf8'));

async function delayAsset(page: Page, id: string): Promise<() => void> {
  const { sha256 } = resources[id];
  let release!: () => void;
  const gate = new Promise<void>(resolve => { release = resolve; });
  await page.route(url => url.pathname.includes(sha256), async route => {
    await gate;
    await route.continue();
  });
  return release;
}

async function canvasHash(page: Page): Promise<string> {
  const data = await page.locator('#game-canvas').evaluate(canvas => window.__gpuFrames.read((canvas as HTMLCanvasElement)).canvas.toDataURL());
  return createHash('sha256').update(data).digest('hex');
}

async function canvasIsBlack(page: Page): Promise<boolean> {
  return page.locator('#game-canvas').evaluate(canvas => {
    const rgba = window.__gpuFrames.read((canvas as HTMLCanvasElement)).getImageData(0, 0, 640, 480).data;
    return rgba.every((value, index) => value === (index % 4 === 3 ? 255 : 0));
  });
}

async function competition(page: Page) {
  const snapshot = (await diagnostic(page)).snapshot;
  return (snapshot.pending as { state: {
    phase: string;
    animation?: { frame: number };
    beauty?: { phase: string };
    lastCorrect?: boolean;
  } }).state;
}

async function frame(page: Page, frameMs: number): Promise<void> {
  await page.evaluate(async frameMs => {
    window.__virtualLifeBevy!.input!({ frameMs });
    await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
  }, frameMs);
}

async function expectCompleteAfterLoad(page: Page, previous: string, release: () => void): Promise<void> {
  await expect.poll(async () => (await diagnostic(page)).loading).toBe(true);
  await freeze(page);
  expect(await canvasHash(page)).toBe(previous);
  release();
  await ready(page);
  expect(await canvasHash(page)).not.toBe(previous);
}

test('main-menu load waits for its background before drawing the slot list', async ({ page }) => {
  const release = await delayAsset(page, 'install/bmp/pm0801.bmp');
  try {
    const errors = await open(page);
    await freeze(page);
    const load = (await diagnostic(page)).controls.find(c => c.label === '继续游戏' && c.enabled)!;
    const canvas = (await page.locator('#game-canvas').boundingBox())!;
    await page.mouse.move(canvas.x + (load.bounds.x + load.bounds.width / 2) * canvas.width / 640,
      canvas.y + (load.bounds.y + load.bounds.height / 2) * canvas.height / 480);
    await page.mouse.down();
    await ready(page);
    const menu = await canvasHash(page);
    await page.mouse.up();
    await expect.poll(async () => (await diagnostic(page)).screen).toBe('Saves');
    expect((await diagnostic(page)).loading).toBe(true);
    await frame(page, 1);
    // The menu stays on the front surface until the whole list is ready.
    expect(await canvasHash(page)).toBe(menu);
    release();
    await ready(page);
    await expect.poll(async () => (await diagnostic(page)).controls.some(
      control => control.id === 'save-slot-0' && control.enabled,
    )).toBe(true);
    expect(await canvasHash(page)).not.toBe(menu);
    expect(await canvasIsBlack(page)).toBe(false);
    expect(errors).toEqual([]);
  } finally {
    release();
  }
});

test('competition menu waits for its last button bitmap', async ({ page }) => {
  const release = await delayAsset(page, 'install/harvest/fe_3.bmp');
  try {
    const errors = await open(page);
    await freeze(page);
    await importScenario(page, 'activity-competition-opening');
    await page.mouse.move(615, 345);
    for (let i = 0; i < 45 && (await competition(page)).animation?.frame !== 41; i++) {
      await frame(page, 101);
      await ready(page);
    }
    expect((await competition(page)).animation?.frame).toBe(41);
    const previous = await canvasHash(page);
    await frame(page, 101);
    expect((await competition(page)).phase).toBe('menu');
    await expectCompleteAfterLoad(page, previous, release);
    expect(errors).toEqual([]);
  } finally {
    release();
  }
});

test('competition keeps the runway visible while the judges animation loads', async ({ page }) => {
  const release = await delayAsset(page, 'install/harvest/put2.flc');
  try {
    const errors = await open(page);
    await freeze(page);
    await importScenario(page, 'activity-competition-menu');
    await control(page, '造型大赛');
    for (let i = 0; i < 6 && (await competition(page)).phase === 'intro'; i++) {
      await frame(page, 8_000);
      await ready(page);
    }
    expect((await competition(page)).phase).toBe('beauty');
    for (let i = 0; i < 330 && (await competition(page)).beauty?.phase !== 'judges'; i++) {
      await frame(page, 101);
      await ready(page);
    }
    expect((await competition(page)).beauty?.phase).toBe('judges');
    const previous = await canvasHash(page);
    await frame(page, 101);
    await expectCompleteAfterLoad(page, previous, release);
    expect(errors).toEqual([]);
  } finally {
    release();
  }
});

for (const [answer, asset] of [['A', 'r01.flc'], ['B', 'w01.flc']] as const) {
  test(`quiz answer ${answer} waits for its feedback animation`, async ({ page }) => {
    const release = await delayAsset(page, `install/harvest/${asset}`);
    try {
      const errors = await open(page);
      await freeze(page);
      await importScenario(page, 'activity-competition-menu');
      await control(page, '智力大赛');
      await frame(page, 600);
      await page.mouse.move(612, 345);
      await page.mouse.down();
      await ready(page);
      await page.mouse.up();
      await expect.poll(async () => (await competition(page)).phase).toBe('quizQuestion');
      await ready(page);
      if (answer === 'B') {
        await page.keyboard.down('KeyB');
        await frame(page, 1);
        await page.keyboard.up('KeyB');
        await expect.poll(async () => (await inspectState(page)).presentation.profile._competitionAnswer).toBe(1);
      }
      await page.keyboard.down('Enter');
      await ready(page);
      const previous = await canvasHash(page);
      await page.keyboard.up('Enter');
      await expect.poll(async () => (await competition(page)).phase).toBe('quizFeedback');
      expect((await competition(page)).lastCorrect).toBe(answer === 'A');
      await expectCompleteAfterLoad(page, previous, release);
      expect(errors).toEqual([]);
    } finally {
      release();
    }
  });
}

async function enterQuizWhileLoading(page: Page) {
  await freeze(page);
  await importScenario(page, 'activity-competition-menu');
  const { bounds } = (await diagnostic(page)).controls.find(c => c.enabled && c.label === '智力大赛')!;
  await page.mouse.move(bounds.x + bounds.width / 2, bounds.y + bounds.height / 2);
  await page.mouse.down();
  await ready(page);
  const menu = await canvasHash(page);
  await page.mouse.up();
  await expect.poll(async () => (await competition(page)).phase).toBe('quizIntro');
  await expect.poll(async () => (await diagnostic(page)).loading).toBe(true);
  return menu;
}

test('quiz welcome retains the competition menu until its commentary background is ready', async ({ page }) => {
  // The menu already loads the host FLC to install its palette section.
  const release = await delayAsset(page, 'install/harvest/fe_tk2.bmp');
  try {
    const errors = await open(page);
    const menu = await enterQuizWhileLoading(page);
    await frame(page, 1);
    await expectCompleteAfterLoad(page, menu, release);
    expect((await competition(page)).phase).toBe('quizIntro');
    expect(errors).toEqual([]);
  } finally {
    release();
  }
});

test('quiz processes a buffered welcome release after the score panel loads', async ({ page }) => {
  const release = await delayAsset(page, 'install/harvest/feng_bar.bmp');
  try {
    const errors = await open(page);
    const menu = await enterQuizWhileLoading(page);
    const welcomeSeq = Number((await diagnostic(page)).snapshot.lastSeq);
    await page.keyboard.press('ArrowDown');
    await page.mouse.move(625, 345);
    await page.mouse.down();
    await frame(page, 0);
    await page.mouse.up();
    await frame(page, 1);
    expect(await canvasIsBlack(page)).toBe(false);
    expect(await canvasHash(page)).toBe(menu);
    expect((await competition(page)).phase).toBe('quizIntro');
    expect((await diagnostic(page)).snapshot.lastSeq).toBe(welcomeSeq);
    release();
    await expect.poll(async () => (await competition(page)).phase).toBe('quizQuestion');
    await ready(page);
    await expect.poll(async () => (await diagnostic(page)).controls.some(
      control => control.enabled && control.id === 'competition-answer-down',
    )).toBe(true);
    expect((await diagnostic(page)).loading).toBe(false);
    expect((await diagnostic(page)).snapshot.lastSeq).toBe(welcomeSeq + 1);
    expect(await canvasHash(page)).not.toBe(menu);
    const selected = async () => (await inspectState(page)).presentation.profile._competitionAnswer ?? 0;
    expect(await selected()).toBe(0);
    await page.keyboard.down('ArrowDown');
    await frame(page, 1);
    await page.keyboard.up('ArrowDown');
    await expect.poll(selected).toBe(1);
    await page.keyboard.down('ArrowUp');
    await frame(page, 1);
    await page.keyboard.up('ArrowUp');
    await expect.poll(selected).toBe(0);
    const answer = (await diagnostic(page)).controls.find(control => control.id === 'competition-answer-1');
    expect(answer).toBeDefined();
    await frame(page, 600);
    await control(page, answer!.label);
    await expect.poll(selected).toBe(1);
    expect((await competition(page)).phase).toBe('quizQuestion');
    expect(errors).toEqual([]);
  } finally {
    release();
  }
});

for (const keepHeld of [true, false]) {
  test(`evaluation ${keepHeld ? 'resumes' : 'cancels'} a speed key pressed during loading`, async ({ page }) => {
    const release = await delayAsset(page, 'cd/data/evaluate/bg/edm02.bmp');
    const evaluation = async () => {
      const { snapshot } = await diagnostic(page);
      return (snapshot.pending as { state: { summary: { clockMs: number; speed: number; scrollY: number } } }).state.summary;
    };
    try {
      const errors = await open(page);
      await freeze(page);
      await control(page, '继续游戏');
      await control(page, '选择槽位 1');
      const picker = page.waitForEvent('filechooser');
      await control(page, '导入 .n2');
      await (await picker).setFiles(scenario('ending-win'));
      await expect.poll(async () => (await diagnostic(page)).screen).toBe('Game');
      await expect.poll(async () => (await diagnostic(page)).loading).toBe(true);
      await page.locator('#game-canvas').focus();
      await page.keyboard.down('KeyS');
      await frame(page, 200);
      expect((await evaluation()).clockMs).toBe(0);
      if (!keepHeld) {
        await page.keyboard.up('KeyS');
        await frame(page, 1);
      }
      release();
      await ready(page);
      await frame(page, 41);
      expect(await evaluation()).toMatchObject({
        clockMs: 41, speed: keepHeld ? -40 : -1, scrollY: keepHeld ? 423 : 462,
      });
      if (keepHeld) {
        await page.keyboard.up('KeyS');
        await frame(page, 41);
        expect(await evaluation()).toMatchObject({ clockMs: 82, speed: -1, scrollY: 422 });
      }
      expect(errors).toEqual([]);
    } finally {
      release();
    }
  });
}

test('help waits for its panel bitmap before covering the map', async ({ page }) => {
  await page.setViewportSize({ width: 740, height: 420 });
  const release = await delayAsset(page, 'install/help/hlppanel.bmp');
  try {
    const errors = await open(page);
    await freeze(page);
    await importScenario(page, 'map-seed-1');
    const { x, y, width, height } = (await page.locator('#game-canvas').boundingBox())!;
    const bounds = (await diagnostic(page)).controls.find(control => control.id === 'hud-help')!.bounds;
    await page.mouse.move(x + width * (bounds.x + bounds.width / 2) / 640,
      y + height * (bounds.y + bounds.height / 2) / 480);
    await page.mouse.down();
    await ready(page);
    const previous = await canvasHash(page);
    await page.mouse.up();
    await expect.poll(async () => (await diagnostic(page)).screen).toBe('Help');
    await expectCompleteAfterLoad(page, previous, release);
    expect(errors).toEqual([]);
  } finally {
    release();
  }
});

test.beforeEach(async ({page}) => { await page.addInitScript({path:"tests/browser/gpu-probe.js"}); });
