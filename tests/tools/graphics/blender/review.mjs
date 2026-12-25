// Generate the reproducible GLB inspection plates without a browser, a GPU or Blender.
// A small software rasterizer reads the exported accessors, independent of the game.
import {mkdirSync,readFileSync,writeFileSync,readdirSync,existsSync} from 'node:fs';
import sharp from 'sharp';
import {gltf,models,scenes,stage} from '../../../../frontend/client/artwork/tools/catalog.mjs';
const out='output/style-review/';
mkdirSync(out+'meshes',{recursive:true});
const inventory=[];
const photos=[];
const plates=JSON.parse(readFileSync('graphics-3d/assets/hd/index.json','utf8'));
const files=readdirSync('graphics-3d/assets/blender',{recursive:true}).filter(p=>p.endsWith('.blend'));
const sw=210,sh=228,W=5*sw;
const clamp=v=>Math.max(0,Math.min(255,Math.round(v)));

function accessor(file,doc,id){
 const a=doc.accessors[id],view=doc.bufferViews[a.bufferView];
 const address=28+file.readUInt32LE(12)+(view.byteOffset??0)+(a.byteOffset??0);
 const array=({5126:Float32Array,5123:Uint16Array,5121:Uint8Array,5125:Uint32Array})[a.componentType];
 const length=({SCALAR:1,VEC2:2,VEC3:3,VEC4:4})[a.type];
 if(!length||view.byteStride)throw Error('Unsupported preview accessor '+id);
 return new array(file.buffer,file.byteOffset+address,a.count*length);
}

function plate(file,doc){
 const {attributes,indices}=doc.meshes[0].primitives[0];
 const data=id=>accessor(file,doc,id);
 const pos=data(attributes.POSITION), normal=data(attributes.NORMAL), color=data(attributes.COLOR_0);
 const tri=data(indices),joints=data(attributes.JOINTS_0);
 const meta=doc.accessors[attributes.POSITION];
 const mid=(meta.min[1]+meta.max[1])/2;
 const scale=Math.min((sh-22)/(meta.max[1]-meta.min[1]),(sw-20)/(meta.max[0]-meta.min[0]));
 const pixels=Buffer.alloc(sh*W*3);
 const depth=new Float32Array(sh*W).fill(-1e5);
 for(let i=0;i<sh*W;i++){
   const t=(i/W|0)/sh;
   pixels[i*3]=242-26*t;pixels[i*3+1]=239-25*t;pixels[i*3+2]=228-20*t;
 }
 for(const [k,angle] of [0,-.8,-Math.PI/2,Math.PI,-.65].entries()){
   const c=Math.cos(angle),s=Math.sin(angle);
   const points=[];
   for(let i=0;i<pos.length/3;i++){
     const x=pos[i*3],y=pos[i*3+1]-mid,z=pos[i*3+2];
     const u=x*c+z*s,w=z*c-x*s;
     const light=Math.max(0,normal[3*i]*(-.45*c-.4*s)+normal[3*i+1]*.72+normal[3*i+2]*(.4*c-.45*s));
     const channel=j=>255*(color[4*i+j]/65535)**(1/2.2)*(.76+.34*light);
     points.push([sw*(k+.5)+u*scale,sh*.5-(y*.974-w*.225)*scale,w*.974+y*.225,channel(0),channel(1),channel(2)]);
   }
   for(let i=0;i<tri.length;i+=3){
     const a=points[tri[i]],b=points[tri[i+1]],c=points[tri[i+2]];
     const [ax,ay]=a,[bx,by]=b,[cx,cy]=c;
     const denom=(by-cy)*(ax-cx)+(cx-bx)*(ay-cy);
     if(denom>=-.001)continue;
     const x1=Math.min((k+1)*sw-1,Math.ceil(Math.max(ax,bx,cx)));
     const y1=Math.min(sh-1,Math.ceil(Math.max(ay,by,cy)));
     for(let y=Math.max(0,Math.floor(Math.min(ay,by,cy)));y<=y1;y++)
     for(let x=Math.max(k*sw,Math.floor(Math.min(ax,bx,cx)));x<=x1;x++){
       const t=((by-cy)*(x-cx)+(cx-bx)*(y-cy))/denom;
       const u=((cy-ay)*(x-cx)+(ax-cx)*(y-cy))/denom,v=1-t-u;
       if(Math.min(t,u,v)<0)continue;
       const z=t*a[2]+u*b[2]+v*c[2],idx=y*W+x;
       if(z<=depth[idx])continue;
       depth[idx]=z;
       if(k===4){
         const ink=Math.min(t,u,v)<.085;
         const joint=joints[4*tri[i]];
         const dye=[[84,144,163],[216,165,111],[162,114,146],[126,128,191],[110,154,113],[99,168,172],[76,193,152],[206,109,141],[102,168,240],[198,173,75]][joint];
         for(let p=0;p<3;p++)pixels[idx*3+p]=ink?50:dye[p];
       }else{
         for(let p=3;p<6;p++)pixels[idx*3+p-3]=clamp(t*a[p]+u*b[p]+v*c[p]);
       }
     }
   }
 }
 return sharp(pixels,{raw:{width:W,height:sh,channels:3}}).png();
}

