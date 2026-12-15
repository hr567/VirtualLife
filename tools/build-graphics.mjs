import { mkdir, readFile, writeFile } from 'node:fs/promises';
import { createHash } from 'node:crypto';
import { execFile } from 'node:child_process';
import { promisify } from 'node:util';
import { gzipSync } from 'node:zlib';
import path from 'node:path';
import { pathToFileURL } from 'node:url';
import sharp from 'sharp';

async function paint([file, columns=1, rows=1, index=0]) {
  const image=sharp('artwork/'+file+'.png');
  const {width,height}=await image.metadata();
  const cut=columns>1?3:0;
  return image.extract({
    left:Math.round(index%columns*width/columns)+cut,
    top:Math.round(Math.floor(index/columns)*height/rows)+cut,
    width:Math.floor(width/columns)-cut*2,height:Math.floor(height/rows)-cut*2,
  }).webp({quality:95}).toBuffer();
}

export async function buildGraphics(destination) {
  const dir='.cache/authoring';
  await promisify(execFile)('cargo',['run','--locked','--quiet','-p','virtual-life-artwork','--',dir]);
  const scenes=JSON.parse(await readFile(dir+'/scenes.json','utf8'));
  const manifest = {version:2, objects:[], resources:{}};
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
  await store('kit',await readFile(dir+'/kit.glb'),'glb');
  await store('font',gzipSync(await readFile(dir+'/glyphs.mask'),{level:9}),'mask');
  await store('art/props',await sharp('artwork/keepsakes.svg').webp({lossless:true}).toBuffer(),'webp');
  const catalog=JSON.parse(await readFile('artwork/catalog.json','utf8'));
  const paintings=new Map();
  for(const [id,scene] of Object.entries(scenes)){
    await store('map/'+id, Buffer.from(JSON.stringify(scene)),'json');
    const source = id.startsWith('battle-')?['arenas',3,3,Number(id.slice(7))]:
      id.includes('/')?['places',3,4,scene.place%12]:catalog[id];
    if(!source)throw new Error('Missing painting for '+id);
    const key=source.join('/');
    if(!paintings.has(key))paintings.set(key,await paint(source));
    await store('art/'+id,paintings.get(key),'webp');
  }
  await writeFile(path.join(destination,'manifest.json'),JSON.stringify(manifest));
}

if (process.argv[1] && import.meta.url===pathToFileURL(process.argv[1]).href) await buildGraphics('.cache/styles');
