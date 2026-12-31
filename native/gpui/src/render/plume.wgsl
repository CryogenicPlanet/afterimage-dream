// Volumetric smoke, carpet scorch, and blast detonation shaders.
// All raymarched and sliced volumes use temporally jittered IGN so low step
// counts resolve cleanly through the temporal pass without card banding.

fn scorchVertex(
    pos: vec3f,
    normal: vec3f,
    uv: vec2f,
    m: mat4x4f,
    tint: vec4f,
    params: vec4f,
    motion: vec4f,
) -> Varying {
    // Hardware-clip non-top faces of Shape::Block so carpet scorch rasterizes
    // only its top surface while drawing in the Block pass before flames.
    if normal.y < 0.5 {
        return Varying(
            vec4f(0., 0., 2., 1.),
            vec3f(0.),
            vec3f(0., 1., 0.),
            uv,
            tint,
            params,
            vec3f(0.),
            0.,
            vec3f(0.),
        );
    }
    let p = bendPoint((m * vec4f(pos.x, 0.5, pos.z, 1.)).xyz);
    // Pack 4 corner burn values into v.tint and 4 corner heat values into (v.local, v.satin).
    let corners_burn = vec4f(tint.xyz, params.x);
    return Varying(
        f.vp * vec4f(p, 1.),
        p,
        vec3f(0., 1., 0.),
        uv,
        corners_burn,
        params,
        motion.xyz,
        motion.w,
        p,
    );
}

fn scorchPixel(v: Varying, dp: vec3f, dq: vec3f) -> vec4f {
    let u = v.uv.x;
    let w = v.uv.y;
    let b_raw = mix(mix(v.tint.x, v.tint.y, u), mix(v.tint.z, v.tint.w, u), w);
    let m_raw = mix(mix(v.local.x, v.local.y, u), mix(v.local.z, v.satin, u), w);
    let h_raw = max(m_raw, 0.);
    let wet_corner = max(-m_raw, 0.);
    let wet = select(v.params.y, wet_corner, m_raw < 0.);
    if b_raw <= 0.001 && h_raw <= 0.001 && wet <= 0.005 {
        discard;
    }

    let pixel = max(length(dp), length(dq));
    let xz = v.p.xz;
    let m0 = fibres(xz * 3.1 + vec2f(4.7, 1.9));
    let m1 = fibres(xz * 10.8 + m0 * 1.45);
    let m2 = mix(fibres(xz * 34.0 + m1 * 1.65), 0.5, smoothstep(0.008, 0.032, pixel));
    let m3 = mix(fibres(xz * 78.0), 0.5, smoothstep(0.003, 0.014, pixel));

    // Seamless damp carpet darken when soaked with water.
    if wet > 0.02 && b_raw < 0.04 && h_raw < 0.02 {
        let damp = smoothstep(0.02, 0.45, wet + 0.22 * (m0 - 0.5) * smoothstep(0.0, 0.2, wet));
        if damp < 0.005 {
            discard;
        }
        return vec4f(vec3f(0.012, 0.008, 0.014), damp * 0.46);
    }

    // Perturb bilinear burn and heat smoothly using world-space carpet grain
    // so adjacent tiles merge into one organic jagged char and ember line.
    // Preheated pile (h_raw > 0) chars dark immediately ahead of active flames
    // while permanent fuel loss (b_raw) keeps the black burn after extinguishment.
    let warp = 0.28 * (m0 - 0.5) + 0.18 * (m1 - 0.5) + 0.09 * (m2 - 0.5);
    let edge_fade = smoothstep(0.0, 0.16, b_raw) * (1. - 0.45 * smoothstep(0.84, 1.0, b_raw));
    let burn = saturate(b_raw + warp * edge_fade);
    let heat = saturate(h_raw + (0.22 * (m1 - 0.5) + 0.12 * (m2 - 0.5)) * smoothstep(0.0, 0.12, h_raw));
    let char_raw = max(b_raw, smoothstep(0.04, 0.62, h_raw) * 0.88);
    let char_fade = smoothstep(0.0, 0.22, char_raw) * (1. - 0.42 * smoothstep(0.82, 1.0, char_raw));
    let char_v = saturate(char_raw + warp * char_fade);

    let room = energy(volume_uv(v.p + vec3f(0., 0.10, 0.))).rgb * f.weather.x
        + vec3f(0.032, 0.028, 0.038);

    // 1. Softly feathered singed umber-soot wool halo ahead of carbonization.
    let toasted = vec3f(0.085, 0.030, 0.012) * (0.55 + 0.45 * m2) * (0.35 + 0.65 * room);
    // 2. Matte velvety black charred wool with fine carbonized pile grain.
    let char_col = vec3f(0.0042, 0.0035, 0.0041) * (0.26 + 1.10 * m2 * (0.65 + 0.55 * m3)) * (0.26 + 0.74 * room);
    // 3. Powdery grey ash collecting subtly where fuel is spent and cooling.
    let ash_noise = 0.54 * m1 + 0.34 * m2 + 0.20 * m0;
    let ash_mask = smoothstep(0.54, 0.92, burn)
        * smoothstep(0.46, 0.80, ash_noise)
        * (1. - 0.78 * smoothstep(0.22, 0.74, heat));
    let ash_col = vec3f(0.155, 0.145, 0.140) * (0.58 + 0.56 * m3) * (0.24 + 0.76 * room);

    // 4. Ragged, discontinuous glowing ember thread creeping along the active
    // scorch rim plus sparse smoldering pinholes inside the matte black wool.
    var rim_coal = 0.;
    var ember_emit = vec3f(0.);
    if heat > 0.045 {
        let t = f.eye_time.w;
        let draft = fibres(xz * 6.8 - vec2f(t * 0.72, t * 0.44)) * 0.65
            + fibres(xz * 17.5 + vec2f(t * 0.38, -t * 0.91)) * 0.35;
        let rim_band = abs(char_v - 0.34 - 0.13 * (m0 - 0.5) - 0.08 * (m1 - 0.5));
        rim_coal = (1. - smoothstep(0.006, 0.072, rim_band))
            * smoothstep(0.05, 0.28, heat)
            * smoothstep(0.32, 0.78, m2 * 0.64 + draft * 0.56);
        let bed_specks = smoothstep(0.60, 0.90, m2 * 0.52 + m3 * 0.26 + draft * 0.48)
            * smoothstep(0.32, 0.78, char_v);
        let bed_coal = smoothstep(0.26, 0.80, heat) * bed_specks * 0.42;
        let coal = rim_coal * 1.30 + bed_coal * 0.75;
        let coal_temp = saturate(0.10 + 0.46 * rim_coal + 0.26 * bed_coal + 0.14 * draft);
        ember_emit = fire_blackbody(coal_temp) * coal;
        // Flames share one bed: a low sheet licks over the pile between them.
        let sheet = smoothstep(0.35, 0.95, heat) * smoothstep(0.34, 0.80, 0.50 * draft + 0.20 * m1 + 0.30 * m2);
        ember_emit += fire_blackbody(0.10 + 0.52 * sheet) * sheet * 0.42;
    }

    // Soft smoky feather into the unburned carpet pile (no hard puddle border).
    let singe_a = smoothstep(0.02, 0.55, char_v);
    let char_a = smoothstep(0.50, 1.00, char_v);
    let surface_col = mix(mix(toasted, char_col, char_a), ash_col, ash_mask);
    let alpha = saturate(singe_a * 0.56 + char_a * 0.43 + rim_coal * 0.72);
    if alpha < 0.004 {
        discard;
    }
    return vec4f(surface_col + ember_emit, alpha);
}

