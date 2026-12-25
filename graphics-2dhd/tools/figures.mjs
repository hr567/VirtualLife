// 40 × 48, feet at row 45. The opposite diagonals share ink, not time.
// Each row is a complete costume. All paths below are authored in sprite pixels.
const colors=s=>s.split(' ').map(h=>parseInt(h,16));
const coats=[
 colors('f0ede0 8bc6df 637f72 ad502e 476141 325580 926346 89afe7 ededdf 293867 4035be b63439 c5ab84 534643 e4ba46 ad7646 32273e 443c39 728090 56687d 38586a 2c589e b96d35 393447 413b48 d9ddd4 e5c26c 593c38 e4dabd'),
 colors('fff6df ae724f e8af54 3ca795 748043 39649b 39374b f5f0df f18b90 282438 c83142 333143 e6d7b6 a04635 255774 b48645 403244 483c53 4254b8 383548 432d3d 234591 754638 312d3a 393441 ce5254 e4ad65 edca99 877262')
];
// Original hair family, cut, and garment accent are independent of the body palette.
const cuts=[
 'crop part wave part crop crop wave part part wave crest long wave part long crest flame part tuft side part tuft crest tousle crop side tuft tousle part',
 'tail bob bun long tail tail bob wave wave veil ribbon long tail bun tousle crop flame bob ribbon wave bun tail tail bob bob long tail bob ribbon'
].map(s=>s.split(' '));
const heads=[
 colors('ad7151 bc804d 986044 9b6446 885841 a77754 b88252 b9774e a36a4e b17c50 f6ca55 c4834e b17751 a76a4c f2cc72 bc8053 ed671d 945e42 a96747 a8795c a88066 453448 b67a51 c08554 815743 a5a0a2 b1754d ad704c b6794f'),
 colors('f0c469 352839 f0c669 f4cf77 e5b655 eec566 e9b659 f7d775 f3c969 e9c071 f1c652 f6cf6d f5c965 efbc60 8bcddd e4b05d ef5b26 ecc669 f5d06c f7cc76 e8bd64 f0be58 f5c878 ebba5a f0c768 f5d879 efbf61 f5ca68 f0c36a')
];
const [ink, seam, plum, gold, pale, red, ruby, ice, ivory, boot, leather, copper, navy]=
 colors('191426 382337 49344d e5a542 ffe798 d4483c 8b243d 86dedd fff3d3 322332 704030 b66b3a 293352');
