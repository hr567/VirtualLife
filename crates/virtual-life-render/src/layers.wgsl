struct Command {
    dst: vec4i, clip: vec4i, src: vec4i, diamond:vec4i,
    flags: vec4i, options: vec4i,

}
@group(0) @binding(0) var<storage, read> draws: array<Command>;
@group(0) @binding(1) var stage: texture_2d<f32>;
@group(0) @binding(2) var depth: texture_depth_2d;
@group(0) @binding(3) var<storage,read> palettes:array<u32>;
@group(1) @binding(0) var source: texture_2d<u32>;
struct Vertex { @builtin(position) position:vec4f, @location(0) @interpolate(flat) id:u32 }
@vertex fn vs(@builtin(vertex_index) v:u32,@builtin(instance_index) i:u32)->Vertex{
    let corner=array<vec2i,6>(vec2i(0,0),vec2i(1,0),vec2i(0,1),vec2i(0,1),vec2i(1,0),vec2i(1,1))[v];
    let area=draws[i].clip;
    let xy=vec2f(area.xy+area.zw*corner)/vec2f(320.,-240.)+vec2f(-1.,1.);
    return Vertex(vec4f(xy,0.,1.),i);
}
fn texel(p:vec2i,i:u32)->vec4f{
    if(any(p<vec2i(0))||any(p>=vec2i(textureDimensions(source)))){return vec4f(0.);}
    let raw=textureLoad(source,p,0);
    if draws[i].options.x!=0 {return unpack4x8unorm(palettes[u32(draws[i].options.w)+raw.x]);}
    return vec4f(raw)/255.;
}
fn soft(p:vec2f,i:u32)->vec4f{
    let a=vec2i(floor(p));let t=fract(p);
    let hi=vec2i(textureDimensions(source))-1;
    let u=clamp(a,vec2i(0),hi);let v=clamp(a+1,vec2i(0),hi);
    return mix(mix(texel(u,i),texel(vec2i(v.x,u.y),i),t.x),mix(texel(vec2i(u.x,v.y),i),texel(v,i),t.x),t.y);
}
@fragment fn fs(v:Vertex)->@location(0) vec4f{
    let i=v.id;let f=draws[i].flags;
    let col=unpack4x8unorm(bitcast<u32>(f.y));
    let d=draws[i].dst;let src=draws[i].src;
    let pt=v.position.xy/f32(f.w)-vec2f(d.xy);
    let uv=pt/vec2f(d.zw);
    if f.x==1{return col;}
    if f.x==2{
        let radius=select(1.,min(6.,f32(d.w)*0.23),draws[i].options.y!=0);
        let delta=abs(pt-vec2f(d.zw)*0.5)-vec2f(d.zw)*0.5+radius;
        let edge=length(max(delta,vec2f(0.)))+min(max(delta.x,delta.y),0.)-radius;
        if edge>0.{discard;}
        let border=select(vec3f(.43,.27,.14),vec3f(.97,.81,.50),edge< -0.55);
        if edge> -1.55{return vec4f(border,1.);}
        let shine=select(0.,.08,edge> -2.6);
        let grain=sin(pt.x*1.3+pt.y*12.6)*.009;
        return vec4f(col.rgb*(1.19-.32*uv.y)+shine+grain,col.a);
    }
    if f.x==3{
        let dim=vec2f(textureDimensions(stage));
        let p=vec2i(uv*dim);
        let z=textureLoad(depth,p,0);
        let r=clamp((abs(z-.5)-.06)*21.,0.,3.)*dim.y/720.;
        var rgb=textureLoad(stage,p,0).rgb*4.;
        var occlusion=0.;
        for(var k=0;k<8;k++){
            let angle=f32(k)*.785398;
            let dir=vec2f(cos(angle),sin(angle));
            let s=clamp(p+vec2i(round(dir*r)),vec2i(0),vec2i(dim)-1);
            rgb+=textureLoad(stage,s,0).rgb;
            let diff=z-textureLoad(depth,clamp(p+vec2i(dir*6.),vec2i(0),vec2i(dim)-1),0);
            occlusion+=select(0.,.032,diff>.004 && diff<.06);
        }
        // Painted distance behind a depth-tested foreground diorama. Only
        // the ground and its cast shadows fade out towards the horizon.
        var alpha=1.;
        if draws[i].options.z==1 && z>=.839 {
            alpha=smoothstep(.44,.75,uv.y);
        }
        return vec4f(rgb/12.*(1.-occlusion-.16*dot(uv-.5,uv-.5)),alpha);
    }
    if f.x==4{return vec4f(col.rgb,col.a*(1.-smoothstep(.18,.5,length(uv-.5))));}
    if f.x==5{
        let delta=uv-vec2f(.1+.11*f32((draws[i].options.z*3)%8),.32);
        return vec4f(col.rgb,col.a*exp(-dot(delta,delta)*3.));
    }
    if f.x==6 || f.x==7{
        let sample=soft(vec2f(src.xy)+uv*vec2f(src.zw)-.5,i);
        if f.x==6{return vec4f(col.rgb,col.a*sample.r);}
        // At half size the original evaluation bitmap's palette dithering
        // aliases strongly. Average a complete source footprint before toning.
        if draws[i].options.z==1 {
            let p=vec2f(src.xy)+uv*vec2f(src.zw)-.5;
            let ink=(soft(p+vec2f(-.75,-.75),i).rgb+soft(p+vec2f(.75,-.75),i).rgb+
                     soft(p+vec2f(-.75,.75),i).rgb+soft(p+vec2f(.75,.75),i).rgb)*.25;
            let lum=dot(ink,vec3f(.28,.48,.24));
            let print=mix(ink,vec3f(lum),.42);
            return vec4f(clamp(pow(print,vec3f(.66))*1.34,vec3f(0.),vec3f(1.)),1.);
        }
        return sample;
    }
    if f.x==8 {
        let diamond=draws[i].diamond;
        let dist=abs(v.position.xy/f32(f.w)-vec2f(diamond.xy))/vec2f(diamond.zw);
        if dist.x+dist.y>1.{discard;}
        if dist.x+dist.y>.915{return select(vec4f(.43,.28,.18,1.),vec4f(.98,.86,.65,1.),dist.x+dist.y<.96);}
    }
    let pix=vec2i(floor(pt));
    let s=src.xy+select(pix*src.zw/d.zw,pix%max(src.zw,vec2i(1)),f.z!=0);
    var base=texel(s,i);
    if draws[i].options.y==1 && f.w>1 && base.a>0.{
        let side=select(vec2i(-1),vec2i(1),fract(pt)>=vec2f(.5));
        let a=texel(s+vec2i(side.x,0),i);
        let b=texel(s+vec2i(0,side.y),i);
        let c=texel(s-vec2i(side.x,0),i);
        let e=texel(s-vec2i(0,side.y),i);
        if all(a==b)&&any(c!=a)&&any(e!=b){base=a;}
        else if all(a==b)&&all(c==a)&&all(e==b)&&a.a==base.a&&distance(a.rgb,base.rgb)<.43{base=mix(a,base,.5);}
    }
    return base;
}
