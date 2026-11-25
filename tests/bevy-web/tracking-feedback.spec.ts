// Public ready checkpoint, real controls, and exact visible-loop times.
import { expect, test, type Page } from '@playwright/test';
import { readFileSync } from 'node:fs';
import { writeFile } from 'node:fs/promises';
import { control, diagnostic, freeze, importScenario, open, ready, scenario } from './helpers';
import { png } from './images';
import { compare, pins, unchanged } from './tracking-feedback-oracle';
type Json=Record<string,any>;
const soft=expect.configure({soft:true});
test.use({viewport:{width:640,height:480},deviceScaleFactor:1});
async function read(page:Page):Promise<Json>{const v=await page.evaluate(async()=>window.__virtualLifeBevy!.inspect!());return{...v,state:JSON.parse(v.domain).state,ui:JSON.parse(v.presentationJson)};}
const game=(v:Json):Json=>v.state.pending.state;

test('tracking feedback keeps its last decoded picture across both strict loop-reset boundaries',async({page},info)=>{
 test.setTimeout(600_000);const errors=await open(page);page.on('console',m=>{if(m.type()==='error')errors.push(m.text());});
 const samples:Json[]=[],inputs:Json[]=[],pixels:Json[]=[];let clockMs=0,complete=false;
 async function record(label:string):Promise<Json>{const v=await read(page);samples.push({label,...v});return v;}
 async function tick(ms:number,label:string):Promise<Json>{
  await ready(page);clockMs+=ms;
  await page.evaluate(async({frameMs,expected})=>{const api=window.__virtualLifeBevy!;api.input!({frameMs});
   for(let frame=0;frame<300;frame++){await new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r)));
    if(!api.diagnostics.loading&&(api.diagnostics.snapshot.pending as any)?.state?.clockMs===expected)return;
   }throw Error('Tracking route did not consume the requested clock step');
  },{frameMs:ms,expected:clockMs});inputs.push({label,frameMs:ms});return record(label);
 }
 async function click(label:string):Promise<Json>{
  await page.evaluate(()=>{(window as any).__trackingPress=null;window.addEventListener('pointerdown',event=>{
   (window as any).__trackingPress={trusted:event.isTrusted,button:event.button};},{once:true,capture:true});});
  await control(page,label);const event=await page.evaluate(()=>(window as any).__trackingPress);expect(event).toEqual({trusted:true,button:0});
  inputs.push({label,event});const v=await record(label);expect(game(v).clockMs).toBe(clockMs);return v;
 }
 async function image(label:string,frame:1|2):Promise<void>{
  const before=await read(page),bytes=await page.locator('#game-canvas').screenshot({path:info.outputPath(label+'.png')});
  expect((await read(page)).domain).toBe(before.domain);const result=compare(png(bytes),frame);pixels.push({label,frame,...result});
  await info.attach(label,{body:bytes,contentType:'image/png'});soft(result.mismatches,label+' original FLC pixels').toBe(0);
  soft(result.wrongFrameMismatches,label+' frame-zero negative control').toBe(result.points);
 }
 try{
  await freeze(page);await importScenario(page,'activity-minigame-tracking-ready');await ready(page);await page.locator('#game-canvas').focus();
  const original=JSON.parse(JSON.parse(readFileSync(scenario('activity-minigame-tracking-ready'),'utf8')).payload).state;
  let v=await record('unchanged-public-ready');expect(game(v)).toEqual(original.pending.state);expect(v.state.rng).toEqual(original.rng);clockMs=game(v).clockMs;
  await page.evaluate(()=>{(window as any).__trackingKey=null;window.addEventListener('keydown',event=>{
   (window as any).__trackingKey={code:event.code,trusted:event.isTrusted,repeat:event.repeat};},{once:true,capture:true});});
  await page.keyboard.down('Enter');await ready(page);await page.keyboard.up('Enter');await ready(page);
  const key=await page.evaluate(()=>(window as any).__trackingKey);expect(key).toEqual({code:'Enter',trusted:true,repeat:false});inputs.push({label:'start',key});v=await record('start');
  expect(game(v).phase).toBe('reveal');
  for(let i=0;i<400&&game(v).phase!=='memorize';i++)v=await tick(17,'reveal-'+i);
  expect(game(v).phase).toBe('memorize');v=await click('开始追踪');expect(game(v).phase).toBe('shuffleWait');
  v=await tick(1000,'shuffle-wait');expect(game(v).phase).toBe('shuffle');
  for(let i=0;i<400&&game(v).phase!=='choose';i++)v=await tick(71,'shuffle-'+i);
  expect(game(v).phase).toBe('choose');const target=game(v).target;
  v=await click('选择第 '+(target+1)+' 个');expect(game(v).phase).toBe('roundResult');expect(game(v).selected).toBe(target);
  expect(game(v)).toMatchObject({choiceDrawPending:true,correct:0,outcomes:[]});
  await page.mouse.move(600,460);await ready(page);inputs.push({label:'move-pointer-away',mouse:[600,460]});await record('pointer-away');
  v=await tick(115,'first-feedback-update');expect(game(v).animations[0].frame).toBe(0);
  v=await tick(115,'feedback-frame-one');expect(game(v).animations[0].frame).toBe(1);
  for(let loop=1;loop<=2;loop++){
   v=await tick(115,'loop-'+loop+'-last');expect(game(v).feedbackLoops).toBe(loop);expect(game(v).animations[0].frame).toBe(0);await image('loop-'+loop+'-last',2);
   v=await tick(1,'loop-'+loop+'-retained');expect(game(v).feedbackLoops).toBe(loop);expect(game(v).animations[0].frame).toBe(0);await image('loop-'+loop+'-retained',2);
   v=await tick(113,'loop-'+loop+'-strict-114');expect(game(v).animations[0].frame).toBe(0);await image('loop-'+loop+'-strict-114',2);
   v=await tick(1,'loop-'+loop+'-next-decode');expect(game(v).animations[0].frame).toBe(1);await image('loop-'+loop+'-next-decode',1);
  }
  v=await tick(115,'third-loop-last');expect(game(v).feedbackLoops).toBe(3);expect(game(v).feedbackExit).toBe(true);expect(game(v).feedbackVisible).toBe(true);await image('third-loop-last',2);
  expect(page.url()).toBe('http://127.0.0.1:4173/VirtualLife/');expect(await page.title()).toBe('虚拟人生');
  expect((await diagnostic(page)).error).toBeNull();expect(errors).toEqual([]);unchanged();complete=true;
 }finally{
  const path=info.outputPath('tracking-feedback.json');await writeFile(path,JSON.stringify({schema:'tracking-feedback-v1',samples,inputs,pixels,pins,errors,complete,
   identity:{url:page.url(),title:await page.title(),viewport:page.viewportSize(),renderer:await page.locator('#game-canvas').getAttribute('data-renderer')},
   limits:'Public checkpoint and trusted key/pointer events with explicit time; original FLC RGB in an unobstructed upper strip, not original GUI or historical device output',
  },(_k,v)=>typeof v==='bigint'?v.toString():v,2));await info.attach('tracking-feedback.json',{path,contentType:'application/json'});
 }
});
