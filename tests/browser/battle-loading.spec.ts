import { expect, test, type Page } from '@playwright/test';
import { createHash } from 'node:crypto';
import { readFileSync } from '../support/resources';
import { advancePresentationFrame, control, diagnostic, freeze, importScenario, inspectState, open, ready, scenario } from './helpers';

test.use({ viewport: { width: 640, height: 480 }, serviceWorkers: 'block' });
const manifest = JSON.parse(readFileSync('assets/manifest.json', 'utf8'));
const rendering = JSON.parse(readFileSync('assets/catalog/rules.json', 'utf8')).battle.rendering;
const battle = async (page: Page) => (await inspectState(page)).state.hostActivity?.game;

async function holdResources(page: Page, resources: string[]) {
  const seen = new Set<string>();
  const releases = new Map<string, () => void>();
  for (const resource of resources) {
    const hash = manifest.resources[resource].sha256;
    const hold = new Promise<void>(resolve => { releases.set(resource, resolve); });
    await page.route(url => url.pathname.includes(hash), async route => {
      seen.add(resource);
      await hold;
      await route.continue();
    });
  }
  return { seen, release: (name: string) => releases.get(name)!(), releaseAll: () => releases.forEach(release => release()) };
}

async function pickSave(page: Page, file: string | { name: string; mimeType: string; buffer: Buffer }) {
  await control(page, '继续游戏');
  const choosing = page.waitForEvent('filechooser');
  await control(page, '导入 .n2');
  await (await choosing).setFiles(file);
  await expect.poll(async () => (await diagnostic(page)).screen).toBe('Game');
}

async function tapKey(page: Page, key: string) {
  await page.keyboard.down(key);
  await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
  await page.keyboard.up(key);
}

test('the school map fetches the first fight and reward art before entering combat', async ({ page }) => {
  const resources = [
    rendering.versusPlayerPortraits[1][26].resource, rendering.enemyActors[0][4].resource,
    rendering.effectOverlays[8].resource, rendering.playerStrongEffects[1][27].resource,
    rendering.bonus.gain.resource, 'install/bmp/skill.bmp',
  ];
  const waiting = new Set(resources.map(id => manifest.resources[id].sha256 as string));
  page.on('requestfinished', request => {
    for (const hash of waiting) if (request.url().includes(hash)) waiting.delete(hash);
  });
  const errors = await open(page); await freeze(page);
  await importScenario(page, 'map-park');
  // A frozen import has not run the first presentation tick on the map.
  await advancePresentationFrame(page, 1);
  const { state: before, presentation } = await inspectState(page);
  expect(presentation.runtime.preload_resources).toEqual(expect.arrayContaining(resources));
  await expect.poll(() => [...waiting], { timeout: 60_000 }).toEqual([]);
  expect((await diagnostic(page)).loading).toBe(false);
  expect((await inspectState(page)).state).toEqual(before);
  expect(errors).toEqual([]);
});

