// World-space volumetric fire, Planckian black-body emission, and candle flames.
// Pure functions taking explicit inputs so this module stays self-contained.

fn ember_hash(v: vec3f) -> f32 {
    var q = fract(v * 0.1031);
    q += dot(q, q.zyx + 33.33);
    return fract((q.x + q.z) * q.y);
}

fn ember_noise(p: vec3f) -> f32 {
    let c = floor(p);
    let f = fract(p);
    let u = f * f * (3. - 2. * f);
    let a = mix(ember_hash(c), ember_hash(c + vec3f(1., 0., 0.)), u.x);
    let b = mix(ember_hash(c + vec3f(0., 1., 0.)), ember_hash(c + vec3f(1., 1., 0.)), u.x);
    let d = mix(ember_hash(c + vec3f(0., 0., 1.)), ember_hash(c + vec3f(1., 0., 1.)), u.x);
    let e = mix(ember_hash(c + vec3f(0., 1., 1.)), ember_hash(c + vec3f(1., 1., 1.)), u.x);
    return mix(mix(a, b, u.y), mix(d, e, u.y), u.z);
}

// Orthonormal rotation between noise octaves so filaments never align to world axes.
const FIRE_ROT = mat3x3f(
    vec3f(0.80, -0.48, 0.36),
    vec3f(0.36, 0.80, 0.48),
    vec3f(-0.48, -0.36, 0.80),
);

// Temporally animated Interleaved Gradient Noise. Resolves smoothly through
// the temporal pass so low raymarch step counts remain free of banding.
fn fire_ign(frag_xy: vec2f, frame: f32) -> f32 {
    let p = floor(frag_xy) + 5.588238 * (frame % 64.);
    return fract(52.9829189 * fract(dot(p, vec2f(0.06711056, 0.00583715))));
}

// Physically-motivated Planckian combustion colour in linear HDR.
// Maps 0..1 across ~950 K (deep cherry ember) to ~3500 K (white-hot core).
fn fire_blackbody(temp: f32) -> vec3f {
    let t = saturate(temp);
    let c0 = vec3f(0.52, 0.012, 0.0005);
    let c1 = vec3f(2.65, 0.175, 0.003);
    let c2 = vec3f(6.60, 1.32, 0.052);
    let c3 = vec3f(11.6, 4.95, 0.78);
    let c4 = vec3f(16.8, 12.2, 5.60);
    var c = mix(c0, c1, smoothstep(0.0, 0.25, t));
    c = mix(c, c2, smoothstep(0.21, 0.54, t));
    c = mix(c, c3, smoothstep(0.49, 0.80, t));
    c = mix(c, c4, smoothstep(0.76, 1.00, t));
    return c;
}

