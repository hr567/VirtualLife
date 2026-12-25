import { mkdir, readFile, writeFile } from 'node:fs/promises';
import { createHash } from 'node:crypto';
import { execFile } from 'node:child_process';
import { promisify } from 'node:util';
import { gzipSync } from 'node:zlib';
import path from 'node:path';
import { pathToFileURL } from 'node:url';
import sharp from 'sharp';

import {scenes,models} from '../../frontend/client/artwork/tools/catalog.mjs';
import {environments,shot} from '../../graphics-2dhd/tools/hd2d.mjs';

export async function buildGraphics(destination) {
  const dir='.cache/authoring';
  await promisify(execFile)('cargo',['run','--locked','--quiet','-p','virtual-life-artwork','--',dir]);
  const manifest = {version:4, objects:[], resources:{}};
  const seen=new Set();
  async function store(id,bytes,format) {
    const sha256=createHash('sha256').update(bytes).digest('hex');
    const file='objects/'+sha256.slice(0,2)+'/'+sha256+'.'+format;
    if (!seen.has(sha256)) {
      seen.add(sha256);
      await mkdir(path.join(destination,path.dirname(file)),{recursive:true});
      await writeFile(path.join(destination,file),bytes);
      manifest.objects.push({path:'assets/styles/'+file,bytes:bytes.length,sha256});
    }
    manifest.resources[id]={sha256};
  }
  await store('font',gzipSync(await readFile(dir+'/glyphs.mask'),{level:9}),'mask');
  await store('art/satin',await sharp('graphics-3d/assets/textures/satin.png').webp({lossless:true}).toBuffer(),'webp');
  const plates=JSON.parse(await readFile('graphics-3d/assets/hd/index.json','utf8'));
  for(const [id,file] of Object.entries(plates)){
    await store('art/'+id,await readFile('graphics-3d/assets/hd/'+file),'webp');
  }
  // The map overview uses install/ paths. Alias by verified source hash only.
  const originals=JSON.parse(await readFile('framework/data/manifest.json','utf8')).resources;
  for(const [id,record] of Object.entries(originals)){
    if(!id.startsWith('install/map/'))continue;
    const source=id.replace('install/','cd/data/');
    if(plates[source] && originals[source].sha256===record.sha256)
      manifest.resources['art/'+id]=manifest.resources['art/'+source];
  }
  for(const model of models)for(const suffix of ['','.mobile']){
    const id=model+suffix;
    await store('model/'+id,gzipSync(await readFile('graphics-3d/assets/exported/'+id+'.glb'),{level:6}),'glb.gz');
  }
  await store('art/hd2d/pixels',await readFile('graphics-2dhd/assets/stages/pixels.webp'),'webp');
  for(const name of environments)for(const suffix of ['','.mobile']){
    const key=name+suffix;
    await store('model/hd2d/'+key,gzipSync(await readFile('graphics-2dhd/assets/stages/'+key+'.glb'),{level:6}),'glb.gz');
  }
  for(const scene of scenes()){
    await store('map/'+scene.id,Buffer.from(JSON.stringify({...scene,hd:shot(scene)})),'json');
  }
  await writeFile(path.join(destination,'manifest.json'),JSON.stringify(manifest));
}

if (process.argv[1] && import.meta.url===pathToFileURL(process.argv[1]).href) await buildGraphics('.cache/styles');
