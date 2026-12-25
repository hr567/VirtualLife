import {createHash} from 'node:crypto';
import {readFile,readdir,stat} from 'node:fs/promises';
import {join} from 'node:path';
import {pathToFileURL} from 'node:url';
import {serveObject} from '../../frontend/edge/objects.js';
import {localPath} from './verify-assets.mjs';

const sha=bytes=>createHash('sha256').update(bytes).digest('hex');
const json=async file=>JSON.parse(await readFile(file,'utf8'));
export function verifyTarget(config,mode){
  if(!['preview','release'].includes(mode)) throw new Error('Unknown deployment mode');
  const release=mode==='release';
  const name=release?'virtual-life':'virtual-life-preview';
  const domains=config.domains??[];
  if(config.name!==name || config.env?.ART?.name!==name+'-assets'
    || (release ? domains.length!==1 || domains[0]!=='virtual-life.app' : domains.length!==0)
    || config.workersDev!==!release || config.previewUrls!==!release) {
    throw new Error('Unexpected Worker, hostname or bucket for '+mode);
  }
}
export async function verifyEdge(mode='preview'){
  const root='.cache/edge', worker='.cloudflare/output/v1/workers/default';
  const {packs,staticRoot}=await json(root+'/build.json');
  const index=await json(root+'/objects.json');
  const config=await json(worker+'/worker.config.json');
  if ((await json('.cloudflare/output/v1/config.json')).buildContext?.mode !== mode) {
    throw new Error('Unexpected prebuilt Worker mode');
  }
  verifyTarget(config,mode);
  const files=await readdir(worker+'/assets',{recursive:true,withFileTypes:true});
  for(const file of files) if(file.isFile() && (await stat(join(file.parentPath,file.name))).size>25*1024*1024) {
    throw new Error('Oversized static asset '+file.name);
  }
  for(const name of await readdir(staticRoot,{recursive:true})) {
    const file=join(staticRoot,name);
    if((await stat(file)).isFile() && !(await readFile(file)).equals(await readFile(join(worker,'assets',name)))) {
      throw new Error('Client asset changed after packaging '+name);
    }
  }
  const expected=new Map();
  for(const manifest of ['assets/manifest.json','assets/styles/manifest.json']){
    for(const {path,sha256} of (await json('dist/'+manifest)).objects) expected.set(path,sha256);
  }
  for(const name of await json('dist/shell-files.json')) if(name.endsWith('.wasm')) {
    expected.set(name,sha(await readFile(localPath('dist',name))));
  }
  const count=expected.size;
  for(const {name,bytes} of packs){
    const data=await readFile(localPath(root+'/packs',name));
    if(data.length!==bytes || sha(data)+'.pack'!==name) throw new Error('Bad pack '+name);
    // Exercise the same relative byte addressing as the Worker on every key.
    const bucket={get(key,{range:{offset,length}}){
      if(key!==name) throw new Error('Invalid pack reference');
      return {body:data.subarray(offset,offset+length)};
    }};
    for(const [path,item] of Object.entries(index)) if(item.pack===name){
      const response=await serveObject(new Request('https://preview.invalid/'+path),bucket,item);
      if(!response.ok || sha(new Uint8Array(await response.arrayBuffer()))!==expected.get(path)) {
        throw new Error('Object differs from source '+path);
      }
      expected.delete(path);
    }
  }
  if(expected.size) throw new Error('Missing objects '+expected.size);
  console.log('Verified '+count+' object responses in '+packs.length+' packs');
  return {packs,bucket:config.env.ART.name};
}
if(process.argv[1] && import.meta.url===pathToFileURL(process.argv[1]).href) {
  await verifyEdge(process.argv.includes('--release')?'release':'preview');
}