test('the first battle prepares both portraits, the guide and the hand before the doors move', async ({ page }, info) => {
  test.setTimeout(180_000);
  const errors = await open(page); await freeze(page);
  const openingFile = scenario('activity-battle-ordinary-opening');
  const source = JSON.parse(JSON.parse(readFileSync(openingFile, 'utf8')).payload).state.hostActivity.game;
  const enemyPortrait = rendering.versusEnemyPortraits[source.enemy].resource;
  const playerPortrait = rendering.versusPlayerPortraits[source.input.sex][26].resource;
  const lastGuidePage = rendering.effectOverlays[8].resource;
  const hand = rendering.cards[4].resource;
  const delayed = [enemyPortrait, playerPortrait, lastGuidePage, rendering.panels[5].resource, hand];
  const gate = await holdResources(page, delayed);
  try {
    await pickSave(page, openingFile);
    // The notice expires after two seconds even if the requests are still held.
    await Promise.all([
      expect(page.getByRole('status').filter({ hasText: '正在准备下一幕' })).toBeVisible(),
      expect.poll(() => [...gate.seen].sort()).toEqual([...delayed].sort()),
      expect.poll(async () => (await diagnostic(page)).loading).toBe(true),
    ]);
    for (const resource of delayed.slice(0, -1)) gate.release(resource);
    await page.evaluate(() => window.__virtualLifeBevy!.input!({ frameMs: 1200 }));
    await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
    expect(await battle(page)).toMatchObject({ phase: 'opening', clockMs: source.clockMs,
      openingLeftX: source.openingLeftX, openingRightX: source.openingRightX });
    gate.release(hand);
    await ready(page);
    for (let i = 0; i < 26 && (await battle(page)).phase === 'opening'; i++) await advancePresentationFrame(page, 1);
    expect(await battle(page)).toMatchObject({ phase: 'intro', help: true, helpPage: 0 });
    const waits = await page.evaluateHandle(() => {
      const events: boolean[] = [];
      window.addEventListener('virtual-life-loading', event => events.push((event as CustomEvent).detail));
      return events;
    });
    for (let i = 1; i <= 9; i++) {
      await tapKey(page, 'Enter');
      await advancePresentationFrame(page, 1);
      expect(await battle(page)).toMatchObject({ helpPage: i, help: i < 9 });
      expect((await diagnostic(page)).loading).toBe(false);
      if (i < 9) {
        await advancePresentationFrame(page, 1);
        // ready() also returns after a transient wait. Catch those waits here.
        expect(await waits.jsonValue()).toEqual([]);
      }
    }
    await ready(page);
    await expect.poll(async () => (await diagnostic(page)).controls.some(c => c.id === 'battle-start' && c.enabled)).toBe(true);
    await page.locator('#game-canvas').screenshot({ path: info.outputPath('battle-dialogue-assets-ready.png') });
    expect(errors).toEqual([]);
  } finally { gate.releaseAll(); }
});

test('an Enter pressed during dialogue loading and the first F1 each take effect once', async ({ page }) => {
  const errors = await open(page); await freeze(page);
  const envelope = JSON.parse(readFileSync(scenario('activity-battle-ordinary-intro'), 'utf8'));
  const exact = JSON as unknown as {
    parse(text: string, reviver: (key: string, value: unknown, context: { source: string }) => unknown): any;
    rawJSON(text: string): unknown;
  };
  const save = exact.parse(envelope.payload, (_key, value, context) =>
    typeof value === 'number' ? exact.rawJSON(context.source) : value);
  const hash = (value: string) => createHash('sha256').update(value).digest('hex');
  expect(hash(JSON.stringify(save.state))).toBe(save.checksum);
  for (const state of [save.state.hostActivity.game, save.state.pending.state]) {
    state.help = false; state.showOpening = false; state.helpPage = 9;
    // This controlled import starts on dialogue, after the guide has closed.
    // Keeping its last submitted page would restore the guide over the panel.
    delete state.drawnHelp;
  }
  save.checksum = hash(JSON.stringify(save.state));
  envelope.payload = JSON.stringify(save);
  envelope.checksum = hash(envelope.payload);
  const panel = rendering.panels[5].resource;
  const gate = await holdResources(page, [panel]);
  try {
    await pickSave(page, { name: 'dialogue-loading.vlsave.json', mimeType: 'application/json', buffer: Buffer.from(JSON.stringify(envelope)) });
    await expect.poll(() => gate.seen.has(panel)).toBe(true);
    await expect.poll(async () => (await diagnostic(page)).loading).toBe(true);
    await page.locator('#game-canvas').focus(); await tapKey(page, 'Enter');
    await expect.poll(async () => (await battle(page))?.pendingStart).toBe(true);
    expect(await battle(page)).toMatchObject({ phase: 'intro', clockMs: 1846, help: false });
    gate.release(panel);
    await ready(page);
    expect((await diagnostic(page)).controls.some(c => c.id === 'battle-start' && c.enabled)).toBe(true);
    await advancePresentationFrame(page, 1);
    expect(await battle(page)).toMatchObject({ phase: 'playing', help: false });
    await tapKey(page, 'F1');
    await expect.poll(async () => (await battle(page)).pendingHelp).toBe(true);
    await advancePresentationFrame(page, 1);
    expect(await battle(page)).toMatchObject({ phase: 'playing', help: true, helpPage: 0 });
    expect(errors).toEqual([]);
  } finally { gate.releaseAll(); }
});

