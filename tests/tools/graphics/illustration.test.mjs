import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';

const json=async file=>JSON.parse(await readFile(file,'utf8'));

import {models,scenes,gltf,stage,sets} from '../../../frontend/client/artwork/tools/catalog.mjs';
import {reconstruct} from '../../../graphics-3d/tools/reconstruct.mjs';
import {environments,shot} from '../../../graphics-2dhd/tools/hd2d.mjs';

test('HD-2D stage cues, cast, animation and material pages cover the full scene inventory',async()=>{
  const {actors}=await json('frontend/client/artwork/reference/index.json');
  assert.equal(environments.length,95);
  const cues=scenes().filter(s=>s.id.includes('/')).map(shot);
  assert.equal(cues.length,166);
  for(const cue of cues){
    assert.ok(cue.model.startsWith('set-')&&cue.title&&actors.includes(cue.actor));
    assert.ok(!cue.partner||actors.includes(cue.partner));
      assert.ok(Number.isInteger(cue.prop)&&cue.prop>=0&&cue.prop<=20);
      if(cue.title==='宝石')assert.equal(cue.prop,1);
    assert.deepEqual(cue.keys.map(k=>k[0]),[0,1200,2800]);
    assert.ok(cue.keys.every(k=>k.length===6&&k.every(Number.isFinite)));
  }
  const {default:sharp}=await import('sharp');
  const {data,info}=await sharp('graphics-2dhd/assets/stages/pixels.webp').ensureAlpha().raw().toBuffer({resolveWithObject:true});
  assert.equal(info.width,3840);assert.equal(info.height,4064);
  // An opaque border bleeds into a neighbour's rim light, even when the
  // nearest-neighbour colour sample itself stays inside the cutout.
  for(let row=0;row<58;row++){
    const keys=new Set();
    for(let key=0;key<96;key++){
      const cell=Buffer.alloc(40*48*4);
      for(let y=0;y<48;y++){
        const start=((row*48+y)*info.width+key*40)*4;
        data.copy(cell,y*160,start,start+160);
      }
      const message=actors[row]+' pose '+key;
      for(let y=0;y<48;y++){
        assert.equal(cell[y*160+3]|cell[y*160+159],0,message);
      }
      for(let x=0;x<40;x++){
        assert.equal(cell[x*4+3]|cell[47*160+x*4+3],0,message);
      }
      const stamp=cell.toString('base64');
      // The attack starts and finishes with the same guard.
      assert.equal(keys.has(stamp),key===75,message);
      keys.add(stamp);
    }
  }
  const lengths=await json('graphics-2dhd/assets/stages/clips.json');
  for(const actor of actors)for(const dir of 'abcd'){
    assert.equal(lengths[actor+'w1'+dir],24,actor);
  }
    for(const [n,cols,width,height,offset,left] of [[58*96,96,40,48,0,0],[55*16,60,64,64,2784,0],
        [20,48,32,32,3744,512],[80,48,32,32,3776,512],[16,8,64,64,3744,0],[12,12,128,128,3872,0]]){
    for(let i=0;i<n;i++){
      let ink=0;
      for(let y=0;y<height;y++)for(let x=0;x<width;x++){
          const p=((offset+Math.floor(i/cols)*height+y)*info.width+left+i%cols*width+x)*4;
        if(data[p+3])ink++;
      }
        assert.ok(ink>18,'Empty sprite cell '+offset+' / '+i);
        if(width===64 && offset===3744)assert.equal(ink,4096);
    }
  }
});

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
  const sources=await json('graphics-3d/assets/hd/index.json');
  const original=await json('framework/data/manifest.json');
  const layouts=scenes();
  assert.equal(new Set(layouts.map(s=>s.id)).size,196);
  for(const {source,id} of layouts){
    assert.equal(sources[source],original.resources[source].sha256.slice(0,20)+'.webp');
    if(id.includes('/'))assert.equal(source.split('/').at(-1),id.split('/')[1]);
  }
  for(const map of (await json('framework/data/catalog/maps.json')).maps){
    assert.equal(layouts.find(s=>s.id===map.id).cells.length,map.chips.length);
    for(const {resourceId} of map.backgroundTiles)assert.ok(sources[resourceId]);
  }
});

test('both Blender detail levels have UVs, colours and matching rig and event nodes',async()=>{
  const reference=await json('frontend/client/artwork/reference/index.json');
  assert.equal(reference.actors.length,58);
  assert.equal(reference.spirits.length,40);
  assert.equal(reference.monsters.length,15);
  for(const name of models){
    const load=async suffix=>gltf(await readFile('graphics-3d/assets/exported/'+name+suffix+'.glb'));
    const full=await load(''), mobile=await load('.mobile');
    assert.deepEqual(full.nodes.map(n=>n.name),mobile.nodes.map(n=>n.name));
    const faces=doc=>doc.meshes.flatMap(m=>m.primitives).reduce((n,p)=>n+doc.accessors[p.indices].count/3,0);
    assert.ok(faces(mobile)<=faces(full));
    if(full.skins){
      const bones = reference.actors.includes(name) || name==='skater' ? 10 : 6;
      assert.equal(full.skins[0].joints.length,bones);
      assert.ok(full.animations[0].channels.length>=6);
      assert.equal(mobile.skins[0].joints.length,bones);
      assert.ok(faces(mobile)<faces(full));
    }
  }
});

