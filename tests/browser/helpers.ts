import { expect, type Page } from '@playwright/test';
import { readFileSync, existsSync } from 'node:fs';
import path from 'node:path';

interface Bounds { x: number; y: number; width: number; height: number }
export interface Control { id: string; label: string; bounds: Bounds; display?: Bounds; enabled: boolean }
export interface Diagnostic { viewport?: [number, number]; screen: string; loading: boolean; error: string | null; notice: string; controls: Control[]; snapshot: Record<string, unknown> }
declare global { interface Window { __gpuFrames: {submit(image:ImageData,...args:number[]):void;read(canvas:Element):CanvasRenderingContext2D;drain():Promise<void>}; __virtualLifeBevy?: { readonly diagnostics: Diagnostic; inspect?: () => Promise<{readonly domain:string;readonly presentationJson:string;readonly presentation:unknown}>; input?: (value: { controlId?: string; frameMs?: number }) => void } } }

const manualClockPages = new WeakSet<Page>();
const clockNavigationListeners = new WeakSet<Page>();
function markManualClock(page: Page): void {
  if (!clockNavigationListeners.has(page)) {
    clockNavigationListeners.add(page);
    page.on('framenavigated', frame => {
      if (frame === page.mainFrame()) manualClockPages.delete(page);
    });
  }
  manualClockPages.add(page);
}

export async function diagnostic(page: Page): Promise<Diagnostic> {
  return page.evaluate(() => window.__virtualLifeBevy?.diagnostics ?? { screen: 'Boot', loading: true, error: null, notice: '', controls: [], snapshot: {} });
}
async function dismissOpening(page: Page): Promise<void> {
  await page.keyboard.down('Escape');
  try {
    await expect.poll(async () => (await diagnostic(page)).controls
      .some(control => control.label === '开始新游戏')).toBe(true);
  } finally {
    await page.keyboard.up('Escape');
  }
}
export async function ready(page: Page, keepOpening = false): Promise<void> {
  let dismissed = false;
  await expect.poll(async () => {
    const state=await diagnostic(page);
    if (!keepOpening && !dismissed && state.screen==='Menu' && state.controls.length>0 && !state.controls.some(control=>control.label==='开始新游戏')) {
      dismissed=true;await dismissOpening(page);return true;
    }
    return state.loading;
  }, { timeout: 90_000 }).toBe(false);
  expect((await diagnostic(page)).error).toBeNull();
  await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
  await page.evaluate(() => window.__gpuFrames?.drain());
}
export async function screenPoint(page: Page, target: Control) {
  const canvas = await page.locator('#game-canvas').boundingBox();
  expect(canvas).not.toBeNull();
  const [width, height] = (await diagnostic(page)).viewport ?? [640, 480];
  const box = target.display ?? target.bounds;
  return {
    x: canvas!.x + (box.x + box.width / 2) * canvas!.width / width,
    y: canvas!.y + (box.y + box.height / 2) * canvas!.height / height,
  };
}

