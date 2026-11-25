// Public ready checkpoint, real numeric keypad input, and explicit visible-loop times.
// No score, RNG, game phase, or expected pixels are injected into the client.
import {expect,test,type Page} from '@playwright/test';
import {readFileSync} from 'node:fs';
import {writeFile} from 'node:fs/promises';
import {diagnostic,freeze,importScenario,open,ready,scenario} from './helpers';
import {png} from './images';
import {blank,compare,pins,unchanged} from './result-animations-oracle';
type Json=Record<string,any>;
const soft=expect.configure({soft:true});
test.use({viewport:{width:640,height:480},deviceScaleFactor:1});
async function read(page:Page):Promise<Json>{const value=await page.evaluate(async()=>window.__virtualLifeBevy!.inspect!());return {...value,state:JSON.parse(value.domain).state,ui:JSON.parse(value.presentationJson)};}
const game=(v:Json):Json=>v.state.pending.state;

test('earned hammer victory and reward decode frame zero before their strict animation clocks advance',async({page},info)=>{
  test.setTimeout(600_000);const errors=await open(page);
  page.on('console',m=>{if(m.type()==='error')errors.push(m.text());});
  const samples:Json[]=[],inputs:Json[]=[],pixels:Json[]=[];let complete=false,clockMs=0;
  async function record(label:string):Promise<Json>{const v=await read(page);samples.push({label,...v});return v;}
  async function tick(ms:number,label:string):Promise<Json>{
    clockMs+=ms;
    await page.evaluate(async({frameMs,expected})=>{
      const api=window.__virtualLifeBevy!;api.input!({frameMs});
      for(let frame=0;frame<300;frame++){
        await new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve)));
        if(!api.diagnostics.loading&&(api.diagnostics.snapshot.pending as any)?.state?.clockMs===expected)return;
      }
      throw Error('Result route did not consume the requested clock step');
    },{frameMs:ms,expected:clockMs});
    inputs.push({label,frameMs:ms});return record(label);
  }
  async function key(code:string,label:string):Promise<Json>{
    await page.evaluate(()=>{(window as any).__resultKey=null;window.addEventListener('keydown',e=>{(window as any).__resultKey={code:e.code,trusted:e.isTrusted,repeat:e.repeat};},{once:true,capture:true});});
    await page.keyboard.down(code);await ready(page);await page.keyboard.up(code);await ready(page);
    const event=await page.evaluate(()=>(window as any).__resultKey);expect(event).toEqual({code,trusted:true,repeat:false});
    inputs.push({label,event});return record(label);
  }
  async function image(label:string,kind:'win'|'bonus'|'blank',frame=0):Promise<void>{
    const bytes=await page.locator('#game-canvas').screenshot({path:info.outputPath(label+'.png')});
    const decoded=png(bytes),result=kind==='blank'?blank(decoded):compare(decoded,kind,frame,game(await read(page)).targets);
    pixels.push({label,kind,frame,...result});await info.attach(label,{body:bytes,contentType:'image/png'});
    soft(result.mismatches,label+' original source pixels').toBe(0);
    if('wrongFramePoints' in result&&(result as ReturnType<typeof compare>).wrongFramePoints>0)soft((result as ReturnType<typeof compare>).wrongFrameMismatches,label+' negative control').toBe((result as ReturnType<typeof compare>).wrongFramePoints);
  }
  try{
    await freeze(page);await importScenario(page,'activity-minigame-hammer-ready');await ready(page);await page.locator('#game-canvas').focus();
    const original=JSON.parse(JSON.parse(readFileSync(scenario('activity-minigame-hammer-ready'),'utf8')).payload).state;
    let value=await record('unchanged-public-ready');expect(game(value)).toEqual(original.pending.state);expect(value.state.rng).toEqual(original.rng);
    value=await key('Enter','start');expect(game(value).phase).toBe('playing');clockMs=game(value).clockMs;
    let iteration=0;
    while(game(value).clockMs-game(value).startedAt<45480&&game(value).score<80){
      value=await tick(17,'playing-'+iteration++);
      for(let i=0;i<9;i++){
        while(game(value).targets[i].phase===2&&game(value).targets[i].kind!==2){
          value=await key('Numpad'+(i+1),'strike-'+iteration+'-'+i);
        }
      }
    }
    expect(game(value).score).toBeGreaterThanOrEqual(80);
    // Put the ordinary hammer cursor outside both source-art rectangles.
    await page.mouse.move(103,60);await ready(page);
    value=await tick(45500-(game(value).clockMs-game(value).startedAt),'exact-timeout');expect(game(value).phase).toBe('playing');
    value=await tick(1,'winning-iteration');expect(game(value).phase).toBe('won');await image('win-cleared-surface','blank');
    for(const [ms,frame,label] of [[500,0,'first'],[100,0,'strict'],[1,1,'next'],[501,2,'delayed'],[101,3,'three'],[101,4,'four'],[101,0,'wrap']] as const){
      value=await tick(ms,'win-'+label);await image('win-'+label,'win',frame);
    }
    value=await tick(3000-(game(value).clockMs-game(value).resultAt),'exact-reward-boundary');expect(game(value).phase).toBe('won');
    value=await tick(1,'reward-entry');expect(game(value).phase).toBe('reward');expect(game(value).reward.visible).toBe(false);
    value=await tick(1,'reward-increment-initialization');expect(game(value).reward.visible).toBe(false);
    for(const [ms,frame,label] of [[500,0,'first'],[40,0,'strict'],[1,1,'next'],[200,2,'delayed']] as const){
      value=await tick(ms,'bonus-'+label);expect(game(value).reward.visible).toBe(true);await image('bonus-'+label,'bonus',frame);
    }
    expect(page.url()).toBe('http://127.0.0.1:4173/VirtualLife/');expect(await page.title()).toBe('虚拟人生');
    expect((await diagnostic(page)).error).toBeNull();expect(errors).toEqual([]);unchanged();complete=true;
  }finally{
    const path=info.outputPath('result-animations.json');
    await writeFile(path,JSON.stringify({schema:'result-animations-v1',samples,inputs,pixels,pins,errors,complete,
      identity:{url:page.url(),title:await page.title(),viewport:page.viewportSize(),renderer:await page.locator('#game-canvas').getAttribute('data-renderer')},
      limits:'Explicit render-loop times and trusted keyboard route; original source-art pixels and static PE order, no original GUI or physical-device claim'},(_k,v)=>typeof v==='bigint'?v.toString():v,2));
    await info.attach('result-animations.json',{path,contentType:'application/json'});
  }
});
