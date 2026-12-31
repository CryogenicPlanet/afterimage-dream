// Temporal anti-aliasing. The stage camera moves by a fraction of a pixel each
// frame. This pass finds where every surface was in the last frame, and adds
// the new sample to it. Additive sparkles are drawn afterwards, on a still image.
@group(0) @binding(0) var<uniform> f:Frame;
@group(0) @binding(1) var fresh:texture_2d<f32>;
@group(0) @binding(2) var settled:texture_2d<f32>;
@group(0) @binding(3) var depth:texture_depth_2d;
@group(0) @binding(4) var stride:texture_2d<f32>;
@group(0) @binding(5) var bilinear:sampler;
struct Vertex { @builtin(position) clip:vec4f,@location(0) uv:vec2f }
@vertex fn screen(@builtin(vertex_index) i:u32)->Vertex{
    let p=vec2f(f32((i<<1u)&2u),f32(i&2u));
    return Vertex(vec4f(p*2.-1.,0.,1.),vec2f(p.x,1.-p.y));
}
// Average in a compressed range, so one bright sample cannot outweigh the
// rest of an edge, and separate brightness from colour for a tighter clip.
fn squash(c:vec3f)->vec3f {
    let x=c/(1.+max(c.r,max(c.g,c.b)));
    return vec3f(dot(x,vec3f(.25,.5,.25)),.5*(x.r-x.b),dot(x,vec3f(-.25,.5,-.25)));
}
fn stretch(y:vec3f)->vec3f {
    let x=clamp(vec3f(y.x+y.y-y.z,y.x+y.z,y.x-y.y-y.z),vec3f(0.),vec3f(.998));
    return x/(1.-max(x.r,max(x.g,x.b)));
}
// Catmull-Rom keeps the history sharp through many resamplings. Five
// bilinear taps, without the corners, which carry almost no weight.
fn recall(uv:vec2f,size:vec2f)->vec4f {
    let at=uv*size;
    let c=floor(at-.5)+.5;
    let t=at-c;
    let w0=t*(-.5+t*(1.-.5*t));
    let w1=1.+t*t*(-2.5+1.5*t);
    let w2=t*(.5+t*(2.-1.5*t));
    let w3=t*t*(-.5+.5*t);
    let w12=w1+w2;
    let a=(c-1.)/size;
    let b=(c+w2/w12)/size;
    let d=(c+2.)/size;
    let k=vec4f(w12.x*w0.y,w0.x*w12.y,w3.x*w12.y,w12.x*w3.y);
    let m=w12.x*w12.y;
    let near=textureSampleLevel(settled,bilinear,b,0.);
    let sum=near*m
        +textureSampleLevel(settled,bilinear,vec2f(b.x,a.y),0.)*k.x
        +textureSampleLevel(settled,bilinear,vec2f(a.x,b.y),0.)*k.y
        +textureSampleLevel(settled,bilinear,vec2f(d.x,b.y),0.)*k.z
        +textureSampleLevel(settled,bilinear,vec2f(b.x,d.y),0.)*k.w;
    return max(sum/(m+k.x+k.y+k.z+k.w),vec4f(0.));
}
@fragment fn settle(v:Vertex)->@location(0) vec4f {
    let size=vec2f(textureDimensions(fresh));
    let last=vec2i(size)-1;
    let px=vec2i(v.clip.xy);
    // Every sample sits this far from its own pixel's centre.
    let shift=f.jitter.xy*size*vec2f(-.5,.5);
    var sum=vec4f(0.);
    var total=0.;
    var mean=vec3f(0.);
    var square=vec3f(0.);
    var open=vec2f(1.,0.);
    var front=px;
    var nearest=2.;
    for(var i=0;i<9;i++) {
        let o=vec2i(i%3,i/3)-1;
        let q=clamp(px+o,vec2i(0),last);
        let raw=textureLoad(fresh,q,0);
        let c=squash(clamp(raw.rgb,vec3f(0.),vec3f(400.)));
        let d=vec2f(o)+shift;
        let w=exp(-2.29*dot(d,d));
        sum+=vec4f(c,raw.a)*w;
        total+=w;
        mean+=c;
        square+=c*c;
        open=vec2f(min(open.x,raw.a),max(open.y,raw.a));
        let z=textureLoad(depth,q,0);
        if z<nearest {nearest=z; front=q;}
    }
    let now=sum/total;
    // Follow the nearest surface in the neighbourhood, so an outline moves
    // with the body in front and not with the wall behind it.
    var trip=textureLoad(stride,front,0).xy;
    if trip.x>4. {
        let ndc=(vec2f(front)+.5)/size*vec2f(2.,-2.)+vec2f(-1.,1.);
        let h=f.inv*vec4f(ndc,nearest,1.);
        let was=f.before*vec4f(h.xyz/h.w,1.);
        trip=(ndc-f.jitter.xy-was.xy/max(.001,was.w))*vec2f(.5,-.5);
    }
    let back=v.uv-trip;
    if f.jitter.z>=1. || any(back<vec2f(0.)) || any(back>vec2f(1.)) {
        return vec4f(stretch(now.xyz),now.w);
    }
    mean/=9.;
    let speed=length(trip*size);
    let spread=sqrt(max(vec3f(0.),square/9.-mean*mean));
    let reach=spread*mix(1.55,1.,saturate(speed*.5))+.0006;
    let old=recall(back,size);
    let past=squash(old.rgb);
    // Pull a stale colour back along the line to the neighbourhood's centre.
    let off=past-mean;
    let k=abs(off)/reach;
    let kept=mean+off/max(1.,max(k.x,max(k.y,k.z)));
    let blend=max(f.jitter.z,mix(.065,.13,saturate(speed*.12)));
    return vec4f(stretch(mix(kept,now.xyz,blend)),
        mix(clamp(old.a,open.x,open.y),now.w,blend));
}
