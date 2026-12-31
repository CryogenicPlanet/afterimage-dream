// Draw the water of fluid.wgsl as a lens rather than a skin. Rasterise its
// near and far faces, smooth the near one in metres, then bend the finished
// room through both.
struct Look {
    origin:vec4f,   // where the solver's zero lies, drop spacing
    clock:vec4f,    // seconds the picture trails the solver, seconds, share held, drops
    head:vec4f,     // the middle of hers, how far to smooth water that is no figure
    lift:array<vec4f,5>, // floating bodies: centre, radius or 0
    flames:array<vec4f,32>, // each candle and bulb around: where, how wide
}
@group(0) @binding(0) var<uniform> f:Frame;
@group(0) @binding(1) var<uniform> look:Look;
// Centre and radius, direction and axial over radial, then alone, foam, wine.
struct Shown { at:vec4f, axis:vec4f, shape:vec4f }
@group(0) @binding(2) var<storage,read> shown:array<Shown>;
@group(0) @binding(6) var<storage,read> bones:array<mat4x4f>;
@group(0) @binding(7) var<storage,read> filled:array<f32>;
@group(0) @binding(9) var<storage,read> pool:array<vec4f>;

@group(1) @binding(0) var scene:texture_2d<f32>;
@group(1) @binding(1) var scene_z:texture_2d<f32>;
@group(1) @binding(2) var near_z:texture_2d<f32>;
@group(1) @binding(3) var skin_n:texture_2d<f32>;
@group(1) @binding(4) var far_z:texture_2d<f32>;
@group(1) @binding(5) var body:texture_2d<f32>;
@group(1) @binding(6) var smoothly:sampler;
@group(1) @binding(7) var around:texture_2d<f32>;

const NONE:f32=1000.;
// What a metre of it takes from red, green and blue.
const CLEAR:vec3f=vec3f(1.35,.40,.31);

struct Screen { @builtin(position) clip:vec4f, @location(0) uv:vec2f }
@vertex fn whole(@builtin(vertex_index) i:u32)->Screen {
    let p=vec2f(f32((i<<1u)&2u),f32(i&2u));
    return Screen(vec4f(p*2.-1.,0.,1.),vec2f(p.x,1.-p.y));
}
// The room has settled over many frames by the time water is drawn over it, so
// leave out the sub-pixel offset of this one.
fn project(p:vec3f)->vec4f {
    let c=f.vp*vec4f(p,1.);
    return vec4f(c.xy-f.jitter.xy*c.w,c.zw);
}
// The ray through a pixel, scaled to advance one metre of view depth.
fn ray(uv:vec2f)->vec3f {
    let far=f.inv*vec4f(uv*vec2f(2.,-2.)+vec2f(-1.,1.)+f.jitter.xy,1.,1.);
    let p=far.xyz/far.w;
    let w=(f.vp*vec4f(p,1.)).w;
    return (p-f.eye_time.xyz)/w;
}
fn onto(p:vec3f)->vec3f {
    let c=project(p);
    return vec3f(c.xy/c.w*vec2f(.5,-.5)+.5,c.w);
}

// --- what lies behind ----------------------------------------------------
@group(2) @binding(0) var room_image:texture_2d<f32>;
@group(2) @binding(1) var room_depth:texture_depth_2d;
@group(2) @binding(0) var polished:texture_2d<f32>;
@group(2) @binding(0) var film:texture_2d<f32>;
struct Behind { @location(0) light:vec4f, @location(1) z:f32 }
@fragment fn behind(v:Screen)->Behind {
    let at=vec2i(v.clip.xy);
    let d=textureLoad(room_depth,at,0);
    let ndc=v.uv*vec2f(2.,-2.)+vec2f(-1.,1.);
    let qw=f.inv[0].w*ndc.x+f.inv[1].w*ndc.y+f.inv[2].w*d+f.inv[3].w;
    return Behind(textureLoad(room_image,at,0),1./qw);
}

// --- the floor -----------------------------------------------------------
const POOL:i32=512;
const POOL_CELL:f32=.02;
// What the water left at a spot on the floor: ripple height, thickness of the
// film in metres, stain and the share of lamplight held back, both 0 to 1.
fn wetness(p:vec2f)->vec4f {
    let g=(p-look.origin.xz)/POOL_CELL+f32(POOL/2)-.5;
    let b=vec2i(floor(g)); let r=g-vec2f(b);
    if any(b<vec2i(0)) || any(b>=vec2i(POOL-1)) {return vec4f(0.);}
    var sum=vec4f(0.);
    for(var k=0;k<4;k++) {
        let o=vec2i(k&1,k>>1u);
        let c=pool[b.x+o.x+(b.y+o.y)*POOL];
        sum+=vec4f(c.x,c.z,floor(c.w)*.001,fract(c.w))*mix(1.-r.x,r.x,f32(o.x))*mix(1.-r.y,r.y,f32(o.y));
    }
    return sum;
}
// The bright net that a moving surface draws on the floor beneath it.
fn net(p:vec2f,t:f32)->f32 {
    let q=p*9.+vec2f(sin(p.y*13.+t*1.7),cos(p.x*11.-t*1.4))*.55;
    let a=abs(sin(q.x+1.3*sin(q.y*.8+t*1.1)));
    let b=abs(sin(q.y*1.1+1.2*sin(q.x*.9-t*1.3)));
    let c=abs(sin((q.x+q.y)*.8+1.1*sin(q.x*.7-q.y*.6+t)));
    let line=1.-min(a,min(b,c));
    return pow(line,16.)+.42*pow(line,5.);
}
@vertex fn rug(@builtin(vertex_index) i:u32)->Screen {
    let q=array<vec2f,6>(vec2f(-1.,-1.),vec2f(1.,-1.),vec2f(-1.,1.),vec2f(-1.,1.),vec2f(1.,-1.),vec2f(1.,1.))[i];
    let half=f32(POOL)*POOL_CELL*.5;
    return Screen(project(look.origin.xyz+vec3f(q.x*half,.012,q.y*half)),q);
}
@fragment fn ground(v:Screen)->@location(0) vec4f {
    let uv=v.clip.xy/f.screen.xy;
    let d=textureLoad(room_depth,vec2i(v.clip.xy),0);
    let h=f.inv*vec4f(uv*vec2f(2.,-2.)+vec2f(-1.,1.),d,1.);
    let p=h.xyz/h.w;
    // Only the floor itself. Shoes and hems stand on it.
    if abs(p.y-look.origin.y-.006)>.022 {discard;}
    let here=wetness(p.xz);
    if here.y+here.z+here.w<.004 {discard;}
    let e=.016;
    let dx=wetness(p.xz+vec2f(e,0.))-wetness(p.xz-vec2f(e,0.));
    let dz=wetness(p.xz+vec2f(0.,e))-wetness(p.xz-vec2f(0.,e));
    // Ripples tilt it, and so does the swollen rim of the film.
    let film=smoothstep(.00012,.0011,here.y);
    let slope=(vec2f(dx.x,dz.x)+min(vec2f(.004),abs(vec2f(dx.y,dz.y)))*sign(vec2f(dx.y,dz.y))*1.6)/(2.*e);
    let n=normalize(vec3f(-slope.x,1.,-slope.y));
    let i=normalize(p-f.eye_time.xyz);
    let facing=saturate(-dot(n,i));
    let mirror=film*(.02+.98*pow(1.-facing,5.));
    let to=onto(p+vec3f(n.x,0.,n.z)*1.6).xy-onto(p).xy;
    let above=textureSampleLevel(polished,smoothly,uv+to,0.).rgb;
    let glint=lamplight(above);
    // Her body gathers the light that it takes from her shadow.
    let light=net(p.xz,f.eye_time.w)*smoothstep(.05,.50,here.w)*3.4+.30*smoothstep(.45,.95,here.w);
    let dark=(1.-.58*here.z*(1.-.25*film))*(1.-.50*here.w)*(1.-mirror);
    return vec4f(glint*mirror,dark*(1.+light));
}