for(const name of models){
 const full=readFileSync('graphics-3d/assets/exported/'+name+'.glb');
 const mobile=readFileSync('graphics-3d/assets/exported/'+name+'.mobile.glb');
 const doc=gltf(full);
 const source=files.find(f=>f.replaceAll('\\','/').endsWith('/'+name+'.blend'));
 if(!source)throw Error('No editable source for '+name);
 const faces=doc=>doc.meshes.flatMap(m=>m.primitives).reduce((n,p)=>n+doc.accessors[p.indices].count/3,0);
 const entry={name,source:source.replaceAll('\\','/'),meshCount:doc.meshes.length,instances:doc.nodes.filter(n=>n.mesh!=null).length,
   triangles:faces(doc),mobileTriangles:faces(gltf(mobile)),bytes:full.length,mobileBytes:mobile.length,
   joints:doc.skins?.[0].joints.length??0,channels:doc.animations?.[0].channels.length??0,
   notes:doc.skins?'分件骨骼模型，动作按帧采样':'立体布景或装饰，按原版坐标投影'};
 inventory.push(entry);
 if(entry.joints){
   await plate(full,doc).toFile(out+'meshes/'+name+'.png');
   photos.push('<section><h2>'+name+' · '+entry.triangles+' / '+entry.mobileTriangles+' 三角形</h2><img loading="lazy" src="meshes/'+name+'.png" alt="正面、斜面、侧面、背面及蒙皮分组"></section>');
 }
}
const report={inventory,plates,scenes:scenes().map(s=>({...s,model:stage(s),hd:plates[s.source],method:s.id.includes('/')?'按原图重建两倍分辨率色彩和轮廓，三维共用':stage(s)?'按原图布局制作的三维场景或立体装饰':'界面及动画分层'}))};
writeFileSync(out+'inventory.json',JSON.stringify(report,null,2));
const links=[['compare.html','精修前后'],['game/index.html','实机对照'],['variants/index.html','事件与结局'],['inventory.json','资源清单'],['motions.json','动画映射']]
 .filter(([path])=>existsSync(out+path)).map(([path,label])=>'<a href="'+path+'">'+label+'</a>').join('　');
const rows=inventory.filter(r=>!r.joints).map(r=>'<tr><td>'+r.name+'</td><td>'+r.instances+'</td><td>'+r.triangles+'</td><td>'+r.mobileTriangles+'</td></tr>').join('');
const samples=existsSync(out+'models')?readdirSync(out+'models'):[];
const samplesFile=out+'game/viewport-loads.json';
let measurements='';
if(existsSync(samplesFile)){
 const captures=JSON.parse(readFileSync(samplesFile,'utf8'));
 measurements='<h1>窗口切换与模型加载</h1><p>同一游乐场存档，按下表顺序调整无头浏览器窗口。就绪用时包含测试轮询和浏览器调度。纹理数值为引擎最近上报的图像缓存，不含全部 GPU 内存。模型请求和传输字节为累计值。点击尺寸查看原始截图。</p><table><tr><th>窗口</th><th>就绪时间</th><th>纹理缓存</th><th>请求</th><th>传输</th></tr>'+
 captures.map(m=>'<tr><td><a href="game/blender-'+m.width+'x'+m.height+'.png">'+m.width+' × '+m.height+'</a></td><td>'+m.readyMs+' ms</td><td>'+(m.reportedTextureBytes/1048576).toFixed(1)+' MiB</td><td>'+m.modelRequests+'</td><td>'+(m.modelTransferBytes?(m.modelTransferBytes/1024).toFixed(1)+' KiB':'未报告')+'</td></tr>').join('')+'</table>';
}
const page=`<!doctype html><html lang="zh-CN"><meta charset="utf-8"><meta name="viewport" content="width=device-width">
<title>虚拟人生 · 模型校样</title><style>body{font:16px/1.6 system-ui;background:#231e1a;color:#efe9db;max-width:1050px;margin:2em auto;padding:0 18px}nav{position:sticky;top:0;background:#231e1a;padding:10px 0}a,h2{color:#edc887}img{width:100%}h2{font-size:16px;margin:28px 0 8px}table{width:100%;text-align:left;border-collapse:collapse}td{border-bottom:1px solid #443a32}p{max-width:52em}</style>
<h1>虚拟人生 · 模型校样</h1><nav>${links}</nav>
<p>动画映射按运行时的资源名列出可用模型。值为 null 的动画保留二维帧，映射到模型的资源还要根据当前图层的透明区域和加载情况决定是否绘制。</p>
<p>${models.length} 个工程，两档精度。人物使用十骨关节绑定，生物使用六骨绑定。地图与战斗场景使用立体地形与实例化模型，建筑背面按原画的窗格、檐口和配色延伸。高清位图采用程序处理，未逐张手绘。下表列出独立网格的三角形数量，重复实例只计一次。</p>
<table><thead><tr><th>场景</th><th>实例数</th><th>常规</th><th>移动</th></tr></thead>${rows}</table>
${measurements}<h1>地图、战斗与菜单构件</h1><p>每个共享网格展示一次，按单元格居中缩放。游戏中的位置和比例见实机对照。</p>${inventory.filter(r=>!r.joints && existsSync(out+'sets/'+r.name+'.png')).map(r=>'<h2>'+r.name+'</h2><img loading="lazy" style="width:auto;max-width:100%" src="sets/'+r.name+'.png">').join('')}
<h1>Blender 工程预览</h1>${samples.map(p=>'<h2>'+p+'</h2><img loading="lazy" src="models/'+p+'">').join('')}
<h1>GLB 导出检查</h1><p>从左到右为正面、斜面、侧面、背面和按关节着色的线框。此处展示绑定姿态，使用独立软件光栅器检查几何和顶点颜色。游戏光照与镜头见实机对照。</p>${photos.join('')}</html>`;
writeFileSync(out+'index.html',page);
console.log(inventory.length,'models',photos.length,'turnarounds',report.scenes.length,'scenes');
