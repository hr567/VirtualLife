import { VerifiedAssets } from './assets.js';
import { paintFrame } from './illustration.js';

const baseURL = () => new URL('./',document.baseURI).href;
const menu = 'install/bmp/pm0201.bmp';

// Use the original, unclipped sprite origins even on a restored front buffer.
// Positions already include the exact scroll step and screen shake selected
// by the host. No camera information needs to be added to a saved game.
export function mapView(draws, manifest) {
  const tile=draws.find(d=>/^(map|overview)-\d+$/.test(d.id));
  const entry=manifest?.tiles?.[tile?.resource];
  if(!entry) return;
  const [id,x,y,columns,rows]=entry;
  return columns===1 ? [id,x-tile.origin[0],y-tile.origin[1],1,1] : [id,0,0,columns,rows];
}

// The compositor owns no clocks or input. Only the newest submitted frame can
// be painted, even if a previous map download finishes after a quick switch.
export function createGraphics(canvas, original, display) {
  let active, frame, requested='2d', mode='2d', warning='';
  let assets, manifest, abort, loading, generation=0, stage;
  const layouts=new Map(), images=new Map(), pending=new Set();
  let out, scratch, layerBuffer;
  const scale=()=>canvas.width>1280 && canvas.height>960 ? 4 : 2;
  const indicate = style => {
    if(canvas.dataset.graphicsStyle!==style) canvas.dataset.graphicsStyle=style;
    if(canvas.dataset.requestedStyle!==requested) canvas.dataset.requestedStyle=requested;
  };
  function reset() {
    ++generation;
    abort?.abort(); abort=undefined;
    stage?.dispose(); stage=undefined;
    assets?.dispose(); assets=manifest=loading=undefined;
    for(const bitmap of images.values()) bitmap.close();
    layouts.clear(); images.clear(); pending.clear();
    frame=out=scratch=layerBuffer=undefined; warning='';
  }
  function fallback(error) {
    if (mode==='2d') return;
    mode = mode==='3d' && assets ? '2dhd' : '2d';
    console.warn('画风资源不可用', error);
    warning = mode==='2dhd' ? '立体画面不可用，已切换到 2DHD' : '画风资源不可用，已切换到 2D';
    stage?.dispose(); stage=undefined;
    paint();
  }
  function load(id, decode, cache) {
    if (pending.has(id) || cache.has(id)) return;
    const token=generation;
    pending.add(id);
    assets.bytes(id).then(decode).then(result=>{
      if(generation!==token){ result.close?.(); return; }
      if (cache===images && cache.size>=6) {
        const first=cache.keys().next().value;
        cache.get(first).close(); cache.delete(first);
      }
      cache.set(id,result); pending.delete(id); paint();
    }).catch(e=>{ if(token===generation){pending.delete(id);fallback(e);} });
  }
  async function start(token) {
    try {
      abort=new AbortController();
      const response=await fetch(new URL('assets/styles/manifest.json',baseURL()),{signal:abort.signal});
      if(!response.ok) throw new Error('无法读取画风资源目录');
      const data=await response.json();
      if(token!==generation) return;
      if(data.version!==1) throw new Error('不支持的画风资源目录');
      manifest=data;
      assets=new VerifiedAssets(data,baseURL());
      if(requested==='3d') {
        const [module,kit]=await Promise.all([import('./diorama.js'),assets.bytes('kit')]);
        if(token!==generation) return;
        const renderer=await module.makeDiorama(kit,e=>{ if(token===generation) fallback(e); });
        if(token!==generation || mode!=='3d'){ renderer.dispose(); return; }
        stage=renderer;
      }
      paint();
    } catch(error) { if(token===generation) fallback(error); }
  }
  function paint() {
    if(!frame) {
      indicate(mode); canvas.dataset.graphicsStatus=warning?'fallback':'ready';
      delete canvas.dataset.graphicsMap;
      display(original); return;
    }
    try {
      const density=scale();
      const show3d=mode==='3d' && !!stage;
      frame.map=mapView(frame.draws,manifest);
      const mapId=frame.map && 'map/'+frame.map[0];
      const background=frame.draws.find(d=>d.id.endsWith('-board') && manifest?.resources[d.resource+'/'+density])
        ?? frame.draws.find(d=>d.id.endsWith('-background'));
      const id=(background?.id.endsWith('options-background') || background?.id==='profile-background' ? menu : background?.resource)+'/'+density;
      const tiles = frame.draws.filter(d=>/^map-\d+$/.test(d.id));
      const hasTerrain = mode==='2dhd' && mapId && tiles.length && tiles.every(t=>manifest?.resources[t.resource+'/'+density]);
      if(assets && mode!=='2d') {
        if((show3d || hasTerrain) && mapId) load(mapId, bytes=>JSON.parse(new TextDecoder().decode(bytes)),layouts);
        const decode=bytes=>createImageBitmap(new Blob([bytes],{type:'image/webp'}));
        if(mode==='2dhd' && manifest.resources[id]) load(id,decode,images);
        if(hasTerrain) for(const tile of tiles) load(tile.resource+'/'+density,decode,images);
      }
      if (!out) {
        out=document.createElement('canvas'); scratch=document.createElement('canvas');
        scratch.width=1280; scratch.height=960;
      }
      if (out.width!==640*density) {
        out.width=640*density; out.height=480*density;
      }
      const ctx=out.getContext('2d',{alpha:false});
      ctx.setTransform(density,0,0,density,0,0);
      const layout=layouts.get(mapId);
      const painted=hasTerrain && layout && tiles.every(t=>images.has(t.resource+'/'+density));
      let applied=mode;
      if(mode==='2d' || !assets || mode==='3d' && (!stage || mapId && !layout)) {
        ctx.imageSmoothingEnabled=false;
        ctx.drawImage(original,0,0); applied='2d';
      } else {
        paintFrame(ctx,scratch,frame,show3d?stage:null,layout,images.get(id),
          painted ? tile=>images.get(tile.resource+'/'+density) : null);
      }
      const loadingArt=applied!==mode || mode==='2dhd' && (manifest?.resources[id] && !images.has(id) || hasTerrain && !painted);
      const message=warning || (loadingArt ? '正在准备画面…' : '');
      if (message && (loadingArt || frame.key.startsWith('Options') || frame.key.startsWith('MainOptions') || frame.key.startsWith('Menu'))) {
        ctx.fillStyle='#11233bf0';ctx.fillRect(162,448,316,26);
        ctx.fillStyle='#ffe5ad';ctx.textAlign='center';ctx.font='14px sans-serif';
        ctx.fillText(message,320,466);
      }
      canvas.dataset.graphicsStatus=warning?'fallback':loadingArt?'loading':'ready';
      if(applied==='3d' && layout) canvas.dataset.graphicsMap=layout.id;
      else delete canvas.dataset.graphicsMap;
      indicate(applied); display(out);
    } catch(error) {
      if(mode!=='2d'){fallback(error);return;}
      indicate('2d');display(original);
    }
  }
  return {
    original(){
      if(requested!=='2d') {reset();delete canvas.dataset.graphicsMap;}
      requested=mode='2d'; active=0; indicate('2d'); canvas.dataset.graphicsStatus='ready'; display(original);
    },
    present(style, descriptors, pixels) {
      if (requested!==style) { reset(); requested=mode=style; }
      // wasm-bindgen slices expire on return. Keep one owned copy for resize
      // and async redraws instead of allocating an entire layer buffer per frame.
      if (descriptors) {
        if (!layerBuffer || layerBuffer.length < pixels.length) layerBuffer = new Uint8Array(pixels.length);
        layerBuffer.set(pixels);
        frame = {...JSON.parse(descriptors), pixels: layerBuffer.subarray(0, pixels.length)};
      } else frame = undefined;
      active=scale();
      if(frame) loading ??= start(generation);
      paint();
    },
    resize(){
      if(!frame || scale()===active) return false;
      active=scale();paint();return true;
    }
  };
}
