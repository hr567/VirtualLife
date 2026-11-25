
import {test,expect,type Page} from '@playwright/test';
import {readFileSync} from 'node:fs';
import {control,diagnostic,freeze,importScenario,inspectState,open,ready,setMapFps} from './helpers';
import {bmp} from './images';

test.describe('system menu frame transitions', () => {
  test.use({ serviceWorkers: 'block' });

  test('submits the outgoing scene and a clean clear before displaying the destination', async ({ page }) => {
    const errors = await open(page);
    await freeze(page);
    await importScenario(page, 'map-seed-1');
    const before = (await inspectState(page)).state;
    const manifest = JSON.parse(readFileSync('assets/manifest.json', 'utf8'));
    const hash = manifest.resources['install/bmp/pm06e01.bmp'].sha256;
    const background = bmp(readFileSync(`assets/game/objects/${hash.slice(0, 2)}/${hash}.bmp`));
    // The top of the button is outside the cursor at the center of the click.
    const back = { x: 543, y: 383, width: 62, height: 22 };
    const expectedBack = Buffer.concat(Array.from({ length: back.height }, (_, row) => {
      const start = ((back.y + row) * background.width + back.x) * 4;
      return background.rgba.subarray(start, start + back.width * 4);
    }));
    let release!: () => void;
    const held = new Promise<void>(resolve => { release = resolve; });
    let requested = false;
    await page.route(url => url.pathname.endsWith(`/${hash}.bmp`), async route => {
      requested = true;
      await held;
      await route.continue();
    });
    const submissions = await page.evaluateHandle(back => {
      const prototype = CanvasRenderingContext2D.prototype;
      const put = prototype.putImageData;
      const pixelCount = (image: ImageData) => {
        let nonblack = 0;
        for (let i = 0; i < image.data.length; i += 4) {
          if (image.data[i] || image.data[i + 1] || image.data[i + 2] || image.data[i + 3] !== 255) nonblack++;
        }
        return nonblack;
      };
      const frames: number[] = [];
      let firstBack: number[] = [];
      prototype.putImageData = function (image: ImageData, ...args: number[]) {
        if (image.width === 640 && image.height === 480 && args.length === 2) {
          if (!frames.length) {
            firstBack = [];
            for (let row = 0; row < back.height; row++) {
              const start = ((back.y + row) * image.width + back.x) * 4;
              firstBack.push(...image.data.subarray(start, start + back.width * 4));
            }
          }
          frames.push(pixelCount(image));
        }
        Reflect.apply(put, this, [image, ...args]);
      };
      return { frames, firstBack: () => firstBack, stop: () => { prototype.putImageData = put; } };
    }, back);
    const clickAndTraceRelease = async (id: string) => {
      const button = (await diagnostic(page)).controls.find(control => control.id === id && control.enabled);
      expect(button).toBeDefined();
      const canvas = (await page.locator('#game-canvas').boundingBox())!;
      const { x, y, width, height } = button!.bounds;
      await page.mouse.move(canvas.x + (x + width / 2) * canvas.width / 640, canvas.y + (y + height / 2) * canvas.height / 480);
      await page.mouse.down();
      await ready(page);
      await submissions.evaluate(trace => { trace.frames.length = 0; });
      await page.mouse.up();
    };

    try {
      try {
        await clickAndTraceRelease('hud-3');
        await expect.poll(async () => {
          const { screen, loading } = await diagnostic(page);
          return [requested, screen, loading];
        }).toEqual([true, 'Options', true]);
        const frames = await submissions.evaluate(trace => trace.frames);
        expect(frames).toEqual([expect.any(Number), 0]);
        expect(frames[0]).toBeGreaterThan(250_000);
        await submissions.evaluate(trace => { trace.frames.length = 0; });
      } finally {
        release();
      }
      await ready(page);
      const menu = await submissions.evaluate(trace => trace.frames);
      expect(menu.length).toBeGreaterThan(0);
      expect(menu.every(count => count > 250_000)).toBe(true);
      const buttonPainted = Buffer.from(await submissions.evaluate(trace => trace.firstBack()));
      expect(buttonPainted.equals(expectedBack)).toBe(false);

      await clickAndTraceRelease('options-back');
      await expect.poll(async () => (await diagnostic(page)).screen).toBe('Game');
      await ready(page);
      const frames = await submissions.evaluate(trace => trace.frames);
      expect(frames[0]).toBeGreaterThan(250_000);
      expect(frames[1]).toBe(0);
      expect(frames.length).toBeGreaterThanOrEqual(3);
      expect(frames.slice(2).every(count => count > 250_000)).toBe(true);
      const buttonReleased = Buffer.from(await submissions.evaluate(trace => trace.firstBack()));
      expect(buttonReleased.equals(expectedBack)).toBe(true);
      expect((await inspectState(page)).state).toEqual(before);
      expect(errors).toEqual([]);
    } finally {
      await submissions.evaluate(({ stop }) => stop());
      await submissions.dispose();
    }
  });

  test('the first map submission shows the hover sampled after the system menu clears', async ({ page }) => {
    await page.setViewportSize({ width: 640, height: 480 });
    const errors = await open(page);
    await freeze(page);
    await importScenario(page, 'map-seed-1');
    await control(page, '系统操作');

    const trace = await page.evaluateHandle(() => {
      const prototype = CanvasRenderingContext2D.prototype;
      const submit = prototype.putImageData;
      const canvas = document.querySelector<HTMLCanvasElement>('#game-canvas')!;
      const bounds = canvas.getBoundingClientRect();
      const hud = { x: 480, y: 247, width: 130, height: 30 };
      let cleared = false;
      let first: number[] | undefined;
      prototype.putImageData = function (image: ImageData, ...args: number[]) {
        Reflect.apply(submit, this, [image, ...args]);
        if (image.width !== 640 || image.height !== 480 || args.length !== 2 || first) return;
        if (cleared) {
          first = [];
          for (let y = hud.y; y < hud.y + hud.height; y++) {
            const start = (y * 640 + hud.x) * 4;
            first.push(...image.data.subarray(start, start + hud.width * 4));
          }
          return;
        }
        if (image.data.some((byte, index) => index % 4 !== 3 && byte !== 0)) return;
        cleared = true;
        queueMicrotask(() => {
          const move = new PointerEvent('pointermove', {
            clientX: bounds.left + 588, clientY: bounds.top + 263,
            pointerId: 1, pointerType: 'mouse', isPrimary: true,
            button: -1, buttons: 0, bubbles: true, cancelable: true,
          });
          // Winit reads the coalesced list for synthetic pointer moves as well.
          Object.defineProperty(move, 'getCoalescedEvents', { value: () => [move] });
          canvas.dispatchEvent(move);
        });
      };
      return {
        sample: () => ({
          first,
          settled: Array.from(canvas.getContext('2d')!.getImageData(hud.x, hud.y, hud.width, hud.height).data),
        }),
        stop: () => { prototype.putImageData = submit; },
      };
    });
    try {
      await control(page, '返回');
      await expect.poll(async () => (await inspectState(page)).presentation.hover).toBe('hud-0');
      const { first, settled } = await trace.evaluate(({ sample }) => sample());
      expect(first).toBeDefined();
      expect(settled.filter((channel, index) => channel !== first![index])).toHaveLength(0);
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
        Array.from((el as HTMLCanvasElement).getContext('2d')!.getImageData(532, 355, 35, 52).data).join(','));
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
  const nextHelpPoll = async () => {
    await page.evaluate(() => window.__virtualLifeBevy!.input!({ frameMs: 1 }));
    await ready(page);
  };
  for(const category of [2,3,4,5,6,1]){
    await control(page,'帮助分类 '+category);await nextHelpPoll();
    expect((await inspectState(page)).presentation.profile._help.category).toBe(category-1);
    expect((await diagnostic(page)).snapshot).toEqual(before);
  }
  await control(page,'帮助分类 5');await nextHelpPoll();
  await control(page,'下一页图示');await nextHelpPoll();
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

test('exit cancellation preserves the menu and confirmed exit stops on the static restart page',async({page})=>{
  const errors=await open(page);await freeze(page);
  await page.evaluate(()=>{window.close=()=>{};});
  await control(page,'退出游戏');expect((await diagnostic(page)).screen).toBe('ExitConfirm');
  await page.keyboard.press('Escape');await ready(page);expect((await diagnostic(page)).screen).toBe('Menu');
  await control(page,'退出游戏');await control(page,'确定',false);
  await expect(page.locator('#game-exited')).toContainText('游戏已退出');
  await expect(page.getByRole('link',{name:'重新进入'})).toHaveAttribute('href',page.url());
  expect(await page.evaluate(()=>window.__virtualLifeBevy)).toBeUndefined();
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
