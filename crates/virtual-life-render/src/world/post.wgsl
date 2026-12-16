struct Globals {view:vec4f,camera:vec4f,focus:vec4f,hero:vec4f,clip:vec4f,fx:vec4f}
@group(0) @binding(0) var scene:texture_2d<f32>;
@group(0) @binding(1) var depth:texture_depth_2d;
@group(0) @binding(2) var<storage,read> g:Globals;
@vertex fn vs(@builtin(vertex_index) id:u32)->@builtin(position) vec4f{
 return vec4f(array<vec2f,3>(vec2f(-1.,-1.),vec2f(3.,-1.),vec2f(-1.,3.))[id],0.,1.);
}
fn hash(p:vec2f)->f32{
 let a=fract(vec3f(p.xyx)*vec3f(.103,.119,.151));
 let b=a+dot(a,a.yzx+33.33);
 return fract((b.x+b.y)*b.z);
}
fn film(x:vec3f)->vec3f{
 return clamp((x*(2.51*x+.03))/(x*(2.43*x+.59)+.14),vec3f(0.),vec3f(1.));
}
@fragment fn fs(@builtin(position) pos:vec4f)->@location(0) vec4f{
 let size=vec2i(textureDimensions(scene));
 let scale=f32(size.x)/g.view.x;
 let pt=pos.xy/scale;
 let uv=(pt-g.clip.xy)/g.clip.zw;
 let time=g.view.z;
 let mobile=g.fx.x>0.;
 let offset=vec2i(i32(g.fx.y*sin(pt.y*.11+time*8.)*scale*4.),0);
 let center=clamp(vec2i(pos.xy)+offset,vec2i(0),size-1);
 let c=textureLoad(scene,center,0);
 // Negative alpha marks crisp animated cutouts. Never blur a face or
 // place a full-bright particle over the eyes.
 if c.a<0.{
  let lit=film(max(vec3f(0.),c.rgb*.83));
  return vec4f(pow(lit,vec3f(.46)),1.);
 }
 let z=textureLoad(depth,center,0);
 var sum=c.rgb;
 var weight=1.;
 var bloom=max(vec3f(0.),c.rgb-.84);
 let taps=select(9u,4u,mobile);
 for(var j=0u;j<taps;j++){
  let r=(f32(j)+.5)/f32(taps);
  let disc=array<vec2f,9>(vec2f(1.,0.),vec2f(-.737,.675),vec2f(.087,-.996),
   vec2f(.608,.794),vec2f(-.985,-.174),vec2f(.844,-.537),vec2f(-.26,.966),
   vec2f(-.461,-.888),vec2f(.939,.343));
  let direction=disc[j]*sqrt(r)*scale;
  if c.a>.08 {
   let q=clamp(center+vec2i(direction*c.a*6.),vec2i(0),size-1);
   let pixel=textureLoad(scene,q,0);
   let w=select(1.,.065,textureLoad(depth,q,0)<z-.004||pixel.a<0.);
   sum+=pixel.rgb*w;
   weight+=w;
  }
  let bright=textureLoad(scene,clamp(center+vec2i(direction*10.),vec2i(0),size-1),0).rgb;
  bloom+=max(vec3f(0.),bright-.84);
 }
 var color=sum/weight+bloom*(.49/f32(taps+1u));
 let night=g.view.w>=6.;
 let ray=uv.x+.4*uv.y+.025*sin(time*.3);
 let streaks=.71+.19*sin(ray*157.+sin(ray*12.)*3.)+.1*sin(ray*327.);
 let shaft=pow(.5+.5*sin(ray*17.+sin(ray*5.)*3.),5.)*(1.-uv.y)*streaks;
 color+=select(vec3f(.16,.108,.047),vec3f(.029,.035,.09),night)*shaft;
 let mote=floor(pt)+vec2f(sin(time+pt.y*.016)*6.+time*4.,time*select(-13.,9.,night));
 let cell=floor(mote/48.);
 let seed=hash(cell);
 let p=fract(mote/48.)-.14-vec2f(seed,hash(cell+7.))*.72;
 let glow=select(vec3f(.89,.48,.13),vec3f(.71,.96,.32),night);
 let flicker=.54+.45*sin(time*2.8+seed*41.);
 let distanceToMote=length(p*select(vec2f(.61,1.25),vec2f(1.),night));
 color+=glow*flicker*step(.6,seed)*(exp(-distanceToMote*23.)*.23+1.-smoothstep(.009,.032,distanceToMote));
 let falloff=1.-.34*smoothstep(.24,.78,length(uv-.5));
 let shadow=1.-smoothstep(.03,.39,dot(color,vec3f(.24,.67,.09)));
 let grade=mix(vec3f(1.025,1.,.974),vec3f(.81,.97,1.16),shadow);
 let graded=film(max(vec3f(0.),color*grade*falloff*.69));
 return vec4f(pow(graded,vec3f(.454545)),1.);
}