const skin=colors('743746 b45b47 ec8758 fbb47a ffdb9e fff1be');
const round=Math.round;
function mix(a,b,t){
 return [16,8,0].reduce((v,s)=>v*256+round((a>>s&255)*(1-t)+(b>>s&255)*t),0);
}
function ramp(c){
 return [mix(ink,c,.18),mix(0x291831,c,.37),mix(0x4a3142,c,.62),c,mix(c,0xffeab1,.44),mix(c,ivory,.8)];
}
// Heel strike, load, pass and toe-off. The far foot leads by half a cycle.
// The head trails the hips. Fabric and hair arrive two to four ticks later.
const sole=[-5,-5,-4,-3,-2,-1,0,1,2,3,4,5,5,5,5,4,3,2,0,-2,-3,-4,-5,-5];
const lift=[0,0,0,0,0,0,0,0,0,0,0,0,0,1,3,4,5,5,5,4,3,2,1,0];
const bounce=[0,0,1,1,1,0,0,-1,-1,-1,0,0];
const swing=[5,5,5,4,3,2,1,0,-1,-2,-3,-4,-5,-5,-5,-4,-3,-2,-1,0,1,2,3,4];
const strike=[ // shoulder shift, lead elbow, hand, body dip
 [0,-6,25,-8,28,0],[1,-5,26,-3,25,1],[2,-4,26,0,25,2],
 [2,-4,25,-1,23,2],[0,-8,24,-10,21,0],[-2,-11,22,-16,20,-1],
 [-2,-11,22,-16,21,0],[-1,-10,23,-15,22,1],[0,-8,24,-11,24,1],
 [1,-6,25,-8,26,1],[0,-6,25,-7,27,0],[0,-6,25,-8,28,0]
];
const signal=[[-7,25,-10,27],[-9,24,-12,22],[-10,21,-11,16],[-10,20,-14,15],[-10,20,-10,14],[-10,21,-13,16]];
const obsidian=colors('241c31 48324b 583e4a 714849 ae7a57 e4b07d');
const uniform=colors('1a192d 28233c 343353 4a5271 7a91a1 bcc6bc');
// Colour-indexed clusters for the brow and crown. Use short broken highlights,
// wide shadow planes and a shared left key light, even on the back views.
const crown=[
 '.....22222.....',
 '...234443332...',
 '..34554444432..',
 '.3444333333432.',
 '.4433233323332.',
 '334322343223332',
 '232123332121332',
 '21.12322.111232',
 '1..1221...11232',
 '...12......1221',
 '....1......121.',
 '............1..'
];
const backHair=[
 '...2332223322..',
 '..23332223332..',
 '.2322233322322.',
 '.2333232233232.',
 '.2322322232231.',
 '.1223232122321.',
 '..12122212211..',
 '..11212112111..',
 '...1.111111.1..',
 '......11.1.....'
];
const bangs={
 part:['..33344432..','.343323321..','342233321...','32122321....','21.1221.....','1..121......','...1........'],
 wave:['.33322432..','3443234321.','2321232321.','3212321122.','21.221...1.','1..1.......'],
 tousle:['..32333233.','32334433322','34223123321','221.212321.','21..1122.1.','1.....1....'],
 crest:['....3422232','.423343234.','3344343332.','2323322321.','111221221..','...1..1....'],
 crop:['.32333333.','3432233221','221.1221..','1....1....'],
 bob:['.3344433332','34433234332','33322323322','22112122121','1...1..1..1'],
 tuft:['..2334222..','.3343433332','34332332332','23212221221','21..12..11.','1....1.....'],
};
const tabard=[1,8,9,14,18,19,20,21,24,28,29];
const capJobs=[1,5,6,7,16];
// Half widths from the temples to the chin. Keep the children's shorter jaw.
const childJaw=[4,5,6,6,6,6,5,5,4,2];
const adultJaw=[4,5,6,6,6,6,5,5,4,3,2];
export function drawFigure(pixel,id,index,key){
 const job=+id.slice(1), girl=+id.startsWith('w'), child=job===27;
 const cut=cuts[girl][job-1], cloth=ramp(coats[girl][job-1]), hair=ramp(heads[girl][job-1]);
 const leg=girl&&![5,6,11,16,17,24,25,28].includes(job)?skin:job===5?cloth:uniform;
 const skirt=girl&&[1,3,4,8,9,10,12,13,14,15,18,20,21,22,23,26,29].includes(job);
 const grid=new Int32Array(40*48).fill(-1);
 const dot=(x,y,c)=>{x=round(x)+20;y=round(y);if(x>0&&x<39&&y>0&&y<47)grid[y*40+x]=c;};
 const box=(x,y,w,h,c)=>{for(let v=0;v<h;v++)for(let u=0;u<w;u++)dot(x+u,y+v,c);};
 const line=(x,y,u,v,c,w=1)=>{
  const n=Math.max(Math.abs(u-x),Math.abs(v-y),1);
  for(let i=0;i<=n;i++) box(x+round((u-x)*i/n),y+round((v-y)*i/n),w,w,c);
 };
 const stamp=(x,y,rows,p)=>rows.forEach((s,j)=>[...s].forEach((t,i)=>{if(t!=='.')dot(x+i,y+j,p[+t])}));
 const disc=(x,y,w,h,p)=>{
  for(let j=-h;j<=h;j++)for(let i=-w;i<=w;i++){
   const r=(i/w)**2+(j/h)**2;
   if(r<=1)dot(x+i,y+j,p[r>.94?1:j>h*.44||i>w*.47?2:i+j<-w*.45?4:3]);
  }
 };
 const walk=key<48,back=key>=24&&key<48||key===62||key===63||key===59;
 const turning=key>=56&&key<64,side=key>=56&&key<60,front=key===60||key===61;
 const a=key%24,phase=walk?a:0,hit=key>=64&&key<76?strike[key-64]:null;
 const idle=key>=48&&key<=55?key-48:0;
 const bow=key>=76&&key<82?key-75:0, greet=key>=82&&key<88?signal[key-82]:null;
 const use=key>=88&&key<=91?key-87:0,jump=key>=92?key-91:0;
 const breath=key>=48&&key<56?[0,0,0,-1,-1,-1,0,0][key-48]:0;
 const dip=hit?hit[5]:bow?round(bow*1.55):jump?[0,2,0,-1,-1][jump]:walk?bounce[a%12]:breath;
 const sway=walk?round(swing[(a+21)%24]*.22):[49,50,56,59,61,63].includes(key)?-1:0;
 const lean=hit?hit[0]:bow?-round(bow*.55):use?-1:0;
 const x=lean+sway, y=20+dip+(child?3:0);
 const flick=walk?round(swing[(a+20)%24]*.35):hit?-lean:jump?-2:[0,0,-1,-1,-1,0,1,1][idle];
 const hip=y+(child?8:10);
 const shadowCoat=cloth[1], trim=[5,6,10,15,20,21,22,23].includes(job)?gold:cloth[4];
 // Trailing cloth behind the legs, with an uneven lower edge.
 if([10,22,23].includes(job)){
  const cloth2=job===10?uniform:ramp(red);
  for(let j=0;j<Math.min(18,46-y);j++){
   const r=x+5+round(j*(walk?.45:.25))+round(flick*j/18);
   box(x-3,y+j,r-x+4,1,cloth2[j>15?1:2]);
   if(j>2){box(r-3,y+j,3,1,cloth2[3]);dot(r,y+j,cloth2[4]);}
  }
 }
 function foot(near){
  const k=(phase+(near?0:12))%24;
  const sign=near?1:-1, stride=walk?sole[k]:0;
  const spread=side?1:front?3:2;
  const xx=sign*spread+stride+(hit?sign*2:0)+(bow?round(bow*(near?1:-.6)):0);
  const yy=44+(near?0:-1)-(walk?lift[k]:jump?jump*(near?1:2):0);
  const bend=bow?round(bow*(near?.44:1.35)):round((walk?lift[k]:0)*.76);
  const knee=round((sign*2+xx)*.5)-bend;
  const ky=Math.min(41,round((hip+yy)*.5)+(bow?2:0));
  line(sign*2-2,hip,knee-2,ky-1,leg[near?2:1],5);
  line(knee-2,ky-1,xx-2,yy-4,leg[near?2:1],4);
  line(sign*2-1,hip,knee-1,ky-1,leg[near?3:2],3);
  line(knee-1,ky,xx-1,yy-3,leg[near?3:2],2);
  box(knee-1,ky,2,1,leg[near?4:3]);
  box(xx-2,yy-4,4,2,job===11||child?ivory:obsidian[2]);
  box(xx-2,yy-2,5,3,leather);
  const toe=front&&near?xx-2:xx-4;
  box(toe,yy,xx+3-toe,2,ink);
  box(toe+1,yy-1,xx+1-toe,2,near?boot:ink);
  box(toe+1,yy-1,3,1,near?copper:obsidian[2]);
  box(xx-1,yy-2,2,1,near?obsidian[5]:leather);
  dot(xx+1,yy-3,near?gold:obsidian[2]);
 }
 foot(false);foot(true);
 function arm(near){
  const sign=near?1:-1;
  const ax=x+sign*4, ay=y+2;
  let hand=ax+sign+(walk?swing[phase]*sign:0), hy=hip+1-(walk?round(Math.abs(swing[phase])*.4):0);
  if([2,3,7].includes(idle))hand+=sign;
  if(idle===6)hy--;
  let ex=round((hand+ax)*.5)+sign, ey=ay+4;
  if(!near&&hit){ex=hit[1];ey=hit[2];hand=hit[3];hy=hit[4];}
  if(!near&&greet){[ex,ey,hand,hy]=greet;}
  if(use){ex=x+sign*6;ey=y+6;hand=x-4+sign*2;hy=y+7-use;}
  if(bow){ex=ax+sign;ey=ay+5;hand=ax-round(bow*.82);hy=Math.min(42,hip+2);}
  if(jump){ex=ax+sign*(jump+1);ey=ay+5-jump*2;hand=ex+sign*2;hy=ey+6-3*jump;}
  if(near&&hit){hand=x+7;hy=y+7;ex=x+8;}
  const main=near?3:2;
  line(ax-2,ay-1,ex-2,ey-2,cloth[1],5);
  line(ax-1,ay,ex-1,ey-1,cloth[main],3);
  line(ax-2,ay,ex-2,ey-1,cloth[main+1]);
  line(ex-2,ey-1,hand-2,hy-1,cloth[1],4);
  line(ex-1,ey-1,hand-1,hy-1,cloth[main],2);
  if(near){box(ax-2,ay,4,1,trim);dot(ax-2,ay+1,cloth[5]);}
  if(job===25){box(ex-1,ey-2,3,1,ivory);box(ex-1,ey+1,2,1,ivory);}
  box(hand-2,hy-1,4,2,near?ivory:cloth[4]);dot(hand+1,hy,trim);
  const fy=hy+(hy<ey?-2:1);
  box(hand-2,fy,4,3,skin[1]);box(hand-2,fy,3,2,skin[near?4:3]);dot(hand,fy+1,skin[2]);
  if(near&&!back&&!hit&&!greet&&!use&&!jump&&!bow){
   if([2,3,4,9,18,20,21,28,29].includes(job)){
    const u=hand-4,v=fy+4;
    box(u+2,v-2,5,2,leather);box(u+3,v-2,3,1,gold);
    box(u,v,10,7,boot);box(u+1,v+1,8,5,leather);box(u+1,v,8,3,copper);
    box(u+1,v,7,1,obsidian[5]);box(u+4,v+2,2,2,gold);dot(u+4,v+2,ivory);
    for(const i of [1,8])dot(u+i,v+5,gold);
   }
   if(job===13){disc(hand,fy+3,5,4,ramp(0xe8ba86));for(const [i,c] of [red,ice,navy,ivory].entries())box(hand-3+i*2,fy+2+i%2,2,2,c);}
   if(job===15){line(hand,fy+1,hand-3,fy-8,boot,2);disc(hand-3,fy-8,2,2,uniform);box(hand-4,fy-9,2,1,ivory);}
  }
 }
 arm(false);
 // Separate lapels, lining, seams and hems from the limb silhouettes.
 const skirtEnd=Math.min(44,hip+(skirt||job===1?6:3));
 for(let j=y;j<=skirtEnd;j++){
  const r=j-y,belt=j-hip;
  const w=r<2?4:r<6?5:belt<0?4:5+(skirt?round(belt*.6):0);
  const mid=x+round(sway*(j-hip)/12)+(belt>1?round(flick*belt*.11):0);
  box(mid-w,j,w*2+1,1,cloth[1]);
  box(mid-w,j,w*2-1,1,cloth[2]);
  box(mid-w+1,j,w+1,1,cloth[3]);
  box(mid-w+1,j,2,1,cloth[4]);
  if(belt>0){
   for(let t=-w+1;t<w;t+=4)dot(mid+t,j,cloth[3]);
   if(j===skirtEnd-1)box(mid-w,j,w*2,1,trim);
  }
  if(job===25&&r%3===1)box(mid-w+1,j,w*2-2,1,ivory);
 }
 const v=x-(front||back?0:2);
 box(x-4,hip-1,9,2,boot);box(v-1,hip-1,3,2,gold);dot(v,hip,leather);
 if(!back){
  const collar=job===10||job===22||job===11?gold:ivory;
  line(x-5,y,v,y+5,cloth[1],2);line(x+4,y,v,y+5,cloth[1],2);
  line(x-4,y,v,y+4,collar);line(x+3,y,v,y+4,collar,2);
  if(tabard.includes(job)){
   const tie=job===24?ice:job===14?navy:red;
   box(v,y+3,2,5,tie);dot(v,y+8,ruby);dot(v,y+3,pale);
  }else if(job===11){
   box(v-2,y+4,5,4,ivory);box(v,y+4,1,3,navy);
  }else for(let i=4;i<hip-y;i+=3)dot(v,y+i,gold);
  if(job===1){box(x,y+5,3,1,red);box(x+1,y+4,1,3,red);}
  if([5,6,20,21,23].includes(job)){box(x,y+4,3,2,ruby);box(x,y+4,2,1,pale);}
  if(job===4||job===13){box(v-2,y+2,6,2,ruby);line(v,y+3,v+1,y+7,red,2);}
 }
 if([3,16,19,27,28,29].includes(job)){
  const bag=job===27?ramp(red):obsidian;
  if(back){
   box(x-5,y+2,11,11,bag[0]);box(x-4,y+3,9,9,bag[2]);
   box(x-4,y+3,8,4,bag[4]);box(x-4,y+3,7,1,bag[5]);
   box(x-3,y+8,7,3,bag[3]);box(x-1,y+6,2,2,gold);
  }else{
   line(x+3,y,x-4,hip,leather,2);line(x+3,y,x-4,hip,copper);
   box(x-2,y+6,2,2,gold);
  }
 }
 if(job===19&&!back){box(x-5,y+4,7,5,ink);box(x-3,y+4,3,1,ivory);box(x-3,y+5,3,3,uniform[3]);dot(x-2,y+5,ice);}
 arm(true);
 // Head follows the shoulder by one key on a walk and dips into a bow.
 const cx=x+(walk?round(swing[(a+22)%24]*.14):0)-(bow?1:0);
 const b=y-9+(bow?2:0)+(key===56||key===58||idle===5?1:0);
 const long=cut==='long'||cut==='veil',tail=['tail','ribbon','bun'].includes(cut);
 if(long){
  const p=cut==='veil'?uniform:hair;
  for(let i=0;i<17;i++){
   const u=cx+(back?-6:3)+round(flick*i/15);
   box(u,b+i,back?14:6,1,p[1]);box(u+1,b+i,back?11:4,1,p[2]);dot(u+3,b+i,p[3]);
   if(i>12)dot(u+i%4,b+i,p[1]);
  }
 }
 if(tail&&!back){
  const u=cx+7, v=b-3;
  disc(u,v,4,4,hair);
  if(cut!=='bun'){
   for(let i=0;i<12;i++){
    const tx=u+round(2+2*Math.sin(i*.33)+flick*i/14),tw=i>8?12-i:5;
    box(tx-2,v+i,tw,1,hair[1]);box(tx-1,v+i,Math.max(1,tw-2),1,hair[3]);dot(tx-1,v+i,hair[4]);
   }
   line(u+1+flick,v+9,u-1+flick,v+12,hair[2]);
  }
  box(u-2,v-1,3,4,ruby);box(u-1,v-1,2,2,red);dot(u-1,v,pale);
 }
 disc(cx,b+1,7,7,hair);
 const face=cx-(front?0:side?4:2);
 const fringe=()=>{
  stamp(cx-7,b-7,crown,hair);
  if(!back)stamp(cx-8,b-4,bangs[cut]??bangs.part,hair);
 };
 if(!back){
  // Jaw, ear, reflected light and a narrow strip of cheek warmth.
  const jaw=child?childJaw:adultJaw;
  for(const [r,w] of jaw.entries()){
   const left=face-w+(side?2:0);
   box(left,b-1+r,2*w,1,skin[r>7?1:2]);
   box(left,b-1+r,2*w-2,1,skin[r>6?3:4]);
   if(r===5||r===6)box(left,b-1+r,2,1,skin[5]);
  }
  // On adult faces the bangs part over the brows, not over the pupils.
  if(!child)fringe();
  const blink=key===54||key===53&&job%3===1||bow>=4||jump===1;
  const look=front?[-4,2]:side?[-3]:[-5,0];
  // Anchor the lower lid so the smaller eyes clear the fringe. One pixel
  // is the minimum catchlight; tint it instead of using a white highlight.
  const eyeHeight=child?4:3;
  const lid=b+6+(bow>2?1:0),v=lid-eyeHeight;
  const glasses=[3,7,18,24].includes(job);
  for(const ex of look){
   const u=face+ex;
   if(child)box(u-1,v-1,3,1,skin[1]);
   else{
    const outer=ex<0&&!side?u-1:u+2;
    const brow=mix(seam,hair[2],.55);
    const focused=hit&&key>=66&&key<=72;
    box(u,v-3,2,1,skin[3]);
    box(u,v-1,2,1,skin[4]);
    box(u,v-2,2,1,brow);
    dot(outer,v-2+(focused?-1:girl||blink?1:0),brow);
   }
   if(blink){box(u,v+1,3,1,seam);dot(u+2,v,skin[1]);}
   else{
    box(u,v,2,eyeHeight,ink);
    dot(u,lid-1,0x714342);
    dot(u,v,child?0xfff6cf:0xc7ad92);
    if(girl&&child)dot(u+2,v,ink);
   }
   if(!glasses){box(u,lid,2,1,skin[2]);dot(u,lid,skin[3]);}
  }
  const mouth=face-2+(!child&&(front||side)?1:0);
  if(!side)dot(mouth,b+5,skin[3]);
  box(mouth,b+7,2,1,greet||jump?ruby:0xb76345);
  if(hit&&key>=68&&key<=71)box(mouth,b+6,2,2,plum);
  if(!girl&&[20,21].includes(job))box(mouth-2,b+6,6,1,hair[1]);
  if(glasses){
   for(const ex of look){
    const u=face+ex;
    box(u-1,v-1,4,1,plum);
    box(u,lid,3,1,job===7?plum:0x975964);
    box(u+2,v,1,eyeHeight,plum);
    if(job===7)box(u-1,v,3,eyeHeight,navy);
    dot(u-1,v,0x7ca6b5);
   }
  }
  if(!front){
   box(cx+3,b+3,3,3,skin[2]);box(cx+3,b+3,2,2,skin[4]);
   if(girl)dot(cx+4,b+6,gold);
  }
 }
 if(child||back)fringe();
 if(back)stamp(cx-7,b-1,backHair,hair);
 else{
  if(!front){
   box(cx+2,b-1,3,4,hair[2]);line(cx+4,b-3,cx+2,b+4,hair[3]);
   line(cx+6,b-2,cx+4,b+1,hair[4]);
  }
  if(cut==='bob'||cut==='wave'||cut==='long'){
   line(cx+6,b-1,cx+5,b+7,hair[1],2);line(cx+5,b,cx+4,b+6,hair[3]);
   box(cx+4,b+7,2,2,hair[2]);dot(cx+4,b+4,hair[4]);
  }
 }
 if(['tuft','tousle','crest','flame'].includes(cut)){
  for(let t=0;t<4;t++){
   const u=cx-5+t*3, r=(job+t)%3;
   line(u,b-5,u-2,b-8+r,hair[2],2);
   line(u+1,b-5,u-1,b-7+r,hair[4]);dot(u,b-6+r,hair[5]);
  }
 }
 if(tail&&back){
  disc(cx+2,b-2,4,4,hair);
  if(cut!=='bun'){
   line(cx+1,b+1,cx+flick+2,b+10,hair[1],4);line(cx+2,b+1,cx+flick+1,b+9,hair[3],3);
   line(cx+2,b+1,cx+flick,b+7,hair[4]);
  }
  box(cx,b+1,6,2,ruby);box(cx+2,b,2,3,red);dot(cx+2,b+1,gold);
 }
 if(capJobs.includes(job)){
  const p=job===1?ramp(0xe8e2ce):job===7||job===16?obsidian:cloth;
  const r=job===5&&b>10?5:4;
  disc(cx,b-4,8,r,p);box(cx-7,b-5,14,4,p[3]);
  box(cx-6,b-6,9,1,p[4]);box(cx-5,b-7,6,1,p[5]);
  const brim=job===16||job===7?11:8;
  box(cx-brim+(back?2:-1),b-2,2*brim,2,p[1]);box(cx-brim+(back?2:-1),b-2,brim+2,1,p[4]);
  if(!back&&job===1){box(cx-5,b-6,5,1,red);box(cx-3,b-8,1,5,red);}
  if(job===5||job===6){box(cx-4,b-5,3,2,gold);dot(cx-3,b-5,pale);}
 }
 if(child||cut==='ribbon'){
  const u=cx+(back?0:4),v=b-4;
  box(u-2,v,5,2,ruby);box(u,v-1,2,4,red);dot(u,v,pale);
 }
 // Deliberately avoid a black halo on the sunward edge of light hair.
 for(let j=0;j<48;j++)for(let i=0;i<40;i++){
  const k=j*40+i;
  let c=grid[k];
  if(c<0){
   const up=grid[k-40],dn=grid[k+40],right=grid[k+1];
   if(!(up>=0||dn>=0||right>=0||grid[k-1]>=0))continue;
   c=dn>=0&&up<0&&j<17?mix(ink,dn,.39):right>=0&&i<16?mix(ink,right,.22):ink;
  }
  pixel(key*40+i,index*48+j,c);
 }
}
