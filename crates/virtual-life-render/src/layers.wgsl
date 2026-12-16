struct Command {
    extent: vec4i, dst: vec4i, clip: vec4i, src: vec4i, diamond:vec4i,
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
    let xy=vec2f(area.xy+area.zw*corner)*vec2f(2.,-2.)/vec2f(draws[i].extent.xy)+vec2f(-1.,1.);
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
fn associated(p:vec4f)->vec4f{return vec4f(p.rgb*p.a,p.a);}
fn modEdge(x:f32,size:f32)->f32{return size*(1.-abs(fract(x/(2.*size))*2.-1.));}
fn bitmap(i:u32,pt:vec2f)->vec4f{
    let f=draws[i].flags;let d=draws[i].dst;let src=draws[i].src;
    let pix=vec2i(floor(pt));
    let s=src.xy+select(pix*src.zw/d.zw,pix%max(src.zw,vec2i(1)),f.z!=0);
    return texel(s,i);
}
fn original_layer(v:Vertex)->vec4f{
    let i=v.id;let f=draws[i].flags;
    let col=unpack4x8unorm(bitcast<u32>(f.y));
    let d=draws[i].dst;let src=draws[i].src;
    let pt=v.position.xy/f32(f.w)-vec2f(d.xy);
    let uv=pt/vec2f(d.zw);
    if f.x==9 {
        // Soft, low-frequency colour from the current scene, with a fine
        // woven diamond motif. This does not repeat any interactive art.
        let grid=fract(vec2f(pt.x+pt.y,pt.x-pt.y)/24.);
        let stitch=select(.0,.035,min(grid.x,grid.y)<.044);
        var colour=col.rgb;
        if src.z>1 && src.w>1 {
            let cell=uv*vec2f(6.,5.);
            let xy=vec2f(src.xy)+floor(cell)*vec2f(src.zw)/vec2f(7.,6.);
            let step=vec2f(src.zw)/vec2f(7.,6.);
            let t=smoothstep(vec2f(0.),vec2f(1.),fract(cell));
            let a=mix(texel(vec2i(xy),i),texel(vec2i(xy+vec2f(step.x,0.)),i),t.x);
            let b=mix(texel(vec2i(xy+vec2f(0.,step.y)),i),texel(vec2i(xy+step),i),t.x);
            colour=mix(colour,mix(a,b,t.y).rgb,.43);
        }
        return vec4f(colour*(1.-.69*distance(uv,vec2f(.5)))+stitch,1.);
    }
    if f.x==0{return bitmap(i,pt);}
    return unscaled_layer(v);
}
fn unscaled_layer(v:Vertex)->vec4f{
    let i=v.id;let f=draws[i].flags;
    let d=draws[i].dst;
    let pt=v.position.xy/f32(f.w)-vec2f(d.xy);
    if f.x==1{return unpack4x8unorm(bitcast<u32>(f.y));}
    if f.x==3{
        let uv=pt/vec2f(d.zw);
        let dim=vec2f(textureDimensions(stage));
        let p=vec2i(uv*dim);
        if textureLoad(depth,p,0)>=1. {discard;}
        let model=textureLoad(stage,p,0);
        return model;
    }
    // Unscaled, non-repeated original sprites use a direct texel lookup.
    return texel(draws[i].src.xy+vec2i(floor(pt)),i);
}
@fragment fn unscaled(v:Vertex)->@location(0) vec4f{
    return unscaled_layer(v);
}
@fragment fn original(v:Vertex)->@location(0) vec4f{
    return original_layer(v);
}
@fragment fn fs(v:Vertex)->@location(0) vec4f{
    let i=v.id;let f=draws[i].flags;
    let col=unpack4x8unorm(bitcast<u32>(f.y));
    let d=draws[i].dst;let src=draws[i].src;
    let pt=v.position.xy/f32(f.w)-vec2f(d.xy);
    let uv=pt/vec2f(d.zw);
    let modern=draws[i].extent.z==1;
    let hd=draws[i].extent.z==2;
    let panel=draws[i].extent.w;
    if hd && f.x==9 {
        let line=fract((pt.x+.43*pt.y)*.024);
        return vec4f(mix(vec3f(.028,.061,.118),vec3f(.09,.21,.32),1.-uv.y)+.012*step(.976,line),1.);
    }
    if hd && f.x==2 {
        let edge=min(min(pt.x,pt.y),min(f32(d.z)-pt.x,f32(d.w)-pt.y));
        let down=draws[i].options.z==2;
        let lit=down||draws[i].options.z==1||col.g>col.b;
        let accent=select(vec3f(.46,.67,.73),vec3f(.97,.75,.39),lit);
        let main=mix(vec3f(.073,.17,.26),vec3f(.035,.075,.15),uv.y);
        if edge<1. {return vec4f(accent,.97);}
        if pt.x<3.5&&uv.y>.23&&uv.y<.77{return vec4f(accent,1.);}
        let highlight=select(vec3f(.09,.17,.18),vec3f(.27,.15,.05),down);
        return vec4f(main+select(vec3f(0.),highlight,lit),.96);
    }
    if hd && panel==5 {
        let t=f32(draws[i].options.z)*.28;
        let axis=(uv-.5)*vec2f(1.,1.13);
        let u=floor((axis+vec2f(.055*sin(t),.031*cos(t)))*24.)+.5;
        let p=abs(u);
        if max(p.x,p.y)>9.||p.x+p.y>16.{discard;}
        let pip=length(u)<2.||length(p-vec2f(5.))<1.8;
        let color=select(vec3f(1.,.86,.62),vec3f(.09,.18,.28),pip);
        return vec4f(select(color,vec3f(.68,.46,.23),u.y>7.),1.);
    }
    if modern && f.x==9 {
        let grid=fract(vec2f(pt.x+pt.y,pt.x-pt.y)/48.);
        let emboss=.032*(1.-smoothstep(.008,.046,min(grid.x,grid.y)));
        let wash=1.-smoothstep(.03,.89,distance(uv,vec2f(.37,.19)));
        return vec4f(mix(vec3f(.06,.105,.217),vec3f(.15,.32,.51),wash)+emboss,1.);
    }
    if modern && panel==1 {
        let edge=min(min(pt.x,pt.y),min(f32(d.z)-pt.x,f32(d.w)-pt.y));
        var body=mix(vec3f(.19,.36,.55),vec3f(.073,.139,.29),uv.y);
        if edge<2. {body=vec3f(.33,.8,.87);}
        if edge<.85 {body=vec3f(.96,.94,.8);}
        return vec4f(body,1.);
    }
    if f.x==10 {
        let tall=draws[i].options.z==1;
        var pos=(pt-vec2f(d.zw)*.5)*480./f32(d.w)+vec2f(320.,240.);
        if tall {
            // Follow the original street and keep the runner below the menu.
            pos.x=pos.x-218.-clamp(240.*f32(d.z)/f32(d.w)-101.,0.,14.);
            if pos.y>121. && pos.y<335. && pos.x>205. {
                pos.x=modEdge(pos.x-205.,82.);
            }
            if pos.y>=335. && pos.x>320. {pos.x=320.-modEdge(pos.x-320.,58.);}
        }
        let limit=select(639.,319.,tall);
        let side=max(-pos.x,pos.x-limit);
        if side>0. {
            pos.x=select(modEdge(side*.18,26.),limit-modEdge(side*.19,25.),pos.x>0.);
        }
        let xy=clamp(pos,vec2f(0.),vec2f(639.,479.));
        let rgb=select(texel(vec2i(xy),i),soft(xy*vec2f(textureDimensions(source))/vec2f(640.,480.)-.5,i),draws[i].options.y==1).rgb;
        return vec4f(rgb*(1.-.46*smoothstep(0.,130.,side)),1.);
    }
    if f.x==9 || f.x==1 || f.x==3 {return original_layer(v);}
    if f.x==2{
        let radius=select(1.,min(6.,f32(d.w)*0.23),draws[i].options.y!=0);
        let delta=abs(pt-vec2f(d.zw)*0.5)-vec2f(d.zw)*0.5+radius;
        let edge=length(max(delta,vec2f(0.)))+min(max(delta.x,delta.y),0.)-radius;
        if edge>0.{discard;}
        if modern {
            if edge> -1.65 {return vec4f(.54,.91,.96,1.);}
            let shine=select(0.,.19,edge> -3. && uv.y<.45);
            return vec4f(col.rgb*(1.34-.56*uv.y)+shine,1.);
        }
        let border=select(vec3f(.43,.27,.14),vec3f(.97,.81,.50),edge< -0.55);
        if edge> -1.55{return vec4f(border,1.);}
        let shine=select(0.,.08,edge> -2.6);
        let grain=sin(pt.x*1.3+pt.y*12.6)*.009;
        return vec4f(col.rgb*(1.19-.32*uv.y)+shine+grain,col.a);
    }
    if f.x==4{return vec4f(col.rgb,col.a*(1.-smoothstep(.18,.5,length(uv-.5))));}
    if f.x==5{
        let delta=uv-vec2f(.1+.11*f32((draws[i].options.z*3)%8),.32);
        return vec4f(col.rgb,col.a*exp(-dot(delta,delta)*3.));
    }
    if f.x==6 || f.x==7{
        let sample=soft(vec2f(src.xy)+uv*vec2f(src.zw)-.5,i);
        if f.x==6{return vec4f(col.rgb,col.a*sample.r);}
        return sample;
    }
    if f.x==8 {
        let diamond=draws[i].diamond;
        let dist=abs(v.position.xy/f32(f.w)-vec2f(diamond.xy))/vec2f(diamond.zw);
        if dist.x+dist.y>1.{discard;}
        if dist.x+dist.y>.915{return select(vec4f(.43,.28,.18,1.),vec4f(.98,.86,.65,1.),dist.x+dist.y<.96);}
    }
    let base=bitmap(i,pt);
    if hd && panel==7 {
        // These scrolls carry the original text in the same indexed BMP as
        // the chrome. Keep bright neutral ink and the transparent corners.
        let luma=dot(base.rgb,vec3f(.25,.62,.13));
        let ink=smoothstep(.69,.91,min(base.r,min(base.g,base.b)));
        let brass=smoothstep(.15,.46,base.r-base.b)*smoothstep(.24,.57,luma);
        let paper=mix(vec3f(.018,.049,.105),vec3f(.09,.2,.29),luma);
        let colour=mix(paper,vec3f(.31,.63,.71),brass);
        return vec4f(mix(colour,vec3f(1.,.94,.82),ink),base.a);
    }
    if hd && (panel==3||panel==6){
        let luma=dot(base.rgb,vec3f(.25,.62,.13));
        let dark=mix(vec3f(.023,.044,.104),vec3f(.115,.28,.395),luma);
        let bright=mix(vec3f(.41,.73,.77),vec3f(1.,.94,.81),luma);
        let mapped=mix(dark,bright,smoothstep(.63,.92,luma));
        return vec4f(mapped,base.a);
    }
    if hd{return base;}
    if draws[i].options.y!=1 || f.z!=0 {return base;}
    // Palette animation and colour-keyed sprites cannot use the offline HD
    // plates. Reconstruct after palette lookup. A sprite sheet's next frame
    // must never bleed into the current one, even when scaled down.
    let pos=clamp(vec2f(src.xy)+uv*vec2f(src.zw)-.5,vec2f(src.xy),vec2f(src.xy+src.zw-1));
    let center=vec2i(floor(pos+.5));
    let offset=pos-vec2f(center);
    let side=select(vec2i(-1),vec2i(1),offset>=vec2f(0.));
    let q=clamp(center+side,src.xy,src.xy+src.zw-1);
    let p=associated(texel(center,i));
    let a=associated(texel(vec2i(q.x,center.y),i));
    let b=associated(texel(vec2i(center.x,q.y),i));
    let c=associated(texel(q,i));
    let t=abs(offset);
    var filtered=mix(mix(p,a,t.x),mix(b,c,t.x),t.y);
    // Prefer a continuous diagonal. Weight fades to zero at texel centres.
    let ab=distance(a,b);
    let pc=distance(p,c);
    let bias=(pc-ab)/(ab+pc+.12);
    let knee=t.x*t.y*.58*bias;
    filtered=clamp(filtered+(a+b-p-c)*knee,vec4f(0.),vec4f(1.));
    let colour=mix(filtered,p,select(.19,.08,filtered.a<.999));
    return vec4f(colour.rgb/max(.00001,colour.a),colour.a);
}
