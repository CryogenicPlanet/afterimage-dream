// Short shoulder preserves detail on ivory fabric and candle-lit faces.
// All optical effects are in linear scene colour and stay behind the GPUI.
@group(0) @binding(0) var hdr:texture_2d<f32>;
@group(0) @binding(1) var bilinear:sampler;
struct Print { exposure: vec4f, optics: vec4f, stock: vec4f }
@group(0) @binding(2) var<uniform> settings:Print;
@group(0) @binding(9) var spikes:texture_2d<f32>;
@group(0) @binding(3) var<uniform> camera:Frame;
@group(0) @binding(4) var field:texture_3d<f32>;
@group(0) @binding(5) var surfaces:texture_depth_2d;
@group(0) @binding(6) var local_glow:texture_2d<f32>;
@group(0) @binding(7) var halo:texture_2d<f32>;
@group(0) @binding(8) var room_air:texture_2d<f32>;
@group(0) @binding(10) var glow_blur:texture_2d<f32>;
@group(0) @binding(11) var metered:texture_2d<f32>;
@group(0) @binding(12) var air_depth:texture_2d<f32>;
struct Vertex { @builtin(position) clip:vec4f,@location(0) uv:vec2f }
@vertex fn screen(@builtin(vertex_index) i:u32)->Vertex{
    let p=vec2f(f32((i<<1u)&2u),f32(i&2u));
    return Vertex(vec4f(p*2.-1.,0.,1.),vec2f(p.x,1.-p.y));
}
fn tap(p:vec2f)->vec3f {return textureSampleLevel(hdr,bilinear,p,0.).rgb;}
// Only something that shines glows. White cloth in a bright room does not.
const GLOW=vec2f(1.7,5.);
fn energy(c:vec3f)->vec3f {
    let b=max(c.r,max(c.g,c.b));
    return c*smoothstep(GLOW.x,GLOW.y,b)*.93/(1.+.05*b);
}
fn luma(c:vec3f)->f32{return dot(c,vec3f(.2126,.7152,.0722));}
fn is_ultra()->bool {return settings.stock.z>.5;}
fn luma_energy(c:vec3f)->f32 {return luma(energy(c));}
fn noise(p:vec2f)->f32 {
    return fract(52.982*.9997*fract(dot(p,vec2f(.06711056,.00583715))));
}
@fragment fn soft(v:Vertex)->@location(0) vec4f{
    let d=1./vec2f(textureDimensions(hdr));
    var total=vec3f(0.);
    var peak=0.;
    for(var j=0u;j<4u;j++) {
        let o=vec2f(f32(j&1u),f32(j>>1u))*2.-1.;
        let light=energy(tap(v.uv+d*o));
        total+=light;
        peak=max(peak,max(light.x,max(light.y,light.z)));
    }
    // Preserve subpixel specular sources while reducing the HDR scene.
    let mean=total*.25;
    let hot=max(mean.r,max(mean.g,mean.b));
    let diffusePeak=smoothstep(.8,3.,peak)*min(3.,hot*1.64);
    let lens=starLens();
    if lens<=0. {return vec4f(mean,diffusePeak);}
    // Threshold before reduction. A one-pixel reflection disappears if
    // averaged with its 15 dark neighbours first.
    let base=vec2i(v.clip.xy)*4;
    var mass=0.;
    for(var k=0;k<16;k++) {
        let c=textureLoad(hdr,base+vec2i(k%4,k/4),0);
        mass+=lightMass(c);
    }
    return vec4f(mean,mix(diffusePeak,mass/16.,lens));
}
// Centre-weighted log average, as an eye or a camera would read the room.
// Reduced in parallel across one 16x9 workgroup (4 samples/thread = 32x18 grid)
// and blended over the last reading, so walking from a lamp to the dusk adapts.
// It also reads the colour of the light, from candle to clear sky, and how far
// away the middle of the picture is.
@group(1) @binding(2) var<storage, read_write> meter_state:vec4f;
@group(1) @binding(3) var meter_out:texture_storage_2d<rgba16float, write>;
var<workgroup> meter_total:array<vec2f,144>;
var<workgroup> meter_tint:array<vec2f,144>;
var<workgroup> meter_near:array<vec2f,144>;

