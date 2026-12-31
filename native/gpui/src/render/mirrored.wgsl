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

@compute @workgroup_size(8,8) fn mirror(@builtin(global_invocation_id) id:vec3u) {
    let extent=textureDimensions(canvas);
    if any(id.xy>=extent) {return;}
    // `roomGloss` leaves the polish behind 9, and people stay below 8.
    let surface=textureLoad(stride,id.xy,0);
    let rough=surface.x-9.;
    if rough<=0. || rough>=.5 {textureStore(canvas,id.xy,vec4f(0.)); return;}
    let h=f.inv*vec4f((vec2f(id.xy)+.5)/vec2f(extent)*vec2f(2.,-2.)+vec2f(-1.,1.),textureLoad(depth,id.xy,0),1.);
    let p=h.xyz/h.w;
    let away=normalize(p-f.eye_time.xyz);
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
    textureStore(canvas,id.xy,vec4f(min(seen,vec3f(6.)),(f.vp*vec4f(p,1.)).w));
}
