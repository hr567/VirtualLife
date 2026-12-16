import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { readFile, writeFile, appendFile } from 'node:fs/promises';
import { setTimeout as delay } from 'node:timers/promises';

const json = async path => JSON.parse(await readFile(path, 'utf8'));
const sha = bytes => createHash('sha256').update(bytes).digest('hex');

export async function probe(url, expected, request = fetch) {
  async function get(path, headers) {
    const response = await request(new URL(path, url), {
      headers, redirect: 'error', cache: 'no-store', signal: AbortSignal.timeout(30000),
    });
    assert.equal(response.status, headers?.Range ? 206 : 200, 'Unexpected status for ' + path);
    return response;
  }
  const html = await (await get('/')).text();
  assert.match(html, /id="game-canvas"/);
  const sw = await (await get('sw.js')).text();
  const build = sw.match(/const BUILD = '([0-9a-f]{16})'/)?.[1];
  assert.ok(build, 'Missing Service Worker build ID');
  const shell = await (await get('shell-files.json')).json();
  const wasm = shell.find(path => path.endsWith('.wasm'));
  assert.match(wasm, /^assets\/[\w.-]+\.wasm$/);
  if (expected) {
    assert.ok(sw === expected.sw, 'Unexpected Service Worker build ' + build);
    assert.deepEqual(shell, expected.shell);
  }
  const range = await get(wasm, { Range: 'bytes=0-7' });
  assert.match(range.headers.get('Content-Type'), /^application\/wasm\b/);
  assert.match(range.headers.get('Content-Range'), /^bytes 0-7\/\d+$/);
  assert.deepEqual([...new Uint8Array(await range.arrayBuffer())], [0,97,115,109,1,0,0,0]);
  for (const object of expected?.samples ?? []) {
    const bytes = await (await get(object.path)).arrayBuffer();
    assert.equal(sha(new Uint8Array(bytes)), object.sha256, 'Invalid R2 response ' + object.path);
  }
  return build;
}

if (import.meta.main) {
  const file = '.cache/ci/deployment.json';
  const deployment = await json(file);
  let expected;
  if (deployment.sha) {
    const { staticRoot } = await json('.cache/edge/build.json');
    const samples = [];
    for (const manifest of ['assets/manifest.json', 'assets/styles/manifest.json']) {
      const { objects } = await json('dist/' + manifest);
      const sample = objects.filter(o => !manifest.includes('styles') || o.path.endsWith('.glb.gz'))
        .sort((a,b) => a.bytes - b.bytes)[0];
      assert.ok(sample, 'Missing sample in ' + manifest);
      samples.push(sample);
    }
    expected = {
      samples, sw: await readFile(staticRoot + '/sw.js', 'utf8'),
      shell: await json('dist/shell-files.json'),
    };
  }
  for (let attempt = 1; ; ++attempt) {
    try {
      deployment.build = await probe(deployment.url, expected);
      break;
    } catch (error) {
      // Allow the observed three-minute edge 404 to expire. Always retry the
      // public URLs without cache-busting parameters, just like a new visitor.
      if (attempt === 25) throw error;
      console.warn('Waiting for deployment propagation:', error.message.slice(0,180));
      await delay(10000);
    }
  }
  await writeFile(file, JSON.stringify(deployment, null, 2) + '\n');
  await appendFile(process.env.GITHUB_STEP_SUMMARY, 'Service Worker build ' + deployment.build + '\n');
}
