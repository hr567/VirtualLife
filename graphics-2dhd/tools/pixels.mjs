// Pixel cutouts for the world and HUD. Edit the silhouettes and palette ramps here.
import {readFileSync as read,mkdirSync,writeFileSync} from 'node:fs';
import sharp from 'sharp';
import {drawCutouts} from './cutouts.mjs';

import {drawFigure} from './figures.mjs';

// The last 64 rows reserve space for live palette-mapped action sprites.
const width=3840,height=4064;
const data=Buffer.alloc(width*height*4);
const ref=JSON.parse(read('frontend/client/artwork/reference/index.json','utf8'));
const ink=0x211c30;
const rgb=(r,g,b)=>[r,g,b].reduce((v,q)=>v*256+Math.max(0,Math.min(255,Math.round(q))),0);
const tone=(c,m)=>rgb((c>>16)*m,(c>>8&255)*m,(c&255)*m+Math.max(0,1-m)*36);
function pixel(x,y,c){
 if(x>=0&&y>=0&&x<width&&y<height) data.writeUInt32BE(c*256+255,4*(y*width+x));
}
function outline(X,Y,w,h){
 const border=[];
 for(let y=1;y<h-1;y++)for(let x=1;x<w-1;x++){
  const i=(Y+y)*width+X+x;
  if(!data[i*4+3]&&[1,-1,width,-width].some(n=>data[(i+n)*4+3]))border.push(i);
 }
 for(const i of border)data.writeUInt32BE(ink*256+255,i*4);
}
for(const [index,id] of ref.actors.entries())for(let key=0;key<96;key++)drawFigure(pixel,id,index,key);
const creatures=[...ref.spirits,...ref.monsters.sort(),'install/endfight/xma01.flc'];
// Action lengths differ by job, sex and skill. Do not wrap an impact pose
// three times when a long source clip is played once.
const manifest=JSON.parse(read('framework/data/manifest.json','utf8'));
const byHash=new Map(manifest.objects.map(o=>[o.sha256,o.path]));
const clips={};
for(const [id,{sha256}] of Object.entries(manifest.resources)){
 if(!id.endsWith('.flc')||!id.includes('/n222/character/')&&!id.includes('/charani/')&&!creatures.includes(id))continue;
 const name=id.split('/').at(-1).slice(0,-4);
 clips[name]=read(byHash.get(sha256)).readUInt16LE(6);
}
writeFileSync('graphics-2dhd/assets/stages/clips.json',JSON.stringify(clips,null,2)+'\n');
for(const [i,path] of creatures.entries()){
 const sheet=read('.cache/hd2d/'+path.split('/').at(-1)+'.rgba');
 const boss=path.endsWith('xma01.flc'),side=boss?128:64;
 const count=boss?12:16;
 if(sheet.length!==count*side*side*4)throw Error('Run the cast example to rebuild '+path);
 for(let k=0;k<count;k++){
  const n=i*16+k,X=boss?k*128:(n%60)*64,Y=boss?3872:2784+Math.floor(n/60)*64;
  for(let y=0;y<side;y++)for(let x=0;x<side;x++){
   const p=((k*side+y)*side+x)*4;
   if(!sheet[p+3])continue;
   if(![4,-4,side*4,-side*4].some(delta=>sheet[p+delta+3]))continue;
   const [r,g,b]=sheet.subarray(p,p+3);
   const ramp=v=>Math.round(v/16)*16;
   const upper=!sheet[p-1]||!sheet[p-side*4+3];
   const lower=!sheet[p+7]||!sheet[p+side*4+3];
   const gain=lower?.72:1.06;
   pixel(X+x,Y+y,rgb(ramp(r*gain)+(upper?36:3),ramp(g*gain)+(upper?25:1),ramp(b*gain)+(lower?16:9)));
  }
  outline(X,Y,side,side);
 }
}
// Material channels store albedo variation, micro-height, roughness, emission.
// Keep the RGBA transport opaque to avoid premultiplication loss in WebKit.
let state=16;
const rand=()=>((state=Math.imul(1664525,state)+1013904223>>>0)/2**32);
for(let k=0;k<8;k++)for(let y=0;y<64;y++)for(let x=0;x<64;x++){
 const row=y>>3,u=(x+(row%2)*8)%16,v=y%8;
 const angle=2*Math.PI/64, a=x*angle,b=y*angle;
 const grain=Math.sin(9*b+1.3*Math.sin(a*2)+.3*Math.cos(b*5));
 const brick=u===0||v===0?-.32:v===1||u===1?.14:v===7||u===15?-.09:
  Math.sin(row*13+Math.floor((x+row%2*8)%64/16)*23)*.063;
 // Interlocking clusters of leaves. Wrap at both edges of the tile.
 const crown=(cx,cy)=>Math.sin(cx*angle*6+1.55*Math.sin(cy*angle*3))+Math.cos(cy*angle*9+Math.sin(cx*angle*4));
 const leaves=crown(x,y), tips=crown(x+1,y+1)-leaves;
 const pattern=[.02*Math.sin(a*4+b*2),x%8===0||v===0?-.13:u===1||v===1?.054:0,
  Math.sin(4*a+Math.cos(3*b))*.055, Math.sin(a*2)*.042,brick,
  v===0?-.31:v===1?.1:grain*.063,
  Math.floor(leaves*1.65)*.043+(tips>.7?.12:tips<-.7?-.05:0),
  (x+y)%32<3?.1:0][k];
 const value=200+pattern*166+rand()*11;
 pixel(k*64+x,3744+y,rgb(value,128+pattern*125+rand()*6,[185,220,145,62,218,169,204,31][k]));
 pixel(k*64+x,3808+y,rgb(k===7?255:0,215+pattern*87,0));
}
drawCutouts(pixel,outline,tone,3744);
const texture=sharp(data,{raw:{width,height,channels:4}});
mkdirSync('output/frames',{recursive:true});
await texture.clone().webp({lossless:true,effort:5}).toFile('graphics-2dhd/assets/stages/pixels.webp');
const poses=[];
for(let i=0;i<58;i++)for(const k of [48,30,59,68,85]){

 const sample=Buffer.alloc(40*48*4);
 for(let row=0;row<48;row++){
   const start=((i*48+row)*width+k*40)*4;
   data.copy(sample,row*160,start,start+160);
 }
 poses.push({input:sample,raw:{width:40,height:48,channels:4},
 left:i%5*210+[48,30,59,68,85].indexOf(k)*40,top:Math.floor(i/5)*51});
}
await sharp({create:{width:1050,height:612,channels:3,background:'#425364'}}).composite(poses).png().toFile('output/frames/cast.png');
