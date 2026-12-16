// Only a successful push to this repository's main can supply a deployment.
// A PR (including one from this repository) never supplies production bytes.
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { appendFileSync } from 'node:fs';

export function docsOnly(files) {
  return files.length > 0 && files.every(path =>
    /^(README\.md|CONTRIBUTING\.md|docs\/.+\.md)$/.test(path));
}

export function trustedRun(run, { repo, sha }) {
  return run.path === '.github/workflows/ci.yml' && run.event === 'push'
    && run.status === 'completed' && run.conclusion === 'success'
    && run.head_branch === 'main' && run.head_sha === sha
    && run.repository?.full_name === repo && run.head_repository?.full_name === repo
    && Number.isSafeInteger(run.id) && run.id > 0;
}

export async function findCandidate({ repo, sha }, get, retry) {
  assert.match(sha, /^[a-f0-9]{40}$/);
  const { workflow_runs } = await get('actions/workflows/ci.yml/runs?branch=main&event=push&status=success&head_sha=' + sha);
  // Re-running all jobs changes the original run's status to in_progress.
  // Only the last attempt can vouch for the artifacts currently on that run.
  if (retry?.attempt > 1) {
    const previous = await get('actions/runs/' + retry.id + '/attempts/' + (retry.attempt - 1));
    assert.equal(previous.id, retry.id);
    assert.equal(previous.run_attempt, retry.attempt - 1);
    workflow_runs.unshift(previous);
  }
  for (const run of workflow_runs) {
    if (!trustedRun(run, { repo, sha })) continue;
    const name = 'candidate-' + sha;
    const { artifacts } = await get('actions/runs/' + run.id + '/artifacts?name=' + name);
    const matches = artifacts.filter(a => a.name === name && a.expired === false);
    if (!matches.length) continue;
    assert.equal(matches.length, 1, 'Ambiguous CI candidate');
    const [artifact] = matches;
    const origin = artifact.workflow_run;
    assert.ok(origin?.id === run.id && origin.head_sha === sha && origin.head_branch === 'main'
      && origin.repository_id === run.repository.id && origin.head_repository_id === run.repository.id,
      'Wrong artifact origin');
    assert.ok(Number.isSafeInteger(artifact.id) && artifact.id > 0, 'Invalid artifact ID');
    assert.match(artifact.digest, /^sha256:[a-f0-9]{64}$/, 'Missing artifact SHA-256');
    return { run: run.id, artifact: artifact.id, digest: artifact.digest.slice(7) };
  }
}

export function requireDispatch(env) {
  assert.equal(env.GITHUB_ACTIONS, 'true');
  assert.equal(env.GITHUB_EVENT_NAME, 'workflow_dispatch');
  assert.equal(env.GITHUB_REF, 'refs/heads/main');
  assert.match(env.GITHUB_SHA, /^[0-9a-f]{40}$/);
}

export async function github(path) {
  const response = await fetch('https://api.github.com/repos/' + process.env.GITHUB_REPOSITORY + '/' + path, {
    headers: { Authorization: 'Bearer ' + process.env.GH_TOKEN, Accept: 'application/vnd.github+json' },
    signal: AbortSignal.timeout(30000),
  });
  if (!response.ok) throw Error('GitHub ' + path + ' returned ' + response.status);
  return response.json();
}

export async function requireCurrentMain(sha, get = github) {
  assert.equal((await get('commits/main')).sha, sha, 'main changed. Select the current verified commit.');
}

if (import.meta.main) {
  const env = process.env;
  const context = { repo: env.GITHUB_REPOSITORY, sha: env.GITHUB_SHA };
  const output = (key, value) => appendFileSync(env.GITHUB_OUTPUT, key + '=' + value + '\n');
  if (process.argv[2] === 'plan') {
    let full = true;
    if (env.GITHUB_EVENT_NAME === 'pull_request') {
      // Compare both sides of renames against the first parent of the PR merge.
      const diff = execFileSync('git', ['diff', '--name-only', '-z', '--no-renames', 'HEAD^1', 'HEAD'],
        { encoding: 'utf8', maxBuffer: 32 * 1024 * 1024 });
      full = !docsOnly(diff.split('\0').filter(Boolean));
    } else {
      assert.equal(env.GITHUB_EVENT_NAME, 'push');
      assert.equal(env.GITHUB_REF, 'refs/heads/main');
      const existing = await findCandidate(context, github, {
        id: Number(env.GITHUB_RUN_ID), attempt: Number(env.GITHUB_RUN_ATTEMPT),
      });
      if (existing) console.log('Reusing verified candidate from run', existing.run);
      full = !existing;
    }
    output('full', full);
  } else {
    assert.equal(process.argv[2], 'resolve');
    requireDispatch(env);
    await requireCurrentMain(context.sha);
    const candidate = await findCandidate(context, github);
    assert.ok(candidate, 'No valid candidate for this main SHA. Finish or re-run its push CI first.');
    for (const [key, value] of Object.entries(candidate)) output(key, value);
    console.log('Verified CI run', candidate.run, 'artifact', candidate.artifact, 'SHA-256', candidate.digest);
  }
}
