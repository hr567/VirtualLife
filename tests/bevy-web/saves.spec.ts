import { test, expect, type Page } from '@playwright/test';
import { readFileSync } from 'node:fs';
import { createHash } from 'node:crypto';
import { control, diagnostic, freeze, importScenario, inspectState, open, ready, scenario, openSaves, loadSelected, noMidSave } from './helpers';
import { bmp, differingPixels, png, type Pixels } from './images';

interface Record { slot:string; payload:string; checksum:string; savedAt:string; [key:string]:unknown }
async function records(page:Page):Promise<{[slot:string]:Record}> {
  return page.evaluate(()=>new Promise((resolve,reject)=>{
    const opening=indexedDB.open('virtual-life-bevy',3);
    opening.onerror=()=>reject(opening.error);
    opening.onsuccess=()=>{const db=opening.result,tx=db.transaction('saves'),reading=tx.objectStore('saves').getAll();
      reading.onsuccess=()=>resolve(Object.fromEntries(reading.result.map(record=>[record.slot,record])));
      reading.onerror=()=>reject(reading.error);tx.oncomplete=()=>db.close();};
  }));
}
async function upload(page:Page,slot:number,buffer:Buffer,name='save0.n2'):Promise<void> {
  await control(page,'选择槽位 '+(slot+1));
  const picking=page.waitForEvent('filechooser');await control(page,'导入 .n2');
  await(await picking).setFiles({name,mimeType:name.endsWith('.n2')?'application/octet-stream':'application/json',buffer});
}
async function confirmImport(page:Page):Promise<void> {
  await expect.poll(async()=>{const s=await diagnostic(page);return s.notice.includes('存档已导入')||s.controls.some(c=>c.id==='native-confirm-yes'&&c.enabled);}).toBe(true);
  if((await diagnostic(page)).controls.some(c=>c.id==='native-confirm-yes'&&c.enabled))await control(page,'确定');
  await expect.poll(async()=>(await diagnostic(page)).notice).toContain('存档已导入');
}
async function seedOldDatabase(page:Page,entries:Record[],version=2):Promise<void> {
  await page.goto('assets/catalog/maps.json');
  await page.evaluate(({entries,version})=>new Promise<void>((resolve,reject)=>{
    const opening=indexedDB.open('virtual-life-bevy',version);
    opening.onupgradeneeded=()=>{opening.result.createObjectStore('saves',{keyPath:'slot'});opening.result.createObjectStore('settings');};
    opening.onerror=()=>reject(opening.error);
    opening.onsuccess=()=>{const db=opening.result,tx=db.transaction('saves','readwrite');
      for(const record of entries)tx.objectStore('saves').put(record);
      tx.oncomplete=()=>{db.close();resolve();};tx.onerror=()=>reject(tx.error);};
  }),{entries,version});
}

test('eight original slots round-trip exact .n2 bytes without changing the current game',async({page},info)=>{
  const errors=await open(page);await freeze(page);await importScenario(page,'map-seed-1');
  await expect.poll(async()=>!!(await records(page))['native-0']).toBe(true);
  const bytes=Buffer.from((await records(page))['native-0']!.payload,'hex');
  expect(bytes.length).toBe(7980);
  const before=(await diagnostic(page)).snapshot;
  await openSaves(page,'load');
  await expect.poll(async()=>(await diagnostic(page)).controls.filter(c=>/^save-slot-\d+$/.test(c.id)).length).toBe(8);
  for(let slot=0;slot<8;slot++){
    await upload(page,slot,bytes,`save${slot}.n2`);await confirmImport(page);
    expect(Buffer.from((await records(page))['native-'+slot]!.payload,'hex')).toEqual(bytes);
    expect((await diagnostic(page)).snapshot).toEqual(before);
    const downloading=page.waitForEvent('download');await control(page,'导出 .n2');const download=await downloading;
    expect(download.suggestedFilename()).toBe(`save${slot}.n2`);
    const stream=await download.createReadStream();const chunks:Buffer[]=[];for await(const chunk of stream!)chunks.push(chunk);
    expect(Buffer.concat(chunks)).toEqual(bytes);
  }
  await page.screenshot({path:info.outputPath('original-eight-slots-desktop.png')});
  await page.setViewportSize({width:390,height:844});await page.screenshot({path:info.outputPath('original-eight-slots-portrait.png')});
  await page.keyboard.press('ArrowUp');await page.keyboard.press('ArrowDown');
  await loadSelected(page);expect((await diagnostic(page)).snapshot.player).toMatchObject({name:'回归1'});
  await page.reload();await ready(page);await freeze(page);await control(page,'继续游戏');
  await control(page,'选择槽位 8');await loadSelected(page);
  expect((await diagnostic(page)).snapshot.player).toMatchObject({name:'回归1'});expect(errors).toEqual([]);
});

