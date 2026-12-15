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
struct Out {
    @builtin(position) position:vec4f,
    @location(0) normal:vec3f, @location(1) color:vec4f, @location(2) uv:vec4f,
    @location(3) local:vec3f, @location(4) @interpolate(flat) kind:u32
}
@vertex fn vs(@builtin(vertex_index) id:u32,@builtin(instance_index) inst:u32)->Out{
    let a=vertices[id];
    let item=draws[inst];
    let ids=vec4u(a.joint+item.view.w);
    var bone=bones[ids.x]*a.weight.x;
    if a.weight.x<.99999 {
        bone=bone+bones[ids.y]*a.weight.y+bones[ids.z]*a.weight.z+bones[ids.w]*a.weight.w;
    }
    let normal=normalize((item.normal*bone*a.normal).xyz);
    var p=(item.transform*bone*a.pos).xyz;
    let kind=u32(item.view.z);
    if kind==3u {p=vec3f(p.x+p.y*.29,0.,p.z-p.y*.22);}
    let pt=item.origin.xy+vec2f(p.x,p.z*.56-p.y*.8284926)*item.origin.zw;
    let depth=select(.66-(pt.y+p.y*item.origin.w*1.2)/15000.,.93,kind==3u);
    let ndc=pt*vec2f(2.,-2.)/item.view.xy+vec2f(-1.,1.);
    return Out(vec4f(ndc,depth,1.),normal,a.color,a.uv,a.pos.xyz,kind);
}
@fragment fn fs(v:Out)->@location(0) vec4f{
    if v.kind==3u {return vec4f(.14,.08,.09,.29);}
    if v.kind==1u {
        // A small bevel around the original event artwork. Never cover a number.
        if abs(v.local.x)+abs(v.local.z)<47.2 {discard;}
        return select(vec4f(.26,.15,.08,.53),vec4f(1.,.96,.74,.59),v.normal.z<0.);
    }
    let n=normalize(v.normal);
    let sun=normalize(vec3f(-.56,.77,.33));
    let eye=vec3f(0.,.56,.8284926);
    let diffuse=dot(n,sun);
    // The packed 4 x 2 swatches are in Blender UV order. glTF flips V.
    let cell=vec2u(fract(v.uv.xy)*vec2f(4.,2.));
    let surface=cell.x+(1u-cell.y)*4u;
    let specular=array<f32,8>(.46,.22,.68,1.55,.24,.36,.58,1.74)[surface];
    let gloss=pow(max(0.,dot(n,normalize(sun+eye))),select(22.,42.,surface==3u||surface==7u))
              *(1.-v.uv.z)*specular;
    let edge=smoothstep(.0,.27,abs(dot(n,eye)));
    let uv=vec2u(fract(v.uv.xy)*128.);
    let grain=unpack4x8unorm(weave[uv.y*128u+uv.x]).r;
    let shade=.77+.18*smoothstep(-.34,.17,diffuse)+.13*smoothstep(.31,.96,diffuse);
    let rgb=pow(max(v.color.rgb,vec3f(0.)),vec3f(1./2.2))*(shade-.14*(1.-edge))*grain;
    // Reserved alpha tag for the registered terrain material. Colour,
    // diffuse and specular are consumed by layers.wgsl at the same pixel.
    if v.kind==0u {return vec4f(dot(rgb,vec3f(.3,.5,.2)),clamp(.5*diffuse+.5,0.,1.)*edge,gloss,.4);}
    let alpha=select(.39,1.,v.kind==2u);
    let bounce=vec3f(.037,.018,.009)*smoothstep(.05,.85,-n.y);
    return vec4f(rgb+bounce+vec3f(.96,.89,.8)*gloss*.48,alpha);
}