// Gentle ballroom draught leaning rising smoke toward the open garden archway.
fn smoke_lean(h: f32) -> vec2f {
    return vec2f(-0.18, -0.24) * pow(max(1e-4, h), 1.12);
}

// Slice a world-locked field separately in the primary lens and every mirror.
// The mesh supplies raster coverage, not the visible boundary of the gas.
fn plumeVertex(pos: vec3f, uv: vec2f, m: mat4x4f, tint: vec4f, params: vec4f, motion: vec4f) -> Varying {
    let style = u32(params.w);
    let center = m[3].xyz;
    var q = pos;
    var p = center;
    var aspect = 0.;
    let forward = vec3f(f.vp[0].w, f.vp[1].w, f.vp[2].w);
    let right = normalize(f.inv[0].xyz);
    let up = normalize(f.inv[1].xyz);
    if style == 185u {
        aspect = motion.w;
        if aspect < -0.5 {
            // Raymarched fire smoke column (-1), flat ceiling smoke sheet (-2),
            // convective heat shimmer (-3), or under-coach steam (-4).
            var radii = max(abs(m[0].xyz), vec3f(0.05));
            var vol_c = motion.xyz;
            if aspect > -1.5 {
                // Stretch rising puffs into a continuous draught-leaning column.
                let h_col = max(0., vol_c.y - center.y);
                let lean = smoke_lean(h_col);
                vol_c = vec3f(center.x + lean.x, vol_c.y, center.z + lean.y);
                radii = vec3f(max(0.46, radii.x * 0.74), radii.y * 1.24, max(0.46, radii.z * 0.74));
            } else if aspect > -2.5 {
                // Press the ceiling layer flat against the ballroom coffers (y ≈ 7.66 m).
                let lean = smoke_lean(max(0., 7.28 - center.y));
                vol_c = vec3f(center.x + lean.x, 7.28, center.z + lean.y);
                radii = vec3f(radii.x * 1.32, min(radii.y, 0.56), radii.z * 1.32);
            }
            let to_c = vol_c - f.eye_time.xyz;
            let dist = length(to_c);
            let view_dir = select(forward, to_c / max(dist, 0.0001), dist > 0.0001);
            let rx = length(radii * right);
            let ry = length(radii * up);
            let rz = length(radii * view_dir);
            let corner = uv * 2. - 1.;
            if dist <= rz + 0.18 {
                let near_d = 0.16;
                let span = near_d * 2.6;
                p = f.eye_time.xyz + forward * near_d + (right * corner.x + up * corner.y) * span;
            } else {
                let front_d = max(0.14, dist - rz * 0.96);
                let persp = (front_d / max(0.12, dist - rz * 0.65)) * 1.18;
                let quad_c = vol_c - view_dir * (dist - front_d);
                p = quad_c + right * (corner.x * rx * persp) + up * (corner.y * ry * persp);
            }
            return Varying(f.vp * vec4f(p, 1.), p, radii, uv, tint, params, center, aspect, vol_c);
        }
        let z = params.y;
        let corner = (uv * 2. - 1.) * sqrt(1. - z * z);
        if aspect > 0. {
            // Slice the ellipsoid in camera depth, including in a mirror.
            // Its short axis stays aligned to the impact normal.
            let n = m[1].xyz;
            let toCenter = motion.xyz - f.eye_time.xyz;
            let ray = select(forward, toCenter * inverseSqrt(max(dot(toCenter, toCenter), 0.000001)), dot(toCenter, toCenter) > 0.000001);
            let axis = normalize(ray + (1. / aspect - 1.) * n * dot(n, ray));
            let u = normalize(cross(axis, select(up, right, abs(dot(axis, up)) > 0.95)));
            let v = cross(u, axis);
            q = u * corner.x + v * corner.y + axis * z;
            p = motion.xyz + m[0].x * (q + (aspect - 1.) * n * dot(n, q));
        } else {
            q = right * corner.x + up * corner.y + forward * z;
            p = motion.xyz + m[0].x * q;
        }
    } else if style == 187u && params.z < 0. {
        p = bendPoint((m * vec4f(pos, 1.)).xyz);
    } else if style == 187u {
        // Shared corner noise keeps adjacent facets closed. Split a thicker
        // heel from a thin sheared edge; every eight-corner hull is distinct.
        let salt = motion.w * 38.;
        let chip = vec3f(ember_hash(pos + salt), ember_hash(pos + salt + 9.), ember_hash(pos + salt + 16.));
        let slope = select(pos.x, -pos.x, motion.w > 0.5);
        q.x = pos.x * (0.42 + 0.62 * chip.x) + 0.18 * pos.y + 0.18 * pos.z;
        q.z = pos.z * (0.48 + 0.56 * chip.z) * (0.86 + 0.74 * slope) + pos.x * (motion.w - 0.5) * 0.54;
        q.y = select(-0.5, -0.5 + (0.47 + 0.5 * chip.y) * (0.88 - 0.79 * slope), pos.y > 0.);
        p = (m * vec4f(q, 1.)).xyz;
    } else if style == 189u {
        p = (m * vec4f(pos, 1.)).xyz;
    } else {
        let axis = m[0].xyz;
        let offset = f.eye_time.xyz - center;
        let view = select(-forward, offset * inverseSqrt(max(dot(offset, offset), 0.000001)), dot(offset, offset) > 0.000001);
        let across = cross(axis, view);
        let tangent = select(right, across * inverseSqrt(max(dot(across, across), 0.00000001)), dot(across, across) > 0.00000001);
        let pixels = 2. * max(0.05, dot(center - f.eye_time.xyz, forward)) / (f.screen.y * f.screen.z);
        let width = max(2.6 * pixels, m[2].z);
        let along = axis + cross(view, tangent) * width;
        p = center + along * (uv.x - 0.5) + tangent * (uv.y - 0.5) * width;
    }
    return Varying(f.vp * vec4f(p, 1.), p, forward, uv, tint, params, q, aspect, motion.xyz);
}

