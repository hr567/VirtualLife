import { test, expect, type Page } from './reference';
import { readFileSync } from '../support/resources';
import { continueNewGameGuide, noMidSave, control, diagnostic, freeze, importScenario, open, ready } from './helpers';
import { png } from './images';
test.use({hasTouch:true});

const manifest=JSON.parse(readFileSync('assets/manifest.json','utf8'));
interface PortraitObservation {
  resource: string;
  width: number;
  height: number;
  colorKey: number;
  display: [source: number, destination: number, red: number, green: number, blue: number][];
}
const originalN1 = JSON.parse(readFileSync('tests/fixtures/original-n1-bitmaps-gdi.json','utf8')).portraits as
  Record<string, {left: PortraitObservation; right: PortraitObservation}>;
function resource(id:string):Buffer {const sha=manifest.resources[id].sha256;return readFileSync(manifest.objects.find((o:{sha256:string})=>o.sha256===sha).path);}
function consoleErrors(page:Page):string[]{
  const errors:string[]=[];page.on('console',message=>{if(message.type()==='error')errors.push(message.text());});return errors;
}
async function tick(page:Page,ms:number):Promise<void>{
  await ready(page);await page.evaluate(ms=>window.__virtualLifeBevy!.input!({frameMs:ms}),ms);
  await page.evaluate(()=>new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve))));await ready(page);
}
async function finishTransition(page:Page):Promise<void>{
  for(let i=0;i<180;i++){
    if((await diagnostic(page)).controls.some(c=>c.id==='event-continue'))return;
    await tick(page,16);
  }
  throw new Error('Original event transition did not finish');
}
async function originalPortrait(page:Page, original:PortraitObservation, x:number):Promise<void>{
  const bytes = resource(original.resource), actual = png(await page.locator('#game-canvas').screenshot());
  const offset = bytes.readUInt32LE(10), stride = Math.ceil(original.width/4)*4;
  const entries = new Map(original.display.map(([source, index, r, g, b]) => [source, {index, r, g, b}]));
  let checked = 0, mismatches = 0;
  for (let y=0; y<original.height; y++) for (let col=0; col<original.width; col++) {
    const source = bytes[offset+(original.height-1-y)*stride+col]!;
    const color = entries.get(source)!;
    if (color.index === original.colorKey) continue;
    const to = ((y+304)*640+x+col)*4;
    checked++;
    if (actual.rgba[to] !== color.r || actual.rgba[to+1] !== color.g || actual.rgba[to+2] !== color.b) mismatches++;
  }
  expect(checked).toBeGreaterThan(100);
  expect(mismatches, original.resource).toBe(0);
}

test('restored N1 portraits use player expressions and dialogue clicks cover the entire original screen',async({page},info)=>{
  const logs=consoleErrors(page);
  await page.setViewportSize({width:640,height:480});const errors=await open(page);await freeze(page);
  await importScenario(page,'n1-dynamic');
  const before=(await diagnostic(page)).snapshot.lastSeq;
  // This point is outside the 166,304,308,112 dialogue rectangle.
  await page.mouse.click(20,20);await ready(page);
  await expect.poll(async()=>(await diagnostic(page)).snapshot.lastSeq).not.toBe(before);
  await finishTransition(page);
  expect(((await diagnostic(page)).snapshot.pending as {dialogueId:number}).dialogueId).toBe(13069);
  await originalPortrait(page,originalN1.dynamicExpression!.left,70);
  await page.screenshot({path:info.outputPath('restored-player-expression.png')});
  await importScenario(page,'n1-expression');
  await originalPortrait(page,originalN1.dialogueExpression!.right,482);
  await page.screenshot({path:info.outputPath('restored-dialogue-expression.png')});
  expect(errors).toEqual([]);
  expect(logs).toEqual([]);
});

test('restored N1 park portraits match the constructed GDI bitmap colors', async ({page}) => {
  await page.setViewportSize({width:640,height:480});
  const errors = await open(page);
  await freeze(page);
  await importScenario(page,'activity-event-n1-choice');
  await originalPortrait(page,originalN1.park!.left,70);
  await originalPortrait(page,originalN1.park!.right,482);
  expect(errors).toEqual([]);
});

for(const id of ['birthday-before','life-notice-10','life-notice-3'])test(`restored ${id} waits for its visible sequence while mid-presentation saving stays unavailable`,async({page},info)=>{
  const logs=consoleErrors(page);
  const errors=await open(page);await freeze(page);
  await importScenario(page,id);await control(page,'继续对话');await ready(page);
  const seq=(await diagnostic(page)).snapshot.lastSeq;
  // The original event zoom now precedes the birthday/life notice. Advance
  // only visible time; do not skip the queue or issue another domain command.
  for(let frame=0;frame<180;frame++){
    if((await diagnostic(page)).controls.some(c=>c.label==='继续人生'))break;
    await tick(page,16);
  }
  expect((await diagnostic(page)).controls.some(c=>c.label==='继续人生')).toBe(true);
  expect((await diagnostic(page)).snapshot.lastSeq).toBe(seq);
  if(id.startsWith('life-notice-')) {
    const corner=await page.locator('#game-canvas').evaluate((canvas: HTMLCanvasElement) =>
      Array.from(window.__gpuFrames.read(canvas).getImageData(195,120,1,1).data));
    expect(corner).not.toEqual([255,0,127,255]);
  }
  await page.screenshot({path:info.outputPath(`restored-${id}.png`)});
  await noMidSave(page);await ready(page);
  expect((await diagnostic(page)).controls.some(c=>c.label==='继续人生')).toBe(true);
  expect((await diagnostic(page)).snapshot.lastSeq).toBe(seq);
  await control(page,'继续人生');await ready(page);
  expect((await diagnostic(page)).snapshot.lastSeq).toBe(seq);
  expect(errors).toEqual([]);
  expect(logs).toEqual([]);
});

