struct Spot {origin:vec4f,axis:vec4f,colour:vec4f,vp:mat4x4f}
// Slot 0 is the tool in hand. The others stand in the world, packed from 1.
const SPOTS=3u;
// A tool projects from a point, a standing light from a disc of glass.
fn spot_lens(i:u32)->f32 {return select(.045,0.,i==0u);}
// Lit spots take 256 px squares right to left, beginning beside the contact
// map. Clamp to leave the filter's footprint inside the square, even at 64 px.
// A standing light's outer ring reaches 1.12 texels, plus half for the hardware.
fn spot_uv(i:u32,hand:bool,at:vec2f,size:vec2f)->vec2f {
    let atlas=vec2f(3072.,2560.);
    let limit=vec2f(1.)-select(1.7,1.3,i==0u)*(atlas/128.)/size;
    let tile=f32(i)-select(1.,0.,hand);
    return (vec2f(2176.-256.*tile,2432.)+vec2f(128.,-128.)*clamp(at,-limit,limit))/atlas;
}
// Haze and dust share one feathered section, by squared fraction of the
// radius, and thin out together as the light spreads along its throw.
fn beam_section(d2:f32)->f32 {
    let edge=saturate(1.-d2);
    return edge*edge*(.30+.70*exp(-3.2*d2));
}
fn beam_air(along:f32,radius:f32,throw_m:f32)->f32 {
    return (1.-smoothstep(.55,1.,along/throw_m))*pow(radius+.22,-1.25);
}
// Both the world and the film pass read the same Rust Frame uniform.
// Intrinsic ground coordinates stay attached to the scenery through a fold.
// Widths and distances are in metres. A zero length ends the active list.
struct Street { center:vec2f, along:vec2f, curb:f32, end:f32, walk:f32, gauge:f32 }
struct Traffic { base:vec3f, slope:f32, along:vec2f, half:vec2f, lamp:vec4f }

// The baked light fills a box: its lowest corner, and the width of a cell. The
// same numbers as ORIGIN and SPACING in volume.rs, where a test compares them.
const FIELD_CORNER=vec3f(-25.6,-1.0,-17.92);
const FIELD_CELL=0.32;

// All space and lighting calculations use metres and linear radiance.
struct Satellite { direction:vec4f, tint:vec4f }
struct Front { point:vec4f, normal:vec4f, detour:array<vec4u,256> }
struct Practical { center:vec4f, power:vec4f }
struct Frame {
    vp: mat4x4f,
    inv: mat4x4f,
    eye_time: vec4f,
    screen: vec4f,      // viewport, projection scale, gravity-scaled time
    weather: vec4f,     // room power, snow, gravity, camera flash
    fire: vec4f,
    handheld: vec4f,
    hand_color: vec4f, // RGB discharge light, W live optical power
    impulse: vec4f,
    impulse_color: vec4f,
    focus: vec4f,       // duet centre, intensity, tension
    scene: vec4f,       // layer, safelight, rendering pass, dream cut
    clip: vec4f,        // positive half-space in a reflected view
    silver: vec4f,      // active looking glass
    flux:vec4f, rewrite:vec4f, past:mat4x4f, source:vec4f,
    bend:vec4f, hinge:vec4f,
    fabric: vec4f,      // overskirt opening, rain intensity, floor reflection height, inverted ballroom height
    air: vec4f,         // daylight, haze, aurora, stars
    sky_tint:vec4f,     // sky tint and ridge height
    moon:vec4f,         // direction and apparent radius
    lamps:vec4f,        // city light tint and extra body count
    horizon:vec4f,      // custom colours, w=0 uses the local light
    zenith:vec4f,
    clouds:vec4f,       // cover, drift in turns/sec and panorama offset
    water:vec4f,        // tint and open water at the far edge
    foothills:vec4f,    // relief, river width, town and forest density
    channel:vec4f,      // west and east outlets, water level, seed offset
    flow:vec4f,         // current, wave scale, attenuation length (m)
    orbs:array<Satellite,5>,
    valley:mat4x4f,
    open_air:vec4f,
    streets:array<Street,8>,
    traffic:array<Traffic,24>,
    boulevard:array<vec4f,16>,
    burning: array<vec4f,10>, // seconds of fuel per principal, four per vector
    clocks: array<vec4f,32>, // local time and capture instant for each guest and visitor
    tears: array<mat3x4f,40>, // bind point and two tangents per principal
    practicals:array<Practical,4>, // position and reach, linear intensity and source radius
    contact:vec4f, // centre and occupied half extents of the ground map
    spots:array<Spot,SPOTS>,
    before:mat4x4f,     // the last frame's projection
    jitter:vec4f,       // sub-pixel offset in clip units, least weight of a new frame, frame count
    collar:vec4f,       // where the player's head folds away, and whether this view is through its eyes
    shoulder:vec4f,     // the same for the arm that holds a tool
    mood:vec4f,         // how far reality has given way, weight of a new light reading, rays traced, lens blur
    storm:array<vec4f,3>, // [wet, rain, gust.xz], [bolt.xyz, flash], [puddle, roof_flags, dark, snow]
}
// How strongly an edit disturbs a point. The change itself stays readable, and
// the rest of the room stays a photograph. A dive or a global law has no site.
fn upheaval(p:vec3f,site:vec4f,crossing:f32)->f32 {
    if site.w==0. {return select(.30,1.,crossing>0.);}
    let d=distance(p,site.xyz)/max(1.1,1.35*abs(site.w));
    let near=exp2(-1.4*d*d);
    return select(near,near*smoothstep(.45,1.1,d),site.w<0.)+.02;
}
// The dream's scaffolding shows as a shell that runs out from an edit.
fn scaffold(p:vec3f,site:vec4f,eye:vec3f,cue:vec4f)->f32 {
    if cue.y<0. || cue.x<=0. {return 0.;}
    let d=distance(p,select(eye,site.xyz,site.w!=0.));
    let q=(d-cue.y*11.5)/(.35+.09*d);
    return exp2(-2.*q*q)*(1.-smoothstep(5.,13.,d));
}
