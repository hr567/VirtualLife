
import {test,expect,type Page} from './reference';
import {readFileSync} from '../support/resources';
import {control,diagnostic,freeze,importScenario,inspectState,open,ready,setMapFps} from './helpers';
import {bmp} from './images';

test.describe('system menu frame transitions', () => {
  test.use({ serviceWorkers: 'block' });

  test('holds the map while options load and returns without an intermediate clear', async ({ page }) => {
    const manifest = JSON.parse(readFileSync('assets/manifest.json', 'utf8'));
    const hash = manifest.resources['install/bmp/pm06e01.bmp'].sha256;
    const background = bmp(readFileSync(`assets/game/objects/${hash.slice(0, 2)}/${hash}.bmp`));
    const back = { x: 543, y: 383, width: 62, height: 22 };
    const expectedBack = Buffer.concat(Array.from({ length: back.height }, (_, row) => {
      const start = ((back.y + row) * background.width + back.x) * 4;
      return background.rgba.subarray(start, start + back.width * 4);
    }));
    let release!: () => void;
    const held = new Promise<void>(resolve => { release = resolve; });
    let requested = false;
    // The map can prefetch the options background before the first click.
    await page.route(url => url.pathname.endsWith(`/${hash}.bmp`), async route => {
      requested = true;
      await held;
      await route.continue();
    });

    const errors = await open(page);
    await freeze(page);
    await importScenario(page, 'map-seed-1');
    const before = (await inspectState(page)).state;
    const canvas = page.locator('#game-canvas');
    const snapshot = () => canvas.evaluate(element => window.__gpuFrames.read((element as HTMLCanvasElement)).canvas.toDataURL());
    const submissions = await page.evaluateHandle(() => {
      const prototype = window.__gpuFrames;
      const put = prototype.submit;
      const frames: number[] = [];
      prototype.submit = function (image: ImageData, ...args: number[]) {
        if (image.width === 640 && image.height === 480 && args.length === 2) {
          const pixels = new Uint32Array(image.data.buffer, image.data.byteOffset, 640 * 480);
          let nonblack = 0;
          for (const pixel of pixels) if (pixel !== 0xff000000) nonblack++;
          frames.push(nonblack);
        }
        Reflect.apply(put, this, [image, ...args]);
      };
      return { frames, stop: () => { prototype.submit = put; } };
    });
    const press = async (id: string) => {
      const button = (await diagnostic(page)).controls.find(control => control.id === id && control.enabled);
      expect(button).toBeDefined();
      const bounds = (await canvas.boundingBox())!;
      const { x, y, width, height } = button!.bounds;
      await page.mouse.move(bounds.x + (x + width / 2) * bounds.width / 640, bounds.y + (y + height / 2) * bounds.height / 480);
      await page.mouse.down();
      await ready(page);
      await submissions.evaluate(trace => { trace.frames.length = 0; });
    };

    try {
      try {
        await press('hud-3');
        const lastMap = await snapshot();
        await page.mouse.up();
        await expect.poll(async () => {
          const { screen, loading } = await diagnostic(page);
          return [requested, screen, loading];
        }).toEqual([true, 'Options', true]);
        expect(await submissions.evaluate(trace => trace.frames)).toEqual([]);
        expect(await snapshot()).toBe(lastMap);
      } finally {
        release();
      }
      await ready(page);
      const menuFrames = await submissions.evaluate(trace => trace.frames);
      expect(menuFrames.length).toBeGreaterThan(0);
      expect(menuFrames.every(count => count > 250_000)).toBe(true);
      const backPixels = await canvas.evaluate((element, rect) =>
        Array.from(window.__gpuFrames.read((element as HTMLCanvasElement)).getImageData(rect.x, rect.y, rect.width, rect.height).data), back);
      expect(Buffer.from(backPixels).equals(expectedBack)).toBe(false);

      await press('options-back');
      const lastMenu = await snapshot();
      await page.mouse.up();
      await expect.poll(async () => (await diagnostic(page)).screen).toBe('Game');
      await ready(page);
      const mapFrames = await submissions.evaluate(trace => trace.frames);
      expect(mapFrames.length).toBeGreaterThan(0);
      expect(mapFrames.every(count => count > 250_000)).toBe(true);
      expect(await snapshot()).not.toBe(lastMenu);
      expect((await inspectState(page)).state).toEqual(before);
      expect(errors).toEqual([]);
    } finally {
      await submissions.evaluate(({ stop }) => stop());
      await submissions.dispose();
    }
  });

  test('samples the map hover on the first frame after returning from options', async ({ page }) => {
    await page.setViewportSize({ width: 640, height: 480 });
    const errors = await open(page);
    await freeze(page);
    await importScenario(page, 'map-seed-1');
    const before = (await inspectState(page)).state;
    await control(page, '系统操作');
    await page.mouse.move(585, 414);
    await page.mouse.down();
    await ready(page);

    const trace = await page.evaluateHandle(() => {
      const prototype = window.__gpuFrames;
      const submit = prototype.submit;
      const canvas = document.querySelector<HTMLCanvasElement>('#game-canvas')!;
      const hud = { x: 540, y: 389, width: 100, height: 91 };
      let first: number[] | undefined;
      prototype.submit = function (image: ImageData, ...args: number[]) {
        Reflect.apply(submit, this, [image, ...args]);
        if (image.width !== 640 || image.height !== 480 || args.length !== 2 || first) return;
        first = [];
        for (let y = hud.y; y < hud.y + hud.height; y++) {
          const start = (y * 640 + hud.x) * 4;
          first.push(...image.data.subarray(start, start + hud.width * 4));
        }
      };
      return {
        sample: () => ({
          first,
          settled: Array.from(window.__gpuFrames.read(canvas).getImageData(hud.x, hud.y, hud.width, hud.height).data),
        }),
        stop: () => { prototype.submit = submit; },
      };
    });
    try {
      await page.mouse.up();
      await expect.poll(async () => (await diagnostic(page)).screen).toBe('Game');
      await ready(page);
      const after = await inspectState(page);
      expect(after.presentation.hover).toBe('roll');
      expect(after.state).toEqual(before);
      const { first, settled } = await trace.evaluate(({ sample }) => sample());
      expect(first).toEqual(settled);
      expect(errors).toEqual([]);
    } finally {
      await trace.evaluate(({ stop }) => stop());
      await trace.dispose();
    }
  });
});

