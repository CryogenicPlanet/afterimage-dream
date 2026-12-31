// Draw the water of fluid.wgsl as a lens rather than a skin. Rasterise its
// near and far faces, smooth the near one in metres, then bend the finished
// room through both.
struct Look {
    origin:vec4f,   // where the solver's zero lies, drop spacing
    clock:vec4f,    // seconds the picture trails the solver, seconds, share held, drops
    room:vec4f,     // half extents of the room and its centre height, probe strength
    probe:vec4f,    // where the surroundings were photographed
}
@group(0) @binding(0) var<uniform> f:Frame;
@group(0) @binding(1) var<uniform> look:Look;
@group(0) @binding(2) var<storage,read> drops:array<vec4f>;
@group(0) @binding(3) var<storage,read> speed:array<vec4f>;
struct Affine { x:vec4f, y:vec4f, z:vec4f }
@group(0) @binding(4) var<storage,read> affine:array<Affine>;
@group(0) @binding(5) var<storage,read> density:array<f32>;
@group(0) @binding(6) var<storage,read> bones:array<mat4x4f>;
@group(0) @binding(7) var<storage,read> filled:array<f32>;

@group(1) @binding(0) var scene:texture_2d<f32>;
@group(1) @binding(1) var scene_z:texture_2d<f32>;
@group(1) @binding(2) var near_z:texture_2d<f32>;
@group(1) @binding(3) var skin_n:texture_2d<f32>;
@group(1) @binding(4) var far_z:texture_2d<f32>;
@group(1) @binding(5) var body:texture_2d<f32>;
@group(1) @binding(6) var smoothly:sampler;

const NONE:f32=1000.;

struct Screen { @builtin(position) clip:vec4f, @location(0) uv:vec2f }
@vertex fn whole(@builtin(vertex_index) i:u32)->Screen {
    let p=vec2f(f32((i<<1u)&2u),f32(i&2u));
    return Screen(vec4f(p*2.-1.,0.,1.),vec2f(p.x,1.-p.y));
}
// The ray through a pixel, scaled to advance one metre of view depth.
fn ray(uv:vec2f)->vec3f {
    let far=f.inv*vec4f(uv*vec2f(2.,-2.)+vec2f(-1.,1.),1.,1.);
    let p=far.xyz/far.w;
    let w=(f.vp*vec4f(p,1.)).w;
    return (p-f.eye_time.xyz)/w;
}
fn onto(p:vec3f)->vec3f {
    let c=f.vp*vec4f(p,1.);
    return vec3f(c.xy/c.w*vec2f(.5,-.5)+.5,c.w);
}

// --- what lies behind ----------------------------------------------------
@group(2) @binding(0) var room_image:texture_2d<f32>;
@group(2) @binding(1) var room_depth:texture_depth_2d;
struct Behind { @location(0) light:vec4f, @location(1) z:f32 }
@fragment fn behind(v:Screen)->Behind {
    let at=vec2i(v.clip.xy);
    let d=textureLoad(room_depth,at,0);
    let q=f.inv*vec4f(v.uv*vec2f(2.,-2.)+vec2f(-1.,1.),d,1.);
    let w=(f.vp*vec4f(q.xyz/q.w,1.)).w;
    return Behind(textureLoad(room_image,at,0),w);
}

