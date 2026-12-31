// Temporal anti-aliasing. The stage camera moves by a fraction of a pixel each
// frame. This pass finds where every surface was in the last frame, and adds
// the new sample to it. Additive sparkles are drawn afterwards, on a still image.
@group(0) @binding(0) var<uniform> f:Frame;
@group(0) @binding(1) var fresh:texture_2d<f32>;
@group(0) @binding(2) var settled:texture_2d<f32>;
@group(0) @binding(3) var depth:texture_depth_2d;
@group(0) @binding(4) var stride:texture_2d<f32>;
@group(0) @binding(5) var bilinear:sampler;
@group(0) @binding(6) var out_hdr:texture_storage_2d<rgba16float,write>;
@group(0) @binding(7) var out_settled:texture_storage_2d<rgba16float,write>;

// 10x10 shared memory tile for an 8x8 workgroup with a 1-pixel halo:
// cuts fresh/depth texture loads 5.76x and stride loads 3.84x.
var<workgroup> tile_c:array<vec4f,100>;
var<workgroup> tile_z:array<f32,100>;
var<workgroup> tile_s:array<vec2f,100>;
var<workgroup> wx:array<f32,3>;
var<workgroup> wy:array<f32,3>;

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
@compute @workgroup_size(8,8) fn settle(
    @builtin(global_invocation_id) gid:vec3u,
    @builtin(local_invocation_id) lid:vec3u,
    @builtin(workgroup_id) wg:vec3u,
) {
    let dims=vec2i(textureDimensions(fresh));
    let size=vec2f(dims);
    let last=dims-vec2i(1);
    let origin=vec2i(wg.xy*8u)-vec2i(1);
    let li=lid.y*8u+lid.x;
    for(var idx=li;idx<100u;idx+=64u) {
        let ty=i32(idx/10u);
        let tx=i32(idx%10u);
        let q=clamp(origin+vec2i(tx,ty),vec2i(0),last);
        let raw=textureLoad(fresh,q,0);
        tile_c[idx]=vec4f(squash(clamp(raw.rgb,vec3f(0.),vec3f(64.))),raw.a);
        tile_z[idx]=textureLoad(depth,q,0);
        tile_s[idx]=textureLoad(stride,q,0).xy;
    }
    if li==0u {
        // Every sample sits this far from its own pixel's centre.
        let shift=f.jitter.xy*size*vec2f(-.5,.5);
        for(var k=0;k<3;k++) {
            let dx=f32(k-1)+shift.x;
            let dy=f32(k-1)+shift.y;
            // Tighter reconstruction keeps cutlery, railings and distant masonry crisp
            // without aliasing thin edges in motion.
            wx[k]=exp(-2.75*dx*dx);
            wy[k]=exp(-2.75*dy*dy);
        }
    }
    workgroupBarrier();

    let px=vec2i(gid.xy);
    if any(px>=dims) {return;}

    let lx=i32(lid.x)+1;
    let ly=i32(lid.y)+1;
    var sum=vec4f(0.);
    var total=0.;
    var mean_box=vec3f(0.);
    var sq_box=vec3f(0.);
    var mean_cross=vec3f(0.);
    var sq_cross=vec3f(0.);
    var open=vec2f(1.,0.);
    var front=px;
    var front_s=vec2f(9.,0.);
    var nearest=2.;
    var farthest=0.;
    var fast_trip=vec2f(0.);
    var fast_len2=-1.;
    var fast_z=2.;
    for(var oy=-1;oy<=1;oy++) {
        let wy_o=wy[oy+1];
        let row=(ly+oy)*10;
        for(var ox=-1;ox<=1;ox++) {
            let tidx=row+(lx+ox);
            let tap=tile_c[tidx];
            let c=tap.rgb;
            let w=wx[ox+1]*wy_o;
            sum+=tap*w;
            total+=w;
            mean_box+=c;
            sq_box+=c*c;
            let z=tile_z[tidx];
            if z<nearest {
                nearest=z;
                front=clamp(px+vec2i(ox,oy),vec2i(0),last);
                front_s=tile_s[tidx];
            }
            if z>farthest {farthest=z;}
            if ox==0 || oy==0 {
                mean_cross+=c;
                sq_cross+=c*c;
                // Longest-motion dilation on the 5-tap cross kills trails on hands and hair.
                let s=tile_s[tidx];
                if s.x<4. {
                    let l2=dot(s,s);
                    if l2>fast_len2 {fast_len2=l2; fast_trip=s; fast_z=z;}
                }
            }
            open=vec2f(min(open.x,tap.a),max(open.y,tap.a));
        }
    }
    let now=sum/total;
    // Follow the nearest surface in the neighbourhood, so an outline moves
    // with the body in front and not with the wall behind it.
    var trip=front_s;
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
    let uv=(vec2f(px)+.5)/size;
    let back=uv-trip;
    if f.jitter.z>=1. || any(back<vec2f(0.)) || any(back>vec2f(1.)) {
        let fresh_out=vec4f(stretch(now.xyz),now.w);
        textureStore(out_hdr,px,fresh_out);
        textureStore(out_settled,px,fresh_out);
        return;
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
    var old:vec4f;
    if any(back<border) || any(back>vec2f(1.)-border) {
        old=textureSampleLevel(settled,bilinear,back,0.);
    } else {
        old=recall(back,size);
    }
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
    let settled_out=vec4f(stretch(mix(kept,now.xyz,blend)),
        mix(clamp(old.a,open.x,open.y),now.w,blend));
    textureStore(out_hdr,px,settled_out);
    textureStore(out_settled,px,settled_out);
}
