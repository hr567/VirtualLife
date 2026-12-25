import { expect, test, type Page } from '@playwright/test';
import { advancePresentationFrame, control, create, diagnostic, freeze, inspectState, open, importScenario } from './helpers';

async function selected(page: Page, style: string, status='ready') {
  const canvas=page.locator('#game-canvas');
  await expect(canvas).toHaveAttribute('data-graphics-style',style,{timeout:20000});
  await expect(canvas).toHaveAttribute('data-graphics-status',status,{timeout:20000});
}
test('both options screens use the same device preference without advancing a turn',async({page},info)=>{
  test.setTimeout(360_000); // Three boots plus both style switches on software WebGPU.
  const requests:string[]=[];
  page.on('request',request=>{if(request.url().includes('/styles/objects/')) requests.push(request.url());});
  const errors=await open(page);
  const shot=async(name:string)=>page.locator('#game-canvas').screenshot({path:info.outputPath(name+'.png')});
  await freeze(page); await selected(page,'2d');
  await shot('original-menu');
  await control(page,'游戏选项');
  await shot('original-options');
  expect(requests).toEqual([]);
  await control(page,'2DHD 高清'); await selected(page,'2dhd');
  await shot('hd-options');
  await control(page,'返回'); await selected(page,'2dhd');
  await shot('hd-menu');
  expect(requests.some(url=>url.endsWith('.webp'))).toBe(true);
  expect(requests.some(url=>/\.glb(?:\.gz)?$/.test(url))).toBe(true);
  await open(page);await freeze(page);
  await selected(page,'2dhd');
  await create(page);await freeze(page);await selected(page,'2dhd');
  const state=(await inspectState(page)).state;
  await shot('hd-map');
  await control(page,'系统操作');await control(page,'音量设置');
  await control(page,'3D 像素立体'); await selected(page,'3d');
  await shot('pixel-options');
  await control(page,'返回');await control(page,'返回');
  await selected(page,'3d'); await shot('pixel-map');
  await control(page,'地图浏览');await selected(page,'3d');await shot('pixel-overview');
  expect((await inspectState(page)).state).toEqual(state);
  await page.keyboard.down('Escape');
  try { await expect.poll(async()=>(await diagnostic(page)).screen).toBe('Game'); }
  finally { await page.keyboard.up('Escape'); }
  expect(requests.some(url=>/\.glb(?:\.gz)?$/.test(url))).toBe(true);
  expect((await inspectState(page)).state).toEqual(state);
  await control(page,'系统操作');await control(page,'音量设置');
  await control(page,'2D 原版'); await selected(page,'2d');
  await control(page,'返回');await control(page,'返回');
  expect((await inspectState(page)).state).toEqual(state);
  await shot('original-map');
  expect(errors).toEqual([]);
});

test('the original street and Blender actor render in the menu and creator and survives a display resize',async({page},info)=>{
  const errors=await open(page);
  await freeze(page);await control(page,'游戏选项');await control(page,'3D 像素立体');
  await selected(page,'3d');await control(page,'返回');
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
    for(const [label,style] of [['2DHD 高清','2dhd'],['3D 像素立体','3d']] as const) {
      await open(page);await freeze(page);
      await control(page,'游戏选项');await control(page,label);
      await selected(page,style);await control(page,'返回');
      expect(await capture(style)).toEqual(baseline);
    }
    expect(errors).toEqual([]);
  });
}

test.describe('verified packs',()=>{
  test.use({serviceWorkers:'block'});
  test('broken pack falls back to the original without accepting unverified bytes',async({page})=>{
    let attempts=0;
    await page.route(/\/styles\/objects\/.*\.webp$/,route=>{
      attempts++;
      return route.fulfill({body:'corrupt'});
    });
    const errors=await open(page);
    await freeze(page);await control(page,'游戏选项');await control(page,'2DHD 高清');
    await selected(page,'2d','fallback');
    expect(attempts).toBeGreaterThan(0);
    await control(page,'2D 原版');await selected(page,'2d');
    expect(errors).toEqual([]);
  });
  test('damaged model kit falls back without replacing the preference or reloading',async({page})=>{
    const images:string[]=[];
    page.on('response',r=>{if(r.url().endsWith('.webp')) images.push(r.url());});
    const catalog=await (await page.request.get('assets/styles/manifest.json')).json();
    const modelHashes=new Set(Object.entries(catalog.resources)
      .filter(([id])=>id.startsWith('model/')&&!id.startsWith('model/hd2d/'))
      .map(([,value])=>(value as {sha256:string}).sha256));
    await page.route('**/*.glb*', route=>modelHashes.has(route.request().url().split('/').at(-1)?.split('.')[0]??'')
      ?route.fulfill({body:'bad glb'}):route.continue());
    const errors=await open(page);
    await freeze(page);await control(page,'游戏选项');await control(page,'3D 像素立体');
    await selected(page,'2dhd','fallback');
    await expect.poll(()=>images.length).toBeGreaterThan(0);
    await expect(page.locator('#game-canvas')).toHaveAttribute('data-requested-style','3d');
    await control(page,'2D 原版');await selected(page,'2d');
    await control(page,'返回');
    expect(errors).toEqual([]);
  });
  test('a missing pixel stage returns to the original without losing the selected style',async({page})=>{
    await page.route('**/*.glb*',route=>route.fulfill({body:'damaged'}));
    const errors=await open(page);
    await freeze(page);await control(page,'游戏选项');await control(page,'2DHD 高清');
    await selected(page,'2d','fallback');
    await expect(page.locator('#game-canvas')).toHaveAttribute('data-requested-style','2dhd');
    expect(errors).toEqual([]);
  });
});
