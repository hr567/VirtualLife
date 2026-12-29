struct Vertex {
    pos: vec4f, normal: vec4f, color: vec4f, uv: vec4f, joint: vec4f, weight: vec4f,
}
struct Instance {
    transform:mat4x4f, normal:mat4x4f, origin:vec4f, view:vec4f,
}
@group(0) @binding(0) var<storage,read> vertices:array<Vertex>;
@group(0) @binding(1) var<storage,read> draws:array<Instance>;
@group(0) @binding(2) var<storage,read> bones:array<mat4x4f>;
@group(0) @binding(3) var<storage,read> weave:array<u32>;
@group(1) @binding(0) var sun_depth:texture_depth_2d;
@group(1) @binding(1) var pcf:sampler_comparison;
struct Out {
    @builtin(position) position:vec4f,
    @location(0) normal:vec3f, @location(1) color:vec4f, @location(2) uv:vec4f,
    @location(3) local:vec3f, @location(4) @interpolate(flat) kind:u32,
    @location(5) sun:vec3f,
}
fn skin(a:Vertex,item:Instance)->mat4x4f{
    let ids=vec4u(a.joint+item.view.w);
    var bone=bones[ids.x]*a.weight.x;
    if a.weight.x<.99999 {
        bone=bone+bones[ids.y]*a.weight.y+bones[ids.z]*a.weight.z+bones[ids.w]*a.weight.w;
    }
    return bone;
}
fn pixel(p:vec3f,item:Instance)->vec2f {
    return item.origin.xy+vec2f(p.x,p.z*.56-p.y*.8284926)*item.origin.zw;
}
fn sunlight(p:vec3f,item:Instance)->vec3f {
    let h=p.y*item.origin.w;
    let xy=pixel(p,item)+vec2f(.48,.61)*h;
    return vec3f((xy/item.view.xy-.5)*.86+.5,.73-h/4096.);
}
@vertex fn sun_vs(@builtin(vertex_index) id:u32,@builtin(instance_index) inst:u32)->@builtin(position) vec4f{
    let a=vertices[id];
    let item=draws[inst];
    let p=(item.transform*skin(a,item)*a.pos).xyz;
    let light=sunlight(p,item);
    return vec4f(light.xy*vec2f(2.,-2.)+vec2f(-1.,1.),light.z,1.);
}
@vertex fn vs(@builtin(vertex_index) id:u32,@builtin(instance_index) inst:u32)->Out{
    let a=vertices[id];
    let item=draws[inst];
    let bone=skin(a,item);
    let normal=normalize((item.normal*bone*a.normal).xyz);
    let p=(item.transform*bone*a.pos).xyz;
    let kind=u32(item.view.z);
    let pt=pixel(p,item);
    // A pawn is always selectable, even in front of tall scenery.
    let depth=select(.66,.32,kind==2u)-(pt.y+p.y*item.origin.w*1.2)/15000.;
    let ndc=pt*vec2f(2.,-2.)/item.view.xy+vec2f(-1.,1.);
    return Out(vec4f(ndc,depth,1.),normal,a.color,a.uv,p,kind,sunlight(p,item));
}
fn visibility(coord:vec3f,n:f32)->f32{
    let texel=1.28/vec2f(textureDimensions(sun_depth));
    let bias=(1.2+2.*(1.-max(0.,n)))/4096.;
    var lit=0.;
    for(var i=0u;i<4u;i++){
        let delta=array<vec2f,4>(vec2f(-.81,-.27),vec2f(.27,-.81),vec2f(.81,.27),vec2f(-.27,.81))[i];
        lit+=textureSampleCompareLevel(sun_depth,pcf,coord.xy+texel*delta,coord.z-bias);
    }
    return .25*lit;
}
@fragment fn fs(v:Out)->@location(0) vec4f{
    let n=normalize(v.normal);
    let sun=normalize(vec3f(-.48,1.,.39));
    let eye=vec3f(0.,.56,.8284926);
    let diffuse=dot(n,sun);
    let lit=visibility(v.sun,diffuse);
    // The packed 4 x 2 swatches are in Blender UV order. glTF flips V.
    let cell=vec2u(fract(v.uv.xy)*vec2f(4.,2.));
    let surface=cell.x+(1u-cell.y)*4u;
    let specular=array<f32,8>(.14,.04,.18,.31,.045,.06,.09,.38)[surface];
    let gloss=pow(max(0.,dot(n,normalize(sun+eye))),select(25.,56.,surface==3u||surface==7u))
              *specular*(1.3-.45*v.uv.z);
    let rim=pow(1.-clamp(abs(dot(n,eye)),0.,1.),3.);
    let uv=vec2u(fract(v.uv.xy)*128.);
    let grain=unpack4x8unorm(weave[uv.y*128u+uv.x]).r;
    let shade=.72+.21*smoothstep(-.28,.24,diffuse)+.13*smoothstep(.29,.95,diffuse);
    var pigment=pow(max(v.color.rgb,vec3f(0.)),vec3f(1./2.2))*grain;
    let p=v.local.xz;
    if v.kind==8u {
        let b=vec2f(.8*p.x+.6*p.y,.8*p.y-.6*p.x);
        let a=sin(.046*b.x+.024*b.y)*sin(.039*b.x-.021*b.y);
        let seed=fract(dot(floor(b/13.),vec2f(.488,.731)));
        let leaf=1.-smoothstep(.08,.22,length((fract(b/13.)-.5)*vec2f(1.5,.58)));
        pigment*=.99+.024*a+.055*step(.71,seed)*leaf;
    }
    if v.kind==5u {
        let tile=fract(vec2f(p.x+p.y,p.y-p.x)*.026);
        pigment*=.94+.06*smoothstep(.012,.054,min(tile.x,tile.y));
    }
    if v.kind==4u {
        let line=abs(sin(.118*p.y+1.3*sin(.045*p.x+.044*p.y)));
        let glint=smoothstep(.91,1.,sin(.056*p.x+.08*p.y));
        pigment+=vec3f(.21,.2,.14)*glint*smoothstep(.82,.98,line);
    }
    if v.kind==7u {
        let dusk=smoothstep(0.,516.,p.y);
        return vec4f(mix(vec3f(.09,.11,.26),vec3f(.69,.38,.63),dusk),1.);
    }
    let halo=select(0.,.18,v.kind==6u&&pigment.r>.74);
    let occlusion=mix(vec3f(.67,.73,.86),vec3f(1.),lit);
    // Flat enamel tops use the board's sRGB ink under direct light. Retain
    // cast shadows here and the full material lighting on sides and bevels.
    if v.kind==9u && n.y>.999 {
        let ink=select(v.color.rgb*12.92,1.055*pow(v.color.rgb,vec3f(1./2.4))-.055,v.color.rgb>vec3f(.0031308));
        return vec4f(ink*occlusion,1.);
    }
    let rgb=pigment*shade*occlusion+halo;
    let bounce=vec3f(.087,.049,.033)*smoothstep(.05,.85,-n.y)
        +mix(vec3f(.021,.039,.073),vec3f(.25,.19,.11),lit)*rim;
    return vec4f(rgb+bounce+vec3f(1.,.948,.82)*gloss*lit,1.);
}
