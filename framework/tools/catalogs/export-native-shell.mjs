import {readFile,writeFile} from 'node:fs/promises';
import {createHash} from 'node:crypto';
import {nativeGdi,indexMaps} from './native-ui-gdi.mjs';
const bytes=await readFile('research/original/N2Game.exe');
const sourceSha256=createHash('sha256').update(bytes).digest('hex');
if(sourceSha256!=='e725c9c7dd9de766cd1bf66dba18260858e447980c65efbd292a9cd3687ef4c0')throw Error('Unexpected reference executable');
const manifest=JSON.parse(await readFile('framework/data/manifest.json','utf8'));
const pe=bytes.readUInt32LE(60),base=bytes.readUInt32LE(pe+52),table=pe+24+bytes.readUInt16LE(pe+20);
function off(va){let r=va-base;for(let i=0;i<bytes.readUInt16LE(pe+6);i++){let p=table+i*40,a=bytes.readUInt32LE(p+12);if(r>=a&&r<a+Math.max(bytes.readUInt32LE(p+8),bytes.readUInt32LE(p+16)))return bytes.readUInt32LE(p+20)+r-a;}throw Error('Unmapped '+va.toString(16));}
function str(va){const p=off(va);return new TextDecoder('gbk').decode(bytes.subarray(p,bytes.indexOf(0,p)));}
function resource(raw){raw=raw.replaceAll('\\','/').toLowerCase();const id=[raw,'install/'+raw,'cd/data/'+raw,'cd/'+raw].find(x=>manifest.resources[x]);if(!id)throw Error('Unknown resource '+raw);return id;}
function image(raw,x=0,y=0,transparent=1){const id=resource(raw),m=manifest.objects.find(x=>x.sha256===manifest.resources[id].sha256).media;return{resource:id,x,y,width:m.width,height:m.height,transparent,...(m.frames?{frameCount:m.frames,interval:m.speedRaw}: {})};}
function button(raw,x,y){let v=image(raw,x,y);return{...v,frameCount:3,frameHeight:Math.floor(v.height/3)};}
function paletteRange(call,lastPush,firstPush){
 const p=off(call),a=off(lastPush),b=off(firstPush);
 if(bytes[a]!==0x68||bytes[b]!==0x68||bytes[p]!==0xe8||call+5+bytes.readInt32LE(p+1)!==0x456dd0)throw Error('Unexpected CopyPalette call');
 const first=bytes.readUInt32LE(b+1),last=bytes.readUInt32LE(a+1);
 if(first>last||last>255)throw Error('Invalid CopyPalette range');
 return{first,last,evidence:'0x'+call.toString(16),instructionAddress:'0x'+lastPush.toString(16),instructionBytes:bytes.subarray(a,p+5).toString('hex')};
}
function confirm(background,yes,no){return{background:image(str(background),212,152),yes:button(str(yes),249,301),no:button(str(no),345,301)};}
const c=await readFile('research/decompiled/functions/00410b90.c','utf8');
const stack=Buffer.alloc(0xd00),sizes=new Map();
for(const m of c.matchAll(/\b(undefined[124]?|int|short|char)\s+(\*?)(local_([0-9a-f]+))(?:\s*\[[^\]]+\])?;/g))sizes.set(m[3],m[2]?4:({undefined1:1,undefined2:2,undefined4:4,int:4,short:2,char:1}[m[1]]));
const init=c.slice(0,c.indexOf('  ExceptionList = &pvStack_c;'));
for(const line of init.split('\n')){
 const m=line.match(/^\s*(local_([a-f0-9]+))(?:(?:\[(0x[\da-f]+|\d+)\])|(?:\._(\d+)_(\d+)_))?\s*=\s*(.*);/);if(!m)continue;
 let size=m[5]?Number(m[5]):sizes.get(m[1]),p=0xd00-parseInt(m[2],16)+(m[3]?Number(m[3])*size:0)+(m[4]?Number(m[4]):0),rhs=m[6];if(!size||p<0||p+size>stack.length)continue;
 let a=rhs.match(/^&DAT_([a-f0-9]{8})$/)||rhs.match(/^s_.*_([a-f0-9]{8})$/);let value;
 if(a)value=parseInt(a[1],16);
 else if(/^DAT_[a-f0-9]{8}$/.test(rhs)){bytes.copy(stack,p,off(parseInt(rhs.slice(4),16)),off(parseInt(rhs.slice(4),16))+size);continue;}
 else if(/^(0x[\da-f]+|\d+)$/.test(rhs))value=Number(rhs);else continue;
 if(size===4)stack.writeUInt32LE(value>>>0,p);else if(size===2)stack.writeUInt16LE(value&65535,p);else stack[p]=value&255;
}
const ptr=(rel,i=0)=>stack.readUInt32LE(0xd00-rel+i*4),short=(rel,i=0)=>stack.readInt16LE(0xd00-rel+i*2);
const textRows=(rel,count)=>Array.from({length:count},(_,i)=>str(ptr(rel,i)));
const basic=textRows(0xa84,142),spirits=textRows(0xb34,29),items=textRows(0x84c,313);
const help={evidence:'0x00410b90',background:image('help/hlppanel.bmp'),tabs:[0,2,4,5,3,1].map((n,i)=>button('help/helpidx'+n+'.bmp',[142,380,261,380,142,261][i],[76,76,116,116,116,76][i])),textOrigin:[242,175],lineHeight:16,linesPerPage:10,
 basics:Array.from({length:4},(_,i)=>basic.slice(short(0xc7c,i),short(0xc7c,i)+short(0xc54,i+4))),
 spirits:Array.from({length:5},(_,i)=>spirits.slice(short(0xc54,i+8),short(0xc54,i+8)+short(0xc38,i))),
 items:Array.from({length:15},(_,i)=>({button:button(i?'help/hlpgrd'+i+'.bmp':str(0x476464),156,[170,216,262][i%3]),lines:items.slice(short(0xc0c,i),short(0xc0c,i)+short(0xc2c,i))})),
 picturePrevious:button('help/helppgup.bmp',152,333),pictureNext:button('help/helppgdn.bmp',152,352),textPrevious:button('help/textpgup.bmp',240,341),textNext:button('help/textpgdn.bmp',240,354),exit:button('help/helpexit.bmp',479,382)};
