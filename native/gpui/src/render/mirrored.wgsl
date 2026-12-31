// What polished things reflect, one ray for each of their pixels. This runs on
// its own because a ray inside the room's own shader slows every other pixel.
@group(0) @binding(0) var<uniform> f:Frame;
@group(0) @binding(1) var depth:texture_depth_2d;
@group(0) @binding(2) var stride:texture_2d<f32>;
@group(0) @binding(3) var bounce:texture_3d<f32>;
@group(0) @binding(4) var direct:texture_3d<f32>;
@group(0) @binding(5) var tiles:sampler;
@group(0) @binding(6) var still:acceleration_structure;
@group(0) @binding(7) var live:acceleration_structure;
@group(0) @binding(8) var<storage,read> facets:array<vec2u>;
@group(0) @binding(9) var<storage,read> bodies:array<vec4u>;
@group(0) @binding(10) var canvas:texture_storage_2d<rgba16float,write>;
// How far the surface is, and how far beyond it lies what it shows.
@group(0) @binding(11) var trail:texture_storage_2d<r32uint,write>;
@group(0) @binding(12) var past:texture_2d<f32>;
@group(0) @binding(13) var past_trail:texture_2d<u32>;
// Read-only view of gather's output; reading one cached texel forces Metal to
// serialize mirrors after rays+gather (avoiding concurrent RT cache thrashing)
// while allowing smooth[0..3] to execute in parallel with mirrors.
@group(0) @binding(14) var sync_lit:texture_2d_array<f32>;

// 8-point orthogonal Latin hypercube averaging to zero over 8 active traces;
// pure ALU switch avoids function-local array spills during ray queries.
fn mirror_strata(i:u32)->vec2f {
    switch i {
        case 0u: {return vec2f(.4375,.4375);}
        case 1u: {return vec2f(.6875,.8125);}
        case 2u: {return vec2f(.1875,.6875);}
        case 3u: {return vec2f(.8125,.1875);}
        case 4u: {return vec2f(.3125,.9375);}
        case 5u: {return vec2f(.9375,.5625);}
        case 6u: {return vec2f(.0625,.3125);}
        default: {return vec2f(.5625,.0625);}
    }
}
fn mirror_sample(px:vec2f)->vec2f {
    // Each pixel traces on alternating frames (checkerboard), so advance the
    // stratum by frame >> 1 so every pixel walks all 8 strata cleanly.
    let turn=u32(f.jitter.w)>>1u;
    let phase=(turn+5u)&7u;
    let cycle=(turn>>3u)&3u;
    let sub=(vec2f(f32(cycle&1u),f32(cycle>>1u))-.5)*.0625;
    let p=px+vec2f(235.,85.);
    let shift=vec2f(gradient_noise(p),gradient_noise(p.yx+vec2f(113.5,71.3)));
    return fract(mirror_strata(phase)+sub+shift);
}
// Spherical-cap GGX visible normal distribution (Dupuy & Benyoub 2023), trimmed
// at the extreme grazing tail so stray rays cannot firefly or dive under the surface.
fn sample_vndf(v_local:vec3f,a:f32,u:vec2f)->vec3f {
    let vh=normalize(vec3f(a*v_local.x,a*v_local.y,v_local.z));
    let phi=6.2831853*u.y;
    let z=(1.-u.x*.86)*(1.+vh.z)-vh.z;
    let sin_t=sqrt(saturate(1.-z*z));
    let h=vec3f(sin_t*cos(phi),sin_t*sin(phi),z)+vh;
    return normalize(vec3f(a*h.x,a*h.y,max(.001,h.z)));
}
fn tone(c:vec3f)->vec3f {return c/(1.+max(c.r,max(c.g,c.b)));}
fn untone(x:vec3f)->vec3f {
    let c=clamp(x,vec3f(0.),vec3f(.995));
    return c/(1.-max(c.r,max(c.g,c.b)));
}

struct Memory { colour:vec3f, reach:f32, speed:f32, known:bool }
// What this point showed a frame ago. Things in a mirror stand still behind the
// glass, so follow them there. The rougher or more curved the polish, the nearer
// its picture. Subtracting current jitter keeps still reflections crisp.
fn recall(p:vec3f,away:vec3f,ndc:vec2f,uv:vec2f,rough:f32,flatness:f32,seen:f32,extent:vec2f)->Memory {
    let none=Memory(vec3f(0.),0.,0.,false);
    let was=f.before*vec4f(p,1.);
    if f.jitter.z>=1. || was.w<.05 {return none;}
    let trip_surf=(ndc-f.jitter.xy-was.xy/was.w)*vec2f(.5,-.5);
    let there=vec2i((uv-trip_surf)*extent);
    if any(there<vec2i(0)) || any(there>=vec2i(extent)) {return none;}
    let old=unpack2x16float(textureLoad(past_trail,there,0).r);
    if abs(old.x-was.w)>.02*was.w+.01 {return none;}
    let reach=select(seen,old.y,seen<0.);
    let ghost=f.before*vec4f(p+away*reach*saturate(1.-2.5*rough)*flatness,1.);
    if ghost.w<.05 {return none;}
    let trip_ref=(ndc-f.jitter.xy-ghost.xy/ghost.w)*vec2f(.5,-.5);
    let back=uv-trip_ref;
    if any(back<vec2f(0.)) || any(back>vec2f(1.)) {return none;}
    let ref_px=min(vec2i(back*extent),vec2i(extent)-1);
    let same=unpack2x16float(textureLoad(past_trail,ref_px,0).r);
    let speed=length(trip_ref*extent);
    // Exact texel read when still avoids recursive bilinear blur across resting frames.
    var one:vec4f;
    if speed<.05 {
        one=textureLoad(past,ref_px,0);
    } else {
        one=textureSampleLevel(past,tiles,back,0.);
    }
    // Unpolished neighbours are black with no depth, so they thin both alike.
    if one.a<.7*same.x || one.a>1.3*same.x || abs(same.x-was.w)>.12*was.w+.02 {return none;}
    return Memory(one.rgb*(same.x/max(1e-4,one.a)),reach,speed,true);
}

