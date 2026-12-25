import { expect, test, type Page, type TestInfo } from './reference';
import { createHash } from 'node:crypto';
import { readFileSync } from '../support/resources';
import { advancePresentationFrame, control, diagnostic, freeze, importScenario, inspectState, open, ready, scenario } from './helpers';
import { bmp, keyedBmp, png, type Pixels } from './images';

test.use({ viewport: { width: 640, height: 480 }, deviceScaleFactor: 1 });

async function picture(page: Page, info: TestInfo, label: string): Promise<Pixels> {
  const canvas = page.locator('#game-canvas');
  const bytes = await canvas.screenshot({ path: info.outputPath(`${label}.png`) });
  return png(bytes);
}

function rgb(picture: Pixels, x: number, y: number): number[] {
  const start = (y * picture.width + x) * 4;
  return [...picture.rgba.subarray(start, start + 3)];
}

async function importModifiedState(page: Page, name: string, modify: (state: Record<string, any>) => void) {
  const envelope = JSON.parse(readFileSync(scenario(name), 'utf8'));
  const exact = JSON as unknown as {
    parse(text: string, reviver: (key: string, value: unknown, context: { source: string }) => unknown): any;
    rawJSON(text: string): unknown;
  };
  const save = exact.parse(envelope.payload, (_key, value, context) =>
    typeof value === 'number' ? exact.rawJSON(context.source) : value);
  const hash = (data: string) => createHash('sha256').update(data).digest('hex');
  expect(hash(JSON.stringify(save.state))).toBe(save.checksum);
  modify(save.state);
  save.checksum = hash(JSON.stringify(save.state));
  envelope.payload = JSON.stringify(save);
  envelope.checksum = hash(envelope.payload);
  await control(page, '继续游戏');
  const choosing = page.waitForEvent('filechooser');
  await control(page, '导入 .n2');
  await (await choosing).setFiles({ name: `${name}.vlsave.json`, mimeType: 'application/json', buffer: Buffer.from(JSON.stringify(envelope)) });
  await expect.poll(async () => (await diagnostic(page)).screen).toBe('Game');
  await ready(page);
}

test('a held hammer strike shows its impact and keeps other input from moving it', async ({ page }, info) => {
  const errors = await open(page);
  await freeze(page);
  await importScenario(page, 'hammer-public');
  await page.locator('#game-canvas').focus();
  const game = async () => (await inspectState(page)).state.pending.state;
  const hammerPoint = async () => (await inspectState(page)).presentation.pointer;
  const source = await game();
  const target = source.targets[0];
  const x = target.x + 38, y = target.y - 28;

  await page.keyboard.down('Numpad1');
  await expect.poll(async () => (await game()).pointer).toEqual([x, y]);
  await ready(page);
  const down = await picture(page, info, 'held-keyboard-strike');
  expect(rgb(down, x + 20, y + 18)).toEqual([0, 0, 0]);

  await page.keyboard.down('Numpad2');
  await page.keyboard.down('Numpad1');
  await page.mouse.move(430, 80);
  await page.mouse.down();
  await ready(page);
  expect(await hammerPoint()).toEqual([x, y]);
  expect((await game()).pointer).toEqual([x, y]);
  expect(rgb(await picture(page, info, 'competing-input'), x + 20, y + 18)).toEqual([0, 0, 0]);
  await page.mouse.up();
  await page.keyboard.up('Numpad2');
  // Sample competing releases while Numpad1 still owns the strike. If all
  // releases share a frame, the mouse can legitimately move the idle hammer.
  await ready(page);
  expect(await hammerPoint()).toEqual([x, y]);
  await page.keyboard.up('Numpad1');
  await ready(page);
  expect(rgb(await picture(page, info, 'released-keyboard-strike'), x + 20, y + 18)).toEqual([179, 63, 11]);

  await page.mouse.move(395, 100);
  await page.mouse.down();
  await expect.poll(async () => (await game()).pointer).toEqual([395, 100]);
  await ready(page);
  expect(rgb(await picture(page, info, 'held-mouse-strike'), 415, 118)).toEqual([0, 0, 0]);
  await page.keyboard.down('Numpad3');
  await ready(page);
  expect((await game()).pointer).toEqual([395, 100]);
  await page.keyboard.up('Numpad3');
  await page.mouse.up();
  await ready(page);
  expect(rgb(await picture(page, info, 'released-mouse-strike'), 415, 118)).toEqual([179, 63, 11]);
  expect(errors).toEqual([]);
});

