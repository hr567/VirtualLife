import {readFile,writeFile,mkdir} from 'node:fs/promises';
const read=async file=>JSON.parse(await readFile(file,'utf8'));
const manifest=await read('assets/manifest.json');
const {maps}=await read('assets/catalog/maps.json');
const art=await read('artwork/catalog.json');
const painted=new Set(Object.keys(art.backgrounds));
for(const id of art.boards.resources) painted.add(id);
for(const map of maps) if(art.maps[map.id]) for(const tile of map.backgroundTiles) painted.add(tile.resourceId);
if(art.arenas) for(const row of (await read('assets/catalog/rules.json')).battle.rendering.backgrounds) painted.add(row.resource);
const aliases=new Map();
for(const [id,{sha256}] of Object.entries(manifest.resources)){
  if(!aliases.has(sha256)) aliases.set(sha256,[]);
  aliases.get(sha256).push(id);
}
const resources=manifest.objects.filter(o=>['bmp','flc','fli'].includes(o.media.kind)).map(o=>({
  sha256:o.sha256,kind:o.media.kind,frames:o.media.frames??1,aliases:aliases.get(o.sha256),
  repainted:(aliases.get(o.sha256)??[]).filter(id=>painted.has(id)),
}));
const animations=resources.filter(o=>o.kind!=='bmp');
const totals={bitmaps:resources.length-animations.length,animations:animations.length,
  frames:animations.reduce((n,o)=>n+o.frames,0),repainted:resources.filter(o=>o.repainted.length).length};
await mkdir('output',{recursive:true});
await writeFile('output/graphics-inventory.json',JSON.stringify({totals,resources},null,2));
console.log(totals);