// Raymarched fire smoke column (-1), ceiling smoke blanket (-2), and convective
// heat shimmer wisps (-3). Lit from below by the fire and around by room lamps.
fn fireSmoke(v: Varying) -> vec4f {
    let radii = v.n;
    let center = v.intrinsic;
    let fire_pos = v.local;
    let mode = v.satin;
    let ro = f.eye_time.xyz;
    let to_p = v.p - ro;
    let to_len = length(to_p);
    if to_len <= 1e-5 {
        discard;
    }
    let rd = to_p / to_len;

    // Analytical ray-ellipsoid intersection.
    let inv_r = 1. / radii;
    let o = (ro - center) * inv_r;
    let d = rd * inv_r;
    let a = dot(d, d);
    let b = dot(o, d);
    let c = dot(o, o) - 1.0;
    let disc = b * b - a * c;
    if disc <= 0. {
        discard;
    }
    let sq = sqrt(disc);
    var t0 = max(0.06, (-b - sq) / a);
    var t1 = (-b + sq) / a;
    if t1 <= t0 + 0.01 {
        discard;
    }

    let seed = v.tint.x * vec3f(23.7, 13.1, 41.3);
    let fire_power = v.tint.y;
    let dens_scale = v.tint.z;
    let opacity_cap = v.tint.a;
    let dist = length(center - ro);

    // Soft volumetric steam rising strictly from beneath the railway coach
    // between the platform coping and bogie wheels, lit by moonlight and lamps.
    if mode < -3.5 {
        let steps = select(3, 4, f.scene.z < 0.5 && ultra_tier() && dist < 16.);
        let dt = (t1 - t0) / f32(steps);
        let jitter = fire_ign(v.clip.xy, f.jitter.w);
        let time = f.eye_time.w;
        let lamp_a = energy(volume_uv(ro + rd * t0 + vec3f(-0.22, 0.28, 0.))).rgb * f.weather.x;
        let lamp_b = energy(volume_uv(ro + rd * t1 + vec3f(-0.22, 0.28, 0.))).rgb * f.weather.x;
        let moon_air = vault(vec3f(-0.35, 0.65, 0.15)) * 0.62 + vec3f(0.14, 0.19, 0.28) * (0.38 + 0.62 * f.air.x);
        var light_acc = vec3f(0.);
        var through = 1.;
        for (var i = 0; i < steps; i++) {
            let frac = (f32(i) + jitter) / f32(steps);
            let t = t0 + frac * (t1 - t0);
            let wp = ro + rd * t;
            // Confine strictly to the dark under-coach trench between coping and wheels.
            if wp.y < -0.32 || wp.y > 0.36 || wp.x < 2.16 || wp.x > 2.98 {
                continue;
            }
            if wp.x < 2.30 && wp.y < 0.015 {
                continue;
            }
            let u = (wp - center) * inv_r;
            let r2 = dot(u, u);
            if r2 >= 0.90 {
                continue;
            }
            let flow = wp * vec3f(4.4, 4.2, 2.6) + vec3f(time * 0.28, -time * 0.58, time * 0.12) + seed * 0.25;
            let n0 = ember_noise(flow);
            let n1 = ember_noise(FIRE_ROT * (flow * 2.15) + vec3f(n0, 1. - n0, n0 - 0.5) * 1.15);
            let puff = 0.58 * n0 + 0.42 * n1;
            let env = 1. - smoothstep(0.08, 0.88, sqrt(r2) - 0.36 * (puff - 0.48));
            let top_fade = 1. - smoothstep(0.14, 0.35, wp.y);
            let d_local = smoothstep(0.36, 0.78, puff) * env * top_fade;
            let sigma = d_local * dens_scale;
            if sigma <= 0.004 {
                continue;
            }
            let op = 1. - exp(-sigma * dt);
            let powder = 0.48 + 0.52 * (1. - exp(-d_local * 2.4));
            let top_lit = saturate(0.38 + 0.42 * u.y + 0.35 * (n1 - n0));
            let room_l = mix(lamp_a, lamp_b, frac);
            let col = (moon_air * (0.75 + 0.55 * top_lit) + room_l * (0.28 + 0.52 * top_lit) * fire_power) * powder;
            light_acc += through * op * col;
            through *= (1. - op);
            if through < 0.06 {
                break;
            }
        }
        let a_out = clamp(1. - through, 0., opacity_cap);
        if a_out < 0.004 {
            discard;
        }
        return vec4f(light_acc / max(0.004, a_out), a_out);
    }

    // Convective heat shimmer wisps above the active flame front.
    if mode < -2.5 {
        let steps = 3;
        let dt = (t1 - t0) / f32(steps);
        let jitter = fire_ign(v.clip.xy, f.jitter.w);
        let time = f.eye_time.w;
        var acc = vec3f(0.);
        var alpha_acc = 0.;
        for (var i = 0; i < steps; i++) {
            let t = t0 + (f32(i) + jitter) * dt;
            let wp = ro + rd * t;
            let u = (wp - center) * inv_r;
            let r2 = dot(u, u);
            if r2 >= 0.88 {
                continue;
            }
            let env = (1. - smoothstep(0.18, 0.88, r2)) * smoothstep(-0.85, -0.20, u.y) * (1. - smoothstep(0.35, 0.92, u.y));
            let sc = vec3f(wp.x * 7.2, wp.y * 4.4 - time * 5.8, wp.z * 7.2) + seed;
            let n0 = ember_noise(sc);
            let ripple = 0.5 + 0.5 * sin(sc.x * 3.1 + sc.z * 2.7 + n0 * 7.5 - time * 6.2);
            let caustic = pow(saturate(1. - abs(2. * ripple - 1.)), 4.0) * smoothstep(0.30, 0.78, n0);
            let height_fade = exp(-max(0., wp.y - fire_pos.y) * 0.95);
            let w = env * caustic * height_fade * dt * 0.48;
            let col = vec3f(1.05, 0.42, 0.14) * fire_power * 0.28 + vec3f(0.24, 0.22, 0.26) * f.weather.x * 0.25;
            acc += (1. - alpha_acc) * w * col;
            alpha_acc += (1. - alpha_acc) * w * 0.32;
        }
        let a_out = clamp(alpha_acc * opacity_cap, 0., 0.18);
        if a_out < 0.002 {
            discard;
        }
        return vec4f(acc / max(0.002, a_out), a_out);
    }

    let is_ceiling = mode < -1.5;
    if is_ceiling {
        // Analytically clip the ray to the thin ceiling smoke slab [6.72, 7.66] m.
        if abs(rd.y) > 1e-5 {
            let ty0 = (6.72 - ro.y) / rd.y;
            let ty1 = (7.66 - ro.y) / rd.y;
            t0 = max(t0, min(ty0, ty1));
            t1 = min(t1, max(ty0, ty1));
        } else if ro.y < 6.72 || ro.y > 7.66 {
            discard;
        }
        if t1 <= t0 + 0.01 {
            discard;
        }
    }
    let steps = select(
        3,
        select(3, 4, !is_ceiling && ultra_tier() && dist < 15.),
        f.scene.z < 0.5,
    );
    let dt = (t1 - t0) / f32(steps);
    let jitter = fire_ign(v.clip.xy, f.jitter.w);
    let time = f.eye_time.w;

    // Sample the room's baked lamp field at entry and exit of the volume so
    // chandeliers and sconces naturally light upper and outer smoke curls.
    let lamp_a = energy(volume_uv(ro + rd * t0)).rgb * f.weather.x;
    let lamp_b = energy(volume_uv(ro + rd * t1)).rgb * f.weather.x;
    let dusk_fill = vec3f(0.042, 0.052, 0.088) * (0.28 + 0.72 * f.air.x);

    var light_acc = vec3f(0.);
    var through = 1.;
    for (var i = 0; i < steps; i++) {
        let frac = (f32(i) + jitter) / f32(steps);
        let t = t0 + frac * (t1 - t0);
        let wp = ro + rd * t;
        // Clip cleanly at floor, ceiling, and ballroom interior walls before touching noise.
        if wp.y < 0.04 || wp.y > 7.66 || abs(wp.x) > 10.2 || wp.z < -7.45 || wp.z > 8.55 {
            continue;
        }
        let u = (wp - center) * inv_r;
        let r2 = dot(u, u);
        if r2 >= 0.90 || (is_ceiling && u.y < -0.84) {
            continue;
        }

        var d_local = 0.;
        var billow_top = 0.5;
        var billow_bot = 0.5;
        var thin_edge = 0.5;
        if is_ceiling {
            // Thin stratified gravity-current smoke spreading flat along the ceiling.
            let ceil_d = max(0., 7.66 - wp.y);
            if ceil_d > 0.96 {
                continue;
            }
            let imp_xz = fire_pos.xz + smoke_lean(max(0., 7.28 - fire_pos.y));
            let rel_xz = wp.xz - imp_xz;
            let radial = length(rel_xz) / max(1.8, radii.x * 0.94);
            if radial >= 0.98 {
                continue;
            }
            let out_dir = rel_xz / max(0.08, length(rel_xz));
            let spread_p = vec3f(
                wp.x * 0.78 - out_dir.x * time * 0.28,
                wp.y * 1.65 - time * 0.14,
                wp.z * 0.78 - out_dir.y * time * 0.28,
            ) + seed * 0.25;
            let n0 = ember_noise(spread_p);
            let n1 = ember_noise(FIRE_ROT * (spread_p * 2.65) + vec3f(n0 * 1.45, n0 * 0.80, -n0 * 1.35));
            let wisp = fibres(wp.xz * 2.65 - out_dir * time * 0.50 + vec2f(n0, n1) * 1.95);
            let puffs = 0.40 * n0 + 0.34 * n1 + 0.26 * wisp;
            let sheet = exp(-ceil_d * 2.35)
                * smoothstep(0.01, 0.08, ceil_d)
                * (1. - smoothstep(0.32, 0.92, ceil_d - 0.34 * (puffs - 0.5)));
            let disk = 1. - smoothstep(0.14, 0.96, radial + 0.42 * (puffs - 0.5));
            d_local = smoothstep(0.28, 0.68, puffs) * sheet * disk * 1.32;
            billow_top = saturate(0.24 + 0.52 * (n1 - n0) + 0.32 * (1. - ceil_d) + 0.20 * wisp);
            billow_bot = saturate(0.46 + 0.48 * (n0 - n1) + 0.24 * ceil_d);
            thin_edge = 1. - smoothstep(0.10, 0.52, d_local);
        } else {
            // Tall continuous turbulent smoke column leaning with the room draught.
            let h_col = max(0., wp.y - fire_pos.y);
            let meander = vec2f(
                sin(h_col * 0.95 - time * 1.25 + seed.x),
                cos(h_col * 0.80 - time * 1.00 + seed.z),
            ) * (0.08 + 0.055 * h_col);
            let axis_xz = fire_pos.xz + smoke_lean(h_col) + meander;
            let col_r = 0.22 + 0.18 * h_col;
            let off_xz = wp.xz - axis_xz;
            if length(off_xz) > col_r * 1.70 {
                continue;
            }

            let flow = wp * vec3f(2.15, 1.25, 2.15)
                - vec3f(-0.28 * time, 1.78 * time, -0.36 * time)
                + seed * 0.3;
            let n0 = ember_noise(flow);
            let n1 = ember_noise(FIRE_ROT * (flow * 2.75) + vec3f(n0, 1. - n0, n0 - 0.5) * 1.65);
            let wisp = fibres(vec2f(wp.x * 1.35 + wp.z * 0.95, wp.y * 1.85 - time * 2.55) * 3.4 + vec2f(n0, n1) * 2.35);
            let ridge = 1. - abs(2. * n1 - 1.);
            let billow = 0.36 * n0 + 0.28 * n1 + 0.16 * ridge + 0.20 * wisp;

            let radial_col = length(off_xz + vec2f(n0 - 0.5, n1 - 0.5) * (0.28 + 0.18 * h_col)) / col_r;
            let col_env = 1. - smoothstep(0.14, 1.12, radial_col - 0.66 * (billow - 0.48));
            let box_fade = (1. - smoothstep(0.58, 0.98, abs(u.y)))
                * (1. - smoothstep(0.68, 0.98, length(u.xz)));
            let base_soft = smoothstep(0.28, 0.90, h_col);
            let ceil_blend = 1. - smoothstep(6.85, 7.62, wp.y);
            d_local = smoothstep(0.34, 0.70, billow) * col_env * box_fade * base_soft * ceil_blend * 0.85;
            billow_top = saturate(0.24 + 0.36 * u.y + 0.58 * (n1 - n0) + 0.24 * wisp);
            billow_bot = saturate(0.44 - 0.38 * u.y + 0.52 * (n0 - n1));
            thin_edge = 1. - smoothstep(0.10, 0.50, d_local);
        }

        let sigma = d_local * dens_scale;
        if sigma <= 0.004 {
            continue;
        }
        let op = 1. - exp(-sigma * dt);

        // Dual lighting with Beer-powder self-shadowing:
        // 1) Warm firelight from below catches the under-bellies of rising rolls.
        let to_fire = fire_pos - wp;
        let df2 = dot(to_fire, to_fire);
        let powder = 1. - exp(-d_local * 2.8);
        let fire_scatter = vec3f(1.20, 0.22, 0.022)
            * (fire_power * billow_bot * exp(-d_local * 1.35) * (0.40 + 0.60 * powder) / (0.45 + df2 * 0.42));

        // 2) Chandeliers and sconces illuminate outer curling wisps while
        // carbon-rich smoke interiors stay deeply dark and cast real darkness.
        let room_l = mix(lamp_a, lamp_b, frac) + dusk_fill;
        let self_shadow = exp(-d_local * 2.15) * (0.10 + 0.90 * billow_top);
        let soot_albedo = mix(vec3f(0.006, 0.0055, 0.007), vec3f(0.056, 0.052, 0.056), thin_edge);
        let sample_col = soot_albedo * (room_l * (0.22 + 1.25 * self_shadow) + vec3f(0.005, 0.0045, 0.006))
            + fire_scatter * mix(0.22, 0.66, thin_edge);

        light_acc += through * op * sample_col;
        through *= 1. - op;
        if through < 0.035 {
            break;
        }
    }

    let alpha = (1. - through) * opacity_cap;
    if alpha < 0.003 {
        discard;
    }
    return vec4f(light_acc / max(0.002, 1. - through), alpha);
}

