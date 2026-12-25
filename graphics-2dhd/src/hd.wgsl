struct Vertex {pos:vec4f,normal:vec4f,color:vec4f,uv:vec4f,joint:vec4f,weight:vec4f}
struct Item {transform:mat4x4f,normal:mat4x4f,origin:vec4f,cell:vec4f,params:vec4f}
struct Globals {view:vec4f,camera:vec4f,focus:vec4f,hero:vec4f,clip:vec4f,fx:vec4f}
@group(0) @binding(0) var<storage,read> vertices:array<Vertex>;
@group(0) @binding(1) var<storage,read> items:array<Item>;
@group(0) @binding(2) var<storage,read> g:Globals;
@group(0) @binding(3) var<storage,read> atlas:array<u32>;
@group(1) @binding(0) var shadows:texture_depth_2d;
@group(1) @binding(1) var pcf:sampler_comparison;
struct Out {
 @builtin(position) pos:vec4f,
 @location(0) uv:vec2f,
 @location(1) base:vec3f,
 @location(2) normal:vec3f,
 @location(3) world:vec3f,
 @location(4) coord:vec3f,
 @location(5) sun:vec3f,
 @location(6) @interpolate(flat) kind:u32
}
fn project(id:u32,j:u32)->Out{
 let v=vertices[id];
 let item=items[j];
 let cue=item.params.x==11.;
 let kind=select(u32(item.params.x),2u,cue);
 let p=(item.transform*v.pos).xyz;
 let n=(item.normal*v.normal).xyz;
 var h=p.y*item.origin.w;
 var xy=item.origin.xy+vec2f(p.x,p.z*.56-p.y*.8284926)*item.origin.zw;
 var uv=v.uv.xy;
 if kind==2u {
  h=(1.-v.pos.y)*item.origin.w;
  xy=item.origin.xy+(v.pos.xy-vec2f(.5,1.))*item.origin.zw;
  let local=vec2f(select(v.pos.x,1.-v.pos.x,item.cell.z<0.),v.pos.y);
  uv=item.cell.xy+local*abs(item.cell.zw);
 }
 let turn=g.camera.y;
 let pivot=xy-g.focus.xy;
 let plane=vec2f(pivot.x*cos(turn)-(pivot.y+h*.828)*sin(turn)/.56,
                 (pivot.y+h*.828)*cos(turn)+pivot.x*.56*sin(turn)-h*.828);
 xy=g.focus.xy+plane*g.camera.x+vec2f(g.camera.z,g.fx.z);
 let lamp=xy+vec2f(.62,.48)*h;
 let shade=vec3f((lamp/g.view.xy-.5)*.84+.5,.76-h/4096.);
 var depth=.67-(xy.y+1.24*h)/10000.;
 if kind==2u {depth-=.009;}
 if kind==10u || cue {depth-=.22;}
 if kind==7u {depth=.997;}
 let ndc=xy*vec2f(2.,-2.)/g.view.xy+vec2f(-1.,1.);
 return Out(vec4f(ndc,depth,1.),uv,v.color.rgb,n,p,vec3f(xy,h),shade,kind);
}
@vertex fn vs(@builtin(vertex_index) id:u32,@builtin(instance_index) j:u32)->Out{return project(id,j);}
struct Cast { @builtin(position) pos:vec4f,@location(0) uv:vec2f,@location(1) @interpolate(flat) kind:u32 }
@vertex fn sun_vs(@builtin(vertex_index) id:u32,@builtin(instance_index) j:u32)->Cast{
 let o=project(id,j);
 return Cast(vec4f(o.sun.xy*vec2f(2.,-2.)+vec2f(-1.,1.),o.sun.z,1.),o.uv,o.kind);
}
fn tex(uv:vec2f)->vec4f{
 let p=vec2u(uv);
 // Live battle cels are packed into the last 64 rows as a vertical strip.
 if p.y>=4000u{return unpack4x8unorm(atlas[4000u*3840u+(p.y-4000u)*64u+p.x]);}
 return unpack4x8unorm(atlas[p.y*3840u+p.x]);
}
@fragment fn sun_fs(o:Cast){
 if o.kind==7u || (o.kind==2u && tex(o.uv).a<.5){discard;}
}
fn visibility(s:vec3f,diff:f32)->f32{
 let uv=vec2f(1.05)/vec2f(textureDimensions(shadows));
 let z=s.z-(1.4+2.2*(1.-max(diff,0.)))/4096.;
 var l=0.;
 for(var k=0u;k<4u;k++){
  let d=array<vec2f,4>(vec2f(-.9,.3),vec2f(.3,.9),vec2f(.9,-.3),vec2f(-.3,-.9))[k];
  l+=textureSampleCompareLevel(shadows,pcf,s.xy+d*uv,z);
 }
 return l*.25;
}
fn hash(p:vec2f)->f32{
 let a=fract(vec3f(p.xyx)*vec3f(.103,.119,.151));
 let b=a+dot(a,a.yzx+33.33);
 return fract((b.x+b.y)*b.z);
}
@fragment fn fs(o:Out)->@location(0) vec4f{
 let time=g.view.z;
 let pt=o.coord.xy;
 let theme=u32(g.view.w);
 let night=theme==6u||theme==7u;
 let tint=array<vec3f,8>(vec3f(1.24,1.08,.77),vec3f(1.05,1.1,1.18),vec3f(1.,.91,.95),
    vec3f(1.48,1.03,.59),vec3f(1.36,.89,.55),vec3f(1.15,1.,.84),vec3f(.37,.46,.93),vec3f(.53,.52,.84))[theme];
 let rel=(pt-g.clip.xy)/g.clip.zw;
 let sky=mix(select(vec3f(.29,.54,.86),vec3f(.029,.045,.17),night),
             select(vec3f(1.1,.81,.57),vec3f(.26,.15,.32),night),smoothstep(.0,.55,rel.y));
 let sun=normalize(vec3f(-.62,1.,.42));
 let actor=o.kind==2u;
 if o.kind==7u{
  let stars=step(.998,hash(floor(pt*.65)))*select(0.,1.4,night);
  return vec4f(sky+stars,.7);
 }
 var n=normalize(select(o.normal,vec3f(-.22,.55,.73),actor));
 var pigment=o.base;
 var rough=.8;
 var glow=vec3f(0.);
 let key=vec2f(g.hero.x,g.hero.y-.48*g.hero.w);
 if actor{
  let pixel=tex(o.uv);
  if pixel.a<.5{discard;}
  pigment=pow(pixel.rgb,vec3f(2.2));
  // Rim follows the outer silhouette. Lit hair and cloth receive more
  // reflected light than dark ink, keeping eyes and folds legible.
  let edge=1.-min(tex(o.uv+vec2f(-1.,0.)).a,tex(o.uv+vec2f(0.,-1.)).a);
  let bounce=1.-min(tex(o.uv+vec2f(1.,0.)).a,tex(o.uv+vec2f(0.,1.)).a);
  glow+=edge*select(vec3f(.17,.082,.03),vec3f(.09,.22,.45),night)*(.4+pixel.r);
  glow+=bounce*select(vec3f(.009,.021,.04),vec3f(.105,.026,.048),night);
  rough=1.;
 }else{
  if g.focus.w>0. && o.coord.z>32. && g.hero.w>0. && distance((pt-key)/g.hero.zw,vec2f(0.))<.67 &&
     pt.y+o.coord.z*.828>g.hero.y+2. && hash(floor(o.pos.xy*.5))<.88{discard;}
  let cell=vec2u(fract(o.uv)*vec2f(4.,2.));
  var surface=cell.x+4u*(1u-cell.y);
  if o.kind==5u||o.kind==1u{surface=4u;}
  if o.kind==8u{surface=6u;}
  var axis=select(o.world.xz,vec2f(o.world.x,-o.world.y),abs(n.z)>.6);
  if abs(n.x)>.6{axis=vec2f(o.world.z,-o.world.y);}
  let uv=floor(axis*.48);
  let start=vec2f(f32(surface)*64.,3744.);
  let tile=start+fract(uv/64.)*64.;
  let texture=tex(tile);
  let data=tex(tile+vec2f(0.,64.));
  let gradient=vec2f(tex(start+fract((uv+vec2f(1.,0.))/64.)*64.).g,tex(start+fract((uv+vec2f(0.,1.))/64.)*64.).g)-texture.g;
  n=normalize(n+vec3f(gradient.x,0.,gradient.y)*.36);
  rough=texture.b;
  pigment*=pow(texture.r*1.23,2.)*(.43+.69*data.g);
  let irregular=hash(floor(uv/vec2f(5.,4.)));
  if o.kind==8u||surface==6u{
   let wind=sin(uv.x*.047+uv.y*.033+time*1.45);
   let bed=sin(uv.y*.073+uv.x*.047)+.6*sin(uv.x*.17-uv.y*.034);
   pigment*=.92+.11*irregular+.077*bed;
   if o.kind==8u{
    // Rooted tufts, including a gold tip only at the top of a blade.
    let seed=hash(floor(uv/vec2f(7.,5.)));
    let tuft=fract(uv/vec2f(7.,5.))*vec2f(7.,5.);
    let blade=abs(tuft.x-3.+floor((4.-tuft.y)*(.35+wind*.18)));
    let grass=smoothstep(.0,.16,o.base.g-o.base.r*.94);
    pigment*=mix(vec3f(1.),mix(vec3f(.61,.85,.92),vec3f(1.06,1.02,.78),.5+.29*bed),grass);
    if seed>.52 && tuft.y>0. && blade<.55{
     pigment+=grass*select(vec3f(.016,.045,.006),vec3f(.115,.124,.014),tuft.y<2.);
    }
   }
  }
  if o.kind==9u{pigment*=1.24;}
  let warm=smoothstep(.46,.86,o.base.r)*smoothstep(.28,.67,o.base.g);
  glow+=data.r*warm*vec3f(2.35,1.31,.41)*(.96+.04*sin(time*3.2+uv.x*.06));
  if o.kind==6u&&night{
   glow+=o.base*smoothstep(.55,.9,max(o.base.r,o.base.b))*(1.+.26*sin(time*2.+o.world.x*.02));
  }
  if o.kind==4u{
   let ripple=sin(uv.y*.68+time*2.+sin(uv.x*.092+time))+sin(uv.x*.21-uv.y*.56+time*.94);
   n=normalize(n+vec3f(.07*ripple,0.,.16*ripple));
   let ribbons=sin(uv.y*.4+.9*ripple+time*.85+sin(uv.x*.47));
   let reflection=sky*(.24+.09*ripple)+vec3f(.01,.065,.057)*smoothstep(.72,.94,ribbons);
   pigment=mix(pigment,reflection,.52);
   let sparkle=step(.84,hash(floor(uv/vec2f(4.,1.))))*smoothstep(1.05,1.78,ripple);
   glow+=vec3f(1.15,1.04,.84)*sparkle;
   glow+=vec3f(.94,.81,.52)*smoothstep(1.61,1.95,ripple)*(.3+exp(-abs(rel.x-.63)*9.));
  }
 }
 let diff=dot(sun,n);
 let lit=visibility(o.sun,diff);
 let view=normalize(vec3f(0.,.56,.828));
 let rim=pow(1.-max(0.,dot(view,n)),4.);
 let spec=pow(max(dot(n,normalize(sun+view)),0.),mix(52.,8.,rough))*(1.-rough)*.44;
 let ambient=select(vec3f(.33,.39,.5),vec3f(.114,.146,.31),night);
 var irradiance=ambient+max(diff,.0)*lit*tint*1.16;
 if !night && !actor && (theme==0u||theme==1u||theme==5u){
  // Broad moving pools of shade in world space, so the canopy does not
  // slide across the ground when the camera pans.
  let leaf=o.world.xz*.021+vec2f(.12,.08)*time;
  let cover=sin(leaf.x+sin(leaf.y*1.45))+.65*sin(leaf.y*.77+leaf.x*.32)+.24*sin(leaf.x*3.7-leaf.y*1.83);
  let sunspot=smoothstep(-.68,.84,cover);
  irradiance*=mix(vec3f(.49,.62,.84),vec3f(1.23,1.13,.99),sunspot);
 }
 if actor{
  irradiance=select(vec3f(.79,.75,.8),vec3f(.62,.61,.86),night)+.35*lit*tint;
 }
 let local=pt-g.clip.xy;
 for(var i=0u;i<3u;i++){
  let bulb=array<vec2f,3>(vec2f(.18,.31),vec2f(.82,.47),vec2f(.56,.62))[i];
  let distanceToLight=length((local-g.clip.zw*bulb)/vec2f(1.,.82));
  let light=select(vec3f(1.,.46,.17),vec3f(.18,.66,1.),i==1u&&night);
  let pool=max(0.,1.-distanceToLight/182.);
  irradiance+=light*(.94+.06*sin(time*3.7+f32(i)))*pool*pool*select(.36,2.75,night)*select(1.,.32,actor);
 }
 let contact=length((pt-g.hero.xy)/max(vec2f(1.),vec2f(g.hero.z*.47,g.hero.w*.12)));
 if !actor{irradiance*=.52+.48*smoothstep(0.,1.,contact);}
 var color=pigment*irradiance*g.camera.w+glow+tint*lit*(spec+rim*.045);
 let fog=select(vec3f(.41,.51,.62),vec3f(.078,.065,.18),night);
 let amount=(1.-smoothstep(-.19,.53,rel.y))*.26;
 if actor{return vec4f(color,-1.);}
 color=mix(color,fog,amount);
 // Store the circle of confusion before compositing the crisp controls.
 let distanceFromFocus=abs(pt.y+.6*o.coord.z-g.focus.z)/g.clip.w;
 let locked=o.kind==1u||o.kind==9u||o.kind==10u||g.fx.w>0.;
 return vec4f(color,select(smoothstep(.19,.56,distanceFromFocus),0.,locked));
}
