import { createHash } from 'node:crypto';
import { cp, mkdir, readFile, writeFile, readdir } from 'node:fs/promises';
import { join, extname, relative as relativePath } from 'node:path';
import { verifyAssets } from '../validation/verify-assets.mjs';
import { pathToFileURL } from 'node:url';

const sha = bytes => createHash('sha256').update(bytes).digest('hex');
const types = {'.wasm':'application/wasm','.wav':'audio/wav','.webm':'video/webm','.webp':'image/webp',
  '.gz':'application/gzip','.glb':'model/gltf-binary','.json':'application/json','.bmp':'image/bmp','.avi':'video/x-msvideo'};
export async function packEdge() {
  const root='.cache/edge', dir=join(root,'static');
  const shell=JSON.parse(await readFile('dist/shell-files.json','utf8'));
  if (!(await readFile('dist/index.html','utf8')).includes('src="/assets/')) throw new Error('Expected a root-relative production build');
  const main=shell.find(file=>file.endsWith('.wasm'));
  if (!main) throw new Error('Missing WASM');
  const source=await readFile(join('dist',main));
  if (source.includes('testInspection') || source.includes('testInput')) throw new Error('Test WASM cannot be deployed');
  await verifyAssets('dist',{published:true,cloud:true});
  const objects={}, packs=[];
  await mkdir(join(root,'packs'),{recursive:true});
  // copy only public client files to a fresh content-specific directory
  const staticRoot=join(dir,sha(await readFile('dist/sw.js')).slice(0,16));
  for(const file of await readdir('dist',{recursive:true,withFileTypes:true})){
    if(!file.isFile()) continue;
    const relative=relativePath('dist',join(file.parentPath,file.name)).replaceAll('\\','/');
    if(relative===main || /^assets\/(game|styles)\/objects\//.test(relative)) continue;
    await cp(join('dist',relative),join(staticRoot,relative));
  }
  async function pack(entries) {
    const parts=[];
    let offset=0;
    for(const entry of entries) {
      const bytes=await readFile(join('dist',entry.path));
      if(sha(bytes)!==entry.sha256 || bytes.length!==entry.bytes) throw new Error('Corrupt object '+entry.path);
      objects[entry.path]={start:offset,length:bytes.length,hash:entry.sha256,
        type:types[extname(entry.path)]??'application/octet-stream'};
      parts.push(bytes); offset+=bytes.length;
    }
    const buffer=Buffer.concat(parts);
    const name=sha(buffer)+'.pack';
    await writeFile(join(root,'packs',name),buffer);
    for(const entry of entries) objects[entry.path].pack=name;
    packs.push({name,bytes:buffer.length});
  }
  await pack([{path:main,sha256:sha(source),bytes:source.length}]);
  for(const file of ['assets/manifest.json','assets/styles/manifest.json']){
    const {objects:rows}=JSON.parse(await readFile('dist/'+file,'utf8'));
    // Group disc bytes by hash prefix. Art updates never invalidate the disc.
    const buckets=new Map();
    for(const row of rows){
      const key=row.bytes>8*1024*1024 ? row.sha256 : row.sha256[0];
      if(!buckets.has(key)) buckets.set(key,[]);
      buckets.get(key).push(row);
    }
    for(const group of buckets.values()){
      let batch=[],size=0;
      for(const row of group){
        if(batch.length && size+row.bytes>64*1024*1024){await pack(batch);batch=[];size=0;}
        batch.push(row); size+=row.bytes;
      }
      if(batch.length) await pack(batch);
    }
  }
  await writeFile(join(root,'objects.json'),JSON.stringify(objects));
  await writeFile(join(root,'build.json'),JSON.stringify({staticRoot,packs}));
  console.log('R2:',packs.length,'immutable packs;',Object.keys(objects).length,'logical objects');
}
if (process.argv[1] && import.meta.url===pathToFileURL(process.argv[1]).href) await packEdge();