@compute @workgroup_size(16, 9, 1)
fn meter(@builtin(local_invocation_id) lid:vec3u, @builtin(local_invocation_index) idx:u32) {
    let size=vec2f(textureDimensions(hdr));
    let last=vec2i(textureDimensions(hdr))-1;
    let nudge=vec2f(scatter(u32(camera.jitter.w)*2u),scatter(u32(camera.jitter.w)*2u+1u));
    let lens=vec2f(camera.inv[2].w,camera.inv[3].w);
    let base=vec2u(lid.x*2u,lid.y*2u);
    var total=vec2f(0.);
    var tint=vec2f(0.);
    var near=vec2f(0.);
    for(var dy=0u;dy<2u;dy++) {
        for(var dx=0u;dx<2u;dx++) {
            let uv=(vec2f(f32(base.x+dx),f32(base.y+dy))+nudge)/vec2f(32.,18.);
            let o=uv-.5;
            let weight=exp2(-5.*dot(o,o));
            let p=clamp(vec2i(uv*size),vec2i(0),last);
            let c=textureLoad(hdr,p,0).rgb;
            let y=luma(c);
            total+=vec2f(log2(clamp(y,.004,1.5)),1.)*weight;
            // Something grey lies on the line between those lights. What lies off
            // it, such as a red carpet, says nothing about them.
            let hue=log2(max(c,vec3f(.0002)));
            let off=hue.b-hue.g+1.3*(hue.r-hue.g);
            let warmth=.5*(hue.r-hue.g)-.38*(hue.b-hue.g);
            tint+=vec2f(warmth,1.)*weight*exp2(-5.*off*off)*smoothstep(.004,.06,y);
            let middle=exp2(-420.*dot(o,o));
            near+=vec2f(lens.x*textureLoad(surfaces,p,0)+lens.y,1.)*middle;
        }
    }
    meter_total[idx]=total;
    meter_tint[idx]=tint;
    meter_near[idx]=near;
    workgroupBarrier();
    if idx<16u {
        meter_total[idx]+=meter_total[idx+128u];
        meter_tint[idx]+=meter_tint[idx+128u];
        meter_near[idx]+=meter_near[idx+128u];
    }
    workgroupBarrier();
    for(var stride=64u;stride>0u;stride>>=1u) {
        if idx<stride {
            meter_total[idx]+=meter_total[idx+stride];
            meter_tint[idx]+=meter_tint[idx+stride];
            meter_near[idx]+=meter_near[idx+stride];
        }
        workgroupBarrier();
    }
    if idx==0u {
        let t0=meter_total[0];
        let w0=meter_tint[0]+vec2f(0.,.6);
        let n0=meter_near[0]+vec2f(0.,.0001);
        let cur=vec3f(t0.x/t0.y,w0.x/w0.y,n0.x/n0.y*camera.mood.w);
        let blend=camera.mood.y;
        let next=select(mix(meter_state.rgb,cur,blend),cur,blend>=1.);
        meter_state=vec4f(next,1.);
        textureStore(meter_out,vec2i(0),vec4f(next,1.));
    }
}
// What a camera set between lamplight and dusk makes of the reading. It goes
// a third of the way, so a warm room still looks warm and white cloth cream.
fn balance(warmth:f32)->vec3f {
    let by=select(.20,.36,warmth>0.)*clamp(warmth,-.8,1.);
    let gain=exp2(by*vec3f(-1.,0.,1.05));
    return gain/luma(gain);
}
@fragment fn wide(v:Vertex)->@location(0) vec4f{
    let d=1./vec2f(textureDimensions(hdr));
    var total=vec3f(0.);
    for(var j=0u;j<16u;j++){
        let delta=(vec2f(f32(j&3u),f32(j>>2u))-1.5)*d*1.71;
        total+=tap(v.uv+delta);
    }
    return vec4f(total/16.,1.);
}
@fragment fn diffuse_glow(v:Vertex)->@location(0) vec4f{
    let d=1./camera.screen.xy;
    return vec4f(diffuse_with_center(hdr,v.uv,d*3.45,tap(v.uv)),1.);
}
@fragment fn diffuse_halo(v:Vertex)->@location(0) vec4f{
    let d=1./camera.screen.xy;
    return vec4f(diffuse(hdr,v.uv,d*14.5),1.);
}
@fragment fn downsample(v:Vertex)->@location(0) vec4f{
    let d=.5/vec2f(textureDimensions(hdr));
    let rgb=.25*(tap(v.uv+vec2f(-d.x,-d.y))+tap(v.uv+vec2f(d.x,-d.y))
        +tap(v.uv+vec2f(-d.x,d.y))+tap(v.uv+vec2f(d.x,d.y)));
    return vec4f(rgb,1.);
}

fn point(uv:vec2f)->vec3f {
    let sz=camera.screen.xy;
    let pixel=clamp(floor(uv*sz),vec2f(0.),sz-1.);
    let z=textureLoad(surfaces,vec2i(pixel),0);
    let h=camera.inv*vec4f((pixel+.5)/sz*vec2f(2.,-2.)+vec2f(-1.,1.),z,1.);
    return h.xyz/h.w;
}
fn grain_tap(frac:vec2f,o:vec2f,seed:u32,neg15k:f32,tw:f32)->vec3f {
    let f=scatter(seed);
    let g=scatter(seed+1u);
    let q=frac-o+.91*vec2f(f,g);
    let shine=exp2(neg15k*dot(q,q))*(.49+3.21*g*g*g)*(1.+.64*cos(tw+f*123.));
    return shine*(.51+1.53*spectral(f));
}
// One moving grain per cell. Sample its neighbours too, so the tails of
// their glints cross cell edges without clipping as the viewer moves.
fn prism_grains(tile:vec2f,layer:u32,depth:f32,incidence:f32,inv_scale:f32,tw:f32)->vec3f {
    // Integrate the increasingly subpixel grains as the camera recedes.
    let footprint=inv_scale*depth/incidence;
    let k=max(.64,1./(1.+1.96*footprint*footprint));
    let focus=settings.exposure.z;
    let blur=select(0.,smoothstep(focus+.35,focus+1.2,depth),focus>0.);
    let diffuse_fraction=max(blur,smoothstep(.63,1.72,footprint));
    if diffuse_fraction>=1. {return vec3f(.39);}
    let fl=floor(tile);
    let cell=vec2u(vec2i(fl));
    let frac=(tile-fl)-.455;
    let base_seed=cell.x*193751u+cell.y*9151u+layer*22147u;
    let neg15k=-15.*k;
    let acc=grain_tap(frac,vec2f(0.,0.),base_seed,neg15k,tw)
        +grain_tap(frac,vec2f(1.,0.),base_seed+193751u,neg15k,tw)
        +grain_tap(frac,vec2f(0.,1.),base_seed+9151u,neg15k,tw)
        +grain_tap(frac,vec2f(1.,1.),base_seed+202902u,neg15k,tw);
    let dust=vec3f(.106)+k*acc;
    return mix(dust,vec3f(.39),diffuse_fraction);
}

fn crystal_gain()->f32 {
    if camera.scene.x!=0. {return 0.;}
    let eye=camera.eye_time.xyz;
    let room=max(max(abs(eye.x),abs(eye.z-.5)),abs(eye.y-5.9));
    return min(1.85,settings.optics.x)*camera.weather.x*(1.-smoothstep(10.,16.,room));
}

