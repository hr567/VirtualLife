// Stage identity is independent of the legacy diorama and its plate.
import {readFileSync} from 'node:fs';
import {stage,scenes} from '../../frontend/client/artwork/tools/catalog.mjs';
import {propFor} from './cutouts.mjs';
const themes=JSON.parse(readFileSync('graphics-2dhd/assets/themes.json','utf8'));
const night=new Set('play lost lane stars lake midway storm club camp campsite attic computer final fire firebee battle-4'.split(' '));
const daylight={park:0,study:1,business:2,desert:3,acient:4,social:5,play:6,lost:7};
const cast={
 clinic:'w01',classroom:'m02',lab:'w03',study:'m04',camp:'m05',station:'w06',lane:'m07',
 civic:'w08',cubicles:'m09',chapel:'m10',track:'w11',film:'w12',atelier:'m13',runway:'w14',
 concert:'w15',peak:'m16',midway:'m17',courtroom:'w18',news:'m19',office:'w20',vault:'m21',
 storm:'w22',castle:'m23',computer:'w24',prison:'m25',attic:'w26',preschool:'m27',
 bedroom:'w28',campus:'m29',kitchen:'w04',cafe:'w09',library:'m03',court:'m11',dunes:'w16',
 club:'w14',theater:'m15',rail:'w16',port:'m16',campsite:'w16',airport:'w16',ski:'w11'
};
const gestures={
 jump:'欢呼 出场 飞毯 爆炸 上升 登顶 训练合格 毕业 惊吓 飞碟 意外 怪兽 雷暴来客',
 kneel:'倒地 输液 失恋 狼狈 昏沉 训练落泪 训练消极 破屋 赔款 解雇',
 hurry:'打闹 追踪 逃课 训练 出行 训练挨骂 河畔 烈日 赛跑',
 greet:'婚礼 受教 访客 密谈 指挥 授课 受教 记善证 审理 办事 心意',
 use:'宝石 钱币 读书 电脑操作 盘算 参数 沙堡 置屋 药剂 道具 游戏机 行囊 闭门 奖状'
};
export function shot(scene){
 const [type,name]=scene.id.split('/');
 const end=type==='summary',event=type==='event';
 const career=end?Number(name.slice(3,5)):0;
 const spec=end?themes.careers[career-1]:event?themes.events[name]:null;
 if((end||event)&&!spec)throw Error('Missing HD-2D cue '+scene.id);
 const place=spec?.place??scene.id;
 const model=spec?'set-'+place:stage(scene);
 const index=Object.keys(themes.events).indexOf(name)+1+career+(name?.startsWith('edw')?26:0);
 const light=daylight[place]??(night.has(place)?6:['dunes','beach','sunset','crater','battle-7'].includes(place)?3:
  ['ski','peak','snow','clinic','lab'].includes(place)?1:['birthday','supper','theater','concert','cafe','menu','study','house'].includes(place)?4:5);
 const actor=end?name.slice(2,5):spec?cast[place]??(index%2?'w29':'m28'):'';
 const action=Object.keys(gestures).find(k=>gestures[k].split(' ').includes(spec?.title))??(end?'greet':'walk');
 const partner=action==='greet'&&!end||['打闹','追踪','训练挨骂','解雇'].includes(spec?.title)?(actor.startsWith('m')?'w28':'m28'):'';
 const sign=index%2?-1:1;
 const battle=type.startsWith('battle-')||type==='final';
 // Keys in ms, zoom, yaw (radians), horizontal pan, focal Y, key light strength.
 const keys=spec||battle?[
   [0,1.015,-.026*sign,-6*sign,215,.84],
   [1200,1.08+(index%4)*.008,.038*sign,10*sign,290,1.13],
   [2800,1.04,0,0,275,1]
 ]:[[0,1,0,0,240,1]];
 const title=spec?.title??'';
 return {model,light,actor,partner,action,keys,title,prop:propFor(title),variant:index};
}
export const environments=[...new Set(scenes().map(item=>shot(item).model))];
