@group(0) @binding(0) var image:texture_2d<f32>;
@group(0) @binding(1) var<storage,read> info:array<vec4i>;
@vertex fn vs(@builtin(vertex_index) i:u32)->@builtin(position) vec4f{
    return vec4f(array<vec2f,3>(vec2f(-1.,-1.),vec2f(3.,-1.),vec2f(-1.,3.))[i],0.,1.);
}
@fragment fn fs(@builtin(position) p:vec4f)->@location(0) vec4f{
    let dims=vec2f(info[2].xy);
    let src=info[0];let dst=info[1];let scale=info[2].z;
    let ratio=min(dims.x/640.,dims.y/480.);
    let pixel=(p.xy-dims*.5)/ratio+vec2f(320.,240.)-vec2f(dst.xy);
    if any(src.zw<=vec2i(0))||any(pixel<vec2f(0.))||any(pixel>=vec2f(dst.zw)){return vec4f(0.,0.,0.,1.);}
    let q=src.xy*scale+(vec2i(floor(pixel*f32(scale)))*src.zw/dst.zw);
    var c=textureLoad(image,q,0).rgb;
    if info[2].w==1 {c=select(pow((c+.055)/1.055,vec3f(2.4)),c/12.92,c<=vec3f(.04045));}
    return vec4f(c,1.);
}