// --- drops ---------------------------------------------------------------
struct Drop {
    @builtin(position) clip:vec4f,
    @location(0) world:vec3f,
    @location(1) @interpolate(flat) centre:vec3f,
    @location(2) @interpolate(flat) axis:vec4f,   // direction, axial over radial
    @location(3) @interpolate(flat) shape:vec4f,  // radius, alone, foam, wine
}
@vertex fn drop(@builtin(vertex_index) corner:u32,@builtin(instance_index) i:u32)->Drop {
    let p=drops[i];
    var out:Drop;
    out.clip=vec4f(0.,0.,2.,1.);
    if p.w<=.02 {return out;}
    let v=speed[i];
    let a=affine[i];
    let centre=p.xyz+look.origin.xyz-v.xyz*look.clock.x;
    let full=density[i];
    let alone=1.-smoothstep(.16,.42,full);
    let n=vec3f(a.x.w,a.y.w,a.z.w);
    let edge=length(n);
    let size=pow(p.w,1./3.);
    let fast=length(v.xyz);
    // A sheet flattens its drops against the surface. A loose drop is drawn
    // out along its path by the shutter.
    let sheet=smoothstep(.10,.32,edge)*(1.-alone);
    var r=look.origin.w*size*mix(1.12,.50+.42*fract(f32(i)*.618034),alone);
    var axis=vec3f(0.,1.,0.); var stretch=1.;
    if alone>.5 {
        if fast>.05 {axis=v.xyz/fast;}
        stretch=1.+min(2.2,fast*.0055/r)*alone;
        r/=sqrt(sqrt(stretch));
    } else if edge>.001 {
        axis=n/edge;
        stretch=1.-.52*sheet;
        r*=1.+.34*sheet;
    }
    let reach=r*max(1.,stretch)*1.03;
    let to=normalize(f.eye_time.xyz-centre);
    let side=normalize(cross(to,vec3f(.0123,1.,.0071)));
    let up=cross(side,to);
    let q=array<vec2f,6>(vec2f(-1.,-1.),vec2f(1.,-1.),vec2f(-1.,1.),vec2f(-1.,1.),vec2f(1.,-1.),vec2f(1.,1.))[corner];
    let world=centre+(side*q.x+up*q.y)*reach+to*reach;
    let shear=length(a.x.xyz)+length(a.y.xyz)+length(a.z.xyz);
    let foam=saturate((shear-55.)/160.)*smoothstep(1.2,3.6,fast)*(1.-.6*alone);
    out.clip=f.vp*vec4f(world,1.);
    out.world=world;
    out.centre=centre;
    out.axis=vec4f(axis,stretch);
    out.shape=vec4f(r,alone,foam,v.w);
    return out;
}
struct Hit { near:f32, far:f32, n:vec3f }
// Squash space along the axis until the ellipsoid is a ball.
fn meet(v:Drop)->Hit {
    let eye=f.eye_time.xyz;
    var d=normalize(v.world-eye);
    let o=eye-v.centre;
    let k=1./v.axis.w-1.;
    let oo=o+k*dot(o,v.axis.xyz)*v.axis.xyz;
    let dd=d+k*dot(d,v.axis.xyz)*v.axis.xyz;
    let a=dot(dd,dd); let b=dot(oo,dd); let c=dot(oo,oo)-v.shape.x*v.shape.x;
    let h=b*b-a*c;
    if h<=0. {discard;}
    let q=sqrt(h);
    let t=(-b-q)/a;
    let e=oo+dd*t;
    return Hit(t,(-b+q)/a,normalize(e+k*dot(e,v.axis.xyz)*v.axis.xyz));
}
fn depth_of(p:vec3f)->vec2f {
    let c=f.vp*vec4f(p,1.);
    return vec2f(c.z/c.w,c.w);
}
struct Face { @location(0) z:f32, @location(1) n:vec4f, @builtin(frag_depth) depth:f32 }
@fragment fn dropFront(v:Drop)->Face {
    let h=meet(v);
    let d=normalize(v.world-f.eye_time.xyz);
    // Behind her skin, where there is one. A running bead stays in front.
    let sunk=look.clock.z*look.origin.w*1.5*(1.-v.shape.y);
    let z=depth_of(f.eye_time.xyz+d*(h.near+sunk));
    // Only a loose drop keeps its own normal. The rest are smoothed together.
    return Face(z.y,vec4f(h.n,smoothstep(.55,.9,v.shape.y)),z.x);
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
    let z=depth_of(f.eye_time.xyz+d*h.near).y;
    let wall=textureLoad(scene_z,vec2i(v.clip.xy*2.),0).r;
    if z>wall {discard;}
    // Neighbouring drops overlap by about this much.
    let through=(h.far-h.near)*.30;
    return vec4f(through,through*v.shape.w,through*v.shape.z,0.);
}

