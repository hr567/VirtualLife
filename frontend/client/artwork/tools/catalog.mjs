import { readFileSync } from 'node:fs';
const read=path=>JSON.parse(readFileSync(path,'utf8'));
const rules=read('framework/data/catalog/rules.json');
const reference=read('frontend/client/artwork/reference/index.json');

export function scenes(){
  const result=[];
  for(const map of read('framework/data/catalog/maps.json').maps){
    const cells=map.chips.map(({column,row,eventId})=>[
      map.chipOrigin.x+Math.floor(map.chipSize.width*(column+1)/2)-Math.floor((column+1)/2),
      map.chipOrigin.y+Math.floor(map.chipSize.height*(row+1)/2),eventId,
    ]);
    result.push({id:map.id,model:map.id,source:map.backgroundTiles[0].resourceId,cells});
  }
  for(const [i,{resource}] of rules.battle.rendering.backgrounds.entries()){
    result.push({id:'battle-'+i,source:resource,model:'battle-'+i});
  }
  for(const record of read('framework/data/catalog/events.json').backgrounds.records){
    const file=record.text.toLowerCase();
    result.push({id:'event/'+file,source:(file.startsWith('bg')?'install/bmp/':'install/mission/')+file});
  }
  for(const source of rules.endingSummary.backgrounds.flat()){
    result.push({id:'summary/'+source.split('/').at(-1),source});
  }
  for(const [id,source] of Object.entries({
    menu:'bmp/pm0201.bmp',profile:'bmp/pm0301.bmp','main-options':'bmp/pm06e01.bmp',options:'bmp/pm06e01.bmp',
    hammer:'hammer/bk.bmp',gas:'gas/bg01.bmp',fire:'fire/yao7.bmp',firebee:'firebee/bg06.bmp',
    fist:'fistgame/fistbg.bmp',tracking:'gbs/bg02.bmp',spiritSlots:'spirit/l1.bmp',
    choice:'bmp/end_bg.bmp',final:'endfight/xb01.bmp',
  })){
    const model=['menu','main-options','options'].includes(id)?'studio':undefined;
    result.push({id,source:(id==='spiritSlots'?'cd/data/':'install/')+source,model});
  }
  return result;
}

const diorama=read('graphics-3d/assets/diorama.json');
export function stage(scene){
  return diorama[scene.id.split('/')[0]]??scene.model;
}
export const sets=[...new Set(scenes().map(stage)),'toolbar'];
export const models=[
 ...reference.actors,...reference.spirits.map(s=>s.split('/').at(-1).slice(0,3)),
 ...reference.monsters.map(s=>s.split('/').at(-1).slice(0,5)),
 'mouse','mouse-grey','mouse-pink','night','fish','ember','skater','cub','comet','mallet','tinder',...sets,
];

export function gltf(bytes){
  if(bytes.toString('ascii',0,4)!=='glTF'||bytes.readUInt32LE(4)!==2||bytes.readUInt32LE(8)!==bytes.length||
    bytes.toString('ascii',16,20)!=='JSON')throw Error('Bad GLB header');
  const doc=JSON.parse(bytes.toString('utf8',20,20+bytes.readUInt32LE(12)));
  if(!doc.meshes?.length||!doc.materials?.length||!doc.images?.length||
     doc.meshes.some(mesh=>mesh.primitives.some(p=>p.indices==null||p.material==null||
      ['POSITION','NORMAL','COLOR_0','TEXCOORD_0',...(doc.skins?['JOINTS_0','WEIGHTS_0']:[])].some(a=>p.attributes[a]==null))))
    throw Error('Missing Blender surface attributes');
  return doc;
}