// The dust released by the facing carries the flash out to the perimeter.
// The uncompressed coordinate follows each lobe as it leaves the wall.
fn spallDust(v: Varying, r: f32) -> vec4f {
    let t = v.tint.z;
    let a = v.local * 4.3 + v.tint.x * 67. - vec3f(0.7, 2.8, -0.6) * t;
    let cloud = ember_noise(a);
    let roll = ember_noise(a.yzx * 2.71 + cloud * 2.3);
    let grit = ember_noise(a.zxy * 8.13 + roll * 1.53);
    let swirl = vec2f(a.x + 0.31 * a.z, a.y - 0.51 * a.z);
    let powder = fibres(swirl * 19.3 + grit * 3.77);
    let fines = fibres(swirl * 53.1 + powder * 2.37);
    let torn = 0.52 * (cloud - 0.5) + 0.41 * (roll - 0.5) + 0.32 * (grit - 0.5) + 0.27 * (powder - 0.5) + 0.18 * (fines - 0.5);
    let edge = 1. - smoothstep(0.67, 0.97, r - 0.64 * torn);
    let fill = 1. - smoothstep(0.84, 0.98, r);
    let density = (edge * 8.6 + 0.32) * fill;
    let near = smoothstep(0.05, 0.24, 1. / v.clip.w);
    let ground = smoothstep(0.0, min(0.13, v.params.x * 0.045), v.p.y - min(0., v.intrinsic.y));
    let opacity = 1. - exp(-v.params.z * v.tint.a * density * near * ground);
    let lamp = energy(volume_uv(v.p)).rgb * f.weather.x;
    let dust = mix(vec3f(0.012, 0.009, 0.010), vec3f(0.24, 0.185, 0.145), saturate(0.38 + 0.30 * v.local.y - 1.35 * torn));
    let distance = length(v.p - v.intrinsic) / v.params.x;
    let heat = v.tint.y * exp(-t * 16.) * (1. - smoothstep(0.02, 0.64, distance + 0.44 * torn));
    let light = fire_blackbody(saturate(heat * (0.55 + 0.65 * roll))) * heat * 0.72;
    return vec4f(dust * (0.32 + 0.68 * lamp + 0.25 * f.weather.x) + light, opacity);
}