@compute @workgroup_size(8,8) fn mirror(@builtin(global_invocation_id) id:vec3u) {
    let extent=textureDimensions(canvas);
    if any(id.xy>=extent) {return;}
    let px=vec2i(id.xy);
    // `roomGloss` leaves the polish behind 9, and people stay below 8.
    let surface=textureLoad(stride,px,0);
    // gather always writes non-negative distance in layer 1 .z (60000 for sky),
    // so ready is always 0.0 while creating a real GPU read hazard on gather.
    let ready=select(0.,1.,textureLoad(sync_lit,vec2i(0),1,0).z<-1e6);
    let rough=surface.x-9.+ready;
    if rough<=0. || rough>=.5 {
        textureStore(canvas,px,vec4f(0.));
        textureStore(trail,px,vec4u(0u));
        return;
    }
    let size=vec2f(extent);
    let uv=(vec2f(id.xy)+.5)/size;
    let ndc=uv*vec2f(2.,-2.)+vec2f(-1.,1.);
    let d0=textureLoad(depth,px,0);
    let h=f.inv*vec4f(ndc,d0,1.);
    let p=h.xyz/h.w;
    let away=normalize(p-f.eye_time.xyz);
    let here=(f.vp*vec4f(p,1.)).w;
    // Every other pixel rests in turn, unless it has nothing to remember.
    if ((id.x+id.y+u32(f.jitter.w))&1u)==1u {
        let kept=recall(p,away,ndc,uv,rough,1.,-1.,size);
        if kept.known {
            textureStore(canvas,px,vec4f(kept.colour,here));
            textureStore(trail,px,vec4u(pack2x16float(vec2f(here,kept.reach))));
            return;
        }
    }
    var n=opened(surface.zw);
    if dot(n,away)>0. {n=-n;}

    // Widen the specular lobe by forward-difference normal variance so curved copper,
    // brass and rounded mouldings do not shimmer as sub-pixel jitter crosses curvature.
    var n_var=0.;
    let last=vec2i(extent)-1;
    let lens=vec2f(f.inv[2].w,f.inv[3].w);
    let inv_z0=lens.x*d0+lens.y;
    for(var k=0;k<2;k++) {
        let q=min(px+select(vec2i(0,1),vec2i(1,0),k==0),last);
        let s=textureLoad(stride,q,0);
        let rn=s.x-9.;
        if rn>0. && rn<.5 {
            let inv_zn=lens.x*textureLoad(depth,q,0)+lens.y;
            if abs(1.-inv_z0/max(1e-5,inv_zn))<.04 {
                var nn=opened(s.zw);
                if dot(nn,away)>0. {nn=-nn;}
                let dn=nn-n;
                n_var+=dot(dn,dn);
            }
        }
    }
    let rough_eff=clamp(sqrt(rough*rough+min(.22,.22*n_var)),.02,.5);

    let tbn=basis(n);
    let v_local=vec3f(dot(tbn[0],-away),dot(tbn[1],-away),max(.01,dot(n,-away)));
    let u=mirror_sample(vec2f(id.xy));
    let a=max(.004,rough_eff*rough_eff);
    let h_world=tbn*sample_vndf(v_local,a,u);
    var dir=reflect(away,h_world);
    if dot(dir,n)<=.01 {dir=normalize(dir+n*(.02-dot(dir,n)));}
    let start=p+n*.006;
    let hit=look(start,dir,.02,60.,0u);
    var seen=dusk(dir);
    if hit.distance>=0. {seen=hit.colour*(known(start+dir*hit.distance,hit.normal)+hit.glow);}
    let peak=max(seen.r,max(seen.g,seen.b));
    if peak>6. {seen*=6./peak;}
    let reach=select(60.,hit.distance,hit.distance>=0.);
    let flatness=1.-smoothstep(.01,.06,n_var);
    let old=recall(p,away,ndc,uv,rough_eff,flatness,reach,size);
    if old.known {
        // Tone-compressed blend suppresses fireflies without darkening reflections
        // and speeds up in motion so reflections neither flicker nor lag.
        let old_t=tone(old.colour);
        let new_t=tone(seen);
        let diff=length(new_t-old_t);
        let base_a=mix(.42,.12,smoothstep(.0,.16,rough_eff));
        let move_a=mix(base_a,min(.5,base_a+.18),saturate(old.speed*.14));
        let reactive=smoothstep(.20,.65,diff)*saturate(old.speed*.45);
        let alpha=max(f.jitter.z,mix(move_a,.55,reactive));
        seen=untone(mix(old_t,new_t,alpha));
    }
    textureStore(canvas,px,vec4f(seen,here));
    textureStore(trail,px,vec4u(pack2x16float(vec2f(here,reach))));
}
