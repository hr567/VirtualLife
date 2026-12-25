// Local contact sheet and player. Use the shipped page, without browser tests
// or the game clock, to inspect contours and offsets one texel at a time.
import sharp from 'sharp';
import {mkdir,writeFile,readFile,copyFile} from 'node:fs/promises';
import {join} from 'node:path';
const dir=process.argv[2]??'output/frames';
await mkdir(dir,{recursive:true});
const source='graphics-2dhd/assets/stages/pixels.webp';
await copyFile(source,join(dir,'cast.webp'));
const {actors,spirits,monsters}=JSON.parse(await readFile('frontend/client/artwork/reference/index.json','utf8'));
const clips=JSON.parse(await readFile('graphics-2dhd/assets/stages/clips.json','utf8'));
const range=(start,n)=>Array.from({length:n},(_,i)=>i+start);
const rows=[
 ['行走 · 前',range(0,24)],['行走 · 后',range(24,24)],['待机',range(48,8)],
 ['转身',[0,56,57,58,59,24,62,63,62,24,59,58,57,56,0,60,61,60,0]],
 ['出招',range(64,12)],['下蹲',[48,76,77,78,79,80,81,81,80,79,78,77,76,48]],
 ['挥手',[48,82,83,84,85,86,87,86,85,84,85,86,87,86,85,84,83,82,48]],
 ['使用道具',[48,88,89,90,91,90,89,88,48]],['跳跃',[48,76,92,93,94,95,94,93,92,76,48]],
 ['全部图格',range(0,96)]
];
const names=[...actors,...[...spirits,...monsters.sort(),'xma01.flc'].map(n=>n.split('/').at(-1).slice(0,-4))];
const css=`
:root{color-scheme:dark;font:16px/1.55 system-ui,sans-serif;background:#091323;color:#ffefd1}
body{max-width:1080px;margin:0 auto;padding:4vw 4vw 6vw}
header,nav,.controls{display:flex;align-items:center;flex-wrap:wrap;gap:12px}
header{justify-content:space-between}h1{font-size:clamp(20px,4vw,30px);letter-spacing:.08em;margin:0}
button,select,a{font:inherit;color:inherit;border:1px solid #4d687f;border-radius:4px;background:#122439;padding:6px 12px;text-decoration:none;cursor:pointer}
@media(max-width:620px){#seek{order:5;flex-basis:100%;width:100%}.controls{gap:6px;justify-content:space-between}.controls button{padding-inline:8px}}
button:hover,a:hover,button[aria-pressed=true]{background:#28445b;border-color:#eeb75e}
nav{margin:18px 0}select{min-width:120px}
canvas{image-rendering:pixelated}#stage{display:block;width:100%;background:radial-gradient(ellipse at 50% 70%,#3c5361,#152a3a);border-block:1px solid #4d687f}
input{width:min(100%,530px);flex:1;accent-color:#eeb75e}output{font:16px monospace;color:#ffd790}
.controls{margin:14px 0}p{color:#b0bfca}
#keys{display:flex;overflow-x:auto;gap:4px;scrollbar-color:#47576c #172437}
#keys button{border-color:transparent;padding:0;background:#223344;flex:none;font:14px/1.75 monospace}
#keys [aria-pressed=true]{border-color:#ffd790;background:#355468}
#keys canvas{display:block;width:76px}.units{display:flex;flex-wrap:wrap;gap:4px}#list button{padding:4px}
#list canvas{width:48px;display:block}#list button{font:12px monospace}
`;
const html=`<!doctype html><html lang="zh-CN"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>虚拟人生 · 逐帧检查</title><style>${css}</style>
<header><h1>虚拟人生　<span style="color:#eebb77">2DHD</span></h1><a href="cast.webp">打开原始图集</a></header>
<nav><select id="unit" aria-label="角色"></select><select id="action" aria-label="动作"></select>
<button id="mirror" aria-pressed="false">水平翻转</button><button id="guides" aria-pressed="true">脚点参考线</button>
<select id="rate" aria-label="帧率"><option>4 FPS</option><option>8 FPS</option><option selected>12 FPS</option><option>24 FPS</option></select></nav>
<canvas id="stage" width="960" height="360"></canvas>
<div class="controls"><button id="play">暂停</button><button id="prev">上一帧</button>
<input id="seek" type="range" aria-label="动作帧" value="0" min="0" max="23"><button id="next">下一帧</button>
<output id="frame"></output></div><div id="keys"></div>
<p>点击图格或按方向键逐帧查看，空格键暂停。左右小图分别是上一帧与下一帧。这里显示的是未打光的图稿，游戏中的速度、跳跃高度、特效和镜头由游戏时钟驱动。</p>
<section id="list"></section>
<script type="module">
const names=${JSON.stringify(names)}, rows=${JSON.stringify(rows)}, clips=${JSON.stringify(clips)};
const $=id=>document.getElementById(id);
for(const b of document.querySelectorAll("button"))b.disabled=true;
const atlas=new Image();atlas.src='cast.webp';await atlas.decode();
const unit=$('unit'),action=$('action'),seek=$('seek'),keys=$('keys'),stage=$('stage');
names.forEach((n,i)=>unit.add(new Option(n,i)));
rows.forEach(([n],i)=>action.add(new Option(n,i)));
function sprite(id,k){
 if(id<58)return [40*k,id*48,40,48];
 if(id===113)return [128*k,3872,128,128];
 const p=(id-58)*16+k;return [p%60*64,2784+Math.floor(p/60)*64,64,64]
}
function draw(ctx,id,k,cx,y,scale,flip){
 const [x,top,w,h]=sprite(id,k);
 ctx.save();ctx.imageSmoothingEnabled=false;ctx.translate(cx,y);
 if(flip)ctx.scale(-1,1);
 ctx.drawImage(atlas,x,top,w,h,-w*scale/2,-h*scale,w*scale,h*scale);ctx.restore();
}
const active=id=>$(id).getAttribute('aria-pressed')==='true';
function tile(id,k,fn,caption){
 const b=document.createElement('button'),c=document.createElement('canvas');
 const [,,w,h]=sprite(id,k);c.width=w;c.height=h;draw(c.getContext('2d'),id,k,w/2,h,1,active('mirror')&&caption===k);
 b.append(c,String(caption));b.onclick=fn;return b
}
let pose=[],running=true,then=0;
function jump(index){
 const id=+unit.value,i=(index+pose.length)%pose.length;
 seek.value=i;
 const ctx=stage.getContext('2d');ctx.clearRect(0,0,960,360);
 const scale=id<58?6:id<113?4:2,flip=active('mirror');
 if(active('guides')){
  ctx.fillStyle='#ffc97688';ctx.fillRect(0,324-scale,960,1);ctx.fillRect(480,0,1,360)
 }
 for(const j of [-1,1])draw(ctx,id,pose[(i+pose.length+j)%pose.length],480+j*302,324,Math.ceil(scale*.5),flip);
 draw(ctx,id,pose[i],480,324,scale,flip);
 $('frame').value=(i+1)+' / '+pose.length+'　#'+pose[i];
 const b=keys.children[i];keys.querySelector('[aria-pressed=true]')?.setAttribute('aria-pressed',false);b.setAttribute('aria-pressed',true);
 if(b.offsetLeft-keys.offsetLeft-keys.scrollLeft<0||b.offsetLeft-keys.offsetLeft+b.offsetWidth>keys.scrollLeft+keys.clientWidth)
  keys.scrollLeft=b.offsetLeft-keys.offsetLeft-keys.clientWidth/2;
}
function toggle(v){running=v;$('play').textContent=v?'暂停':'播放'}
function load(i=0){
 const id=+unit.value;action.disabled=id>=58;
 pose=id<58?rows[+action.value][1]:Array.from({length:clips[names[id]]},(_,i)=>i);
 seek.max=pose.length-1;
 keys.replaceChildren(...pose.map((k,j)=>tile(id,k,()=>{toggle(false);jump(j)},k)));
 jump(i)
}
for(const [start,end,title] of [[0,58,'人物'],[58,98,'精灵'],[98,114,'敌人与最终战']]){
 const h=document.createElement('h3');h.textContent=title;const list=document.createElement('div');list.className='units';
 $('list').append(h,list);
 for(let id=start;id<end;id++)list.append(tile(id,id<58?48:0,()=>{unit.value=id;load();window.scrollTo(0,0)},names[id]));
}
unit.onchange=action.onchange=()=>load();
for(const id of ['mirror','guides'])$(id).onclick=()=>{$(id).setAttribute('aria-pressed',!active(id));load(+seek.value)};
$('play').onclick=()=>toggle(!running);
$('prev').onclick=()=>{toggle(false);jump(+seek.value-1)};$('next').onclick=()=>{toggle(false);jump(+seek.value+1)};
seek.oninput=()=>{toggle(false);jump(+seek.value)};
document.onkeydown=e=>{
 if(e.target.matches('input,select'))return;
 const name={ArrowLeft:'prev',ArrowRight:'next',' ':'play'}[e.key];if(name){e.preventDefault();$(name).click()}
};
function tick(ms){if(running&&ms-then>=1000/parseInt($('rate').value)){then=ms;jump(+seek.value+1)}requestAnimationFrame(tick)}
load();for(const b of document.querySelectorAll("button"))b.disabled=false;requestAnimationFrame(tick);
</script></html>`;
await writeFile(join(dir,'index.html'),html);
const page=await sharp(source).ensureAlpha().raw().toBuffer();
const strip=Buffer.alloc(12*40*6*48*4);
const display=[
 [28,range(0,12)],[29,range(24,12)],[5,range(64,12)],
 [40,[48,76,77,78,79,80,81,80,79,78,77,76]],
 [2,[48,82,83,84,85,86,87,86,85,84,83,82]],
 [43,[48,76,92,93,94,95,95,94,93,92,76,48]]
];
function stamp(buffer,pitch,x,y,id,k){
 for(let row=0;row<48;row++){
  const start=((id*48+row)*3840+40*k)*4;
  page.copy(buffer,((y+row)*pitch+x)*4,start,start+160);
 }
}
for(const [row,[id,keys]] of display.entries())keys.forEach((key,j)=>stamp(strip,480,j*40,row*48,id,key));
await sharp(strip,{raw:{width:480,height:288,channels:4}}).flatten({background:'#23384a'}).resize(1440,null,{kernel:'nearest'}).png().toFile(join(dir,'poses.png'));
// Lossless 24-frame animation, nine independently timed character samples.
const ids=[28,29,5,40,2,43,17,21,14], frames=24, width=168, height=180;
const pixels=Buffer.alloc(width*height*4*frames);
for(let frame=0;frame<frames;frame++){
 for(const [n,id] of ids.entries()){
  const pose=n<2?frame+n*24:n===6?rows[7][1][Math.floor(frame*9/24)]:n===7?frame:n===8?rows[3][1][Math.floor(frame*19/24)]:display[n][1][frame>>1];
  const y=frame*height+Math.floor(n/3)*60+9;
  stamp(pixels,width,n%3*56+8,y-(n===5?[0,0,0,4,9,12,12,9,4,0,0,0][frame>>1]:0),id,pose);
 }
}
const scaled=await sharp(pixels,{raw:{width,height:height*frames,channels:4}})
 .resize(width*4,null,{kernel:'nearest'}).flatten({background:'#193449'}).raw().toBuffer();
await sharp(scaled,{raw:{width:width*4,height:height*frames*4,pageHeight:height*4,channels:3}})
 .webp({lossless:true,loop:0,delay:83}).toFile(join(dir,'motion.webp'));
const encoded=await sharp(join(dir,'motion.webp'),{animated:true}).metadata();
if(encoded.pages!==frames||encoded.pageHeight!==height*4)throw Error('Incorrect animation length');
