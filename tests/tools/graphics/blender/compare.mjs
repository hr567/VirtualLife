// Optional local comparison. Keep the baseline separate from game resources.
import {readFileSync, writeFileSync, existsSync, mkdirSync, copyFileSync} from 'node:fs';
import {createHash} from 'node:crypto';
import {gunzipSync} from 'node:zlib';
import {join} from 'node:path';
import assert from 'node:assert/strict';
import sharp from 'sharp';
import {models, gltf} from '../../../../frontend/client/artwork/tools/catalog.mjs';

const dir='output/style-review', baseline=process.argv[2]??'.cache/pre-polish';
const app=process.argv[3]??'output/test-site';
const read=file=>JSON.parse(readFileSync(file,'utf8'));
const source=read('.cache/references/index.json');
const project=read(dir+'/inventory.json');
const plates=read('graphics-3d/assets/hd/index.json');
const styles=read(join(app,'assets/styles/manifest.json'));
const digest=b=>createHash('sha256').update(b).digest('hex');
const objects=new Map(styles.objects.map(o=>[o.sha256,o.path]));
const items=[];
const ledger={models:[],plates:[]};
const dirs=['before/meshes','before/hd'];
for(const folder of dirs)mkdirSync(join(dir,folder),{recursive:true});

function compare(file) {
  const path=join(baseline,'graphics-3d/assets',file);
  const previous=existsSync(path)?readFileSync(path):null;
  const latest=readFileSync(join('graphics-3d/assets',file));
  const before=previous?digest(previous):null, after=digest(latest);
  return {file,before,after,changed:before!==after,bytes:latest.length};
}

for(const name of models){
  const item=project.inventory.find(r=>r.name===name);
  const files=['','.mobile'].map(suffix=>{
    const id=name+suffix;
    const file='exported/'+id+'.glb';
    const location=objects.get(styles.resources['model/'+id].sha256);
    const model=gunzipSync(readFileSync(join(app,location)));
    const doc=gltf(model);
    const result=compare(file);
    assert.equal(digest(model),result.after,id+' in build differs from export');
    const faces=doc.meshes.flatMap(m=>m.primitives).reduce((n,p)=>n+doc.accessors[p.indices].count/3,0);
    assert.equal(faces,suffix?item.mobileTriangles:item.triangles,'Stale inventory for '+name);
    return result;
  });
  const blend=compare('blender/'+item.source);
  ledger.models.push({name,blend,files});
  const group=item.source.split('/')[0];
  const image=(item.joints?'meshes/':'sets/')+name+'.png';
  if(item.joints && blend.before) copyFileSync(join(baseline,dir,image),join(dir,'before',image));
  for(const path of blend.before?[image,'before/'+image]:[image])assert.ok(existsSync(join(dir,path)),path);
  items.push({name,group,before:blend.before?'before/'+image:null,after:image,
    note:(blend.before?'':'新增模型 · ')+item.triangles+' / '+item.mobileTriangles+' 三角形 · '+(item.joints?'正面、斜面、侧面、背面和关节线框':'按独立网格展示，每格单独缩放'),
    source:'../../graphics-3d/assets/blender/'+item.source,preview:item.joints?'models/'+name+'.png':null});
}

const unique=new Map();
for(const [id,file] of Object.entries(plates)){
  if(!unique.has(file))unique.set(file,[]);
  unique.get(file).push(id);
}
sharp.cache(false);
for(const [file,ids] of unique){
  const result=compare('hd/'+file);
  const path='graphics-3d/assets/hd/'+file;
  const {width,height}=await sharp(path).metadata();
  for(const id of ids){
    const {w,h}=source[id];
    assert.equal(width,2*w,id);
    assert.equal(height,2*h,id);
    assert.equal(styles.resources['art/'+id].sha256,result.after,id+' in build differs from WebP');
  }
  ledger.plates.push({...result,ids,width,height});
  copyFileSync(join(baseline,path),join(dir,'before/hd',file));
  const id=ids[0];
  const group=id.includes('/map/')?'map':width>=512&&height>=400?'scene':width*height>=36000?'portrait':'line';
  items.push({name:id,group,before:'before/hd/'+file,after:'../../'+path,
    note:width+' × '+height+' · '+(result.changed?'已重建':'像素保持不变')+' · '+ids.length+' 个资源名',
    search:ids.join(' ')+' '+file});
}
const changed=count=>count.filter(e=>e.changed).length;
const stats={projects:changed(ledger.models.map(m=>m.blend)),exports:changed(ledger.models.flatMap(m=>m.files)),
  images:changed(ledger.plates),all:unique.size,aliases:Object.keys(plates).length};
writeFileSync(dir+'/refinement.json',JSON.stringify({stats,...ledger},null,2));
const html=readFileSync('tests/tools/graphics/blender/compare.html','utf8')
  .replace('/* DATA */',()=>JSON.stringify({stats,items}).replaceAll('<','\\u003c'));
writeFileSync(dir+'/compare.html',html);
console.log(stats);
