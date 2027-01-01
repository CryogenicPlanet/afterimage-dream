// Short shoulder preserves detail on ivory fabric and candle-lit faces.
// All optical effects are in linear scene colour and stay behind the GPUI.
@group(0) @binding(0) var hdr:texture_2d<f32>;
@group(0) @binding(1) var bilinear:sampler;
// `finish.x` is the night grade, 0 or 1. Without the finish `optics` is 0 as well,
// and the picture is only exposed and printed. The rest of `finish` belongs to
// anamorphic.wgsl: how much of that glass there is, and its flares.
struct Print { exposure: vec4f, optics: vec4f, stock: vec4f, finish: vec4f }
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
    if camera.air.x>0. {
        // Raise the bloom threshold by day so clouds and sunlit stone stay crisp.
        let lo=GLOW.x+2.8*camera.air.x;
        let hi=GLOW.y+5.5*camera.air.x;
        return c*smoothstep(lo,hi,b)*.93/(1.+.05*b);
    }
    return c*smoothstep(GLOW.x,GLOW.y,b)*.93/(1.+.05*b);
}
fn luma(c:vec3f)->f32{return dot(c,vec3f(.2126,.7152,.0722));}
fn is_ultra()->bool {return settings.stock.z>.5;}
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
    return vec4f(mean,mass/16.);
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
            let held=textureLoad(hdr,p,0);
            let c=held.rgb;
            let y=luma(c);
            let hi=select(1.5,mix(1.5,12.,camera.air.x),camera.air.x>0.);
            total+=vec2f(log2(clamp(y,.004,hi)),1.)*weight;
            // Something grey lies on the line between those lights. What lies off
            // it, such as a red carpet, says nothing about them.
            let hue=log2(max(c,vec3f(.0002)));
            let off=hue.b-hue.g+1.3*(hue.r-hue.g);
            let warmth=.5*(hue.r-hue.g)-.38*(hue.b-hue.g);
            tint+=vec2f(warmth,1.)*weight*exp2(-5.*off*off)*smoothstep(.004,.06,y);
            let middle=exp2(-420.*dot(o,o));
            let closeness=lens.x*textureLoad(surfaces,p,0)+lens.y;
            near+=vec2f(closeness,1.)*select(middle,alfa_subject(o,closeness,held.a),alfa()>0.);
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
fn spectral(t:f32)->vec3f {
    let a=6.283185*t;
    let ca=cos(a);
    let sa=sin(a)*0.4330127;
    let hm=.5-.25*ca;
    let c=vec3f(.5+.5*ca,hm+sa,hm-sa);
    return c*c*c;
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

// The fan is laid out in the ballroom. Other worlds see it from the other side or
// further along, and any new one has it without work of its own.
fn into_fan(p:vec3f)->vec3f {
    if camera.scene.x==0. {return p;}
    if camera.scene.x==1. {return vec3f(-p.x,p.y-.6,p.z+2.6);}
    return vec3f(p.x*1.42,p.y,p.z+1.4);
}
// The print bleaches bright colours, so the fan starts out purer than its glass.
fn vivid(c:vec3f)->vec3f {return max(vec3f(0.),mix(vec3f(luma(c)),c,1.45))*.8;}
fn crystal_gain()->f32 {
    // A print of few inks asks for little glass, and still gets its light show.
    let glass=select(settings.optics.x,sqrt(max(0.,settings.optics.x)),settings.stock.x>0.);
    let eye=into_fan(camera.eye_time.xyz);
    let room=max(max(abs(eye.x),abs(eye.z-.5)),abs(eye.y-5.9));
    return min(1.85,glass)*camera.weather.x*(1.-smoothstep(10.,16.,room));
}

// The east clerestory casts a diverging fan across the reception. Six slanted
// sections of the shaft stand in for its volume, in room metres.
struct Fan {
    eye:vec3f,
    wall:f32,
    ray:vec3f,
    near:f32,
    far:f32,
    high:bool,
}
fn fan(surface_p:vec3f)->Fan {
    let eye=into_fan(camera.eye_time.xyz);
    let high=camera.fabric.w>0.;
    let to=into_fan(surface_p)-eye;
    let wall=max(length(to),1e-4);
    let ray=to/wall;
    // Everything the shaft lights is inside this box.
    let bmin=vec3f(.1,1.4,select(-4.12,-4.71,high));
    let bmax=vec3f(9.92,select(7.48,12.84,high),select(2.11,2.70,high));
    let inv_dir=1./select(ray,vec3f(1e-9),abs(ray)<vec3f(1e-9));
    let t0=(bmin-eye)*inv_dir;
    let t1=(bmax-eye)*inv_dir;
    let tmin=min(t0,t1);
    let tmax=max(t0,t1);
    let near=max(.42,max(tmin.x,max(tmin.y,tmin.z)));
    return Fan(eye,wall,ray,near,min(wall,min(tmax.x,min(tmax.y,tmax.z))),high);
}
struct Slice {
    p:vec3f,
    weight:f32, // 0 where the shaft does not cross this section
    y:f32,      // up from the axis of the shaft
    h:f32,      // the same as a share of its width there
    d:f32,
    facing:f32,
}
fn slice(b:Fan,s:f32)->Slice {
    var out:Slice;
    let den=b.ray.z-.33*b.ray.x+s*(.085*b.ray.x-.11*b.ray.y);
    out.facing=abs(den);
    if out.facing<.065 {return out;}
    out.d=(-2.24-(b.eye.z-.33*b.eye.x)+s*(1.08-(.085*b.eye.x-.11*b.eye.y)))/den;
    if out.d<b.near || out.d>=b.far {return out;}
    out.p=b.eye+b.ray*out.d;
    let x=out.p.x;
    out.y=(out.p.y-select(2.03,3.64,b.high)-x*select(.292,.448,b.high))/select(.58,1.08,b.high);
    out.h=out.y/(.43+.144*x);
    if out.p.y<=1.4 || x<=.1 || x>=9.92 || abs(out.y)>=4.4 || abs(out.h)>3. {return out;}
    out.weight=smoothstep(.1,3.82,x)*(1.-smoothstep(8.4,9.92,x))
        *smoothstep(.42,3.8,out.d)*smoothstep(.065,.34,out.facing)*smoothstep(0.,.43,b.wall-out.d)
        *(1.-smoothstep(3.4,4.4,abs(out.y)))*smoothstep(1.4,2.4,out.p.y)*(1.-.59*s*s);
    return out;
}
fn crystal_air(surface_p:vec3f,gain:f32)->vec3f {
    let b=fan(surface_p);
    if b.near>=b.far {return vec3f(0.);}
    let time=camera.eye_time.w;
    var light=vec3f(0.);
    for(var i=0;i<6;i++) {
        let s=(f32(i)-2.5)*.4;
        let q=slice(b,s);
        if q.weight<=0. {continue;}
        let x=q.p.x;
        let along=x+.036*q.y+.26*s+.043*sin(2.8*q.y+s+.21*time);
        // Foreshortening broadens the two caustics at a grazing angle.
        let acuity=.32+.68*smoothstep(.59,.97,q.facing);
        let focus_v=vec2f(along-7.64,along-5.19-.22*q.y);
        let streak=acuity*exp2(-vec2f(11.5,8.6)*acuity*acuity*focus_v*focus_v);
        let split=streak.x;
        let gleam=streak.y;
        let facet=.56+.44*sin(2.25*x+1.51*q.y+1.2*s);
        let hue=spectral(.688-.36*q.h+.077*facet+.112*s);
        let core=exp2(-1.83*q.h*q.h);
        let edge=exp2(-2.17*(q.h+.06)*(q.h+.06));
        let shafts=(.18+1.16*facet)*core*hue+edge*.083;
        let haze=(.198+1.11*split+.27*gleam)*edge*vec3f(.64,.97,.85);
        let caustic=spectral(.616-.39*q.h+.038*s+.016*sin(time*.33)-.28*gleam);
        let plume=exp2(-1.19*(q.h+.27)*(q.h+.27));
        let glass=(split+.58*gleam)*plume*(.018+caustic*vec3f(1.64,1.14,.76));
        light+=q.weight*(.101*shafts+.222*haze+.694*glass);
    }
    return light*(gain*select(.51,.99,b.high));
}
// How much brighter the suspended grains make that light, pixel by pixel.
fn crystal_dust(surface_p:vec3f)->vec3f {
    let b=fan(surface_p);
    if b.near>=b.far {return vec3f(0.);}
    let time=camera.eye_time.w;
    let grain_scale=61./(camera.screen.y*camera.screen.z);
    var dust=vec3f(0.);
    var total=.12;
    for(var i=0;i<3;i++) {
        let s=f32(i)*.8-1.;
        let q=slice(b,s);
        if q.weight<=.01 {continue;}
        total+=q.weight;
        let wind=vec2f(sin(.36*time+q.p.y*1.2+s),cos(.6*time+q.p.x*.52+s))*.049;
        let tile=(vec2f(q.p.x+.27*q.p.y,q.y)+wind)*vec2f(31.+6.*s,37.+12.*s);
        dust+=q.weight*(prism_grains(tile,u32(i),q.d,q.facing,grain_scale,time*.92)-.39);
    }
    return dust/total;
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
    let band=crystal_gain();
    if band>0. {cone+=vivid(crystal_air(p,band));}
    if camera.weather.x<=0. {return AirOut(vec4f(cone,shade),inv_w);}
    let depth=min(dist,21.);
    let steps=select(12u,20u,ultra);
    let step_len=depth/f32(steps);
    let size=vec3f(textureDimensions(field));
    let ruler=1./(size*FIELD_CELL);
    let start=(camera.eye_time.xyz-FIELD_CORNER)*ruler;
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
    var air_gain=camera.weather.x;
    if camera.air.x>0. && ((camera.scene.x==0. && camera.eye_time.z<8.9 && abs(camera.eye_time.x)<10.8) || camera.scene.x==1.) {
        air_gain*=1.-.85*smoothstep(.35,.95,camera.air.x);
    }
    return AirOut(vec4f(cone+fog*haze*step_len*air_gain,shade),inv_w);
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
fn circle_of_confusion(uv:vec2f,centre:vec3f,near:f32,reach:f32,count:u32)->vec4f {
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
    if radius*size.y<.6 {return vec4f(centre,0.);}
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
    let soft=smoothstep(.6,2.8,radius*size.y);
    return vec4f(mix(centre,total.rgb/total.a,soft),soft);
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
    let tint=select(vec3f(.0,.00074,.0023),vec3f(.0,.00074,.0023)*(1.-.85*camera.air.x),camera.air.x>0.);
    return mix(vec3f(lx),x,sat)+tint*toe;
}
// A night print. What the lamps don't reach sinks into velvet and turns towards
// indigo, stone and plaster go with it, lamplight goes to amber, wine red stays
// wine red and green goes to emerald. Faces and flames keep their brightness.
fn nocturne(x:vec3f,amount:f32,face:f32)->vec3f {
    let y=luma(x);
    let peak=max(max(x.r,max(x.g,x.b)),1e-4);
    // Skin has two parts of red to one of blue. Velvet and carpet have far more.
    let wine=smoothstep(.50,.86,(x.r-max(x.g,x.b))/peak);
    let warm=smoothstep(.22,.50,(x.r-x.b)/peak)*(1.-.8*wine);
    // Skin holds its light, faces most of all, the way a colourist opens them up.
    let sunk=x*pow(clamp(y,.055,.34)/.34,mix(mix(.28,.12,warm),.04,face)*amount);
    let shade=1.-smoothstep(.01,.30,y);
    let lit=smoothstep(.12,.55,y);
    let cool=mix(vec3f(.90,.86,1.62),vec3f(.98,.90,1.30),warm);
    let dye=mix(mix(vec3f(1.),cool,shade),vec3f(1.05,.995,.89),lit);
    let tinted=sunk*mix(vec3f(1.),dye/luma(dye),amount);
    let grey=luma(tinted);
    let leaf=smoothstep(.10,.55,(x.g-max(x.r,x.b))/peak);
    let rich=mix(vec3f(grey),tinted,1.+amount*(.30-.14*max(lit,warm*(1.-shade*shade))));
    return max(vec3f(0.),rich
        *mix(vec3f(1.),vec3f(1.10,.74,1.16),wine*amount)
        *mix(vec3f(1.),vec3f(.60,.80,1.08),leaf*amount));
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
// Linear print space. A traveller keeps the same silhouette and animation in every
// process. Tones come from the picture, so nothing swims when the camera moves, and
// lines and panes are drawn on the world, not on the screen.
fn pigment(v:f32,n:f32)->f32 {
    let p=v*n;
    return (floor(p)+smoothstep(.19,.81,fract(p)))/n;
}
// Flat strokes with firm edges: of the four squares that meet in a pixel, the calmest
// one paints it.
fn brushed(uv:vec2f,reach:vec2f)->vec3f {
    var sum=vec3f(0.); var total=0.;
    for(var k=0;k<4;k++) {
        let side=vec2f(f32(k&1)*2.-1.,f32(k>>1)*2.-1.)*reach;
        let a=tap(uv+side*vec2f(.25,.25)); let b=tap(uv+side*vec2f(.95,.30));
        let c=tap(uv+side*vec2f(.30,.95)); let e=tap(uv+side*vec2f(.85,.85));
        let tone=sqrt(vec4f(luma(a),luma(b),luma(c),luma(e)));
        let mean=dot(tone,vec4f(.25));
        let spread=dot((tone-mean)*(tone-mean),vec4f(.25));
        let w=1./(1e-5+spread*spread);
        sum+=w*.25*(a+b+c+e); total+=w;
    }
    return sum/total;
}
// Water dries unevenly on paper.
fn mottle(p:vec2f)->f32 {
    let cell=floor(p); let f=fract(p); let q=f*f*(3.-2.*f);
    return mix(mix(noise(cell),noise(cell+vec2f(1.,0.)),q.x),
        mix(noise(cell+vec2f(0.,1.)),noise(cell+1.),q.x),q.y);
}
// Lines cut into a plate, always about five pixels apart. They widen with the light.
fn engraved(p:vec3f,far:f32,tone:f32)->f32 {
    // On the sky they run level, like the sky of a banknote.
    let ray=normalize(p-camera.eye_time.xyz);
    let at=select(dot(p,vec3f(.27,.93,.25)),ray.y*40.,far>300.);
    let lod=log2(max(1e-6,fwidth(at))*5.);
    let fine=exp2(-floor(lod));
    let one=abs(fract(at*fine)-.5)*2.;
    let two=abs(fract(at*fine*.5)-.5)*2.;
    let cut=mix(one,two,smoothstep(.35,.9,fract(lod)));
    return smoothstep(-.16,.16,tone-cut);
}
// Panes of coloured glass set in lead, far behind the room. Returns the shade of the
// pane and how much of the pixel is lead.
fn leaded(ray:vec3f)->vec2f {
    let at=vec2f(atan2(ray.x,-ray.z),ray.y*1.15)*7.5;
    let cell=floor(at); let f=fract(at);
    var near=9.; var next=9.; var shade=0.;
    for(var j=-1;j<=1;j++) { for(var i=-1;i<=1;i++) {
        let o=vec2f(f32(i),f32(j));
        let id=cell+o+64.;
        let q=o+.12+.76*vec2f(noise(id),noise(id+37.))-f;
        let d=dot(q,q);
        if d<near {next=near; near=d; shade=noise(id+11.);} else if d<next {next=d;}
    } }
    let gap=sqrt(next)-sqrt(near);
    let px=7.5/(camera.screen.y*camera.screen.z);
    return vec2f(shade,1.-smoothstep(.030,.030+3.*px,gap));
}
// Light of any colour, in the inks this print has.
fn inked(style:u32,light:vec3f)->vec3f {
    let l=max(light.r,max(light.g,light.b));
    if l<=1e-5 {return vec3f(0.);}
    let cool=smoothstep(.22,.78,.5+.5*(light.b-light.r)/l);
    switch style {
        case 3u: {return l*mix(vec3f(.86,.97,1.),vec3f(.02,.34,1.05),cool);}
        case 6u: {return l*mix(vec3f(1.45,.02,.05),vec3f(.74,.86,1.),cool);}
        case 7u: {return l*mix(vec3f(1.45,.82,.24),vec3f(.03,.66,.62),cool);}
        case 8u: {return l*mix(vec3f(1.60,.03,.66),vec3f(.03,.95,1.40),cool);}
        case 5u: {return mix(vec3f(l),light,.80);}
        case 9u: {return mix(light,l*mix(vec3f(1.35,.72,.26),vec3f(.30,.62,.84),cool),.6);}
        default: {return light;}
    }
}
// A city lit by street lamps, recorded out to film and printed without bleach. Blacks stay
// open and a little dirty, colour gives way to silver, and white turns to cream.
fn sodium(x:vec3f,face:f32)->vec3f {
    // Underexposed and never printed up, except where the power is out.
    let lit=1.-.6*smoothstep(4.6,6.4,-textureLoad(metered,vec2i(0),0).x);
    let keyed=x*pow(clamp(luma(x),.003,.55)/.55,mix(.20,.08,face)*lit);
    let y=luma(keyed);
    let low=1.-smoothstep(.0,.16,y);
    let high=smoothstep(.18,.85,y);
    let silver=mix(vec3f(y),keyed,mix(.82,.92,high));
    let dye=mix(mix(vec3f(1.055,1.,.80),vec3f(1.05,.995,.93),low),vec3f(1.035,.995,.86),high);
    var toned=silver*dye/luma(dye);
    // This print has no violet. A night sky goes to slate.
    toned+=vec3f(-.05,.5,-.4)*max(0.,min(toned.r,toned.b)-toned.g);
    let dirt=vec3f(.0031,.0027,.0019);
    return toned*(1.-dirt)+dirt;
}
fn dream_print(style:u32,x:vec3f,contrast:f32,local:vec3f,p:vec2f,face:f32,world:vec3f)->vec3f {
    let y=clamp(luma(x),0.,1.);
    let v=sqrt(y);
    // Normalising the edge by irradiance picks out folds in a dark coat without
    // drawing fat outlines around every lamp. Keep the point of the light bright.
    let ink=smoothstep(.24,1.31,contrast/(.076+length(local)))*(1.-smoothstep(.5,.98,v))*(1.-.35*face);
    let white=smoothstep(.63,1.,v);
    let sat=x-y;
    let gaze=world-camera.eye_time.xyz;
    let far=length(gaze);
    switch style {
        case 1u: {
            // Bleached train windows, cool blacks and amber halation. Light has got
            // into the back of the camera, along one side.
            let shade=vec3f(.004,.012,.028)*(1.-v);
            let neg=x*mix(vec3f(.77,1.03,1.22),vec3f(1.39,1.05,.71),smoothstep(.08,.62,v));
            let at=p/camera.screen.xy;
            let edge=at.x-.055*sin(at.y*3.4+camera.eye_time.w*.11)-.02;
            let leak=.42*exp(-max(0.,edge)*36.)*(.55+.45*sin(at.y*2.3-camera.eye_time.w*.17));
            return shade+mix(neg,vec3f(1.04,.89,.77),white*.56)+.17*sat
                +leak*mix(vec3f(.30,.030,.055),vec3f(.40,.17,.03),saturate(1.-edge*14.))*settings.finish.x;
        }
        case 2u: {
            // A small number of luminous bands separated by lead cames.
            let t=mix(v,pigment(v,8.),.88);
            let jewel=mix(vec3f(.34,.39,1.36),vec3f(1.56,.75,.32),smoothstep(.04,.54,v));
            let hue=max(vec3f(.04),x/(y+.012));
            let enamel=vec3f(.006,.002,.016)+pow(hue,vec3f(1.25))*jewel*t*t*1.13;
            var glass=mix(enamel*(1.-.87*ink),x*1.17,.28+.49*white);
            if far>220. {
                let pane=leaded(gaze/far);
                let tint=mix(vec3f(1.30,.62,.60),vec3f(1.16,1.16,.72),pane.x);
                glass=mix(glass*tint*(.66+.62*pane.x),vec3f(.010,.005,.012),pane.y*.94);
            }
            return glass;
        }
        case 3u: {
            // Ferric blue to chalk white on the photographer's contact sheet. The
            // outlines stay white, as where a drawing lay on the paper.
            let paper=vec3f(.9,.97,1.);
            let u=saturate(v*1.16-.055);
            let dye=mix(vec3f(.002,.006,.040),vec3f(.008,.20,.52),smoothstep(.04,.60,u));
            let wash=1.+.10*(mottle(p*.011)-.5);
            let print=mix(dye*wash,paper,smoothstep(.34,.97,u));
            let chalk=mix(print,mix(dye*2.+.02,paper,.30),ink*.42);
            let brass=smoothstep(.04,.52,x.r-x.b)*smoothstep(.06,.66,v);
            return mix(chalk,x,.30*brass);
        }
        case 4u: {
            // A brushed score. Paper fibres live on the sheet, while the masses and
            // black contours move with the singer or instrument.
            let rough=noise(floor(p*.52))-.5;
            let pool=mottle(p*.006+3.)-.5;
            let tone=clamp(v*1.62-.10+.009*rough+.09*pool*(1.-v),0.,1.);
            let t=mix(tone,pigment(tone,5.),.72);
            let sheet=vec3f(1.,.925,.785);
            // Thinned with water, the ink turns out to be indigo.
            let wash=mix(mix(vec3f(.005,.005,.010),vec3f(.115,.150,.225),smoothstep(0.,.52,t)),sheet,smoothstep(.40,1.,t));
            let seal=smoothstep(.18,.68,x.r-max(x.g,x.b));
            let vermilion=vec3f(.91,.087,.033)*max(t,.25);
            return mix(wash,vermilion,seal*.84)*(1.-.90*ink)*(1.+.040*rough);
        }
        case 5u: {
            // Matte, broken pigments in a high-key spring garden.
            let t=mix(v,pigment(v,7.),.8);
            let warm=smoothstep(.04,.30,(x.r-x.b)/(y+.05));
            let tint=mix(mix(vec3f(.54,.83,1.42),vec3f(1.02,.86,.94),warm),vec3f(1.27,1.04,.81),smoothstep(.19,.77,t));
            let ground=vec3f(.005,.009,.02)+tint*t*(.40+.57*t);
            let tooth=1.+.07*(noise(floor(p*.5))-.5)*(1.-white);
            return ((ground+sat*1.42)*(1.-.30*ink)+.09*white)*tooth;
        }
        case 6u: {
            // Hard silver with a red spot plate.
            let k=max(0.,v*1.22-.075);
            let paper=vec3f(.002,.002,.004)+k*k*vec3f(.93,.98,1.04);
            let red=smoothstep(.015,.10,x.r-max(x.g,x.b)*1.55);
            return mix(paper,x*vec3f(1.32,.24,.27),red)*(1.-.55*ink);
        }
        case 7u: {
            // An astrolabe engraved in brass on peacock enamel.
            let teal=vec3f(.002,.010,.019)+vec3f(.010,.185,.215)*v;
            let brass=vec3f(1.52,.796,.24)*v;
            let hot=smoothstep(.12,.54,v+clamp(x.r-x.b,-.24,.33)+.16*ink);
            let cut=engraved(world,far,v*1.35-.04);
            let gilt=mix(teal,brass,hot)*(.46+.62*v);
            let plate=mix(teal*.8,vec3f(1.30,.70,.22)*(.22+.86*v),cut);
            return mix(mix(gilt,plate,.30*(1.-white)*(1.-face)),vec3f(1.,.936,.68),white);
        }
        case 8u: {
            let night=x*vec3f(.68,.9,1.3)+vec3f(.008,.004,.024);
            let neon=mix(vec3f(.02,.94,1.5),vec3f(1.65,.025,.45),smoothstep(-.055,.084,x.r-x.b));
            return mix(night,neon*(y+.15*v),.52-.27*white)+.21*sat;
        }
        case 9u: {return sodium(x,face);}
        default: {return x;}
    }
}
// Prints with one or two inks have no red, green and blue to come apart. Their plates
// slip instead: the picture is printed again on either side, each in one of the inks.
fn slipped(style:u32,x:vec3f,uv:vec2f,o:vec2f,here:f32,d:vec2f)->vec3f {
    if style!=3u && style!=4u && style!=6u && style!=7u {return x;}
    let q=o*vec2f(camera.screen.x/max(1.,camera.screen.y),1.);
    let away=q*inverseSqrt(max(1e-6,dot(q,q)));
    let shift=away*d*clamp(camera.screen.y/1080.,.55,2.4)*(1.2+8.*rim(length(q))+6.*min(1.,camera.flux.x))*select(1.,.6,style==3u);
    let one=luma(tap(uv-shift)); let two=luma(tap(uv+shift));
    let a=(one-here)/(one+here+.012); let b=(two-here)/(two+here+.012);
    if style==4u {
        return x*mix(vec3f(1.),vec3f(1.,.30,.16),saturate(-a)*.85)*mix(vec3f(1.),vec3f(.24,.36,.95),saturate(-b)*.75);
    }
    let warm=select(select(vec3f(1.35,.80,.22),vec3f(1.5,.02,.05),style==6u),vec3f(.70,.92,1.),style==3u);
    let cool=select(select(vec3f(.02,.62,.58),vec3f(.55,.74,1.),style==6u),vec3f(.0,.30,1.10),style==3u);
    return x+saturate(a)*warm*.55*sqrt(one/(one+.35))+saturate(b)*cool*.55*sqrt(two/(two+.35));
}
fn smoke_wisp(w:vec3f,t:f32)->f32 {
    let p=w*.56+vec3f(t*.16,-t*.11,t*.12);
    let warp=vec3f(
        sin(p.y*1.9+p.z*1.3+t*.21)+cos(p.z*2.1-p.x*1.1),
        sin(p.z*1.7-p.x*1.4-t*.17)+cos(p.x*1.8+p.y*1.2),
        sin(p.x*1.6+p.y*1.5+t*.19)+cos(p.y*2.0-p.z*1.1))*.68;
    let q=p+warp;
    let a=.5+.5*sin(q.x*1.55+cos(q.z*1.45+q.y*1.1));
    let b=.5+.5*sin(q.y*2.7-q.x*2.1+sin(q.z*2.3-t*.26));
    let c=.5+.5*cos(q.z*4.4+q.x*3.5+q.y*2.9+t*.34);
    return smoothstep(.22,.84,a*.48+b*.34+c*.18);
}
fn room_smoke_veil(eye:vec3f,hit_p:vec3f,smoke:f32,frag_xy:vec2f)->vec4f {
    let ray=hit_p-eye;
    let raw_dist=length(ray);
    let dist=min(raw_dist,26.);
    if dist<.15 {return vec4f(0.,0.,0.,1.);}
    let dir=ray/max(1e-6,raw_dist);
    let steps=select(10u,16u,is_ultra());
    let step_len=dist/f32(steps);
    let seed=noise(frag_xy);
    let size=vec3f(textureDimensions(field));
    let ruler=1./(size*FIELD_CELL);
    let floor_y=eye.y-1.63;
    let ambient=mix(vec3f(.013,.015,.022),vec3f(.026,.024,.026),camera.weather.x)
        *(1.+1.5*camera.air.x);
    var scat=vec3f(0.);
    var tr=1.;
    for(var j=0u;j<steps;j++) {
        let s_t=(f32(j)+seed)*step_len;
        let pos=eye+dir*s_t;
        let loc=(pos-FIELD_CORNER)*ruler;
        let edge_lo=min(loc.x,min(loc.y,loc.z));
        let edge_hi=min(1.-loc.x,min(1.-loc.y,1.-loc.z));
        let in_box=smoothstep(0.,.06,edge_lo)*smoothstep(0.,.06,edge_hi);
        let density=textureSampleLevel(field,bilinear,clamp(loc,vec3f(0.),vec3f(1.)),0.);
        let e=(density.rgb/max(vec3f(.092),1.-density.rgb))*(1.-density.a*.72)*in_box;
        let wisp=smoke_wisp(pos,camera.eye_time.w);
        let rel_y=pos.y-floor_y;
        let layer=mix(.38,1.35,smoothstep(.15,2.4,rel_y))*(1.-.18*smoothstep(6.2,9.5,rel_y));
        // Only the room holds smoke. Outside, a storm has the haze of the sky.
        let sigma=smoke*(.014+.21*wisp*wisp)*layer*in_box;
        let step_tr=exp(-sigma*step_len);
        let lit=e*(.32*camera.weather.x)+ambient*(.45+1.15*wisp);
        scat+=tr*lit*(1.-step_tr);
        tr*=step_tr;
    }
    return vec4f(scat,tr);
}
fn film_core(v:Vertex,ultra_split:bool)->vec4f{
    let exposure=settings.exposure;
    let ultra=is_ultra();
    let d=1./vec2f(textureDimensions(hdr));
    let o=v.uv-.5;
    let radial=dot(o,o);
    let reading=textureLoad(metered,vec2i(0),0);
    let edge=camera.scene.w;
    var uv=lens_warp(v.uv);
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
    var c=center.rgb;
    if alfa()>0. {c=alfa_resample(uv);}
    var image=c;
    // A head holds back .3 of its alpha, and up to 1 as it nears the viewer.
    let hold=1.-center.a;
    let face=smoothstep(0.,.3,hold);
    let lens=starLens();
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
    let need_flux=camera.flux.x>.0 && exposure.z<=0.;
    let need_coc=exposure.z>0.;
    let room_smoke=saturate((camera.air.y-1.05)/2.95);
    var world_p=vec3f(0.);
    let band=crystal_gain();
    let style=u32(settings.stock.x);
    if band>0. || need_flux || style>0u || room_smoke>0. {
        world_p=point(uv);
    }
    if style==2u || style==4u || style==5u {
        let reach=d*clamp(camera.screen.y/1080.,.55,2.4)*select(3.6,2.6,style==2u);
        image=mix(image,brushed(uv,reach),1.-.55*face);
    }
    var soft=vec4f(image,0.);
    if need_coc {
        // The Ultra camera already moves over a real pupil between exposures.
        soft=circle_of_confusion(uv,image,exposure.z+.35,select(.0135,.0040,settings.stock.w>.5),52u);
    }else if reading.z>0. && alfa()<=0. {
        // An eye at a wide aperture. It shows up close, and not across a room.
        let near=1.15/reading.z+.12;
        soft=circle_of_confusion(uv,image,near,min(.017,.0088/near),26u);
    }
    // Four neighbours looked through different parts of the lens. Together they
    // see four times as much of it.
    let half_way=.5-fract(floor(v.clip.xy)*.5)*2.;
    let across=dpdxFine(soft);
    let pair=soft+half_way.x*across;
    let down=dpdyFine(pair);
    let least=min(soft.a,soft.a+2.*half_way.x*across.a);
    let blurred=min(least,least+2.*half_way.y*dpdyFine(least));
    image=mix(soft.rgb,(pair+half_way.y*down).rgb,.75*blurred);
    // room_air is traced at half resolution; upsample with depth-aware
    // cross-bilateral weights so silhouettes stay free of AO halos and haze bleed.
    var atmosphere=clear_edges(uv);
    if alfa()>0. {atmosphere=alfa_air(uv,atmosphere);}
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
    image*=multi_ao;
    var show=vec3f(0.);
    var air=atmosphere.rgb;
    if band>0. {
        // Coloured light hides the lit wall behind it, or the band turns to milk there.
        let plain=min(air.r,min(air.g,air.b));
        let tinted=max(air.r,max(air.g,air.b))-plain;
        let share=smoothstep(.015,.36,tinted);
        // The band itself is in room_air. The grains in it need every pixel.
        var grains=vec3f(0.);
        if tinted>.01 {grains=(air-.6*plain)*crystal_dust(world_p)*2.2*smoothstep(.01,.12,tinted);}
        if style==0u {
            image=image*exp2(-5.*share)+grains;
        } else {
            // A print lays the band on top, in its own inks.
            image*=1.-.55*share;
            show=max(vec3f(0.),air*share+grains);
            air*=1.-share;
        }
    }
    image+=air;
    if room_smoke>.001 {
        let veil=room_smoke_veil(camera.eye_time.xyz,world_p,room_smoke,v.clip.xy);
        image=image*veil.a+veil.rgb;
    }
    let glow=textureSampleLevel(glow_blur,bilinear,uv,0.).rgb;
    let bloom=textureSampleLevel(halo,bilinear,uv,0.).rgb;
    var x=emulsion(image,uv,glow,bloom,o,radial,edge,c,d,face,lens,saturate(blurred));
    if alfa()>0. {x*=alfa_shade(o);}
    // Without its bleach the silver holds more of the light that comes back from behind it.
    if style==9u {x+=(glow*vec3f(.46,.115,.022)+bloom*vec3f(.34,.11,.03))*(1.-.8*face);}
    if need_flux {
        x=refraction(x,uv,world_p,glow,bloom,face);
    }
    // Meet a dark room most of the way, and leave it darker than a lit one.
    var graded:vec3f;
    if camera.air.x>0. {
        let day=camera.air.x;
        // Stop down smoothly for sunlit rooms and open sky while leaving
        // windowless dark interiors (garage, kitchen) at their natural exposure.
        let bright=day*smoothstep(-2.6,-.4,reading.x);
        let aim=mix(-3.5,-2.75,bright);
        let speed=mix(.50,.72,bright);
        let floor_exp=mix(.55,.16,bright);
        let gain=clamp(.92*exp2(speed*(aim-reading.x)),floor_exp,2.4)*(1.-mix(.46,.28,bright)*radial);
        let wb=mix(balance(reading.y),vec3f(1.),.58*bright);
        x*=wb*gain;
        let lx=luma(x);
        let curve=x*pow(clamp(lx,.005,mix(.7,1.25,bright))/mix(.11,.20,bright),mix(.28,.13,bright));
        graded=response(curve);
    } else {
        x*=balance(reading.y)*(clamp(.92*exp2(.50*(-3.5-reading.x)),.55,2.4)*(1.-.46*radial));
        graded=response(steepen(x));
    }
    if ultra {
        x=print_film_ultra(graded);
    } else {
        x=print_film(graded);
    }
    if settings.finish.x>0. && style==0u {
        // A place that is nearly black already keeps its floor.
        let night=settings.finish.x*(1.-.75*camera.air.x)*(1.-.5*smoothstep(4.6,6.4,-reading.x));
        x=nocturne(x,night,face)*(1.-night*.30*smoothstep(.10,.50,radial));
    }
    if style>0u {
        let w=d*.75*clamp(camera.screen.y/1080.,.7,2.);
        let a=tap(uv+w); let b=tap(uv+w*vec2f(-1.,1.));
        let u=tap(uv-w); let t=tap(uv+w*vec2f(1.,-1.));
        let avg=(a+b+u+t)*.25;
        let contrast=max(max(length(a-u),length(b-t)),length(c-avg));
        x=max(vec3f(0.),dream_print(style,x,contrast,avg,v.clip.xy,face,world_p));
        if settings.finish.x>0. {x=slipped(style,x,uv,o,luma(c),d);}
        let spark=show/(1.+.6*max(show.r,max(show.g,show.b)));
        if style==4u {
            // Coloured ink takes light away from the paper.
            let most=max(spark.r,max(spark.g,spark.b));
            x*=mix(vec3f(1.),.22+.78*spark/max(most,1e-4),.88*saturate(2.*most));
        } else {
            x+=inked(style,spark)*.85;
        }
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
    if alfa()>0. {x=alfa_grain(x,v.clip.xy);}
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
    if alfa()>0. {x=alfa_grain(x,v.clip.xy);}
    if settings.exposure.x>.5 {x=pow(max(x,vec3f(0.)),vec3f(1./2.2));}
    return vec4f(x,1.);
}