for(const controlled of [false,true])test(`${controlled?'controlled':'normal'} dice never write an automatic save`,async({page},info)=>{
  await open(page);await freeze(page);await importScenario(page,controlled?'controlled-dice':'map-seed-1');
  const expected='canvas2d';
  await expect(page.locator('#game-canvas')).toHaveAttribute('data-renderer',expected);
  const actual=await page.locator('#game-canvas').getAttribute('data-renderer');
  expect(actual).toBe('canvas2d');
  await info.attach('verified-renderer',{body:JSON.stringify({expected,actual}),contentType:'application/json'});
  await expect.poll(async()=>!!(await records(page))['native-0']).toBe(true);
  const before=await records(page),seq=(await diagnostic(page)).snapshot.lastSeq;
  await control(page,controlled?'选择 3 点':'掷骰子');
  await expect.poll(async()=>(await diagnostic(page)).snapshot.lastSeq).not.toBe(seq);
  expect(await records(page)).toEqual(before);expect((await records(page))['slot-0']).toBeUndefined();
  await noMidSave(page);
});

test('overwrite and read cancellation preserve both saved bytes and live progress; damaged imports are rejected',async({page},info)=>{
  await open(page);await freeze(page);await importScenario(page,'map-seed-1');
  await expect.poll(async()=>!!(await records(page))['native-0']).toBe(true);
  const before=(await records(page))['native-0']!,snapshot=(await diagnostic(page)).snapshot;
  await openSaves(page);
  await upload(page,0,Buffer.from(before.payload,'hex'));await control(page,'取消');
  expect((await records(page))['native-0']).toEqual(before);
  await control(page,'保存');
  await page.screenshot({path:info.outputPath('original-save-confirmation.png')});
  await control(page,'取消');expect((await records(page))['native-0']).toEqual(before);
  await upload(page,0,Buffer.alloc(7979));await expect.poll(async()=>(await diagnostic(page)).notice).toContain('7980');
  await upload(page,0,Buffer.alloc(7980,255));await expect.poll(async()=>(await diagnostic(page)).notice.length).toBeGreaterThan(0);
  expect((await diagnostic(page)).snapshot).toEqual(snapshot);expect((await records(page))['native-0']).toEqual(before);
  const old=JSON.parse(readFileSync(scenario('map-seed-1'),'utf8'));
  await upload(page,0,Buffer.from(JSON.stringify({...old,payload:'{}'})),'broken.vlsave.json');
  await expect.poll(async()=>(await diagnostic(page)).notice).toContain('校验失败');
  const malformed=JSON.stringify({...JSON.parse(old.payload),presentation:{profile:'invalid'}});
  await upload(page,0,Buffer.from(JSON.stringify({...old,payload:malformed,checksum:createHash('sha256').update(malformed).digest('hex')})),'bad-presentation.json');
  await expect.poll(async()=>(await diagnostic(page)).notice).toContain('场景状态');
  expect((await records(page))['native-0']).toEqual(before);
});

test('storage failure cannot block rolling or replace an existing manual slot',async({page})=>{
  const errors=await open(page);await freeze(page);await importScenario(page,'map-seed-1');
  await expect.poll(async()=>!!(await records(page))['native-0']).toBe(true);
  const before=await records(page),seq=(await diagnostic(page)).snapshot.lastSeq;
  await page.evaluate(()=>{IDBObjectStore.prototype.put=function(){throw new DOMException('full','QuotaExceededError');};});
  await control(page,'掷骰子');
  await expect.poll(async()=>(await diagnostic(page)).snapshot.lastSeq).toBe(Number(seq)+1);
  expect(await records(page)).toEqual(before);expect((await diagnostic(page)).notice).not.toContain('自动存档失败');expect(errors).toEqual([]);
});

