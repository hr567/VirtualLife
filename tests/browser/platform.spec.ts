import { test, expect, type Page } from '@playwright/test';
import { readFileSync } from '../support/resources';
import { runInNewContext } from 'node:vm';
import { createHash } from 'node:crypto';
import { openSaves, loadSelected, control, create, diagnostic, freeze, importScenario, open, ready, scenario, saveSelected, waitForSaveReturn } from './helpers';
import { png } from './images';

interface SaveRecord { slot: string; format: string; version: number; savedAt: string; contentId: string; payload: string; checksum: string }
declare global { interface Window { __qaAudioMeters?: AnalyserNode[] } }

async function records(page: Page): Promise<Record<string, SaveRecord | undefined>> {
  return page.evaluate(() => new Promise((resolve, reject) => {
    const opening = indexedDB.open('virtual-life-bevy', 3);
    opening.onerror = () => reject(opening.error);
    opening.onsuccess = () => {
      const db = opening.result, transaction = db.transaction('saves'), request = transaction.objectStore('saves').getAll();
      request.onerror = () => reject(request.error);
      request.onsuccess = () => resolve(Object.fromEntries(request.result.map(record => [record.slot, record])));
      transaction.oncomplete = () => db.close();
    };
  }));
}
async function saves(page:Page):Promise<void>{await openSaves(page,'save');}
async function workerControls(page: Page): Promise<void> {
  await expect.poll(() => page.evaluate(() => !!navigator.serviceWorker.controller), { timeout: 60_000 }).toBe(true);
}
async function installedShell(page:Page):Promise<void>{
  await workerControls(page);
  // A controller alone does not prove this build's precache is complete.
  // Assert completed activation and every file from this build's precache
  // before disconnecting; do not fill the cache from the test itself.
  await page.evaluate(()=>navigator.serviceWorker.ready.then(()=>{}));
  await expect.poll(()=>page.evaluate(async()=>{
    const registration=await navigator.serviceWorker.getRegistration(document.baseURI);
    return {active:registration?.active?.state,controlled:navigator.serviceWorker.controller?.scriptURL===registration?.active?.scriptURL};
  }),{timeout:60_000}).toEqual({active:'activated',controlled:true});
  const files=await page.evaluate(async()=>{const response=await fetch(new URL('shell-files.json',document.baseURI),{cache:'no-store'});if(!response.ok)throw new Error('Offline test requires the actual build shell manifest');return response.json()as Promise<string[]>;});
  expect(files).toContain('index.html');
  expect(files.some(file=>file.endsWith('.wasm'))).toBe(true);
  await expect.poll(()=>page.evaluate(async files=>{
    const names=(await caches.keys()).filter(name=>name.startsWith('virtual-life-shell-'));
    const missing:Record<string,string[]>={};
    for(const name of names){
      const cache=await caches.open(name);
      const absent=[];
      for(const file of files){
        const entry=file==='index.html';
        const response=await cache.match(new URL(entry?'./':file,document.baseURI).href,{ignoreVary:true});
        if(!response || !response.ok || (entry && response.redirected)) absent.push(file);
      }
      if(absent.length===0)return [];
      missing[name]=absent;
    }
    return missing;
  },files),{timeout:60_000}).toEqual([]);
}
function checkedSave(record:SaveRecord):Buffer {
  expect(record).toMatchObject({format:'virtual-life-native-save',version:1});
  expect(record.contentId).toMatch(/^[0-9a-f]{64}$/);expect(Number.isFinite(Date.parse(record.savedAt))).toBe(true);
  expect(record.checksum).toBe(createHash('sha256').update(record.payload).digest('hex'));
  const bytes=Buffer.from(record.payload,'hex');expect(bytes.length).toBe(7980);return bytes;
}
function persistedPlayer(snapshot:Record<string,unknown>):unknown {
  const player=snapshot.player as {name:string;sex:string};
  return {mapId:snapshot.mapId,tileId:snapshot.tileId,stats:snapshot.stats,life:snapshot.life,player:{name:player.name,sex:player.sex}};
}

