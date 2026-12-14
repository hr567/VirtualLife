import {
  Scene, Color, WebGLRenderer, OrthographicCamera, HemisphereLight, DirectionalLight,
  Object3D, InstancedMesh, Mesh, PlaneGeometry, MeshStandardMaterial, CanvasTexture,
  RepeatWrapping, SRGBColorSpace, PCFShadowMap, NearestFilter, FogExp2
} from 'three';
import { GLTFLoader } from 'three/addons/loaders/GLTFLoader.js';

// Physical terrain is projected to the same pixel anchors as the original
// raster. Translating the camera by one world pixel scrolls one logical pixel.
const pitch = .58, lift = Math.sqrt(1-pitch*pitch);
const sets = {
  a:['#998e93','#675e6a','shop','lamp'], b:['#edc585','#bb8849','tree','fence'],
  c:['#83849a','#59627b','tower','signal'], d:['#edca9e','#ba975f','fountain','flowers'],
  e:['#5c6682','#434966','tower','signal'], f:['#918992','#605c68','fence','lamp'],
  g:['#eec38f','#af7b49','boulder','cactus'], h:['#e4b87a','#a27c59','boulder','boulder'],
  i:['#e0d7bd','#9e8d77','columns','columns'],final:['#775b99','#362c62','temple','ruin'],
  hammer:['#86bc55','#53923c','tree','flowers'],tracking:['#be8bb0','#63557c','tent','blocks'],
  gas:['#64abc8','#437396','fountain','tree'],fist:['#df804f','#a35440','tower','lamp'],
  fire:['#dbb36a','#a47753','cottage','maple'],firebee:['#736687','#394269','tower','ruin']
};
function arenaLayout(id) {
  const [light,dark,large,small]=sets[id]??sets.a;
  const props=[];
  if(id==='final'){
    for(let row=0;row<4;row++) for(let i=0;i<11;i++) {
      const seed=((i+1)*12347^(row+1)*15287)>>>0;
      const kind=seed%4===0?'tower':'highrise';
      props.push([kind,i*70-30+seed%36,247+row*79+seed%27,
        .29+(seed%53)*.0115,.67]);
    }
    return {id,props,cells:[],light:'#191932',dark:'#27162b'};
  }
  // The minigame actors are drawn over these open playing fields at the
  // coordinates chosen by their original inputs and animation clocks.
  if(['gas','tracking','fist','fire'].includes(id)){
    if(id==='fist'){
      props.push(['school',320,174,2.3,0],['school',142,170,1.6,0],['school',501,170,1.6,0]);
      for(let i=0;i<8;i++) props.push(['fence',40+i*80,192,1,0]);
    } else {
      for(let i=0;i<10;i++) props.push(['tree',25+67*i,90+i%3*15,1+i%3*.22,.41]);
      for(const x of [38,588]) for(const y of [165,260,388]) props.push(['tree',x,y,1.45,.5]);
      if(id==='fire') props.push(['stump',395,320,1.25,.4],['logs',235,349,1.8,0]);
      if(id==='tracking') for(let i=0;i<6;i++) props.push(['flowers',133+i*77,387,1.2,.3]);
    }
    return {id,props,cells:[],light:{gas:'#459fc7',tracking:'#8ac656',fist:'#78889a',fire:'#4d5270'}[id],
      dark:id==='fist'?'#536276':dark};
  }
  if(id==='f'||id==='g'||id==='h'){
    for(let i=0;i<11;i++) props.push(['boulder',i*70-20,45+i%2*22,1.8,i*.6]);
    for(let i=0;i<6;i++) props.push(['boulder',628-i*6,96+i*63,2,-i*.6]);
    for(let i=0;i<6;i++) props.push(['boulder',i*86-12,400+i*31,2,i*.5]);
    return {id,props,cells:[],light:'#e3ad6a',dark:'#a66f42'};
  }
  for(let i=0;i<8;i++) props.push([i%3===1?small:large,12+i*91,55+(i%2)*25,1.25,i%2?.6:-.6]);
  for(const x of [22,617]){
    for(const y of [172,302,458]) props.push([small,x,y,1.2,x>320?-.7:.7]);
  }
  // An open stage with no geometry between the combatants.
  if(id==='c'||id==='e') props.push(['crossing',276,265,3.1,-.68]);
  const cells=[];
  if(['d','i'].includes(id)) for(let i=0;i<12;i++) for(let j=0;j<6;j++) cells.push([j*133+(i%2)*66,64+i*38]);
  return {id,props,cells,light,dark};
}
/** @typedef {{ id?: string, light: string, dark: string, props: [string,number,number,number,number][], cells: number[][] }} Layout */
/** @type {Layout} */
const plaza = {
  light:'#96c774', dark:'#4c9456', props:[
    ['school',415,116,1.86,-.52],['tower',583,85,1.4,.5],['cottage',68,134,1.54,.6],
    ['shop',565,220,1.45,-.52],['bench',201,286,1,-.62],['lamp',503,298,1.2,-.6],
    ['fountain',133,260,1.55,.33],['maple',172,155,1.15,-.6],['tree',59,264,1.25,.5],
    ['blossom',482,202,1.1,.52],['tree',616,365,1.5,-.52],['tent',-8,464,1.68,.4],
    ['tree',165,540,1.95,.44],['blossom',489,530,1.45,.6],['blocks',589,456,1.32,-.7],
    ['fence',198,395,1.2,.68],['fence',449,394,1.2,-.68],['lamp',104,382,1.5,0],
    ['flowers',201,351,1.55,0],['flowers',462,415,1.44,0],['flowers',65,329,1.64,0],
    ['flowers',547,276,1.8,0],['lamp',361,175,1.14,0],['tree',256,62,1.6,0]
  ],cells:Array.from({length:29},(_,i)=>[320+((i%3)-1)*102 + (Math.floor(i/3)%2)*51, Math.floor(i/3)*58]),
};