// --- drops ---------------------------------------------------------------
@group(0) @binding(10) var<storage,read> drops:array<vec4f>;
@group(0) @binding(11) var<storage,read> speed:array<vec4f>;
struct Affine { x:vec4f, y:vec4f, z:vec4f }
@group(0) @binding(12) var<storage,read> affine:array<Affine>;
@group(0) @binding(13) var<storage,read> density:array<f32>;
struct Aim { at:vec3f, pull:f32, v:vec3f, hold:f32 }
@group(0) @binding(14) var<storage,read> aims:array<Aim>;
@group(0) @binding(15) var<storage,read_write> chosen:array<Shown>;
struct Tally { corners:u32, drops:atomic<u32>, corner:u32, drop:u32 }
@group(0) @binding(16) var<storage,read_write> tally:Tally;

// Most drops are buried under others. Once per picture, pick those that show.
// One drop in this many of her hands drips, and this many seconds apart.
const DRIPS:u32=19u; const PAUSE:f32=2.3;
@compute @workgroup_size(64) fn pick(@builtin(global_invocation_id) id:vec3u) {
    let i=id.x;
    if i>=u32(look.clock.w) {return;}
    let p=drops[i];
    if p.w<=.02 {return;}
    let v=speed[i];
    let a=affine[i];
    let gap=look.origin.w;
    var centre=p.xyz+look.origin.xyz-v.xyz*look.clock.x;
    let full=density[i];
    // `globe` draws the surface of a floating body.
    for(var k=0u;k<5u;k++) {
        let d=centre-look.lift[k].xyz;
        let r2=dot(d,d);
        if look.lift[k].w<=0. || r2>2.4*look.lift[k].w*look.lift[k].w {continue;}
        let o=select(vec3f(0.,1.,0.),d*inverseSqrt(max(r2,1e-10)),r2>1e-10);
        if sqrt(r2)<look.lift[k].w*ring(o,k,look.clock.y)*1.24 && filled[k*GLOBE+nearest(o)]>.72 {return;}
    }
    let held=look.clock.z>0. && aims[i].hold>.99 && aims[i].pull>10.;
    // Her hair and hem hang on more loosely.
    let firm=held && aims[i].pull>12.;
    let astray=distance(p.xyz,aims[i].at)/gap;
    // Deep in her body a drop can be neither seen nor missed.
    if (firm && full>.62 && astray<1.6) || (held && full>.74 && astray<1.25) {return;}
    // Beneath her clad gown, her skinned mesh already draws the surface; keep
    // one in four interior drops to fill narrow lace tears seamlessly.
    let skirt_kept=held && look.clock.y>5.9 && aims[i].at.y<=.95 && astray<2.2 && full>.35;
    if skirt_kept && (i&3u)!=0u {return;}
    // Pressure pushes some of what fills her out through her skin. Once she is
    // whole it would only crust over her face.
    let clad=held && aims[i].at.y>.95 && look.clock.y>6.5;
    // Now and then one runs to the end of her fingers, hangs there and falls.
    if clad && firm && i%DRIPS==0u && aims[i].at.y<1.08 && length(aims[i].at.xz)>.17 {
        let turn=fract(look.clock.y/PAUSE+fract(f32(i/DRIPS)*.618034))*PAUSE;
        let fall=max(0.,turn-1.4);
        centre=aims[i].at+look.origin.xyz-vec3f(0.,.012+4.9*fall*fall,0.);
        if centre.y<look.origin.y+.004 {return;}
        let r=.0052*smoothstep(0.,1.2,turn);
        let slot=atomicAdd(&tally.drops,1u);
        chosen[slot]=Shown(vec4f(centre,r),vec4f(0.,1.,0.,1.15+min(3.,fall*fall*14.)),vec4f(1.,0.,v.w,0.));
        return;
    }
    if clad && astray<7. && (firm || astray>4.) {return;}
    // On her head the skin says it all. Drops pressed through it and strands
    // beside her cheeks would only be lumps on her face.
    if look.clock.z>0. && look.clock.y>6.5 && distance(centre,look.head.xyz)<.25
        && (firm || centre.y<look.head.y+.02) {return;}
    let alone=1.-smoothstep(.16,.42,full);
    let n=vec3f(a.x.w,a.y.w,a.z.w);
    let edge=length(n);
    let size=pow(max(p.w,0.),1./3.);
    let fast=length(v.xyz);
    // A sheet flattens its drops against the surface. A loose drop is drawn
    // out along its path by the shutter.
    let sheet=smoothstep(.10,.32,edge)*(1.-alone);
    // Once it lies still a drop belongs to the film that `ground` draws.
    let sunk=(1.-smoothstep(.6,2.2,p.y/gap))*(1.-smoothstep(.25,1.1,fast))*(1.-look.clock.z);
    // Spray is mostly fine, with a few heavy drops in it.
    let share=fract(f32(i)*.618034);
    var r=gap*size*(1.-.85*sunk)*mix(1.30,.24+.80*share*share*share,alone);
    if skirt_kept {r*=1.32;}
    var axis=vec3f(0.,1.,0.); var stretch=1.;
    if alone>.5 {
        if fast>.05 {axis=v.xyz/fast;}
        stretch=1.+min(5.,fast*.0075/r)*smoothstep(.5,1.,alone);
        r/=sqrt(stretch);
    } else if edge>.001 {
        axis=n/edge;
        stretch=1.-.52*sheet;
        r*=1.+.34*sheet;
    }
    let shear=length(a.x.xyz)+length(a.y.xyz)+length(a.z.xyz);
    let foam=saturate((shear-55.)/160.)*smoothstep(1.2,3.6,fast)*smoothstep(.25,.75,full);
    let at=atomicAdd(&tally.drops,1u);
    chosen[at]=Shown(vec4f(centre,r),vec4f(axis,stretch),vec4f(alone,foam,v.w,f32(held && astray<7. && (firm || astray>1.6))));
}