for (const overwrite of [false, true]) {
  test(`system save ${overwrite ? 'overwrite' : 'empty slot'} holds the refreshed front for one second`, async ({ page }, info) => {
    await page.setViewportSize({ width: 640, height: 480 });
    const errors = await open(page);
    await freeze(page);
    await importScenario(page, 'map-seed-1');
    const before = (await inspectState(page)).state;
    await expect.poll(async () => Boolean((await records(page))['native-0'])).toBe(true);
    await openSaves(page);
    const slot = overwrite ? 'native-0' : 'native-1';
    const target = overwrite ? 1 : 2;
    if (!overwrite) await control(page, '选择槽位 2');
    const oldRecord = (await records(page))[slot];
    expect(Boolean(oldRecord)).toBe(overwrite);

    const canvas = page.locator('#game-canvas');
    const front = async (path?: string) => png(await canvas.screenshot({ path }));
    const advance = async (frameMs: number) => {
      await page.evaluate(frameMs => window.__virtualLifeBevy!.input!({ frameMs }), frameMs);
      await ready(page);
    };
    const row = (image: Pixels) => image.rgba.subarray((74 + (target - 1) * 36) * 640 * 4, (95 + (target - 1) * 36) * 640 * 4);
    await page.mouse.move(639, 479);
    await ready(page);
    const previousList = await front();
    await control(page, '保存');

    // Hold the real post-commit IndexedDB list response while the clock advances.
    const refresh = await page.evaluateHandle(() => {
      const proto = IDBObjectStore.prototype;
      const get = proto.get;
      let finish!: () => void;
      const released = new Promise<void>(resolve => { finish = resolve; });
      let waiting = false;
      proto.get = function (key) {
        const reading = get.call(this, key);
        if (!waiting && this.name === 'saves' && this.transaction.mode === 'readonly' && key === 'native-1') {
          waiting = true;
          Object.defineProperty(reading, 'onsuccess', {
            set(handler: IDBRequest['onsuccess']) {
              reading.addEventListener('success', event => {
                void released.then(() => handler?.call(reading, event));
              }, { once: true });
            },
          });
        }
        return reading;
      };
      return {
        waiting: () => waiting,
        release() { proto.get = get; finish(); },
      };
    });
    try {
      if (overwrite) {
        await page.mouse.move(559, 395);
        await ready(page);
        await page.keyboard.down('y');
        await expect.poll(() => refresh.evaluate(gate => gate.waiting())).toBe(true);
        await page.keyboard.up('y');
      } else {
        await control(page, '确定');
      }
      await expect.poll(() => refresh.evaluate(gate => gate.waiting())).toBe(true);
      const confirmed = await front(info.outputPath('confirmed-while-refreshing.png'));
      const committed = (await records(page))[slot]!;
      expect(Buffer.from(committed.payload, 'hex')).toHaveLength(7980);
      if (oldRecord) expect(committed.savedAt).not.toBe(oldRecord.savedAt);

      await advance(1500);
      expect(await diagnostic(page)).toMatchObject({ screen: 'Saves', notice: '' });
      expect((await diagnostic(page)).controls.some(control => control.enabled)).toBe(false);
      expect(differingPixels(await front(), confirmed)).toBe(0);
      await refresh.evaluate(gate => gate.release());
      await expect.poll(async () => (await diagnostic(page)).notice).toBe('进度已保存。');
      const refreshed = await front(info.outputPath('submitted-save-list.png'));
      expect(differingPixels(refreshed, confirmed)).toBeGreaterThan(0);
      if (!overwrite) expect(Buffer.from(row(refreshed)).equals(Buffer.from(row(previousList)))).toBe(false);

      // The top border of the native Back animation is constant across its
      // frames. BACKA.FLC uses red, and BACKB.FLC uses white.
      const backColor = overwrite ? [255, 255, 255, 255] : [240, 20, 0, 255];
      for (let x = 541; x < 561; x++) {
        const at = (371 * 640 + x) * 4;
        expect([...refreshed.rgba.subarray(at, at + 4)]).toEqual(backColor);
      }

      const manifest = JSON.parse(readFileSync('assets/manifest.json', 'utf8'));
      const sha256 = manifest.resources['install/bmp/pm06e04.bmp'].sha256;
      const backgroundAsset = readFileSync(manifest.objects.find((entry: { sha256: string }) => entry.sha256 === sha256).path);
      expect(createHash('sha256').update(backgroundAsset).digest('hex')).toBe(sha256);
      const background = bmp(backgroundAsset);
      // Browser import and export controls occupy the strip starting at y=451.
      for (let y = 438; y < 451; y++) {
        const start = (y * 640 + 104) * 4;
        const end = start + 170 * 4;
        expect(Buffer.from(refreshed.rgba.subarray(start, end)).equals(Buffer.from(background.rgba.subarray(start, end)))).toBe(true);
      }

      const back = (await diagnostic(page)).controls.find(control => control.id === 'save-back')!;
      expect(back.enabled).toBe(false);
      await page.mouse.click(back.bounds.x + 4, back.bounds.y + 4);
      await page.keyboard.press('ArrowDown');
      await advance(999);
      expect((await diagnostic(page)).screen).toBe('Saves');
      expect(differingPixels(await front(), refreshed)).toBe(0);
      const returned = await page.evaluateHandle(() => {
        const proto = CanvasRenderingContext2D.prototype;
        const submit = proto.putImageData;
        let first: number[] | undefined;
        proto.putImageData = function (pixels: ImageData, ...args: number[]) {
          if (pixels.width === 640 && pixels.height === 480) {
            first ??= Array.from(pixels.data.subarray(0, 640 * 4));
          }
          return Reflect.apply(submit, this, [pixels, ...args]);
        };
        return { first: () => first, restore: () => { proto.putImageData = submit; } };
      });
      try {
        await advance(1);
        const backgroundId = manifest.resources['install/bmp/pm06e01.bmp'].sha256;
        const menuAsset = readFileSync(manifest.objects.find((entry: { sha256: string }) => entry.sha256 === backgroundId).path);
        expect(createHash('sha256').update(menuAsset).digest('hex')).toBe(backgroundId);
        const menu = bmp(menuAsset);
        const firstRow = await returned.evaluate(capture => capture.first());
        expect(firstRow).toHaveLength(640 * 4);
        expect(differingPixels({ width: 640, height: 1, rgba: Uint8Array.from(firstRow!) },
          { width: 640, height: 1, rgba: menu.rgba.subarray(0, 640 * 4) })).toBe(0);
      } finally {
        await returned.evaluate(capture => capture.restore());
        await returned.dispose();
      }
      expect(await diagnostic(page)).toMatchObject({ screen: 'Options', notice: '' });
      await front(info.outputPath('returned-system-menu.png'));
      expect((await inspectState(page)).state).toEqual(before);
      expect((await records(page))[slot]).toEqual(committed);
      await control(page, '返回');
      expect((await diagnostic(page)).screen).toBe('Game');
      expect(errors).toEqual([]);
    } finally {
      await refresh.evaluate(gate => gate.release());
      await refresh.dispose();
    }
  });
}