// Raymarch thin, folded, world-continuous turbulent flame sheets inside tight
// cylinder bounds. Adjacent cells share world-space curl advection so fires
// fuse into a continuous whipping curtain with white-hot sheet roots, luminous
// orange ribbons, torn-off tips, and wispy black carbon soot above.
fn march_flame_ex(
    front: vec3f,
    towards_eye: vec3f,
    world_front: vec3f,
    world_ray: vec3f,
    eye_dist: f32,
    clock: f32,
    phase: f32,
    frag_xy: vec2f,
    frame: f32,
    room_lamp: vec3f,
    ambient: f32,
    steps: i32,
) -> vec4f {
    let lower = vec3f(-0.8, 0.0, -0.8);
    let upper = vec3f(0.8, 1.7, 0.8);
    let local_len = length(towards_eye);
    if local_len <= 1e-6 {
        return vec4f(0.);
    }
    let ray = -towards_eye / local_len;
    let inv_ray = 1. / select(vec3f(1e-6), ray, abs(ray) > vec3f(1e-6));
    let end = (select(lower, upper, ray > vec3f(0.)) - front) * inv_ray;
    let box_span = clamp(min(end.x, min(end.y, end.z)), 0., 2.5);
    if box_span <= 0.002 {
        return vec4f(0.);
    }

    // Clip analytically against the tight horizontal cylinder holding the flame.
    let rad = 0.77;
    let a = dot(ray.xz, ray.xz);
    var t0 = 0.;
    var t1 = box_span;
    if a > 1e-6 {
        let b = dot(front.xz, ray.xz);
        let c = dot(front.xz, front.xz) - rad * rad;
        let disc = b * b - a * c;
        if disc <= 0. {
            return vec4f(0.);
        }
        let s = sqrt(disc);
        t0 = max(0., (-b - s) / a);
        t1 = min(box_span, (-b + s) / a);
        if t1 <= t0 + 0.002 {
            return vec4f(0.);
        }
    } else if dot(front.xz, front.xz) > rad * rad {
        return vec4f(0.);
    }

    let span = t1 - t0;
    let stride = span / f32(steps);
    let local_to_world = eye_dist / local_len;
    let jitter = fire_ign(frag_xy, frame);
    let time = clock * 1.24;

    // Room draft + unsteady buoyant lean that whips flames across neighbouring cells.
    let gust = vec2f(
        0.22 * sin(time * 1.95 + world_front.z * 0.82) + 0.11 * sin(time * 4.6 + world_front.x * 1.5),
        0.18 * cos(time * 1.55 + world_front.x * 0.82) + 0.09 * cos(time * 3.9 - world_front.z * 1.4),
    );
    let soot_light = room_lamp * 0.12 + vec3f(0.012, 0.011, 0.015) * (0.25 + 0.75 * ambient);

    var intensity = vec3f(0.);
    var through = 1.;
    for (var i = 0; i < steps; i++) {
        let t = t0 + (f32(i) + jitter) * stride;
        let p = front + ray * t;
        let y = p.y;
        let v_fade = smoothstep(0.0, 0.042, y) * (1. - smoothstep(1.26, 1.66, y));
        if v_fade < 0.003 {
            continue;
        }
        let h = clamp(y / 1.56, 0., 1.);
        let q = p.xz - gust * (0.22 * h + 0.36 * h * h);
        let taper = mix(0.74, 0.30, pow(h, 0.85));
        let q_len = length(q);
        // Reject samples outside the tapered flame cone before touching 3D noise.
        if q_len > taper + 0.24 {
            continue;
        }

        // World-space vertically stretched 2-octave rotated curl fuses neighbouring
        // cells into thin licking sheets at half the ALU cost.
        let wp = world_front + world_ray * (t * local_to_world);
        let c0 = vec3f(wp.x * 3.4, wp.y * 1.65 - time * 3.45, wp.z * 3.4);
        let n0 = ember_noise(c0);
        let ang = n0 * 6.283185;
        let warp = vec2f(cos(ang), sin(ang)) * (0.16 + 0.28 * h);

        let c1 = FIRE_ROT * vec3f(wp.x * 7.2, wp.y * 3.1 - time * 5.7, wp.z * 7.2)
            + vec3f(warp.x * 1.9, (n0 - 0.5) * 1.4, warp.y * 1.9);
        let n1 = ember_noise(c1);

        // Sharp folded flame ribbons (reaction sheet peaks along zero-crossings).
        let ridge0 = 1. - abs(2. * n0 - 1.);
        let ridge1 = 1. - abs(2. * n1 - 1.);
        let silk = 0.68 * ridge1 * ridge1 + 0.32 * ridge0 * ridge0;

        // Heavily noise-broken radial footprint so the carpet root is jagged
        // ribbons rather than a row of smooth circular bulbs.
        let radial = length(q + warp * 0.92 + vec2f(n1 - 0.5, n0 - 0.5) * 0.14);
        let env = 1. - smoothstep(0.05, taper, radial);

        // Jagged licking base + thin rising sheets + detached torn-off tips.
        let base_break = smoothstep(0.24, 0.72, 0.48 * n0 + 0.32 * n1 + 0.26 * ridge1);
        let root_ribbon = (1. - smoothstep(0.03, 0.25, h)) * env * base_break;
        let main_sheet = (0.34 * n1 + 0.58 * silk + 0.20 * n0) * env * (1.16 - 0.94 * h);
        let torn_tip = smoothstep(0.54, 0.80, 0.48 * n1 + 0.36 * n0 + 0.38 * silk - 0.42 * radial)
            * smoothstep(0.28, 0.56, h)
            * (1. - smoothstep(0.72, 0.98, h));

        let fuel = max(root_ribbon * 0.86 + main_sheet, torn_tip * 0.90) - 0.23;
        let flame_mask = smoothstep(0.01, 0.25, fuel) * v_fade;

        // Temperature: white-hot only in dense interior sheet roots (never pinpoints
        // on weak dying edge embers), rich orange-gold tongues, deep crimson tips.
        let root_hot = (1. - smoothstep(0.02, 0.23, h))
            * smoothstep(0.32, 0.84, silk)
            * smoothstep(0.12, 0.38, fuel)
            * env;
        let temp = saturate(
            0.24
                + fuel * 0.82
                + 0.36 * root_hot
                + 0.26 * silk * (1. - 0.55 * h)
                - 0.46 * h
        );

        // Faint blue lean-fuel pyrolysis lip hugging the lowest carpet edge.
        let blue_lip = (1. - smoothstep(0.012, 0.08, y))
            * smoothstep(0.02, 0.18, fuel)
            * (1. - smoothstep(0.32, 0.62, temp));

        // Wispy black carbon soot detaching off the cooling upper tips.
        let soot_mask = smoothstep(0.40, 0.82, h)
            * (1. - smoothstep(0.06, mix(0.66, 0.42, h), radial))
            * smoothstep(0.34, 0.72, 0.50 * n0 + 0.50 * n1)
            * (1. - smoothstep(0.06, 0.28, flame_mask))
            * (1. - smoothstep(1.34, 1.66, y));

        // Translucent glowing gas: thin enough for inner hot sheets to shine through.
        let flame_sigma = flame_mask * (4.1 + 4.8 * silk);
        let soot_sigma = soot_mask * 4.4;
        let sigma = flame_sigma + soot_sigma;
        if sigma <= 0.004 {
            continue;
        }

        let op = 1. - exp(-sigma * stride);
        let emit = fire_blackbody(temp) * (0.72 + 0.62 * silk)
            + vec3f(0.06, 0.22, 1.45) * blue_lip;
        let under_glow = vec3f(0.85, 0.14, 0.012) * (1. - smoothstep(0.38, 0.92, h)) * (0.30 + 0.70 * n1);
        let soot_col = vec3f(0.010, 0.009, 0.011) + soot_light * (0.38 + 0.62 * n1) + under_glow * 0.28;
        let col = (flame_sigma * emit + soot_sigma * soot_col) / sigma;

        intensity += through * op * col;
        through *= 1. - op;
        if through < 0.025 {
            break;
        }
    }
    let alpha = 1. - through;
    return vec4f(intensity / max(0.002, alpha), alpha);
}