async function advanceMenuTime(page: Page, frameMs: number) {
  const before = (await inspectState(page)).presentation.time_ms;
  await page.evaluate(frameMs => window.__virtualLifeBevy!.input!({ frameMs }), frameMs);
  await expect.poll(async () => (await inspectState(page)).presentation.time_ms).toBe(before + frameMs);
  await ready(page);
}

test('system menu keeps its animation clock while its child pages are open', async ({ page }) => {
  const errors = await open(page);
  await freeze(page);
  await importScenario(page, 'map-seed-1');
  const before = (await inspectState(page)).state;
  const advance = (frameMs: number) => advanceMenuTime(page, frameMs);
  const frames = async () => (await inspectState(page)).presentation.runtime.options_frames;

  for (const child of ['音量设置', '保存游戏', '读取游戏', '离开游戏']) {
    await control(page, '系统操作');
    await expect.poll(async () => (await diagnostic(page)).screen).toBe('Options');
    await ready(page);
    expect(await frames()).toEqual([0, 0]);
    await advance(1);
    for (let tick = 0; tick < 3; tick++) await advance(115);
    expect(await frames()).toEqual([3, 3]);

    await control(page, child);
    if (child === '音量设置') {
      await expect.poll(async () => (await inspectState(page)).presentation.profile._optionsPage).toBe('volume');
    } else {
      await expect.poll(async () => (await diagnostic(page)).screen)
        .toBe(child === '离开游戏' ? 'ExitConfirm' : 'Saves');
    }
    await ready(page);
    expect(await frames()).toEqual([0, 0]);
    await advance(115);
    expect(await frames()).toEqual([1, 1]);
    await advance(232);
    expect(await frames()).toEqual([2, 2]);
    await control(page, child === '离开游戏' ? '取消离开游戏' : '返回');
    await expect.poll(async () => (await diagnostic(page)).controls
      .some(control => control.label === '音量设置' && control.enabled)).toBe(true);
    expect(await frames()).toEqual([4, 4]);
    await advance(114);
    expect(await frames()).toEqual([4, 4]);
    await advance(1);
    expect(await frames()).toEqual([5, 0]);

    await control(page, '返回');
    await expect.poll(async () => (await diagnostic(page)).screen).toBe('Game');
    expect((await inspectState(page)).state).toEqual(before);
  }

  await control(page, '系统操作');
  await expect.poll(async () => (await diagnostic(page)).screen).toBe('Options');
  await ready(page);
  await advance(53);
  await control(page, '音量设置');
  await advance(60);
  await control(page, '返回');
  expect(await frames()).toEqual([0, 0]);
  await advance(1);
  expect(await frames()).toEqual([0, 0]);
  await advance(1);
  expect(await frames()).toEqual([1, 1]);

  expect(errors).toEqual([]);
});