test('stale cross-tab writes are rejected after original overwrite confirmation',async({page})=>{
  await open(page);await freeze(page);await importScenario(page,'map-seed-1');
  await expect.poll(async()=>!!(await records(page))['native-0']).toBe(true);
  await openSaves(page);
  const before=(await records(page))['native-0']!;
  await page.evaluate(()=>new Promise<void>((resolve,reject)=>{
    const opening=indexedDB.open('virtual-life-bevy',3);opening.onerror=()=>reject(opening.error);
    opening.onsuccess=()=>{const db=opening.result,tx=db.transaction('saves','readwrite'),store=tx.objectStore('saves'),reading=store.get('native-0');
      reading.onsuccess=()=>store.put({...reading.result,savedAt:'2040-01-01T00:00:00Z'});
      tx.oncomplete=()=>{db.close();resolve();};tx.onerror=()=>reject(tx.error);};
  }));
  await control(page,'保存');await control(page,'确定');
  await expect.poll(async()=>(await diagnostic(page)).notice).toContain('其他页面修改');
  expect((await records(page))['native-0']).toEqual({...before,savedAt:'2040-01-01T00:00:00Z'});
});

test('legacy manual and automatic sources remain unchanged after one-time native conversion',async({page})=>{
  const fixture=JSON.parse(readFileSync(scenario('map-seed-1'),'utf8'));
  const entries=[{...fixture,slot:'slot-1'},{...fixture,slot:'slot-0'}];
  await seedOldDatabase(page,entries);
  await open(page);await freeze(page);await control(page,'继续游戏');
  await control(page,'恢复旧手动档');await expect.poll(async()=>(await diagnostic(page)).screen).toBe('Game');await ready(page);
  await expect.poll(async()=>!!(await records(page))['native-0']).toBe(true);
  const saved=await records(page);expect(saved['slot-1']).toEqual(entries[0]);expect(saved['slot-0']).toEqual(entries[1]);
  await openSaves(page,'load');await control(page,'选择槽位 2');await control(page,'恢复旧自动档');
  await expect.poll(async()=>(await diagnostic(page)).screen).toBe('Game');await ready(page);
  await expect.poll(async()=>!!(await records(page))['native-1']).toBe(true);
  expect((await records(page))['slot-0']).toEqual(entries[1]);
});

