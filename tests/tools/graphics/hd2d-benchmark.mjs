// Local-only benchmark. Counts browser callbacks during an active, animated map.
import { chromium } from '@playwright/test';
import { mkdir,writeFile } from 'node:fs/promises';
import { browserOptions } from '../../browser/browser.ts';
import { open,control,importScenario } from '../../browser/helpers.ts';
import { staticServer } from '../browser/serve-test-site.mjs';
const server=staticServer(process.env.TEST_SITE_ROOT??'output/test-site','/VirtualLife/');
await new Promise(resolve=>server.listen(0,'127.0.0.1',resolve));
const browser=await chromium.launch(browserOptions);
const name=process.env.PLAYWRIGHT_NATIVE_GPU==='1'?'native':'swiftshader';
const root=(process.env.HD2D_BENCHMARK_DIR??'output/hd2d')+'/'+name;
await mkdir(root,{recursive:true});
const result={adapter:null,samples:[],errors:[]};
try{
 const page=await browser.newPage({baseURL:'http://127.0.0.1:'+server.address().port+'/VirtualLife/',serviceWorkers:'block',viewport:{width:1100,height:820}});
 page.on('pageerror',e=>console.error(e.message));
 page.on('console',msg=>{
  if(/error:|invalid|wgsl|failed|panic|validation/i.test(msg.text())&&result.errors.length<12){
   console.error(msg.text());result.errors.push(msg.text());
  }
 });
 const errors=await open(page);
 result.adapter=await page.evaluate(async()=>{
   const gpu=await navigator.gpu.requestAdapter();
   if(!gpu)return null;
   const {vendor,architecture,device,description,isFallbackAdapter}=gpu.info;
   return {vendor,architecture,device,description,isFallbackAdapter};
 });
 console.log(result.adapter);
 await control(page,'游戏选项');await control(page,'2DHD 高清');
 const wait=async()=>page.waitForFunction(()=>{
   const el=document.querySelector('#game-canvas');
   return el.dataset.graphicsStyle==='2dhd'&&el.dataset.graphicsStatus==='ready';
 },null,{timeout:30000});
 await wait();await control(page,'返回');await wait();
 const canvas=page.locator('#game-canvas');
 await canvas.screenshot({path:root+'/menu.png'});
 await importScenario(page,'map-park');await wait();
 for(const [width,height] of [[1100,820],[390,844],[844,390]]){
    await page.setViewportSize({width,height});
    await page.waitForTimeout(1200);await wait();
    const stats=await page.evaluate(async()=>{
       const times=[];
       await new Promise(resolve=>{
         function count(t){times.push(t);if(t-times[0]>=5000&&times.length>=10)resolve();else requestAnimationFrame(count)}
         requestAnimationFrame(count);
       });
       const intervals=times.slice(1).map((t,i)=>t-times[i]).sort((a,b)=>a-b);
       return {frames:intervals.length,meanFps:1000*intervals.length/(times.at(-1)-times[0]),p95Ms:intervals[Math.floor(intervals.length*.95)]};
    });
    result.samples.push({width,height,...stats});console.log(width,height,stats);
    await canvas.screenshot({path:root+'/park-'+width+'.png'});
 }
 if(errors.length||result.errors.length)throw Error('WebGPU errors '+errors.join());
}finally{
 await writeFile(root+'/performance.json',JSON.stringify(result,null,2));
 await browser.close();server.close();
}