test('closing fishing instructions immediately shows the bear and fish', async ({ page }, info) => {
  const errors = await open(page);
  await freeze(page);
  await importModifiedState(page, 'activity-minigame-gas-ready', ({ hostActivity: { game }, pending: { state: pending } }) => {
    for (const key of ['animations', 'targets']) {
      game[key][0].decodedFrame = -1;
      const fields = Object.entries({ ...pending[key][0], decodedFrame: -1 });
      fields.sort(([left], [right]) => left.localeCompare(right));
      pending[key][0] = Object.fromEntries(fields);
    }
  });
  await page.locator('#game-canvas').focus();
  await page.keyboard.down('Enter');
  await ready(page);
  await page.keyboard.up('Enter');
  await expect.poll(async () => (await inspectState(page)).state.pending.state.phase).toBe('playing');
  await advancePresentationFrame(page, 16);
  const state = (await inspectState(page)).state.pending.state;
  expect(state.clockMs).toBe(16);
  expect(state.animations[0].decodedFrame).toBe(-1);
  expect(state.targets[0].decodedFrame).toBe(-1);
  const image = await picture(page, info, 'fishing-first-frame');
  expect(rgb(image, 240, 195)).toEqual([72, 64, 48]);
  expect(rgb(image, 255, 240)).toEqual([228, 228, 244]);
  expect(rgb(image, 446, 348)).toEqual([132, 180, 204]);
  expect(errors).toEqual([]);
});

test('tracking leaves the board clear while showing how to start the shuffle', async ({ page }, info) => {
  const errors = await open(page);
  await freeze(page);
  await importScenario(page, 'activity-minigame-tracking-memorize');
  await page.locator('#game-canvas').focus();
  const memorize = await picture(page, info, 'tracking-memorize');
  expect(rgb(memorize, 365, 323)).toEqual([66, 165, 57]);
  expect(rgb(memorize, 183, 16)).toEqual([23, 43, 45]);
  const showsText = () => {
    for (let x = 200; x < 440; x++) {
      for (let y = 20; y < 39; y++) {
        if (rgb(memorize, x, y)[0]! > 180) return true;
      }
    }
    return false;
  };
  expect(showsText()).toBe(true);
  await page.keyboard.down('Enter');
  await expect.poll(async () => (await inspectState(page)).state.pending.state.phase).toBe('shuffleWait');
  await page.keyboard.up('Enter');
  expect((await diagnostic(page)).controls.some(control => control.id === 'tracking-next')).toBe(false);
  const shuffle = await picture(page, info, 'tracking-shuffle-wait');
  expect(rgb(shuffle, 183, 16)).not.toEqual([23, 43, 45]);
  expect(errors).toEqual([]);
});

test('Firebee shows the small enemy projectile and the larger player projectile', async ({ page }, info) => {
  const errors = await open(page);
  await freeze(page);
  await importScenario(page, 'activity-minigame-firebee-playing');
  await page.locator('#game-canvas').focus();
  const game = async () => (await inspectState(page)).state.pending.state;
  await page.evaluate(() => {
    window.addEventListener('keydown', event => {
      // Fire is an edge. Advance the frozen game on the same visible frame.
      if (event.code === 'Space') window.__virtualLifeBevy!.input!({ frameMs: 400 });
    }, { capture: true, once: true });
  });
  await page.keyboard.down('Space');
  await expect.poll(async () => (await game()).drawnPlayerShots.length).toBeGreaterThan(0);
  await page.keyboard.up('Space');
  let state = await game();
  const visibleEnemy = (shots: [number, number][]) => shots.find(([, y]) => y >= 66 && y < 330);
  for (let i = 0; i < 22 && !visibleEnemy(state.drawnEnemyShots); i++) {
    await advancePresentationFrame(page, 17);
    state = await game();
  }
  expect(state.drawnPlayerShots.length).toBeGreaterThan(0);
  expect(visibleEnemy(state.drawnEnemyShots)).toBeDefined();
  const screen = await picture(page, info, 'firebee-player-and-enemy-projectiles');
  const manifest = JSON.parse(readFileSync('assets/manifest.json', 'utf8'));
  for (const [name, shot, size] of [
    ['shut01', state.drawnPlayerShots[0], 20],
    ['shut02', visibleEnemy(state.drawnEnemyShots), 9],
  ] as const) {
    const hash = manifest.resources[`install/firebee/${name}.bmp`].sha256;
    const bytes = readFileSync(manifest.objects.find((object: { sha256: string }) => object.sha256 === hash).path);
    const sprite = bmp(bytes);
    expect([sprite.width, sprite.height]).toEqual([size, size]);
    const [x, y] = shot as [number, number];
    const stamp = keyedBmp({ width: size, height: size, rgba: new Uint8Array(size * size * 4) }, bytes, 0, 0, 0, size);
    let samples = 0;
    for (let row = 0; row < size; row++) {
      for (let col = 0; col < size; col++) {
        if (stamp.rgba[(row * size + col) * 4 + 3] === 0) continue;
        expect(rgb(screen, x + col, y + row)).toEqual(rgb(stamp, col, row));
        samples++;
      }
    }
    expect(samples).toBeGreaterThan(15);
  }
  expect(errors).toEqual([]);
});

