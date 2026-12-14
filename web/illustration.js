// Paint ordered visual layers only. All labels, anchors and animation frames
// have already been selected by Bevy. A clipped layer never covers a control
// or a live cursor drawn later in the same submission.
const font = '"Microsoft YaHei","PingFang SC","Noto Sans CJK SC",sans-serif';
const cream='#fff0c3', honey='#ffcf73', night='#132638';
const color = ([r,g,b,a])=>'rgba('+[r,g,b,a/255].join(',')+')';
const menuNames=['开始新游戏','继续游戏','游戏选项','退出游戏'];
const hudNames=['参数','道具','地图','系统'];
const optionNames=['游戏选项','存储进度','读入进度','返回开始选单'];
function box(c,x,y,w,h,r,ink,edge) {
  c.beginPath(); c.roundRect(x,y,w,h,r);
  c.fillStyle=ink;c.fill();
  if(edge) {c.strokeStyle=edge;c.lineWidth=1;c.stroke();}
}
function type(c,text,x,y,size,ink,weight=600,family=font) {
  c.font=weight+' '+size+'px '+family;c.fillStyle=ink;
  c.textBaseline='middle';c.textAlign='center';c.fillText(text,x,y);
}
function plate(c,x,y,w,h,pixel) {
  const g=c.createLinearGradient(0,y,0,y+h);
  g.addColorStop(0,pixel?'#29293dfa':'#213b50f5');
  g.addColorStop(1,pixel?'#161624fa':'#0b1d30f5');
  box(c,x,y+3,w,h,pixel?0:8,'#160f2066');
  box(c,x,y,w,h,pixel?0:8,g,'#553d2b');
  box(c,x+2,y+2,w-4,h-4,pixel?0:6,'transparent','#d7ac63');
  for (const i of [x+5,x+w-5]) for (const j of [y+5,y+h-5]) {
    c.save();c.translate(i,j); c.rotate(Math.PI/4); c.fillStyle=honey;
    c.fillRect(-1.5,-1.5,3,3);c.restore();
  }
}
function button(c,x,y,w,h,label,state,pixel) {
  const on=state===1||state===2, down=state===2;
  const z=y+(down?1:0);
  const g=c.createLinearGradient(0,z,0,z+h);
  g.addColorStop(0,on?'#ffedaa':pixel?'#414054':'#315671');
  g.addColorStop(1,on?'#df9d49':pixel?'#26283f':'#142941');
  box(c,x,z+2,w,h,pixel?0:4,'#080f18b0');
  box(c,x,z,w,h,pixel?0:4,g,on?cream:'#bc9b66');
  if(on && w>50) for(const xx of [x+8,x+w-8]) {
    c.save();c.translate(xx,y+h/2);c.rotate(Math.PI/4);c.fillStyle='#9e532b';c.fillRect(-2,-2,4,4);c.restore();
  }
  type(c,label,x+w/2,z+h/2+1,Math.min(15,h*.55,w/(label.length+1)),on?night:cream);
}
function title(c,pixel){
  c.save();c.shadowColor='#44251ed9';c.shadowBlur=9;c.shadowOffsetY=3;
  c.font='900 44px "STKaiti","KaiTi",'+font;c.lineWidth=4;c.lineJoin='round';
  c.textAlign='center';c.textBaseline='middle';c.strokeStyle='#302626';
  c.strokeText('虚拟人生',320,64);
  const g=c.createLinearGradient(0,41,0,84);
  g.addColorStop(0,'#ffffff');g.addColorStop(1,'#ffd175');
  c.fillStyle=g;c.fillText('虚拟人生',320,64);c.shadowBlur=0;c.shadowOffsetY=0;
  box(c,244,94,152,17,pixel?0:8,'#142233e5','#ffe09a');
  type(c,'V I R T U A L    L I F E',320,103,10,honey,600,'Georgia,serif');
  c.restore();
}
function options(c,main,pixel) {
  if (main) {
    plate(c,174,79,297,312,pixel);
    type(c,'游戏选项',322,109,21,honey);
    type(c,'游戏长度',322,145,15,cream);
    type(c,'音量调节',322,271,15,cream);
    type(c,'低',246,303,13,cream);type(c,'高',405,303,13,cream);
  } else {
    plate(c,162,87,289,247,pixel);
    type(c,'游戏选项',306,121,21,honey);
    type(c,'音量调节',306,169,15,cream);
    type(c,'低',220,206,13,cream);type(c,'高',395,206,13,cream);
  }
}
function hud(c,pixel) {
  plate(c,528,21,113,460,pixel);
  box(c,538,32,92,117,2,'#694432',honey);
  box(c,536,156,92,24,2,'#091d2b','#9a845d');
  box(c,539,394,88,79,3,'#0d1b28','#c8a36a');
  c.fillStyle=honey;c.fillRect(540,240,84,1);
  for(const y of [258,295,332,369]){
    c.fillStyle='#c29c62';c.fillRect(542,y,3,3);c.fillRect(619,y,3,3);
  }
}
function status(c,pixel) {
  box(c,0,0,640,24,0,pixel?'#232138':'#122b40','#bf9753');
  for(const [x,label] of [[16,'金'],[133,'♥'],[287,'智力'],[379,'道德'],[470,'魅力'],[564,'体能']]){
    type(c,label,x,12,13,label==='♥'?'#ff8165':honey);
  }
  for(const x of [109,269,363,455,547]){c.fillStyle='#a89062';c.fillRect(x,4,1,16);}
}

