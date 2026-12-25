import assert from 'node:assert/strict';
import { test } from 'node:test';
import { mkdtemp, readFile, rm } from 'node:fs/promises';
import { join } from 'node:path';
import { tmpdir } from 'node:os';
import { activeVersion, deploy, rollbackTarget } from '../../../tools/deployment/deployment.mjs';
import { configurationCommands, environmentIssues } from '../../../tools/deployment/check-deploy-env.mjs';
import { probe } from '../../../tools/deployment/check-live.mjs';

const version = n => '12345678-1234-1234-1234-' + String(n).padStart(12, '0');
const deployment = n => ({ versions: [{ version_id: version(n), percentage: 100 }] });

async function rehearsal(t, target) {
  const directory = await mkdtemp(join(tmpdir(), 'virtual-life-deploy-'));
  t.after(() => rm(directory, { recursive: true, force: true }));
  const env = {
    GITHUB_ACTIONS:'true', GITHUB_REF:'refs/heads/main', GITHUB_EVENT_NAME:'workflow_dispatch',
    GITHUB_SHA:'a'.repeat(40), VERIFIED_RELEASE_SHA:'a'.repeat(40), TARGET:target,
    GITHUB_STEP_SUMMARY:join(directory, 'summary.md'), GITHUB_SERVER_URL:'https://github.com',
    GITHUB_REPOSITORY:'owner/repo', GITHUB_RUN_ID:'111', CI_RUN:'99', CI_ARTIFACT:'333',
    CI_DIGEST:'c'.repeat(64), CLOUDFLARE_ACCOUNT_ID:'b'.repeat(32), CLOUDFLARE_API_TOKEN:'fixture',
  };
  const calls = [];
  let deployments = [deployment(2), deployment(1)];
  const services = {
    directory,
    async checkMain(sha) { assert.equal(sha, env.GITHUB_SHA); calls.push('main'); },
    async api(path, body) {
      if (path === 'subdomain') return { subdomain:'fixture' };
      assert.equal(path, 'scripts/virtual-life' + (target === 'preview' ? '-preview' : '') + '/deployments');
      if (body) {
        calls.push('rollback');
        assert.equal(target, 'rollback-production');
        assert.deepEqual(body.versions, deployment(1).versions);
        deployments = [deployment(1), deployment(2)];
      }
      return { deployments };
    },
    async upload(mode, beforeSwitch) {
      calls.push('packs-' + mode);
      await beforeSwitch();
      calls.push('switch');
      deployments = [deployment(3), deployment(2)];
    },
  };
  return { env, services, calls, result: async () => JSON.parse(await readFile(join(directory,'deployment.json'), 'utf8')) };
}

test('both targets recheck main after upload and record previous and active versions', async t => {
  for (const target of ['preview', 'production']) {
    const { env, services, calls, result } = await rehearsal(t, target);
    await deploy(env, services);
    assert.deepEqual(calls, ['main', target === 'preview' ? 'packs-preview' : 'packs-release', 'main', 'switch']);
    const record = await result();
    assert.equal(record.version, version(3));
    assert.equal(record.previousVersion, version(2));
    assert.equal(record.sha, env.GITHUB_SHA);
    assert.equal(record.sha256, env.CI_DIGEST);
  }
});

test('a completed push promotes the matching production candidate without allowing rollback', async t => {
  const { env, services, calls, result } = await rehearsal(t, 'production');
  env.GITHUB_EVENT_NAME = 'workflow_run';
  env.TRIGGER_RUN = env.CI_RUN;
  await assert.rejects(deploy({ ...env, TARGET:'rollback-production' }, services));
  await assert.rejects(deploy({ ...env, TRIGGER_RUN:'123' }, services));
  assert.deepEqual(calls, []);
  await deploy(env, services);
  assert.equal((await result()).ciRun, env.TRIGGER_RUN);
  assert.deepEqual(calls, ['main','packs-release','main','switch']);
});

test('a stale main or changed Cloudflare deployment stops the switch after staging', async t => {
  for (const race of ['main', 'worker']) {
    const { env, services, calls, result } = await rehearsal(t, 'production');
    let checks = 0;
    if (race === 'main') services.checkMain = async () => { if (++checks === 2) throw Error('main changed'); };
    else services.api = async () => ({ deployments:[deployment(++checks)] });
    await assert.rejects(deploy(env, services), /changed/);
    assert.ok(!calls.includes('switch'));
    assert.equal((await result()).version, null);
  }
});

