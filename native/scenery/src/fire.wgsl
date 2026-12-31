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

// Physically-motivated Planckian combustion colour in linear HDR calibrated for
// Borrowed Sleep's night film response (steepen + AgX shoulder) so the flame
// shows deep orange tongues, yellow body, and near-white only in thin hot veins.
fn fire_blackbody(temp: f32) -> vec3f {
    let t = saturate(temp);
    let c0 = vec3f(0.24, 0.006, 0.0002);
    let c1 = vec3f(1.04, 0.088, 0.0020);
    let c2 = vec3f(2.08, 0.47, 0.017);
    let c3 = vec3f(3.15, 1.36, 0.13);
    let c4 = vec3f(4.45, 2.80, 0.92);
    var c = mix(c0, c1, smoothstep(0.0, 0.28, t));
    c = mix(c, c2, smoothstep(0.24, 0.58, t));
    c = mix(c, c3, smoothstep(0.54, 0.84, t));
    c = mix(c, c4, smoothstep(0.80, 1.00, t));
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

    // Clip analytically against the tight horizontal cylinder and vertical slab holding the flame.
    let rad = 0.66;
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
    } else if dot(front.xz, front.xz) > rad * rad {
        return vec4f(0.);
    }
    if abs(ray.y) > 1e-5 {
        let ty0 = (0.0 - front.y) / ray.y;
        let ty1 = (1.65 - front.y) / ray.y;
        t0 = max(t0, min(ty0, ty1));
        t1 = min(t1, max(ty0, ty1));
    } else if front.y < 0.0 || front.y > 1.65 {
        return vec4f(0.);
    }
    if t1 <= t0 + 0.002 {
        return vec4f(0.);
    }

    let march_steps = min(steps, 6);
    let span = t1 - t0;
    let stride = span / f32(march_steps);
    let local_to_world = eye_dist / local_len;
    let jitter = fire_ign(frag_xy, frame);
    let time = clock * 1.24;

    // Room draft + unsteady buoyant lean aligned with the rising smoke column.
    let gust = vec2f(
        -0.14 + 0.20 * sin(time * 1.95 + world_front.z * 0.82) + 0.10 * sin(time * 4.6 + world_front.x * 1.5),
        -0.18 + 0.16 * cos(time * 1.55 + world_front.x * 0.82) + 0.08 * cos(time * 3.9 - world_front.z * 1.4),
    );
    let soot_light = room_lamp * 0.12 + vec3f(0.012, 0.011, 0.015) * (0.25 + 0.75 * ambient);

    var intensity = vec3f(0.);
    var through = 1.;
    for (var i = 0; i < march_steps; i++) {
        let t = t0 + (f32(i) + jitter) * stride;
        let p = front + ray * t;
        let y = p.y;
        // Soft wispy lift off the carpet pile (no hard white cut-out edge on the floor).
        let v_fade = smoothstep(0.0, 0.10, y) * (1. - smoothstep(1.20, 1.65, y));
        if v_fade < 0.003 {
            continue;
        }
        let h = clamp(y / 1.54, 0., 1.);
        let q = p.xz - gust * (0.20 * h + 0.34 * h * h);
        let taper = mix(0.64, 0.25, pow(max(h, 1e-4), 0.80));
        let q_len = length(q);
        // Reject samples outside the tapered flame cone before touching 3D noise.
        if q_len > taper + 0.15 {
            continue;
        }

        // World-space vertically stretched 2-octave rotated curl fuses neighbouring
        // cells into distinct licking tongues with real dark gaps between them.
        let wp = world_front + world_ray * (t * local_to_world);
        let c0 = vec3f(wp.x * 3.8, wp.y * 1.50 - time * 3.45, wp.z * 3.8);
        let n0 = ember_noise(c0);
        let ang = n0 * 6.283185;
        let warp = vec2f(cos(ang), sin(ang)) * (0.15 + 0.26 * h);

        let c1 = FIRE_ROT * vec3f(wp.x * 7.8, wp.y * 3.0 - time * 5.7, wp.z * 7.8)
            + vec3f(warp.x * 1.9, (n0 - 0.5) * 1.4, warp.y * 1.9);
        let n1 = ember_noise(c1);

        // Sharp folded flame ribbons (reaction sheet peaks along zero-crossings).
        let ridge0 = 1. - abs(2. * n0 - 1.);
        let ridge1 = 1. - abs(2. * n1 - 1.);
        let silk = 0.72 * ridge1 * ridge1 + 0.28 * ridge0 * ridge0;

        // Carve genuine gaps between flame tongues all the way down to the carpet
        // so charred black wool and glowing ember rims show through the base.
        let tongue_gap = smoothstep(0.24, 0.66, 0.54 * n0 + 0.46 * n1);
        let radial = length(q + warp * 0.84 + vec2f(n1 - 0.5, n0 - 0.5) * 0.13);
        let env = 1. - smoothstep(0.04, taper, radial);

        // Thin broken pile-level ignition + tall folded orange-yellow tongues + torn tips.
        let root_ribbon = (1. - smoothstep(0.02, 0.24, h))
            * env
            * smoothstep(0.28, 0.70, 0.50 * n0 + 0.50 * ridge1)
            * tongue_gap;
        let main_sheet = (0.30 * n1 + 0.64 * silk + 0.20 * n0)
            * env
            * (1.18 - 0.94 * h)
            * (0.32 + 0.68 * tongue_gap);
        let torn_tip = smoothstep(0.50, 0.78, 0.50 * n1 + 0.34 * n0 + 0.40 * silk - 0.42 * radial)
            * smoothstep(0.26, 0.56, h)
            * (1. - smoothstep(0.72, 0.98, h));

        let fuel = max(root_ribbon * 0.80 + main_sheet, torn_tip * 0.92) - 0.23;
        let flame_mask = smoothstep(0.01, 0.24, fuel) * v_fade;

        // Temperature: thin blue-orange pyrolysis at the pile, deep orange tongues,
        // yellow body, and near-white ONLY along thin folded hot sheets above the root.
        let hot_vein = pow(max(silk, 1e-4), 3.2)
            * smoothstep(0.11, 0.24, h)
            * (1. - smoothstep(0.36, 0.58, h))
            * smoothstep(0.20, 0.48, fuel)
            * env;
        let base_cool = smoothstep(0.0, 0.16, h);
        let temp = saturate(
            0.14
                + fuel * 0.66 * (0.72 + 0.28 * base_cool)
                + 0.44 * hot_vein
                + 0.16 * silk * (1. - 0.52 * h)
                - 0.44 * h
        );

        // Clean cyan-blue pyrolysis lip strictly at the lowest carpet pile:
        // balanced G/B ratio avoids purple/lavender when blended with orange body.
        let blue_lip = (1. - smoothstep(0.012, 0.088, y))
            * smoothstep(0.01, 0.16, fuel)
            * (1. - smoothstep(0.22, 0.44, temp));

        // Wispy black carbon soot detaching off the cooling upper tips.
        let soot_mask = smoothstep(0.42, 0.84, h)
            * (1. - smoothstep(0.05, mix(0.56, 0.36, h), radial))
            * smoothstep(0.36, 0.74, 0.50 * n0 + 0.50 * n1)
            * (1. - smoothstep(0.05, 0.24, flame_mask))
            * (1. - smoothstep(1.30, 1.66, y));

        // Translucent layered gas: rich luminous tongues with open gaps at the pile.
        let base_thin = mix(0.48, 1.0, smoothstep(0.0, 0.18, y));
        let flame_sigma = flame_mask * (2.85 + 3.85 * silk) * base_thin;
        let soot_sigma = soot_mask * 3.8;
        let sigma = flame_sigma + soot_sigma;
        if sigma <= 0.004 {
            continue;
        }

        let op = 1. - exp(-sigma * stride);
        let bb = fire_blackbody(temp) * (0.68 + 0.46 * silk);
        let emit = mix(bb, vec3f(0.07, 0.50, 0.84), blue_lip * 0.48);
        let under_glow = vec3f(0.52, 0.09, 0.008) * (1. - smoothstep(0.38, 0.92, h)) * (0.30 + 0.70 * n1);
        let soot_col = vec3f(0.008, 0.007, 0.009) + soot_light * (0.34 + 0.66 * n1) + under_glow * 0.24;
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
