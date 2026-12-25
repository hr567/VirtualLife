// Run after review-graphics.mjs. A baseline contains the previous dist
// manifest and output/style-review/game PNGs, separate from the live build.
import {readFileSync, writeFileSync, mkdirSync, existsSync, copyFileSync} from 'node:fs';
import {join} from 'node:path';
import assert from 'node:assert/strict';
import {scenes,models,sets} from '../../../../frontend/client/artwork/tools/catalog.mjs';

const base=process.argv[2]??'.cache/pre-modern';
const build=process.argv[3]??'dist';
const dir='output/style-review';
const previous=join(base,dir,'game');
const read=p=>JSON.parse(readFileSync(p,'utf8'));
const manifest=root=>read(join(root,'assets/styles/manifest.json')).resources;
const originals=manifest(join(base,'dist')),latest=manifest(build);
const shared=m=>Object.fromEntries(Object.entries(m).filter(([key])=>!key.startsWith('model/')));
assert.deepEqual(shared(latest),shared(originals),'A shared image, font or scene manifest changed');
// Count both variants against their respective release manifests. Full and
// mobile meshes can differ in geometry without changing the runtime pose.
const {inventory}=read(join(dir,'inventory.json'));
const groups = new Map();
for (const item of inventory) {
  const category = item.source.split('/')[0];
  const label = {characters:'人物与追踪角色',creatures:'精灵、敌人与小游戏角色',maps:'地图'}[category]
    ?? (/^battle-|^final$/.test(item.name)?'战斗':item.name.startsWith('arcade-')?'小游戏场地':'菜单、界面及其他布景');
  if(!groups.has(label))groups.set(label,{label,count:0,added:0,full:0,mobile:0});
  const group=groups.get(label);
  group.count++;
  const key='model/'+item.name;
  if(!originals[key])group.added++;
  for (const [variant,id] of [['full',key],['mobile',key+'.mobile']]){
    assert.ok(latest[id]?.sha256,'Missing release model '+id);
    if(originals[id]?.sha256!==latest[id].sha256)group[variant]++;
  }
}
assert.equal(inventory.length,models.length);
const categories=[...groups.values()];
const rows=categories.map(g=>'<tr>'+[g.label,g.count,g.added,g.full,g.mobile].map(x=>'<td>'+x+'</td>').join('')+'</tr>').join('');
const names={
  'pixel-menu':'主菜单','pixel-map':'公园起点','pixel-creator':'人物创建','pixel-overview':'全图浏览',
  '3d-map-park':'公园','3d-map-study':'学校','3d-map-social':'社会','3d-map-business':'商业区',
  '3d-map-acient':'古代','3d-map-desert':'沙漠','3d-map-play':'游乐场','3d-map-lost':'小镇',
  '3d-activity-battle-ordinary-playing':'普通战斗','3d-final-combat':'最终战斗',
  '3d-activity-minigame-tracking-choose':'五物追踪','3d-activity-minigame-hammer-playing':'打地鼠',
  '3d-activity-minigame-gas-playing':'捕鱼','3d-activity-minigame-fist-playing':'拳击',
  '3d-activity-minigame-fire-playing':'钻木取火','3d-activity-minigame-firebee-playing':'飞行',
  '3d-activity-minigame-spirit-slots-spinning':'神灵转盘','pixel-options':'选项',
  '3d-activity-event-choice':'地图事件','3d-activity-event-n1-choice':'事件选择',
  '3d-activity-ending-summary':'结局','3d-map-390':'竖屏','3d-map-2560':'宽屏'
};
const before=join(dir,'before/game');
mkdirSync(before,{recursive:true});
const results=[];
for(const [name,label] of Object.entries(names)){
  const file=name+'.png';
  const after=join(dir,'game',file);
  if(!existsSync(join(previous,file))||!existsSync(after))continue;
  copyFileSync(join(previous,file),join(before,file));
  const hd=name.replace(/^3d-/,'2dhd-').replace(/^pixel-/,'hd-')+'.png';
  const same=existsSync(join(previous,hd))&&existsSync(join(dir,'game',hd))?
    readFileSync(join(previous,hd)).equals(readFileSync(join(dir,'game',hd))):null;
  results.push({label,file,hd:same,change:!readFileSync(join(previous,file)).equals(readFileSync(after))});
}
const count=Object.keys(shared(latest)).length;
const summary={projects:models.length,animated:models.length-sets.length,sets:sets.length,
 tiles:scenes().reduce((sum,s)=>sum+(s.cells?.length??0),0),sharedResources:count,
 identicalHdFrames:results.filter(r=>r.hd).length,comparedHdFrames:results.filter(r=>r.hd!==null).length};
const cards=results.map(({label,file,change})=>`<article><h2>${label} ${change?'':' · 静帧相同'}</h2><div>${['before/game','game'].map((folder,i)=>
 `<figure><figcaption>${i?'新版 3D':'旧版 3D'}</figcaption><a href="${folder}/${file}"><img src="${folder}/${file}" alt="${label}" loading="lazy"></a></figure>`).join('')}</div></article>`).join('');
writeFileSync(join(dir,'diorama.json'),JSON.stringify({summary,categories,results},null,2));
writeFileSync(join(dir,'diorama.html'),`<!doctype html><html lang="zh-CN"><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1"><title>虚拟人生 · 3D 版本对照</title>
<style>body{background:#0e1b2f;color:#ebf5fa;max-width:1480px;margin:32px auto;padding:0 3%;font:16px/1.65 system-ui,sans-serif}nav{display:flex;gap:24px;flex-wrap:wrap}a{color:#79e0dc}h1,h2{color:#ffdc88}h2{font-size:21px;margin-bottom:8px}table{width:100%;font-variant-numeric:tabular-nums;border-collapse:collapse}td,th{text-align:right;padding:7px;border-bottom:1px solid #3e566d}td:first-child,th:first-child{text-align:left}article{border-top:1px solid #3e566d;margin:25px 0}div{display:flex;gap:16px}figure{flex:1;margin:0}img{width:100%;max-height:670px;object-fit:contain;display:block;margin:5px auto}figcaption{color:#c3cede}@media(max-width:800px){div{display:block}}</style>
<nav><a href="game/index.html">三种画风</a><a href="index.html">模型四视图与骨骼</a><a href="compare.html">文件对照</a><a href="diorama.json">核对数据</a></nav>
<h1>虚拟人生 · 3D 版本对照</h1>
<p>${summary.projects} 个 Blender 工程，含 ${summary.animated} 个骨骼模型和 ${summary.sets} 套场景及界面构件。八张地图共 ${summary.tiles} 个事件格。每个模型各有两档网格。</p>
<table><thead><tr><th>模型分类</th><th>工程数</th><th>新增工程</th><th>常规版更新</th><th>竖屏版更新</th></tr></thead><tbody>${rows}</tbody></table>
<p>更新数包括新增文件，按发布清单中的 GLB 哈希统计。竖屏版使用较低的曲面分段。人物和场景由 Blender 脚本建模，复用相同的骨架或街景构件。</p>
<p>画面来自 Chromium 无头浏览器。点击图片查看原尺寸。剧情插画、文字、部分界面、技能和过场沿用二维图层。清单中 ${count} 项共享资源的 SHA-256 均保持一致。两版均有留档的 2DHD 截图中，${summary.identicalHdFrames} / ${summary.comparedHdFrames} 个文件完全相同。</p>
${cards}</html>`);
console.log(summary);