test('legacy mid-activity recovery preserves its pending activity and cannot convert prematurely',async({page})=>{
  const fixture=JSON.parse(readFileSync(scenario('battle'),'utf8')),expected=JSON.parse(fixture.payload).state;
  await seedOldDatabase(page,[{...fixture,slot:'slot-1'}]);
  await open(page);await freeze(page);await control(page,'继续游戏');await control(page,'恢复旧手动档');
  await expect.poll(async()=>(await diagnostic(page)).screen).toBe('Game');await ready(page);
  expect((await diagnostic(page)).snapshot.pending).toEqual(expected.pending);
  await noMidSave(page);expect((await records(page))['native-0']).toBeUndefined();
  expect((await records(page))['slot-1']!.payload).toBe(fixture.payload);
});

test('version-one upgrade retains its original current and previous records',async({page})=>{
  const fixture=JSON.parse(readFileSync(scenario('map-seed-1'),'utf8'));
  await seedOldDatabase(page,[{...fixture,slot:'current'},{...fixture,slot:'previous'}],1);
  await open(page);await control(page,'继续游戏');
  const saved=await records(page);
  for(const slot of ['current','previous','slot-1','slot-2'])expect(saved[slot]!.payload).toBe(fixture.payload);
  expect(saved['native-0']).toBeUndefined();
});

test('native load plays its original light column before enabling map input and saving',async({page},info)=>{
  const errors=await open(page);await freeze(page);await importScenario(page,'map-seed-1');
  await expect.poll(async()=>!!(await records(page))['native-0']).toBe(true);
  const original=(await records(page))['native-0']!;
  await openSaves(page,'load');await loadSelected(page,false);
  const loaded=(await inspectState(page)).state;
  const cue=async()=>(await inspectState(page)).presentation.runtime.sequence?.cues[0];
  expect(await cue()).toMatchObject({kind:'light-enter',frame:0});
  expect((await diagnostic(page)).controls.some(c=>c.enabled&&c.label==='掷骰子')).toBe(false);
  await page.screenshot({path:info.outputPath('native-load-ingress-first.png')});
  await page.keyboard.press('Space');await page.keyboard.press('Escape');await ready(page);
  expect((await inspectState(page)).state).toEqual(loaded);
  expect(await cue()).toMatchObject({kind:'light-enter',frame:0});
  const frames=new Set<number>();
  for(let step=0;step<40;step++){
    const current=await cue();expect(current?.kind).toBe('light-enter');frames.add(current.frame);
    if(current.frame===33)break;
    await page.evaluate(()=>window.__virtualLifeBevy!.input!({frameMs:16}));await ready(page);
  }
  expect([...frames]).toEqual(Array.from({length:34},(_,i)=>i));
  await page.evaluate(()=>window.__virtualLifeBevy!.input!({frameMs:99}));await ready(page);
  expect(await cue()).toMatchObject({kind:'light-enter',frame:33});
  await page.screenshot({path:info.outputPath('native-load-ingress-last.png')});
  await page.evaluate(()=>window.__virtualLifeBevy!.input!({frameMs:1}));await ready(page);
  expect(await cue()).toBeUndefined();
  expect((await diagnostic(page)).controls.some(c=>c.enabled&&c.label==='掷骰子')).toBe(true);
  expect((await inspectState(page)).state).toEqual(loaded);
  expect((await records(page))['native-0']).toEqual(original);
  await openSaves(page,'save');
  expect((await diagnostic(page)).controls.some(c=>c.enabled&&c.label==='保存')).toBe(true);
  expect(errors).toEqual([]);
});

