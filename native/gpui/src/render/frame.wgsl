// Both the world and the film pass read the same Rust Frame uniform.
// Intrinsic ground coordinates stay attached to the scenery through a fold.
// Widths and distances are in metres. A zero length ends the active list.
struct Street { center:vec2f, along:vec2f, curb:f32, end:f32, walk:f32, gauge:f32 }
struct Traffic { base:vec3f, slope:f32, along:vec2f, half:vec2f, lamp:vec4f }

// All space and lighting calculations use metres and linear radiance.
struct Satellite { direction:vec4f, tint:vec4f }
struct Frame {
    vp: mat4x4f,
    inv: mat4x4f,
    eye_time: vec4f,
    screen: vec4f,      // viewport, projection scale, gravity-scaled time
    weather: vec4f,     // room power, snow, gravity, camera flash
    fire: vec4f,
    handheld: vec4f,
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
}
