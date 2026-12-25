// Compact review sheets. Keep every original screenshot and its hash alongside these.
import sharp from 'sharp';
import {writeFile,readdir} from 'node:fs/promises';
import path from 'node:path';
import {scenes} from '../../../frontend/client/artwork/tools/catalog.mjs';
import {shot} from '../../../graphics-2dhd/tools/hd2d.mjs';

const dir=process.argv[2]??'output/graphics-review/variants';
const rows=scenes().filter(s=>s.id.includes('/')).map(s=>({id:s.id,title:shot(s).title}));
const files=await readdir(dir);
const report=[];
for(const ending of [false,true]){
 const slots=rows.filter(({id})=>id.startsWith('summary/')===ending);
 const perPage=ending?12:18;
 for(let i=0;i<slots.length;i+=perPage){
  const page=slots.slice(i,i+perPage),tiles=[];
  const cols=ending?3:2,w=ending?108:183,h=ending?150:98;
  const crop=ending?{left:295,top:0,width:345,height:480}:{left:70,top:31,width:500,height:268};
  const order=[];
  for(let j=0;j<page.length;j++){
   const {id,title}=page[j];
   const prefix='2dhd-'+id.replace('/','-').replace(/\.bmp$/i,'');
   const list=['','-1200','-2800'].map(k=>prefix+k+'.png');
   if(!list.every(f=>files.includes(f)))continue;
   order.push(id+' '+title);
   for(const [k,file] of list.entries()){
    const input=await sharp(path.join(dir,file)).extract(crop).resize(w,h,{fit:'fill'}).png().toBuffer();
    tiles.push({input,left:(j%cols)*(3*w+10)+k*w,top:Math.floor(j/cols)*(h+6)});
   }
  }
  if(tiles.length!==page.length*3)continue;
  const name=(ending?'endings-':'events-')+(i/perPage+1)+'.jpg';
  await sharp({create:{width:cols*(3*w+10),height:Math.ceil(page.length/cols)*(h+6),channels:3,background:'#0a1426'}})
   .composite(tiles).jpeg({quality:95,chromaSubsampling:'4:4:4'}).toFile(path.join(dir,name));
  report.push({name,order});
 }
}
await writeFile(path.join(dir,'sheets.json'),JSON.stringify(report,null,2));
console.log(report.reduce((s,r)=>s+r.order.length*3,0),'captured frames arranged in',report.length,'sheets');
const atlas=sharp('graphics-2dhd/assets/stages/pixels.webp').flatten({background:'#354958'});
await atlas.clone().extract({left:0,top:2784,width:3840,height:15*64}).png().toFile(path.join(dir,'..','creatures.png'));
await atlas.clone().extract({left:512,top:3744,width:1536,height:96}).png().toFile(path.join(dir,'..','objects.png'));
await atlas.clone().extract({left:0,top:3872,width:1536,height:128}).png().toFile(path.join(dir,'..','final-actor.png'));
