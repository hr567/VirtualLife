import { spawnSync } from 'node:child_process';
import { packEdge } from './pack-edge.mjs';
import { verifyEdge } from './verify-edge.mjs';

const env={...process.env,VIRTUAL_LIFE_TEST_API:'0',VIRTUAL_LIFE_CLOUDFLARE:'1'};
const mode=process.argv.includes('--release')?'release':'preview';
function run(...args) {
  const result=spawnSync(process.execPath,args,{stdio:'inherit',env});
  if(result.error) throw result.error;
  if(result.status!==0) process.exit(result.status??1);
}

run('tools/build-wasm.mjs');
run('node_modules/typescript/bin/tsc','--noEmit');
run('node_modules/typescript/bin/tsc','-p','tsconfig.runtime.json');
run('node_modules/vite/bin/vite.js','build');
await packEdge();
run('node_modules/vite/bin/vite.js','build','--config','vite.edge.config.ts','--mode',mode);
await verifyEdge(mode);
run('node_modules/cf/bin/cf','deploy','--prebuilt','--dry-run','--mode',mode);