// --- her surface ---------------------------------------------------------
struct Skin { @builtin(position) clip:vec4f, @location(0) world:vec3f, @location(1) n:vec3f, @location(2) full:f32, @location(3) rest:vec3f }
fn wash(q:vec3f,t:f32)->vec3f {
    // Three sheets of capillary ripple sliding down her at different speeds.
    let a=q.y*62.+t*8.1+2.2*sin(q.x*23.+t*1.3)+1.7*sin(q.z*29.-t*.9);
    let b=q.y*31.+t*5.2+2.9*sin(q.z*15.+q.x*11.+t*.7);
    let c=(q.x+q.z*.7)*88.+3.*sin(q.y*21.+t*4.4);
    return vec3f(sin(a),sin(b),sin(c));
}
@vertex fn figure(@builtin(vertex_index) id:u32,@location(0) pos:vec3f,@location(1) normal:vec3f,
    @location(3) weight:vec4f,@location(4) ids:vec4u)->Skin {
    let m=bones[ids.x]*weight.x+bones[ids.y]*weight.y+bones[ids.z]*weight.z+bones[ids.w]*weight.w;
    let full=filled[id];
    let n=normalize((m*vec4f(normal,0.)).xyz);
    let w=wash(pos,look.clock.y);
    let swell=.0030*w.y+.0010*w.x;
    let p=(m*vec4f(pos,1.)).xyz+n*(.004+swell-.034*(1.-full)*(1.-full));
    return Skin(f.vp*vec4f(p,1.),p,n,full,pos);
}
fn torn(v:Skin)->bool {
    let w=wash(v.rest*1.7,look.clock.y*.6);
    return v.full<.42+.10*w.x*w.z;
}
@fragment fn figureFront(v:Skin,@builtin(front_facing) face:bool)->Face {
    if torn(v) {discard;}
    let w=wash(v.rest,look.clock.y);
    let e=.0016;
    let dx=wash(v.rest+vec3f(e,0.,0.),look.clock.y)-w;
    let dy=wash(v.rest+vec3f(0.,e,0.),look.clock.y)-w;
    let dz=wash(v.rest+vec3f(0.,0.,e),look.clock.y)-w;
    let amp=vec3f(.00100,.0022,.00042)/e;
    let g=vec3f(dot(dx,amp),dot(dy,amp),dot(dz,amp));
    var n=normalize(v.n);
    n=normalize(n-(g-n*dot(g,n))*.9);
    let to=normalize(f.eye_time.xyz-v.world);
    if dot(n,to)<0. {n=normalize(n-1.02*dot(n,to)*to);}
    let z=depth_of(v.world);
    return Face(z.y,vec4f(n,1.),z.x);
}
@fragment fn figureBack(v:Skin)->Back {
    if torn(v) {discard;}
    let z=depth_of(v.world);
    return Back(-z.y,z.x);
}