function lawn(layout) {
  const texture = document.createElement('canvas');
  texture.width = texture.height = 256;
  const c = texture.getContext('2d');
  c.fillStyle = layout.light; c.fillRect(0,0,256,256);
  let seed=45;
  const random=()=>((seed=Math.imul(1664525,seed)+1013904223>>>0)/4294967296);
  const city=['social','business','lost','play','fist','c','e','a'].includes(layout.id);
  if(city){
    c.fillStyle=layout.dark;c.fillRect(0,0,256,63);c.fillRect(0,0,63,256);
    c.fillStyle='#dfd2a9';c.fillRect(64,64,192,3);c.fillRect(64,64,3,192);
    for(let i=68;i<256;i+=24){c.fillRect(i,31,11,2);c.fillRect(31,i,2,11);}
    for(let i=70;i<256;i+=24) {
      c.fillStyle='#13244127';c.fillRect(i,67,1,189);c.fillRect(67,i,189,1);
    }
  }
  if(['acient','study','park'].includes(layout.id)) {
    for(let i=0;i<85;i++) {
      const x=random()*256,y=random()*256;
      c.fillStyle=i%3?'#ffff9736':'#264f4a27'; c.fillRect(x,y,13,4);c.fillRect(x+3,y+4,6,3);
      c.fillStyle=i%2?'#fff5cc':'#fcc675';c.fillRect(x,y,3,3);
    }
  }
  if(layout.id==='gas'){
    for(let i=0;i<90;i++) {
      const x=random()*256,y=random()*256;
      c.fillStyle='#d0fff96b';c.fillRect(x,y,12,2);c.fillRect(x+8,y+3,17,1);
    }
  }
  for(let i=0;i<2100;i++){
    c.globalAlpha = .06+random()*.32; c.fillStyle = i%4 ? layout.dark : '#fffac3';
    const x=Math.floor(random()*256), y=Math.floor(random()*256);
    c.fillRect(x,y,i%6?3:6,i%9?2:5);
    if(i%7===0) c.fillRect(x+3,y-2,2,2);
  }
  if(layout.ground) {
    // Match the projection of the plane including its recessed height.
    const field=document.createElement('canvas');
    field.width=layout.width/2+256;field.height=layout.height/2+256;
    const surface=field.getContext('2d');
    surface.fillStyle=surface.createPattern(texture,'repeat');
    surface.fillRect(0,0,field.width,field.height);
    surface.translate(128,123);
    const rows=layout.ground;
    for(let j=0;j<rows.length;j++) for(let i=0;i<rows[j].length;i++){
      const kind=rows[j][i];
      if(kind===' ') continue;
      if(kind==='~'){
        const shore=rows[j-1]?.[i]!=='~'||rows[j][i-1]!=='~';
        surface.fillStyle=shore?'#97e3d8':['#3e99c5','#479fcd','#489dc7','#3992c6'][Math.floor(random()*4)];
        surface.fillRect(i*4,j*4,4,4);
        if(random()<.12) {
          surface.fillStyle='#99e9ec';surface.fillRect(i*4,j*4+1,5,1);
        }
      } else {
        const street=layout.id==='park';
        surface.fillStyle=kind==='#'?'#62975a':street?'#546174':'#a2a29e';
        surface.fillRect(i*4,j*4,4,4);
        surface.fillStyle='#ffffff21';
        if((i+j)%5===0) surface.fillRect(i*4,j*4,3,1);
      }
    }
    const map=new CanvasTexture(field);
    map.colorSpace=SRGBColorSpace;map.magFilter=NearestFilter;
    return map;
  }
  const map = new CanvasTexture(texture);
  map.colorSpace=SRGBColorSpace; map.wrapS=map.wrapT=RepeatWrapping;
  map.magFilter=NearestFilter; map.repeat.set(16,16);
  return map;
}