// Each original payroll animation advances one visible frame per tick. Give
// each independent save/restore scenario its own budget on CI.
for(const id of ['payday-promotion','payday-demotion','payday-mastery'])test(`restored ${id} completes its visible sequence while mid-presentation saving stays unavailable`,async({page},info)=>{
  const logs=consoleErrors(page);
  test.setTimeout(300_000);
  const errors=await open(page);await freeze(page);
  await importScenario(page,id);await control(page,'继续对话');await ready(page);
  const seq=(await diagnostic(page)).snapshot.lastSeq;
  expect((await diagnostic(page)).controls.some(c=>c.label==='掷骰子')).toBe(false);
  await tick(page,16);
  for(let i=0;i<10;i++)await tick(page,25);
  await page.screenshot({path:info.outputPath(`restored-${id}.png`)});
  await noMidSave(page);await ready(page);
  expect((await diagnostic(page)).snapshot.lastSeq).toBe(seq);
  for(let i=0;i<500;i++){
    if((await diagnostic(page)).controls.some(c=>c.label==='掷骰子'))break;
    await tick(page,1000);
  }
  expect((await diagnostic(page)).controls.some(c=>c.label==='掷骰子')).toBe(true);
  expect((await diagnostic(page)).snapshot.lastSeq).toBe(seq);
  expect(errors).toEqual([]);
  expect(logs).toEqual([]);
});

test('restored startup and new-life movies decode and skip through original Escape input',async({page},info)=>{
  const logs=consoleErrors(page);
  const requests:string[]=[];page.on('request',request=>requests.push(request.url()));
  test.setTimeout(180_000);const errors:string[]=[];page.on('pageerror',error=>errors.push(error.message));
  await page.setViewportSize({width:640,height:480});await page.goto('./');
  await expect.poll(async()=>(await diagnostic(page)).controls.some(c=>c.label==='跳过开场影片'),{timeout:90_000}).toBe(true);
  await ready(page,true);await freeze(page);
  await page.screenshot({path:info.outputPath('restored-startup-movie.png')});
  await page.keyboard.press('Escape');await ready(page);
  await control(page,'开始新游戏');await control(page,'确定');await ready(page);await freeze(page);
  expect((await diagnostic(page)).controls.some(c=>c.label==='跳过开场影片')).toBe(true);
  const seq=(await diagnostic(page)).snapshot.lastSeq;
  // Each cue shows its first frame before consuming elapsed time. Prime that
  // frame explicitly because the startup test freezes the presentation clock.
  await tick(page,16);await tick(page,6000);await tick(page,250);await tick(page,501);await tick(page,1);
  const caption=png(await page.locator('#game-canvas').screenshot());let captionPixels=0;
  for(let y=430;y<455;y++)for(let x=90;x<550;x++){
    const at=(y*640+x)*4;if(caption.rgba[at]||caption.rgba[at+1]||caption.rgba[at+2])captionPixels++;
  }
  expect(captionPixels,'Original prologue caption must render in its fixed band').toBeGreaterThan(20);
  await page.screenshot({path:info.outputPath('restored-prologue.png')});
  await noMidSave(page);await ready(page);
  expect((await diagnostic(page)).controls.some(c=>c.label==='跳过开场影片')).toBe(true);
  expect((await diagnostic(page)).snapshot.lastSeq).toBe(seq);
  for(let i=0;i<160;i++){
    if((await diagnostic(page)).controls.some(c=>c.label==='掷骰子'))break;
    if(!await continueNewGameGuide(page))await tick(page,100000);
  }
  expect((await diagnostic(page)).controls.some(c=>c.label==='掷骰子')).toBe(true);
  expect((await diagnostic(page)).snapshot.lastSeq).toBe(seq);
  const outroHash=manifest.resources['derived/proepi/aopen03.webm'].sha256;
  const outroPath=manifest.objects.find((object:{sha256:string})=>object.sha256===outroHash).path;
  expect(requests.some(url=>url.endsWith(outroPath)),'Prologue must never load a defeat outro').toBe(false);
  await page.reload();await ready(page);await freeze(page);await control(page,'开始新游戏');await control(page,'确定');await ready(page);
  await page.setViewportSize({width:844,height:390});
  const canvas=await page.locator('#game-canvas').boundingBox();
  await page.touchscreen.tap(canvas!.x+20,canvas!.y+20);await ready(page);
  for(let i=0;i<100&&!((await diagnostic(page)).controls.some(c=>c.label==='掷骰子'));i++){
    if(!await continueNewGameGuide(page))await tick(page,100);
  }
  expect((await diagnostic(page)).controls.some(c=>c.label==='掷骰子')).toBe(true);
  await page.screenshot({path:info.outputPath('restored-map-mobile-landscape.png')});
  expect(errors).toEqual([]);
  expect(logs).toEqual([]);
});

test.beforeEach(async ({page}) => { await page.addInitScript({path:"tests/browser/gpu-probe.js"}); });
