// Exercise both root deployments and the local subpath build in a fresh profile.
import {readFile} from 'node:fs/promises';
import {browserOptions} from '../../browser/browser.ts';
import assert from 'node:assert/strict';
import { once } from 'node:events';
import { chromium } from '@playwright/test';
import { open, control, ready, diagnostic } from '../../browser/helpers.ts';
import { staticServer } from './serve-test-site.mjs';

let server, baseURL;
if (process.argv.includes('--live')) {
  baseURL = JSON.parse(await readFile('.cache/ci/deployment.json','utf8')).url;
} else {
  const base=(await readFile('dist/index.html','utf8')).includes('/VirtualLife/assets/')?'/VirtualLife/':'/';
  server = staticServer('dist', base, { redirectIndex: true }).listen(0, '127.0.0.1');
  await once(server, 'listening');
  baseURL = 'http://127.0.0.1:' + server.address().port + base;
}
let browser, page;
const pending = new Set();
const failures = [];
try {
  browser = await chromium.launch(browserOptions);
  page = await browser.newPage({ baseURL });
  const origin = new URL(baseURL).origin;
  function report(url, reason) {
    const resource = new URL(url);
    if (resource.origin === origin && resource.protocol !== 'blob:') {
      if (failures.length < 12) failures.push([resource.pathname, reason]);
    }
  }
  page.on('request', request => {
    if (request.url().startsWith(origin + '/')) pending.add(request);
  });
  page.on('requestfinished', request => pending.delete(request));
  page.on('requestfailed', request => {
    pending.delete(request);
    report(request.url(), request.failure()?.errorText);
  });
  page.on('response', response => {
    if (response.status() >= 400) report(response.url(), response.status());
  });
  page.on('pageerror', error => console.warn('Browser exception', error.message.slice(0, 300)));
  const errors = await open(page, { cacheOpening: true });
  assert.deepEqual(await page.evaluate(() => Object.keys(window.__virtualLifeBevy)), ['diagnostics']);
  await control(page, '游戏选项');
  assert.ok((await diagnostic(page)).controls.some(control => control.enabled && control.label === '总音量'));
  assert.equal(await page.locator('nav,input[type="range"]').count(), 0);
  assert.ok(!(await diagnostic(page)).controls.some(control => control.id.startsWith('graphics-')));
  await control(page, '返回');
  await page.waitForFunction(() => !!navigator.serviceWorker.controller);
  for (const style of ['2d','2dhd','3d']) {
    const url = new URL(style === '2d' ? './' : style,baseURL).href;
    // Probe the server directly too. A previously installed SW could mask a missing HTML alias.
    const entry = await page.request.get(url, {maxRedirects:0});
    assert.equal(entry.status(), 200);
    assert.match(entry.headers()['content-type'], /text\/html/);
    if (style !== '2d') await open(page,{style,cacheOpening:true});
    assert.equal(page.url(),url);
    await page.waitForFunction(style => {
      const d = document.querySelector('canvas').dataset;
      return d.graphicsStyle === style && d.graphicsStatus === 'ready' && d.graphicsMap === 'menu';
    },style);
    await page.context().setOffline(true);
    const offline = await page.reload();
    assert.ok(offline?.ok() && offline.fromServiceWorker(), 'Offline navigation did not use the Service Worker');
    await ready(page);
    assert.equal((await diagnostic(page)).screen, 'Menu');
    assert.equal(await page.locator('canvas').getAttribute('data-graphics-style'),style);
    assert.equal(await page.locator('canvas').getAttribute('data-graphics-status'),'ready');
    await page.context().setOffline(false);
  }
  assert.deepEqual(errors, []);
  console.log('Production build passed all three entry routes, settings, test API isolation and offline restart.');
} catch (error) {
  console.error('Failed requests', failures);
  console.error('Outstanding requests', [...pending].slice(0, 10).map(request => new URL(request.url()).pathname));
  if (page && !page.isClosed()) {
    console.error('Startup diagnostics', await page.evaluate(() => ({
      screen: window.__virtualLifeBevy?.diagnostics?.screen,
      error: window.__virtualLifeBevy?.diagnostics?.error,
      boot: document.querySelector('#boot-status p')?.textContent?.slice(0, 300),
      controlled: !!navigator.serviceWorker?.controller,
    })).catch(() => 'Page unavailable'));
  }
  throw error;
} finally {
  await browser?.close();
  server?.close();
  server?.closeAllConnections();
}
