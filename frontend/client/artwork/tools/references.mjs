// Assemble the game's decoded frames in native coordinates. No external art.
import {copyFileSync,readFileSync,writeFileSync} from 'node:fs';
import sharp from 'sharp';
const dir='.cache/references/';
const load=file=>JSON.parse(readFileSync(file,'utf8'));
const refs=load(dir+'index.json'), rules=load('framework/data/catalog/rules.json');
const actors=[...new Set(rules.characters.directories.map(d=>d.split('/')[1].toLowerCase()))].sort();
export const frame=id=>{
 const {hash,w:width,h:height}=refs[id];
 return sharp(readFileSync(dir+hash+'.rgba'),{raw:{width,height,channels:4}});
};
const mapRecords=[];
for(const map of load('framework/data/catalog/maps.json').maps){
 const {width,height}=map.dimensions;
 const tiles=await Promise.all(map.backgroundTiles.map(async t=>({input:await frame(t.resourceId).png().toBuffer(),left:t.x,top:t.y})));
 const image=await sharp({create:{width,height,channels:3,background:'#111'}}).composite(tiles).png().toBuffer();
 writeFileSync(dir+map.id+'.png',image);
 await sharp(image).resize(width/4,height/4).png().toFile(dir+map.id+'-plan.png');
 mapRecords.push({id:map.id,width,height,tiles:map.backgroundTiles.map(t=>t.resourceId)});
}
const actorId=(name,f)=>'cd/data/charani/'+name+'/'+name+'w1'+f+'.flc';
async function board(name,entries,cols,unit){
 const pieces=[];
 for(const [i,id] of entries.entries()){
   const input=await frame(id).resize(unit-2,unit-2,{fit:'contain',background:'#555c63'}).png().toBuffer();
   pieces.push({input,left:i%cols*unit,top:Math.floor(i/cols)*unit});
 }
 await sharp({create:{width:unit*cols,height:unit*Math.ceil(entries.length/cols),channels:3,background:'#393f44'}}).composite(pieces).png().toFile(dir+name+'.png');
}
const monsters=rules.battle.rendering.enemyActors.map(set=>set[0].resource);
const spirits=Object.keys(refs).filter(id=>/spirit\/[1-8]..3a.flc$/.test(id)).sort();
await board('actors',actors.map(id=>actorId(id,'a')),10,106);
await board('turn',[...'abcd'].map(f=>actorId('m04',f)),4,172);
await board('monsters',monsters,5,145);
await board('spirits',spirits,5,105);
for(const name of ['actors','turn','monsters','spirits',...mapRecords.map(m=>m.id+'-plan')]){
  copyFileSync(dir+name+'.png','frontend/client/artwork/reference/'+name+'.png');
}
console.log({actors,monsters,spirits});
writeFileSync('frontend/client/artwork/reference/index.json',JSON.stringify({actors,monsters,spirits,maps:mapRecords},null,2)+'\n');