struct Drop {
    @builtin(position) clip:vec4f,
    @location(0) world:vec3f,
    @location(1) @interpolate(flat) at:vec4f,
    @location(2) @interpolate(flat) axis:vec4f,
    @location(3) @interpolate(flat) shape:vec4f,
}
fn drop_vert(corner:u32,i:u32)->Drop {
    let d=shown[i];
    let centre=d.at.xyz;
    let reach=d.at.w*max(1.,d.axis.w)*1.03;
    let to=normalize(f.eye_time.xyz-centre);
    let side=normalize(cross(to,vec3f(.0123,1.,.0071)));
    let up=cross(side,to);
    let q=array<vec2f,6>(vec2f(-1.,-1.),vec2f(1.,-1.),vec2f(-1.,1.),vec2f(-1.,1.),vec2f(1.,-1.),vec2f(1.,1.))[corner];
    let world=centre+(side*q.x+up*q.y)*reach+to*reach;
    return Drop(project(world),world,d.at,d.axis,d.shape);
}
@vertex fn drop(@builtin(vertex_index) corner:u32,@builtin(instance_index) i:u32)->Drop {
    return drop_vert(corner,i);
}
// Clad drops with no foam or wine lie behind her skin, where `water` uses the
// exact back-to-front span instead of `body`; cull them before rasterisation.
@vertex fn dropBodyVert(@builtin(vertex_index) corner:u32,@builtin(instance_index) i:u32)->Drop {
    let d=shown[i];
    if look.clock.z>0. && d.shape.w>.5 && d.shape.y<.005 && d.shape.z<.005 {
        return Drop(vec4f(0.,0.,2.,1.),vec3f(0.),d.at,d.axis,d.shape);
    }
    return drop_vert(corner,i);
}
struct Hit { near:f32, far:f32, n:vec3f }
// Squash space along the axis until the ellipsoid is a ball.
fn meet(v:Drop)->Hit {
    let eye=f.eye_time.xyz;
    var d=normalize(v.world-eye);
    let o=eye-v.at.xyz;
    let k=1./v.axis.w-1.;
    let oo=o+k*dot(o,v.axis.xyz)*v.axis.xyz;
    let dd=d+k*dot(d,v.axis.xyz)*v.axis.xyz;
    let a=dot(dd,dd); let b=dot(oo,dd); let c=dot(oo,oo)-v.at.w*v.at.w;
    let h=b*b-a*c;
    if h<=0. {discard;}
    let q=sqrt(h);
    let t=(-b-q)/a;
    let e=oo+dd*t;
    return Hit(t,(-b+q)/a,normalize(e+k*dot(e,v.axis.xyz)*v.axis.xyz));
}
fn depth_of(p:vec3f)->vec2f {
    let cz=f.vp[0].z*p.x+f.vp[1].z*p.y+f.vp[2].z*p.z+f.vp[3].z;
    let cw=f.vp[0].w*p.x+f.vp[1].w*p.y+f.vp[2].w*p.z+f.vp[3].w;
    return vec2f(cz/cw,cw);
}
fn view_z_of(p:vec3f)->f32 {
    return f.vp[0].w*p.x+f.vp[1].w*p.y+f.vp[2].w*p.z+f.vp[3].w;
}
struct Face { @location(0) z:f32, @location(1) n:vec4f, @builtin(frag_depth) depth:f32 }
@fragment fn dropFront(v:Drop)->Face {
    let h=meet(v);
    let d=normalize(v.world-f.eye_time.xyz);
    // Behind her skin, where there is one. A running bead stays in front.
    let sunk=look.clock.z*look.origin.w*max(1.5*(1.-v.shape.x),6.*v.shape.w);
    let z=depth_of(f.eye_time.xyz+d*(h.near+sunk));
    // Only a loose drop keeps its own normal. The rest are smoothed together.
    return Face(z.y,vec4f(h.n,smoothstep(.55,.9,v.shape.x)),z.x);
}
// The far side is kept negated, so that one filter serves both.
struct Back { @location(0) z:f32, @builtin(frag_depth) depth:f32 }
@fragment fn dropBack(v:Drop)->Back {
    let h=meet(v);
    let d=normalize(v.world-f.eye_time.xyz);
    let z=depth_of(f.eye_time.xyz+d*h.far);
    return Back(-z.y,z.x);
}
@fragment fn dropBody(v:Drop)->@location(0) vec4f {
    let h=meet(v);
    let d=normalize(v.world-f.eye_time.xyz);
    let z=view_z_of(f.eye_time.xyz+d*h.near);
    let full_xy=clamp(vec2i(v.clip.xy*4.),vec2i(0),vec2i(textureDimensions(scene_z))-1);
    let wall=textureLoad(scene_z,full_xy,0).r;
    if z>wall {discard;}
    // Neighbouring drops overlap by about this much.
    let through=(h.far-h.near)*.30;
    return vec4f(through,through*v.shape.z,through*v.shape.y,0.);
}

