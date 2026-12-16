import assert from 'node:assert/strict';
import { appendFile, mkdir, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';
import { requireCurrentMain, requireReleaseEvent } from './ci-candidate.mjs';
import { checkRelease, uploadEdge } from './upload-edge.mjs';

const uuid = /^[0-9a-f]{8}-(?:[0-9a-f]{4}-){3}[0-9a-f]{12}$/;

export function activeVersion(deployment) {
  if (!deployment) return null;
  assert.equal(deployment.versions.length, 1, 'Refuse to replace a traffic split');
  const [version] = deployment.versions;
  assert.equal(version.percentage, 100);
  assert.match(version.version_id, uuid);
  return version.version_id;
}

export function rollbackTarget(deployments, requested) {
  const current = activeVersion(deployments[0]);
  const previous = activeVersion(deployments[1]);
  assert.ok(current && previous && current !== previous, 'No distinct previous production version');
  assert.equal(requested, previous, 'Confirm the previous version ID in the deployment record');
  return previous;
}

async function cloudflare(path, body, allowMissing = false) {
  const url = 'https://api.cloudflare.com/client/v4/accounts/' + process.env.CLOUDFLARE_ACCOUNT_ID + '/workers/' + path;
  const response = await fetch(url, {
    method: body ? 'POST' : 'GET',
    headers: { Authorization: 'Bearer ' + process.env.CLOUDFLARE_API_TOKEN, 'Content-Type': 'application/json' },
    body: body && JSON.stringify(body),
    signal: AbortSignal.timeout(30000),
  });
  const data = await response.json();
  if (allowMissing && response.status === 404 && data.errors?.some(error => error.code === 10007)) {
    return { deployments: [] };
  }
  if (!response.ok || !data.success) throw Error('Cloudflare ' + path + ' returned ' + response.status);
  return data.result;
}

export async function deploy(env, {
  api = cloudflare, checkMain = requireCurrentMain, upload = uploadEdge, directory = '.cache/ci',
} = {}) {
  requireReleaseEvent(env);
  assert.match(env.CLOUDFLARE_ACCOUNT_ID, /^[a-f0-9]{32}$/);
  assert.ok(env.CLOUDFLARE_API_TOKEN);
  assert.ok(['preview', 'production', 'rollback-production'].includes(env.TARGET));
  const preview = env.TARGET === 'preview';
  const rollback = env.TARGET === 'rollback-production';
  if (!rollback) checkRelease(env);
  await checkMain(env.GITHUB_SHA);
  const worker = preview ? 'virtual-life-preview' : 'virtual-life';
  const path = 'scripts/' + worker + '/deployments';
  const history = async () => (await api(path, undefined, preview)).deployments
    .sort((a, b) => Date.parse(b.created_on) - Date.parse(a.created_on));
  const deployments = await history();
  const before = activeVersion(deployments[0]);
  const restore = rollback ? rollbackTarget(deployments, env.PREVIOUS_VERSION) : null;
  const subdomain = preview ? (await api('subdomain')).subdomain : null;
  if (preview) assert.match(subdomain, /^[a-z0-9-]+$/);
  const record = {
    worker, target: env.TARGET, previousVersion: before, version: null,
    url: preview ? 'https://' + worker + '.' + subdomain + '.workers.dev/' : 'https://virtual-life.app/',
    workflow: env.GITHUB_SERVER_URL + '/' + env.GITHUB_REPOSITORY + '/actions/runs/' + env.GITHUB_RUN_ID,
    ...(rollback ? { restore } : {
      sha: env.GITHUB_SHA, ciRun: env.CI_RUN, artifact: env.CI_ARTIFACT, sha256: env.CI_DIGEST,
    }),
  };
  await mkdir(directory, { recursive: true });
  const save = () => writeFile(join(directory, 'deployment.json'), JSON.stringify(record, null, 2) + '\n');
  await save();
  await appendFile(env.GITHUB_STEP_SUMMARY, '## ' + worker + '\nPrevious Worker version  ' + (before ?? 'none') + '\n\n');
  const beforeSwitch = async () => {
    assert.equal(activeVersion((await history())[0]), before, 'Cloudflare changed during upload');
    await checkMain(env.GITHUB_SHA);
  };
  if (rollback) {
    await beforeSwitch();
    await api(path, {
      strategy: 'percentage', versions: [{ version_id: restore, percentage: 100 }],
      annotations: { 'workers/message': 'Rollback via ' + record.workflow },
    });
  } else {
    await upload(preview ? 'preview' : 'release', beforeSwitch);
  }
  for (let attempt = 0; attempt < 8; ++attempt) {
    const current = (await history())[0];
    const version = activeVersion(current);
    if (version && version !== before) {
      if (restore) assert.equal(version, restore);
      record.version = version;
      record.deployedAt = current.created_on;
      await save();
      await appendFile(env.GITHUB_STEP_SUMMARY, [
        'Active Worker version  ' + version, record.url,
        rollback ? 'Restored previous version' : 'Commit ' + record.sha + ' · CI run ' + record.ciRun + ' · SHA-256 ' + record.sha256,
      ].join('\n\n') + '\n');
      return;
    }
    await delay(3000);
  }
  throw Error('Could not confirm the new Worker version. Inspect deployments before retrying.');
}

if (import.meta.main) await deploy(process.env);