// The east clerestory casts a diverging fan across the reception. Sample
// suspended grains on slanted sections of the shaft, in room metres.
// mode 0 = combined (portals), mode 1 = smooth volumetric scatter (room_air),
// mode 2 = crisp sparkling grain residual (full-res film, skipping diffuse slices).
fn crystal_air_parts(surface_p:vec3f,gain:f32,mode:u32)->vec3f {
    let eye=camera.eye_time.xyz;
    let high=camera.fabric.w>0.;
    let ray=surface_p-eye;
    let wall=length(ray);
    if wall<=.42 {return vec3f(0.);}
    let direction=ray/wall;
    // Conservative bounding box enclosing all 6 slanted slices where fade > 0.
    let bmin=vec3f(.1,1.4,select(-4.12,-4.71,high));
    let bmax=vec3f(9.92,select(7.48,12.84,high),select(2.11,2.70,high));
    let safe_dir=select(direction,vec3f(1e-9),abs(direction)<vec3f(1e-9));
    let inv_dir=1./safe_dir;
    let t0=(bmin-eye)*inv_dir;
    let t1=(bmax-eye)*inv_dir;
    let tmin=min(t0,t1);
    let tmax=max(t0,t1);
    let t_enter=max(.42,max(tmin.x,max(tmin.y,tmin.z)));
    let t_exit=min(wall,min(tmax.x,min(tmax.y,tmax.z)));
    if t_enter>=t_exit {return vec3f(0.);}
    let time=camera.eye_time.w;
    let slope=select(.292,.448,high);
    let origin=select(2.03,3.64,high);
    let inv_spread=select(1./.58,1./1.08,high);
    let en0=-2.24-(eye.z-.33*eye.x);
    let en1=1.08-(.085*eye.x-.11*eye.y);
    let dn0=direction.z-.33*direction.x;
    let dn1=.085*direction.x-.11*direction.y;
    let time_caustic=.016*sin(time*.33);
    let inv_grain_scale=61./(camera.screen.y*camera.screen.z);
    let tw=time*.92;
    let focus=settings.exposure.z;
    let scale_gain=gain*select(.51,.99,high);
    var light=vec3f(0.);
    for(var i=0;i<6;i++) {
        let s=(f32(i)-2.5)*.4;
        let den=dn0+s*dn1;
        let abs_den=abs(den);
        if abs_den<.065 {continue;}
        let d=(en0+s*en1)/den;
        if d<t_enter || d>=t_exit {continue;}
        // For the full-res grain residual pass, skip distant/grazing/defocused
        // slices immediately where prism_grains() collapses to uniform 0.39.
        if mode==2u {
            let footprint=inv_grain_scale*d/abs_den;
            let blur=select(0.,smoothstep(focus+.35,focus+1.2,d),focus>0.);
            if max(blur,smoothstep(.63,1.72,footprint))>=1. {continue;}
        }
        let p=eye+direction*d;
        // A linked camera sits behind its own exit plane. Only integrate
        // the part of the shaft between that plane and this room's wall.
        if p.y<=1.4 || dot(camera.clip,vec4f(p,1.))<.002 {continue;}
        let x=p.x;
        let y=(p.y-origin-x*slope)*inv_spread;
        if x<=.1 || x>=9.92 || abs(y)>=4.4 {continue;}
        let h=y/(.43+.144*x);
        if abs(h)>3. {continue;}
        let fade=smoothstep(.1,3.82,x)*(1.-smoothstep(8.4,9.92,x))
                *smoothstep(.42,3.8,d)*smoothstep(.065,.34,abs_den)*smoothstep(0.,.43,wall-d)
                *(1.-smoothstep(3.4,4.4,abs(y)))*smoothstep(1.4,2.4,p.y);
        let slice_w=fade*(1.-.59*s*s);
        let along=x+.036*y+.26*s+.043*sin(2.8*y+s+.21*time);
        // Foreshortening broadens the two caustics at a grazing angle.
        let acuity=.32+.68*smoothstep(.59,.97,abs_den);
        let focus_v=vec2f(along-7.64,along-5.19-.22*y);
        let streak=acuity*exp2(-vec2f(11.5,8.6)*acuity*acuity*focus_v*focus_v);
        let split=streak.x;
        let gleam=streak.y;
        let facet=.56+.44*sin(2.25*x+1.51*y+1.2*s);
        let hue=spectral(.688-.36*h+.077*facet+.112*s);
        let core=exp2(-1.83*h*h);
        let edge=exp2(-2.17*(h+.06)*(h+.06));
        let shafts=(.18+1.16*facet)*core*hue+edge*.083;
        let haze=(.198+1.11*split+.27*gleam)*edge*vec3f(.64,.97,.85);
        var glass=vec3f(0.);
        let sg=split+.58*gleam;
        if sg>1e-6 {
            let caustic=spectral(.616-.39*h+.038*s+time_caustic-.28*gleam);
            let plume=exp2(-1.19*(h+.27)*(h+.27));
            glass=sg*plume*(.018+caustic*vec3f(1.64,1.14,.76));
        }
        let dw=shafts*.26+haze*.21+glass*.42;
        if mode==1u {
            light+=slice_w*(.39*dw+.53*glass+.14*haze);
            continue;
        }
        var dust=vec3f(.39);
        if slice_w*scale_gain*max(dw.r,max(dw.g,dw.b))>2e-6 {
            let wind=vec2f(sin(.36*time+p.y*1.2+s),cos(.6*time+p.x*.52+s))*.049;
            let tile=(vec2f(x+.27*p.y,y)+wind)*vec2f(31.+6.*s,37.+12.*s);
            dust=prism_grains(tile,u32(i),d,abs_den,inv_grain_scale,tw);
        }
        if mode==2u {
            light+=slice_w*(dust-vec3f(.39))*dw;
        } else {
            light+=slice_w*(dust*dw+.53*glass+.14*haze);
        }
    }
    return light*scale_gain;
}

fn crystal_air(uv:vec2f)->vec3f {
    let gain=crystal_gain();
    if gain<=0. {return vec3f(0.);}
    return crystal_air_parts(point(uv),gain,0u);
}

@fragment fn linked_air(v:Vertex)->@location(0) vec4f {
    return vec4f(crystal_air(v.uv),0.);
}