test('lightning reaches the upper board and its dark frame excludes the fire glow', async ({ page }, info) => {
  const errors = await open(page);
  await freeze(page);
  await importModifiedState(page, 'activity-minigame-fire-playing', ({ hostActivity: { game }, pending: { state: pending } }) => {
    for (const state of [game, pending]) {
      Object.assign(state, { winStage: 1, fireFlash: true, flashAt: state.clockMs, flashDelay: 1000,
        lightningActive: true, lightningFrame: 0, lightningAt: state.clockMs });
    }
  });
  const bright = await picture(page, info, 'fire-lightning-bright');
  expect(rgb(bright, 464, 69)[0]).toBeGreaterThan(41);
  await advancePresentationFrame(page, 81);
  const state = (await inspectState(page)).state.pending.state;
  expect(state).toMatchObject({ lightningActive: true, lightningFrame: 1, fireFlash: true });
  const dark = await picture(page, info, 'fire-lightning-dark');
  expect(rgb(dark, 464, 69)).toEqual([41, 57, 115]);
  expect(rgb(dark, 464, 70)).toEqual([33, 49, 66]);
  expect(errors).toEqual([]);
});

function originalBmp(resource: string) {
  const manifest = JSON.parse(readFileSync('assets/manifest.json', 'utf8'));
  const hash = manifest.resources[resource].sha256;
  return bmp(readFileSync(manifest.objects.find((object: { sha256: string }) => object.sha256 === hash).path));
}

test('a student finishing combat sees the original school-stage reward once', async ({ page }, info) => {
  const errors = await open(page);
  await freeze(page);
  await importScenario(page, 'activity-battle-ordinary-reward');
  const cue = async () => (await inspectState(page)).presentation.runtime.sequence?.cues[0]?.kind;
  const game = (await inspectState(page)).state.hostActivity.game;
  expect(game.input).toMatchObject({ stage: 2, career: -1, sex: 1 });
  await page.mouse.down({ button: 'right' });
  for (let i = 0; i < 20 && (await cue()) !== 'skill-award'; i++) await advancePresentationFrame(page, 2000);
  await page.mouse.up({ button: 'right' });
  expect(await cue()).toBe('skill-award');
  await ready(page);
  const canvas = page.locator('#game-canvas');
  await expect(canvas).toHaveAttribute('aria-label', /初中.*每次战斗金钱加500/);
  await expect(canvas).not.toHaveAttribute('aria-label', /医生/);
  expect((await diagnostic(page)).snapshot.stats).toMatchObject({ money: game.money + 500 });
  const original = originalBmp('install/bmp/skill.bmp');
  const actual = await picture(page, info, 'student-battle-skill');
  // Exclude the actor, labels and the palette entries installed by the FLC.
  let matching = 0;
  for (let y = 0; y < 480; y += 17) for (let x = 0; x < 310; x += 17) {
    const expected = rgb(original, x, y);
    if (rgb(actual, x, y).every((value, i) => Math.abs(value - expected[i]!) <= 4)) matching++;
  }
  expect(matching).toBeGreaterThan(500);
  await advancePresentationFrame(page, 5000);
  expect(await cue()).toBe('skill-award');
  await canvas.focus();
  await page.keyboard.press('Escape');
  await expect.poll(cue).not.toBe('skill-award');
  expect((await diagnostic(page)).snapshot.stats).toMatchObject({ money: game.money + 500 });
  expect(errors).toEqual([]);
});