fn march_flame(front: vec3f, towards_eye: vec3f, clock: f32, identity: vec3f, steps: i32) -> vec4f {
    return march_flame_ex(
        front,
        towards_eye,
        front + identity,
        -normalize(towards_eye),
        1.0,
        clock,
        ember_hash(identity),
        front.xy * 512.,
        0.,
        vec3f(0.25, 0.18, 0.12),
        1.0,
        steps,
    );
}

// Gentle independent sway and height breathing for everyday candle flames.
fn candle_flame_motion(p: vec3f, q_in: vec3f, uv: vec2f, t: f32) -> vec3f {
    var q = q_in;
    let cell = floor(p.xz * 4.5 + 0.5);
    let phase = fract(sin(dot(cell, vec2f(127.1, 311.7))) * 43758.5453) * 6.283185;
    let flex = uv.y * uv.y;
    let sway_x = sin(4.1 * t + phase) + 0.42 * sin(9.3 * t + phase * 1.7) + 0.18 * sin(16.7 * t + phase * 2.9);
    let sway_z = cos(3.5 * t + phase * 1.3) + 0.36 * sin(8.6 * t + phase * 2.1);
    let breathe = 0.60 * sin(5.2 * t + phase * 0.8) + 0.40 * cos(11.1 * t + phase * 1.5);
    q.x += 0.0036 * flex * sway_x;
    q.z += 0.0026 * flex * sway_z;
    q.y += 0.0028 * uv.y * breathe;
    return q;
}

// Soft translucent paraffin/beeswax flame: dark inner vapor/wick cone, delicate
// blue root collar, and warm golden-amber mantle that never clips flat white.
fn candle_flame_shade(p: vec3f, uv: vec2f, n: vec3f, view: vec3f, facing: f32, t: f32) -> vec4f {
    let h = uv.y;
    let cell = floor(p.xz * 4.5 + 0.5);
    let phase = fract(sin(dot(cell, vec2f(127.1, 311.7))) * 43758.5453) * 6.283185;
    let pulse = 0.94 + 0.045 * sin(6.8 * t + phase) + 0.025 * sin(14.3 * t + phase * 2.3);

    // Dark hollow pyrolysis cone around and just above the charred wick.
    let dark_zone = smoothstep(0.03, 0.14, h)
        * (1. - smoothstep(0.24, 0.46, h))
        * pow(facing, 1.30);

    // Restrained cobalt-blue root collar tucked right along the lowest cup rim.
    let blue_band = smoothstep(0.01, 0.075, h) * (1. - smoothstep(0.11, 0.25, h));
    let blue_shell = blue_band * (0.20 + 0.80 * pow(1. - facing, 0.85) * smoothstep(0.05, 0.42, facing));
    let blue_col = vec3f(0.05, 0.20, 1.20) * blue_shell;

    // Warm translucent honey-amber-gold body calibrated below flat-white clip.
    let mantle = smoothstep(0.14, 0.44, h) * (1. - smoothstep(0.84, 1.0, h));
    let heart = smoothstep(0.32, 0.58, h)
        * (1. - smoothstep(0.68, 0.90, h))
        * pow(facing, 1.25);
    let tip_cool = smoothstep(0.58, 0.95, h);
    let rim_col = vec3f(1.55, 0.30, 0.014);
    let body_col = vec3f(2.38, 0.88, 0.105);
    let core_add = vec3f(0.76, 0.62, 0.24) * heart;
    var flame_col = mix(rim_col, body_col, pow(facing, 0.78) * (1. - 0.62 * tip_cool)) + core_add;
    flame_col *= 1. - 0.86 * dark_zone;

    // Soft feathered Fresnel limb so even macro close-ups dissolve cleanly into air.
    let limb = pow(smoothstep(0.05, 0.66, facing), 1.32);
    let env_v = smoothstep(0.0, 0.10, h) * (1. - smoothstep(0.80, 1.0, h));
    let vapor_tint = vec3f(0.10, 0.045, 0.022) * dark_zone * (1. - mantle);
    let rgb = (flame_col * mantle + blue_col + vapor_tint) * pulse;
    let alpha = env_v * clamp(
        0.13 * blue_shell
            + limb * mix(0.20, 0.82, mantle) * (1. - 0.66 * dark_zone)
            + 0.09 * heart,
        0.0,
        0.86,
    );
    return vec4f(rgb, alpha);
}