// --- her surface ---------------------------------------------------------
struct Skin { @builtin(position) clip:vec4f, @location(0) world:vec3f, @location(1) n:vec3f, @location(2) full:f32, @location(3) rest:vec3f, @location(4) z_view:f32 }
fn wash(q:vec3f,t:f32)->vec4f {
    // Three sheets of capillary ripple sliding down her at different speeds.
    let a=q.y*62.+t*8.1+2.2*sin(q.x*23.+t*1.3)+1.7*sin(q.z*29.-t*.9);
    let b=q.y*31.+t*5.2+2.9*sin(q.z*15.+q.x*11.+t*.7);
    let c=(q.x+q.z*.7)*88.+3.*sin(q.y*21.+t*4.4);
    // Her face stays calm enough to be known.
    // Rivulets run down in narrow threads, and beads run down the threads.
    let u=q.x*47.+q.z*41.+1.3*sin(q.y*9.+t*1.9)+.5*sin(q.y*23.+t*3.1);
    let d=pow(.5+.5*cos(u),6.)*(.6+.4*sin(q.y*19.+t*9.+u*.35));
    return vec4f(sin(a),sin(b),sin(c),d)*(1.-.80*smoothstep(1.36,1.50,q.y));
}
@vertex fn figure(@builtin(vertex_index) id:u32,@location(0) pos:vec3f,@location(1) normal:vec3f,
    @location(3) weight:vec4f,@location(4) ids:vec4u)->Skin {
    let m=bones[ids.x]*weight.x+bones[ids.y]*weight.y+bones[ids.z]*weight.z+bones[ids.w]*weight.w;
    // Fingers are finer than the solver's cells, so it never counts them full.
    let full=max(filled[id],look.clock.z*smoothstep(5.5,6.5,look.clock.y)*smoothstep(.34,.40,abs(pos.x)));
    let n=normalize((m*vec4f(normal,0.)).xyz);
    let w=wash(pos,look.clock.y);
    let loose=(1.-smoothstep(.35,1.05,pos.y));
    let swell=.0030*w.y+.0010*w.x+loose*(.0065*w.y-.011*lace(pos,look.clock.y));
    let p=(m*vec4f(pos,1.)).xyz+n*(.004+swell-.034*(1.-full)*(1.-full));
    let c=project(p);
    return Skin(c,p,n,full,pos,c.w);
}
// Weightless water pulls itself round. The solver says where it is whole.
@vertex fn globe(@builtin(vertex_index) id:u32,@builtin(instance_index) which:u32)->Skin {
    let c=look.lift[which];
    let quad=id/6u;
    let step=array<vec2u,6>(vec2u(0u,0u),vec2u(1u,0u),vec2u(0u,1u),vec2u(0u,1u),vec2u(1u,0u),vec2u(1u,1u))[id%6u];
    let at=(quad%ROUND+step.x)%ROUND+(quad/ROUND+step.y)*ROUND;
    let o=toward(at);
    let side=normalize(cross(o,vec3f(.31,.21,.93)));
    let up=cross(side,o);
    let e=.03;
    let a=normalize(o+side*e); let b=normalize(o+up*e);
    let p=o*ring(o,which,look.clock.y);
    let n=normalize(cross(b*ring(b,which,look.clock.y)-p,a*ring(a,which,look.clock.y)-p));
    let full=filled[which*GLOBE+at];
    let world=c.xyz+p*c.w*(1.10-.26*(1.-smoothstep(.25,.80,full)));
    let clip=project(world);
    var out=Skin(clip,world,n*sign(dot(n,o)),full,o*c.w+vec3f(0.,3.+f32(which),0.),clip.w);
    if c.w<=0. {out.clip=vec4f(0.,0.,2.,1.);}
    return out;
}
// The gown is a falling sheet. It thins, tears and heals as it runs down.
fn lace(q:vec3f,t:f32)->f32 {
    if q.y>=1.02 {return 0.;}
    let a=sin(q.x*17.+1.9*sin(q.y*6.3+t*1.3))*sin(q.z*15.+1.6*sin(q.y*5.1-t*.9)+q.y*3.);
    let b=sin(q.y*11.+t*5.4+3.2*sin(q.x*7.+q.z*8.));
    let c=sin(q.x*41.-q.z*37.+2.2*sin(q.y*13.+t*3.7));
    return (a+.55*b+.35*c)/1.9*(1.-smoothstep(.30,1.02,q.y));
}
fn lace_grad(q:vec3f,t:f32)->vec4f {
    if q.y>=1.02 {return vec4f(0.);}
    let s1=q.x*17.+1.9*sin(q.y*6.3+t*1.3);
    let s2=q.z*15.+1.6*sin(q.y*5.1-t*.9)+q.y*3.;
    let sa1=sin(s1); let ca1=cos(s1); let sa2=sin(s2); let ca2=cos(s2);
    let a=sa1*sa2;
    let ds1=vec3f(17.,1.9*6.3*cos(q.y*6.3+t*1.3),0.);
    let ds2=vec3f(0.,1.6*5.1*cos(q.y*5.1-t*.9)+3.,15.);
    let ga=ca1*sa2*ds1+sa1*ca2*ds2;
    let s3=q.y*11.+t*5.4+3.2*sin(q.x*7.+q.z*8.);
    let b=sin(s3);
    let cb3=3.2*cos(q.x*7.+q.z*8.);
    let gb=cos(s3)*vec3f(cb3*7.,11.,cb3*8.);
    let s4=q.x*41.-q.z*37.+2.2*sin(q.y*13.+t*3.7);
    let c=sin(s4);
    let gc=cos(s4)*vec3f(41.,2.2*13.*cos(q.y*13.+t*3.7),-37.);
    let se=clamp((q.y-.30)/.72,0.,1.);
    let env=1.-se*se*(3.-2.*se);
    let denv=-6.*se*(1.-se)/.72;
    let raw=(a+.55*b+.35*c)/1.9;
    let g=(ga+.55*gb+.35*gc)*(env/1.9)+vec3f(0.,raw*denv,0.);
    return vec4f(g,raw*env);
}
fn wash_grad(q:vec3f,t:f32)->vec3f {
    let a=q.y*62.+t*8.1+2.2*sin(q.x*23.+t*1.3)+1.7*sin(q.z*29.-t*.9);
    let b=q.y*31.+t*5.2+2.9*sin(q.z*15.+q.x*11.+t*.7);
    let c=(q.x+q.z*.7)*88.+3.*sin(q.y*21.+t*4.4);
    let u=q.x*47.+q.z*41.+1.3*sin(q.y*9.+t*1.9)+.5*sin(q.y*23.+t*3.1);
    let ga=vec3f(2.2*23.*cos(q.x*23.+t*1.3),62.,1.7*29.*cos(q.z*29.-t*.9));
    let cb=2.9*cos(q.z*15.+q.x*11.+t*.7);
    let gb=vec3f(11.*cb,31.,15.*cb);
    let gc=vec3f(88.,3.*21.*cos(q.y*21.+t*4.4),88.*.7);
    let gu=vec3f(47.,1.3*9.*cos(q.y*9.+t*1.9)+.5*23.*cos(q.y*23.+t*3.1),41.);
    let p5=.5+.5*cos(u);
    let p5_2=p5*p5; let p5_5=p5_2*p5_2*p5; let p5_6=p5_5*p5;
    let ma=q.y*19.+t*9.+u*.35;
    let mv=.6+.4*sin(ma);
    let d=p5_6*mv;
    let ddu=-3.*p5_5*sin(u)*mv+p5_6*.14*cos(ma);
    let gd=ddu*gu+vec3f(0.,p5_6*7.6*cos(ma),0.);
    let base=.00100*sin(a)+.0022*sin(b)+.00042*sin(c)+.0026*d;
    let gbase=.00100*cos(a)*ga+.0022*cos(b)*gb+.00042*cos(c)*gc+.0026*gd;
    let sc=clamp((q.y-1.36)/.14,0.,1.);
    let calm=1.-.80*sc*sc*(3.-2.*sc);
    let dcalm=-.80*6.*sc*(1.-sc)/.14;
    return gbase*calm+vec3f(0.,base*dcalm,0.);
}
const RIP:f32=.47;
fn torn(v:Skin)->bool {
    let w=wash(v.rest*1.7,look.clock.y*.6);
    return v.full<.42+.10*w.x*w.z || lace(v.rest,look.clock.y)>RIP;
}
fn skin_normal(v:Skin)->vec3f {
    let g=wash_grad(v.rest,look.clock.y);
    var n=normalize(v.n);
    // Surface tension draws the edge of a tear up into a round bead.
    let lg=lace_grad(v.rest,look.clock.y);
    let rip=lg.w;
    let grad=lg.xyz;
    let bead=smoothstep(RIP-.13,RIP,rip);
    let tilt=g*.9-grad*(.011*(1.-smoothstep(.35,1.05,v.rest.y))+.0035)+grad/max(length(grad),1e-6)*bead*1.5;
    n=normalize(n-(tilt-n*dot(tilt,n)));
    let to=normalize(f.eye_time.xyz-v.world);
    if dot(n,to)<0. {n=normalize(n-1.02*dot(n,to)*to);}
    return n;
}
struct SkinFace { @location(0) z:f32, @location(1) n:vec4f }
@fragment fn figureFront(v:Skin)->SkinFace {
    if torn(v) {discard;}
    let n=skin_normal(v);
    return SkinFace(v.z_view,vec4f(n,1.));
}
@fragment fn figureBack(v:Skin)->@location(0) f32 {
    if torn(v) {discard;}
    return -v.z_view;
}

