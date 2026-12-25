// Additional states in the native menu, including real pointer edges.
// Runs on a local test build only, with no external data or saved browser profile.
import {chromium} from '@playwright/test';
import {mkdir,writeFile} from 'node:fs/promises';
import {open,control,diagnostic,ready,freeze,screenPoint,importScenario} from '../../browser/helpers.ts';
import {browserOptions} from '../../browser/browser.ts';
import {staticServer} from '../browser/serve-test-site.mjs';

const dir=process.env.HD2D_CONTROL_DIR??'output/hd2d/controls';
await mkdir(dir,{recursive:true});
const server=staticServer(process.env.TEST_SITE_ROOT??'output/test-site','/VirtualLife/');
await new Promise(resolve=>server.listen(0,'127.0.0.1',resolve));
const browser=await chromium.launch(browserOptions);
const shots=[];
try{
 const page=await browser.newPage({baseURL:'http://127.0.0.1:'+server.address().port+'/VirtualLife/',
    serviceWorkers:'block',viewport:{width:820,height:620},deviceScaleFactor:2});
 const errors=await open(page);
 const canvas=page.locator('#game-canvas');
 async function shot(id){
  await ready(page);
  // Mouse release can expose the previous page's ready receipt before
  // the new scene and its GLB have been submitted to the compositor.
  const scene=id.startsWith('profile')?'profile':id.startsWith('map-')?'park':undefined;
  await page.waitForFunction(scene=>{
   const d=document.querySelector('canvas').dataset;
   return d.graphicsStyle==='2dhd'&&d.graphicsStatus==='ready'&&(!scene||d.graphicsMap===scene);
  },scene,{timeout:90000});
  await ready(page);
  const {screen,controls}=await diagnostic(page);
  const png='hd-state-'+id+'.png';
  await canvas.screenshot({path:dir+'/'+png,timeout:90000});
  shots.push({png,screen,controls});console.log(id,screen);
 }
 await freeze(page);
 await control(page,'游戏选项');
 await control(page,'2DHD 高清');
 await shot('preset');
 await control(page,'返回');await shot('menu');
 const target=(await diagnostic(page)).controls.find(c=>c.label==='开始新游戏');
 const point=await screenPoint(page,target);
 await page.mouse.move(point.x,point.y);await shot('hover');
 await page.mouse.down();await shot('pressed');
 await page.mouse.up();await shot('profile');
 await page.setViewportSize({width:390,height:844});
 await shot('profile-phone');
 await page.reload();await ready(page);await freeze(page);
 await control(page,'继续游戏');await shot('saves');
 await importScenario(page,'map-park');await shot('map-phone');
 await page.setViewportSize({width:1280,height:540});await shot('map-wide');
 await control(page,'参数一览');await shot('status');
 await control(page,'返回地图');
 await page.setViewportSize({width:960,height:720});
 await control(page,'综合帮助');await shot('help');
 await control(page,'帮助分类 5');await shot('help-5');
 await page.keyboard.down('Escape');
 try{await ready(page)}finally{await page.keyboard.up('Escape')}
 await control(page,'道具一览');await shot('inventory');
 await page.reload();await ready(page);await freeze(page);
 await importScenario(page,'activity-native-item-shop-browse',2);await shot('shop');
 await page.reload();await ready(page);await freeze(page);
 await control(page,'退出游戏');await shot('exit-confirm');
 if(errors.length)throw Error(errors.join('\n'));
}finally{
 await writeFile(dir+'/controls.json',JSON.stringify(shots,null,2));
 await browser.close();server.close();
}