fn plumeGas(v: Varying) -> vec4f {
    if v.satin < -0.5 {
        return fireSmoke(v);
    }
    let step = v.params.z;
    let heat = v.tint.y;
    let phase = v.tint.x * vec3f(27., 61., 12.);
    // Temporally jitter the slice sample along the view ray so 14 slices resolve
    // into a continuous band-free 3D volume through TAA.
    let j = (fire_ign(v.clip.xy, f.jitter.w) - 0.5) * step;
    let q = v.local + v.n * j;
    let r = length(q);
    if r >= 0.98 {
        discard;
    }
    if v.satin > 0. {
        return spallDust(v, r);
    }

    // A vortex around the updraft turns the blast head outwards and rolls it into soot.
    let clock = v.tint.z;
    let torus = length(q.xz);
    let d = vec2f(torus - 0.44, q.y - 0.085);
    let turn = clock * 1.12 / (1. + 3.6 * dot(d, d));
    let cs = vec2f(cos(turn), sin(turn));
    let rolled = vec2f(dot(d, cs * vec2f(1., -1.)), dot(d.yx, cs)) - d;
    let roll_axis = vec3f(q.xz * (rolled.x / max(0.45, torus)), rolled.y).xzy;
    let flow = q + roll_axis - vec3f(0.055 * clock, 0.22 * clock, -0.065 * clock);
    let p = flow * 3.15 + phase;
    let lobe = ember_noise(p);
    let spin = ember_noise(p.yzx + vec3f(17., 23., 7.));
    let curl = p * 2.28 + vec3f(lobe, spin, spin - lobe) * 2.24;
    let roll = ember_noise(curl);
    let turbulent = ember_noise(curl.zxy * 2.48 + roll * 1.68);
    let billow = 1. - abs(2. * turbulent - 1.);
    let grain = fibres((curl.xy + 0.71 * curl.z) * 5.83 + turbulent * 1.76);
    let fray = fibres((curl.yz - 0.58 * curl.x) * 13.67 + grain * 2.6);

    let ripple = 0.56 * (lobe - 0.5) + 0.36 * (spin - 0.5) + 0.32 * (roll - 0.5)
        + 0.20 * (turbulent - 0.5) + 0.12 * (billow - 0.5) + 0.08 * (grain - 0.5) + 0.05 * (fray - 0.5);
    let body = 0.65 - r + 0.96 * ripple;
    let edge = 1. - smoothstep(0.76, 0.98, r);
    let clump = smoothstep(-0.04, 0.10, body);
    // Denser cauliflower soot shell so the detonation casts real darkness as it cools.
    let density = edge * (clump * 9.8 + 0.78 * smoothstep(-0.20, 0.02, body));

    // Hot incandescent fissures crack through heavy dark rolling soot caps
    // so early fireballs show dramatic black-soot silhouettes around a blazing core.
    let vein = 0.58 * roll + 0.48 * billow + 0.18 * grain + 0.12 * fray - 0.68;
    let fuel = 0.72 - 1.18 * r + 0.66 * vein + 0.32 * (spin - 0.5) + 0.18 * (lobe - 0.5) + 0.28 * ripple - 0.04 * q.y;
    let burn_edge = smoothstep(0.14, 0.36, fuel - 0.52 * (1. - heat)) * smoothstep(0.04, 0.36, heat);
    let temp = saturate((fuel - 0.10 - 0.46 * (1. - heat)) * 1.32 + 0.24 * heat * heat);
    let core_emit = fire_blackbody(temp) * (0.85 + 0.42 * heat);

    // Dark heavy charcoal soot with sculpted upper rim light from room chandeliers.
    let room_l = energy(volume_uv(v.p)).rgb * f.weather.x + vec3f(0.032, 0.034, 0.046);
    let top_light = saturate(0.42 + 0.54 * q.y + 0.38 * spin - 0.44 * roll - 0.32 * vein - 0.18 * clump);
    let soot_albedo = mix(vec3f(0.008, 0.007, 0.010), vec3f(0.195, 0.172, 0.156), top_light * top_light);
    let under_scatter = fire_blackbody(saturate(0.18 + 0.42 * heat))
        * heat * heat * smoothstep(-0.18, 0.30, fuel) * (0.16 + 0.34 * (1. - clump));
    let smoke = soot_albedo * (0.26 + 1.05 * room_l) + under_scatter * 0.30;

    // Resolve partial sections smoothly where the ray hits the floor or near plane.
    let span = v.params.x * step;
    let slope = abs((v.p.y - f.eye_time.y) * v.clip.w);
    let ground = smoothstep(0.026, 0.026 + span * (0.20 + 1.55 * slope), v.p.y - min(0., v.intrinsic.y));
    let near = smoothstep(0.05, 0.05 + span, 1. / v.clip.w);
    let alpha = 1. - exp(-step * density * v.tint.a * near * ground);
    let exposure = 0.62 + 0.38 * smoothstep(0.32, 1.05, distance(f.eye_time.xyz, v.intrinsic) / v.params.x);
    return vec4f(mix(smoke, core_emit * exposure, burn_edge), alpha);
}