fn contact(uv:vec2f,p:vec3f,dist:f32,seed:f32,ultra:bool)->f32 {
    if dist>select(19.,26.,ultra) {return 1.;}
    // At half-res on High/Med/Low use 2-texel differences; Ultra keeps 1-texel
    // full-res depth differences so cutlery, folds and lashes keep crisp normals.
    let step_xy=1./camera.screen.xy;
    let diff=select(2.,1.,ultra);
    let dx=step_xy*vec2f(diff,0.);
    let dy=step_xy*vec2f(0.,diff);
    let a=point(uv+dx)-p;
    let b=p-point(uv-dx);
    let c=point(uv+dy)-p;
    let d=p-point(uv-dy);
    let n=cross(select(d,c,dot(c,c)<dot(d,d)),select(b,a,dot(a,a)<dot(b,b)));
    let normal=n*inverseSqrt(max(1e-19,dot(n,n)));
    let angle=seed*6.28318;
    let radius=clamp(.16*camera.screen.z*camera.screen.y/(dist+.1),4.,select(53.,64.,ultra));
    var dir=vec2f(cos(angle),sin(angle));
    let spiral=mat2x2f(vec2f(-.7373688,.6754903),vec2f(-.6754903,-.7373688));
    // Dual-radius contact grounding: 6+6 taps normally, 8+8 on Ultra.
    let half_taps=select(6,8,ultra);
    let total_taps=half_taps*2;
    let inv_span=1./f32(half_taps-1);
    var inner_occ=0.;
    var outer_occ=0.;
    for(var j=0;j<total_taps;j++){
        let inner=j<half_taps;
        let t=select(f32(j-half_taps)*inv_span,f32(j)*inv_span,inner);
        let r=select(.46+.54*t,.07+.39*t,inner);
        let o=dir*max(select(1.5,1.0,ultra),radius*r*r)*step_xy;
        let delta=point(uv+o)-p;
        let len=length(delta);
        let elevation=max(0.,(dot(normal,delta)-.0022)/(len+.001)-.10);
        if inner {
            inner_occ+=elevation*(1.-smoothstep(.045,.20,len));
        } else {
            outer_occ+=elevation*(1.-smoothstep(.095,.38,len));
        }
        dir=spiral*dir;
    }
    let norm_scale=6./f32(half_taps);
    let occ_bal=inner_occ*norm_scale*.62+max(outer_occ*norm_scale-.04,0.)*.46;
    var vis=clamp(1.-occ_bal*.29,.34,1.);
    if ultra && dist<14. {
        // Ultra screen-space micro-contact shadows along the overhead key light:
        // grounds forks, wine stems, candle drips, folds and shoes at mm scale
        // with a strict thickness window so silhouettes never cast false halos.
        let key_dir=normalize(vec3f(-.41,1.,.28));
        let ndl=dot(normal,key_dir);
        if ndl>.08 {
            var hit=0.;
            let max_d=.22;
            let stride=max_d/6.;
            let vp_p=camera.vp*vec4f(p,1.);
            let vp_k=camera.vp*vec4f(key_dir,0.);
            let sz=camera.screen.xy;
            let full=vec2i(textureDimensions(surfaces))-1;
            let lens=vec2f(camera.inv[2].w,camera.inv[3].w);
            for(var s=0;s<6;s++) {
                let t=(f32(s)+.35+.65*seed)*stride+.010;
                let sc=vp_p+vp_k*t;
                if sc.w<=.05 {break;}
                let suv=sc.xy/sc.w*vec2f(.5,-.5)+.5;
                if any(suv<=vec2f(0.)) || any(suv>=vec2f(1.)) {break;}
                let spx=clamp(vec2i(suv*sz),vec2i(0),full);
                let sz_val=textureLoad(surfaces,spx,0);
                let scene_w=1./(lens.x*sz_val+lens.y);
                let thickness=sc.w-scene_w;
                if thickness>.0045 && thickness<.052 {
                    hit=max(hit,smoothstep(.0045,.014,thickness)*(1.-smoothstep(.028,.052,thickness)));
                }
            }
            let fade=(1.-smoothstep(9.,14.,dist))*smoothstep(.08,.25,ndl);
            vis*=mix(1.,.74,hit*fade);
        }
    }
    return vis;
}
// Closed-form analytical cone scattering: integrates 1/(0.12 + w^2) via atan
// over two halves of [near, far] weighted by the radial beam profile.
fn shaft_profile(m:vec3f,n:vec3f,z:f32,c:f32,s2:f32,t:f32)->f32 {
    let r=m+t*n;
    let w=z+t*c;
    let d2=dot(r,r)/max(.000001,w*w*s2);
    return (1.-smoothstep(.36,1.,d2))*(.23+.77*exp(-6.*d2));
}
fn shaft(p:vec3f)->vec3f {
    let eye=camera.eye_time.xyz;
    let dir=normalize(p-eye);
    let axis=camera.spots[0].axis.xyz;
    let offset=eye-camera.spots[0].origin.xyz;
    let c=dot(dir,axis);
    if c<.18 {return vec3f(0.);}
    let z=dot(offset,axis);
    let slope=camera.spots[0].axis.w;
    let limit=min(length(p-eye),(abs(camera.spots[0].colour.w)-z)/c);
    let m=offset-z*axis;
    let n=dir-c*axis;
    let s2=slope*slope;
    let a=dot(n,n)-s2*c*c;
    let b=dot(m,n)-s2*z*c;
    let k=dot(m,m)-s2*z*z;
    let disc=b*b-a*k;
    if disc<=0. || limit<=0. {return vec3f(0.);}
    // Measure from the plane of the lens so both roots are well behaved.
    let t0=max(0.,-z/c);
    let b0=b+a*t0;
    let u=max(k+t0*(2.*b+a*t0),0.);
    let h=sqrt(disc);
    let near=t0+u/max(h-b0,1e-7);
    let far=min(limit,select(limit,t0+(h-b0)/max(a,1e-7),a>1e-7));
    if far<=near {return vec3f(0.);}
    let mid=.5*(near+far);
    // Exact closed-form integral of dt / (0.12 + (z + c*t)^2) over each half.
    const INV_CORE=2.8867513; // 1 / sqrt(0.12)
    let a0=atan((z+near*c)*INV_CORE);
    let a1=atan((z+mid*c)*INV_CORE);
    let a2=atan((z+far*c)*INV_CORE);
    let d0=shaft_profile(m,n,z,c,s2,mix(near,mid,.5));
    let d1=shaft_profile(m,n,z,c,s2,mix(mid,far,.5));
    let mass=(max(a1-a0,0.)*d0+max(a2-a1,0.)*d1)*(INV_CORE/c);
    return camera.spots[0].colour.rgb*(mass*.044);
}

struct AirOut {
    @location(0) air:vec4f,
    @location(1) depth:vec4f,
}