test('rollback activates only the confirmed prior version and uploads no candidate', async t => {
  const { env, services, calls, result } = await rehearsal(t, 'rollback-production');
  delete env.VERIFIED_RELEASE_SHA;
  env.PREVIOUS_VERSION = version(1);
  await deploy(env, services);
  assert.deepEqual(calls, ['main','main','rollback']);
  assert.equal((await result()).version, version(1));
});

test('rollback is limited to the explicitly confirmed, previous fully deployed version', () => {
  const history = [deployment(3), deployment(2), deployment(1)];
  assert.equal(rollbackTarget(history, version(2)), version(2));
  assert.throws(() => rollbackTarget(history, version(1)));
  assert.throws(() => rollbackTarget([deployment(1)], version(1)));
  assert.throws(() => rollbackTarget([deployment(2),deployment(2)], version(2)));
  assert.throws(() => activeVersion({ versions: [{ ...deployment(3).versions[0], percentage: 50 }] }));
  assert.throws(() => activeVersion({ versions: [...deployment(1).versions, ...deployment(2).versions] }));
});

test('environment setup instructions select a branch, never expose credentials or execute writes', async () => {
  const template = JSON.parse(await readFile('.github/cloudflare-environment.json','utf8'));
  const commands = configurationCommands('preview');
  assert.ok(commands.every(command => command.includes('cloudflare-preview')));
  assert.match(commands[1], /name=main -f type=branch$/);
  assert.equal(commands.filter(line => line.startsWith('gh secret set ')).length, 2);
  assert.throws(() => configurationCommands('invalid'));
  assert.deepEqual(template.deployment_branch_policy, { protected_branches: false, custom_branch_policies: true });
});

test('preflight reports absent credentials and branch policy including tag rules', () => {
  const env = { deployment_branch_policy: { custom_branch_policies: true } };
  const names = ['CLOUDFLARE_API_TOKEN', 'CLOUDFLARE_ACCOUNT_ID'];
  const main = { name:'main', type:'branch' };
  assert.deepEqual(environmentIssues(env, [main], names), []);
  assert.equal(environmentIssues(env, [main], []).length, 2);
  for (const branches of [[], [main,main], [{ ...main, type:'tag' }], [{ ...main, name:'*' }]]) {
    assert.equal(environmentIssues(env, branches, names).length, 1);
  }
});

const sw = "const BUILD = 'abcdef0123456789';";
const entry = 'assets/index-example.js';
const shell = ['index.html', entry, 'assets/game.wasm'];
const samples = [{ path: 'assets/game/objects/a', sha256: 'ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad' }];
function fakeEdge({ body = 'abc', status = 206, script = 'abc', wasm = 'abc' } = {}) {
  return async (url, init) => {
    switch (url.pathname) {
      case '/': return new Response('<script src="/' + entry + '"></script><canvas id="game-canvas">');
      case '/' + entry: return new Response(script, { headers: { 'Content-Type':'text/javascript' } });
      case '/sw.js': return new Response(sw);
      case '/shell-files.json': return Response.json(shell);
      case '/assets/game.wasm':
        if (!init.headers) return new Response(wasm, { headers: { 'Content-Type':'application/wasm' } });
        assert.equal(init.headers.Range, 'bytes=0-7');
        return new Response(Uint8Array.of(0,97,115,109,1,0,0,0), {
          status, headers: { 'Content-Type':'application/wasm', 'Content-Range':'bytes 0-7/18' },
        });
      case '/assets/game/objects/a': return new Response(body);
      default: throw Error('Unexpected live request');
    }
  };
}
test('live probes verify the entry, full modules, ranged WASM, shell and R2 samples', async () => {
  const url = 'https://example.invalid/';
  const modules = [entry, 'assets/game.wasm'].map(path => ({ path, sha256: samples[0].sha256 }));
  const expected = { sw, shell, samples, entry, modules };
  assert.equal(await probe(url, expected, fakeEdge()), 'abcdef0123456789');
  assert.equal(await probe(url, undefined, fakeEdge()), 'abcdef0123456789');
  await assert.rejects(probe(url, { ...expected, entry:'assets/stale.js' }, fakeEdge()), /Homepage/);
  await assert.rejects(probe(url, expected, fakeEdge({ script:'stale' })), /Invalid module .*js/);
  await assert.rejects(probe(url, expected, fakeEdge({ wasm:'truncated' })), /Invalid module .*wasm/);
  await assert.rejects(probe(url, expected, fakeEdge({ body:'bad' })), /Invalid R2/);
  await assert.rejects(probe(url, expected, fakeEdge({ status:200 })), /Unexpected status/);
  await assert.rejects(probe(url, { ...expected, sw:'stale' }, fakeEdge()), /Unexpected Service Worker/);
  await assert.rejects(probe(url, { ...expected, shell:[] }, fakeEdge()));
});
