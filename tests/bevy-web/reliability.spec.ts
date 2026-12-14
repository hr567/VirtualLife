import { expect, test } from '@playwright/test';
import { control, diagnostic, freeze, importScenario, open, openSaves, ready } from './helpers';

test('storage failure warns before play, stops loading and can retry without reload', async ({page}) => {
  await page.addInitScript(() => {
    const original = indexedDB.open.bind(indexedDB);
    let failures = 0;
    indexedDB.open = (name, version) => {
      if (name === 'virtual-life-bevy' && failures++ < 2) throw new DOMException('存储不可用');
      return original(name, version);
    };
  });
  const errors = await open(page);
  await expect(page.locator('#storage-status')).toContainText('本地存档暂不可用');
  await control(page, '继续游戏');
  await control(page, '重新读取');
  await expect.poll(async () => (await diagnostic(page)).controls.some(c => c.id === 'save-import' && c.enabled)).toBe(true);
  await expect(page.locator('#storage-status')).toBeHidden();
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

test('one accessible volume slider controls both desktop and touch settings', async ({page}) => {
  await page.setViewportSize({width:390,height:844});
  const errors = await open(page);
  await control(page, '游戏选项');
  const description = await page.locator('#game-canvas').getAttribute('aria-description');
  expect(description?.split('，').filter(label => label === '总音量')).toHaveLength(1);
  const slider = page.getByRole('slider', {name:'总音量'});
  await expect(slider).toBeInViewport();
  const bounds = await slider.boundingBox();
  const canvas = await page.locator('#game-canvas').boundingBox();
  expect(bounds!.height).toBeGreaterThanOrEqual(44);
  expect(bounds!.y).toBeGreaterThan(canvas!.y + canvas!.height);
  await slider.focus();
  await slider.press('ArrowRight');
  await expect(slider).toHaveAttribute('aria-valuetext','51%');
  await ready(page);
  await page.getByRole('navigation').getByRole('button',{name:'返回'}).click();
  await expect(slider).toBeHidden();
  expect(errors).toEqual([]);
});

test('a missing optional manual cannot prevent shell activation and offline reload', async ({page,context}) => {
  await context.route('**/manual/**', route => route.fulfill({status:503}));
  const errors = await open(page);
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
