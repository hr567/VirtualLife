// Compare the local animation build with an earlier HD-2D review.
// Both directories are outside the distribution, including the screen captures.
import {readdir,readFile,writeFile} from 'node:fs/promises';
import {existsSync} from 'node:fs';
import {basename,join,relative} from 'node:path';
import {createHash} from 'node:crypto';
import assert from 'node:assert/strict';
import sharp from 'sharp';
import {shot} from '../../../graphics-2dhd/tools/hd2d.mjs';
import {scenes} from '../../../frontend/client/artwork/tools/catalog.mjs';
const dest=process.argv[2]??'output/frames';
const baseline=process.argv[3]??'output/hd2d';
const local=name=>join(dest,name);
const old=name=>join(baseline,name);
const url=file=>relative(dest,file).replaceAll('\\','/');
const json=async file=>JSON.parse(await readFile(file,'utf8'));
const manifest=await json('dist/assets/styles/manifest.json');
const before=await json(local('before/manifest.json'));
const changed=Object.keys({...before.resources,...manifest.resources}).filter(k=>before.resources[k]?.sha256!==manifest.resources[k]?.sha256);
assert.deepEqual(changed,['art/hd2d/pixels']);
const sha=bytes=>createHash('sha256').update(bytes).digest('hex');
const atlas=manifest.resources[changed[0]].sha256;
assert.equal(sha(await readFile(local('cast.webp'))),atlas);
for(const root of ['cached','test','approved']){
 const m=await json(local(root+'/assets/styles/manifest.json'));
 assert.deepEqual(m.resources,manifest.resources);
}
const sceneBefore=await json(old('release/checks.json'));
const review=process.argv[4]??'final';
const sceneNow=await json(local(review+'/checks.json'));
assert.deepEqual(sceneNow.errors,[]);
const labels=new Map(scenes().filter(s=>s.id.includes('/')).map(s=>[s.id,shot(s).title]));
const prev=new Map(sceneBefore.records.map(r=>[r.file,r]));
assert.equal(prev.size,830);
assert.equal(new Set(sceneNow.records.map(r=>r.file)).size,830);
const shots=sceneNow.records.map(({file,scene,style,time,sha256})=>{
 const prior=prev.get(file);
 return {name:labels.get(scene)+' · '+scene+' · '+time+' ms',style,time,scene,old:prior.sha256,next:sha256,match:prior.sha256===sha256,
  before:url(old('release/'+file)),after:review+'/'+file};
});
const story=shots.filter(r=>r.style==='2dhd');
assert.equal(story.length,498);
for(const scene of labels.keys()){
 const sequence=story.filter(r=>r.scene===scene);
 assert.deepEqual(sequence.map(r=>r.time).sort((x,y)=>x-y),[0,1200,2800]);
 assert.equal(new Set(sequence.map(r=>r.next)).size,3);
}
async function inventory(dir){
 const paths=await readdir(dir,{recursive:true});
 return new Map(paths.filter(p=>p.endsWith('.png')&&!p.includes('test-failed')&&!p.includes('.playwright')).map(p=>[basename(p),join(dir,p)]));
}
const existing=(await json(old('comparison.json'))).compared;
const previous=new Map(existing.map(c=>[c.name,old(c.after)]));
const current=await inventory(local('game'));
for(const [k,p] of await inventory(old('checked-graphics')))if(!previous.has(k))previous.set(k,p);
const digest=async p=>{
 const {data,info}=await sharp(p).removeAlpha().raw().toBuffer({resolveWithObject:true});
 return [info.width,info.height,sha(data)].join('/');
};
async function compare(a,b){
 const matches=[];
 for(const [k,p] of b)if(a.has(k)){
  const before=a.get(k),left=await digest(before),right=await digest(p);
  matches.push({name:k,before:url(before),after:url(p),old:left,next:right,match:left===right});
 }
 return matches;
}
const game=await compare(previous,current);
const repeat=await compare(previous,await inventory(local('display-again')));
const viewport=game.filter(s=>!(/^(2d-|3d-|original-|pixel-|hd-|2dhd-)/.test(s.name)));
const viewportDiffs=[];
for(const r of viewport.filter(r=>!r.match)){
 const raw=file=>sharp(local(file)).removeAlpha().raw().toBuffer();
 const [a,b]=await Promise.all([raw(r.before),raw(r.after)]);
 const w=Number(r.old.split('/')[0]);
 let count=0,left=w,top=a.length,right=0,bottom=0;
 assert.equal(r.old.split('/').slice(0,2).join('/'),r.next.split('/').slice(0,2).join('/'));
 for(let i=0;i<a.length;i+=3){
  if(a.readUIntBE(i,3)===b.readUIntBE(i,3))continue;
  const x=i/3%w,y=Math.floor(i/3/w);
  left=Math.min(x,left);right=Math.max(x,right);
  top=Math.min(y,top);bottom=Math.max(y,bottom);count++;
 }
 viewportDiffs.push({name:r.name,left,top,right,bottom,count,matchedOnRepeat:repeat.some(t=>t.name===r.name&&t.match)});
}
const cache=await compare(current,await inventory(local('portrait')));
// A new game may spend a different number of presentation ticks on the
// creation screen. Record whole-screen differences even if the HUD matches.
const portraitRects=[];
for(const name of ['2dhd-map-park.png','hd-map.png']){
 const item=cache.find(r=>r.name===name);
 assert.ok(item?.old.startsWith('1100/820/'));
 const bounds={left:918,top:75,width:152,height:190};
 const region=async file=>sha(await sharp(local(file)).extract(bounds).removeAlpha().raw().toBuffer());
 const a=await region(item.before),b=await region(item.after);
 portraitRects.push({name,bounds,old:a,next:b,match:a===b});
}
const controls=await compare(await inventory(old('controls')),await inventory(local('controls')));
const unchanged=game.filter(c=>/^(2d-|3d-|original-|pixel-)/.test(c.name));
const references=shots.filter(s=>s.style!=='2dhd');
const hd=[...game.filter(s=>/^(hd-|2dhd-)/.test(s.name)),...controls];
const counts=rows=>({total:rows.length,same:rows.filter(r=>r.match).length,different:rows.filter(r=>!r.match).map(r=>r.name)});
const summary={review,changed,atlas,game:counts(unchanged),viewport:counts(viewport),repeat:counts(repeat),reference:counts(references),portrait:counts(cache),portraitRects:counts(portraitRects),hd:hd.length,story:story.length,changedStory:story.filter(s=>!s.match).length};
await writeFile(local('diff.json'),JSON.stringify({summary,shots,game,cache,portraitRects,controls,viewportDiffs,repeat},null,2));
const sceneGroups=Array.from(labels.keys()).map(id=>story.filter(r=>r.scene===id).sort((a,b)=>a.time-b.time));
const text=({same,total})=>same+' / '+total;
const figure=item=>`<article><h3>${item.name}</h3><div class="pair">${['before','after'].map((k,i)=>`<a href="${item[k]}"><img loading="lazy" src="${item[k]}" alt="${item.name}"><small>${i?'本轮':'上一版'}</small></a>`).join('')}</div></article>`;
const group=g=>`<article><h3>${labels.get(g[0].scene)}　${g[0].scene}</h3>${['before','after'].map((k,i)=>`<div class="story">${g.map(item=>`<a href="${item[k]}"><img loading="lazy" src="${item[k]}" alt="${item.name}"><small>${i?'本轮':'上一版'}　${item.time} ms</small></a>`).join('')}</div>`).join('')}</article>`;
const benchmarks=[];
for(const name of ['native','swiftshader'])if(existsSync(local(name+'/performance.json'))){
 const record=await json(local(name+'/performance.json'));
 benchmarks.push(`<p><a href="${name}/performance.json">${name}</a>　${record.samples.map(r=>r.width+' × '+r.height+'　'+r.meanFps.toFixed(1)+' FPS').join('　')||'本机未取得有效样本'}</p>`);
}
const html=`<!doctype html><html lang="zh-CN"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>虚拟人生 · 2DHD 同场景对照</title>
<style>
:root{background:#0a1523;color:#faebd0;font:16px/1.7 system-ui,sans-serif;color-scheme:dark}
body{max-width:1240px;margin:auto;padding:3vw}h1{font-size:1.7em}h2{margin-top:2em;border-bottom:1px solid #345067}
h3{font-weight:500;color:#c5ddec;font-size:1em}a{color:#f9c478;text-decoration:none}
nav{display:flex;flex-wrap:wrap;gap:18px}p{color:#bfd1de}
.pair,.story{display:grid;grid-template-columns:repeat(2,1fr);gap:8px}.story{grid-template-columns:repeat(3,1fr)}
img{width:100%;display:block}small{color:#c3d5e8}
input{font:inherit;max-width:96%;width:24em;padding:6px;border:1px solid #417493;background:#102239}
article{margin-block:26px}article a{min-width:0}
@media(max-width:650px){.pair{display:block}.pair a{display:block;margin-bottom:8px}h3{word-break:break-all}small{font-size:11px}}
</style>
<h1>虚拟人生　2DHD 同场景对照</h1>
<nav><a href="index.html">逐帧查看器</a><a href="motion.webp">动作预览</a><a href="#play">游戏画面</a><a href="#story">剧情和结局</a><a href="${review}/index.html">三种画风</a><a href="diff.json">逐图校验数据</a></nav>
<p>在同一台电脑使用 Chromium 软件 WebGPU。旧版来自上次本地验收目录，点击任意图可看原始尺寸。对照覆盖游戏渲染区域，鼠标位置也包含在像素比对中。</p>
<p>原版与 3D 的剧情和结局共 ${text(summary.reference)} 张像素相同，游戏和设置等同名截图共 ${text(summary.game)} 张相同。启用头像缓存前后 ${text(summary.portrait)} 张全屏相同，${text(summary.portraitRects)} 个头像区域相同。增强资源映射中只有 ${changed.join('、')} 变化。</p>
<p>另外 ${text(summary.viewport)} 张视口和显示测试图首次像素一致。单独复验的 ${text(summary.repeat)} 张与基线一致。详情见逐图数据的 viewportDiffs。${existsSync(local('pointer.png'))?'<a href="pointer.png">左上角鼠标对照</a>':''}</p>
<p>58 套人物，每套 96 个姿势图格。40 套精灵和 15 套普通敌人沿用原动画节奏，最终战另外保留 12 帧。498 张 2DHD 演出截图中有 ${summary.changedStory} 张与上版不同。三次取样用于比较关键姿势和构图，无法代表每个过渡帧。</p>
${benchmarks.length?'<h2>浏览器动画回调采样</h2><p>同一台电脑改变视口，手机分辨率测量不代表真机帧率。</p>'+benchmarks.join(''):''}
<h2 id="play">游戏画面</h2><input type="search" placeholder="按名称筛选游戏或剧情" aria-label="筛选画面">
${hd.sort((a,b)=>a.name.localeCompare(b.name)).map(item=>figure(item)).join('')}
<h2 id="story">114 项事件与 52 个结局</h2>${sceneGroups.map(group).join('')}
<script>document.querySelector('input').oninput=e=>{for(const a of document.querySelectorAll('article'))a.hidden=!a.firstElementChild.textContent.toLowerCase().includes(e.target.value.toLowerCase())}</script></html>`;
await writeFile(local('compare.html'),html);
console.log(summary);
if(viewportDiffs.some(t=>!t.matchedOnRepeat)||summary.reference.different.length||summary.game.different.length||summary.portraitRects.different.length||cache.find(r=>r.name==='2dhd-map-park.png')?.match!==true)process.exitCode=1;
