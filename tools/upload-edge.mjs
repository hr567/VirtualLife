// Upload immutable R2 objects before switching traffic to a verified Worker.
// The CI preview path must never be able to consume a release build.
import { spawnSync } from 'node:child_process';
import { verifyEdge } from './verify-edge.mjs';
function cf(...args) {
  const result=spawnSync(process.execPath,['node_modules/cf/bin/cf',...args],{stdio:'inherit'});
  if(result.error) throw result.error;
  if(result.status!==0) process.exit(result.status??1);
}
const mode=process.argv.includes('--release')?'release':'preview';
const {packs,bucket}=await verifyEdge(mode);
for(const {name} of packs){
  cf('r2','objects','put',name,'--bucket-name',bucket,'--file','.cache/edge/packs/'+name,
    '--content-type','application/octet-stream');
}
cf('deploy','--prebuilt','--mode',mode);
