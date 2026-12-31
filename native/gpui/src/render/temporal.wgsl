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
    var mean_box=vec3f(0.);
    var sq_box=vec3f(0.);
    var mean_cross=vec3f(0.);
    var sq_cross=vec3f(0.);
    var open=vec2f(1.,0.);
    var front=px;
    var nearest=2.;
    var farthest=0.;
    var fast_trip=vec2f(0.);
    var fast_len2=-1.;
    var fast_z=2.;
    for(var i=0;i<9;i++) {
        let o=vec2i(i%3,i/3)-1;
        let q=clamp(px+o,vec2i(0),last);
        let raw=textureLoad(fresh,q,0);
        let c=squash(clamp(raw.rgb,vec3f(0.),vec3f(64.)));
        let d=vec2f(o)+shift;
        // Tighter reconstruction keeps cutlery, railings and distant masonry crisp
        // without aliasing thin edges in motion.
        let w=exp(-2.75*dot(d,d));
        sum+=vec4f(c,raw.a)*w;
        total+=w;
        mean_box+=c;
        sq_box+=c*c;
        let z=textureLoad(depth,q,0);
        if z<nearest {nearest=z; front=q;}
        if z>farthest {farthest=z;}
        if o.x==0 || o.y==0 {
            mean_cross+=c;
            sq_cross+=c*c;
            // Longest-motion dilation on the 5-tap cross kills trails on hands and hair.
            let s=textureLoad(stride,q,0).xy;
            if s.x<4. {
                let l2=dot(s,s);
                if l2>fast_len2 {fast_len2=l2; fast_trip=s; fast_z=z;}
            }
        }
        open=vec2f(min(open.x,raw.a),max(open.y,raw.a));
    }
    let now=sum/total;
    // Follow the nearest surface in the neighbourhood, so an outline moves
    // with the body in front and not with the wall behind it.
    var trip=textureLoad(stride,front,0).xy;
    var dynamic=trip.x<4.;
    if !dynamic {
        let ndc=(vec2f(front)+.5)/size*vec2f(2.,-2.)+vec2f(-1.,1.);
        let h=f.inv*vec4f(ndc,nearest,1.);
        let was=f.before*vec4f(h.xyz/h.w,1.);
        trip=(ndc-f.jitter.xy-was.xy/max(.001,was.w))*vec2f(.5,-.5);
    }
    if fast_len2>dot(trip,trip) && fast_z<=nearest+.0015 {
        trip=fast_trip;
        dynamic=true;
    }
    let back=v.uv-trip;
    if f.jitter.z>=1. || any(back<vec2f(0.)) || any(back>vec2f(1.)) {
        return vec4f(stretch(now.xyz),now.w);
    }
    mean_box/=9.;
    mean_cross/=5.;
    let var_box=max(vec3f(0.),sq_box/9.-mean_box*mean_box);
    let var_cross=max(vec3f(0.),sq_cross/5.-mean_cross*mean_cross);
    // Blend 3x3 box and 5-tap cross moments for a rounded YCoCg clip volume.
    let mean=.5*(mean_box+mean_cross);
    let spread=sqrt(.5*(var_box+var_cross));
    let speed=length(trip*size);
    // Near the border Catmull-Rom taps clamp and ring; fall back to bilinear.
    let border=vec2f(1.5)/size;
    let old=select(
        recall(back,size),
        textureSampleLevel(settled,bilinear,back,0.),
        any(back<border) || any(back>vec2f(1.)-border));
    let past=squash(old.rgb);
    let lens=vec2f(f.inv[2].w,f.inv[3].w);
    let inv_near=lens.x*nearest+lens.y;
    let inv_far=lens.x*farthest+lens.y;
    let depth_edge=smoothstep(.04,.18,abs(1.-inv_far/max(1e-5,inv_near)));
    // Tighter variance box on dynamic actors and disocclusion edges; steadier on
    // continuous static surfaces so thin lines and lights do not strobe in a pan.
    let disocc=saturate(select(0.,.85,dynamic)+depth_edge*saturate(speed*.45));
    let gamma=mix(1.55,select(1.05,.82,dynamic),saturate(speed*.30+disocc*.5));
    let reach=spread*gamma+.0006;
    // Pull a stale colour back along the line to the neighbourhood's centre.
    let off=past-mean;
    let k=abs(off)/reach;
    let clip_dist=max(k.x,max(k.y,k.z));
    let kept=mean+off/max(1.,clip_dist);
    // Only boost fresh weight on genuine disocclusions, dynamic actors, or
    // extreme mismatches (translucent veils/water), never on panning thin lights.
    let reject=max(smoothstep(1.35,3.0,clip_dist)*disocc,smoothstep(3.8,8.0,clip_dist));
    // Anti-flicker luminance weighting damps crawling thin lines and pulsing highlights
    // both when still and during slow pans.
    let luma_diff=abs(kept.x-now.x)/max(.05,max(kept.x,now.x));
    let calm=1.-.62*luma_diff*(1.-reject)*(1.-saturate(speed*.08));
    let spike=smoothstep(.50,.78,max(now.x,kept.x))*smoothstep(.05,.24,abs(now.x-kept.x))*(1.-reject);
    let base_blend=mix(.022,.11,saturate(speed*.14))*calm*(1.-.55*spike);
    let blend=max(f.jitter.z,mix(base_blend,select(.36,.52,dynamic),reject));
    return vec4f(stretch(mix(kept,now.xyz,blend)),
        mix(clamp(old.a,open.x,open.y),now.w,blend));
}
