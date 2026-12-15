import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';

const json=async file=>JSON.parse(await readFile(file,'utf8'));

import {models,scenes,gltf} from './blender/catalog.mjs';
import {reconstruct} from './blender/reconstruct.mjs';

test('plate reconstruction preserves solid UI strips and RGB channel order',()=>{
  for(const style of ['line','portrait','scene','map']){
    for(const [w,h] of [[1,1],[1,27],[32,1],[7,9]]){
      const swatch = Buffer.from([251,91,37]);
      const image = Buffer.alloc(w*h*3,swatch);
      assert.deepEqual(reconstruct(image,w,h,style),Buffer.alloc(12*w*h,swatch));
    }
  }
});

test('colour plates suppress checkerboard dither while retaining the contour',()=>{
  const w=32,h=16;
  const pixels=Buffer.alloc(w*h*3);
  for(let y=0;y<h;y++) for(let x=0;x<w;x++){
    const i=3*(y*w+x);
    pixels.fill((x<16?50:200)+((x+y)%2?20:-20),i,i+3);
  }
  for(const style of ['map','scene']){
    const out=reconstruct(pixels,w,h,style);
    const channel=x=>out[3*(2*w*16+x)];
    assert.ok(Math.abs(channel(12)-channel(14))<12);
    assert.ok(channel(30)<80 && channel(33)>170);
    assert.ok(channel(31)<channel(32));
    assert.ok(Math.abs(out.reduce((n,v)=>n+v,0)/out.length-125)<2);
  }
});

test('the 2x filter does not move or erase a thin line',()=>{
  const w=17,h=9;
  const pixels=Buffer.alloc(w*h*3,255);
  for(let y=0;y<h;y++){
    const i=(y*w+8)*3;
    pixels.fill(0,i,i+3);
  }
  for(const style of ['line','portrait','scene','map']){
    const out=reconstruct(pixels,w,h,style);
    const luma=x=>out[(w*2*9+x)*3];
    assert.equal(luma(16),luma(17));
    assert.ok(luma(16)<85 && luma(15)>180);
    assert.equal(luma(15),luma(18));
  }
});

test('style plates point at the corresponding original scene and all tile sources',async()=>{
  const sources=await json('artwork/hd/index.json');
  const original=await json('assets/manifest.json');
  const layouts=scenes();
  assert.equal(new Set(layouts.map(s=>s.id)).size,196);
  for(const {source,id} of layouts){
    assert.equal(sources[source],original.resources[source].sha256.slice(0,20)+'.webp');
    if(id.includes('/'))assert.equal(source.split('/').at(-1),id.split('/')[1]);
  }
  for(const map of (await json('assets/catalog/maps.json')).maps){
    assert.equal(layouts.find(s=>s.id===map.id).cells.length,map.chips.length);
    for(const {resourceId} of map.backgroundTiles)assert.ok(sources[resourceId]);
  }
});

test('both Blender detail levels have UVs, colours and matching rig and event nodes',async()=>{
  const reference=await json('artwork/reference/index.json');
  assert.equal(reference.actors.length,58);
  assert.equal(reference.spirits.length,40);
  assert.equal(reference.monsters.length,15);
  for(const name of models){
    const load=async suffix=>gltf(await readFile('artwork/exported/'+name+suffix+'.glb'));
    const full=await load(''), mobile=await load('.mobile');
    assert.deepEqual(full.nodes.map(n=>n.name),mobile.nodes.map(n=>n.name));
    const faces=doc=>doc.meshes.flatMap(m=>m.primitives).reduce((n,p)=>n+doc.accessors[p.indices].count/3,0);
    assert.ok(faces(mobile)<=faces(full));
    if(full.skins){
      assert.equal(full.skins[0].joints.length,6);
      assert.ok(full.animations[0].channels.length>=6);
      assert.equal(mobile.skins[0].joints.length,6);
      assert.ok(faces(mobile)<faces(full));
    }
  }
});

test('the browser adapter verifies style objects and only decodes approved formats',async()=>{
  const source=await readFile('web/platform.js','utf8');
  const start=source.indexOf('async styleAsset(');
  const end=source.indexOf('async init(',start);
  assert.ok(start>0&&end>start);
  const decoder=source.slice(start,end);
  assert.match(decoder,/await bank\.bytes/);
  assert.match(decoder,/new VerifiedAssets/);
  assert.ok(decoder.indexOf('await bank.bytes')<decoder.indexOf('createImageBitmap'));
  assert.doesNotMatch(source,/viewportCanvas\.getContext|\.putImageData\(/);
});