test('independent slots preserve the valid record when another is corrupt and old imports are rejected', async ({ page }, info) => {
  const errors=await open(page);await freeze(page);
  await importScenario(page,'map-seed-1');
  await importScenario(page,'map-seed-4',2);
  await expect.poll(async()=>!!(await records(page))['native-1']).toBe(true);const before=await records(page);checkedSave(before['native-0']!);checkedSave(before['native-1']!);
  await page.evaluate(()=>new Promise<void>((resolve,reject)=>{const opening=indexedDB.open('virtual-life-bevy',3);opening.onerror=()=>reject(opening.error);opening.onsuccess=()=>{const db=opening.result,tx=db.transaction('saves','readwrite'),store=tx.objectStore('saves'),read=store.get('native-0');read.onsuccess=()=>store.put({...read.result,checksum:'0'.repeat(64)});tx.oncomplete=()=>{db.close();resolve();};tx.onerror=()=>reject(tx.error);};}));
  await openSaves(page,'load');await control(page,'选择槽位 1');
  expect((await diagnostic(page)).controls.find(c=>c.id==='load-selected')?.enabled).toBe(false);
  await control(page,'选择槽位 2');await loadSelected(page);await ready(page);
  expect((await diagnostic(page)).snapshot.player).toMatchObject({name:'回归4'});
  expect((await records(page))['native-1']).toEqual(before['native-1']);
  await saves(page);const picking=page.waitForEvent('filechooser');await control(page,'导入 .n2');
  await(await picking).setFiles({name:'old-client.json',mimeType:'application/json',buffer:Buffer.from(JSON.stringify({...before['native-1'],format:'virtual-life-save'}))});
  await expect.poll(async()=>(await diagnostic(page)).notice).toContain('不支持的存档格式');
  expect((await diagnostic(page)).snapshot.player).toMatchObject({name:'回归4'});
  await page.screenshot({path:info.outputPath('independent-slots-corrupt-import.png')});expect(errors).toEqual([]);
});

test('cached menu and map reload offline without changing the saved player', async ({ page, context }, info) => {
  const failures:{url:string;failure:string|null}[]=[];
  page.on('requestfailed',request=>failures.push({url:request.url(),failure:request.failure()?.errorText??null}));
  const errors = await open(page, { cacheOpening: true }); await freeze(page); await importScenario(page, 'map-seed-1');
  await expect.poll(async () => !!(await records(page))['native-0']).toBe(true);
  // Give the displayed map one original frame online so its decoration
  // resources are actually visited, then save that complete presentation.
  // Importing at frameMs=0 alone does not initialize these map animations.
  await page.evaluate(()=>window.__virtualLifeBevy!.input!({frameMs:16}));
  await page.evaluate(()=>new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve))));
  await ready(page);await saves(page);await saveSelected(page);
  await expect.poll(async()=>(await diagnostic(page)).notice).toContain('进度已保存');
  await waitForSaveReturn(page); await control(page, '返回'); await ready(page);
  // Saving and loading use distinct original confirmation bitmaps. Visit the
  // complete native load path online before claiming that path is cached;
  // importing a legacy scenario bypasses the native read confirmation.
  await page.reload(); await ready(page); await freeze(page);
  await control(page, '继续游戏'); await loadSelected(page); await ready(page);
  const before=(await diagnostic(page)).snapshot;
  await installedShell(page);
  await context.setOffline(true);
  await page.reload();await ready(page);
  expect((await diagnostic(page)).screen).toBe('Menu');
  // Reload starts a real clock in a fresh WASM instance. Freeze before loading
  // the cached snapshot, rather than advancing it into new resource requests.
  await freeze(page);
  try{await control(page, '继续游戏'); await loadSelected(page);await ready(page);}finally{await info.attach('offline-network-failures',{body:JSON.stringify(failures,null,2),contentType:'application/json'});}
  expect(persistedPlayer((await diagnostic(page)).snapshot)).toEqual(persistedPlayer(before));
  expect((await diagnostic(page)).snapshot.player).toMatchObject({ name: '回归1' });
  expect((await diagnostic(page)).snapshot.mapId).toBe('park');
  await page.screenshot({ path: info.outputPath('offline-cached-map.png') });
  expect(errors).toEqual([]);
});