test('diorama models cover every scene and keep the original map anchors in both LODs',async()=>{
  const layouts=scenes();
  assert.equal(new Set(models).size,models.length);
  for(const layout of layouts) assert.ok(sets.includes(stage(layout)) && stage(layout),layout.id);
  for(const suffix of ['', '.mobile']){
    const read=async name=>gltf(await readFile('graphics-3d/assets/exported/'+name+suffix+'.glb'));
    const toolbar=await read('toolbar');
    assert.deepEqual(toolbar.meshes.map(m=>m.name).sort(),Array.from({length:6},(_,i)=>'control-'+i));
    let count=0;
    for (const scene of layouts.filter(s=>s.cells)){
      const doc=await read(stage(scene));
      const named=prefix=>doc.nodes.filter(n=>doc.meshes[n.mesh]?.name?.startsWith(prefix));
      assert.equal(named('ground-').length,1);
      assert.equal(named('paving').length,1);
      for(const kind of ['tile','badge-']){
        const nodes=named(kind);
        assert.equal(nodes.length,scene.cells.length);
        for(const [x,y] of scene.cells)
          assert.ok(nodes.some(n=>Math.abs(n.translation[0]-x)<.01&&Math.abs(n.translation[2]*.56-y)<.01),scene.id+' '+kind);
      }
      count+=scene.cells.length;
    }
    assert.equal(count,683);
  }
});

test('both map styles preserve the original game-square orientation, scale and palette in both LODs',async()=>{
  // The original game icon (manual 5-5) has dark blocks in three corners
  // and a smaller cross at the upper right. All eight maps use this tile.
  for(const folder of ['graphics-2dhd/assets/stages','graphics-3d/assets/exported']){
    for(const {id} of scenes().filter(s=>s.cells)) for(const suffix of ['','.mobile']){
      const path=folder+'/'+id+suffix+'.glb';
      const file=await readFile(path), doc=gltf(file);
      const mesh=doc.meshes.find(m=>m.name==='badge-game');
      const {POSITION,COLOR_0}=mesh.primitives[0].attributes;
      const pos=doc.accessors[POSITION], color=doc.accessors[COLOR_0];
      const address=(accessor,i,size)=>{
        const view=doc.bufferViews[accessor.bufferView];
        return 28+file.readUInt32LE(12)+(view.byteOffset??0)+(accessor.byteOffset??0)+i*(view.byteStride??size);
      };
      assert.equal(color.componentType,5123); // Normalized linear RGB16 from Blender.
      const corners=new Set(), palette=new Set();
      for(let i=0;i<pos.count;i++){
        const offset=address(pos,i,12);
        if(file.readFloatLE(offset+4)<4)continue; // Skip the diamond below the relief.
        const x=file.readFloatLE(offset), z=file.readFloatLE(offset+8);
        const across=(x+z)*Math.SQRT1_2, down=(z-x)*Math.SQRT1_2;
        assert.ok(Math.max(Math.abs(across),Math.abs(down))<=30,path);
        if(Math.min(Math.abs(across),Math.abs(down))>26)
          corners.add([Math.sign(across),Math.sign(down)].join(','));
        const rgb=[0,2,4].map(c=>file.readUInt16LE(address(color,i,8)+c)/65535);
        palette.add(Buffer.from(rgb.map(v=>Math.round(255*(1.055*v**(1/2.4)-.055)))).toString('hex'));
      }
      assert.deepEqual(corners,new Set(['-1,-1','-1,1','1,1']),path);
      assert.equal(palette.size,4,path);
      assert.ok(palette.has(({park:'ff9cde',study:'ce9cff'})[id]??'c69cff'),path);
    }
  }
});

test('the browser adapter verifies style objects and only decodes approved formats',async()=>{
  const source=await readFile('frontend/src/platform.js','utf8');
  const start=source.indexOf('async styleAsset(');
  const end=source.indexOf('async init(',start);
  assert.ok(start>0&&end>start);
  const decoder=source.slice(start,end);
  assert.match(decoder,/await bank\.bytes/);
  assert.match(decoder,/new VerifiedAssets/);
  assert.ok(decoder.indexOf('await bank.bytes')<decoder.indexOf('createImageBitmap'));
  assert.doesNotMatch(source,/viewportCanvas\.getContext|\.putImageData\(/);
});
