import assert from 'node:assert/strict';
import { test } from 'node:test';
import { readFile } from 'node:fs/promises';
import { docsOnly, trustedRun, requireReleaseEvent, findCandidate, requireCurrentMain } from '../../../tools/deployment/ci-candidate.mjs';

const context = { repo: 'owner/repo', sha: 'a'.repeat(40) };
const repo = { full_name: context.repo, id: 1 };
const run = {
  id: 23, head_branch: 'main', head_sha: context.sha, repository: repo, head_repository: repo,
  event: 'push', path: '.github/workflows/ci.yml', status: 'completed', conclusion: 'success',
};
const artifact = {
  name: 'candidate-' + context.sha, expired: false, digest: 'sha256:' + 'b'.repeat(64), id: 45,
  workflow_run: { id: 23, head_sha: context.sha, head_branch: 'main', repository_id: 1, head_repository_id: 1 },
};
const resolve = (runs, artifacts) => findCandidate(context, async path => {
  if (path.startsWith('actions/workflows/ci.yml/runs?')) return { workflow_runs: runs };
  assert.equal(path, 'actions/runs/23/artifacts?name=' + artifact.name);
  return { artifacts };
});

test('only documentation-only PRs can omit full validation without a candidate', () => {
  assert.ok(docsOnly(['README.md', 'CONTRIBUTING.md', 'docs/design/graphics.md']));
  for (const paths of [[], ['docs/development/dependencies-snapshot.json'], ['README.md','frontend/src/platform.js'], ['docs/manual/provenance.json']]) {
    assert.ok(!docsOnly(paths));
  }
});

test('select only successful same-repository push CI runs at the exact SHA', async () => {
  assert.ok(trustedRun(run, context));
  for (const change of [
    { event: 'pull_request' }, { event: 'workflow_dispatch' }, { conclusion: 'failure' },
    { status: 'in_progress' }, { head_sha: 'c'.repeat(40) }, { head_branch: 'other' },
    { head_repository: { full_name: 'fork/repo' } }, { repository: null },
    { path: '.github/workflows/deploy.yml' },
  ]) assert.equal(await resolve([{ ...run, ...change }], [artifact]), undefined);
  assert.deepEqual(await resolve([run], [artifact]), { run: 23, artifact: 45, digest: 'b'.repeat(64) });
});

test('a CI re-run can reuse the last successful attempt only while its candidate exists', async () => {
  async function retry(conclusion, expired) {
    return findCandidate(context, async path => {
      if (path.startsWith('actions/workflows/')) return { workflow_runs: [] };
      if (path === 'actions/runs/23/attempts/2') return { ...run, run_attempt: 2, conclusion };
      assert.equal(path, 'actions/runs/23/artifacts?name=' + artifact.name);
      return { artifacts: [{ ...artifact, expired }] };
    }, { id: 23, attempt: 3 });
  }
  assert.equal((await retry('success', false)).artifact, 45);
  assert.equal(await retry('failure', false), undefined);
  assert.equal(await retry('success', true), undefined);
});

test('reject expired, ambiguous, mismatched or incomplete archive metadata', async () => {
  for (const list of [[], [{ ...artifact, expired: true }], [{ ...artifact, name: 'unrelated' }]]) {
    assert.equal(await resolve([run], list), undefined);
  }
  await assert.rejects(resolve([run], [artifact, artifact]), /Ambiguous/);
  for (const change of [
    { digest: '' }, { digest: 'sha256:bad' }, { id: -2 }, { workflow_run: undefined },
    { workflow_run: { ...artifact.workflow_run, id: 24 } },
    { workflow_run: { ...artifact.workflow_run, head_repository_id: 2 } },
    { workflow_run: { ...artifact.workflow_run, head_sha: 'b'.repeat(40) } },
  ]) await assert.rejects(resolve([run], [{ ...artifact, ...change }]));
});

test('automatic deployment only accepts the successful triggering push run and its own archive', async () => {
  const triggered = { ...context, triggerRun:'23' };
  const fromTrigger = (change, artifacts = [artifact]) => findCandidate(triggered, async path => {
    if (path === 'actions/runs/23') return { ...run, ...change };
    assert.equal(path, 'actions/runs/23/artifacts?name=' + artifact.name);
    return { artifacts };
  });
  assert.equal((await fromTrigger({})).artifact, 45);
  await assert.rejects(fromTrigger({ id:24 }));
  for (const change of [{ conclusion:'failure' }, { event:'pull_request' }, { head_sha:'b'.repeat(40) }]) {
    assert.equal(await fromTrigger(change), undefined);
  }
  assert.equal(await fromTrigger({}, []), undefined);
});

