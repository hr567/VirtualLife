// Every published event and evaluation slot is rendered through the production passes.
// Uses only the loopback test build. No save import, cloud requests or time advancement.
import {browserOptions} from '../../browser/browser.ts';
import { chromium } from '@playwright/test';
import { readFile, writeFile, mkdir } from 'node:fs/promises';
import { createHash } from 'node:crypto';
import sharp from 'sharp';
import { staticServer } from '../browser/serve-test-site.mjs';
import { verifyStyles } from '../../../tools/validation/verify-assets.mjs';
import { checkIllustrations, renderIndex } from './check-illustrations.mjs';

const dir=process.env.TEST_SITE_ROOT??'output/test-site';
const output=process.env.GRAPHICS_REVIEW_DIR??'output/graphics-review/variants';
await mkdir(output,{recursive:true});
const result=await verifyStyles(dir);
const read=async file=>JSON.parse(await readFile(dir+'/assets/'+file,'utf8'));
const slots=[
 ...(await read('catalog/events.json')).backgrounds.records.map(r=>'event/'+r.text.toLowerCase()),
 ...(await read('catalog/rules.json')).endingSummary.backgrounds.flat().map(s=>'summary/'+s.split('/').at(-1)),
];
const manifest=await read('manifest.json');
const objects=new Map(manifest.objects.map(o=>[o.sha256,o]));
const styleManifest=await read('styles/manifest.json');
const layoutFor=async scene=>{
 const hash=styleManifest.resources['map/'+scene].sha256;
 const object=styleManifest.objects.find(o=>o.sha256===hash);
 return JSON.parse(await readFile(dir+'/'+object.path,'utf8'));
};
const server=staticServer(dir,'/VirtualLife/');
await new Promise(resolve=>server.listen(0,'127.0.0.1',resolve));
const browser=await chromium.launch(browserOptions);
const records=[],errors=[];
try{
 const page=await browser.newPage({viewport:{width:640,height:480},serviceWorkers:'block'});
 page.on('pageerror',e=>errors.push(e.message));
 page.on('console',m=>{if(/validation error|uncaptured error|shader error/i.test(m.text()))errors.push(m.text());});
 for(const style of ['2dhd','2d','3d']){
   await page.goto('http://127.0.0.1:'+server.address().port+'/VirtualLife/'+(style==='2d'?'':style));
   await page.waitForFunction(()=>window.__virtualLifeBevy?.reviewScene && document.querySelector('canvas').dataset.ready==='true',null,{timeout:90000});
   await page.evaluate(()=>window.__virtualLifeBevy.input({frameMs:0}));
   for(const scene of slots)for(const time of style==='2dhd'?[0,1200,2800]:[0]){
     const file=style+'-'+scene.replace('/','-').replace(/\.bmp$/i,'')+(time?'-'+time:'')+'.png';
     const [kind,name]=scene.split('/');
     const ending=kind==='summary';
     const card=!ending&&!name.startsWith('bg');
     const resource=(ending?'cd/data/evaluate/bg/':card?'install/mission/':'install/bmp/')+name;
     const object=objects.get(manifest.resources[resource].sha256);
     const layout=await layoutFor(scene);
     await page.evaluate(async ({scene,path,time})=>{
       const response=await fetch(path);
       if(!response.ok)throw Error('Failed to load '+path);
       window.__virtualLifeBevy.reviewScene(scene,new Uint8Array(await response.arrayBuffer()),time);
     },{scene,path:object.path,time});
     await page.waitForFunction(({scene,style,time})=>{
       const d=document.querySelector('canvas').dataset;
       return d.graphicsMap===scene && d.graphicsStyle===style && d.graphicsStatus==='ready' && d.graphicsTime===String(time);
     },{scene,style,time},{timeout:90000});
     // At 640 x 480 the canvas fills the viewport. The receipt is produced
     // after GPU submission. Allow a compositor frame before capturing.
     await page.evaluate(()=>new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve))));
     const bytes=await page.screenshot({path:output+'/'+file});
     const {data,info}=await sharp(bytes).removeAlpha().raw().toBuffer({resolveWithObject:true});
     const sha256=createHash('sha256').update(data).digest('hex');
     const colors=new Set();
     for(let i=0;i<data.length-2;i+=93)colors.add(data.readUIntBE(i,3));
     if(info.width!==640||info.height!==480||colors.size<8||errors.length||layout.source!==resource)
       throw Error(JSON.stringify({file,colors:colors.size,resource,actual:layout.source,errors}));
     records.push({scene,style,time,sha256,file,colors:colors.size,resource});
     if(records.length%20===0)console.log(records.length,'/',slots.length*5,file);
   }
 }
 await checkIllustrations(dir,output,records,manifest);
 await renderIndex(output,records);
 console.log(result,records.length,'GPU frames');
} finally{
 await writeFile(output+'/checks.json',JSON.stringify({result,records,errors},null,2));
 await browser.close();server.close();
}