// --- smoothing -----------------------------------------------------------
@group(2) @binding(0) var rough:texture_2d<f32>;
// A narrow-range filter (Truong and Yuksel, 2018). A neighbour far in front is
// another surface. One far behind is held to the edge of the range, so that a
// silhouette never curls away.
struct Range { px:f32, lo:f32, hi:f32 }
fn range(at:vec2i,z:f32)->Range {
    let own=textureLoad(skin_n,at,0).w;
    let gap=look.origin.w;
    // Only the gist of the far side comes through.
    let far=select(1.,1.9,z<0.);
    let px=gap*far*mix(look.head.w,.55,own)*f32(textureDimensions(rough).y)*f.screen.z*.5/abs(z);
    return Range(px,gap*max(3.2,1.1*look.head.w),gap*mix(.55*look.head.w,1.1,own));
}
// Both sides weigh alike, or an edge would tilt the plane. The limits ease in,
// or neighbouring pixels would settle at different depths.
fn pair(at:vec2i,o:vec2i,z:f32,g:Range)->vec2f {
    let last=vec2i(textureDimensions(rough))-1;
    let a=textureLoad(rough,clamp(at+o,vec2i(0),last),0).r;
    let b=textureLoad(rough,clamp(at-o,vec2i(0),last),0).r;
    let k=1.-smoothstep(.45*g.lo,g.lo,z-min(a,b));
    return vec2f(k*(min(a,z+g.hi)+min(b,z+g.hi)),2.*k);
}
fn level(at:vec2i,step:vec2i)->f32 {
    let z=textureLoad(rough,at,0).r;
    if z>=NONE {return z;}
    let g=range(at,z);
    let reach=min(g.px,26.);
    if reach<1. {return z;}
    let taps=i32(ceil(min(reach,13.)));
    let stride=reach/f32(taps);
    var sum=vec2f(z,1.);
    for(var i=1;i<=taps;i++) {
        sum+=pair(at,step*i32(round(f32(i)*stride)),z,g)*exp(-2.2*f32(i*i)/f32(taps*taps));
    }
    return sum.x/sum.y;
}
// Two passes that each see one line leave streaks. A last small one sees both.
@fragment fn tidy(v:Screen)->@location(0) f32 {
    let at=vec2i(v.clip.xy);
    let z=textureLoad(rough,at,0).r;
    if z>=NONE {return z;}
    let g=range(at,z);
    let wide=clamp(i32(g.px*.25),1,3);
    var sum=vec2f(z,1.);
    for(var y=0;y<=2;y++) {for(var x=-2;x<=2;x++) {
        if y==0 && x<=0 {continue;}
        sum+=pair(at,vec2i(x,y)*wide,z,g)*exp(-.30*f32(x*x+y*y));
    }}
    return sum.x/sum.y;
}
@fragment fn across(v:Screen)->@location(0) f32 {return level(vec2i(v.clip.xy),vec2i(1,0));}
@fragment fn down(v:Screen)->@location(0) f32 {return level(vec2i(v.clip.xy),vec2i(0,1));}