@fragment fn air(v:Vertex)->AirOut{
    let ultra=is_ultra();
    let sz=camera.screen.xy;
    let pixel=clamp(floor(v.uv*sz),vec2f(0.),sz-1.);
    let uv=(pixel+.5)/sz;
    let z=textureLoad(surfaces,vec2i(pixel),0);
    let h=camera.inv*vec4f(uv*vec2f(2.,-2.)+vec2f(-1.,1.),z,1.);
    let p=h.xyz/h.w;
    let inv_w=vec4f(h.w,0.,0.,0.);
    let ray=p-camera.eye_time.xyz;
    let dist=length(ray);
    let seed=noise(v.clip.xy);
    let shade=contact(uv,p,dist,seed,ultra);
    var cone=vec3f(0.);
    if camera.spots[0].origin.w>0. {cone=shaft(p);}
    let air_gain=crystal_gain();
    if air_gain>0. {cone+=crystal_air_parts(p,air_gain,1u);}
    if camera.weather.x<=0. {return AirOut(vec4f(cone,shade),inv_w);}
    let depth=min(dist,21.);
    let steps=select(12u,20u,ultra);
    let step_len=depth/f32(steps);
    let size=vec3f(textureDimensions(field));
    let ruler=1./(size*.32);
    let start=(camera.eye_time.xyz+vec3f(25.6,1.,17.92))*ruler;
    let delta=(ray/max(1e-6,dist))*ruler*step_len;
    var loc=start+delta*seed;
    var atten=exp(-.035*step_len*seed);
    let atten_step=exp(-.035*step_len);
    var fog=vec3f(0.);
    for(var j=0u;j<steps;j++){
        let density=textureSampleLevel(field,bilinear,loc,0.);
        let e=density.rgb/max(vec3f(.092),1.-density.rgb);
        let strength=(1.-density.a*.91)*atten;
        fog+=e*strength;
        loc+=delta;
        atten*=atten_step;
    }
    let haze=select(.0032,.0073,camera.scene.x>0.)*mix(1.,.62,min(1.,settings.optics.w));
    return AirOut(vec4f(cone+fog*haze*step_len*camera.weather.x,shade),inv_w);
}
const DIFFUSE_OFFSET=array<vec2f,8>(
    vec2f(0.5916080,0.0000000),vec2f(-0.8567427,0.7848516),vec2f(0.1340112,-1.5271022),
    vec2f(1.1136400,1.4525171),vec2f(-2.0537875,-0.3632587),vec2f(1.9515916,-1.2414871),
    vec2f(-0.6541351,2.4335380),vec2f(-1.2496141,-2.4059228));
fn diffuse_with_center(source:texture_2d<f32>,uv:vec2f,size:vec2f,center:vec3f)->vec3f{
    var ring=vec3f(0.);
    for(var j=0u;j<8u;j++){
        ring+=textureSampleLevel(source,bilinear,uv+DIFFUSE_OFFSET[j]*size,0.).rgb;
    }
    return center*.20+ring*.10;
}
fn diffuse(source:texture_2d<f32>,uv:vec2f,size:vec2f)->vec3f{
    return diffuse_with_center(source,uv,size,textureSampleLevel(source,bilinear,uv,0.).rgb);
}
// Gather the light that a lens spreads over a disk, for what lies beyond the
// thing in focus. `near` is where the blur begins, in metres. A foreground
// sitter can never be borrowed by the background, even along a silhouette.
fn circle_of_confusion(uv:vec2f,centre:vec3f,near:f32,reach:f32,count:u32)->vec3f {
    let size=vec2f(textureDimensions(surfaces));
    let lens=vec2f(camera.inv[2].w,camera.inv[3].w);
    let last_i=vec2i(size)-1;
    // Align depth reads with the TAA-settled HDR image so silhouettes do not
    // breathe back and forth with the sub-pixel camera jitter.
    let j_uv=camera.jitter.xy*vec2f(.5,-.5);
    let at=(uv+j_uv)*size-.5;
    let base=vec2i(floor(at));
    let frac=at-vec2f(base);
    let c00=1.-near*(lens.x*textureLoad(surfaces,clamp(base,vec2i(0),last_i),0)+lens.y);
    let c10=1.-near*(lens.x*textureLoad(surfaces,clamp(base+vec2i(1,0),vec2i(0),last_i),0)+lens.y);
    let c01=1.-near*(lens.x*textureLoad(surfaces,clamp(base+vec2i(0,1),vec2i(0),last_i),0)+lens.y);
    let c11=1.-near*(lens.x*textureLoad(surfaces,clamp(base+vec2i(1,1),vec2i(0),last_i),0)+lens.y);
    let here_bil=mix(mix(c00,c10,frac.x),mix(c01,c11,frac.x),frac.y);
    let here_min=min(min(c00,c10),min(c01,c11));
    // Never blur a pixel whose footprint touches sharp foreground geometry.
    let here=saturate(min(here_bil,max(0.,here_min)*2.5));
    let radius=reach*here;
    if radius*size.y<.6 {return centre;}
    let pupil=vec2f(size.y/size.x,1.)*radius;
    let start=noise(floor(uv*size))*6.283185;
    var sample=vec2f(cos(start),sin(start));
    let spiral=mat2x2f(vec2f(-.737369,.67549),vec2f(-.67549,-.737369));
    var total=vec4f(centre,1.);
    for(var i=0u;i<count;i++){
        let out=sqrt((f32(i)+.5)/f32(count));
        let q=uv+pupil*sample*out;
        let q_at=(q+j_uv)*size-.5;
        let q0=vec2i(floor(q_at));
        let t0=1.-near*(lens.x*textureLoad(surfaces,clamp(q0,vec2i(0),last_i),0)+lens.y);
        let t1=1.-near*(lens.x*textureLoad(surfaces,clamp(q0+vec2i(1,1),vec2i(0),last_i),0)+lens.y);
        // Conservative depth check keeps bilinear tap(q) from bleeding a sharp sitter
        // into the blurred background, with a smooth focal-plane transition.
        let there=min(t0,t1);
        let valid=smoothstep(.55*out,out,there/here)*smoothstep(0.,.06,there);
        total+=vec4f(tap(q),1.)*valid;
        sample=spiral*sample;
    }
    return mix(centre,total.rgb/total.a,smoothstep(.6,2.8,radius*size.y));
}
// The toe of a print. Real shadows in a lit room end in black, not in grey.
fn deepen(x:vec3f)->vec3f {
    let y=luma(x);
    return x*((y+.0009)/(y+.0085));
}
// Paper is steeper than the negative. A lit face keeps its brightness while the
// far side of the room falls away, as in any photograph of a room at night. Black
// cloth keeps its folds.
fn steepen(x:vec3f)->vec3f {
    return x*pow(clamp(luma(x),.005,.7)/.11,.28);
}
// A restrained blue toe and warm shoulder.
fn finish_tone(x:vec3f,sat:f32)->vec3f {
    let lx=luma(x);
    let toe=1.-smoothstep(.008,.34,lx);
    return mix(vec3f(lx),x,sat)+vec3f(.0,.00074,.0023)*toe;
}
fn print_film(c:vec3f)->vec3f {
    let t=max(vec3f(0.),c-.0023);
    return finish_tone(deepen(t*(1.12*t+.137)/(t*(1.055*t+.604)+.125)),1.028);
}
// AgX-inspired hue-preserving highlight roll-off (Rec.709 inset/outset)
// calibrated to Borrowed Sleep's luminance and wine-blue toe.
const AGX_INSET=mat3x3f(
    vec3f(0.84247906,0.04232824,0.04237565),
    vec3f(0.07843360,0.87846864,0.07843360),
    vec3f(0.07922375,0.07916613,0.87914297));