help.spiritAges=Array.from({length:7},(_,i)=>short(0xc6c,i));
help.travelSpiritAges=Object.fromEntries(['desert','play','business','acient'].map((id,i)=>[id,short(0xc5e,i)]));
help.spiritAnimations=Array.from({length:8},(_,age)=>[0x473e94,0x473e90,0x473e8c,0x473e88,0x473e84].map(va=>({...image('spirit/'+(age+1)+str(va)+'3a.flc',140,200),interval:100})));
const out={formatVersion:1,sourceSha256,evidence:['0x00420ef0','0x00422ef0','0x00422740','0x00403510','0x00403c60','0x004250d0'],menu:{cursor:image(str(0x47a198)),confirm:confirm(0x47a184,0x47a170,0x47a15c)},mainOptions:{background:image(str(0x47a528),0,0,null),cursor:image(str(0x47a518)),track:image('bmp/pm0502.bmp',247,321),thumb:image('bmp/pm0503.bmp'),back:[image('ani/backa5.flc',536,376),image('ani/backb5.flc',536,376)],buttons:[130,150,210,250,290].map((length,i)=>({length,...button('bmp/'+length+'.bmp',[222,265,305,345,385][i],[163,168,168,168,163][i])}))},mainLoad:{background:image(str(0x47a48c),0,0,null),cursor:image(str(0x47a47c)),back:[image('ani/backa8.flc',536,376),image('ani/backb8.flc',536,376)],confirm:confirm(0x47a468,0x47a454,0x47a440),text:[138,120],bounds:[134,117,343,21],rowHeight:36},hudTooltips:Array.from({length:4},(_,i)=>str(bytes.readUInt32LE(off(0x473660+i*4)))),help};
out.emptySlotText=str(0x473e4c);
out.mission={evidence:['0x0041a4a0','0x0041adb0','0x0041aa70'],paper:image('bmp/mission.bmp',181,103),letter:image('bmp/letter1.bmp',8,438),open:image('ani/letter.flc',5,405),close:image('ani/letter1.flc',5,405),remainingPrefix:str(0x479870),remainingSuffix:str(0x478c60)};
out.hud={tooltips:{x:bytes.readInt32LE(off(0x473670)),y:bytes.readInt32LE(off(0x473674)),dy:bytes.readInt32LE(off(0x473678))}};
out.light={enter:image('ani/light01.flc',250,0),leave:image(str(0x478c50),250,0),sound:resource('wav/light.wav')};
out.light.enter.paletteRange=paletteRange(0x41a09b,0x41a090,0x41a095);
out.light.leave.paletteRange=paletteRange(0x41a34b,0x41a340,0x41a345);
out.actorPaletteRange=paletteRange(0x40121e,0x40120d,0x401212);
out.systemBackPaletteRange=paletteRange(0x403097,0x40308c,0x403091);
out.hud.buttons=Array.from({length:6},(_,i)=>{const p=off(0x473738+i*12);return button('bmp/'+str(bytes.readInt32LE(p+8)),bytes.readInt32LE(p),bytes.readInt32LE(p+4));});
out.transformation={evidence:'0x00419740',animation:image(str(0x478c20)),sound:resource(str(0x478c10)),frames:72,switchFrame:35};
out.transformation.paletteRange=paletteRange(0x419a5b,0x419a50,0x419a55);
out.cursors={profile:{...image(str(0x47a400)),evidence:'0x00421490'},map:{...image(str(0x472900)),evidence:'0x004142c0'},status:{...image(str(0x473370)),evidence:'0x00401550'},inventory:{...image(str(0x472910)),evidence:'0x004013f0'},history:{...image(str(0x479d6c)),evidence:'0x0041cd20/0x0041d8a0'}};
for(const[key,address,fn]of[['statShop',0x47edf0,'0x0042c970'],['itemShop',0x493c5c,'0x0043b540'],['equipmentWorkshop',0x49553c,'0x0043d130'],['career',0x47ff5c,'0x0042e400'],['housing',0x47c1ec,'0x0042a550'],['schoolExam',0x495a2c,'0x0043f100'],['battle',0x48b260,'0x00433680'],['relationship',0x48b260,'0x00438480'],['competition',0x49b2a4,'0x0044c010']])out.cursors[key]={...image(str(address)),static:true,evidence:fn};
const gdi=await nativeGdi(manifest,'tests/fixtures/original-native-shell-gdi.json');
out.gdi=Object.fromEntries(Object.entries(gdi.contexts).map(([kind,context])=>[kind,{palette:context.basePalette,paletteSections:context.displaySections??context.constructionSections,indexMaps:indexMaps(gdi,kind)}]));
const result=JSON.stringify(out,null,2)+'\n';
if(process.argv.includes('--check')){if(await readFile('framework/data/catalog/native-shell.json','utf8')!==result)throw Error('Native shell metadata differs');}else await writeFile('framework/data/catalog/native-shell.json',result);
console.log(JSON.stringify({basic:help.basics.map(v=>v.length),spirits:help.spirits.map(v=>v.length),items:help.items.map(v=>v.lines.length),main:out.mainOptions.background.resource}));