test('an uncached scene fails visibly offline and its retry loads the same scene after reconnecting', async ({ page, context }, info) => {
  const errors = await open(page); await freeze(page); await workerControls(page);
  const manifest = JSON.parse(readFileSync('assets/manifest.json', 'utf8'));
  const sha = manifest.resources['install/gas/bg01.bmp'].sha256;
  const object = manifest.objects.find((entry: { sha256: string }) => entry.sha256 === sha);
  const cached = await page.evaluate(async path => {
    const cache = await caches.open('virtual-life-disc-v1');
    return !!await cache.match(new URL(path, document.baseURI).href, { ignoreVary: true });
  }, object.path);
  expect(cached, 'The offline case must request a resource that was never cached').toBe(false);
  await saves(page);
  // The save screen's original fonts must be cached while online; only the
  // imported game scene is meant to exercise an offline cache miss.
  await context.setOffline(true);
  const picking = page.waitForEvent('filechooser'); await control(page, '导入 .n2');
  await (await picking).setFiles(scenario('gas'));
  await expect.poll(async () => (await diagnostic(page)).screen).toBe('Game');
  await expect.poll(async () => (await diagnostic(page)).error).toBeTruthy();
  const failed = await diagnostic(page);
  expect(failed.snapshot.pending).toMatchObject({ kind: 'minigame', game: 'gas' });
  expect(failed.controls).toContainEqual(expect.objectContaining({ label: '重试 / 返回', enabled: true }));
  const image = png(await page.locator('#game-canvas').screenshot({ path: info.outputPath('offline-uncached-scene-error.png') }));
  const scale = Math.min(image.width / 640, image.height / 480);
  const pixel = (x: number, y: number): number[] => {
    const px = Math.floor((image.width - 640 * scale) / 2 + x * scale);
    const py = Math.floor((image.height - 480 * scale) / 2 + y * scale);
    return [...image.rgba.slice((py * image.width + px) * 4, (py * image.width + px) * 4 + 3)];
  };
  expect(Math.max(...pixel(100, 150)), 'Error panel must actually be drawn').toBeLessThan(30);
  let labelPixels = 0;
  for (let y = 290; y < 314; y++) for (let x = 232; x < 412; x++) if (pixel(x, y).every(channel => channel > 200)) labelPixels++;
  expect(labelPixels, 'Retry label must actually be rendered').toBeGreaterThan(20);
  await context.setOffline(false);
  await page.keyboard.press('Enter'); await ready(page);
  expect((await diagnostic(page)).snapshot.pending).toMatchObject({ kind: 'minigame', game: 'gas' });
  expect((await diagnostic(page)).controls).toContainEqual(expect.objectContaining({ label: '开始狗熊捕鱼', enabled: true }));
  await page.screenshot({ path: info.outputPath('reconnected-scene-retry.png') });
  expect(errors).toEqual([]);
});

test('startup resource failures stay readable before any game fonts load', async ({ page }, info) => {
  await page.setViewportSize({ width: 480, height: 240 });
  await page.route('**/assets/catalog/rules.json', route => route.abort('failed'));
  await page.goto('./');
  const status = page.locator('#boot-status');
  await expect(status).toHaveAttribute('role', 'alert');
  await expect(status.getByRole('button', { name: '重新加载', exact: true })).toBeVisible();
  await expect(status.getByRole('button', { name: '导出本版本存档', exact: true })).toBeVisible();
  await expect(status.getByRole('button', { name: '重新加载', exact: true })).toBeFocused();
  await page.keyboard.press('Tab');
  await expect(status.getByRole('combobox', { name: '导出存档槽位' })).toBeFocused();
  await page.keyboard.press('Tab');
  await expect(status.getByRole('button', { name: '导出本版本存档', exact: true })).toBeInViewport();
  await page.screenshot({ path: info.outputPath('startup-resource-error-readable.png') });
});