const AGX_OUTSET=mat3x3f(
    vec3f(1.19687901,-0.05289685,-0.05297164),
    vec3f(-0.09802088,1.15190313,-0.09804345),
    vec3f(-0.09902974,-0.09896118,1.15107367));
fn print_film_ultra(c:vec3f)->vec3f {
    let base=max(vec3f(0.),c-.0020);
    let t=max(vec3f(0.),AGX_INSET*base);
    let x_in=t*(1.10*t+.137)/(t*(1.032*t+.608)+.125);
    return clamp(finish_tone(deepen(max(vec3f(0.),AGX_OUTSET*x_in)),1.045),vec3f(0.),vec3f(1.));
}
// 4-tap depth-aware cross-bilateral upsample of half-size room_air (both
// volumetric beam RGB and contact AO alpha), preventing dark AO halos and
// blocky beam edges across foreground silhouettes.
fn clear_edges(uv:vec2f)->vec4f {
    let full=vec2i(textureDimensions(surfaces))-1;
    let lens=vec2f(camera.inv[2].w,camera.inv[3].w);
    let here=lens.x*textureLoad(surfaces,clamp(vec2i(uv*camera.screen.xy),vec2i(0),full),0)+lens.y;
    let there4=textureGather(0,air_depth,bilinear,uv);
    let diff4=abs(vec4f(here)-there4)/max(min(vec4f(here),there4),vec4f(1e-6));
    if all(diff4<vec4f(.025)) {
        return textureSampleLevel(room_air,bilinear,uv,0.);
    }
    let size=vec2f(textureDimensions(room_air));
    let last=vec2i(size)-1;
    let at=uv*size-.5;
    let base=vec2i(floor(at));
    let f=fract(at);
    var total=vec4f(0.);
    var wsum=0.;
    var best_diff=1e9;
    var best_val=vec4f(0.,0.,0.,1.);
    for(var j=0;j<4;j++) {
        let off=vec2i(j&1,j>>1);
        let texel=clamp(base+off,vec2i(0),last);
        let there=textureLoad(air_depth,texel,0).x;
        let diff=abs(here-there)/max(min(here,there),1e-6);
        let val=textureLoad(room_air,texel,0);
        if diff<best_diff {
            best_diff=diff;
            best_val=val;
        }
        let bil=mix(1.-f.x,f.x,f32(off.x))*mix(1.-f.y,f.y,f32(off.y));
        let weight=bil*exp2(-36.*diff);
        total+=val*weight;
        wsum+=weight;
    }
    return select(best_val,total/wsum,wsum>1e-4);
}
// Linear print space. A traveller keeps the same silhouette and animation
// in every process. The two diagonal pairs are already sampled for AA.
// Normalising the edge by irradiance picks out folds in a dark coat without
// drawing fat outlines around every lamp. Keep the point of the light bright.
fn pigment(v:f32,n:f32)->f32 {
    let p=v*n;
    return (floor(p)+smoothstep(.19,.81,fract(p)))/n;
}
fn dream_print(style:u32,x:vec3f,contrast:f32,local:vec3f,p:vec2f,face:f32)->vec3f {
    let y=clamp(luma(x),0.,1.);
    let v=sqrt(y);
    let ink=smoothstep(.24,1.31,contrast/(.076+length(local)))*(1.-smoothstep(.5,.98,v))*(1.-.35*face);
    let white=smoothstep(.63,1.,v);
    let sat=x-y;
    switch style {
        case 1u: {
            // Bleached train windows, cool blacks and amber halation.
            let shade=vec3f(.004,.012,.028)*(1.-v);
            let neg=x*mix(vec3f(.77,1.03,1.22),vec3f(1.39,1.05,.71),smoothstep(.08,.62,v));
            return shade+mix(neg,vec3f(1.04,.89,.77),white*.56)+.17*sat;
        }
        case 2u: {
            // A small number of luminous bands separated by lead cames.
            let t=mix(v,pigment(v,8.),.88);
            let jewel=mix(vec3f(.34,.39,1.36),vec3f(1.56,.75,.32),smoothstep(.04,.54,v));
            let hue=max(vec3f(.04),x/(y+.012));
            let enamel=vec3f(.006,.002,.016)+pow(hue,vec3f(1.25))*jewel*t*t*1.13;
            return mix(enamel*(1.-.87*ink),x*1.17,.28+.49*white);
        }
        case 3u: {
            // Ferric blue to chalk white on the photographer's contact sheet.
            let paper=vec3f(.9,.97,1.);
            let dye=mix(vec3f(.002,.005,.032),vec3f(.011,.22,.5),smoothstep(.04,.61,v));
            let print=mix(dye,paper,smoothstep(.31,1.,v))*(1.-.39*ink);
            let brass=smoothstep(.04,.52,x.r-x.b)*smoothstep(.06,.66,v);
            return mix(print,x,.38*brass);
        }
        case 4u: {
            // A brushed score. Paper fibres live on the sheet, while the
            // masses and black contours move with the singer or instrument.
            let rough=noise(floor(p*.52))-.5;
            let tone=clamp(v*1.37+.009*rough,0.,1.);
            let t=mix(tone,pigment(tone,9.),.48);
            let wash=mix(vec3f(.007,.006,.011),vec3f(1.,.91,.747),t*(.33+.67*t));
            let seal=smoothstep(.18,.68,x.r-max(x.g,x.b));
            let vermilion=vec3f(.91,.087,.033)*t;
            return mix(wash,vermilion,seal*.79)*(1.-.77*ink)*(1.+.034*rough);
        }
        case 5u: {
            // Matte, broken pigments in a high-key spring garden.
            let t=mix(v,pigment(v,7.),.8);
            let tint=mix(vec3f(.54,.83,1.42),vec3f(1.27,1.04,.81),smoothstep(.19,.77,t));
            let ground=vec3f(.005,.009,.02)+tint*t*(.44+.53*t);
            return (ground+sat*1.27)*(1.-.28*ink)+.09*white;
        }
        case 6u: {
            // Hard silver with a red spot plate.
            let k=max(0.,v*1.15-.044);
            let paper=vec3f(.003,.003,.005)+k*k*vec3f(.9,.97,1.035);
            let red=smoothstep(.01,.085,x.r-max(x.g,x.b)*1.55);
            return mix(paper,x*vec3f(1.19,.44,.44),red)*(1.-.35*ink);
        }
        case 7u: {
            // An astrolabe etched in brass on peacock enamel.
            let teal=vec3f(.002,.009,.017)+vec3f(.014,.20,.225)*v;
            let brass=vec3f(1.52,.796,.24)*v;
            let hot=smoothstep(.12,.54,v+clamp(x.r-x.b,-.24,.33)+.16*ink);
            let gilt=mix(teal,brass,hot);
            return mix(gilt*(.46+.62*v),vec3f(1.,.936,.68),white);
        }
        case 8u: {
            let night=x*vec3f(.68,.9,1.3)+vec3f(.008,.004,.024);
            let neon=mix(vec3f(.02,.94,1.5),vec3f(1.65,.025,.45),smoothstep(-.055,.084,x.r-x.b));
            return mix(night,neon*(y+.15*v),.52-.27*white)+.21*sat;
        }
        default: {return x;}
    }
}
fn film_core(v:Vertex,ultra_split:bool)->vec4f{
    let exposure=settings.exposure;
    let ultra=is_ultra();
    let d=1./vec2f(textureDimensions(hdr));
    let o=v.uv-.5;
    let radial=dot(o,o);
    let edge=camera.scene.w;
    var uv=v.uv;
    var crossing=0.;
    if edge>0. {
        // A ripple travels out from the face you approached. It converges
        // on the original focal point when you wake. No full-frame flash.
        let dir=settings.stock.y;
        let r=length(o*vec2f(camera.screen.x/camera.screen.y,1.));
        let path=select(1.-r,r,dir>0.);
        let front=path-(1.15-1.34*edge);
        crossing=exp2(-27.*front*front)*smoothstep(0.,.35,edge);
        let twist=vec2f(-o.y,o.x)*.038*crossing*dir;
        uv-=o*(edge*edge*.125+crossing*.046)+twist;
    }
    let center=textureSampleLevel(hdr,bilinear,uv,0.);
    let c=center.rgb;
    let a=tap(uv+d*vec2f(.57,.57));let b=tap(uv+d*vec2f(-.57,.57));
    let u=tap(uv-d*vec2f(.57,.57));let t=tap(uv+d*vec2f(.57,-.57));
    let avg=(a+b+u+t)*.25;
    let contrast=max(max(length(a-u),length(b-t)),length(c-avg));
    var image=c;
    // A head holds back .3 of its alpha, and up to 1 as it nears the viewer.
    let hold=1.-center.a;
    let face=smoothstep(0.,.3,hold);
    // Restore a narrow core only at local maxima attenuated by the AA taps.
    // A broad white surface has no excess over its neighbours.
    let lens=starLens();
    if lens>0. {
        let core=max(c.r,max(c.g,c.b));
        let surround=max(avg.r,max(avg.g,avg.b));
        let glint=smoothstep(.08,.51,core-surround)*lightMass(center);
        image+=(.65*c/max(core,.01)+.20)*min(3.,glint)*lens*min(1.8,settings.optics.y);
    }
    let radius=min(8.,camera.screen.y*.0034*saturate((hold-.3)/.7));
    if radius>.15 {
        let falloff=diffuse(hdr,uv,d*radius*.86);
        let grain=noise(vec2f(floor(v.clip.y*.77),10.));
        let line=sin(2.7*camera.eye_time.w+floor(v.clip.y/7.)*.91);
        let scan=.27+.73*pow(.5+.5*sin(uv.y*21.+camera.eye_time.w*1.6+line*.11),5.);
        let split=d*vec2f((.6+.39*line+.65*grain+exposure.y*1.76)*radius*scan,0.);
        let front=vec3f(tap(uv+split).r,falloff.g,tap(uv-split).b);
        image=mix(image,mix(falloff,front,.43),smoothstep(.15,.75,radius)*.84);
    }
    let air_gain=crystal_gain();
    let need_flux=camera.flux.x>.0 && exposure.z<=0.;
    let need_coc=exposure.z>0.;
    var world_p=vec3f(0.);
    if air_gain>0. || need_flux {
        world_p=point(uv);
    }
    let reading=textureLoad(metered,vec2i(0),0);
    if need_coc {
        // The Ultra camera already moves over a real pupil between exposures.
        image=circle_of_confusion(uv,image,exposure.z+.35,select(.0135,.0040,settings.stock.w>.5),52u);
    }else if reading.z>0. {
        // An eye at a wide aperture. It shows up close, and not across a room.
        let near=1.15/reading.z+.12;
        image=circle_of_confusion(uv,image,near,min(.017,.0088/near),26u);
    }
    // room_air is traced at half resolution; upsample with depth-aware
    // cross-bilateral weights so silhouettes stay free of AO halos and haze bleed.
    let atmosphere=clear_edges(uv);
    // Jimenez colored multi-bounce contact AO with emissive protection:
    // keep chandeliers and bright highlights un-darkened while letting
    // velvet, wood, marble and skin crevices bounce warm surface pigment.
    let base_peak=max(image.r,max(image.g,image.b));
    let emissive_mask=1.-smoothstep(.55,1.15,base_peak);
    // Rays already darken corners and contacts. Keep only their finest part.
    let ao_vis=mix(1.,atmosphere.a,emissive_mask*(1.-.55*camera.mood.z));
    let ao_albedo=clamp(image,vec3f(0.),vec3f(1.));
    let ao_a=ao_albedo*2.0404-.3324;
    let ao_b=ao_albedo*-4.7951+.6417;
    let ao_c=ao_albedo*2.7552+.6903;
    let multi_ao=min(max(vec3f(ao_vis),((ao_a*ao_vis+ao_b)*ao_vis+ao_c)*ao_vis),vec3f(1.));
    image=image*multi_ao+atmosphere.rgb;
    // Smooth crystal air is already integrated in room_air; add crisp full-res
    // sparkling prism_grains residual only for near in-focus slices.
    if air_gain>0. {image+=crystal_air_parts(world_p,air_gain,2u);}
    let glow_center=textureSampleLevel(local_glow,bilinear,uv,0.).rgb;
    let glow=textureSampleLevel(glow_blur,bilinear,uv,0.).rgb;
    let bloom=textureSampleLevel(halo,bilinear,uv,0.).rgb;
    var x=emulsion(image,uv,glow,glow_center,bloom,o,radial,edge,c,d,face,lens);
    if need_flux {
        x=refraction(x,uv,world_p,glow,bloom);
    }
    // Meet a dark room most of the way, and leave it darker than a lit one.
    x*=balance(reading.y)*(clamp(.92*exp2(.50*(-3.5-reading.x)),.55,1.7)*(1.-.46*radial));
    let graded=response(steepen(x));
    if ultra {
        x=print_film_ultra(graded);
    } else {
        x=print_film(graded);
    }
    if settings.stock.x>0. {
        x=max(vec3f(0.),dream_print(u32(settings.stock.x),x,contrast,avg,v.clip.xy,face));
    }
    if edge>0. {
        // Let bright edges in the new room pull coloured trails through
        // the seam. Deep shadows keep their shape even on a quick return.
        let smear=o*settings.stock.y*(.026*edge*edge+.074*crossing);
        let far=tap(uv-smear);
        let near=tap(uv-smear*.38);
        let ribbon=vec3f(far.r,near.g,c.b);
        let spectrum=ribbon/(.55+ribbon);
        let sheen=min(1.,settings.optics.x)*crossing;
        let silk=vec3f(.014,.008,.032)+vec3f(.063,.045,.031)*spectrum;
        x=mix(x,silk,.81*edge*edge)+sheen*.38*spectrum;
    }
    // Pupil falloff in the live view only. Keep prints and the separate
    // HUD clean even when the player takes a photograph through a lens.
    if camera.hand_color.w>1. && !need_coc {
        let aperture=smoothstep(1.,2.7,camera.hand_color.w);
        let q=(uv-.5)*vec2f(min(1.58,camera.screen.x/camera.screen.y),1.);
        let r=length(q);
        let rim=exp2(-1350.*(r-.606)*(r-.606));
        x=x*(1.-aperture*.86*smoothstep(.48,.76,r))
            +aperture*rim*vec3f(.005,.012,.017);
    }
    if ultra_split {
        return vec4f(max(x,vec3f(0.)),1.);
    }
    if exposure.w>0. {
        let salt=noise(v.clip.xy)-.5;
        x+=salt*.016*exposure.w*(.11+sqrt(max(0.,luma(x))));
    }
    if exposure.x>.5 {x=pow(max(x,vec3f(0.)),vec3f(1./2.2));}
    return vec4f(x,1.);
}

