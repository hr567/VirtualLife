import { expect, test } from '@playwright/test';
import { screenPoint, control, diagnostic, freeze, importScenario, inspectState, open, openSaves, ready } from './helpers';

test('storage failure warns before play, stops loading and can retry without reload', async ({page}) => {
  await page.addInitScript(() => {
    const original = indexedDB.open.bind(indexedDB);
    let failures = 0;
    indexedDB.open = (name, version) => {
      if (name === 'virtual-life-bevy' && failures++ < 2) throw new DOMException('存储不可用');
      return original(name, version);
    };
  });
  const errors: string[] = [];
  page.on('pageerror', error => errors.push(error.message));
  await page.goto('./', {waitUntil:'commit'});
  const toast = page.locator('#notification');
  await expect(toast).toContainText('本地存档暂不可用');
  await expect(toast).toBeVisible();
  await ready(page);
  await control(page, '继续游戏');
  await control(page, '重新读取');
  await expect.poll(async () => (await diagnostic(page)).controls.some(c => c.id === 'save-import' && c.enabled)).toBe(true);
  await expect(toast).toBeHidden();
  expect(errors).toEqual([]);
});

test('read confirmation never switches to a newer version of the selected slot', async ({page}) => {
  const errors = await open(page);
  await freeze(page);
  await importScenario(page, 'map-seed-1');
  await openSaves(page, 'load');
  await control(page, '读取');
  await expect.poll(async () => (await diagnostic(page)).controls.some(c => c.id === 'native-confirm-yes')).toBe(true);
  await page.evaluate(() => new Promise<void>((resolve, reject) => {
    const open = indexedDB.open('virtual-life-bevy', 3);
    open.onerror = () => reject(open.error);
    open.onsuccess = () => {
      const db = open.result, tx = db.transaction('saves','readwrite');
      const store = tx.objectStore('saves'), read = store.get('native-0');
      read.onsuccess = () => store.put({...read.result, savedAt: '2040-01-01T00:00:00Z'});
      tx.oncomplete = () => { db.close(); resolve(); };
      tx.onabort = () => reject(tx.error);
    };
  }));
  await control(page, '确定');
  await expect.poll(async () => (await diagnostic(page)).notice).toContain('其他页面修改');
  expect((await diagnostic(page)).screen).toBe('Saves');
  await control(page, '读取');
  await control(page, '确定');
  await expect.poll(async () => (await diagnostic(page)).screen).toBe('Game');
  expect(errors).toEqual([]);
});

test('direct native download works even when IndexedDB cannot open a transaction', async ({page}) => {
  const errors = await open(page);
  await freeze(page);
  await importScenario(page, 'map-seed-1');
  await page.evaluate(() => {
    IDBDatabase.prototype.transaction = () => { throw new DOMException('暂不可用'); };
  });
  await openSaves(page);
  const pending = page.waitForEvent('download');
  await control(page, '导出当前进度');
  const download = await pending;
  expect(download.suggestedFilename()).toBe('save0.n2');
  const bytes: Buffer[] = [];
  for await (const chunk of await download.createReadStream()) bytes.push(chunk);
  expect(Buffer.concat(bytes)).toHaveLength(7980);
  expect(errors).toEqual([]);
});

test('portrait volume adjustment works on the canvas without an extra focus target', async ({page}) => {
  await page.setViewportSize({width:390,height:844});
  const errors = await open(page);
  await control(page, '游戏选项');
  const canvas = page.locator('#game-canvas');
  const description = await canvas.getAttribute('aria-description');
  expect(description?.split('，').filter(label => label === '总音量')).toHaveLength(1);
  await expect(page.locator('input[type="range"], nav')).toHaveCount(0);
  const track = (await diagnostic(page)).controls.filter(c=>c.label==='总音量');
  const p=await screenPoint(page,track[Math.floor(track.length*.8)]!);
  await page.mouse.move(p.x,p.y);
  await page.mouse.down();
  try {
    await expect.poll(async () => (await inspectState(page)).presentation.volume).toBeGreaterThan(70);
  } finally {
    await page.mouse.up();
  }
  await control(page, '返回');
  expect((await diagnostic(page)).screen).toBe('Menu');
  expect(errors).toEqual([]);
});

test('a missing optional manual cannot prevent shell activation and offline reload', async ({page,context}) => {
  await context.route('**/manual/**', route => route.fulfill({status:503}));
  const errors = await open(page, { cacheOpening: true });
  await expect.poll(() => page.evaluate(() => !!navigator.serviceWorker.controller), {timeout:60000}).toBe(true);
  const cached = await page.evaluate(async () => {
    const key = (await caches.keys()).find(x => x.startsWith('virtual-life-shell-'))!;
    return (await (await caches.open(key)).keys()).map(r => r.url);
  });
  expect(cached.some(key=>key.endsWith('.wasm'))).toBe(true);
  expect(cached.some(key=>key.includes('/manual/'))).toBe(false);
  await context.unroute('**/manual/**');
  await context.setOffline(true);
  await page.reload();
  await ready(page);
  await expect.poll(async () => (await diagnostic(page)).screen).toBe('Menu');
  expect(errors).toEqual([]);
});
