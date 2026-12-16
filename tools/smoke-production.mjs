// Exercise both root deployments and the local subpath build in a fresh profile.
import {readFile} from 'node:fs/promises';
import {browserOptions} from '../tests/bevy-web/browser.ts';
import assert from 'node:assert/strict';
import { once } from 'node:events';
import { chromium } from '@playwright/test';
import { open, control, ready, diagnostic } from '../tests/bevy-web/helpers.ts';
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
let browser;
try {
  browser = await chromium.launch(browserOptions);
  const page = await browser.newPage({ baseURL });
  const errors = await open(page, { cacheOpening: true });
  assert.deepEqual(await page.evaluate(() => Object.keys(window.__virtualLifeBevy)), ['diagnostics']);
  await control(page, '游戏选项');
  assert.ok((await diagnostic(page)).controls.some(control => control.enabled && control.label === '总音量'));
  assert.equal(await page.locator('nav,input[type="range"]').count(), 0);
  await control(page, '返回');
  await page.waitForFunction(() => !!navigator.serviceWorker.controller);
  await page.context().setOffline(true);
  await page.reload();
  await ready(page);
  assert.equal((await diagnostic(page)).screen, 'Menu');
  assert.deepEqual(errors, []);
  console.log('Production build passed menu, settings, test API isolation and offline restart.');
} finally {
  await browser?.close();
  server?.close();
  server?.closeAllConnections();
}