// Recover flat colours from pairs of dithered pixels without smearing a
// silhouette into the next layer. Blend packed channels independently.
function average(a,b) {return ((a&b)+(((a^b)&0xfefefefe)>>>1))>>>0;}
export function expand(bytes,w,h,illustrated=false){
  const input=new Uint32Array(bytes.buffer,bytes.byteOffset,w*h);
  const result=new Uint32Array(w*h*4);
  for(let y=0;y<h;y++) for(let x=0;x<w;x++){
    const i=y*w+x, j=(2*y*w+x)*2, p=input[i];
    const u=y?input[i-w]:p, d=y<h-1?input[i+w]:p;
    const l=x?input[i-1]:p, r=x<w-1?input[i+1]:p;
    const corner=u!==d&&l!==r;
    const ink=illustrated && u===d && l===r && u===l && u!==p && (u>>>24)===(p>>>24)
      && Math.abs((u&255)-(p&255))+Math.abs((u>>8&255)-(p>>8&255))+Math.abs((u>>16&255)-(p>>16&255))<190
      ? average(u,p):p;
    result[j]=corner&&u===l?u:ink; result[j+1]=corner&&u===r?u:ink;
    result[j+w*2]=corner&&d===l?d:ink; result[j+w*2+1]=corner&&d===r?d:ink;
  }
  return new Uint8ClampedArray(result.buffer);
}
function stamp(c,scratch,pixels,d,smooth){
  const {x,y,width:w,height:h}=d.rect;
  if (!w || !h) return;
  let bytes=new Uint8ClampedArray(pixels.buffer,pixels.byteOffset+d.offset,w*h*4);
  const scale=smooth?2:1;
  if(scale===2) bytes=expand(bytes,w,h,w*h>12000);
  const buffer=scratch.getContext('2d');
  buffer.putImageData(new ImageData(bytes,w*scale,h*scale),0,0);
  c.imageSmoothingEnabled=smooth;
  // Canvas samples outside a source sub-rectangle when interpolating. Clear
  // its one-pixel gutter so it never imports the previous layer's colours.
  if(smooth) {
    buffer.clearRect(w*scale,0,1,h*scale+1);
    buffer.clearRect(0,h*scale,w*scale+1,1);
  }
  c.drawImage(scratch,0,0,w*scale,h*scale,x,y,w,h);
}
function textLayer(c,scratch,frame,d,pixel){
  const {x,y,width:w,height:h}=d.rect;
  if (!w || !h) return;
  if (d.id==='notice') {
    // Migration feedback is non-interactive. Use the original text and
    // line breaks without obscuring the status bar or the volume selector.
    c.save();
    if(y<24) c.translate(0,22);
    box(c,x-5,y-3,w+10,h+5,4,'#0d1b2df5','#bf945c');
    stamp(c,scratch,frame.pixels,d,false);
    c.restore();return;
  }
  if (!d.glyphs.length || (pixel && !d.id.startsWith('graphics-'))) {
    stamp(c,scratch,frame.pixels,d,false);return;
  }
  c.save(); c.beginPath(); c.rect(x,y,w,h); c.clip();
  c.font=(d.bold?'700 ':'500 ')+d.size+'px '+font;
  c.textBaseline='middle';c.textAlign='center';c.fillStyle=color(d.color);
  for(const [ch,gx,gy,advance] of d.glyphs) c.fillText(ch,gx+advance/2,gy+d.size*.55,advance);
  c.restore();
}
function drawWorld(c,gpu,night=false){
  c.imageSmoothingEnabled=false;c.drawImage(gpu,0,0,640,480);
  const light=c.createRadialGradient(108,50,1,108,50,485);
  light.addColorStop(0,night?'#698df31c':'#fff7ba52'); light.addColorStop(.58,'#f9c4530e');light.addColorStop(1,'#24224e30');
  c.fillStyle=light;c.fillRect(0,0,640,480);
}
function terrain(c,scratch,frame,layout,painted){
  const [,cx,cy,columns,rows]=frame.map;
  if(painted) {
    c.imageSmoothingEnabled=true;
    for(const tile of frame.draws) if(/^map-\d+$/.test(tile.id)){
      const [x,y,w,h]=tile.origin;
      c.drawImage(painted(tile),x,y,w,h);
    }
    for(const [wx,wy] of layout.cells){
      const x=wx-cx,y=wy-cy;
      if(x < -82 || x>722 || y < -56 || y>536) continue;
      c.save();c.translate(x,y);c.scale(1,layout.chip.height/layout.chip.width);c.rotate(Math.PI/4);
      box(c,-58,-58,116,116,4,'#42505d','#9b9e8f');
      box(c,-46,-46,92,92,3,cream,'#503d24');
      c.restore();
    }
  }
  c.save();c.beginPath();
  // Keep the original markings as decals on the modelled paving. Only the
  // tile interior is painted; bevels, depth and shadows come from the GLB.
  for(const [wx,wy] of layout.cells){
    const x=(wx-cx)/columns,y=(wy-cy)/rows;
    if(x< -70||x>710||y< -40||y>520) continue;
    const w=layout.chip.width*.465/columns,h=layout.chip.height*.465/rows;
    c.moveTo(x-w,y);c.lineTo(x,y-h);c.lineTo(x+w,y);c.lineTo(x,y+h);c.closePath();
  }
  c.clip();
  for(const layer of frame.draws) if(/^(map|overview)-\d+$/.test(layer.id)) stamp(c,scratch,frame.pixels,layer,!!painted);
  c.restore();
}
function backdrop(c,stage,image){
  if(stage) drawWorld(c,stage.render());
  else if(image) c.drawImage(image,0,0,640,480);
}
export function paintFrame(c,scratch,frame,stage,layout,art,painted) {
  const pixel=!!stage;
  const volume=frame.draws.some(s=>s.id==='volume-track');
  c.save();
  try {
  c.textBaseline='middle'; c.textAlign='center';
  c.fillStyle='black';c.fillRect(0,0,640,480);
  let world=false;
  const night=['play','business'].includes(frame.map?.[0]);
  for(const d of frame.draws) {
    const {id,rect:{x,y,width:w,height:h}}=d;
    if(!w || !h) continue;
    if(d.fill) {c.fillStyle=color(d.fill); c.fillRect(x,y,w,h);continue;}
    if(d.glyphs){textLayer(c,scratch,frame,d,pixel);continue;}
    if((pixel||painted) && layout && /^(map|overview)-\d+$/.test(id)) {
      if(!world) {
        if(pixel) {
          const pose=layout.id==='park'?frame.draws.find(s=>s.id==='map-decoration-Spirit_0')?.frame:0;
          drawWorld(c,stage.render(layout,...frame.map.slice(1),pose),night);
        }
        terrain(c,scratch,frame,layout,painted);world=true;
      }
      continue;
    }
    if(!pixel && frame.map && /^(map|overview)-\d+$/.test(id)){
      // Grade each native terrain texture after palette animation, before
      // actors. The light is continuous across adjoining tile boundaries.
      stamp(c,scratch,frame.pixels,d,true);
      const sunlight=c.createLinearGradient(0,0,520,480);
      sunlight.addColorStop(0,night?'#707bff30':'#ffde8626');
      sunlight.addColorStop(.46,'#ffc96e00');
      sunlight.addColorStop(1,night?'#09093956':'#18305530');
      c.fillStyle=sunlight;c.fillRect(x,y,w,h);
      continue;
    }
    if(pixel && (id==='battle-background' || id==='final-background')){
      drawWorld(c,stage.arena(id==='final-background'?'final':d.resource.at(-5)),id==='final-background');
      if(id==='final-background'){
        // Preserve the city's animated lights and the two control wells
        // baked into the original FLC. Cards and values are separate layers.
        c.save();
        c.beginPath();c.rect(x,y,w,Math.min(h,371));c.clip();
        c.globalCompositeOperation='screen';c.globalAlpha=.22;
        stamp(c,scratch,frame.pixels,d,false);c.restore();
        plate(c,x+14,y+373,420,101,true);
        plate(c,x+461,y+373,168,101,true);
      }
      continue;
    }
    if(id==='battle-background' && art) {
      const [left,top,width,height]=d.origin;
      c.imageSmoothingEnabled=true;
      c.drawImage(art,left,top,width,height);continue;
    }
    if(pixel && layout?.id==='park' && id==='map-decoration-Spirit_0') continue;
    if(pixel && (id==='ending-summary-background' || id==='ending-choice-background')) {
      drawWorld(c,stage.render());
      c.fillStyle='#101424a3'; c.fillRect(0,0,640,480);
      // Keep the scroll, choice wording and palette fades intact.
      c.save();c.beginPath();c.roundRect(18,10,604,460,4);c.clip();
      stamp(c,scratch,frame.pixels,d,false);c.restore();
      box(c,18,10,604,460,3,'transparent',honey);continue;
    }
    if(id==='event-frame') {
      if(pixel) drawWorld(c,stage.render());
      c.fillStyle='#08182894'; c.fillRect(0,0,640,480);
      plate(c,55,19,530,440,pixel);
      box(c,66,300,508,121,2,'#091924','#d1aa6c');
      continue;
    }
    if(id==='event-talk') {
      box(c,x,y,w,h,pixel?0:4,'#122435','#c4a16b'); continue;
    }
    if(id==='event-background' && x>3 && y>3 && w>=200) {
      plate(c,x-4,y-4,w+8,h+8,pixel);
    }
    if(/^(tracking|hammer|gas|fist|firebee|fire)-background$/.test(id)){
      c.save();c.beginPath();c.rect(x,y,w,h);c.clip();
      if(pixel) drawWorld(c,stage.arena(id.split('-')[0]),id==='fire-background');
      else {
        const wash=c.createLinearGradient(0,0,640,480);
        wash.addColorStop(0,'#306988');wash.addColorStop(1,'#10233b');
        box(c,0,0,640,480,0,wash);
        for(let i=0;i<650;i+=20)for(let j=0;j<480;j+=20) {
          box(c,i+j%40/2,j,2,2,1,'#a7e3ff51');
        }
      }
      // The title, score panels and feedback boxes are baked into the
      // first and last strips. Preserve them even during the fire shake.
      const top=d.origin[1];
      plate(c,90,41+top,460,362,pixel);
      c.beginPath();
      if(!pixel || id==='firebee-background' || id==='hammer-background') c.rect(96,47+top,448,350);
      c.rect(490,top,119,37);
      if(['gas-background','tracking-background','firebee-background'].includes(id)) c.rect(202,410+top,217,69);
      c.clip();
      stamp(c,scratch,frame.pixels,d,!pixel);
      c.restore();
      if(['hammer-background','fist-background','firebee-background'].includes(id)){
        plate(c,418,420+top,142,43,pixel);
        type(c,'得分',447,442+top,15,honey);
      }
      continue;
    }
    if(/^(tracking|hammer|gas|fist|firebee|fire)-board$/.test(id)){
      plate(c,x-5,y-5,w+10,h+10,pixel);
      if(pixel && ['tracking-board','gas-board','fist-board','fire-board'].includes(id)){
        c.save();c.beginPath();c.rect(x,y,w,h);c.clip();
        c.translate(0,d.origin[1]-(id==='fire-board'?69:51));
        drawWorld(c,stage.arena(id.split('-')[0]),id==='fire-board');
        c.restore();continue;
      }
      if(art && !pixel){
        const [left,top,width,height]=d.origin;
        c.imageSmoothingEnabled=true;
        c.drawImage(art,left,top,width,height);continue;
      }
    }
    if(id==='menu-background' && (pixel || art)){
      backdrop(c,stage,art);title(c,pixel); plate(c,222,126,185,206,pixel);continue;
    }
    if(/^menu-\d$/.test(id)){
      button(c,x,y,w,h,menuNames[Number(id.at(-1))],d.frame,pixel);continue;
    }
    if(id==='main-options-background' && (pixel||art)){
      backdrop(c,stage,art);options(c,true,pixel);continue;
    }
    if(id==='options-background' && (pixel||art)) {
      backdrop(c,stage,art);
      if(volume) options(c,false,pixel);
      else if(frame.draws.some(a=>a.id==='options-0')) plate(c,168,87,278,246,pixel);
      else stamp(c,scratch,frame.pixels,d,true);
      continue;
    }
    if(/^options-\d$/.test(id)){
      button(c,x,y,w,h,optionNames[Number(id.at(-1))],d.frame,pixel);continue;
    }
    if(id.startsWith('length-')){
      button(c,x+1,165,w-3,22,id.slice(7),d.frame,pixel);continue;
    }
    if(/^(main-)?volume-track$/.test(id)) {
      box(c,x,y+h/2-3,w,6,3,'#07162b','#b9965e');continue;
    }
    if(/^(main-)?volume-thumb$/.test(id)) {
      box(c,x,y,w,h,pixel?0:3,honey,cream);continue;
    }
    if(id==='main-options-back'||id==='options-back'){
      button(c,x,y,w,h,'返回',Number(d.resource.includes('backb')),pixel);continue;
    }
    if(id==='hp-frame'){
      box(c,x,y,w,h,6,'#08121d','#b79260');continue;
    }
    if(id==='hp-bar'){
      box(c,x,y,w,h,3,'#fa5658');box(c,x+1,y+1,w-1,2,1,'#ffa484');continue;
    }
    if(id==='pm06a012'){hud(c,pixel);continue;}
    if(id==='pm06a010'){status(c,pixel);continue;}
    if(id==='pm06a011'||id==='pm06a013'){c.fillStyle='#be965b';c.fillRect(x,y,w,h);continue;}
    if(/^hud-\d$/.test(id)){button(c,x,y,w,h,hudNames[Number(id.at(-1))],d.frame,pixel);continue;}
    if(id==='map-player' && pixel) {
      c.fillStyle='#20202959';c.beginPath();c.ellipse(319,245,23,8,0,0,Math.PI*2);c.fill();
    }
    if(id==='profile-background' && (pixel||art)) {
      if(pixel) backdrop(c,stage,art);
      else {
        c.drawImage(art,art.width*.41,art.height*.08,art.width*.59,art.height*.59,0,0,640,480);
        c.fillStyle='#071c3366';c.fillRect(0,0,640,480);
      }
      plate(c,36,79,198,83,pixel);plate(c,262,79,273,148,pixel);plate(c,262,254,273,148,pixel);
      type(c,'姓名',64,107,14,honey);type(c,'生日',291,108,14,honey);
      type(c,'月',326,141,14,honey);type(c,'日',326,191,14,honey);
      type(c,'血型',291,278,14,honey);continue;
    }
    if(id==='profile-name') { button(c,x,y,w,h,'重新命名',d.frame,pixel); continue; }
    if(id==='profile-male'||id==='profile-female'){
      button(c,x,y,w,h,id==='profile-male'?'男':'女',d.frame,pixel);continue;
    }
    if(id.startsWith('profile-actor-')) {
      c.fillStyle='#15112770';c.beginPath();c.ellipse(117,338,43,9,0,0,Math.PI*2);c.fill();
    }
    stamp(c,scratch,frame.pixels,d,!pixel);
  }
  } finally { c.restore(); }
}
