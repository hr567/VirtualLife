// Public tracking route; source FLC pixels and static per-resource clock model.
import {expect,test,type Page} from '@playwright/test';
import {readFileSync} from 'node:fs';
import {writeFile} from 'node:fs/promises';
import {control,diagnostic,freeze,importScenario,open,ready,scenario} from './helpers';
import {png} from './images';
import {compare,pins,unchanged} from './tracking-clock-oracle';
import {compare as revealPixels} from './tracking-actor-oracle';
import {ActorClockReference,type ClockPose} from './tracking-clock-reference';
import {geometry,MotionReference} from './tracking-motion-reference';
type Json=Record<string,any>;
const soft=expect.configure({soft:true});
const captures=new Map([[150,78],[169,175],[182,219],[230,258],[238,332],[260,1699],[264,3850],[320,3850]]);
test.use({viewport:{width:640,height:480},deviceScaleFactor:1});
async function read(page:Page):Promise<Json>{const v=await page.evaluate(async()=>window.__virtualLifeBevy!.inspect!());return{...v,state:JSON.parse(v.domain).state,ui:JSON.parse(v.presentationJson)};}
const game=(v:Json):Json=>v.state.pending.state;
test('tracking preserves each original resource clock through direction changes and destination standing',async({page},info)=>{
 test.setTimeout(600_000);const errors=await open(page);page.on('console',m=>{if(m.type()==='error')errors.push(m.text());});
 const samples:Json[]=[],inputs:Json[]=[],pixels:Json[]=[],checks:Json[]=[],motion:Json[]=[];let clockMs=0,complete=false;
 async function record(label:string):Promise<Json>{const v=await read(page);samples.push({label,...v});return v;}
 async function tick(ms:number,label:string):Promise<Json>{await ready(page);clockMs+=ms;await page.evaluate(async({frameMs,expected})=>{const api=window.__virtualLifeBevy!;api.input!({frameMs});for(let f=0;f<300;f++){await new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r)));if(!api.diagnostics.loading&&(api.diagnostics.snapshot.pending as any)?.state?.clockMs===expected)return;}throw Error('Tracking clock route did not consume its time step');},{frameMs:ms,expected:clockMs});inputs.push({label,frameMs:ms});return record(label);}
 function check(v:Json,label:string,poses:{native:ClockPose[];legacy:ClockPose[]}):void{const actual=poses.native.map(p=>{const c=v.ui.runtime.animations['tracking-object-'+p.slot];return{slot:p.slot,resource:c?.resource??null,frame:c?.frame??null};}),expected=poses.native.map(p=>({slot:p.slot,resource:p.resource,frame:p.frame}));checks.push({label,actual,expected,native:poses.native,legacy:poses.legacy,same:JSON.stringify(actual)===JSON.stringify(expected)});}
 async function image(label:string,poses?:{native:ClockPose[];legacy:ClockPose[]},points?:number):Promise<void>{const before=await read(page),bytes=await page.locator('#game-canvas').screenshot({path:info.outputPath(label+'.png')});expect((await read(page)).domain).toBe(before.domain);const result=poses?compare(png(bytes),poses.native,poses.legacy):revealPixels(png(bytes),label);pixels.push({label,...result});await info.attach(label,{body:bytes,contentType:'image/png'});if(points!==undefined)expect(result.points).toBe(points);soft(result.mismatches,label+' original pixels').toBe(0);soft('wrongFrameMismatches' in result?result.wrongFrameMismatches:result.wrongPoseMismatches,label+' negative control').toBe(result.points);}
 try{
  await freeze(page);await importScenario(page,'activity-minigame-tracking-ready');await ready(page);await page.locator('#game-canvas').focus();
  const original=JSON.parse(JSON.parse(readFileSync(scenario('activity-minigame-tracking-ready'),'utf8')).payload).state;
  let v=await record('unchanged-public-ready');expect(game(v)).toEqual(original.pending.state);expect(v.state.rng).toEqual(original.rng);clockMs=game(v).clockMs;
  await page.evaluate(()=>{(window as any).__clockKey=null;window.addEventListener('keydown',e=>{(window as any).__clockKey={code:e.code,trusted:e.isTrusted,repeat:e.repeat};},{once:true,capture:true});});
  await page.keyboard.down('Enter');await ready(page);await page.keyboard.up('Enter');await ready(page);const key=await page.evaluate(()=>(window as any).__clockKey);expect(key).toEqual({code:'Enter',trusted:true,repeat:false});inputs.push({label:'start',key});v=await record('start');expect(game(v).revealedTarget).toBe(4);expect(game(v).phase).toBe('reveal');
  await page.mouse.move(600,460);await ready(page);inputs.push({label:'pointer-away',mouse:[600,460]});await record('pointer-away');const clocks=new ActorClockReference();
  for(let i=1;i<=320;i++){v=await tick(17,'reveal-'+i);check(v,'reveal-'+i,clocks.reveal(17,i,4));}
  expect(game(v).phase).toBe('memorize');await image('last-reveal');const ref=new MotionReference(game(v),v.state.rng);
  await page.evaluate(()=>{(window as any).__clockPress=null;window.addEventListener('pointerdown',e=>{(window as any).__clockPress={trusted:e.isTrusted,button:e.button};},{once:true,capture:true});});
  await control(page,'开始追踪');const event=await page.evaluate(()=>(window as any).__clockPress);expect(event).toEqual({trusted:true,button:0});inputs.push({label:'start-shuffle',event});v=await record('start-shuffle');expect(game(v).phase).toBe('shuffleWait');check(v,'standing-before-sleep',clocks.standing());
  await page.mouse.move(600,460);await ready(page);inputs.push({label:'shuffle-pointer-away',mouse:[600,460]});await record('shuffle-pointer-away');await image('wait-standing');
  v=await tick(999,'exact-sleep-minus-one');ref.step(999);clocks.wait(999);
  v=await tick(1,'sleep-return-first-iteration');ref.step(1);check(v,'sleep-return-first-iteration',clocks.motion(1,ref.drawPhase,ref.draw));
  for(let i=1;i<=400;i++){
   v=await tick(17,'motion-'+i);ref.step(17);const poses=clocks.motion(17,ref.drawPhase,ref.draw);check(v,'motion-'+i,poses);
   const actual=geometry(game(v)),expected=ref.snapshot(),same=JSON.stringify(actual)===JSON.stringify(expected),rng=JSON.stringify(v.state.rng)===JSON.stringify(ref.rng);
   motion.push({label:'motion-'+i,actual,expected,same,rng,rngActual:v.state.rng,rngExpected:{...ref.rng}});
   if(captures.has(i))await image('clock-'+i,poses,captures.get(i));
  }
  soft(checks.filter(c=>!c.same).map(c=>c.label),'native per-resource frame clocks').toEqual([]);expect(motion.filter(c=>!c.same||!c.rng)).toEqual([]);
  expect(game(v).phase).toBe('choose');expect(errors).toEqual([]);expect((await diagnostic(page)).error).toBeNull();unchanged();complete=true;
 }finally{
  const path=info.outputPath('tracking-clock.json');await writeFile(path,JSON.stringify({schema:'tracking-clock-v1',samples,inputs,pixels,checks,motion,pins,errors,complete,
   identity:{url:page.url(),title:await page.title(),viewport:page.viewportSize(),renderer:await page.locator('#game-canvas').getAttribute('data-renderer')},
   limits:'Original PE clock ownership and source-FLC RGB, not an original GUI capture. The native deadline reference uses an explicit uptime epoch. Round changes, explicit paired jumps, help and old-save history are controlled Rust checks; this public browser route covers the first reveal through destination standing.',
  },(_k,v)=>typeof v==='bigint'?v.toString():v,2));await info.attach('tracking-clock.json',{path,contentType:'application/json'});
 }
});