export async function makeDiorama(kit, onLost) {
  const gpu = document.createElement('canvas');
  const gl = gpu.getContext('webgl2',{antialias:false,alpha:false,preserveDrawingBuffer:true});
  if (!gl) throw new Error('设备未启用 WebGL 2');
  const renderer = new WebGLRenderer({ canvas:gpu, context:gl });
  renderer.shadowMap.enabled=true;
  renderer.shadowMap.type=PCFShadowMap;
  const camera=new OrthographicCamera(-320,320,240,-240,1,3000);
  let prefabs;
  try { prefabs=(await new GLTFLoader().parseAsync(kit,'')).scene; }
  catch (e) { renderer.dispose(); renderer.forceContextLoss(); throw e; }
  const meshes = new Map();
  prefabs.traverse(obj=>{if(obj.isMesh) meshes.set(obj.name,obj);});
  const scene=new Scene();
  const focus=document.createElement('canvas');
  focus.width=960;focus.height=720;
  const composite=focus.getContext('2d',{alpha:false});
  const edges=document.createElement('canvas');
  edges.width=960;edges.height=720;
  const blur=edges.getContext('2d');
  const mask=blur.createLinearGradient(0,0,0,720);
  for (const [at,alpha] of [[0,1],[.18,.18],[.30,0],[.72,0],[.87,.15],[1,.85]]) {
    mask.addColorStop(at,'rgba(0,0,0,'+alpha+')');
  }
  // Tilt-shift focus is applied once per camera change, before decals,
  // characters and the HUD are composited. Those always stay in focus.
  function develop() {
    composite.drawImage(gpu,0,0);
    blur.clearRect(0,0,960,720);blur.save();
    blur.filter='blur(4px)';blur.drawImage(gpu,0,0);blur.filter='none';
    blur.globalCompositeOperation='destination-in';blur.fillStyle=mask;
    blur.fillRect(0,0,960,720);blur.restore();composite.drawImage(edges,0,0);
    return focus;
  }
  const sun=new DirectionalLight(0xffe3ae,2.32);
  sun.castShadow=true;
  Object.assign(sun.shadow.camera,{left:-540,right:540,top:530,bottom:-530,near:1,far:2120});
  sun.shadow.camera.updateProjectionMatrix();
  sun.shadow.mapSize.set(1536,1536);
  sun.shadow.normalBias=.5; sun.shadow.bias=-.00015; sun.shadow.radius=2;
  const sky=new HemisphereLight(0xfff8e7,0xb7a2c8,1.75);
  scene.add(sun,sun.target,sky);
  const ground = new Mesh(new PlaneGeometry(4608,4608), new MeshStandardMaterial());
  ground.rotation.x=-Math.PI/2; ground.receiveShadow=true;
  scene.add(ground);
  let lastLayout, cacheKey, arenaKey, arena;
  const instances=[];
  const dummy=new Object3D();
  function clear() {
    for(const mesh of instances){scene.remove(mesh);mesh.dispose();}
    instances.length=0;
    ground.material.map?.dispose();
  }
  function populate(layout) {
    clear();
    ground.material.map=lawn(layout);
    ground.material.needsUpdate=true;
    ground.scale.set(layout.ground?(layout.width+512)/4608:1,layout.ground?(layout.height+512)/(4608*pitch):1,1);
    ground.position.set((layout.width??640)/2,-11.1,(layout.height??480)/(2*pitch));
    const batches=new Map();
    const add=(name,x,y,scale,turn)=>{
      if(!batches.has(name)) batches.set(name,[]);
      batches.get(name).push([x,y,scale,turn]);
    };
    for(const prop of layout.props) add(...prop);
    for(const [x,y] of layout.cells) add('paving',x,y,1,0);
    for(const [name,rows] of batches) {
      const source=meshes.get(name);
      if(!source) throw new Error('模型缺失 '+name);
      const batch=new InstancedMesh(source.geometry,source.material,rows.length);
      batch.receiveShadow=true; batch.castShadow=name!=='paving';
      rows.forEach(([x,y,scale,turn],i)=>{
        dummy.position.set(x,name==='paving'?0:-11,y/pitch);
        dummy.rotation.y=turn;
        dummy.scale.setScalar(scale);
        if (name==='paving' && layout.chip) {
          dummy.scale.set(layout.chip.width/133,1,layout.chip.height/(133*pitch));
        }
        dummy.updateMatrix(); batch.setMatrixAt(i,dummy.matrix);
      });
      scene.add(batch); instances.push(batch);
    }
    scene.background=new Color(layout.dark);
    const night=['business','play','final','fire','e'].includes(layout.id);
    sky.color.setHex(night?0xb7b9ff:0xfff8e7);
    sun.color.setHex(night?0xc2e1ff:0xffe3ae);
    sun.intensity=night?1.25:2.32;
    scene.fog=new FogExp2(night?0x4e5087:0xffedb3, .00021);
    lastLayout=layout;
  }
  const lost=event=>{event.preventDefault();onLost(new Error('显卡上下文已丢失'));};
  gpu.addEventListener('webglcontextlost',lost);
  return {
    arena(id) {
      if(arenaKey!==id){ arena=arenaLayout(id);arenaKey=id; }
      return this.render(arena);
    },
    /** @param {Layout} layout */
    render(layout=plaza,cx=0,cy=0,columns=1,rows=1,pose=0) {
      if(gl.isContextLost()) throw new Error('显卡上下文已丢失');
      const key=[cx,cy,columns,rows,pose].join(',');
      if(lastLayout===layout && key===cacheKey) return focus;
      if(lastLayout!==layout) populate(layout);
      if(layout.id==='park'){
        const wagon=instances.find(mesh=>mesh.geometry===meshes.get('wagon').geometry);
        if(wagon) {
          const angle=pose*Math.PI*2/21;
          wagon.position.set(8*Math.sin(angle),1-Math.cos(angle*2),-5*Math.sin(angle));
        }
      }
      const x=cx+320*columns,z=(cy+240*rows)/pitch;
      const distance=columns===1?1200:3200;
      Object.assign(camera,{left:-320*columns,right:320*columns,top:240*rows,bottom:-240*rows,far:distance*2});
      camera.updateProjectionMatrix();
      camera.position.set(x,distance*pitch,z+distance*lift); camera.lookAt(x,0,z);
      scene.fog.density=.00021*1200/distance;
      sun.target.position.set(x,0,z); sun.position.set(x-390,730,z-260);
      if(gpu.width!==960 || gpu.height!==720) renderer.setSize(960,720,false);
      renderer.render(scene,camera);
      cacheKey=key;
      develop();
      if(['business','play','final','fire'].includes(layout.id)){
        composite.save();composite.scale(1.5/columns,1.5/rows);composite.globalCompositeOperation='screen';
        for(const [name,wx,wy,scale] of layout.props) {
          if(name!=='lamp' && name!=='highrise' && name!=='wheel') continue;
          const x=wx-cx, y=wy-cy-(name==='highrise'?145:56)*scale+9;
          if(x< -64||x>640*columns+64||y< -64||y>480*rows+64) continue;
          const glow=composite.createRadialGradient(x,y,0,x,y,53*scale);
          glow.addColorStop(0,'#ffba7199');glow.addColorStop(1,'#fb662000');
          composite.fillStyle=glow;composite.fillRect(x-100,y-100,200,200);
        }
        composite.restore();
      }
      return focus;
    },
    dispose() {
      gpu.removeEventListener('webglcontextlost',lost);
      clear(); ground.material.dispose(); ground.geometry.dispose(); sun.shadow.dispose();
      for(const mesh of meshes.values()) {mesh.geometry.dispose();mesh.material.dispose();}
      renderer.dispose(); renderer.forceContextLoss();
    }
  };
}
