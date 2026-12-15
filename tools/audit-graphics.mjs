// Every published event and evaluation slot is rendered through the production passes.
// Uses only the loopback test build. No save import, cloud requests or time advancement.
import {browserOptions} from '../tests/bevy-web/browser.ts';
import { chromium } from '@playwright/test';
import { readFile, writeFile, mkdir } from 'node:fs/promises';
import { createHash } from 'node:crypto';
import sharp from 'sharp';
import { staticServer } from './serve-test-site.mjs';
import { verifyStyles } from './verify-assets.mjs';
import { checkIllustrations } from './check-illustrations.mjs';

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
const records=[],seen=new Set(),errors=[];
const subjectSources=new Map(),sourcePixels=new Map();
try{
 const page=await browser.newPage({viewport:{width:640,height:480},serviceWorkers:'block'});
 page.on('pageerror',e=>errors.push(e.message));
 page.on('console',m=>{if(/validation error|uncaptured error|shader error/i.test(m.text()))errors.push(m.text());});
 await page.goto('http://127.0.0.1:'+server.address().port+'/VirtualLife/');
 await page.waitForFunction(()=>window.__virtualLifeBevy?.reviewScene && document.querySelector('canvas').dataset.ready==='true',null,{timeout:90000});
 await page.evaluate(()=>window.__virtualLifeBevy.input({frameMs:0}));
 const canvas=page.locator('#game-canvas');
 for(const style of ['2dhd','3d']){
   for(const scene of slots){
     const file=style+'-'+scene.replace('/','-').replace(/\.bmp$/i,'')+'.png';
     const [kind,name]=scene.split('/');
     const ending=kind==='summary';
     const card=!ending&&!name.startsWith('bg');
     const resource=(ending?'cd/data/evaluate/bg/':card?'install/mission/':'install/bmp/')+name;
     const object=objects.get(manifest.resources[resource].sha256);
     const layout=await layoutFor(scene);
     await page.evaluate(async ({scene,style,path})=>{
       const response=await fetch(path);
       if(!response.ok)throw Error('Failed to load '+path);
       window.__virtualLifeBevy.reviewScene(scene,style,new Uint8Array(await response.arrayBuffer()));
     },{scene,style,path:object.path});
     await page.waitForFunction(({scene,style})=>{
       const d=document.querySelector('canvas').dataset;
       return d.graphicsMap===scene && d.graphicsStyle===style && d.graphicsStatus==='ready';
     },{scene,style});
     const bytes=await canvas.screenshot({path:output+'/'+file});
     const {data,info}=await sharp(bytes).removeAlpha().raw().toBuffer({resolveWithObject:true});
     const sha256=createHash('sha256').update(data).digest('hex');
     const colors=new Set();
     for(let i=0;i<data.length-2;i+=93)colors.add(data.readUIntBE(i,3));
     if(info.width!==640||info.height!==480||colors.size<128||seen.has(sha256)||errors.length)throw Error(JSON.stringify({file,colors:colors.size,errors,duplicate:seen.has(sha256)}));
     // Measure the real aperture, without the surrounding dialog, badge or title.
     const region=async (left,top,width,height)=>{
       const pixels=await sharp(bytes).extract({left,top,width,height}).removeAlpha().raw().toBuffer();
       const palette=new Set();
       for(let i=0;i<pixels.length;i+=15)palette.add(pixels.readUIntBE(i,3));
       if(palette.size<24)throw Error(file+' empty region at '+left+','+top);
       return createHash('sha256').update(pixels).digest('hex');
     };
     const view=ending?await region(380,309,240,85):card?
       (await region(72,33,110,202))+(await region(460,33,108,202)):
       await region(72,33,496,202);
     const subject=ending?await region(418,14,172,240):card?await region(188,37,264,255):undefined;
     if(seen.has(view))throw Error(file+' duplicates the background of another shot');
     if(subject){
       // Director and bank president genuinely share a source portrait.
       // Require a one-to-one mapping between original objects and rendered crops.
       if((subjectSources.has(subject)&&subjectSources.get(subject)!==object.sha256)||
         (sourcePixels.has(object.sha256)&&sourcePixels.get(object.sha256)!==subject))
         throw Error(file+' changed or substituted the original illustration');
       subjectSources.set(subject,object.sha256);
       sourcePixels.set(object.sha256,subject);
     }
     seen.add(view);
     seen.add(sha256);
     records.push({scene,style,sha256,file,colors:colors.size,view,subject,resource,title:layout.title,place:layout.place});
     if(records.length%20===0)console.log(records.length,'/',slots.length*2,file);
   }
 }
 await checkIllustrations(dir,output,records,manifest);
 const html=slots.map((scene,i)=>'<article id="'+scene.split('/')[1].split('.')[0]+'"><h2>'+scene+' · '+records[i].title+'</h2>'+[records[i],records[i+slots.length]].map(r=>'<a href="'+r.file+'"><img loading="lazy" alt="'+r.style+'" width="480" height="360" src="'+r.file+'"></a>').join('')+'</article>').join('\n');
 await writeFile(output+'/index.html','<!doctype html><meta charset="utf-8"><title>事件与结局场景校验</title><style>body{background:#142238;color:#fff2c7;font:15px system-ui;text-align:center}img{max-width:48%;height:auto;margin:4px}article{margin:2em auto}</style><h1>事件与结局 · 2DHD / HD-3D</h1>'+html);
 console.log(result,records.length,'distinct GPU frames');
} finally{
 await writeFile(output+'/checks.json',JSON.stringify({result,records,errors},null,2));
 await browser.close();server.close();
}