test.describe('native read front buffer', () => {
  test.use({ serviceWorkers: 'block', viewport: { width: 640, height: 480 } });

  test('a successful native read does not paint its status over the system menu', async ({ page }) => {
    const errors = await open(page);
    await freeze(page);
    const fixture = JSON.parse(readFileSync('tests/fixtures/original-save.json', 'utf8')).cases
      .find((record: { name: string }) => record.name === 'stage-6');
    await openSaves(page, 'load');
    await upload(page, 0, Buffer.from(fixture.bytesHex, 'hex'), 'social.n2');
    await confirmImport(page);

    const readAndOpenSystemMenu = async () => {
      await expect.poll(async () => (await diagnostic(page)).controls
        .some(control => control.id === 'load-selected' && control.enabled)).toBe(true);
      await loadSelected(page);
      expect(await diagnostic(page)).toMatchObject({
        screen: 'Game', notice: '已读取进度。', snapshot: { mapId: 'social', turn: 57 },
      });
      const before = (await inspectState(page)).state;

      await control(page, '系统操作');
      await expect.poll(async () => (await diagnostic(page)).screen).toBe('Options');
      const noticePixels = await page.evaluate(() => {
        const canvas = document.querySelector<HTMLCanvasElement>('#game-canvas')!;
        const { data } = canvas.getContext('2d')!.getImageData(104, 438, 96, 20);
        let pixels = 0;
        for (let i = 0; i < data.length; i += 4) {
          if (data[i] === 255 && data[i + 1] === 230 && data[i + 2] === 180) pixels++;
        }
        return pixels;
      });
      expect(noticePixels).toBe(0);
      await control(page, '返回');
      await expect.poll(async () => (await diagnostic(page)).screen).toBe('Game');
      expect((await inspectState(page)).state).toEqual(before);
    };

    await readAndOpenSystemMenu();
    await openSaves(page, 'load');
    await readAndOpenSystemMenu();
    expect(errors).toEqual([]);
  });

  for (const route of ['main', 'system'] as const) {
    test(`native read from ${route} flips black and the complete map before the entry light`, async ({ page }, info) => {
      const errors = await open(page);
      await freeze(page);
      if (route === 'system') {
        await importScenario(page, 'map-seed-1');
        await openSaves(page, 'load');
      } else {
        await control(page, '继续游戏');
      }
      const slot = route === 'system' ? 1 : 0;
      const fixture = JSON.parse(readFileSync('tests/fixtures/original-save.json', 'utf8')).cases
        .find((record: { name: string }) => record.name === 'stage-6');
      const record = Buffer.from(fixture.bytesHex, 'hex');
      await upload(page, slot, record, 'social.n2');
      await confirmImport(page);
      await expect.poll(async () => (await diagnostic(page)).controls
        .some(control => control.enabled && control.id === 'load-selected')).toBe(true);
      await page.locator('#game-canvas').focus();
      await page.keyboard.down('Enter');
      await expect.poll(async () => (await diagnostic(page)).controls
        .some(control => control.enabled && control.id === 'native-confirm-yes')).toBe(true);
      await page.keyboard.up('Enter');

      const manifest = JSON.parse(readFileSync('assets/manifest.json', 'utf8'));
      const asset = (id: string) => manifest.objects.find((entry: { sha256: string }) =>
        entry.sha256 === manifest.resources[id].sha256);
      const holdAsset = async (id: string) => {
        let unblock!: () => void;
        const wait = new Promise<void>(resolve => { unblock = resolve; });
        let requests = 0;
        const pattern = '**/' + asset(id).path;
        await page.route(pattern, async route => {
          requests++;
          await wait;
          await route.continue();
        });
        return { requested: () => requests, release: unblock, pattern };
      };
      const terrainId = 'cd/data/map/social/social.m20';
      const terrain = await holdAsset(terrainId);
      const light = await holdAsset('install/ani/light01.flc');
      await page.mouse.move(278, 312);
      await ready(page);
      await page.mouse.down();
      await ready(page);
      const trace = await page.evaluateHandle(() => {
        const prototype = CanvasRenderingContext2D.prototype;
        const submit = prototype.putImageData;
        const pressed = document.querySelector<HTMLCanvasElement>('#game-canvas')!
          .getContext('2d')!.getImageData(212, 152, 208, 182).data;
        const frames: { lit: number; confirmation: boolean; terrain: number[] }[] = [];
        prototype.putImageData = function (image: ImageData, ...args: number[]) {
          if (image.width === 640 && image.height === 480) {
            const pixels = new Uint32Array(image.data.buffer, image.data.byteOffset, 640 * 480);
            let lit = 0;
            for (const pixel of pixels) if (pixel & 0xffffff) lit++;
            const confirmation = pressed.every((value, index) => {
              const y = Math.floor(index / (208 * 4)), x = index % (208 * 4);
              return image.data[((152 + y) * 640 + 212) * 4 + x] === value;
            });
            const start = (260 * 640 + 145) * 4;
            frames.push({ lit, confirmation, terrain: Array.from(image.data.subarray(start, start + 40)) });
          }
          Reflect.apply(submit, this, [image, ...args]);
        };
        return { frames, stop: () => { prototype.putImageData = submit; } };
      });
      const submissions = () => trace.evaluate(capture => capture.frames);
      const blackCount = route === 'system' ? 2 : 1;
      const firstMap = 2 + blackCount;
      const canvas = page.locator('#game-canvas');
      const advance = (frameMs: number) => page.evaluate(
        frameMs => window.__virtualLifeBevy!.input!({ frameMs }), frameMs);
      try {
        await page.mouse.up();
        await expect.poll(terrain.requested).toBe(1);
        await expect.poll(submissions).toHaveLength(firstMap);
        const start = await submissions();
        expect(start[0]).toMatchObject({ confirmation: true });
        expect(start[1]!.lit).toBeGreaterThan(10000);
        expect(start[1]!.confirmation).toBe(false);
        expect(start.slice(2).map(frame => frame.lit)).toEqual(Array(blackCount).fill(0));
        expect(light.requested()).toBe(0);
        expect(await diagnostic(page)).toMatchObject({ screen: 'Game', loading: true });

        const before = (await inspectState(page)).presentation;
        await advance(37);
        await expect.poll(async () => (await inspectState(page)).presentation.profile._fpsTime)
          .toBe((before.profile._fpsTime ?? 0) + 37);
        expect((await inspectState(page)).presentation.runtime.frame_number).toBe(0);
        expect(await submissions()).toEqual(start);
        await canvas.screenshot({ path: info.outputPath('native-read-black.png') });

        terrain.release();
        await expect.poll(light.requested).toBe(1);
        await expect.poll(submissions).toHaveLength(firstMap + 1);
        const mapFront = (await submissions())[firstMap]!;
        expect(mapFront.lit).toBeGreaterThan(100000);
        // The disk camera (-125,721) places SOCIAL.M20 at (125,239).
        const tile = readFileSync(asset(terrainId).path);
        const palette = readFileSync(asset('cd/data/map/social/social.m00').path);
        const row = tile.readUInt32LE(10) + (479 - 21) * 640;
        const paletteStart = 14 + palette.readUInt32LE(14);
        const expected = [...tile.subarray(row + 20, row + 30)].flatMap(index => {
          const p = paletteStart + index * 4;
          return [palette[p + 2], palette[p + 1], palette[p], 255];
        });
        expect(mapFront.terrain).toEqual(expected);
        expect(await diagnostic(page)).toMatchObject({ screen: 'Game', loading: true,
          snapshot: { mapId: 'social', tileId: 97, turn: 57 } });
        const bare = await canvas.screenshot({ path: info.outputPath('native-read-first-map.png') });

        light.release();
        await ready(page);
        expect(await submissions()).toHaveLength(firstMap + 1);
        expect(differingPixels(png(await canvas.screenshot()), png(bare))).toBe(0);
        const cue = async () => (await inspectState(page)).presentation.runtime.sequence?.cues[0];
        expect(await cue()).toMatchObject({ kind: 'light-enter', frame: 0 });
        for (let step = 0; step < 6 && (await cue()).frame === 0; step++) {
          await advance(1);
          await ready(page);
        }
        expect(await cue()).toMatchObject({ kind: 'light-enter', frame: 1 });
        expect(await submissions()).toHaveLength(firstMap + 2);
        const firstLight = await canvas.screenshot({ path: info.outputPath('native-read-first-light.png') });
        expect(differingPixels(png(firstLight), png(bare))).toBeGreaterThan(0);
        expect(Buffer.from((await records(page))['native-' + slot]!.payload, 'hex')).toEqual(record);
        expect(errors).toEqual([]);
        await info.attach('native-read-submissions', { body: JSON.stringify(await submissions()), contentType: 'application/json' });
      } finally {
        terrain.release();
        light.release();
        await page.unroute(terrain.pattern);
        await page.unroute(light.pattern);
        await trace.evaluate(capture => capture.stop());
        await trace.dispose();
      }
    });
  }
});