test('allocating growth awards the programmer bonus once and waits for confirmation', async ({ page }, info) => {
  const errors = await open(page);
  await freeze(page);
  await importModifiedState(page, 'activity-native-allocation-preview', state => {
    state.legacyPlayer.memory[0x004b6508 + 23 * 2 - 0x004b6478] = 3;
  });
  await control(page, '确定');
  await control(page, '自动分配');
  await control(page, '确定');
  const canvas = page.locator('#game-canvas');
  const cue = async () => (await inspectState(page)).presentation.runtime.sequence?.cues[0]?.kind;
  await expect.poll(cue).toBe('skill-award');
  await expect(canvas).toHaveAttribute('aria-label', /程序员专业级.*经过起始点体能加1200/);
  expect((await diagnostic(page)).snapshot.stats).toMatchObject({ stamina: 1425 });
  await advancePresentationFrame(page, 5000);
  expect(await cue()).toBe('skill-award');
  await picture(page, info, 'allocation-programmer-skill');
  await control(page, '继续');
  expect(await cue()).not.toBe('skill-award');
  expect((await diagnostic(page)).snapshot.stats).toMatchObject({ stamina: 1425 });
  expect(errors).toEqual([]);
});

test('tracking settles the actor bonus before showing a single confirmation', async ({ page }, info) => {
  const errors = await open(page);
  await freeze(page);
  await importModifiedState(page, 'activity-minigame-tracking-reward', state => {
    state.legacyPlayer.memory[0x004b6508 + 11 * 2 - 0x004b6478] = 3;
  });
  await page.mouse.down({ button: 'right' });
  const cue = async () => (await inspectState(page)).presentation.runtime.sequence?.cues[0]?.kind;
  for (let i = 0; i < 12 && (await cue()) !== 'skill-award'; i++) await advancePresentationFrame(page, 2000);
  await page.mouse.up({ button: 'right' });
  expect(await cue()).toBe('skill-award');
  const canvas = page.locator('#game-canvas');
  await expect(canvas).toHaveAttribute('aria-label', /演员专业级.*每次游戏体能加240/);
  expect((await diagnostic(page)).snapshot.stats).toMatchObject({ intelligence: 350, stamina: 590 });
  await picture(page, info, 'tracking-actor-skill');
  await canvas.focus();
  await page.keyboard.down('Enter');
  await expect.poll(cue).not.toBe('skill-award');
  await page.keyboard.up('Enter');
  expect((await diagnostic(page)).snapshot.stats).toMatchObject({ intelligence: 350, stamina: 590 });
  expect(errors).toEqual([]);
});

for (const score of [0, 10]) {
  test(`Firebee shows the actor skill after settling a score of ${score}`, async ({ page }, info) => {
    const errors = await open(page);
    await freeze(page);
    await importModifiedState(page, 'activity-minigame-firebee-playing', state => {
      state.legacyPlayer.memory[0x004b6508 + 11 * 2 - 0x004b6478] = 3;
      for (const game of [state.hostActivity.game, state.pending.state]) {
        game.failed = true;
        game.score = score;
        Object.assign(game.death, { frame: 18, first: false });
      }
    });
    const before = (await diagnostic(page)).snapshot.stats as { money: number; stamina: number };
    await advancePresentationFrame(page, 72);
    await page.mouse.down({ button: 'right' });
    const cue = async () => (await inspectState(page)).presentation.runtime.sequence?.cues[0]?.kind;
    for (let i = 0; i < 18 && (await cue()) !== 'skill-award'; i++) await advancePresentationFrame(page, 2000);
    await page.mouse.up({ button: 'right' });
    expect(await cue()).toBe('skill-award');
    await expect(page.locator('#game-canvas')).toHaveAttribute('aria-label', /演员专业级.*每次游戏体能加240/);
    await picture(page, info, `firebee-skill-after-score-${score}`);
    await control(page, '继续');
    expect((await diagnostic(page)).snapshot.stats).toMatchObject({ money: before.money + score * 11, stamina: before.stamina + 240 });
    expect(errors).toEqual([]);
  });
}

