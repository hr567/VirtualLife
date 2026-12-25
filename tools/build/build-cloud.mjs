import { spawnSync } from 'node:child_process';
import { cp, rm } from 'node:fs/promises';
import { packEdge } from '../deployment/pack-edge.mjs';
import { verifyEdge } from '../validation/verify-edge.mjs';

const env={...process.env,VIRTUAL_LIFE_TEST_API:'0',VIRTUAL_LIFE_CLOUDFLARE:'1'};
const candidate=process.argv.includes('--candidate');
const modes=candidate ? ['preview','release'] : [process.argv.includes('--release')?'release':'preview'];
function run(...args) {
  const result=spawnSync(process.execPath,args,{stdio:'inherit',env});
  if(result.error) throw result.error;
  if(result.status!==0) process.exit(result.status??1);
}

run('tools/build/build-wasm.mjs');
if (!process.argv.includes('--source-checked')) {
  run('node_modules/typescript/bin/tsc','--noEmit');
  run('node_modules/typescript/bin/tsc','-p','tsconfig.runtime.json');
}
run('node_modules/vite/bin/vite.js','build');
await packEdge();
// Only the Worker target differs. Both targets consume the same dist and pack index.
for (const mode of modes) {
  run('node_modules/vite/bin/vite.js','build','--config','vite.edge.config.ts','--mode',mode);
  await verifyEdge(mode);
  run('node_modules/cf/bin/cf','deploy','--prebuilt','--dry-run','--mode',mode);
  if (candidate) {
    const destination = '.cache/ci/workers/' + mode;
    await rm(destination, { recursive: true, force: true });
    await cp('.cloudflare/output', destination, { recursive: true });
  }
}