// Panel-space coordinates keep the broken bond and mortar continuous around
// the reveal and through a move, restoration or change of viewing side.
fn spallStone(v: Varying, n: vec3f, dp: vec3f, dq: vec3f) -> vec4f {
    let p = v.local;
    let m = p.xy + p.z * vec2f(0.65, 0.27);
    let pixel = max(length(dp), length(dq));
    let pores = mix(ember_noise(p * 48.), 0.5, smoothstep(0.014, 0.04, pixel));
    let grit = mix(fibres(m * 162. + pores * 1.8), 0.5, smoothstep(0.003, 0.013, pixel));
    let chips = ember_noise(p * 13. + pores * 1.14);
    let rough = (chips - 0.5) * 0.69 + (pores - 0.5) * 0.43 + (grit - 0.5) * 0.32;
    let st = vec2f(p.x, p.y) + vec2f(0.033, -0.021) * rough;
    let row = floor(st.y / 0.19);
    let brick = vec2f(st.x / 0.39 + row * 0.5, st.y / 0.19);
    let joint = (0.5 - abs(fract(brick) - 0.5)) * vec2f(0.39, 0.19);
    let edge = min(joint.x, joint.y);
    let aa = min(0.024, 0.75 * pixel);
    let seam = 1. - smoothstep(0.003 - aa, 0.011 + aa, edge + 0.011 * rough);
    let bed = ember_hash(vec3f(floor(brick), 0.73));
    let brickColor = mix(vec3f(0.122, 0.056, 0.043), vec3f(0.46, 0.212, 0.114), bed);
    let lime = vec3f(0.49, 0.386, 0.277);
    let exposed = mix(brickColor, vec3f(0.089, 0.066, 0.053), seam);
    let depth = abs(p.z) / v.params.x;
    let d = v.uv.x / max(0.01, v.uv.y);
    let gouge = d + 0.112 * rough;
    let mortar = smoothstep(0.77, 0.93, depth + 0.24 * rough);
    var core = mix(exposed, lime, mortar);
    let skin = pow(max(v.tint.rgb, vec3f(0.)), vec3f(2.2));
    var coat = skin;
    if v.params.y > 0. {
        let scale = vec2f(1.6, 0.41);
        let wood = textureSampleGrad(oak, tiles, v.p.xy * scale, dp.xy * scale, dq.xy * scale).rgb;
        let inlay = marquetry(p.xy, v.params.y, wood, clamp(0.46 * pixel, 0.00048, 0.024));
        coat = inlay.base * mix(skin, vec3f(1.), saturate(inlay.metal + 0.19));
        core = vec3f(0.34, 0.165, 0.074) * (0.51 + wood) * (0.6 + 0.7 * pores);
    } else {
        let end = abs(n.x) > abs(n.z);
        let coord = select(v.p.xy, v.p.zy, end);
        let du = select(dp.xy, dp.zy, end);
        let dv = select(dq.xy, dq.zy, end);
        coat *= 0.86 + 0.20 * textureSampleGrad(surfaces, tiles, coord * 0.475, 1, du * 0.475, dv * 0.475).a;
    }
    let ash = mix(vec3f(0.009, 0.007, 0.009), coat, smoothstep(0.28, 0.56, gouge));
    let broken = 1. - smoothstep(0.15, 0.29, gouge + 0.075 * (bed - 0.5));
    let shade = 0.61 + 0.39 * depth;
    let grain = clamp(0.63 + 0.57 * grit + 0.87 * rough, 0.16, 1.54);
    let base = mix(ash, core * shade, broken) * mix(grain, 1., smoothstep(0.31, 0.57, gouge));
    var surface = v;
    surface.n = n;
    surface.params = vec4f(0.91, 0., 0., 111.);
    return vec4f(radiance(surface, n, base, false, false), 1.);
}