test('a doubled mission reward shows its multiplier and stays settled through confirmation', async ({ page }, info) => {
  const errors = await open(page);
  await freeze(page);
  const rules = JSON.parse(readFileSync('assets/catalog/rules.json', 'utf8'));
  const events = JSON.parse(readFileSync('assets/catalog/events.json', 'utf8'));
  const record = events.dialogues.records.find((row: { id: number }) => row.id === 21000);
  await importModifiedState(page, 'map-social', state => {
    state.phase = 'event';
    state.pending = { dialogueId: 21000, kind: 'dialogue', speaker: null, text: record.text };
    state.hostActivity = { kind: 'notice', pages: [21000], page: 0, continuation: { kind: 'resolveMission', success: true } };
    state.activeMission = { index: 0, words: rules.missions[0].words, multiplier: 2 };
    state.scene = { backgroundResource: 'install/mission/les01.bmp' };
  });
  const prior = (await diagnostic(page)).snapshot.stats as { money: number };
  await control(page, '继续对话');
  const canvas = page.locator('#game-canvas');
  await expect(canvas).toHaveAttribute('aria-label', /2 倍任务奖励.*奖励已到账/);
  expect((await diagnostic(page)).snapshot.stats).toMatchObject({ money: prior.money + 10000 });
  await advancePresentationFrame(page, 5000);
  await expect(canvas).toHaveAttribute('aria-label', /2 倍任务奖励/);
  const actual = await picture(page, info, 'mission-doubled-reward');
  // These pixels use independent palette sections from the two original BMPs.
  for (const [resource, dx, dy, x, y] of [
    ['install/bmp/spy.bmp', 424, 0, 73, 104],
    ['install/mission/les01.bmp', 107, 55, 202, 141],
  ] as const) {
    const expected = rgb(originalBmp(resource), x, y);
    const color = rgb(actual, dx + x, dy + y);
    expect(color.every((value, i) => Math.abs(value - expected[i]!) <= 4), resource).toBe(true);
  }
  await control(page, '继续');
  expect((await diagnostic(page)).snapshot.stats).toMatchObject({ money: prior.money + 10000 });
  expect(errors).toEqual([]);
});

test('the final beauty commentary opens directly onto a populated runway', async ({ page }, info) => {
  const errors = await open(page);
  await freeze(page);
  await importModifiedState(page, 'activity-competition-intro', state => {
    for (const game of [state.hostActivity.game, state.pending.state]) {
      Object.assign(game, { selected: 0, introPage: 5, phaseSince: game.clockMs });
    }
  });
  const before = (await inspectState(page)).state.rng.draws;
  await advancePresentationFrame(page, 7999);
  expect((await inspectState(page)).state.pending.state.phase).toBe('intro');
  await advancePresentationFrame(page, 1);
  const { state } = await inspectState(page);
  expect(state.pending.state).toMatchObject({ phase: 'beauty', beauty: { phase: 'walkIn', contestant: 0 } });
  expect(state.rng.draws).toBe(before + 12);
  const first = await picture(page, info, 'beauty-first-runway-frame');
  expect(rgb(first, 122, 63)).toEqual([236, 204, 156]);
  expect(errors).toEqual([]);
});

for (const [name, kind] of [['activity-native-stat-shop-browse', 4], ['activity-native-item-shop-browse', 5]] as const) {
  test(`the shop shows a separate greeting for intelligence mission ${kind}`, async ({ page }, info) => {
    const errors = await open(page);
    await freeze(page);
    await importScenario(page, name);
    const ordinary = await picture(page, info, `shop-${kind}-ordinary-greeting`);
    await page.reload();
    await ready(page);
    await freeze(page);
    await importModifiedState(page, name, state => {
      state.legacyPlayer.memory.splice(0x004b64cc - 0x004b6478, 8, 1, 0, kind, 0, 1, 0, 0, 0);
    });
    expect((await diagnostic(page)).snapshot.nativeView).toMatchObject({ missionContact: true });
    const contact = await picture(page, info, `shop-${kind}-mission-greeting`);
    let differences = 0;
    for (let y = 371; y < 470; y++) {
      for (let x = 128; x < 528; x++) {
        const at = (y * 640 + x) * 4;
        if (ordinary.rgba[at] !== contact.rgba[at]) differences++;
      }
    }
    expect(differences).toBeGreaterThan(100);
    expect(errors).toEqual([]);
  });
}

