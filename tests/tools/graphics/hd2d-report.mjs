// Compare an existing pre-change capture set with this build, without
// including the review site or test API in the production distribution.
import {readFile,writeFile,readdir} from 'node:fs/promises';
import {join,basename,relative} from 'node:path';
import {createHash} from 'node:crypto';
import sharp from 'sharp';
import {scenes} from '../../../frontend/client/artwork/tools/catalog.mjs';
import {environments,shot} from '../../../graphics-2dhd/tools/hd2d.mjs';

const root=process.argv[2]??'output/hd2d';
const file=name=>join(root,name);
const read=name=>readFile(file(name),'utf8').then(JSON.parse);
const previous=await read('base/manifest.json');
const current=JSON.parse(await readFile('dist/assets/styles/manifest.json','utf8'));
const tracked=Object.entries(previous.resources).filter(([name])=>!name.startsWith('map/'));
const changed=tracked.filter(([name,{sha256}])=>current.resources[name]?.sha256!==sha256).map(([name])=>name);
const review=process.env.HD2D_SHOTS??'final';
if(!/^[a-z0-9_-]+$/i.test(review))throw Error('Invalid review directory');
const records=await read(review+'/checks.json');
const samples=await read('swiftshader/performance.json');
const sheets=await read(review+'/sheets.json');
const version=previous.version;
if(![3,4].includes(version)||current.version!==4||records.records.length!==830||records.errors.length)
 throw Error('Expected verified source pack, v4 production and all 830 captures');
const available=new Set();
for(const run of ['base/game','reference',...process.argv.slice(3)]){
 for(const path of await readdir(file(run),{recursive:true}).catch(error=>{
    if(error.code==='ENOENT')return [];
    throw error;
 }))available.add(run+'/'+path.replaceAll('\\','/'));
}
const gameFiles=new Map();
for(const run of process.argv.slice(3)){
 for(const path of available)if(path.startsWith(run+'/')&&path.endsWith('.png')&&!path.includes('test-failed')&&!path.includes('.playwright'))
    gameFiles.set(basename(path),path);
}
const digest=async name=>{
 const {data,info}=await sharp(file(name)).removeAlpha().raw().toBuffer({resolveWithObject:true});
 return [info.width,info.height,createHash('sha256').update(data).digest('hex')].join('/');
};
const comparisons=[];
for(const [name,path] of gameFiles){
 const before='base/game/'+name;
 if(!available.has(before))continue;
 const old=await digest(before),next=await digest(path);
 comparisons.push({name,before,after:path,old,next,match:old===next});
}
const unchanged=comparisons.filter(c=>/^(2d-|3d-|original-|pixel-)/.test(c.name));
const mismatches=unchanged.filter(c=>!c.match);
const viewportShots=comparisons.filter(c=>!c.name.match(/^(2d-|2dhd-|3d-|original-|pixel-|hd-)/));
for(const c of mismatches) {
 const path='reference/'+c.name;
 if(!available.has(path))continue;
 c.reference=path;
 c.referenceDigest=await digest(path);
 c.referenceMatches=c.referenceDigest===c.next;
}
const models=scenes().map(scene=>({id:scene.id,cells:scene.cells?.length,...shot(scene)}));
const shotsById=new Map();
for(const row of records.records){
 if(!shotsById.has(row.scene))shotsById.set(row.scene,[]);
 shotsById.get(row.scene).push(row);
}
const cellRows=scenes().flatMap(s=>(s.cells??[]).map(([x,y,event],index)=>[s.id,index,x,y,event]));
await writeFile(file('coordinates.csv'),['map,index,x,y,event',...cellRows.map(c=>c.join(','))].join('\r\n')+'\r\n');
const link=(href,label)=>'<a href="'+href+'">'+label+'</a>';
const source=name=>relative(root,join('graphics-2dhd/assets/stages',name+'.blend')).replaceAll('\\','/');
const table=models.map(scene=>{
 const {model,actor,partner,id,action,title,cells}=scene;
 const frames=shotsById.get(id)??[];
 const urls=frames.map(r=>link(review+'/'+r.file,r.style==='2dhd'?r.time+' ms':r.style==='2d'?'原版':'3D'));
 if(cells)for(const [suffix,name] of [['map-','实景'],['overview-map-','浏览']]){
   const path=gameFiles.get('2dhd-'+suffix+id+'.png');
   if(path)urls.push(link(path,name));
 }
 return '<tr><td>'+id+'</td><td>'+(title|| (cells?cells+' 格':''))+'</td><td>'+link(source(model),model)+'</td><td>'+[actor,partner].filter(Boolean).join(' · ')+'</td><td>'+(actor?action:'')+'</td><td>'+urls.join('　')+'</td></tr>';
}).join('');
const inventory={models,stages:environments,previous:version,tracked:tracked.length,changed,
 compared:comparisons,identical:unchanged.length-mismatches.length,mismatches:mismatches.map(c=>c.name)};
