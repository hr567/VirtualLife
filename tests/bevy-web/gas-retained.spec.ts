// Public checkpoint -> two real Space presses with ordinary held movement.
// No domain or presentation state is injected. Timings are explicit and fixed.
import { expect, test, type Page } from '@playwright/test';
import { readFileSync } from 'node:fs';
import { writeFile } from 'node:fs/promises';
import { diagnostic, freeze, importScenario, open, ready, scenario } from './helpers';
import { png } from './images';
import { compare, pins, unchanged } from './gas-retained-oracle';

type Json = Record<string, any>;
test.use({ viewport: { width: 640, height: 480 }, deviceScaleFactor: 1 });
const soft = expect.configure({ soft: true });
async function read(page: Page): Promise<Json> {
  const value = await page.evaluate(async () => window.__virtualLifeBevy!.inspect!());
  return { ...value, state: JSON.parse(value.domain).state, ui: JSON.parse(value.presentationJson) };
}
const game = (value: Json): Json => value.state.pending.state;


test('gas yawn input submits its drawn player before its logical reset',async({page},info)=>{
 test.setTimeout(240_000);const errors=await open(page);page.on('console',m=>{if(m.type()==='error')errors.push(m.text());});
 const samples:Json[]=[],inputs:Json[]=[],pixels:Json[]=[];let complete=false;
 async function record(label:string):Promise<Json>{const v=await read(page);samples.push({label,...v});return v;}
 async function tick(ms:number,label:string):Promise<Json>{const before=await read(page);await page.evaluate(frameMs=>window.__virtualLifeBevy!.input!({frameMs}),ms);await expect.poll(async()=>game(await read(page)).clockMs).toBe(game(before).clockMs+ms);await ready(page);inputs.push({label,frameMs:ms});return record(label);}
 async function release(label:string):Promise<Json>{await page.keyboard.down('Space');await ready(page);await page.keyboard.up('Space');await ready(page);inputs.push({label,key:'Space:up'});return record(label);}
 async function image(label:string,_v:Json,frame:number,standing=false):Promise<void>{const bytes=await page.locator('#game-canvas').screenshot({path:info.outputPath(label+'.png')});const result=compare(png(bytes),frame,standing);pixels.push({label,frame,...result});await info.attach(label,{body:bytes,contentType:'image/png'});soft(result.mismatches,label+' native FLC').toBe(0);if(!standing){soft(result.wrongIdleMismatches,label+' wrong idle').toBe(result.points);soft(result.wrongResetMismatches,label+' wrong reset frame').toBe(result.points);}}
 try{
  await freeze(page);await importScenario(page,'activity-minigame-gas-playing');await ready(page);await page.locator('#game-canvas').focus();
  let v=await record('unchanged-public-entry');const original=JSON.parse(JSON.parse(readFileSync(scenario('activity-minigame-gas-playing'),'utf8')).payload).state;
  expect(game(v)).toEqual(original.pending.state);expect(v.state.rng).toEqual(original.rng);


  for(let i=0;i<400&&game(v).playerState!==1;i++)v=await tick(17,'wait-for-yawn-'+i);
  expect(game(v).playerState).toBe(1);
  for(let i=0;i<24;i++)v=await tick(143,'yawn-frame-'+i);
  const decoded=game(v).animations[1].frame;expect(decoded).toBeGreaterThan(0);expect(decoded).toBeLessThan(27);
  await image('yawn-before-input',v,decoded);
  v=await release('throw-during-yawn');v=await tick(1,'submit-after-logical-reset');
  expect(game(v).phase).toBe('playing');expect(game(v).playerState).toBe(0);expect(game(v).animations[1].frame).toBe(0);
  await image('retained-yawn-after-reset',v,decoded);
  v=await tick(1,'next-player-draw');await image('next-idle-player',v,decoded,true);
  unchanged();expect(errors).toEqual([]);expect((await diagnostic(page)).error).toBeNull();complete=true;
 }finally{const path=info.outputPath('gas-retained.json');await writeFile(path,JSON.stringify({schema:'gas-retained-v1',samples,inputs,pixels,pins,errors,complete,identity:{url:page.url(),title:await page.title(),viewport:page.viewportSize()},limits:'Explicit render-loop steps from unchanged public checkpoint; raw FLC pixels, no historical GUI or physical device claim'},(_k,v)=>typeof v==='bigint'?v.toString():v,2));await info.attach('gas-retained.json',{path,contentType:'application/json'});}
});
