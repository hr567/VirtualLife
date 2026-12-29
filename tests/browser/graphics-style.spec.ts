import { expect, test, type Page } from '@playwright/test';
import { advancePresentationFrame, control, diagnostic, freeze, inspectState, open, importScenario, ready } from './helpers';

async function selected(page: Page, style: string, status='ready') {
  const canvas=page.locator('#game-canvas');
  await expect(canvas).toHaveAttribute('data-graphics-style',style,{timeout:20000});
  await expect(canvas).toHaveAttribute('data-graphics-status',status,{timeout:20000});
}
for (const [style, prefix] of [['2d','original'], ['2dhd','hd'], ['3d','pixel']] as const) {
  test(style + ' locks both settings pages to the entry mode', async ({page}, info) => {
    test.setTimeout(240_000);
    const requests: string[] = [];
    page.on('request', req => { if (req.url().includes('/styles/')) requests.push(req.url()); });
    const errors = await open(page, {style});
    const canvas = page.locator('#game-canvas');
    const shot = (name: string) => canvas.screenshot({path:info.outputPath(prefix + '-' + name + '.png')});
    async function checkSettings() {
      const {controls} = await diagnostic(page);
      expect(controls.some(c => c.id.startsWith('graphics-'))).toBe(false);
      expect(controls.some(c => c.label === '总音量')).toBe(true);
      for (const key of ['1','2','3']) {
        await page.keyboard.press(key);
        await selected(page, style);
      }
      await expect(canvas).toHaveAttribute('data-requested-style', style);
    }
    await freeze(page);
    await selected(page,style);
    await shot('menu');
    await control(page,'游戏选项');
    await checkSettings();
    await shot('options');
    await control(page,'返回');
    // Stay on the same entry route, without stepping through the new-game
    // cinematic frame by frame on the CI software renderer.
    await importScenario(page, 'map-park');
    await selected(page,style);
    await shot('map');
    const state = (await inspectState(page)).state;
    await control(page,'系统操作');
    await control(page,'音量设置');
    await checkSettings();
    await control(page,'返回');
    await control(page,'返回');
    await control(page,'地图浏览');
    await selected(page,style);
    await shot('overview');
    await page.keyboard.down('Escape');
    try { await expect.poll(async() => (await diagnostic(page)).screen).toBe('Game'); }
    finally { await page.keyboard.up('Escape'); }
    expect((await inspectState(page)).state).toEqual(state);
    if (style === '2d') expect(requests).toEqual([]);
    else {
      expect(requests.some(url => url.endsWith('.webp'))).toBe(true);
      expect(requests.some(url => url.endsWith('.glb.gz'))).toBe(true);
    }
    expect(errors).toEqual([]);
  });
}

test('a legacy preference cannot override any route or a reload', async ({page}) => {
  test.setTimeout(240_000);
  const errors = await open(page);
  const preference = (write: boolean) => page.evaluate(write => new Promise((resolve, reject) => {
    const db = indexedDB.open('virtual-life-bevy');
    db.onsuccess = () => {
      const tx = db.result.transaction('settings','readwrite');
      const store = tx.objectStore('settings');
      if (write) store.put('3d','graphicsStyle');
      const value = store.get('graphicsStyle');
      tx.oncomplete = () => { db.result.close(); resolve(value.result); };
      tx.onabort = () => reject(tx.error);
    };
    db.onerror = () => reject(db.error);
  }),write);
  expect(await preference(true)).toBe('3d');
  await page.reload(); await ready(page); await selected(page,'2d');
  await open(page,{style:'2dhd'});
  await selected(page,'2dhd');
  await page.evaluate(() => history.pushState(null, '', '3d'));
  await control(page,'游戏选项');
  await selected(page,'2dhd');
  await page.reload(); await ready(page); await selected(page,'3d');
  expect(await preference(false)).toBe('3d');
  expect(errors).toEqual([]);
});

test('the original street and Blender actor render in the menu and creator and survive a display resize',async({page},info)=>{
  const errors=await open(page,{style:'3d'});
  await freeze(page);
  await expect(page.locator('#game-canvas')).toHaveAttribute('data-graphics-map','menu');
  await selected(page,'3d');
  await page.locator('#game-canvas').screenshot({path:info.outputPath('pixel-menu.png')});
  await control(page,'开始新游戏');await selected(page,'3d');
  await page.setViewportSize({width:1440,height:1080});
  await page.locator('#game-canvas').screenshot({path:info.outputPath('pixel-creator.png')});
  await control(page,'姓名');
  await expect(page.getByRole('textbox',{name:'角色姓名'})).toBeVisible();
  expect(errors).toEqual([]);
});

