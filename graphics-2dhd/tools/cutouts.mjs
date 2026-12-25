// The bottom right of the lossless atlas holds 32 px props and arcade actions.
// The order is shared with the Rust atlas reader. Animated objects use 8 keys.
export const props={
 crystal:'宝石 道具', certificate:'奖状 记善证 毕业 训练合格 解雇 办事 公务员',
 book:'读书 授课 受教 参数 读写笔记 作家 教师 律师 牧师 研究生',
 heart:'心意 婚礼 爱心捐款', broken:'失恋', gold:'赔款 盘算 钱币 银行总裁',
 medical:'输液 医院 医生', case:'行囊 出行 逃课 公司董事长 职员 旅行家',
 flask:'药剂 实验室', screen:'电脑操作 游戏机 程序员', saucer:'飞碟',
 bolt:'意外 惊吓 乌云 爆炸 雷暴来客', medal:'欢呼 登顶 运动员 勇士 超人',
 home:'置屋 破屋 沙堡 闭门', note:'出场 指挥 歌手 演员 模特 舞厅',
 flower:'访客 画展 美术人员', search:'密谈 审理 追踪 警察 间谍 记者',
 carpet:'飞毯', tear:'训练落泪 狼狈 训练消极 倒地 昏沉 训练挨骂', ball:'打闹 训练 篮球场',
};
export function propFor(title){
 return Object.values(props).findIndex(t=>t.split(' ').includes(title))+1;
}
export function drawCutouts(pixel,outline,tone,top){
 const ink=0x26213a,gold=0xffbc44,red=0xec4556,aqua=0x48e9ee,ivory=0xfff4cb,blue=0x3874b8,wood=0x994a32;
 function cell(i,id,t){
  const X=512+i%48*32,Y=top+Math.floor(i/48)*32;
  const pt=(x,y,c)=>{if(x>0&&x<31&&y>0&&y<31)pixel(X+x,Y+y,c)};
  function box(x,y,w,h,c){for(let v=y;v<y+h;v++)for(let u=x;u<x+w;u++)pt(u,v,c)}
  function oval(x,y,a,b,c){
   for(let u=-a;u<=a;u++)for(let v=-b;v<=b;v++)if((u*b)**2+(v*a)**2<=(a*b)**2)
    pt(x+u,y+v,tone(c,u+v>b*.6?.62:v<-b*.45?1.3:1));
  }
  const wave=[0,1,2,1,0,-1,-2,-1][t];
  switch(id){
   case 'crystal':
    for(let y=0;y<21;y++){
     const r=y<6?6+y:Math.round((21-y)*.78);
     for(let x=-r;x<=r;x++)pt(16+x,y+6,y<6?(x<0?ivory:aqua):x<-r*.6?0x0794cb:x<0?aqua:x<r*.58?blue:0x134d96);
    }
    box(7,10,19,1,ivory);box(10,6,1,10,ivory);break;
   case 'certificate':
    box(4,6,24,18,gold);box(6,8,20,14,ivory);
    for(let u=0;u<3;u++)box(9,11+u*3,14-2*u,1,wood);
    box(20,21,5,6,red);oval(22,21,4,4,gold);break;
   case 'book':
    box(4,8,24,17,wood);
    for(let u=-11;u<=11;u++){
     box(16+u,6+Math.floor(4-Math.abs(u)*.37),1,14,ivory);
     if(u%10&&Math.abs(u)>1)for(let v=0;v<3;v++)pt(16+u,12+v*3-Math.floor(Math.abs(u)*.3),wood);
    }
    box(16,9,1,15,wood);break;
   case 'heart':case 'broken':
    oval(11,12,7,7,red);oval(21,12,7,7,red);
    for(let v=0;v<13;v++)box(4+v,14+v,25-v*2,1,tone(red,1-v*.03));
    if(id==='broken')for(let v=9;v<25;v++)box(16-(v%5>>1),v,2,1,ink);
    box(8,9,4,2,ivory);break;
   case 'gold':case 'medal':
    if(id==='medal'){box(9,3,6,13,red);box(17,3,6,13,blue)}
    oval(16,17,11,11,gold);oval(16,17,9,9,wood);oval(16,17,8,8,gold);
    box(15,11,2,13,ivory);for(let v=0;v<3;v++)box(12,12+v*4,8,2,ivory);break;
   case 'medical':
    box(12,6,8,8,wood);box(14,8,4,6,ivory);
    box(4,10,24,16,ivory);box(14,12,4,12,red);box(10,16,12,4,red);break;
   case 'case':
    box(11,5,10,9,ink);box(13,7,6,4,wood);box(4,10,24,16,wood);
    box(4,16,24,2,ink);for(let x of [8,22])box(x,10,2,16,gold);break;
   case 'flask':
    oval(16,20,9,8,ivory);box(12,6,9,10,ivory);box(10,5,13,3,wood);oval(16,21,7,6,aqua);box(12,18,3,3,ivory);break;
   case 'screen':
    box(5,6,22,17,ink);box(7,8,18,12,blue);box(4,23,24,3,ivory);
    for(let u=0;u<3;u++)box(9,10+3*u,10-u*2,1,aqua);break;
   case 'saucer':
    oval(16,15,8,9,aqua);oval(16,18,14,6,blue);
    for(let x=5;x<29;x+=5)oval(x,18,2,2,gold);break;
   case 'bolt':
    for(let y=4;y<28;y++)box(20-Math.floor(y*.65)+(y>14?6:0),y,7,1,gold);box(9,14,14,2,ivory);break;
   case 'home':box(7,14,18,12,ivory);box(13,18,6,8,wood);
    for(let j=0;j<11;j++)box(16-j,5+j,2*j+1,1,red);break;
   case 'note':box(11,7,2,16,blue);box(23,4,2,16,blue);for(let j=0;j<13;j++)box(11+j,8-(j>>2),1,4,aqua);
    oval(9,23,5,4,blue);oval(21,20,5,4,blue);break;
   case 'flower':
    box(15,13,3,15,0x409063);oval(21,22,5,2,0x59ad5c);
    for(let k=0;k<6;k++)oval(16+Math.round(Math.sin(k*1.047)*7),12+Math.round(Math.cos(k*1.047)*6),4,4,red);
    oval(16,12,4,4,gold);break;
   case 'search':for(let k=0;k<10;k++)box(16+k,16+k,4,4,wood);
    oval(13,13,10,10,gold);oval(13,13,8,8,blue);box(9,9,5,3,ivory);break;
   case 'carpet':
    for(let x=3;x<30;x++)box(x,10+Math.round(Math.sin(x*.3)*2),1,13,x%6===0?gold:red);break;
   case 'tear':
    for(let j=0;j<15;j++)box(16-(j>>1),3+j,(j>>1)*2+1,1,aqua);oval(16,20,8,8,aqua);box(12,17,3,4,ivory);break;
   case 'ball':oval(16,16,12,12,0xf88931);box(15,4,2,25,wood);box(4,15,25,2,wood);break;
   case 'mouse':case 'mouse-grey':case 'mouse-pink':case 'cub':case 'skater':{
    const fur=id==='mouse-grey'?0x9c9aad:id==='mouse-pink'?0xf58499:id==='cub'?0xefbc5e:0xa97458;
    const y=13+wave;
    for(let x of [8,24]){oval(x,y-5,5,5,fur);oval(x,y-5,3,3,red)}
    oval(16,23,9,6,id==='skater'?blue:fur);oval(16,y+1,12,9,fur);
    oval(16,y+5,7,4,ivory);oval(16,y+3,2,1,ink);
    for(let x of [11,21])box(x-1,y-2,3,t===5?1:4,ink);
    for(let x of [7,25])oval(x,24+(x===7?wave:-wave),4,3,ivory);
    if(id==='skater')box(4,29,23,1,aqua);break;
   }
   case 'fish':
    for(let j=-8;j<=8;j++)box(22+Math.abs(j),16+j+wave,8-Math.abs(j),1,red);
    oval(13,16,11,8,gold);oval(9,15,3,4,ivory);oval(8,15,2,2,ink);oval(18,18-wave,4,3,red);break;
   case 'comet':{
    // Banking plane. Keep the nose and wing tips inside the hit rectangle.
    const bank=[0,-1,1,2,1,0,-1,-2][t];
    for(let j=0;j<9;j++){
     box(3+j,17-j+bank,25-j*2,3,j===0?blue:j===1?aqua:ivory);
    }
    for(const x of [4,24]){box(x,17+bank,3,4,red);box(x,17+bank,3,1,gold);}
    oval(16,14,4,12,red);oval(16,10,3,5,blue);box(15,7,2,3,ivory);
    box(10,22,13,3,red);box(13,23,7,1,gold);
    box(15,25,3,3+(t%3),gold);box(16,25,1,2+(t%3),ivory);break;
   }
   case 'tinder':{
    for(let j=0;j<20;j++){
     const y=25-j;
     box(5+j,y,4,4,0x6d3443);box(5+j,y,3,3,wood);box(5+j,y,1,2,gold);
     box(24-j,y,4,4,wood);box(25-j,y,2,3,0xf2a24a);
    }
    for(const x of [7,26]){oval(x,26,3,3,wood);oval(x,26,2,2,gold);pt(x,26,wood)}
    if(t){oval(16,15,4,3+t,red);oval(16,16,2,1+t,gold);pt(12+t,10-t,ivory);}
    break;
   }
   case 'ember':
    for(let j=0;j<15;j++)box(15-Math.floor(j*.54)+Math.round(wave*Math.sin(j*.3)),3+j,j,1,red);
    oval(16,19,10,10,red);oval(16,20-wave,7,7,gold);oval(16,22-wave,4,5,ivory);break;
   case 'mallet':{
    const down=t%2===1, y=down?13:5;
    for(let k=0;k<16;k++){
     const x=10+k,v=y+5+Math.round(k*(down?.4:1));
     box(x,v,4,4,wood);box(x,v,3,1,gold);
    }
    box(3,y,20,11,red);box(3,y+8,20,3,0x9c2847);box(5,y-1,3,13,gold);box(18,y-1,3,13,gold);
    box(9,y+1,8,2,ivory);box(10,y+5,5,1,0xff794a);
    if(down)for(const x of [5,10,17]){box(x,26,1,3,gold);box(x+1,28,2,1,ivory);}
    break;
   }
   default:throw Error(id);
  }
  outline(X,Y,32,32);
 }
 Object.keys(props).forEach((id,i)=>cell(i,id,0));
 const actors=['mouse','mouse-grey','mouse-pink','fish','comet','cub','ember','mallet','tinder','skater'];
 for(const [i,id] of actors.entries())for(let t=0;t<8;t++)cell(48+i*8+t,id,t);
}