fn plumePixel(v: Varying, style: u32, dp: vec3f, dq: vec3f) -> vec4f {
    if style == 185u {
        return plumeGas(v);
    }
    let age = v.params.x;
    let salt = v.tint.x;
    let heat = v.tint.y;
    let q = 2. * v.uv - 1.;
    if style == 187u {
        let normal = normalize(cross(dq, dp));
        let n = faceForward(normal, v.p - f.eye_time.xyz, normal);
        if v.params.z < 0. {
            return spallStone(v, n, dp, dq);
        }
        let grit = 0.52 + 0.69 * ember_noise(v.local * 22.);
        let rock = pow(max(v.tint.rgb, vec3f(0.)), vec3f(2.2));
        let rim = saturate(dot(n, normalize(v.intrinsic - v.p)));
        let lamp = energy(volume_uv(v.p + 0.079 * n)).rgb;
        let skylight = vec3f(0.32, 0.26, 0.23) * saturate(dot(n, vec3f(-0.36, 0.86, 0.26)));
        let light = vec3f(0.12, 0.083, 0.107) + skylight + 0.41 * lamp;
        let glow = vec3f(1.24, 0.32, 0.041) * v.params.z * rim;
        return vec4f((rock * light * (0.24 + 0.76 * f.weather.x) + glow) * grit, 1.);
    }
    if style == 188u {
        // A spark drawn along the shutter exposure, from a hot head to a dull red tail.
        let x = v.uv.x;
        let y = q.y / (0.38 + 0.62 * x);
        let core_line = exp2(-9.5 * y * y);
        let halo = exp2(-2.6 * y * y);
        let tail = smoothstep(0.0, 0.68, x) * (1. - smoothstep(0.84, 1.0, x));
        let head = smoothstep(0.68, 0.96, x) * (1. - smoothstep(0.95, 1.0, x));
        let life_cool = saturate(1. - v.tint.z);
        // Steel burns yellow-orange. Only the leading tip is hot enough to go white.
        let temp = saturate(0.24 + 0.34 * x * life_cool + 0.18 * core_line * (0.4 + 0.6 * heat) + 0.24 * head);
        let color = fire_blackbody(temp) * (1.7 + 1.2 * core_line + 0.9 * head);
        let alpha = tail * (0.78 * core_line + 0.22 * halo) * v.tint.a;
        return vec4f(color, saturate(alpha));
    }
    if style == 189u {
        let r = length(q);
        if r < 0.36 || r > 0.99 {
            discard;
        }
        let a = q / r;
        let torn = fibres(a * 5.4 + salt * 88.);
        let gust = fibres(q * 14. + torn * 1.31);
        let spray = fibres(q * 43. + gust * 2.);
        let d = r - 0.74 - 0.095 * (torn - 0.5) - 0.088 * (gust - 0.5) - 0.038 * (spray - 0.5);
        let sweep = exp2(-72. * d * d);
        let line = exp2(-980. * d * d);
        let rupture = smoothstep(0.62, 1.08, torn * 0.72 + gust * 0.55 + spray * 0.42);
        let lamp = energy(volume_uv(v.p)).rgb * f.weather.x + vec3f(0.10, 0.08, 0.07);
        let dust_col = vec3f(0.32, 0.24, 0.17) * lamp + fire_blackbody(0.45) * 0.14 * heat * line;
        return vec4f(dust_col, (0.34 * sweep + 0.24 * line) * rupture * v.tint.a);
    }
    // Style 186u: kicked floor dust and trailing blast dust fingers.
    let p = vec2f(v.uv.x * 5.6 - age * 1.55, q.y * 1.82) + salt * 156.;
    let drift = fibres(p);
    let flow = p + vec2f(1.25, 1.45) * (drift - 0.5);
    let billow = fibres(flow * 2.45);
    let wisp = fibres(flow * 6.8 + billow * 1.75);
    let grit = fibres(flow * 14. + wisp * 2.5);
    let noise = drift * 0.62 + billow * 0.48 + wisp * 0.28 + grit * 0.20 - 0.79;
    let width = abs(q.y + 0.46 * (drift - 0.5));
    let taper = (1. - smoothstep(0.42, 0.99, abs(q.x))) * (1. - smoothstep(0.72, 0.99, abs(q.y)));
    let shape = width + 0.42 * q.x * q.x;
    let thickness = smoothstep(-0.08, 0.34, 0.50 - shape + noise * 1.34) * taper;
    let lamp = energy(volume_uv(v.p)).rgb * f.weather.x + vec3f(0.06, 0.055, 0.065);
    let dust_shade = saturate(0.68 - noise - width + 0.28 * v.tint.z);
    let soot = mix(vec3f(0.024, 0.018, 0.016), vec3f(0.36, 0.28, 0.21), dust_shade) * (0.35 + 0.75 * lamp);
    let lit = soot + fire_blackbody(0.42) * 0.26 * heat * heat * (1. - v.uv.x) * (0.16 + v.tint.z);
    return vec4f(lit, thickness * v.tint.a * 0.78);
}