test('an older tab can block a save upgrade without freezing startup or preventing a later retry', async ({ page, context, baseURL }) => {
  const olderTab = await context.newPage();
  const olderUrl = new URL('qa-older-tab', baseURL).href;
  await olderTab.route(olderUrl, route => route.fulfill({ contentType: 'text/html', body: '<title>Older tab</title>' }));
  await olderTab.goto(olderUrl);
  const olderDatabase = await olderTab.evaluateHandle(() => new Promise<IDBDatabase>((resolve, reject) => {
    const opening = indexedDB.open('virtual-life-bevy', 2);
    opening.onupgradeneeded = () => {
      opening.result.createObjectStore('saves', { keyPath: 'slot' });
      opening.result.createObjectStore('settings').put(75, 'volume');
    };
    opening.onsuccess = () => resolve(opening.result);
    opening.onerror = () => reject(opening.error);
  }));
  try {
    const errors: string[] = [];
    page.on('pageerror', error => errors.push(error.message));
    await page.bringToFront();
    await page.goto('./');
    await expect.poll(async () => (await diagnostic(page)).screen, { timeout: 15_000 }).toBe('Menu');
    await ready(page);
    await control(page, '继续游戏');
    await expect.poll(async () => (await diagnostic(page)).notice).toContain('关闭其他打开游戏的页面');

    await olderDatabase.evaluate(db => db.close());
    await control(page, '返回');
    await control(page, '继续游戏');
    await expect.poll(async () => (await diagnostic(page)).controls.some(control => control.label === '导入 .n2' && control.enabled)).toBe(true);
    expect((await diagnostic(page)).notice).toBe('');
    const storedVolume = await page.evaluate(() => new Promise<number>((resolve, reject) => {
      const opening = indexedDB.open('virtual-life-bevy', 3);
      opening.onerror = () => reject(opening.error);
      opening.onsuccess = () => {
        const db = opening.result, transaction = db.transaction('settings');
        const volume = transaction.objectStore('settings').get('volume');
        volume.onsuccess = () => resolve(volume.result);
        volume.onerror = () => reject(volume.error);
        transaction.oncomplete = () => db.close();
      };
    }));
    expect(storedVolume).toBe(75);
    expect(errors).toEqual([]);
  } finally { await olderTab.close(); }
});

test('a runtime failure preserves an exportable save and a manual reload restores the game', async ({ page }, info) => {
  await open(page);
  await create(page); await freeze(page);
  await saves(page); await saveSelected(page);
  await expect.poll(async () => (await diagnostic(page)).notice).toContain('进度已保存');
  await waitForSaveReturn(page); await control(page, '返回');
  const before = (await records(page))['native-0']!;
  const beforePayload=checkedSave(before);
  const beforeSnapshot=(await diagnostic(page)).snapshot;
  await page.evaluate(() => {
    const error = new Error('Controlled runtime failure');
    window.dispatchEvent(new ErrorEvent('error', { error, message: error.message }));
  });
  await expect(page.locator('#boot-status')).toHaveAttribute('role', 'alert');
  await expect(page.locator('#boot-status')).toContainText('Controlled runtime failure');
  expect((await records(page))['native-0']).toEqual(before);
  const saved = (await records(page))['native-0']!;
  const savedPayload=checkedSave(saved);
  expect(savedPayload).toEqual(beforePayload);
  const reload = page.getByRole('button', { name: '重新加载', exact: true });
  const exportButton = page.getByRole('button', { name: '导出本版本存档', exact: true });
  await expect(reload).toBeFocused();
  await page.keyboard.press('Tab');
  await expect(page.getByRole('combobox', { name: '导出存档槽位' })).toBeFocused();
  await page.keyboard.press('Tab');
  await expect(exportButton).toBeFocused();
  const downloading = page.waitForEvent('download');
  await page.keyboard.press('Enter');
  const download = await downloading;
  const stream = await download.createReadStream(); expect(stream).not.toBeNull();
  const chunks = []; for await (const chunk of stream!) chunks.push(chunk);
  expect(Buffer.concat(chunks)).toEqual(Buffer.from(saved.payload,'hex'));
  await page.screenshot({ path: info.outputPath('runtime-failure-save-export.png') });
  await page.keyboard.press('Shift+Tab');
  await page.keyboard.press('Shift+Tab');
  await expect(reload).toBeFocused();
  await Promise.all([page.waitForEvent('domcontentloaded'), page.keyboard.press('Enter')]);
  await expect.poll(async () => (await diagnostic(page)).screen, { timeout: 90_000 }).toBe('Menu');
  await ready(page);
  await freeze(page);
  await expect(page.locator('#game-canvas')).toHaveAttribute('data-renderer', 'webgpu');
  await control(page, '继续游戏'); await loadSelected(page); await ready(page);
  expect(persistedPlayer((await diagnostic(page)).snapshot)).toEqual(persistedPlayer(beforeSnapshot));
});

