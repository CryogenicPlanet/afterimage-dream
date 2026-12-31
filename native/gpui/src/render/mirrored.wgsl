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

struct Memory { colour:vec3f, reach:f32, known:bool }
// What this point showed a frame ago. Things in a mirror stand still behind the
// glass, so follow them there. The rougher the polish, the nearer its picture.
fn recall(p:vec3f,away:vec3f,rough:f32,seen:f32,extent:vec2f)->Memory {
    let none=Memory(vec3f(0.),0.,false);
    let was=f.before*vec4f(p,1.);
    if f.jitter.z>=1. || was.w<.05 {return none;}
    let there=vec2i((was.xy/was.w*vec2f(.5,-.5)+.5)*extent);
    if any(there<vec2i(0)) || any(there>=vec2i(extent)) {return none;}
    let old=unpack2x16float(textureLoad(past_trail,there,0).r);
    if abs(old.x-was.w)>.02*was.w+.01 {return none;}
    let reach=select(seen,old.y,seen<0.);
    let ghost=f.before*vec4f(p+away*reach*saturate(1.-2.5*rough),1.);
    if ghost.w<.05 {return none;}
    let uv=ghost.xy/ghost.w*vec2f(.5,-.5)+.5;
    if any(uv<vec2f(0.)) || any(uv>vec2f(1.)) {return none;}
    let same=unpack2x16float(textureLoad(past_trail,min(vec2i(uv*extent),vec2i(extent)-1),0).r);
    let one=textureSampleLevel(past,tiles,uv,0.);
    // Unpolished neighbours are black with no depth, so they thin both alike.
    if one.a<.7*same.x || one.a>1.3*same.x || abs(same.x-was.w)>.12*was.w+.02 {return none;}
    return Memory(one.rgb*same.x/one.a,reach,true);
}

@compute @workgroup_size(8,8) fn mirror(@builtin(global_invocation_id) id:vec3u) {
    let extent=textureDimensions(canvas);
    if any(id.xy>=extent) {return;}
    let px=vec2i(id.xy);
    // `roomGloss` leaves the polish behind 9, and people stay below 8.
    let surface=textureLoad(stride,px,0);
    let rough=surface.x-9.;
    if rough<=0. || rough>=.5 {
        textureStore(canvas,px,vec4f(0.));
        textureStore(trail,px,vec4u(0u));
        return;
    }
    let h=f.inv*vec4f((vec2f(id.xy)+.5)/vec2f(extent)*vec2f(2.,-2.)+vec2f(-1.,1.),textureLoad(depth,px,0),1.);
    let p=h.xyz/h.w;
    let away=normalize(p-f.eye_time.xyz);
    let here=(f.vp*vec4f(p,1.)).w;
    // Every other pixel rests in turn, unless it has nothing to remember.
    if ((id.x+id.y+u32(f.jitter.w))&1u)==1u {
        let kept=recall(p,away,rough,-1.,vec2f(extent));
        if kept.known {
            textureStore(canvas,px,vec4f(kept.colour,here));
            textureStore(trail,px,vec4u(pack2x16float(vec2f(here,kept.reach))));
            return;
        }
    }
    var n=opened(surface.zw);
    if dot(n,away)>0. {n=-n;}
    // Scratches too fine to see lean each ray a little. Over a few frames they
    // blur the picture as much as the polish does.
    let u=chance(vec2f(id.xy),5.);
    let lean=2.*rough*rough*sqrt(.9*u.x/(1.-.9*u.x));
    let toward=reflect(away,n);
    var dir=normalize(toward+basis(toward)*vec3f(lean*cos(6.283185*u.y),lean*sin(6.283185*u.y),0.));
    dir=normalize(dir+n*max(0.,.02-dot(dir,n)));
    let start=p+n*.006;
    let hit=look(start,dir,.02,60.);
    var seen=dusk(dir);
    if hit.distance>=0. {seen=hit.colour*(known(start+dir*hit.distance,hit.normal)+hit.glow);}
    seen=min(seen,vec3f(6.));
    let reach=select(60.,hit.distance,hit.distance>=0.);
    let old=recall(p,away,rough,reach,vec2f(extent));
    if old.known {seen=mix(old.colour,min(seen,4.*old.colour+.3),mix(.5,.14,smoothstep(.0,.14,rough)));}
    textureStore(canvas,px,vec4f(seen,here));
    textureStore(trail,px,vec4u(pack2x16float(vec2f(here,reach))));
}