for (const cameraX of [960, 972]) {
  test(`native load uses saved Park camera ${cameraX} in the entry light frames`, async ({ page }, info) => {
    await page.setViewportSize({ width: 640, height: 480 });
    const errors = await open(page);
    await freeze(page);
    const fixture = JSON.parse(readFileSync('tests/fixtures/original-save.json', 'utf8')).cases
      .find((entry: { name: string }) => entry.name === 'stage-0');
    const record = Buffer.from(fixture.bytesHex, 'hex');
    record.writeInt32LE(cameraX, 0x104);
    record.writeInt32LE(582, 0x108);
    await control(page, '继续游戏');
    await upload(page, 0, record, 'park.n2');
    await confirmImport(page);
    await expect.poll(async () => (await diagnostic(page)).controls
      .some(control => control.enabled && control.id === 'load-selected')).toBe(true);
    await loadSelected(page, false);
    expect((await inspectState(page)).presentation.camera).toEqual([cameraX, 582]);
    expect((await diagnostic(page)).snapshot).toMatchObject({ mapId: 'park', tileId: 20, turn: 57 });

    const manifest = JSON.parse(readFileSync('assets/manifest.json', 'utf8'));
    const resource = (id: string) => {
      const sha = manifest.resources[id].sha256;
      const bytes = readFileSync(manifest.objects.find((entry: { sha256: string }) => entry.sha256 === sha).path);
      expect(createHash('sha256').update(bytes).digest('hex')).toBe(sha);
      return bytes;
    };
    const palette = resource('cd/data/map/park/park.m00');
    const tile = resource('cd/data/map/park/park.m11');
    const paletteStart = 14 + palette.readUInt32LE(14);
    const sourceRow = tile.readUInt32LE(10) + (479 - 122) * 640;
    const expected = Array.from({ length: 10 }, (_, offset) => {
      // The original 0045B4C0 clips the top-left tile at (cameraX-640, 102).
      // These ten positions use the unchanged terrain colour entries.
      const index = tile[sourceRow + cameraX - 640 + 40 + offset]!;
      expect(index).toBeGreaterThanOrEqual(2);
      expect(index).toBeLessThanOrEqual(161);
      const color = paletteStart + index * 4;
      return [palette[color + 2], palette[color + 1], palette[color], 255];
    });
    const verifyPixels = async (label: string) => {
      const image = png(await page.locator('#game-canvas').screenshot({ path: info.outputPath(label) }));
      const pos = (20 * 640 + 40) * 4;
      expect([...image.rgba.subarray(pos, pos + 10 * 4)]).toEqual(expected.flat());
    };
    const cue = async () => (await inspectState(page)).presentation.runtime.sequence?.cues[0];
    expect(await cue()).toMatchObject({ kind: 'light-enter', frame: 0 });
    await verifyPixels('original-camera-bare-map.png');
    for (let step = 0; step < 6 && (await cue()).frame === 0; step++) {
      await page.evaluate(() => window.__virtualLifeBevy!.input!({ frameMs: 1 }));
      await ready(page);
    }
    expect(await cue()).toMatchObject({ kind: 'light-enter', frame: 1 });
    await verifyPixels('original-camera-first-light.png');
    expect(errors).toEqual([]);
  });
}
