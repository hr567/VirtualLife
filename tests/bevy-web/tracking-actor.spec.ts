// Public ready route; trusted input; unchanged commands before/after the repair.
import {expect,test,type Page} from '@playwright/test';
import {readFileSync} from 'node:fs';
import {writeFile} from 'node:fs/promises';
import {control,diagnostic,freeze,importScenario,open,ready,scenario} from './helpers';
import {png} from './images';
import {compare,pins,revealSamples,unchanged} from './tracking-actor-oracle';
import {geometry,MotionReference} from './tracking-motion-reference';
type Json=Record<string,any>;
const soft=expect.configure({soft:true});
test.use({viewport:{width:640,height:480},deviceScaleFactor:1});
async function read(page:Page):Promise<Json>{const v=await page.evaluate(async()=>window.__virtualLifeBevy!.inspect!());return{...v,state:JSON.parse(v.domain).state,ui:JSON.parse(v.presentationJson)};}
const game=(v:Json):Json=>v.state.pending.state;
test('tracking draws pre-move actors and the last transformation through original movement boundaries',async({page},info)=>{
 test.setTimeout(600_000);const errors=await open(page);page.on('console',m=>{if(m.type()==='error')errors.push(m.text());});
 const samples:Json[]=[],inputs:Json[]=[],pixels:Json[]=[],motion:Json[]=[];let clockMs=0,complete=false;
 async function record(label:string):Promise<Json>{const v=await read(page);samples.push({label,...v});return v;}
 async function tick(ms:number,label:string):Promise<Json>{
  await ready(page);clockMs+=ms;await page.evaluate(async({frameMs,expected})=>{const api=window.__virtualLifeBevy!;api.input!({frameMs});
   for(let f=0;f<300;f++){await new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r)));if(!api.diagnostics.loading&&(api.diagnostics.snapshot.pending as any)?.state?.clockMs===expected)return;}
   throw Error('Tracking actor route did not consume its requested time step');
  },{frameMs:ms,expected:clockMs});inputs.push({label,frameMs:ms});return record(label);
 }
 async function image(label:string):Promise<void>{const before=await read(page),bytes=await page.locator('#game-canvas').screenshot({path:info.outputPath(label+'.png')});expect((await read(page)).domain).toBe(before.domain);const result=compare(png(bytes),label);pixels.push({label,...result});await info.attach(label,{body:bytes,contentType:'image/png'});soft(result.mismatches,label+' original actor pixels').toBe(0);soft(result.wrongPoseMismatches,label+' wrong-pose negative control').toBe(result.points);}
 function checkMotion(v:Json,ref:MotionReference,label:string):void{
  const actual=geometry(game(v)),expected=ref.snapshot(),draw=v.ui.runtime.tracking_actor_frame;
  const same=JSON.stringify(actual)===JSON.stringify(expected),rng=JSON.stringify(v.state.rng)===JSON.stringify(ref.rng);
  const actualDraw=draw?{phase:draw.draw_phase,objects:draw.before.map((o:Json)=>({x:o.x,y:o.y,sprite:o.sprite}))}:null;
  const expectedDraw=['shuffle','settle'].includes(ref.drawPhase)?{phase:ref.drawPhase,objects:ref.draw.map(o=>({x:o.x,y:o.y,sprite:o.sprite}))}:null;
  motion.push({label,actual,expected,rngActual:v.state.rng,rngExpected:{...ref.rng},same,rng,actualDraw,expectedDraw,drawMatches:JSON.stringify(actualDraw)===JSON.stringify(expectedDraw)});
 }
 try{
  await freeze(page);await importScenario(page,'activity-minigame-tracking-ready');await ready(page);await page.locator('#game-canvas').focus();
  const original=JSON.parse(JSON.parse(readFileSync(scenario('activity-minigame-tracking-ready'),'utf8')).payload).state;
  let v=await record('unchanged-public-ready');expect(game(v)).toEqual(original.pending.state);expect(v.state.rng).toEqual(original.rng);clockMs=game(v).clockMs;
  await page.evaluate(()=>{(window as any).__actorKey=null;window.addEventListener('keydown',e=>{(window as any).__actorKey={code:e.code,trusted:e.isTrusted,repeat:e.repeat};},{once:true,capture:true});});
  await page.keyboard.down('Enter');await ready(page);await page.keyboard.up('Enter');await ready(page);const key=await page.evaluate(()=>(window as any).__actorKey);expect(key).toEqual({code:'Enter',trusted:true,repeat:false});inputs.push({label:'start',key});v=await record('start');expect(game(v).revealedTarget).toBe(4);expect(game(v).phase).toBe('reveal');
  await page.mouse.move(600,460);await ready(page);inputs.push({label:'pointer-away',mouse:[600,460]});await record('pointer-away');
  for(let i=1;i<=320;i++){v=await tick(17,'reveal-'+i);const selected=revealSamples.find(s=>s.step===i);if(selected)await image(selected.label);}
  expect(game(v).phase).toBe('memorize');const ref=new MotionReference(game(v),v.state.rng);
  await page.evaluate(()=>{(window as any).__actorPress=null;window.addEventListener('pointerdown',e=>{(window as any).__actorPress={trusted:e.isTrusted,button:e.button};},{once:true,capture:true});});
  await control(page,'开始追踪');const event=await page.evaluate(()=>(window as any).__actorPress);expect(event).toEqual({trusted:true,button:0});inputs.push({label:'start-shuffle',event});v=await record('start-shuffle');expect(game(v).phase).toBe('shuffleWait');
  // Move the cursor outside both actor witnesses and any original prompt.
  await page.mouse.move(600,460);await ready(page);inputs.push({label:'shuffle-pointer-away',mouse:[600,460]});await record('shuffle-pointer-away');await image('wait-standing');
  v=await tick(999,'exact-sleep-minus-one');ref.step(999);checkMotion(v,ref,'exact-sleep-minus-one');
  v=await tick(1,'sleep-return-first-iteration');ref.step(1);checkMotion(v,ref,'sleep-return-first-iteration');
  for(let i=1;i<=400;i++){v=await tick(17,'motion-'+i);ref.step(17);checkMotion(v,ref,'motion-'+i);}
  soft(motion.filter(v=>!v.same||!v.rng).map(v=>v.label),'static closed-form native motion reference').toEqual([]);
  soft(motion.filter(v=>!v.drawMatches).map(v=>v.label),'native draw-before-move samples').toEqual([]);
  expect(game(v).phase).toBe('choose');expect(page.url()).toBe('http://127.0.0.1:4173/VirtualLife/');expect(await page.title()).toBe('虚拟人生');expect((await diagnostic(page)).error).toBeNull();expect(errors).toEqual([]);unchanged();complete=true;
 }finally{
  const path=info.outputPath('tracking-actor.json');await writeFile(path,JSON.stringify({schema:'tracking-actor-v1',samples,inputs,pixels,motion,pins,errors,complete,
   identity:{url:page.url(),title:await page.title(),viewport:page.viewportSize(),renderer:await page.locator('#game-canvas').getAttribute('data-renderer')},
   limits:'Static-instruction motion reference and source-FLC pixel witnesses; no original GUI or new machine-code execution. Actor clock retention across repeated native resources is outside this geometry check.',
  },(_k,v)=>typeof v==='bigint'?v.toString():v,2));await info.attach('tracking-actor.json',{path,contentType:'application/json'});
 }
});