// --- light ---------------------------------------------------------------
fn load_near(p:vec2i)->f32 {
    return textureLoad(near_z,clamp(p,vec2i(0),vec2i(textureDimensions(near_z))-1),0).r;
}
fn point_at(p:vec2i,z:f32)->vec3f {
    return f.eye_time.xyz+ray((vec2f(p)+.5)/f.screen.xy)*z;
}
fn near_normal(at:vec2i,z:f32,p:vec3f)->vec3f {
    // Across the pixel where the surface goes on, to one side of it at an edge.
    let x=vec2i(2,0); let y=vec2i(0,2);
    let l=load_near(at-x); let r=load_near(at+x);
    let u=load_near(at-y); let d=load_near(at+y);
    let jump=vec4f(vec2f(abs(l-z),abs(r-z)),vec2f(abs(u-z),abs(d-z)));
    let limit=look.origin.w*2.5;
    var gx=point_at(at+x,r)-point_at(at-x,l);
    if max(jump.x,jump.y)>limit {gx=select(p-point_at(at-x,l),point_at(at+x,r)-p,jump.y<jump.x);}
    var gy=point_at(at+y,d)-point_at(at-y,u);
    if max(jump.z,jump.w)>limit {gy=select(p-point_at(at-y,u),point_at(at+y,d)-p,jump.w<jump.z);}
    let c=cross(gy,gx);
    let c2=dot(c,c);
    return select(vec3f(0.,1.,0.),c*inverseSqrt(max(c2,1e-12)),c2>1e-12);
}
fn far_point(uv:vec2f)->vec4f {
    // Too fine a depth for the sampler, which only blends half floats.
    let size=vec2f(textureDimensions(far_z));
    let g=clamp(uv*size-.5,vec2f(0.),size-1.001);
    let b=vec2i(g); let r=g-vec2f(b);
    var sum=0.; var all=0.;
    for(var k=0;k<4;k++) {
        let o=vec2i(k&1,k>>1u);
        let z=-textureLoad(far_z,b+o,0).r;
        let w=mix(1.-r.x,r.x,f32(o.x))*mix(1.-r.y,r.y,f32(o.y))*step(0.,z);
        sum+=w*z; all+=w;
    }
    if all<.01 {return vec4f(0.,0.,0.,NONE);}
    let z=sum/all;
    return vec4f(f.eye_time.xyz+ray(uv)*z,z);
}
// Follow a ray through the picture until something stands in its way. The
// picture knows nothing beyond its edges or behind what it shows.
struct Met { t:f32, sure:f32 }
fn march(p:vec3f,d:vec3f)->Met {
    let cp=project(p);
    let cd=f.vp*vec4f(d,0.);
    let cdj=vec4f(cd.xy-f.jitter.xy*cd.w,cd.zw);
    var t=.10;
    for(var i=0;i<12;i++) {
        let c=cp+cdj*t;
        let qxy=c.xy/c.w*vec2f(.5,-.5)+.5;
        if c.w<.1 || any(abs(qxy-.5)>vec2f(.5)) {return Met(t,0.);}
        let over=c.w-textureLoad(scene_z,vec2i(qxy*f.screen.xy),0).r;
        let stride=clamp(-over*.85,.10,2.6);
        if over>0. {
            let rim=min(qxy,1.-qxy);
            return Met(t,smoothstep(0.,.07,min(rim.x,rim.y))*(1.-smoothstep(.5,1.6,over)));
        }
        t+=stride;
    }
    let c=cp+cdj*300.;
    let qxy=c.xy/c.w*vec2f(.5,-.5)+.5;
    let rim=min(qxy,1.-qxy);
    return Met(300.,select(0.,smoothstep(0.,.07,min(rim.x,rim.y)),c.w>.1));
}
// The whole room in every direction, see probe.wgsl.
fn surroundings(d:vec3f,level:f32)->vec3f {
    let q=d/max(1e-6,abs(d.x)+abs(d.y)+abs(d.z));
    var e=q.xz;
    if q.y<0. {e=(1.-abs(e.yx))*select(vec2f(-1.),vec2f(1.),e>=vec2f(0.));}
    return textureSampleLevel(around,smoothly,e*.5+.5,level).rgb;
}
// Lamps are painted at the brightness of the film. A mirror that returns one
// part in fifty needs them as bright as they were.
fn lamplight(c:vec3f)->vec3f {
    let over=max(0.,max(c.r,max(c.g,c.b))-.55);
    return c*(1.+22.*over*over);
}
// The tall window and the warm return that every polished thing here shows,
// see `designed` in light.wgsl. Spread them over the width of the pixel.
fn strips(r:vec3f,spread:f32)->vec3f {
    let across=r.x*.90+r.z*.436;
    let a=.030+spread; let b=.022+spread;
    let sa=(across+.47)/a;
    let sb=(across-.65)/b;
    let sky=exp(-sa*sa)*smoothstep(-.35,.1,r.y)*(1.-smoothstep(.62,.80,r.y))*(.030/a);
    let side=exp(-sb*sb)*(1.-smoothstep(.30,.62,abs(r.y-.10)))*(.022/b);
    return (vec3f(.62,.82,1.22)*sky+vec3f(1.40,.80,.42)*side)*f.weather.x;
}
// The map of the room is too coarse to hold a flame, and flames are what make
// water look wet. So look for each of them along the ray. `spread` is how far
// the ray turns within one pixel.
fn flames(p:vec3f,d:vec3f,spread:f32)->vec3f {
    var sum=0.;
    for(var k=0;k<32;k++) {
        let lamp=look.flames[k];
        if lamp.w<=0. {break;}
        let to=lamp.xyz-p;
        let along=dot(to,d);
        if along<=0. {continue;}
        let off=dot(to,to)-along*along;
        let core=lamp.w*lamp.w*.05;
        let blur=core+spread*spread*along*along*.5;
        if off<blur*7. {sum+=exp(-off/blur)*core/blur;}
    }
    return vec3f(1.,.80,.56)*sum*f.weather.x;
}
// Air beaten into the water, as bubbles of many sizes. More air makes more of
// them. Where they are finer than a pixel only their sum is left.
fn froth(p:vec3f,air:f32,pixel:f32)->f32 {
    let q=p/.0065;
    let corner=vec3i(floor(q-.5));
    var white=0.;
    for(var k=0;k<8;k++) {
        let cell=corner+vec3i(k&1,(k>>1u)&1,k>>2u);
        var h=vec3u(cell)*1664525u+1013904223u;
        h.x+=h.y*h.z; h.y+=h.z*h.x; h.z+=h.x*h.y;
        h^=h>>vec3u(16u);
        h.x+=h.y*h.z; h.y+=h.z*h.x; h.z+=h.x*h.y;
        let place=vec3f(h&vec3u(1023u))/1023.;
        if f32(h.x>>22u)/1023.>.45*air {continue;}
        let size=.20+.45*pow(f32(h.y>>22u)/1023.,2.);
        let off=distance(q,vec3f(cell)+.25+.5*place)/size;
        white=max(white,(1.-smoothstep(.7,1.,off))*(.40+.60*off));
    }
    return mix(white,.22*air,smoothstep(.0015,.0055,pixel));
}
// A candle seen through her glows, but it never burns out her gown.
fn tamed(c:vec3f,most:f32)->vec3f {return c/(1.+max(0.,bright(c)-.5*most)/most);}
@fragment fn water(v:Screen)->@location(0) vec4f {
    let at=vec2i(v.clip.xy);
    let z=textureLoad(near_z,at,0).r;
    let wall=textureLoad(scene_z,at,0).r;
    let hit=z<NONE && z<wall;
    let eye=f.eye_time.xyz;
    var p=eye;
    var i=vec3f(0.,0.,-1.);
    var own=vec4f(0.);
    var n=vec3f(0.,1.,0.);
    var bulk=vec4f(0.);
    var depth=.002;
    var fresnel=.02;
    var within=i;
    var q=p;
    var out=i;
    var split=vec3f(0.);
    var r=i;
    var met=Met(300.,0.);
    var mirrored=Met(300.,0.);
    var seen=v.uv;
    var glance=v.uv;
    if hit {
        let rv=ray(v.uv);
        p=eye+rv*z;
        i=normalize(rv);
        own=textureLoad(skin_n,at,0);
        n=near_normal(at,z,p);
        let blended=mix(n,own.xyz,own.w*.86);
        n=blended*inverseSqrt(max(1e-12,dot(blended,blended)));
        if dot(n,i)>0. {
            let bent=n-1.02*dot(n,i)*i;
            n=bent*inverseSqrt(max(1e-12,dot(bent,bent)));
        }
        bulk=textureSampleLevel(body,smoothly,v.uv,0.);
        let back=far_point(v.uv);
        let across=max(0.,back.w-z);
        depth=clamp(select(min(bulk.r,across),across,own.w>.5 && look.clock.z>0.),.002,.5);

        // In through the near face.
        let cosine=saturate(-dot(n,i));
        fresnel=.02+.98*pow(1.-cosine,5.);
        within=refract(i,n,1./1.333);
        q=p+within*depth;
        // Out through the far one, which bends violet more than red.
        let uv=onto(q).xy;
        let e=4./f.screen.xy;
        let b=far_point(uv);
        let bx=far_point(uv+vec2f(e.x,0.)).xyz-b.xyz;
        let by=far_point(uv+vec2f(0.,e.y)).xyz-b.xyz;
        var m=normalize(cross(by,bx)+vec3f(1e-7));
        if dot(m,within)>0. {m=-m;}
        if length(bx)>.16 || length(by)>.16 || b.w>=NONE*.5 {m=-within;}
        // A real back is smoother than its drops. Take the edge off its slope.
        // Through her head it would only be a tangle of hair, so let her face be
        // the last thing that bends the light.
        let face=look.clock.z*(1.-smoothstep(.11,.18,distance(p,look.head.xyz)));
        m=normalize(mix(m,-within,mix(.38,.9,face)));
        out=refract(within,m,1.333);
        let trapped=dot(out,out)<.5;
        if trapped {out=reflect(within,m);}
        split=select(out-within,vec3f(0.),trapped)*.010;
        r=reflect(i,n);

        met=march(q,out);
        mirrored=march(p,r);
        seen=onto(q+out*met.t).xy;
        glance=onto(p+r*mirrored.t).xy;
    }
    // A steep lens squeezes many pixels of the room into one of its own.
    let wide=max(length(dpdx(seen)*f.screen.xy),length(dpdy(seen)*f.screen.xy));
    let wider=max(length(dpdx(glance)*f.screen.xy),length(dpdy(glance)*f.screen.xy));
    let turn=max(length(dpdx(out)),length(dpdy(out)));
    let turned=max(length(dpdx(r)),length(dpdy(r)));
    if !hit {discard;}

    let low=1.-smoothstep(.15,.75,p.y-look.origin.y);
    let hers=look.clock.z*max(max(own.w,low),step(distance(p,look.head.xyz),.26));
    let near_head=1.-smoothstep(.13,.24,distance(p,look.head.xyz));
    var through=vec3f(0.);
    let lod=clamp(log2(max(1.,wide)),0.,5.);
    for(var c=0;c<3;c++) {
        let o=q+(out+split*f32(c-1))*met.t;
        through[c]=textureSampleLevel(scene,smoothly,onto(o).xy,lod)[c];
    }
    through=mix(surroundings(out,clamp(log2(max(1.,turn*150.)),0.,5.)),through,met.sure);
    let mirror=mix(surroundings(r,clamp(log2(max(1.,turned*150.)),0.,5.)),
        textureSampleLevel(scene,smoothly,glance,clamp(log2(max(1.,wider)),0.,5.)).rgb,mirrored.sure);
    // Right before the eye a glint is too far out of focus to be bright.
    let focus=smoothstep(.12,1.3,z);
    var polish=lamplight(mirror)+(strips(r,turned)*mix(19.,5.,hers)+flames(p,r,turned)*1100.)*focus;
    // Her hem lies almost flat and would throw a whole window back at once.
    polish/=1.+hers*mix(.10,6.,low)*bright(polish);
    through+=flames(q,out,turn)*30.*focus;
    through=mix(through,tamed(through,.7),hers);

    let clear=exp(-CLEAR*depth);
    let wine=exp(-vec3f(1.5,30.,24.)*bulk.g);
    // A trace of the room scattered back by a thick body of it.
    let milk=surroundings(n,6.)*vec3f(.04,.11,.14)*(1.-exp(-7.*depth));
    var lit=through*clear*wine+milk;
    // The currents inside her blur what lies behind and scatter some of the
    // light back. That, and not a mirror, is what shows the shape of a face.
    let across_view=normalize(cross(i,vec3f(0.,1.,0.)));
    let key=normalize(.75*cross(across_view,i)-.55*across_view-.60*i);
    let form=normalize(mix(n,own.xyz,own.w));
    let facing=saturate(-dot(form,i));
    let lamp=saturate(dot(form,key));
    // One bend is enough for a blur, and unlike two it never breaks into facets.
    let beyond_her=onto(q+within*1.5).xy;
    let blurred=tamed(textureSampleLevel(scene,smoothly,clamp(beyond_her,vec2f(.02),vec2f(.98)),mix(3.,5.,near_head)).rgb,mix(.34,.16,near_head));
    let room=surroundings(form,6.);
    let soft=blurred*clear*mix(.45+.55*facing*facing,.18+.62*facing*facing,near_head)+(room*vec3f(.80,.94,1.)+.05)*(.06+mix(.30,1.25,near_head)*lamp*lamp);
    lit=mix(lit,soft,hers*mix(mix(.30,.50,low),.88,near_head));
    var light=mix(lit,polish,fresnel);
    // White only where the water is breaking up.
    let pixel=z*distance(ray(v.uv),ray(v.uv+vec2f(0.,1./f.screen.y)));
    let air=smoothstep(.10,.80,saturate(bulk.b*22.));
    if air>0. {
        let white=surroundings(vec3f(0.,1.,0.),6.)*1.2+surroundings(n,5.)*.9+.03;
        light=mix(light,white,froth(p,air,pixel)*.8);
    }
    return vec4f(light,1.);
}
// The room behind has settled over many frames. Water never holds still for
// that, so soften its steps over the neighbouring pixels instead.
struct Laid { @location(0) light:vec4f, @builtin(frag_depth) depth:f32 }
fn bright(c:vec3f)->f32 {return dot(c,vec3f(.21,.72,.07));}
@fragment fn lay(v:Screen)->Laid {
    let at=vec2i(v.clip.xy);
    let last=vec2i(textureDimensions(film))-1;
    var cover=0.; var sum=vec4f(0.);
    for(var y=-1;y<=1;y++) {for(var x=-1;x<=1;x++) {
        let c=textureLoad(film,clamp(at+vec2i(x,y),vec2i(0),last),0);
        let share=c.a*f32((2-abs(x))*(2-abs(y)))/16.;
        cover+=share;
        // One glint must not outshout the eight pixels round it.
        sum+=vec4f(c.rgb,1.)*share/(1.+bright(c.rgb));
    }}
    if cover<=0. {discard;}
    var light=sum.rgb/sum.a;
    let own=textureLoad(film,at,0);
    if cover>.999 {
        // Inside, keep what is crisp and melt only hard steps and lone specks.
        let a=bright(own.rgb); let b=bright(light);
        light=mix(own.rgb,light,smoothstep(.12,.45,abs(a-b)/max(max(a,b),1e-4)));
    }
    let z=select(textureLoad(scene_z,at,0).r,load_near(at),own.a>0.);
    return Laid(vec4f(light*cover,1.-cover),depth_of(f.eye_time.xyz+ray(v.uv)*z).x);
}

