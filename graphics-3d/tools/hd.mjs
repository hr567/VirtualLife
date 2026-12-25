// Build the immutable 2x colour plates from decoded game art, never from a screen capture.
// Filter the whole map before cutting it back into the engine's resident tile grid.
import {reconstruct} from './reconstruct.mjs';
import sharp from 'sharp';
import {readFileSync,writeFileSync} from 'node:fs';
const dir='.cache/references/', out='graphics-3d/assets/hd/';
const load=file=>JSON.parse(readFileSync(file,'utf8'));
const refs=load(dir+'index.json'), index={};
const seen=new Set();
sharp.cache(false);
async function refine(image,w,h,style){
 const raw=await image.removeAlpha().raw().toBuffer();
 return sharp(reconstruct(raw,w,h,style),{raw:{width:w*2,height:h*2,channels:3}});
}
async function save(id,image){
 const {hash,w,h}=refs[id];
 const file=hash.slice(0,20)+'.webp';
 index[id]=file;
 if(seen.has(hash))return;
 seen.add(hash);
 await image.webp(w*h<4096?{lossless:true}:{quality:w*h>=90000?83:94,smartSubsample:true,effort:3}).toFile(out+file);
}
for(const {id,dimensions:{width,height},backgroundTiles} of load('framework/data/catalog/maps.json').maps){
 const full=await refine(sharp(dir+id+'.png'),width,height,'map');
 const plate=await full.raw().toBuffer();
 for(const {resourceId,x,y,width:w,height:h} of backgroundTiles){
   await save(resourceId,sharp(plate,{raw:{width:2*width,height:2*height,channels:3}})
     .extract({left:2*x,top:2*y,width:2*w,height:2*h}));
 }
 console.log(id,seen.size);
}
const todo=Object.keys(refs).filter(k=>k.endsWith('.bmp')&&refs[k].w<=2048&&refs[k].h<=2048);
await Promise.all(Array.from({length:4},async()=>{
 while(todo.length){
   const id=todo.pop(),{hash,w,h}=refs[id];
   if(seen.has(hash)){index[id]=hash.slice(0,20)+'.webp';continue;}
   const source=sharp(readFileSync(dir+hash+'.rgba'),{raw:{width:w,height:h,channels:4}});
   await save(id,await refine(source,w,h,w>=256&&h>=200?'scene':w*h>=9000?'portrait':'line'));
 }
}));
writeFileSync(out+'index.json',JSON.stringify(Object.fromEntries(Object.entries(index).sort()),null,2)+'\n');
console.log(Object.keys(index).length,'sources',seen.size,'plates');