async function audioEnergy(page: Page): Promise<number> {
  return page.evaluate(() => Math.max(0, ...(window.__qaAudioMeters ?? []).map(meter => {
    const samples = new Float32Array(meter.fftSize); meter.getFloatTimeDomainData(samples);
    return Math.sqrt(samples.reduce((sum, value) => sum + value * value, 0) / samples.length);
  })));
}
test('a real gesture resumes Bevy audio and opening information and save panels keeps the map audio signal continuous', async ({ page }, info) => {
  await page.addInitScript(() => {
    window.__qaAudioMeters = [];
    const observed = new WeakSet<AudioNode>();
    const connect = AudioNode.prototype.connect;
    AudioNode.prototype.connect = new Proxy(connect, {
      apply(target, node: AudioNode, arguments_: unknown[]) {
        const result = Reflect.apply(target, node, arguments_);
        if (arguments_[0] === node.context.destination && !observed.has(node)) {
          observed.add(node);
          const meter = node.context.createAnalyser(); meter.fftSize = 2048;
          Reflect.apply(target, node, [meter]); window.__qaAudioMeters!.push(meter);
        }
        return result;
      },
    });
  });
  const errors = await open(page);
  await expect.poll(() => page.evaluate(() => (Reflect.get(globalThis, Symbol.for('virtual-life-bevy.audio-contexts')) as Set<AudioContext> | undefined)?.size ?? 0)).toBeGreaterThan(0);
  await page.evaluate(async () => {
    const contexts = Reflect.get(globalThis, Symbol.for('virtual-life-bevy.audio-contexts')) as Set<AudioContext>;
    await Promise.all([...contexts].map(context => context.suspend()));
  });
  await create(page, { manualClock: false });
  await expect.poll(() => page.evaluate(() => [...Reflect.get(globalThis, Symbol.for('virtual-life-bevy.audio-contexts')) as Set<AudioContext>].every(context => context.state === 'running'))).toBe(true);
  await expect.poll(() => audioEnergy(page), { timeout: 15_000 }).toBeGreaterThan(0.00001);
  await saves(page);
  await expect.poll(() => audioEnergy(page), { timeout: 15_000 }).toBeGreaterThan(0.00001);
  await page.screenshot({ path: info.outputPath('bevy-audio-playing-in-saves.png') });
  await control(page, '返回');await control(page,'返回'); await ready(page);
  await expect.poll(async () => (await diagnostic(page)).screen).toBe('Game');
  await expect.poll(() => audioEnergy(page), { timeout: 15_000 }).toBeGreaterThan(0.00001);
  expect(errors).toEqual([]);
});

test('service-worker install and activate preserve default waiting semantics (mechanism, not update E2E)', async () => {
  const listeners = new Map<string, (event: unknown) => void>();
  const names = new Set(['virtual-life-shell-old', 'virtual-life-disc-v1']);
  const cachedFiles: string[] = []; let skipWaiting = 0, claimed = 0;
  const cache = { addAll: async (files: string[]) => cachedFiles.push(...files) };
  const self = {
    location: { href: 'https://example.test/VirtualLife/sw.js' },
    addEventListener: (type: string, callback: (event: unknown) => void) => listeners.set(type, callback),
    skipWaiting: () => { skipWaiting++; }, clients: { claim: async () => { claimed++; } },
  };
  runInNewContext(readFileSync('frontend/public/sw.js', 'utf8').replace('__BUILD_ID__', 'new'), {
    self, URL, caches: {
      open: async (name: string) => { names.add(name); return cache; },
      keys: async () => [...names], delete: async (name: string) => names.delete(name),
    },
    fetch: async () => ({ ok: true, json: async () => ['index.html', 'assets/catalog/rules.json', 'manual/images/missing.jpg', 'assets/styles/manifest.json'] }),
  });
  let completion: Promise<unknown> = Promise.resolve();
  const event = { waitUntil: (work: Promise<unknown>) => { completion = work; } };
  listeners.get('install')!(event); await completion;
  expect(skipWaiting).toBe(0); expect(claimed).toBe(0);
  expect(names).toEqual(new Set(['virtual-life-shell-old', 'virtual-life-disc-v1', 'virtual-life-shell-new']));
  expect(cachedFiles).toEqual(['https://example.test/VirtualLife/', 'https://example.test/VirtualLife/assets/catalog/rules.json']);
  // Only the browser's later activation event may clean the old application
  // shell. This isolated check does not claim an old game tab was closed E2E.
  listeners.get('activate')!(event); await completion;
  expect(claimed).toBe(1); expect(skipWaiting).toBe(0);
  expect(names).toEqual(new Set(['virtual-life-disc-v1', 'virtual-life-shell-new']));
});