// In the floor she is dim and soft, so one bounce off the map of the room does.
fn glimpse(p:vec3f,n:vec3f,thick:f32)->vec4f {
    let i=normalize(p-f.eye_time.xyz);
    let fresnel=.02+.98*pow(1.-saturate(-dot(n,i)),5.);
    let r=reflect(i,n);
    let through=surroundings(refract(i,n,.75),2.)*exp(-CLEAR*thick);
    let light=mix(through,lamplight(surroundings(r,2.))+strips(r,.03)*19.,fresnel);
    // A wet floor makes lamps out of anything bright. Stay well below that, or
    // her hem lies on it in white scraps.
    return vec4f(light*.3/max(.3,max(light.r,max(light.g,light.b))),depth_of(p).y);
}
@fragment fn figureGlimpse(v:Skin)->@location(0) vec4f {
    if torn(v) {discard;}
    var n=normalize(v.n);
    let to=normalize(f.eye_time.xyz-v.world);
    if dot(n,to)<0. {n=normalize(n-1.02*dot(n,to)*to);}
    return glimpse(v.world,n,.16);
}
struct Glint { @location(0) light:vec4f, @builtin(frag_depth) depth:f32 }
@fragment fn dropGlimpse(v:Drop)->Glint {
    let h=meet(v);
    let p=f.eye_time.xyz+normalize(v.world-f.eye_time.xyz)*h.near;
    return Glint(glimpse(p,h.n,.03),depth_of(p).x);
}