await writeFile(file('comparison.json'),JSON.stringify(inventory,null,2));
const preview=(path,title)=>'<figure><a href="'+path+'"><img loading="lazy" src="'+path+'"></a><figcaption>'+title+'</figcaption></figure>';
const group=(title,content)=>'<article><h3>'+title+'</h3><div class="grid">'+content+'</div></article>';
const ids=['menu','options','map',...new Set([...gameFiles.keys()].filter(n=>n.startsWith('2dhd-')&&!n.includes('overview-')).map(n=>n.slice(5,-4)))];
const gallery=ids.map((id,n)=>{
 const names=n<3?['original-','hd-','pixel-']:['2d-','2dhd-','3d-'];
 const keys=names.map(s=>s+id+'.png');
 const images=[];
 if(gameFiles.has(keys[0]))images.push(preview(gameFiles.get(keys[0]),'2D 原版'));
 if(available.has('base/game/'+keys[1]))images.push(preview('base/game/'+keys[1],'修改前的 2DHD'));
 if(gameFiles.has(keys[1]))images.push(preview(gameFiles.get(keys[1]),'新版 2DHD'));
 if(gameFiles.has(keys[2]))images.push(preview(gameFiles.get(keys[2]),'3D'));
 return group(id,images.join(''));
}).join('');
const other=[...gameFiles].filter(([id])=>id.includes('overview')||id.includes('phone')||id.includes('wide')||id.startsWith('hd-state-'));
const samplesByType={
 maps:/^2dhd-map-/,
 overviews:/^2dhd-overview-map-/,
 activities:/^2dhd-(activity-|final-)/,
 controls:/^hd-state-/,
};
for(const [label,pattern] of Object.entries(samplesByType)){
 const entries=[...gameFiles].filter(([key])=>pattern.test(key)).sort(([a],[b])=>a.localeCompare(b));
 if(!entries.length)continue;
 const cols=entries.length>8?3:2,w=420,h=315;
 const thumbs=[];
 for(const [j,[,path]] of entries.entries()){
  const input=await sharp(file(path)).resize(w,h,{fit:'contain',background:'#050d18'}).png().toBuffer();
  thumbs.push({input,left:j%cols*(w+4),top:Math.floor(j/cols)*(h+4)});
 }
 await sharp({create:{width:cols*(w+4),height:Math.ceil(entries.length/cols)*(h+4),channels:3,background:'#122a40'}})
    .composite(thumbs).jpeg({quality:94,chromaSubsampling:'4:4:4'}).toFile(file(label+'.jpg'));
}
const page=`<!doctype html><html lang="zh-CN"><meta charset="utf-8"><meta name="viewport" content="width=device-width"><title>虚拟人生 · 2DHD 画面复核</title>
<style>body{margin:0;background:#091426;color:#f9eed3;font:16px/1.65 system-ui}main{max-width:1550px;margin:auto;padding:2vw}nav{position:sticky;top:0;background:#13253e;padding:10px;display:flex;gap:22px;flex-wrap:wrap}a{color:#9fe2ee}h1,h2{font-family:serif}article{border-top:1px solid #32546a;padding-bottom:18px}.grid{display:grid;grid-template-columns:repeat(auto-fit,minmax(min(280px,100%),1fr));gap:10px}figure{margin:0}img{width:100%;max-height:75vh;object-fit:contain;background:#060c18}figcaption,small{color:#bccfdf}table{border-collapse:collapse}td,th{padding:5px 14px;text-align:right;border-bottom:1px solid #32546a}h2{scroll-margin-top:105px}summary{cursor:pointer}p{max-width:82ch}</style>
<main><h1>虚拟人生 · 2DHD 实机复核</h1><nav><a href="#game">游戏画面</a><a href="#stages">剧情与结局</a><a href="${review}/index.html">830 张原尺寸截图</a><a href="#cast">动作图集</a><a href="#perf">性能</a><a href="comparison.json">资源与逐图散列</a></nav>
<p>WebGPU · ${models.length} 份场景配置 · ${environments.length} 个独立舞台模型 · ${models.reduce((n,s)=>n+(s.cells??0),0)} 个地格。修改前增强包有 ${tracked.length} 个非场景映射，${changed.length} 个哈希发生变化。对照修改前保存的 2D 和 3D 实机画面，${unchanged.length} 张同名图中有 ${inventory.identical} 张 RGB 像素相同。</p>
<p>历史截图跨越多轮模型更新。其中有 ${mismatches.filter(c=>c.referenceMatches).length} 张在旧程序加载改造前保留的 v3 资源清单后重拍，与本次画面逐像素相同。下方列出所有历史差异。</p>
${mismatches.map(c=>group(c.name,preview(c.before,'历史截图')+(c.reference?preview(c.reference,'旧程序与同版资源 · '+(c.referenceMatches?'一致':'有差异')):'')+preview(c.after,'本次采集'))).join('')}
<p>另外有 ${viewportShots.length} 张窗口、输入和缩放截图，${viewportShots.filter(c=>c.match).length} 张完全相同。以下并排列出不同的样本，截图包含游戏光标。</p>
${viewportShots.filter(c=>!c.match).map(c=>group(c.name,preview(c.before,'历史截图')+preview(c.after,'本次采集'))).join('')}
<h2 id="game">菜单、地图与活动</h2><p>activity-battle-final-playing 是最终战的清屏帧，出场后的战斗画面见 final-combat。</p>${gallery}
${group('地图浏览与视口',other.map(([name,path])=>preview(path,name)).join(''))}
<h2 id="stages">114 个事件与 52 个结局</h2>
<details open><summary>场景目录与 Blender 源文件</summary>
<p>舞台名指向本地工程。可下载<a href="coordinates.csv">全部地格坐标与事件值</a>。下表里的角色与动作是剧情配置，棋盘和战斗从即时游戏状态取值。</p>
<input type="search" id="find" placeholder="输入职业、地点或文件名" aria-label="筛选场景" style="padding:10px;width:min(360px,95%)">
<div style="overflow:auto;max-height:58vh"><table style="white-space:nowrap"><thead style="position:sticky;top:0;background:#19324c"><tr><th>场景</th><th>名称</th><th>舞台</th><th>人物</th><th>动作</th><th>截图</th></tr></thead><tbody id="scene-list">${table}</tbody></table></div></details>
<script>document.querySelector('#find').oninput=e=>{const q=e.target.value.trim().toLowerCase();for(const r of document.querySelectorAll('#scene-list tr'))r.hidden=!r.textContent.toLowerCase().includes(q)}</script>
<p>每组三张按镜头时钟 0、1200、2800 毫秒排列。检查对象为测试接口绘制的独立场景。实际对话和结局滚动另见上面的活动截图。三帧不同只证明有画面变化。原版与 3D 分别核对对应区域的原始 BMP 和双倍插画采样。</p>
${sheets.map(s=>'<details open><summary>'+s.order.join(' · ')+'</summary>'+preview(review+'/'+s.name,s.name)+'</details>').join('')}
<h2 id="cast">像素动作源</h2><p>58 套人物按目录排序，各取待机、行走、转身、出招和挥手姿势。精灵和敌人按各自的完整待机序列排列，每套预留 16 格。图集用于检查轮廓，实际脚点和遮挡需要结合游戏画面。</p>
${preview('cast.png','人物')}${preview('creatures.png','精灵与敌人')}${preview('final-actor.png','最终战')}${preview('objects.png','任务道具和小游戏')}
<h2 id="perf">公园 · 浏览器回调帧时</h2>
${available.has('reference/3d-map-390.png')?'<p>使用改造前 WebAssembly 重新截取的样本在 reference 目录。该组使用保留的 v3 清单及其指向的原始资源。</p>':''}
<p>适配器为 ${samples.adapter?.architecture}。帧率取连续 requestAnimationFrame 间隔，包含浏览器调度开销。没有原生适配器时不据此判断真机达标。</p>
<table><tr><th>CSS 视口</th><th>间隔数</th><th>平均 FPS</th><th>P95 毫秒</th></tr>${samples.samples.map(s=>'<tr><td>'+s.width+'×'+s.height+'</td><td>'+s.frames+'</td><td>'+s.meanFps.toFixed(2)+'</td><td>'+s.p95Ms.toFixed(1)+'</td></tr>').join('')}</table>
<p><a href="swiftshader/performance.json">SwiftShader 数据</a> · <a href="native/performance.json">原生适配器探测</a> · <a href="${review}/source-comparison.json">剧情区域校验</a></p></main></html>`;
await writeFile(file('index.html'),page);
console.log({stages:models.length,tracked:tracked.length,changed:changed.length,compared:unchanged.length,identical:inventory.identical,different:inventory.mismatches});
