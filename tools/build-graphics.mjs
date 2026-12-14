import { mkdir, readFile, writeFile } from 'node:fs/promises';
import { createHash } from 'node:crypto';
import path from 'node:path';
import { pathToFileURL } from 'node:url';
import sharp from 'sharp';
import { GLTFExporter } from 'three/addons/exporters/GLTFExporter.js';
import { miniatures } from '../artwork/miniatures.mjs';

// GLTFExporter uses just this browser API to concatenate mesh buffers.
class BlobReader {
  readAsArrayBuffer(blob) {
    blob.arrayBuffer().then(result => { this.result = result; this.onloadend(); });
  }
}
const json = async file => JSON.parse(await readFile(file,'utf8'));
const themes = {
  park:     ['#86bc58','#4d9858','tree flowers tree blocks cottage fence bench lamp tent blossom'],
  study:    ['#81b775','#569877','school tree blossom bench lamp fence'],
  social:   ['#93aca4','#687f83','tower shop cottage lamp maple tree'],
  business: ['#405172','#172637','tower tower shop lamp highrise blossom'],
  acient:   ['#99ac67','#746e4b','temple blossom tree fence boulder tree'],
  desert:   ['#e4b261','#cf8a50','pyramid cactus cactus ruin'],
  lost:     ['#a2a4ad','#657181','ruin cottage tree maple lamp'],
  play:     ['#4d4d7a','#201932','tent wheel blocks flowers lamp shop'],
};

// Read the disc's indexed terrain in world coordinates. One mask cell
// describes a patch 8 logical pixels wide. A majority vote keeps isolated
// blue windows and lettering out of rivers and shorelines.
async function groundMask(m,lookup) {
  const rows=Array.from({length:m.dimensions.height/8},()=>Array(m.dimensions.width/8).fill(' '));
  const coast=m.id==='acient'||m.id==='desert';
  for(const tile of m.backgroundTiles) {
    const file=lookup(tile.resourceId);
    const b=await readFile(file.path);
    const {width,height,pixelOffset,topDown,bitsPerPixel,compression}=file.media;
    if(width!==640 || height!==480 || bitsPerPixel!==8 || compression!==0) throw new Error('Unsupported map '+tile.resourceId);
    const palette=14+b.readUInt32LE(14);
    const codes=Array.from({length:256},(_,i)=>{
      const p=palette+i*4,blue=b[p],green=b[p+1],red=b[p+2];
      if(coast && blue>170 && blue-red>=70 && green>98 && blue>green+20) return 1;
      if(m.id==='park' && red>30 && red<95 && green>red+6 && blue>green+5) return 2;
      if(['study','lost','social'].includes(m.id) && red>122 && red<210 &&
        Math.abs(red-green)<17 && Math.abs(blue-green)<17) return 2;
      if(['social','business','lost'].includes(m.id) && green>red+18 && green>blue+18) return 3;
      return 0;
    });
    for(let y=0;y<height;y+=8) for(let x=0;x<width;x+=8) {
      const samples=[0,0,0,0];
      for(let j=1;j<8;j+=2) {
        const at=pixelOffset+(topDown?y+j:height-1-y-j)*width+x;
        for(let i=1;i<8;i+=2) samples[codes[b[at+i]]]++;
      }
      const kind=samples.findIndex(n=>n>=9);
      if(kind>0) rows[(tile.y+y)/8][(tile.x+x)/8]=' ~.#'[kind];
    }
  }
  return rows.map(row=>row.join(''));
}

// Match map::world, including integer division on even columns. Variation
// uses coordinate hashes, never the game's random stream.
function layout(m,ground) {
  const [light, dark, names] = themes[m.id], models = names.split(' ');
  const {width,height} = m.dimensions;
  const cells = m.chips.map(({row,column,eventId})=>[
    m.chipOrigin.x + Math.floor(m.chipSize.width*(column+1)/2) - Math.floor((column+1)/2),
    m.chipOrigin.y + Math.floor(m.chipSize.height*(row+1)/2),
    eventId,
  ]);
  const props = [];
  const hash = (x,y) => (Math.imul(x,2654435761)^Math.imul(y,1597334677))>>>0;
  for (let y=-50;y<height+140;y+=84) for (let x=-40;x<width+120;x+=128) {
    const seed=hash(x,y), px=x+(seed%45), py=y+((seed>>>10)%32);
    if(m.id==='park' && px>575 && px<1500 && py>385 && py<1110) continue;
    if((seed>>>8)%100<28) continue;
    const surface=ground[Math.floor(py/8)]?.[Math.floor(px/8)];
    if(!surface || surface==='~' || (surface==='.' && m.id==='park')) continue;
    let model=models[(seed>>>17)%models.length];
    let size=0.76 + (seed%44)/100;
    if(surface==='#') model=seed%2?'tree':'flowers';
    const tall = ['tower','school','tree','blossom','cottage','temple','maple','shop','tent','ruin','pyramid','wheel'].includes(model);
    const clearance=model==='highrise'?218:tall?144:58;
    const close = cells.some(([cx,cy]) => Math.abs(cx-px)<104 && cy<=py+59 && cy>=py-clearance);
    if(close) {
      if(cells.some(([cx,cy]) => Math.abs(cx-px)/91 + Math.abs(cy-py)/60 < 1.18)) continue;
      model = m.id==='desert'?'cactus':seed%3?'flowers':'fence'; size *= .72;
    }
    props.push([model, px,py,size,(seed%2?1:-1)*.65]);
  }
  if (m.id==='park') props.push(
    ['fountain',942,735,1.9,.5],['wheel',602,1120,1.8,.75],['tent',1632,654,1.7,-.7],
    ['tree',1145,569,1.05,.5],['fence',1090,626,1.12,.65],['fence',1118,656,1.08,-.65],
    ['flowers',1128,655,.84,0],['lamp',1107,691,.89,0],['flowers',1071,788,1.23,0],
    ['fence',1010,816,1.19,.59],['fence',1082,774,.74,.62],['flowers',987,820,.76,0],
    ['lamp',1031,804,.69,0],['tree',1412,712,1.2,.3],['fence',1383,755,1.03,.62],
    ['flowers',1351,748,1.28,.6],['blossom',1419,885,1.05,-.7],['wagon',1335,1008,1.65,.68],
    ['flowers',1312,922,1.27,0],['lamp',1198,978,.9,0],['maple',1135,1054,1.18,.71],
    ['tree',838,893,.61,.5],['flowers',917,846,.9,0],['fence',882,817,1,.64],
    ['fence',735,693,.85,-.62],['tree',731,798,.78,0],['flowers',800,788,.87,0],
    ['fence',840,594,.93,.6],['flowers',892,580,1,0],['lamp',953,589,.73,0]
  );
  return {id:m.id,width,height,light,dark,ground,props,cells,chip:m.chipSize};
}