// --- smoothing -----------------------------------------------------------
@group(2) @binding(0) var rough:texture_2d<f32>;
// A narrow-range filter (Truong and Yuksel, 2018). A neighbour far in front is
// another surface. One far behind is held to the edge of the range, so that a
// silhouette never curls away.
fn level(at:vec2i,step:vec2i)->f32 {
    let z=textureLoad(rough,at,0).r;
    if z>=NONE {return z;}
    let own=textureLoad(skin_n,at,0).w;
    let gap=look.origin.w;
    let px=gap*mix(2.6,.55,own)*f32(textureDimensions(rough).y)*f.screen.z*.5/abs(z);
    let reach=min(px,42.);
    if reach<1. {return z;}
    let taps=i32(min(ceil(reach),9.));
    let stride=reach/f32(taps);
    let hi=gap*1.1; let lo=gap*3.2;
    var sum=z; var all=1.;
    let last=vec2i(textureDimensions(rough))-1;
    for(var i=1;i<=taps;i++) {
        let o=step*i32(round(f32(i)*stride));
        let k=exp(-2.2*f32(i*i)/f32(taps*taps));
        let a=textureLoad(rough,clamp(at+o,vec2i(0),last),0).r;
        let b=textureLoad(rough,clamp(at-o,vec2i(0),last),0).r;
        // Weigh both sides alike, or an edge would tilt the plane.
        if a<z-lo || b<z-lo {continue;}
        sum+=k*(min(a,z+hi)+min(b,z+hi));
        all+=2.*k;
    }
    return sum/all;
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
    let l=load_near(at-vec2i(1,0)); let r=load_near(at+vec2i(1,0));
    let u=load_near(at-vec2i(0,1)); let d=load_near(at+vec2i(0,1));
    let gx=select(p-point_at(at-vec2i(1,0),l),point_at(at+vec2i(1,0),r)-p,abs(r-z)<abs(l-z));
    let gy=select(p-point_at(at-vec2i(0,1),u),point_at(at+vec2i(0,1),d)-p,abs(d-z)<abs(u-z));
    return normalize(cross(gy,gx));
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
// Light arriving from a direction. Prefer the picture itself, then the room.
fn arriving(p:vec3f,d:vec3f)->vec3f {
    let e=f.eye_time.xyz;
    var best=vec3f(.02,.012,.016);
    let ahead=dot(d,normalize(ray(vec2f(.5))));
    var t=.25;
    var last=0.;
    for(var i=0;i<10;i++) {
        let q=onto(p+d*t);
        if q.z<.1 || any(q.xy<vec2f(.002)) || any(q.xy>vec2f(.998)) {break;}
        let z=textureLoad(scene_z,vec2i(q.xy*f.screen.xy),0).r;
        best=textureSampleLevel(scene,smoothly,q.xy,0.).rgb;
        if z<q.z {break;}
        last=t;
        t+=max(.25,(z-q.z)*.8);
    }
    return best;
}
struct Water { @location(0) light:vec4f, @builtin(frag_depth) depth:f32 }
@fragment fn water(v:Screen)->Water {
    let at=vec2i(v.clip.xy);
    let z=textureLoad(near_z,at,0).r;
    let wall=textureLoad(scene_z,at,0).r;
    if z>=NONE || z>=wall {discard;}
    let eye=f.eye_time.xyz;
    let p=eye+ray(v.uv)*z;
    let i=normalize(p-eye);
    let own=textureLoad(skin_n,at,0);
    var n=near_normal(at,z,p);
    n=normalize(mix(n,own.xyz,own.w*.86));
    if dot(n,i)>0. {n=normalize(n-1.02*dot(n,i)*i);}
    let bulk=textureSampleLevel(body,smoothly,v.uv,0.);
    let back=far_point(v.uv);
    let depth=clamp(min(bulk.r,max(0.,back.w-z)),.002,.5);

    let cosine=saturate(-dot(n,i));
    let fresnel=.02+.98*pow(1.-cosine,5.);
    var seen=vec3f(0.);
    let bend=vec3f(1.322,1.333,1.347);
    for(var c=0;c<3;c++) {
        let t=refract(i,n,1./bend[c]);
        let q=p+t*depth;
        let uv=onto(q).xy;
        let e=1.5/f.screen.xy*2.;
        let b=far_point(uv);
        let bx=far_point(uv+vec2f(e.x,0.)).xyz-far_point(uv-vec2f(e.x,0.)).xyz;
        let by=far_point(uv+vec2f(0.,e.y)).xyz-far_point(uv-vec2f(0.,e.y)).xyz;
        var m=normalize(cross(by,bx)+vec3f(1e-7));
        if dot(m,t)>0. {m=-m;}
        if length(bx)>.25 || length(by)>.25 || b.w>=NONE*.5 {m=-t;}
        var o=refract(t,m,bend[c]);
        if dot(o,o)<.5 {o=reflect(t,m);}
        seen[c]=arriving(q,o)[c];
    }
    let clear=exp(-vec3f(2.6,.75,.55)*depth);
    let wine=exp(-vec3f(1.5,30.,24.)*bulk.g);
    let r=reflect(i,n);
    let mirror=arriving(p,r);
    var light=mix(seen*clear*wine,mirror,fresnel);
    let foam=saturate(bulk.b*30.);
    light=mix(light,vec3f(.55,.5,.5),foam*.5);
    return Water(vec4f(light,1.),depth_of(p).x);
}