export async function control(page: Page, label: string, waitForReady = true): Promise<void> {
  await ready(page);
  await expect.poll(async () => (await diagnostic(page)).controls.some(control => control.label === label && control.enabled), { message: 'Enabled Bevy control: '+label }).toBe(true);
  const selected = (await diagnostic(page)).controls.find(control => control.label === label && control.enabled);
  expect(selected, `Missing enabled Bevy control: ${label}`).toBeDefined();
  if (selected!.id.startsWith('save-slot-') && manualClockPages.has(page)) {
    // This helper requests one click. Original 004597a0 treats adjacent
    // releases under 500ms as a double click even across slots. Let its clock
    // expire while on the Saves page, where no domain turn can advance.
    await page.evaluate(() => window.__virtualLifeBevy!.input!({ frameMs: 600 }));
    await ready(page);
  }
  const point = await screenPoint(page, selected!);
  await page.mouse.move(point.x, point.y);
  await ready(page);
  await page.mouse.down();
  // Bevy samples pointer edges in PreUpdate. Keep the real press through a
  // rendered frame before releasing, including on slow browser frames.
  await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
  await page.evaluate(() => window.__gpuFrames?.drain());
  await page.mouse.up();
  await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
  await page.evaluate(() => window.__gpuFrames?.drain());
  if (waitForReady) await ready(page);
}
export async function open(page: Page, { cacheOpening = false, style = '2d' }:
  { cacheOpening?: boolean; style?: '2d' | '2dhd' | '3d' } = {}): Promise<string[]> {
  const errors: string[] = []; page.on('pageerror', error => errors.push(error.message));
  // Rust's panic hook reports the cause before WASM traps with "unreachable".
  page.on('console', message => {
    if (message.type() === 'error' && message.text().startsWith('panicked at ')) console.error(message.text());
  });
  await page.goto(style === '2d' ? './' : './' + style);
  await expect.poll(async () => (await diagnostic(page))?.screen, { timeout: 90_000 }).toBe('Menu');
  // Skipping immediately can cancel an in-flight opening asset before it reaches
  // CacheStorage. Offline restart checks must visit it once while still online.
  if (cacheOpening) await ready(page, true);
  if ((await diagnostic(page)).controls.some(control=>control.id==='native-presentation-continue')) {
    await dismissOpening(page);
  }
  await ready(page);
  expect(await page.title()).toBe('虚拟人生');
  await expect(page.locator('#game-canvas')).toHaveAttribute('data-renderer', 'webgpu');
  await expect(page.locator('#boot-status')).toBeHidden();
  await expect(page.locator('vite-error-overlay')).toHaveCount(0);
  return errors;
}
export async function freeze(page: Page): Promise<void> {
  await page.evaluate(() => window.__virtualLifeBevy!.input!({ frameMs: 0 }));
  markManualClock(page);
  await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
  await page.evaluate(() => window.__gpuFrames?.drain());
}
export async function advancePresentationFrame(page: Page, frameMs: number): Promise<void> {
  const frame = async () => (await inspectState(page)).presentation.runtime.frame_number as number;
  const previous = await frame();
  let current = previous;
  for (let attempt = 0; attempt < 4 && current === previous; attempt++) {
    await page.evaluate(frameMs => window.__virtualLifeBevy!.input!({ frameMs }), frameMs);
    await ready(page);
    current = await frame();
    if (current === previous) current = await frame();
  }
  expect(current).toBe(previous + 1);
}
export async function setMapFps(page: Page, enabled: boolean): Promise<void> {
  await page.keyboard.down('f');
  try {
    await expect.poll(async () => Boolean((await inspectState(page)).presentation.profile._showFps)).toBe(enabled);
  } finally {
    await page.keyboard.up('f');
  }
  await ready(page);
}
export async function continueNewGameGuide(page: Page): Promise<boolean> {
  const state = await diagnostic(page);
  if (state.loading || !state.controls.some(control => control.id === 'new-game-guide-continue' && control.enabled)) return false;
  await control(page, '继续开局说明');
  return true;
}
export async function create(page: Page, { manualClock = true }: { manualClock?: boolean } = {}): Promise<void> {
  await control(page, '开始新游戏'); await ready(page);
  await control(page, '姓名');
  await page.getByRole('textbox', { name: '角色姓名' }).fill('原版回归');
  await page.getByRole('textbox', { name: '角色姓名' }).press('Enter');
  await control(page, '确定');
  await expect.poll(async () => (await diagnostic(page)).screen).toBe('Game'); await ready(page);
  if ((await diagnostic(page)).controls.some(control=>control.label==='跳过开场影片')) {
    await page.keyboard.press('Escape'); await ready(page);
  }
  if (!manualClock) {
    await expect.poll(async () => {
      await continueNewGameGuide(page);
      return (await diagnostic(page)).controls.some(c => c.label === '掷骰子' && c.enabled);
    },
      { message: 'The new-game entrance finishes on the real Bevy clock' }).toBe(true);
    return;
  }
  for(let frame=0;frame<100;frame++){
    if((await diagnostic(page)).controls.some(c=>c.label==='掷骰子'&&c.enabled))break;
    if(await continueNewGameGuide(page))continue;
    markManualClock(page);
    await page.evaluate(()=>window.__virtualLifeBevy!.input!({frameMs:100}));await ready(page);
  }
  expect((await diagnostic(page)).controls.some(c=>c.label==='掷骰子'&&c.enabled)).toBe(true);
}
export function scenario(name: string): string {
  const directory = 'output/bevy-scenarios';
  const index = path.join(directory, 'manifest.json');
  if (!existsSync(index)) throw new Error('Run pnpm test:fixtures first');
  // Local builds may retain older captures. Only use files exported in this run.
  const { scenarios } = JSON.parse(readFileSync(index, 'utf8')) as { scenarios: { file: string }[] };
  const match = scenarios.find(({file}) => file === `${name}.json` || file === `browser-${name}.json` || file === `${name}.vlsave.json`);
  if (!match || path.basename(match.file) !== match.file) throw new Error(`Missing fresh Bevy test scenario: ${name}`);
  return path.resolve(directory, match.file);
}
export async function inspectState(page:Page):Promise<{state:Record<string,any>;presentation:any;presentationJson:string}> {
  return page.evaluate(async()=>{
    const result=await window.__virtualLifeBevy!.inspect!();
    return {...JSON.parse(result.domain),presentation:result.presentation,presentationJson:result.presentationJson};
  });
}
export async function openSaves(page:Page,mode:'save'|'load'='save'):Promise<void> {
  const screen=(await diagnostic(page)).screen;
  if(screen==='Saves')return;
  if(screen==='Menu') await control(page,'继续游戏');
  else {
    if(screen==='Game')await control(page,'系统操作');
    await control(page,mode==='save'?'保存游戏':'读取游戏');
  }
  await expect.poll(async()=>(await diagnostic(page)).screen).toBe('Saves');await ready(page);
}
export async function loadSelected(page:Page,settleIngress=true):Promise<void> {
  const state=await diagnostic(page);
  const button=state.controls.find(c=>c.enabled&&(c.id==='load-selected'||c.id==='save-selected'));
  expect(button).toBeDefined();
  const keyboard = button!.bounds.width === 0;
  if (keyboard) await page.keyboard.down('Enter');
  else await control(page, button!.label);
  try {
    // A key released in the same poll replaces its own press record.
    await expect.poll(async () => (await diagnostic(page)).controls.some(c => c.id === 'native-confirm-yes' && c.enabled)).toBe(true);
  } finally {
    if (keyboard) await page.keyboard.up('Enter');
  }
  await control(page,'确定');
  await expect.poll(async()=>(await diagnostic(page)).screen).toBe('Game');await ready(page);
  if(settleIngress){
    const ingress=async()=>(await inspectState(page)).presentation.runtime.sequence?.cues[0]?.kind==='light-enter';
    if(manualClockPages.has(page))for(let frame=0;frame<40&&await ingress();frame++){
      await page.evaluate(()=>window.__virtualLifeBevy!.input!({frameMs:100}));await ready(page);
    }
    await expect.poll(ingress,{message:'Original native-load light column has finished'}).toBe(false);
  }
}
export async function saveSelected(page:Page):Promise<void> {
  await control(page,'保存');
  await expect.poll(async()=>(await diagnostic(page)).controls.some(c=>c.id==='native-confirm-yes'&&c.enabled)).toBe(true);
  await control(page,'确定');
  await expect.poll(async()=>(await diagnostic(page)).notice).toContain('进度已保存');
}
export async function waitForSaveReturn(page: Page): Promise<void> {
  if (manualClockPages.has(page) && (await diagnostic(page)).screen === 'Saves') {
    await page.evaluate(() => window.__virtualLifeBevy!.input!({ frameMs: 1000 }));
  }
  await expect.poll(async () => (await diagnostic(page)).screen).toBe('Options');
  await ready(page);
}
export async function noMidSave(page:Page):Promise<{state:Record<string,any>;presentation:any;presentationJson:string}> {
  const before=await inspectState(page);
  for(const key of ['F6','F10'])await page.keyboard.press(key);
  await page.evaluate(()=>new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve))));
  expect((await diagnostic(page)).screen).toBe('Game');
  const after=await inspectState(page);
  expect(after.state).toEqual(before.state);
  return after;
}
export async function selectScenarioFile(page: Page, name: string, slot=1): Promise<void> {
  const screen=(await diagnostic(page)).screen;
  if(screen!=='Menu'&&screen!=='Saves') { await page.reload();await ready(page);await freeze(page); }
  if((await diagnostic(page)).screen!=='Saves')await control(page,'继续游戏');
  await expect.poll(async () => (await diagnostic(page)).screen).toBe('Saves');
  await control(page,'选择槽位 '+Math.max(1,slot));
  const picking = page.waitForEvent('filechooser');
  await control(page, '导入 .n2');
  await (await picking).setFiles(scenario(name));
}
export async function importScenario(page: Page, name: string, slot=1): Promise<void> {
  await selectScenarioFile(page, name, slot);
  // Legacy activities resume unchanged, then convert at the first legal save point.
  await expect.poll(async()=>(await diagnostic(page)).screen,{timeout:30_000}).toBe('Game');
  await ready(page);
}
