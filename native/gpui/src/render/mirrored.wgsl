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
@group(0) @binding(11) var past_mirror:texture_2d<f32>;

// 8-point orthogonal Latin hypercube averaging to zero over 8 frames; pure ALU
// switch avoids function-local array spills during ray queries.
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
    let frame=u32(f.jitter.w);
    let phase=(frame+5u)&7u;
    let cycle=(frame>>3u)&3u;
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
    let z=(1.-u.x*.82)*(1.+vh.z)-vh.z;
    let sin_t=sqrt(saturate(1.-z*z));
    let h=vec3f(sin_t*cos(phi),sin_t*sin(phi),z)+vh;
    return normalize(vec3f(a*h.x,a*h.y,max(.001,h.z)));
}
fn tone(c:vec3f)->vec3f {return c/(1.+max(c.r,max(c.g,c.b)));}
fn untone(x:vec3f)->vec3f {
    let c=clamp(x,vec3f(0.),vec3f(.995));
    return c/(1.-max(c.r,max(c.g,c.b)));
}

@compute @workgroup_size(8,8) fn mirror(@builtin(global_invocation_id) id:vec3u) {
    let extent=textureDimensions(canvas);
    if any(id.xy>=extent) {return;}
    // `roomGloss` leaves the polish behind 9, and people stay below 8.
    let surface=textureLoad(stride,id.xy,0);
    let rough=surface.x-9.;
    if rough<=0. || rough>=.5 {textureStore(canvas,id.xy,vec4f(0.)); return;}
    let size=vec2f(extent);
    let px=vec2i(id.xy);
    let last=vec2i(extent)-1;
    let uv=(vec2f(id.xy)+.5)/size;
    let ndc=uv*vec2f(2.,-2.)+vec2f(-1.,1.);
    let d0=textureLoad(depth,id.xy,0);
    let h=f.inv*vec4f(ndc,d0,1.);
    let p=h.xyz/h.w;
    let z_view=(f.vp*vec4f(p,1.)).w;
    let away=normalize(p-f.eye_time.xyz);
    var n=opened(surface.zw);
    if dot(n,away)>0. {n=-n;}

    // Widen the specular lobe by forward-difference normal variance so curved copper,
    // brass and rounded mouldings do not shimmer as sub-pixel jitter crosses curvature.
    var n_var=0.;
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
    let hit=look(start,dir,.02,60.);
    var seen=dusk(dir);
    if hit.distance>=0. {seen=hit.colour*(known(start+dir*hit.distance,hit.normal)+hit.glow);}
    let peak=max(seen.r,max(seen.g,seen.b));
    if peak>6. {seen*=6./peak;}

    // Temporal accumulation with virtual-depth reprojection on flat mirrors and
    // surface reprojection on curved/rougher gloss so reflections neither flicker nor lag.
    if f.jitter.z<1. {
        let hit_d=select(10.,min(hit.distance,10.),hit.distance>=0.);
        let flat_mirror=(1.-smoothstep(.04,.24,rough_eff))*(1.-smoothstep(.01,.06,n_var));
        let virt_share=flat_mirror*smoothstep(.15,1.2,hit_d);
        let p_reproj=p+away*(hit_d*virt_share);
        let was_surf=f.before*vec4f(p,1.);
        let was_ref=f.before*vec4f(p_reproj,1.);
        if was_surf.w>.05 && was_ref.w>.05 {
            let trip=(ndc-f.jitter.xy-was_ref.xy/was_ref.w)*vec2f(.5,-.5);
            let back=uv-trip;
            if all(back>=vec2f(0.)) && all(back<=vec2f(1.)) {
                let speed=length(trip*size);
                var old_sum=vec3f(0.);
                var w_sum=0.;
                let z_slack=.025*was_surf.w+.03;
                if speed<.05 {
                    let sample_old=textureLoad(past_mirror,px,0);
                    if sample_old.a>0. && abs(sample_old.a-was_surf.w)<=z_slack {
                        old_sum=tone(sample_old.rgb);
                        w_sum=1.;
                    }
                } else {
                    let q=back*size-.5;
                    let base=vec2i(floor(q));
                    let frac=q-vec2f(base);
                    for(var i=0;i<4;i++) {
                        let o=vec2i(i&1,i>>1u);
                        let s=base+o;
                        if any(s<vec2i(0)) || any(s>last) {continue;}
                        let sample_old=textureLoad(past_mirror,s,0);
                        if sample_old.a<=0. || abs(sample_old.a-was_surf.w)>z_slack {continue;}
                        let w=mix(1.-frac.x,frac.x,f32(o.x))*mix(1.-frac.y,frac.y,f32(o.y))+1e-4;
                        old_sum+=tone(sample_old.rgb)*w;
                        w_sum+=w;
                    }
                }
                if w_sum>.02 {
                    let old_t=old_sum/w_sum;
                    let new_t=tone(seen);
                    let diff=length(new_t-old_t);
                    // Stay responsive in motion or when reflected light shifts rapidly.
                    let base_a=mix(.07,.24,saturate(speed*.14));
                    let reactive=smoothstep(.18,.65,diff)*saturate(speed*.45);
                    let alpha=max(f.jitter.z,mix(base_a,.45,reactive));
                    seen=untone(mix(old_t,new_t,alpha));
                }
            }
        }
    }
    textureStore(canvas,id.xy,vec4f(seen,z_view));
}
