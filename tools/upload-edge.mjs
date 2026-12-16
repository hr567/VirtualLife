// The Worker is switched only after all its content-addressed packs are present.
import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { readFile } from 'node:fs/promises';
import { verifyEdge } from './verify-edge.mjs';
import { requireReleaseEvent } from './ci-candidate.mjs';

function cf(args, capture = false) {
  const { GH_TOKEN: _token, ...env } = process.env;
  const result = spawnSync(process.execPath, ['node_modules/cf/bin/cf', ...args], {
    env,
    stdio: capture ? ['ignore', 'pipe', 'inherit'] : 'inherit',
    encoding: 'utf8',
    maxBuffer: 8 * 1024 * 1024,
  });
  if (result.error) throw result.error;
  if (result.status !== 0) throw new Error('cf ' + args[0] + ' failed');
  return result.stdout;
}

export function checkRelease(env) {
  requireReleaseEvent(env);
  if (env.GITHUB_SHA !== env.VERIFIED_RELEASE_SHA
      || (env.GITHUB_EVENT_NAME === 'workflow_run' && env.TRIGGER_RUN !== env.CI_RUN)) {
    throw new Error('Use the release workflow on main with the verified artifact from the selected CI run.');
  }
}

export function listedPacks(page) {
  const rows = page?.result ?? page;
  return new Map((Array.isArray(rows) ? rows : rows?.objects ?? []).map(row => [row.key ?? row.name, row]));
}

function inventory(bucket) {
  // The first page is only an optimization. Missing or ambiguous keys are uploaded.
  try {
    return listedPacks(JSON.parse(cf(['r2', 'objects', 'list', '--bucket-name', bucket, '--per-page', '1000'], true)));
  } catch {
    console.warn('No usable R2 inventory. Uploading all verified packs.');
    return new Map();
  }
}

export function reusablePack(row, data) {
  // Use single-part ETags only for deduplication. verifyEdge checks SHA-256 first.
  if (Number(row?.size) !== data.length) return false;
  const etag = String(row.etag).replace(/^"|"$/g, '').toLowerCase();
  return /^[a-f0-9]{32}$/.test(etag) && etag === createHash('md5').update(data).digest('hex');
}

export async function uploadEdge(mode, beforeSwitch) {
  checkRelease(process.env);
  const { packs, bucket } = await verifyEdge(mode);
  const existing = inventory(bucket);
  let uploaded = 0;
  for (const { name } of packs) {
    const file = '.cache/edge/packs/' + name;
    if (existing.has(name) && reusablePack(existing.get(name), await readFile(file))) continue;
    cf(['r2', 'objects', 'put', name, '--bucket-name', bucket, '--file', file,
      '--content-type', 'application/octet-stream']);
    uploaded++;
  }
  console.log('Uploaded', uploaded, 'of', packs.length, 'verified packs.');
  await beforeSwitch();
  const message = 'Virtual Life ' + process.env.VERIFIED_RELEASE_SHA + ' CI ' + process.env.CI_RUN;
  cf(['deploy', '--prebuilt', '--mode', mode, '--message', message]);
}

if (import.meta.main) {
  throw Error('Use the deploy workflow for verified CI candidates.');
}
