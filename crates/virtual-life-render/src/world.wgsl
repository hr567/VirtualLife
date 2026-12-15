struct Vertex {p:vec4f,n:vec4f,color:vec4f}
struct Out {
 @builtin(position) position:vec4f,
 @location(0) normal:vec3f, @location(1) color:vec3f,
 @location(2) world:vec3f, @location(3) @interpolate(flat) kind:u32,
}
@group(0) @binding(0) var<storage,read> vertices:array<Vertex>;
@group(0) @binding(1) var<storage,read> poses:array<vec4f>;
@group(0) @binding(2) var<storage,read> scene:array<vec4f>;
fn project(xy:vec2f,z:f32)->vec4f{
 return vec4f(((xy-scene[0].xy)/scene[0].zw-.5)*vec2f(2.,-2.),z,1.);
}
fn sun()->vec3f{
 let az=.65+sin(scene[3].x*1.41)*.65;
 return normalize(vec3f(-sin(az),1.,-cos(az)*.68));
}
@vertex fn vs(@builtin(vertex_index) v:u32,@builtin(instance_index) i:u32)->Out{
 if i==0u {
  let p=array<vec2f,6>(vec2f(0.,0.),vec2f(1.,0.),vec2f(1.,1.),vec2f(0.,0.),vec2f(1.,1.),vec2f(0.,1.))[v]*scene[0].zw+scene[0].xy;
  return Out(project(p,.85),vec3f(0.,1.,0.),vec3f(1.),vec3f(p,0.),0u);
 }
 let mesh=vertices[v%1000000u];let pose=poses[i];
 let c=cos(pose.w);let s=sin(pose.w);
 let rotate=mat2x2f(c,s,-s,c);
 let norm=rotate*mesh.n.xz;
 let world=rotate*mesh.p.xz*pose.z;
 // The 500 x 268 event opening is wider than the logical 640 x 480 world.
 // Correct mesh proportions without changing the placement of their feet.
 let aspect=select(1.,(500.*480.)/(268.*640.),scene[3].w==1.);
 let height=mesh.p.y*pose.z*aspect;
 let n=vec3f(norm.x,mesh.n.y,norm.y);
 let foot=pose.xy+world*vec2f(1.,.58*aspect);
 if v>=1000000u{
 let p=foot-sun().xz*height/sun().y*vec2f(1.,.58);
 return Out(project(p,.84),n,mesh.color.rgb,vec3f(p,height),1u);
 }
 let p=foot-vec2f(0.,height*.815);
 let z=.5-((foot.y-scene[0].y-scene[0].w*.5)*1.405+height*.58)/(scene[0].w*4.+700.);
 return Out(project(p,clamp(z,.02,.82)),n,mesh.color.rgb,vec3f(foot,height),2u);
}
fn hash(p:vec2f)->f32{
 let q=fract(vec3f(p.xyx)*vec3f(.1031,.103,.0973));
 let r=q+dot(q,q.yzx+33.33);
 return fract((r.x+r.y)*r.z);
}
fn ground(p:vec2f)->vec3f{
 let rng=hash(floor(p*.53));
 let grid=vec2i(floor(p/8.));let dim=vec2i(scene[3].yz);
 var tag=0.;
 if all(grid>=vec2i(0)) && all(grid<dim){
 tag=scene[4+grid.y*((dim.x+3)/4)+grid.x/4][grid.x%4];
 }
 let uv=(p-scene[0].xy)/scene[0].zw;
 let tile=vec2f(p.x+p.y*1.72,p.x-p.y*1.72)/36.;
 let seam=min(fract(tile.x),fract(tile.y));
 let marble=sin(p.y*.05+sin(p.x*.06)*2.)*.045;
 var base=mix(scene[2].rgb,scene[1].rgb,.62+marble+sin(p.x*.018)*.11);
 if tag==126.{
 base=mix(vec3f(.13,.52,.64),vec3f(.51,.87,.87),.45+sin(p.y*.84+sin(.08*p.x)*2.)*.23);
 }else if tag==46. || dim.x==0{
 let grout=.91+.09*smoothstep(0.,.036,seam);
 base=mix(base,vec3f(.82,.77,.65),select(.05,.65,tag==46.))*grout*(.96+.08*hash(floor(tile)));
 }else if tag==35.{base=mix(base,vec3f(.23,.51,.23),.57);}
 let key=vec2f(.28+.19*sin(scene[3].x),.36);
 let light=exp(-dot(uv-key,uv-key)*4.);
 return base*(.88+light*.24+.055*rng)+vec3f(.065,.039,.017)*light;
}
@fragment fn fs(input:Out)->@location(0) vec4f{
 let p=input.world;
 if input.kind<2u{
 var base=ground(p.xy);
 if input.kind==1u{base=base*vec3f(.62,.68,.78);}
 return vec4f(base,1.);
 }
 let n=normalize(input.normal);
 let eye=vec3f(0.,.58,.815);let l=sun();
 let h=normalize(eye+l);
 let albedo=input.color;
 let rough=clamp(.85-albedo.b*.56,.22,.9);
 let gloss=pow(max(dot(n,h),0.),2./(rough*rough))*.23;
 let wrap=.45+.52*max(0.,dot(n,l))+.14*n.y;
 let rim=pow(1.-abs(dot(n,eye)),3.)*.13;
 let grain=(hash(floor(p.xy+vec2f(0.,p.z)))-.5)*.04;
 var rgb=albedo*(vec3f(.07,.11,.19)+wrap*vec3f(1.,.96,.84)+grain)+vec3f(1.,.84,.56)*(gloss+rim);
 if albedo.r>.98 && albedo.g>.68 && albedo.b<.6{rgb+=vec3f(.31,.26,.12);}
 return vec4f(rgb,1.);
}