test('in-game exit confirmation advances both Back animations on its own clock', async ({ page }) => {
  await page.setViewportSize({ width: 640, height: 480 });
  const errors = await open(page);
  await freeze(page);
  await importScenario(page, 'map-seed-1');
  await control(page, '系统操作');
  const canvas = page.locator('#game-canvas');

  for (const [x, y] of [[15, 15], [506, 351]] as const) {
    await control(page, '离开游戏');
    await expect.poll(async () => (await diagnostic(page)).screen).toBe('ExitConfirm');
    await page.mouse.move(x, y);
    await ready(page);
    let previous: string | undefined;
    const seen = new Set<string>();
    for (const [elapsed, frame] of [[0, 0], [114, 0], [1, 1], [114, 1], [1, 2], [350, 3], [114, 3], [1, 4]] as const) {
      if (elapsed) await advanceMenuTime(page, elapsed);
      expect((await inspectState(page)).presentation.runtime.options_frames).toEqual([frame, frame]);
      const pixels = await canvas.evaluate(el =>
        Array.from(window.__gpuFrames.read((el as HTMLCanvasElement)).getImageData(532, 355, 35, 52).data).join(','));
      if (seen.has(pixels)) expect(pixels).toBe(previous);
      else expect(pixels).not.toBe(previous);
      seen.add(pixels);
      previous = pixels;
    }
    expect(seen.size).toBe(5);
    await control(page, '取消离开游戏');
  }
  expect(errors).toEqual([]);
});

test('help spirit previews start on first display and reset when reopened between ticks', async ({ page }) => {
  const errors = await open(page);
  await freeze(page);
  await importScenario(page, 'map-seed-1');
  const advance = async (frameMs: number) => {
    await page.evaluate(frameMs => window.__virtualLifeBevy!.input!({ frameMs }), frameMs);
    await ready(page);
  };
  const frame = async (index: number) => {
    const { presentation } = await inspectState(page);
    return presentation.runtime.animations[`help-spirit-${index}`]?.frame ?? 0;
  };

  await control(page, '综合帮助');
  await advance(701);
  await control(page, '帮助分类 5');
  await advance(1);
  expect(await frame(0)).toBe(0);
  await advance(100);
  expect(await frame(0)).toBe(0);
  await advance(1);
  expect(await frame(0)).toBe(1);

  await control(page, '下一页图示');
  await advance(1);
  expect(await frame(1)).toBe(0);
  await advance(550);
  expect(await frame(1)).toBe(1);
  await control(page, '上一页图示');
  await advance(1);
  expect(await frame(0)).toBe(2);

  const before = (await inspectState(page)).presentation.runtime.frame_number;
  await control(page, '关闭帮助');
  await control(page, '综合帮助');
  await control(page, '帮助分类 5');
  expect((await inspectState(page)).presentation.runtime.frame_number).toBe(before);
  expect(await frame(0)).toBe(0);
  await advance(1);
  expect(await frame(0)).toBe(0);
  expect(errors).toEqual([]);
});

test('original main options persist all five length choices and return to the menu',async({page},info)=>{
  const errors=await open(page);await freeze(page);await control(page,'游戏选项');
  expect((await diagnostic(page)).screen).toBe('MainOptions');
  for(const length of [130,150,210,250,290]){
    await control(page,'游戏长度 '+length);
    expect((await inspectState(page)).presentation.profile._lengthPreset).toBe(length);
  }
  await page.screenshot({path:info.outputPath('original-five-length-options.png')});
  await page.keyboard.press('Escape');await ready(page);
  expect((await diagnostic(page)).screen).toBe('MainOptions');
  await control(page,'返回');
  expect((await diagnostic(page)).screen).toBe('Menu');
  await control(page,'开始新游戏');
  expect((await inspectState(page)).presentation.profile._lengthPreset).toBe(290);
  await page.reload();await ready(page);
  expect((await inspectState(page)).presentation.profile._lengthPreset).toBe(290);
  expect(errors).toEqual([]);
});

test('name editor starts empty, limits ASCII to eight characters and defaults an empty name at game start',async({page},info)=>{
  const errors=await open(page);await freeze(page);await control(page,'开始新游戏');
  const input=page.getByRole('textbox',{name:'角色姓名'});
  await control(page,'姓名');
  await expect(input).toHaveValue('');
  await input.fill('取消修改');await input.press('Escape');await ready(page);
  expect((await inspectState(page)).presentation.profile.name).toBe('丁马克');
  await control(page,'姓名');await input.fill('中文姓名');await input.press('Enter');await ready(page);
  expect((await inspectState(page)).presentation.profile.name).toBe('中文姓名');
  for(const name of ['超过四个汉字','🙂']){
    await control(page,'姓名');await input.fill(name);await input.press('Enter');await ready(page);
    expect((await inspectState(page)).presentation.profile.name).toBe('中文姓名');
    expect((await inspectState(page)).presentation.profile._nameDialog).toBe(true);
    await expect(input).toHaveAttribute('maxlength', '8');
    await page.screenshot({path:info.outputPath(name==='🙂'?'unsupported-name.png':'oversized-name.png')});
    await page.keyboard.press('Escape');await ready(page);
  }
  await control(page,'姓名');
  await expect(input).toHaveValue('');
  await input.pressSequentially('ABCDEFGHI');
  await expect(input).toHaveValue('ABCDEFGH');
  await input.press('Enter');await ready(page);
  expect((await inspectState(page)).presentation.profile.name).toBe('ABCDEFGH');
  await control(page,'姓名');
  await expect(input).toHaveValue('');
  await input.press('Enter');await ready(page);
  expect((await inspectState(page)).presentation.profile.name).toBe('');
  await control(page,'确定');
  expect((await diagnostic(page)).snapshot.player).toMatchObject({ name: '丁马克' });
  expect(errors).toEqual([]);
});