test('deployment must target the current main commit', async () => {
  const env = { GITHUB_ACTIONS:'true', GITHUB_REF:'refs/heads/main', GITHUB_EVENT_NAME:'workflow_dispatch', GITHUB_SHA:context.sha };
  requireReleaseEvent(env);
  for (const key of Object.keys(env)) assert.throws(() => requireReleaseEvent({ ...env, [key]:undefined }));
  await requireCurrentMain(context.sha, async () => ({ sha: context.sha }));
  await assert.rejects(requireCurrentMain(context.sha, async () => ({ sha: 'b'.repeat(40) })), /main changed/);
});

test('CI owns the full suite and deploy verifies a GitHub digest before extraction', async () => {
  const ci = await readFile('.github/workflows/ci.yml', 'utf8');
  const deploy = await readFile('.github/workflows/deploy.yml', 'utf8');
  assert.doesNotMatch(ci, /workflow_dispatch|CLOUDFLARE_API_TOKEN|deploy:release/);
  assert.equal(ci.match(/pnpm build:candidate/g)?.length, 1);
  assert.match(ci, /needs: \[quick, prepare, native, graphics, browser\]/);
  assert.ok(ci.includes('node tests/tools/browser/browser-shard.mjs ${{ matrix.shard }} ${{ strategy.job-total }}'));
  assert.match(ci, /browser-inputs\.tar\.zst \.cache\/ci\/browser-tests\.json/);
  assert.ok(ci.includes('--test-list=.cache/ci/browser-shard.txt'));
  assert.ok(ci.includes('PLAYWRIGHT_BLOB_OUTPUT_FILE: output/browser-reports/blob/report-${{ matrix.shard }}.zip'));
  assert.doesNotMatch(ci, /--shard=/);
  assert.ok(ci.includes('shards: ${{ strategy.job-total }}'));
  assert.ok(ci.includes('SHARDS: ${{ needs.browser.outputs.shards }}'));
  assert.match(ci, /verify-browser-coverage\.mjs .* "\$SHARDS"/);
  assert.match(ci.slice(ci.indexOf('  graphics:')), /actions\/chromium\s+- run: pnpm audit:graphics/);
  assert.match(deploy, /workflow_run:\s+workflows: \[Verify Virtual Life\]\s+branches: \[main\]\s+types: \[completed\]/);
  for (const guard of ["conclusion == 'success'", "event == 'push'", "head_branch == 'main'",
    'head_repository.full_name == github.repository', 'head_sha == github.sha']) {
    assert.ok(deploy.includes('github.event.workflow_run.' + guard));
  }
  assert.doesNotMatch(deploy, /pnpm (build|test:core|test:web)|cargo |vite build|playwright test|^  (push|pull_request):/m);
  assert.match(deploy, /sha256sum --check[\s\S]+unzip -p[\s\S]+edge\/commit[\s\S]+edge\/run[\s\S]+tools\/deployment\/deployment.mjs/);
});

test('live checks reuse the publish record without production credentials or a second deployment', async () => {
  const yaml = await readFile('.github/workflows/deploy.yml', 'utf8');
  const [publish, verify] = yaml.split(/^  verify:$/m);
  assert.match(publish, /check-live\.mjs --prepare[\s\S]+tools\/deployment\/deployment\.mjs[\s\S]+\.cache\/ci\/expected\.json/);
  assert.match(publish, /record: .*steps\.record\.outputs\.artifact-id/);
  assert.match(verify, /needs: publish[\s\S]+artifact-ids: .*needs\.publish\.outputs\.record/);
  assert.match(verify, /run: node tools\/deployment\/check-live\.mjs\s+[\s\S]+smoke-production\.mjs --live/);
  assert.doesNotMatch(verify, /environment:|secrets\.|CLOUDFLARE_|deployment\.mjs|upload-edge|cf deploy/);
});

test('CI and deployment install the complete browser dependencies from signed Ubuntu sources', async () => {
  for (const [workflow, count] of [['ci', 3], ['deploy', 1]]) {
    const yaml = await readFile('.github/workflows/' + workflow + '.yml', 'utf8');
    assert.equal(yaml.match(/uses: \.\/\.github\/actions\/chromium/g)?.length, count);
    assert.doesNotMatch(yaml, /playwright install/);
  }
  const action = await readFile('.github/actions/chromium/action.yml', 'utf8');
  assert.ok(action.includes('Dir::Etc::sourcelist "/etc/apt/sources.list.d/ubuntu.sources"'));
  assert.ok(action.includes('Dir::Etc::sourceparts "-"'));
  assert.match(action, /APT_CONFIG="\$config".*install-deps chromium\s+pnpm exec playwright install chromium/);
  assert.doesNotMatch(action, /allow-unauthenticated|AllowInsecureRepositories|trusted=yes/i);
});
