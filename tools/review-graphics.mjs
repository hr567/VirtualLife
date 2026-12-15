// Local visual QA only. This page is never part of the deployed application.
import {readdir,writeFile,copyFile,mkdir} from 'node:fs/promises';
import {join,relative,resolve,basename} from 'node:path';
import {tmpdir} from 'node:os';

const root=resolve(process.argv[2]??process.env.PLAYWRIGHT_OUTPUT_DIR??join(tmpdir(),'virtual-life-web-qa'));
// Merge reruns by filename, preferring later captures from a corrected build.
await mkdir(root,{recursive:true});
for(const run of process.argv.slice(3)){
  for(const file of await readdir(run,{recursive:true})){
    if((file.endsWith('.png')||file.endsWith('viewport-loads.json'))&&!file.includes('failed')&&!file.includes('.playwright-artifacts'))
      await copyFile(join(run,file),join(root,basename(file)));
  }
}
const files=await readdir(root,{recursive:true});
const scenes={
  'map-park':'公园', 'map-study':'校园', 'map-social':'都市', 'map-business':'商业区',
  'map-acient':'古代', 'map-desert':'沙漠', 'map-play':'游乐场', 'map-lost':'小镇',
  'activity-battle-ordinary-playing':'普通战斗', 'final-combat':'最终战斗',
  'activity-minigame-tracking-choose':'五物追踪', 'activity-minigame-hammer-playing':'打地鼠',
  'activity-minigame-gas-playing':'捕鱼', 'activity-minigame-fist-playing':'拳击',
  'activity-minigame-fire-playing':'钻木取火', 'activity-minigame-firebee-playing':'飞行',
  'activity-minigame-spirit-slots-spinning':'神灵转盘', 'activity-event-choice':'地图事件',
  'activity-event-n1-choice':'事件选择', 'activity-ending-summary':'结局评价开场',
};
const labels=['2D 原版','2DHD 高清','3D 像素立体'];
function screenshot(file){
  const name=files.find(f=>f.endsWith(file+'.png'));
  if(!name) throw new Error('Missing screenshot '+file+' in '+root);
  return relative(root,join(root,name)).split(/[\\/]/).map(encodeURIComponent).join('/');
}
const gallery=Object.entries(scenes).map(([id,title])=>[title,['2d','2dhd','3d'].map(style=>screenshot(style+'-'+id))]);
gallery.unshift(['主菜单',['original-menu','hd-menu','pixel-menu'].map(screenshot)],
  ['游戏选项',['original-options','hd-options','pixel-options'].map(screenshot)],
  ['公园起点',['original-map','hd-map','pixel-map'].map(screenshot)]);
const page=`<!doctype html>
<html lang="zh-CN">
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>虚拟人生 · 三种画风对照</title>
<style>
*{box-sizing:border-box}
body{margin:0;background:#101820;color:#f6e9c9;font:16px system-ui,sans-serif}
main{max-width:1520px;margin:auto;padding:20px 3vw}
header,nav{display:flex;align-items:center;gap:12px;flex-wrap:wrap}
header{justify-content:space-between;border-bottom:1px solid #796b4c;padding-bottom:12px}
h1{font-size:22px;letter-spacing:.06em;margin:.4em 0}
nav{margin:18px 0}button,select{border:1px solid #8c7c5b;background:#162634;color:inherit;font:inherit;padding:.45em .78em;border-radius:5px;cursor:pointer}
button:hover,button[aria-pressed=true]{background:#ffda8b;color:#172431}
section{display:flex;align-items:flex-start;gap:12px}
figure{margin:0;flex:1;min-width:0}figure:only-child{max-width:1080px;margin:auto}
img{width:100%;height:auto;display:block;object-fit:contain;background:#060b11}
figcaption{color:#e8bc73;padding:7px 0}small{color:#abb8c8}
@media(max-width:850px){section{display:block}figure{margin-bottom:15px}}
</style>
<main>
<header><h1>虚拟人生 · 画风对照</h1><select aria-label="场景"></select></header>
<nav aria-label="显示模式"></nav>
<section></section>
<p><small>本地实机截图　← → 切换场景　1 / 2 / 3 单图查看　0 并排对照</small></p>
</main>
<script>
const entries=${JSON.stringify(gallery)},labels=${JSON.stringify(labels)};
const select=document.querySelector('select'),stage=document.querySelector('section'),nav=document.querySelector('nav');
for(const [title] of entries) select.add(new Option(title));
let mode=0;
function show(next=mode){
  mode=next;
  const [scene,files]=entries[select.selectedIndex];
  stage.replaceChildren();
  Array.from(nav.children).forEach((b,i)=>b.setAttribute('aria-pressed',String(i===mode)));
  files.forEach((path,i)=>{
    if(mode && i!==mode-1) return;
    const figure=document.createElement('figure'),caption=document.createElement('figcaption'),img=new Image();
    caption.textContent=labels[i];img.alt=scene+' · '+labels[i];img.src=path;
    figure.append(caption,img);stage.append(figure);
  });
}
['并排对照',...labels].forEach((label,i)=>{
  const b=document.createElement('button');b.textContent=label;b.onclick=()=>show(i);nav.append(b);
});
select.onchange=()=>show();
document.addEventListener('keydown',e=>{
  if(e.target===select || e.ctrlKey || e.metaKey || e.altKey) return;
  if(/^[0-3]$/.test(e.key)) show(Number(e.key));
  if(e.key==='ArrowLeft'||e.key==='ArrowRight'){
    select.selectedIndex=(select.selectedIndex+(e.key==='ArrowLeft'?-1:1)+entries.length)%entries.length;show();
  }
});
show();
</script></html>`;
await writeFile(join(root,'index.html'),page);
console.log(gallery.length+' comparisons: '+join(root,'index.html'));