@fragment fn film(v:Vertex)->@location(0) vec4f {
    return film_core(v,false);
}

@fragment fn film_ultra(v:Vertex)->@location(0) vec4f {
    return film_core(v,true);
}

// Depth- and dark-guarded RCAS sharpening for Ultra: brings out fine detail
// without silhouette ringing or shadow noise.
@fragment fn ultra_rcas(v:Vertex)->@location(0) vec4f {
    let dim=vec2i(textureDimensions(hdr));
    let last=dim-1;
    let px=clamp(vec2i(v.clip.xy),vec2i(0),last);
    let c=textureLoad(hdr,px,0).rgb;
    var x=c;
    if settings.stock.x<=0. && camera.scene.w<=0. {
        let lens=vec2f(camera.inv[2].w,camera.inv[3].w);
        let zc=lens.x*textureLoad(surfaces,px,0)+lens.y;
        let px_n=clamp(px+vec2i(0,-1),vec2i(0),last);
        let px_s=clamp(px+vec2i(0,1),vec2i(0),last);
        let px_w=clamp(px+vec2i(-1,0),vec2i(0),last);
        let px_e=clamp(px+vec2i(1,0),vec2i(0),last);
        let n=textureLoad(hdr,px_n,0).rgb;
        let s=textureLoad(hdr,px_s,0).rgb;
        let w=textureLoad(hdr,px_w,0).rgb;
        let e=textureLoad(hdr,px_e,0).rgb;
        let zn=lens.x*textureLoad(surfaces,px_n,0)+lens.y;
        let zs=lens.x*textureLoad(surfaces,px_s,0)+lens.y;
        let zw=lens.x*textureLoad(surfaces,px_w,0)+lens.y;
        let ze=lens.x*textureLoad(surfaces,px_e,0)+lens.y;
        let gn=exp2(-42.*abs(1.-zc/zn));
        let gs=exp2(-42.*abs(1.-zc/zs));
        let gw=exp2(-42.*abs(1.-zc/zw));
        let ge=exp2(-42.*abs(1.-zc/ze));
        let g_all=min(min(gn,gs),min(gw,ge));
        let pc=sqrt(max(c,vec3f(0.)));
        let pn=sqrt(max(n,vec3f(0.)));
        let ps=sqrt(max(s,vec3f(0.)));
        let pw=sqrt(max(w,vec3f(0.)));
        let pe=sqrt(max(e,vec3f(0.)));
        let mn4=min(min(pn,ps),min(pw,pe));
        let mx4=max(max(pn,ps),max(pw,pe));
        let hit_min=min(mn4,pc)/max(4.*mx4,vec3f(1e-4));
        let hit_max=(1.-max(mx4,pc))/max(4.*(1.-mn4),vec3f(1e-4));
        let lim=min(min(hit_min.r,min(hit_min.g,hit_min.b)),min(hit_max.r,min(hit_max.g,hit_max.b)));
        let lobe=-min(.1875,max(0.,lim));
        let lc=luma(pc);
        let dark_guard=smoothstep(.06,.24,lc);
        let bright_guard=1.-smoothstep(.84,.99,max(pc.r,max(pc.g,pc.b)));
        let k=lobe*(.56*g_all*dark_guard*bright_guard);
        let sharp=clamp((pc+k*(pn+ps+pw+pe))/(1.+4.*k),vec3f(0.),vec3f(1.));
        x=sharp*sharp;
    }
    if settings.exposure.w>0. {
        // Silver, new in every frame and finer than the pixels can hold.
        let t=f32(u32(camera.jitter.w)&1023u);
        let salt=scatter(u32(v.clip.x)+u32(v.clip.y)*8192u+u32(t)*7919u)
            -scatter(u32(v.clip.y)+u32(v.clip.x)*8192u+u32(t)*6841u);
        x+=salt*.0045*settings.exposure.w*(.04+sqrt(max(0.,luma(x))));
    }
    if settings.exposure.x>.5 {x=pow(max(x,vec3f(0.)),vec3f(1./2.2));}
    return vec4f(x,1.);
}