test('HUD opens all six original help categories and the separate disc manual without advancing the game',async({page},info)=>{
  const errors=await open(page);await freeze(page);await importScenario(page,'map-seed-1');
  const before=(await diagnostic(page)).snapshot;
  await control(page,'综合帮助');expect((await diagnostic(page)).screen).toBe('Help');
  const frame = (await inspectState(page)).presentation.runtime.frame_number;
  for(const category of [2,3,4,5,6,1]){
    await control(page,'帮助分类 '+category);
    const { presentation } = await inspectState(page);
    expect(presentation.profile._help.category).toBe(category-1);
    expect(presentation.runtime.frame_number).toBe(frame);
    expect((await diagnostic(page)).snapshot).toEqual(before);
  }
  await control(page,'帮助分类 5');
  await control(page,'下一页图示');
  expect((await inspectState(page)).presentation.profile._help.picturePage).toBe(1);
  await page.screenshot({path:info.outputPath('original-comprehensive-help.png')});
  const opening=page.context().waitForEvent('page');await control(page,'光盘手册');
  const manual=await opening;await manual.waitForLoadState();
  expect(manual.url()).toContain('/VirtualLife/manual/index.htm');
  await expect(manual.locator('body')).not.toBeEmpty();await manual.close();
  await page.keyboard.down('Escape');
  try {
    await ready(page);
    expect((await diagnostic(page)).screen).toBe('Game');
  } finally {
    await page.keyboard.up('Escape');
  }
  await setMapFps(page,true);
  expect((await inspectState(page)).presentation.profile._showFps).toBe(true);
  const f11=await page.evaluate(()=>{
    const event=new KeyboardEvent('keydown',{key:'F11',code:'F11',bubbles:true,cancelable:true});
    document.querySelector('#game-canvas')!.dispatchEvent(event);return event.defaultPrevented;
  });
  expect(f11).toBe(false);
  expect(errors).toEqual([]);
});

test('exit cancellation keeps the menu and blocked tab closure leaves the game playable',async({page})=>{
  const errors=await open(page);await freeze(page);
  const attempts = await page.evaluateHandle(() => {
    const count = { value: 0 };
    window.close = () => { count.value++; };
    return count;
  });
  await control(page,'退出游戏');expect((await diagnostic(page)).screen).toBe('ExitConfirm');
  await page.keyboard.press('Escape');await ready(page);expect((await diagnostic(page)).screen).toBe('Menu');
  expect(await attempts.evaluate(count => count.value)).toBe(0);
  await control(page,'退出游戏');await control(page,'确定');
  expect(await attempts.evaluate(count => count.value)).toBe(1);
  expect((await diagnostic(page)).screen).toBe('Menu');
  await expect(page.locator('#game-exited')).toHaveCount(0);
  await control(page,'游戏选项');
  expect((await diagnostic(page)).screen).toBe('MainOptions');
  expect(errors).toEqual([]);
});


test('in-game exit Back and No preserve progress and return to the original system menu',async({page},info)=>{
  const errors=await open(page);await freeze(page);await importScenario(page,'map-seed-1');
  const before=(await diagnostic(page)).snapshot;
  await control(page,'系统操作');await control(page,'离开游戏');
  expect((await diagnostic(page)).screen).toBe('ExitConfirm');
  const back=(await diagnostic(page)).controls.find(c=>c.label==='返回'&&c.enabled);
  expect(back?.bounds).toMatchObject({x:505,y:350});
  await page.screenshot({path:info.outputPath('original-ingame-exit.png')});
  await control(page,'返回');expect((await diagnostic(page)).screen).toBe('Options');
  expect((await diagnostic(page)).snapshot).toEqual(before);
  await page.screenshot({path:info.outputPath('original-system-back-colors.png')});
  await control(page,'离开游戏');await control(page,'取消离开游戏');
  expect((await diagnostic(page)).screen).toBe('Options');
  expect((await diagnostic(page)).snapshot).toEqual(before);expect(errors).toEqual([]);
});

test.beforeEach(async ({page}) => { await page.addInitScript({path:"tests/browser/gpu-probe.js"}); });
