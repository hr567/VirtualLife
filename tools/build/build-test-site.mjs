// Test-only deterministic input/time support is built into a separate artifact.
import { spawnSync } from 'node:child_process';
import { verifyAssets } from '../validation/verify-assets.mjs';
const env = { ...process.env, VIRTUAL_LIFE_TEST_API: '1' };
for (const [file, ...args] of [
  ['tools/build/build-wasm.mjs'],
  ...(process.argv.includes('--source-checked') ? [] : [
    ['node_modules/typescript/bin/tsc', '--noEmit'],
    ['node_modules/typescript/bin/tsc', '-p', 'tsconfig.runtime.json'],
  ]),
  ['node_modules/vite/bin/vite.js', 'build'],
]) {
  const result = spawnSync(process.execPath, [file, ...args], { stdio: 'inherit', env });
  if (result.error) throw result.error;
  if (result.status !== 0) process.exit(result.status ?? 1);
}
await verifyAssets(env.TEST_SITE_ROOT ?? 'output/test-site', { published: true, cloud: true });
