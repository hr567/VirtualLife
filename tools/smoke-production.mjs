// Exercise both root deployments and the local subpath build in a fresh profile.
import {readFile} from 'node:fs/promises';
import {browserOptions} from '../tests/bevy-web/browser.ts';
import assert from 'node:assert/strict';
import { once } from 'node:events';
import { chromium } from '@playwright/test';
import { open, control, ready, diagnostic } from '../tests/bevy-web/helpers.ts';
import { staticServer } from './serve-test-site.mjs';

const base=(await readFile('dist/index.html','utf8')).includes('/VirtualLife/assets/')?'/VirtualLife/':'/';
const server = staticServer('dist', base).listen(0, '127.0.0.1');
await once(server, 'listening');
let browser;
try {
  browser = await chromium.launch(browserOptions);
  const page = await browser.newPage({ baseURL: 'http://127.0.0.1:' + server.address().port + base });
  const errors = await open(page);
  assert.deepEqual(await page.evaluate(() => Object.keys(window.__virtualLifeBevy)), ['diagnostics']);
  await control(page, '游戏选项');
  await page.getByRole('slider', { name: '总音量' }).waitFor({ state: 'attached' });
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
  server.close();
  server.closeAllConnections();
}
