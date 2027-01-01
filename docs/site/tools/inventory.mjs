import { json,save,site,write } from './common.mjs'
import assert from 'node:assert/strict'
import { basename } from 'node:path'
import { readFileSync,existsSync } from 'node:fs'
import sharp from 'sharp'
const rules=json('framework/data/catalog/rules.json')
const help=json('framework/data/catalog/native-shell.json').help
const reference=json('frontend/client/artwork/reference/index.json')
const source=json('framework/data/manifest.json').resources
const names={characters:'人物与职业',monsters:'怪物与首领',spirits:'神祇与精灵',landmarks:'建筑与地标',arcade:'小游戏',housing:'住宅与家具',equipment:'战斗装备',items:'背包物品',stats:'参数道具',people:'交往与比赛',battle:'战斗道具',props:'场景物件'}
const list=[]
const add=(category,id,name,description,origin)=>{
  assert(name&&description&&origin&&names[category]&&!list.some(x=>x.id===id),id)
  const path=source[origin]?origin:source['install/'+origin]?'install/'+origin:origin
  list.push({id,category,group:names[category],name:name.trim(),description,source:path})
}
const jobs=[...rules.skills.slice(0,25).map(x=>x.name),'无业','学生','中学生','大学生']
for(const id of reference.actors){
  const i=Number(id.slice(1))-1
  const sex=id[0]==='m'?'男':'女'
  const description=['无业阶段','幼儿和小学阶段','初中和高中阶段','大学阶段'][i-25]||'职业造型 · '+jobs[i]
  add('characters',id,sex+jobs[i],description,'cd/data/charani/'+id+'/'+id+'w1a.flc')
}
rules.battle.rendering.enemyActors.forEach(([{resource}],i)=>{
  const id=basename(resource).slice(0,5)
  add('monsters',id,rules.battle.enemyNames[i],'招式 · '+rules.battle.enemyDescriptions[i]+(id==='mos15'?'。同时在拳击小游戏中出场。':''),resource)
})
add('monsters','night','阿修罗王','在最终之战中迎战主角。','cd/data/endfight/xma01.flc')
for(const row of help.spiritAnimations)row.forEach(({resource},i)=>{
  const id=basename(resource).slice(0,3)
  add('spirits',id,help.spirits[i][0].slice(1,-1)+' · '+id[0],help.spirits[i].slice(1).join('').replace(/\s/g,''),resource)
})
const objects={clock:'红色立钟',office:'多层楼宇',chapel:'双塔教堂',rotunda:'圆顶大厅',wheel:'摩天轮',tent:'帐篷',ruin:'断柱遗迹',arch:'圆环拱门',hall:'拱顶场馆',villa:'坡顶住宅',cart:'积木手推车',van:'救护车',kiosk:'小亭',pool:'水池',slide:'拱形攀爬架',obelisk:'方尖碑',bridge:'拱桥',balloon:'气球'}
const locationNames={park:'公园',study:'校园',social:'社会',lost:'迷途',play:'游乐园',business:'商业区',acient:'古迹',desert:'沙漠'}
const landmarks=readFileSync('frontend/client/artwork/tools/maps.py','utf8').split('LANDMARKS = {')[1].split('\n}')[0]
const areas=[...landmarks.matchAll(/'(\w+)':\s*\[([^\]]*)\]/g)]
let placements=0
for(const [id,name] of Object.entries(objects)){
  const where=areas.filter(([, ,body])=>body.includes("('"+id+"'"))
  assert(where.length,id)
  const count=where.reduce((sum,[, ,body])=>sum+body.split("('"+id+"'").length-1,0)
  placements+=count
  add('landmarks',id,name,where.map(([,s])=>locationNames[s]).join('、')+' · '+count+' 处主要地标','maps.py#'+id)
}
assert.equal(placements,66)
for(const [id,name,path] of [
 ['mouse','地鼠','hammer/mouse01.bmp'],['mouse-grey','灰色地鼠','hammer/mouse02.bmp'],['mouse-pink','粉色地鼠','hammer/mouse03.bmp'],
 ['mallet','木槌','hammer/ham.bmp'],['cub','小熊','gas/gau01.flc'],['fish','小鱼','gas/fish.flc'],['skater','滑行角色','gbs/gbu01.flc'],
 ['tinder','红发角色','fire/yao3.bmp'],['comet','飞行器','firebee/plane.bmp'],['ember','火球','fire/1.flc']
])add('arcade',id,name,'小游戏中的独立角色或道具。',path)
const styles=['欧洲','美国','日本','中国']
for(const {id,description,resource} of json('framework/data/catalog/native-housing.json').houses)add('housing','house-'+id,styles[id]+'住宅',description,resource)
const furniture=[
'挂钟 骑士面具 长剑 窗帘 橡木柜 雕塑 烛台 橡木椅 宫廷陈设 沙发 阅读灯 花台 壁炉 茶几 电话',
'挂钟 长枪 鹿角 电话 飞机气球 沙发 音响 红杉柜 灯具 电视 仿古壁炉 吸顶灯 法典藏书 地毯 窗帘',
'武士刀 小木桌 方灯 屏风 忍字书法 竹地板 榻榻米 隔板 纸灯笼 沙发 木制躺椅 漆盒 坐垫 文具盒 挂扇',
'太师椅 八仙桌 龙泉剑 宫廷青纱灯 香案 书桌 镜子 花架 文房四宝 茶壶 金字匾额 字画 对联 古董'
].flatMap(s=>s.split(' '))
rules.itemShop.furniture.forEach(({description,resource},i)=>add('housing',basename(resource,'.flc'),styles[Math.floor(i/15)]+' · '+furniture[i],description,resource))
const pad=i=>String(i).padStart(2,'0')
rules.equipment.forEach(({name,description,icon},i)=>add('equipment','vad'+pad(i+1),name,description,icon))
for(const v of [...rules.inventory.ordinary,...rules.inventory.special])add('items',basename(v.animation,'.flc'),v.name,v.descriptions.join('。'),v.animation)
for(const p of rules.relationships.people)add('people','friend-'+p.playerSex+'-'+p.id,p.introduction.match(/小./u)[0],p.introduction,p.portrait)
const shop=new Map()
for(const group of [rules.statShops.young,rules.statShops.adult])for(const v of group.flat())shop.set(v.resource,v)
for(const [resource,v] of [...shop].sort(([a],[b])=>a.localeCompare(b)))add('stats',basename(resource,'.bmp'),v.name,'参数商店 · '+v.price+' 元',resource)
rules.finalBattle.itemDescriptions.forEach((desc,i)=>add('battle','final-'+pad(i+1),desc.split('：')[0],desc,'original/images/32_'+(i+1)+'.jpg'))
assert.equal(list.length,339)
rules.battle.rendering.cards.forEach(({resource},i)=>{
  const title=['圣剑','霹雳','天刀','赤盾'][i]||'魔瓶 '+pad(i-3)
  add('battle','card-'+pad(i+1),title,i<4?'战斗卡片 · '+title+'系列':rules.battle.rendering.cardDescriptions[i-4].filter(Boolean).join('，'),resource)
})
for(const kind of ['beauty','running']){
  const group=kind==='beauty'?rules.competition.beautyActors:rules.competition.running.actors
  for(let i=1;i<=3;i++){
    const actors=rules.competition[kind+'Opponents'].map(line=>line[i-1])
    add('people',kind+'-'+i,actors.join(' / '),kind==='beauty'?'选美比赛对手，同一造型在两组比赛中使用。':'赛跑对手，同一造型在两组比赛中使用。',group[0][i][0].resource)
  }
}
const themes=Object.values(json('graphics-2dhd/assets/themes.json').locations)
const props={arcade:'街机',awning:'遮阳篷',bank:'银行',barre:'练功把杆',bars:'栏杆',bed:'床',bench:'长椅',blocks:'积木',blossom:'花树',boat:'小船',bookcase:'书柜',buoy:'救生浮标',cabinet:'储物柜',cactus:'仙人掌',cake:'生日蛋糕',camera:'相机',castle:'城堡',chair:'椅子',chest:'宝箱',clinic:'诊所',coconut:'椰子树',coffee:'咖啡杯',desk:'课桌',donation:'捐款箱',easel:'画架',fence:'围栏',flasks:'烧瓶',flowers:'花丛',fountain:'喷泉',gift:'礼盒',globe:'地球仪',graph:'图表板',highrise:'高层大厦',hoop:'球架',lamp:'路灯',lectern:'讲台',lights:'舞台灯',maple:'枫树',medical:'医疗器具',mesa:'台地',peak:'山峰',piano:'钢琴',pine:'松树',plane:'飞机',podium:'领奖台',rock:'岩石',scales:'天平',school:'校舍',shop:'店铺',snowman:'雪人',sofa:'沙发',speaker:'扬声器',stool:'圆凳',table:'桌子',tower:'高塔',train:'列车',tree:'树木',vault:'金库',writing:'书写工具'}
const alias={church:'chapel',ferris:'wheel','field-tent':'tent',cottage:'villa',computer:'aa19'}
for(const tag of new Set(themes.flatMap(x=>[x.feature,x.accent]).sort())){
  if(alias[tag]||tag==='fire')continue
  add('props','prop-'+tag,props[tag],'剧情及结局舞台中的场景物件。','themes.json#'+tag)
}
for(const [key,name,module] of [
  ['die','骰子','stages'],['podium','角色展示台','stages'],
  ['sedan','轿车','districts'],['palm','棕榈树','maps'],['toy','玩具屋','maps'],
  ['signal','交通信号灯','arenas'],['post','金顶立柱','arenas'],
  ['bluff','岩壁','arenas'],['column','石柱','arenas']
])add('props',key,name,'菜单、地图或战斗场景中的独立物件。','frontend/client/artwork/tools/'+module+'.py#'+key)
const first=['m27','w27','mos15','night','1dl','wheel','chapel','vad02']
const rank=x=>first.includes(x.id)?first.indexOf(x.id):first.length
list.sort((a,b)=>rank(a)-rank(b))
const ref='.cache/references/'
const exportRefs=process.argv.includes('--extract')
if(exportRefs){
  const frames=json(ref+'index.json')
  for(const x of list){
    const frame=frames[x.source]
    if(!frame)continue
    const {w:width,h:height,hash}=frame
    const bytes=readFileSync(ref+hash+'.rgba')
    const image=await sharp(bytes,{raw:{width,height,channels:4}}).resize({width:420,height:420,fit:'inside',withoutEnlargement:true}).webp({lossless:true}).toBuffer()
    write(site+'public/reference/'+x.id+'.webp',image)
  }
}
for(const x of list){
  // Scene references are assigned below, whether or not an earlier run cached the WebP.
  if(x.source.startsWith('original/'))x.reference=x.source
  else if(!x.id.startsWith('prop-')&&existsSync(site+'public/reference/'+x.id+'.webp')){
    x.reference='reference/'+x.id+'.webp'
  }
  if(x.category==='landmarks'||(x.category==='props'&&!x.id.startsWith('prop-')))x.referenceKind='项目模型预览'
  if(!x.id.startsWith('prop-'))continue
  const tag=x.id.slice(5)
  const [atlas,cols,rows,index]=themes.find(t=>t.feature===tag||t.accent===tag).art
  const filename=site+'public/images/'+atlas+'.webp'
  const {width,height}=await sharp(filename).metadata()
  const w=Math.floor(width/cols),h=Math.floor(height/rows)
  x.referenceKind='项目场景参考'
  x.reference='reference/'+x.id+'.webp'
  if(exportRefs||!existsSync(site+'public/'+x.reference)){
    const frame=await sharp(filename).extract({left:index%cols*w,top:Math.floor(index/cols)*h,width:w,height:h})
      .resize({width:400,withoutEnlargement:true}).webp({quality:86}).toBuffer()
    write(site+'public/'+x.reference,frame)
  }
}
save(site+'data/inventory.json',list)
console.log(list.length,'unique entries;',list.filter(x=>x.reference).length,'references')
assert.deepEqual(list.filter(x=>!x.reference).map(x=>x.id),[],'Missing reference images')
