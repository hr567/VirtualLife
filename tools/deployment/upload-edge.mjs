// The Worker is switched only after all its content-addressed packs are present.
import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { readFile } from 'node:fs/promises';
import { verifyEdge } from '../validation/verify-edge.mjs';
import { requireReleaseEvent } from './ci-candidate.mjs';

function cf(args) {
  const { GH_TOKEN: _token, ...env } = process.env;
  const result = spawnSync(process.execPath, ['node_modules/cf/bin/cf', ...args], { env, stdio: 'inherit' });
  if (result.error) throw result.error;
  if (result.status !== 0) throw new Error('cf ' + args[0] + ' failed');
}

export function checkRelease(env) {
  requireReleaseEvent(env);
  if (env.GITHUB_SHA !== env.VERIFIED_RELEASE_SHA
      || (env.GITHUB_EVENT_NAME === 'workflow_run' && env.TRIGGER_RUN !== env.CI_RUN)) {
    throw new Error('Use the release workflow on main with the verified artifact from the selected CI run.');
  }
}

// Cloudflare authenticates bucket-scoped object tokens through its S3 API.
// https://developers.cloudflare.com/r2/api/tokens/#get-s3-api-credentials-from-an-api-token
export async function r2Client(env, bucket, request = fetch, run = spawnSync) {
  const account = env.CLOUDFLARE_ACCOUNT_ID, token = env.CLOUDFLARE_API_TOKEN;
  if (!/^[a-f0-9]{32}$/.test(account) || !token) throw Error('Missing Cloudflare credentials');
  const owner = token.startsWith('cfat_') ? 'accounts/' + account : 'user';
  const response = await request('https://api.cloudflare.com/client/v4/' + owner + '/tokens/verify', {
    headers: { Authorization: 'Bearer ' + token }, redirect: 'error', signal: AbortSignal.timeout(30000),
  });
  const data = response.ok ? await response.json() : null;
  if (!data?.success || data.result?.status !== 'active' || !/^[a-f0-9]{32}$/.test(data.result.id)) {
    throw Error('Cloudflare token verification failed (HTTP ' + response.status + ')');
  }
  // Only the CLI subprocess gets these credentials. No profiles or files.
  const credentials = {
    PATH: env.PATH, AWS_ACCESS_KEY_ID: data.result.id,
    AWS_SECRET_ACCESS_KEY: createHash('sha256').update(token).digest('hex'),
    AWS_REQUEST_CHECKSUM_CALCULATION: 'when_required', AWS_PAGER: '',
  };
  const endpoint = 'https://' + account + '.r2.cloudflarestorage.com';
  return (operation, ...args) => {
    const result = run('aws', ['s3api', operation, '--endpoint-url', endpoint, '--region', 'auto',
      '--bucket', bucket, '--output', 'json', ...args], {
      env: credentials, encoding: 'utf8', timeout: 120000, maxBuffer: 8 * 1024 * 1024,
    });
    if (result.error) throw result.error;
    if (result.status !== 0) {
      const code = result.stderr?.match(/An error occurred \(([\w.-]+)\)/)?.[1];
      throw Error('R2 ' + operation + ' failed: ' + (code ?? 'AWS CLI exit ' + result.status));
    }
    return JSON.parse(result.stdout || '{}');
  };
}

export function reusablePack(row, data) {
  // Only trust a matching single-part ETag after verifyEdge checks SHA-256.
  if (row?.Size !== data.length) return false;
  return row.ETag?.replace(/^"|"$/g, '').toLowerCase() === createHash('md5').update(data).digest('hex');
}

export async function uploadPacks(packs, s3, read = readFile) {
  const { Contents = [] } = s3('list-objects-v2');
  const existing = new Map(Contents.map(row => [row.Key, row]));
  let uploaded = 0;
  for (const { name } of packs) {
    const file = '.cache/edge/packs/' + name;
    const bytes = await read(file);
    if (reusablePack(existing.get(name), bytes)) continue;
    const md5 = createHash('md5').update(bytes).digest('base64');
    const { ETag } = s3('put-object', '--key', name, '--body', file, '--content-md5', md5,
      '--content-type', 'application/octet-stream');
    if (!reusablePack({ Size: bytes.length, ETag }, bytes)) throw Error('Unconfirmed R2 upload: ' + name);
    uploaded++;
  }
  return uploaded;
}

export async function uploadEdge(mode, beforeSwitch) {
  checkRelease(process.env);
  const { packs, bucket } = await verifyEdge(mode);
  const uploaded = await uploadPacks(packs, await r2Client(process.env, bucket));
  console.log('Uploaded', uploaded, 'of', packs.length, 'verified packs.');
  await beforeSwitch();
  const message = 'Virtual Life ' + process.env.VERIFIED_RELEASE_SHA + ' CI ' + process.env.CI_RUN;
  cf(['deploy', '--prebuilt', '--mode', mode, '--message', message]);
}

if (import.meta.main) {
  throw Error('Use the deploy workflow for verified CI candidates.');
}