test('reopening help buffers F1 but does not replay clicks through the outgoing guide', async ({ page }) => {
  const errors = await open(page); await freeze(page);
  await importScenario(page, 'activity-battle-ordinary-playing');
  for (let i = 0; i < 20 && !(await diagnostic(page)).controls.some(c => c.id === 'battle-card-0' && c.enabled); i++) {
    await advancePresentationFrame(page, 1);
  }
  await control(page, '选择战斗卡片 1');
  await advancePresentationFrame(page, 16);
  for (let i = 0; i < 20 && !(await diagnostic(page)).controls.some(c => c.id === 'battle-attack' && c.enabled); i++) {
    await advancePresentationFrame(page, 100);
  }
  expect((await diagnostic(page)).controls.some(c => c.id === 'battle-attack' && c.enabled)).toBe(true);
  const original = await battle(page);
  expect(original.selected[0]).toBe(true);
  await page.locator('#game-canvas').focus();
  await tapKey(page, 'F1'); await advancePresentationFrame(page, 1);
  expect(await battle(page)).toMatchObject({ help: true, helpPage: 0 });
  for (let i = 1; i <= 9; i++) {
    await tapKey(page, 'Enter'); await advancePresentationFrame(page, 1);
    if (i < 9) await advancePresentationFrame(page, 1);
  }
  expect(await battle(page)).toMatchObject({ help: false, helpPage: 9, selected: original.selected });
  await page.mouse.click(137, 390);
  await page.mouse.click(488, 393);
  await tapKey(page, 'F1');
  await expect.poll(async () => (await battle(page)).pendingHelp).toBe(true);
  expect(await battle(page)).toMatchObject({ selected: original.selected, cardCount: original.cardCount, playerAttacking: false });
  for (let i = 0; i < 3 && !(await battle(page)).help; i++) await advancePresentationFrame(page, 1);
  expect(await battle(page)).toMatchObject({ help: true, helpPage: 0, selected: original.selected });
  expect(errors).toEqual([]);
});

test('battle music keeps playing while an optional guide is waiting for a page', async ({ page }) => {
  const errors = await open(page);
  const pageNine = rendering.effectOverlays[8].resource;
  const gate = await holdResources(page, [pageNine]);
  try {
    await importScenario(page, 'activity-battle-ordinary-playing');
    const track = () => page.evaluate(async () => {
      const sample = await window.__virtualLifeBevy!.inspect!() as unknown as { audio: { id: string; entity: string; paused: boolean | null; positionMs: number | null }[] };
      return sample.audio.find(row => row.id === 'battle-music');
    });
    await expect.poll(async () => (await track())?.paused).toBe(false);
    await control(page, '战斗帮助', false);
    await expect.poll(() => gate.seen.has(pageNine)).toBe(true);
    await expect.poll(async () => (await diagnostic(page)).loading).toBe(true);
    const before = (await track())!;
    const clock = (await battle(page)).clockMs;
    await expect.poll(async () => {
      const now = await track();
      return now?.entity === before.entity && now?.paused === false && (now.positionMs ?? 0) >= (before.positionMs ?? 0) + 150;
    }).toBe(true);
    expect((await battle(page)).clockMs).toBe(clock);
    gate.release(pageNine);
    await ready(page);
    expect(await battle(page)).toMatchObject({ help: true });
    expect(errors).toEqual([]);
  } finally { gate.releaseAll(); }
});