async function rollOne(page: Page): Promise<void> {
  await page.locator('#game-canvas').focus();
  for (const key of 'workstar') {
    await page.keyboard.down(key);
    await ready(page);
    await page.keyboard.up(key);
  }
  await control(page, '选择 1 点');
}

test('the travel tile shows the flight on the departure map before the destination', async ({ page }, info) => {
  const errors = await open(page);
  await freeze(page);
  await importModifiedState(page, 'map-social', state => {
    state.spirits.active = null;
    const attached = 0x004b64d6 - 0x004b6478;
    state.legacyPlayer.memory[attached] = 255;
    state.legacyPlayer.memory[attached + 1] = 255;
  });
  await rollOne(page);
  const cue = async () => (await inspectState(page)).presentation.runtime.sequence?.cues[0];
  for (let i = 0; i < 120 && (await cue())?.kind !== 'travel-flight'; i++) await advancePresentationFrame(page, 50);
  expect(await cue()).toMatchObject({ kind: 'travel-flight', data: { snapshot: { mapId: 'social', tileId: 102 } } });
  expect((await diagnostic(page)).snapshot.mapId).not.toBe('social');
  await advancePresentationFrame(page, 950);
  expect((await cue())?.kind).toBe('travel-flight');
  await picture(page, info, 'flight-before-arrival');
  await control(page, '跳过飞行');
  expect((await cue())?.kind).not.toBe('travel-flight');
  expect(errors).toEqual([]);
});

test('travel recovery shows the restored life and expense before returning home', async ({ page }, info) => {
  const errors = await open(page);
  await freeze(page);
  await importModifiedState(page, 'map-desert', state => {
    state.tileId = 18;
    state.entryStepPending = false;
    state.stats.hp = 0;
    const hp = 0x004b6486 - 0x004b6478;
    state.legacyPlayer.memory[hp] = 0;
    state.legacyPlayer.memory[hp + 1] = 0;
  });
  // The public walk can arrive with a different purse. Recovery leaves the
  // integer half behind, so an odd balance costs one more than it retains.
  const { stats } = (await inspectState(page)).state;
  expect(stats).toMatchObject({ hp: 0, maxHp: 100 });
  expect(stats.money).toBeGreaterThan(0);
  const balance = Math.trunc(stats.money / 2), cost = stats.money - balance;
  await rollOne(page);
  const cue = async () => (await inspectState(page)).presentation.runtime.sequence?.cues[0];
  for (let i = 0; i < 140 && (await cue())?.kind !== 'health-recovery'; i++) await advancePresentationFrame(page, 50);
  expect(await cue()).toMatchObject({ kind: 'health-recovery', data: {
    recoveryCost: cost, snapshot: { mapId: 'desert', stats: { hp: 100, money: balance } },
  } });
  await expect(page.locator('#game-canvas')).toHaveAttribute('aria-label', new RegExp(`生命恢复，支付 ${cost} 元`));
  await picture(page, info, 'travel-recovered-before-return');
  await advancePresentationFrame(page, 851);
  expect((await cue())?.kind).not.toBe('health-recovery');
  expect((await diagnostic(page)).snapshot.mapId).toBe('social');
  expect(errors).toEqual([]);
});

for (const firstVisit of [true, false]) {
  test(`leaving an unemployed career chooser has an explicit ${firstVisit ? 'recommendation' : 'defer'} action`, async ({ page }) => {
    const errors = await open(page);
    await freeze(page);
    await importModifiedState(page, 'activity-native-career-select', state => {
      state.hostActivity.entering_adulthood = firstVisit;
    });
    await page.locator('#game-canvas').focus();
    await page.keyboard.down('Enter');
    await ready(page);
    await page.keyboard.up('Enter');
    await control(page, firstVisit ? '接受推荐职业' : '暂不择业');
    expect((await diagnostic(page)).snapshot.life).toMatchObject({ profession: firstVisit ? 4 : -1 });
    expect(errors).toEqual([]);
  });
}