export async function buildGraphics(destination) {
  const manifest = {version:1, objects:[], resources:{}, tiles:{}};
  async function store(id,bytes,format) {
    const sha256=createHash('sha256').update(bytes).digest('hex');
    const file='objects/'+sha256.slice(0,2)+'/'+sha256+'.'+format;
    if (!manifest.objects.some(o=>o.sha256===sha256)) {
      await mkdir(path.join(destination,path.dirname(file)),{recursive:true});
      await writeFile(path.join(destination,file),bytes);
      manifest.objects.push({path:'assets/styles/'+file,bytes:bytes.length,sha256});
    }
    manifest.resources[id]={sha256};
  }
  const previous = globalThis.FileReader;
  try {
    globalThis.FileReader ??= BlobReader;
    const buffer = await new GLTFExporter().parseAsync(miniatures(), {binary:true});
    await store('kit',Buffer.from(buffer),'glb');
  } finally {
    if (previous === undefined) delete globalThis.FileReader;
    else globalThis.FileReader = previous;
  }
  const catalog=await json('artwork/catalog.json');
  const disc=await json('assets/manifest.json');
  const objects=new Map(disc.objects.map(o=>[o.sha256,o]));
  const lookup=id=>objects.get(disc.resources[id].sha256);
  async function atlas(file,columns,resources){
    const source=sharp(path.join('artwork',file));
    const {width,height}=await source.metadata();
    if(resources.length!==columns*columns) throw new Error('Wrong atlas grid '+file);
    for(const [i,resource] of resources.entries()){
      const cell=source.clone().extract({
        left:Math.round(i%columns*width/columns)+3,top:Math.round(Math.floor(i/columns)*height/columns)+3,
        width:Math.floor(width/columns)-6,height:Math.floor(height/columns)-6
      });
      const bytes=await cell.webp({quality:96}).toBuffer();
      for(const scale of [2,4]) await store(resource+'/'+scale,bytes,'webp');
    }
  }
  const rules=await json('assets/catalog/rules.json');
  const stages=rules.battle.rendering.backgrounds;
  for(const overview of rules.mapOverview.maps){
    for(const tile of overview.tiles) manifest.tiles[tile.resource]=[overview.mapId,0,0,overview.columns,overview.rows];
  }
  await atlas(catalog.arenas,3,stages.map(s=>s.resource));
  await atlas(catalog.boards.file,2,catalog.boards.resources);
  for (const map of (await json('assets/catalog/maps.json')).maps) {
    for(const tile of map.backgroundTiles) manifest.tiles[tile.resourceId]=[map.id,tile.x,tile.y,1,1];
    const ground=await groundMask(map,lookup);
    await store('map/'+map.id, Buffer.from(JSON.stringify(layout(map,ground))),'json');
    if(catalog.maps[map.id]) {
      const source=sharp(path.join('artwork',catalog.maps[map.id]));
      for(const scale of [2,4]){
        // Tile after rasterizing to a single surface to avoid seams at joins.
        const {data,info}=await source.clone().resize(map.dimensions.width*scale,map.dimensions.height*scale,
          {fit:'fill'}).raw().toBuffer({resolveWithObject:true});
        for(const tile of map.backgroundTiles){
          const bytes=await sharp(data,{raw:info}).extract({
            left:tile.x*scale,top:tile.y*scale,width:tile.width*scale,height:tile.height*scale
          }).webp({quality:88,effort:2}).toBuffer();
          await store(tile.resourceId+'/'+scale,bytes,'webp');
        }
      }
    }
  }
  // Artist-provided originals remain outside the deployed site.
  for(const [id,file] of Object.entries(catalog.backgrounds)) {
    for (const scale of [2,4]) {
      const bytes=await sharp(path.join('artwork',file)).resize(640*scale,480*scale,{fit:'fill'})
        .webp({quality:94,effort:4}).toBuffer();
      await store(id+'/'+scale,bytes,'webp');
    }
  }
  await writeFile(path.join(destination,'manifest.json'),JSON.stringify(manifest));
}

if (process.argv[1] && import.meta.url===pathToFileURL(process.argv[1]).href) await buildGraphics('.cache/styles');