const scenarios = [
  ...['acient','business','desert','lost','park','play','social','study'].map(id=>'map-'+id),
  'activity-battle-ordinary-playing','activity-battle-final-playing','final-combat',
  ...['fire','firebee','gas','hammer','fist'].map(id=>'activity-minigame-'+id+'-playing'),
  'activity-minigame-tracking-choose', 'activity-minigame-spirit-slots-spinning',
  'activity-ending-summary','activity-event-choice','activity-event-n1-choice'
];
for (const scenario of scenarios) {
  test('Blender projection keeps the loaded activity '+scenario, async({page},info)=>{
    test.setTimeout(300_000);
    const errors=await open(page); await freeze(page);
    const capture=async(style:string)=>{
      // Use empty slots in each run so migration warnings do not cover
      // the comparison frames or introduce unrelated UI differences.
      await importScenario(page,scenario,['2d','2dhd','3d'].indexOf(style)+1);
      await selected(page,style);
      if(scenario==='activity-ending-summary') {
        // The save starts on the black fade-in frame, before any paragraph
        // enters the scroll. Exercise the actual text, not an empty panel.
        await page.locator('#game-canvas').focus();
        await page.keyboard.down('s');
        try {
          for(let i=0;i<8;i++) await advancePresentationFrame(page,250);
        } finally {
          await page.keyboard.up('s');
        }
        const summary=(await inspectState(page)).state.pending.state.summary;
        expect(summary.showText).toBe(true);
        expect(summary.paragraphs.some((p:{y:number;height:number})=>
          p.y+summary.scrollY>=19 && p.y+summary.scrollY+p.height<=443)).toBe(true);
      }
      const state=(await inspectState(page)).state;
      const controls=(await diagnostic(page)).controls;
      const canvas=page.locator('#game-canvas');
      if(scenario.startsWith('map-') && style!=='2d') {
        await expect(canvas).toHaveAttribute('data-graphics-map',scenario.slice(4));
      }
      // The first playing fixture is the authentic all-black opening clear.
      // Check a second public-route frame with cards and actors on stage.
      if(scenario==='final-combat' && style!=='2d') {
        await expect(canvas).toHaveAttribute('data-graphics-map','final');
      }
      await canvas.screenshot({path:info.outputPath(style+'-'+scenario+'.png')});
      if(style==='2dhd' && scenario.startsWith('map-')){
        await control(page,'地图浏览');
        await selected(page,style);
        await expect(canvas).toHaveAttribute('data-graphics-map',scenario.slice(4));
        await canvas.screenshot({path:info.outputPath('2dhd-overview-'+scenario+'.png')});
      }
      return {state,controls};
    };
    const baseline=await capture('2d');
    for(const style of ['2dhd','3d'] as const) {
      await open(page,{style});await freeze(page);
      await selected(page,style);
      expect(await capture(style)).toEqual(baseline);
    }
    expect(errors).toEqual([]);
  });
}

test.describe('verified packs', () => {
  test.use({ serviceWorkers: 'block' });
  for (const style of ['2dhd','3d'] as const) {
    test(style + ' blocks damaged resources and retries in place', async ({page}, info) => {
      let failed = true;
      let attempts = 0;
      const url = style === '2dhd' ? /\/styles\/objects\/.*\.webp$/ : /\/styles\/objects\/.*\.glb\.gz$/;
      await page.route(url, route => {
        attempts++;
        return failed ? route.fulfill({body:'broken'}) : route.continue();
      });
      const opened = open(page,{style});
      const retry = page.getByRole('button',{name:'重试'});
      await expect(retry).toBeVisible({timeout:90_000});
      await selected(page,style,'error');
      expect(attempts).toBeGreaterThan(0);
      await page.screenshot({path:info.outputPath(style + '-error.png')});
      const first = attempts;
      await retry.click();
      await expect.poll(() => attempts).toBeGreaterThan(first);
      await expect(retry).toBeEnabled();
      await selected(page,style,'error');
      failed = false;
      await retry.click();
      expect(await opened).toEqual([]);
      await expect(retry).toBeHidden();
      await selected(page,style);
      await control(page,'开始新游戏');
    });
  }

  test('a network failure during play preserves the map and stops the clock until retry', async ({page}) => {
    test.setTimeout(180_000);
    const errors = await open(page,{style:'2dhd'});
    await freeze(page);
    await importScenario(page,'map-park');
    const before = await inspectState(page);
    await page.route('**/*.glb.gz',route => route.abort());
    await page.setViewportSize({width:390,height:844});
    const retry = page.getByRole('button',{name:'重试'});
    await expect(retry).toBeVisible();
    await selected(page,'2dhd','error');
    await page.keyboard.press('Escape');
    await page.evaluate(() => window.__virtualLifeBevy!.input!({frameMs:1000}));
    await expect(retry).toBeVisible();
    const paused = await inspectState(page);
    expect(paused.state).toEqual(before.state);
    expect(paused.presentation.time_ms).toEqual(before.presentation.time_ms);
    await page.unroute('**/*.glb.gz');
    await retry.click();
    await expect(retry).toBeHidden();
    await selected(page,'2dhd');
    expect((await inspectState(page)).state).toEqual(before.state);
    await control(page,'系统操作');
    expect(errors).toEqual([]);
  });
});
