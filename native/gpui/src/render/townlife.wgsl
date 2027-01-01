// Living town below the terrace: GPU-driven animation and shading for
// townspeople, vintage cars, cyclists, riverboats, wakes, wet-road headlamp
// and taillight reflections, wind-bent chimney smoke, wheeling spire birds,
// distant valley express train, and window-crossing silhouettes.
// Every motion advances on f.eye_time.w (dream clock) and bends with f.bend.
@group(1) @binding(8) var<storage, read> town_paths: array<vec4f>;

const TL_PERSON: u32 = 1u;
const TL_CAR: u32 = 2u;
const TL_CYCLIST: u32 = 3u;
const TL_BOAT: u32 = 4u;
const TL_BIRD: u32 = 5u;
const TL_TRAIN: u32 = 6u;

const FX_SHADOW: u32 = 10u;
const FX_CAR_LIGHTS: u32 = 11u;
const FX_BOAT_WAKE: u32 = 12u;
const FX_SMOKE: u32 = 13u;
const FX_TRAIN_BEAM: u32 = 14u;

struct TownPose {
    pos: vec3f,
    fwd: vec3f,
    right: vec3f,
    up: vec3f,
    fade: f32,
    travel: f32,
    s: f32,
}

fn town_sample_path(c0: vec4f, c1: vec4f, c3: vec4f, ping_pong: f32, extra_s: f32) -> TownPose {
    let count = u32(round(c0.y));
    if count < 2u {
        let yaw = c3.w;
        let fwd = vec3f(sin(yaw), 0., cos(yaw));
        let right = vec3f(cos(yaw), 0., -sin(yaw));
        return TownPose(c3.xyz + vec3f(0., c1.z, 0.), fwd, right, vec3f(0., 1., 0.), 1., 0., 0.);
    }
    let start = u32(round(c0.x));
    let ds = c0.z;
    let speed = c0.w;
    let total = f32(count - 1u) * ds;
    let t = f.eye_time.w;
    let travel = abs(speed) * t;
    var s = 0.;
    var dir_sign = select(-1., 1., speed >= 0.);
    var fade = 1.;
    if ping_pong > 0.5 {
        let margin = min(0.8, total * 0.08);
        let span = max(0.5, total - 2. * margin);
        let period = 2. * span;
        let raw = c1.x + speed * t + extra_s;
        let u = raw - floor(raw / period) * period;
        let rev = u > span;
        let raw_s = select(u, period - u, rev);
        // Gentle slow-down at each turnaround end.
        let frac_end = clamp(raw_s / span, 0., 1.);
        let eased = mix(frac_end, frac_end * frac_end * (3. - 2. * frac_end), 0.14);
        s = margin + eased * span;
        if rev { dir_sign = -dir_sign; }
    } else {
        let cycle = max(total, c3.w);
        let base_raw = c1.x + speed * t;
        let base_s = base_raw - floor(base_raw / cycle) * cycle;
        let raw_off = base_s + extra_s;
        if cycle > total + 0.5 {
            // Scheduled off-stage cycle (valley train and quay cars clearing road ends).
            s = clamp(raw_off, 0., total);
            let edge = min(14.0, total * 0.16);
            let on_track = step(0.01, raw_off) * step(raw_off, total - 0.01);
            fade = smoothstep(0., edge, s) * smoothstep(0., edge, total - s) * on_track;
        } else if ping_pong < -0.5 {
            // Clamped mode for trailing boat wakes so they never stretch across the wrap seam.
            s = clamp(raw_off, 0., total);
            let edge = min(5.0, total * 0.10);
            fade = smoothstep(0., edge, base_s) * smoothstep(0., edge, total - base_s)
                * step(0.01, raw_off) * step(raw_off, total - 0.01);
        } else {
            s = raw_off - floor(raw_off / total) * total;
            let edge = min(9.0, total * 0.16);
            fade = smoothstep(0., edge, s) * smoothstep(0., edge, total - s);
        }
    }
    let uf = clamp(s / ds, 0., f32(count - 1u) - 0.0005);
    let i = u32(floor(uf));
    let frac = fract(uf);
    let p0 = town_paths[start + i].xyz;
    let p1 = town_paths[start + i + 1u].xyz;
    let pm = town_paths[start + select(i - 1u, 0u, i == 0u)].xyz;
    let p2 = town_paths[start + min(i + 2u, count - 1u)].xyz;
    let t0 = normalize(p1 - pm + vec3f(0., 0., 1e-6));
    let t1 = normalize(p2 - p0 + vec3f(0., 0., 1e-6));
    let fwd = normalize(mix(t0, t1, frac)) * dir_sign;
    let horiz = normalize(vec3f(fwd.x, 0., fwd.z) + vec3f(1e-6, 0., 0.));
    let right = vec3f(horiz.z, 0., -horiz.x);
    let up = normalize(cross(fwd, right));
    let pos = mix(p0, p1, frac) + right * c1.y + vec3f(0., c1.z, 0.);
    return TownPose(pos, fwd, right, up, fade, travel, s);
}

fn rot_x(p: vec3f, pivot: vec3f, angle: f32) -> vec3f {
    let q = p - pivot;
    let s = sin(angle);
    let c = cos(angle);
    return pivot + vec3f(q.x, q.y * c - q.z * s, q.y * s + q.z * c);
}

fn rot_y(p: vec3f, pivot: vec3f, angle: f32) -> vec3f {
    let q = p - pivot;
    let s = sin(angle);
    let c = cos(angle);
    return pivot + vec3f(q.x * c + q.z * s, q.y, -q.x * s + q.z * c);
}

fn rot_z(p: vec3f, pivot: vec3f, angle: f32) -> vec3f {
    let q = p - pivot;
    let s = sin(angle);
    let c = cos(angle);
    return pivot + vec3f(q.x * c - q.y * s, q.x * s + q.y * c, q.z);
}

fn rot_x_n(n: vec3f, angle: f32) -> vec3f {
    let s = sin(angle);
    let c = cos(angle);
    return vec3f(n.x, n.y * c - n.z * s, n.y * s + n.z * c);
}

fn rot_z_n(n: vec3f, angle: f32) -> vec3f {
    let s = sin(angle);
    let c = cos(angle);
    return vec3f(n.x * c - n.y * s, n.x * s + n.y * c, n.z);
}

@vertex fn townLifeVertex(
    @location(0) pos: vec3f,
    @location(1) normal: vec3f,
    @location(2) uv: vec2f,
    @location(3) v_tint: vec4f,
    @location(4) v_params: vec4f,
    @location(5) c0: vec4f,
    @location(6) c1: vec4f,
    @location(7) c2: vec4f,
    @location(8) c3: vec4f,
    @location(9) tint: vec4f,
    @location(10) inst_params: vec4f,
    @location(11) motion: vec4f,
) -> Varying {
    let kind = u32(round(motion.x));
    let act = u32(round(motion.y));
    let seed = motion.z;
    let part = u32(round(v_params.z));
    let w = v_params.w;
    let t = f.eye_time.w;

    var lp = pos;
    var ln = normal;
    var out_color = v_tint.rgb;
    var rough = v_params.x;
    var metal = v_params.y;
    var emissive = 0.;
    var world_intrinsic = vec3f(0.);
    var n_intrinsic = vec3f(0., 1., 0.);
    var fade = 1.;

    if kind == TL_BIRD {
        let hub = c0.xyz;
        let rx = c0.w;
        let rz = c1.x;
        let alt = c1.y;
        let ang_speed = c1.z;
        let phase0 = c1.w;
        let flap_freq = c2.x;
        let flap_duty = c2.y;
        let tilt = c2.z;
        let scale = c2.w;
        let bob_amp = c3.x;

        let ang = phase0 + ang_speed * t;
        let ca = cos(ang);
        let sa = sin(ang);
        let orb = vec3f(rx * ca, alt + bob_amp * sin(ang * 2. + seed * 12.) + rx * ca * tilt, rz * sa);
        let vel = vec3f(-rx * sa * ang_speed, bob_amp * 2. * cos(ang * 2. + seed * 12.) * ang_speed - rx * sa * tilt * ang_speed, rz * ca * ang_speed);
        let fwd = normalize(vel + vec3f(1e-5, 0., 0.));
        let right_flat = normalize(cross(vec3f(0., 1., 0.), fwd));
        let up_flat = normalize(cross(fwd, right_flat));
        // Bank gracefully into the turn.
        let bank = clamp(-ang_speed * 1.35, -0.62, 0.62);
        let cb = cos(bank);
        let sb = sin(bank);
        let right = right_flat * cb + up_flat * sb;
        let up = up_flat * cb - right_flat * sb;

        // Intermittent bursts of wing flaps alternating with soaring glides.
        let burst = sin(t * 0.78 + seed * 37.3);
        let flapping = smoothstep(0.65 - flap_duty * 1.3, 0.95 - flap_duty * 1.3, burst);
        let flap_ph = t * flap_freq * 6.2831853 + seed * 29.;
        let inner_ang = mix(0.14, sin(flap_ph) * 0.64, flapping);
        let outer_ang = mix(0.05, sin(flap_ph - 0.85) * 0.56, flapping);
        if part == 1u || part == 2u {
            // Left wing (-X)
            lp = rot_z(lp, vec3f(-0.035, 0.01, 0.), -inner_ang);
            ln = rot_z_n(ln, -inner_ang);
            if part == 2u {
                let elbow = rot_z(vec3f(-0.23, 0.02, 0.), vec3f(-0.035, 0.01, 0.), -inner_ang);
                lp = rot_z(lp, elbow, -outer_ang);
                ln = rot_z_n(ln, -outer_ang);
            }
        } else if part == 3u || part == 4u {
            // Right wing (+X)
            lp = rot_z(lp, vec3f(0.035, 0.01, 0.), inner_ang);
            ln = rot_z_n(ln, inner_ang);
            if part == 4u {
                let elbow = rot_z(vec3f(0.23, 0.02, 0.), vec3f(0.035, 0.01, 0.), inner_ang);
                lp = rot_z(lp, elbow, outer_ang);
                ln = rot_z_n(ln, outer_ang);
            }
        }
        lp *= scale;
        world_intrinsic = hub + orb + right * lp.x + up * lp.y + fwd * lp.z;
        n_intrinsic = normalize(right * ln.x + up * ln.y + fwd * ln.z);
        out_color = tint.rgb;
    } else {
        let ping_pong = select(0., c2.w, kind == TL_PERSON);
        let pose = town_sample_path(c0, c1, c3, ping_pong, 0.);
        let scale = c1.w;
        fade = pose.fade;

        if kind == TL_PERSON {
            let has_umb = c2.x > 0.5;
            let looks = fract(seed * 7.31);
            if (part == 7u && !has_umb) || (part == 8u && (looks > 0.42 || has_umb)) || (part == 9u && looks < 0.60) {
                return Varying(vec4f(0., 0., 2., 1.), vec3f(0.), vec3f(0., 1., 0.), uv, vec4f(0.), vec4f(0.), vec3f(0.), 0., vec3f(0.));
            }
            // Material zones via uv.x: coat, dark trouser/shoe, skin, hair, scarf/umbrella.
            if uv.x < 0.25 {
                out_color = tint.rgb;
            } else if uv.x > 0.90 {
                out_color = inst_params.rgb;
            } else if uv.x > 0.70 {
                let h = fract(seed * 17.3);
                out_color = mix(out_color, mix(vec3f(0.36, 0.23, 0.13), vec3f(0.60, 0.58, 0.55), step(0.80, h)), step(0.48, h));
            } else if uv.x > 0.50 {
                out_color = mix(out_color, vec3f(0.42, 0.27, 0.19), 0.9 * step(0.66, fract(seed * 11.9)));
            }
            // A hat and long hair turn with the head.
            let part = select(part, 1u, part > 7u);
            if act == 0u {
                // Real walk cycle driven by accumulated travel distance.
                let ph = pose.travel * c2.y * 2.18 + c2.z;
                let bob = abs(sin(ph)) * 0.032;
                let twist = sin(ph) * 0.065;
                if part == 2u || part == 3u {
                    let leg_ph = select(ph + 3.14159265, ph, part == 2u);
                    let hip_a = sin(leg_ph) * 0.44;
                    let knee_a = max(0., -cos(leg_ph)) * 0.48;
                    let hx = select(0.092, -0.092, part == 2u);
                    if w > 0.48 {
                        lp = rot_x(lp, vec3f(hx, 0.45, 0.), knee_a * smoothstep(0.45, 0.65, w));
                        ln = rot_x_n(ln, knee_a * smoothstep(0.45, 0.65, w));
                    }
                    lp = rot_x(lp, vec3f(hx, 0.86, 0.), hip_a);
                    ln = rot_x_n(ln, hip_a);
                } else if part == 4u {
                    // The skirt opens before and behind, or the knees come through it.
                    let sway = sin(ph) * 0.056 * w * clamp(-lp.x * 12., -1., 1.);
                    lp.z += sway + abs(sin(ph)) * 0.15 * w * clamp(lp.z * 12., -1., 1.);
                } else if part == 5u {
                    let arm_a = -sin(ph) * 0.34;
                    lp = rot_x(lp, vec3f(-0.180, 1.34, 0.), arm_a);
                    ln = rot_x_n(ln, arm_a);
                } else if part == 6u {
                    let arm_a = select(sin(ph) * 0.34, -0.68 + sin(ph) * 0.04, has_umb);
                    lp = rot_x(lp, vec3f(0.180, 1.34, 0.), arm_a);
                    ln = rot_x_n(ln, arm_a);
                } else if part == 7u {
                    // Slight breeze tilt and walk bounce on umbrella.
                    lp = rot_x(lp, vec3f(0.12, 1.45, 0.16), 0.10 + 0.03 * sin(t * 1.4 + seed * 13.));
                }
                if part <= 1u || part >= 5u {
                    lp = rot_y(lp, vec3f(0., 0.90, 0.), twist * select(0.5, 1.0, part == 0u || part == 5u || part == 6u));
                }
                lp.y += bob;
                if part == 0u || part == 1u {
                    lp = rot_x(lp, vec3f(0., 0.86, 0.), 0.045);
                }
            } else if act == 1u {
                // Standing & chatting: gentle weight shift, head nod, subtle gesturing hand.
                let sway = sin(t * 0.72 + c2.z);
                let talk = sin(t * 1.85 + seed * 41.);
                if part == 1u {
                    lp = rot_y(lp, vec3f(0., 1.44, 0.), 0.16 * sway);
                    lp = rot_x(lp, vec3f(0., 1.44, 0.), 0.06 * talk);
                } else if part == 5u {
                    let g = -0.25 - 0.18 * max(0., talk);
                    lp = rot_x(lp, vec3f(-0.180, 1.34, 0.), g);
                    ln = rot_x_n(ln, g);
                } else if part == 6u && has_umb {
                    lp = rot_x(lp, vec3f(0.180, 1.34, 0.), -0.66);
                    ln = rot_x_n(ln, -0.66);
                }
                lp.x += 0.015 * sway * smoothstep(0.4, 1.3, lp.y);
            } else if act == 2u {
                // Leaning forward over the stone river wall looking at the water.
                let look = sin(t * 0.42 + c2.z);
                if part == 0u || part == 1u || part == 5u || part == 6u {
                    lp = rot_x(lp, vec3f(0., 0.86, 0.), 0.28);
                    ln = rot_x_n(ln, 0.28);
                }
                if part == 5u || part == 6u {
                    lp = rot_x(lp, vec3f(select(0.180, -0.180, part == 5u), 1.32, 0.12), -0.78);
                    ln = rot_x_n(ln, -0.78);
                }
                if part == 1u {
                    lp = rot_y(lp, vec3f(0., 1.40, 0.16), 0.24 * look);
                }
            } else if act == 3u {
                // Seated on a cafe chair beside a marble table with smooth continuous knee bend.
                let talk = sin(t * 1.25 + c2.z);
                let lean_var = 0.14 + 0.12 * sin(seed * 19.3) + 0.03 * talk;
                if part == 2u || part == 3u {
                    let hx = select(0.092, -0.092, part == 2u);
                    let t_thigh = saturate(w / 0.50);
                    let t_shin = saturate((w - 0.50) / 0.50);
                    let thigh_len = 0.40;
                    let shin_len = 0.44;
                    let knee = vec3f(hx, 0.84 - thigh_len * 0.12, thigh_len);
                    let ankle = vec3f(hx, 0.84 - thigh_len * 0.12 - shin_len, thigh_len + 0.04);
                    let center = select(
                        mix(vec3f(hx, 0.84, 0.), knee, t_thigh),
                        mix(knee, ankle, t_shin),
                        w > 0.50,
                    );
                    let rad = vec3f(lp.x - hx, 0., lp.z);
                    lp = center + vec3f(rad.x, 0., rad.z * select(0.55, 1.0, w > 0.50));
                } else if part == 4u {
                    lp.z += 0.28 * w;
                    lp.y = mix(lp.y, 0.58, w * 0.55);
                } else if part == 0u || part == 1u {
                    lp = rot_x(lp, vec3f(0., 0.84, 0.), lean_var);
                    ln = rot_x_n(ln, lean_var);
                    if part == 1u {
                        lp = rot_y(lp, vec3f(0., 1.44, 0.08), 0.16 * talk);
                    }
                } else if part == 5u || part == 6u {
                    let arm_a = -0.68 - 0.10 * select(talk, -talk, part == 5u);
                    lp = rot_x(lp, vec3f(select(0.180, -0.180, part == 5u), 1.34, 0.), arm_a);
                    ln = rot_x_n(ln, arm_a);
                }
                lp.y = max(0.0, lp.y - 0.36);
            }
            lp *= scale;
            let flat_up = vec3f(0., 1., 0.);
            let flat_fwd = normalize(vec3f(pose.fwd.x, 0., pose.fwd.z) + vec3f(1e-6, 0., 0.));
            let flat_right = vec3f(flat_fwd.z, 0., -flat_fwd.x);
            world_intrinsic = pose.pos + flat_right * lp.x + flat_up * lp.y + flat_fwd * lp.z;
            n_intrinsic = normalize(flat_right * ln.x + flat_up * ln.y + flat_fwd * ln.z);
        } else if kind == TL_CAR {
            if part == 0u {
                out_color = tint.rgb;
            } else if part == 2u {
                let spin = pose.travel / max(0.1, c2.x);
                lp = rot_x(lp, vec3f(0., 0.30, 1.26), spin);
                ln = rot_x_n(ln, spin);
            } else if part == 3u {
                let spin = pose.travel / max(0.1, c2.x);
                lp = rot_x(lp, vec3f(0., 0.30, -1.26), spin);
                ln = rot_x_n(ln, spin);
            } else if part == 5u {
                emissive = 16.0;
                out_color = vec3f(1.0, 0.84, 0.56);
            } else if part == 6u {
                emissive = 12.0;
                out_color = vec3f(1.0, 0.08, 0.06);
            }
            // Subtle cobble-road suspension tremor on the sprung chassis.
            if part != 2u && part != 3u {
                lp.y += 0.004 * sin(pose.travel * 5.8 + seed * 19.);
            }
            lp *= scale;
            world_intrinsic = pose.pos + pose.right * lp.x + pose.up * lp.y + pose.fwd * lp.z;
            n_intrinsic = normalize(pose.right * ln.x + pose.up * ln.y + pose.fwd * ln.z);
        } else if kind == TL_CYCLIST {
            if part == 3u && uv.x < 0.25 {
                out_color = tint.rgb;
            } else if part == 1u {
                let spin = pose.travel / 0.33;
                lp = rot_x(lp, vec3f(0., 0.33, 0.54), spin);
                ln = rot_x_n(ln, spin);
            } else if part == 2u {
                let spin = pose.travel / 0.33;
                lp = rot_x(lp, vec3f(0., 0.33, -0.54), spin);
                ln = rot_x_n(ln, spin);
            } else if part == 4u || part == 5u {
                let crank = pose.travel / 0.58 + select(3.14159265, 0., part == 4u);
                lp.y += sin(crank) * 0.13 * w;
                lp.z += cos(crank) * 0.13 * w;
            } else if part == 6u {
                emissive = 11.0;
                out_color = vec3f(1.0, 0.84, 0.56);
            } else if part == 7u {
                emissive = 8.0;
                out_color = vec3f(1.0, 0.10, 0.08);
            }
            // Gentle pedaling side-to-side cadence rock.
            let rock = sin(pose.travel / 0.58) * 0.032;
            lp = rot_z(lp, vec3f(0., 0.0, 0.), rock);
            lp *= scale;
            world_intrinsic = pose.pos + pose.right * lp.x + pose.up * lp.y + pose.fwd * lp.z;
            n_intrinsic = normalize(pose.right * ln.x + pose.up * ln.y + pose.fwd * ln.z);
        } else if kind == TL_BOAT {
            if part == 0u {
                out_color = tint.rgb;
            } else if part == 2u {
                emissive = 1.28;
                out_color = mix(inst_params.rgb, vec3f(1.0, 0.66, 0.28), 0.58);
            } else if part == 3u {
                emissive = 9.5;
                out_color = mix(inst_params.rgb, vec3f(1.0, 0.80, 0.44), 0.38);
            } else if part == 4u {
                emissive = 5.5;
            }
            // Ride actual river swell with subtle roll and pitch.
            let sw = riverSwell(pose.pos.xz);
            let roll = sw.x * 1.4 + 0.025 * sin(t * 1.35 + c2.x);
            let pitch = sw.y * 0.9 + 0.014 * cos(t * 1.05 + c2.x);
            lp = rot_z(lp, vec3f(0.), roll);
            lp = rot_x(lp, vec3f(0.), pitch);
            ln = rot_z_n(rot_x_n(ln, pitch), roll);
            lp.y += sw.z * 0.85;
            lp *= scale;
            world_intrinsic = pose.pos + pose.right * lp.x + pose.up * lp.y + pose.fwd * lp.z;
            n_intrinsic = normalize(pose.right * ln.x + pose.up * ln.y + pose.fwd * ln.z);
        } else if kind == TL_TRAIN {
            let variant = u32(round(c2.x));
            if (part == 3u && variant != 1u) || (part == 4u && variant != 2u) {
                return Varying(vec4f(0., 0., 2., 1.), vec3f(0.), vec3f(0., 1., 0.), uv, vec4f(0.), vec4f(0.), vec3f(0.), 0., vec3f(0.));
            }
            if part == 0u {
                out_color = tint.rgb;
            } else if part == 2u {
                // Encode variant + deterministic coach hash for analytical sub-pixel window integration.
                let coach_h = fract(c2.y * 0.137 + seed * 0.713) * 0.88 + 0.05;
                emissive = 1.0 + f32(variant) * 10.0 + coach_h;
                out_color = mix(inst_params.rgb, vec3f(1.0, 0.68, 0.30), 0.56);
            } else if part == 3u {
                // Single crisp white locomotive headlight.
                emissive = 6.8;
                out_color = vec3f(1.0, 0.96, 0.88);
            } else if part == 4u {
                // Faint twin ruby tail markers on the last coach.
                emissive = 2.0;
                out_color = vec3f(1.0, 0.14, 0.08);
            }
            lp *= scale;
            world_intrinsic = pose.pos + pose.right * lp.x + pose.up * lp.y + pose.fwd * lp.z;
            n_intrinsic = normalize(pose.right * ln.x + pose.up * ln.y + pose.fwd * ln.z);
        }
    }

    // Collapse faded wrap-around ends smoothly off-camera.
    if fade < 0.01 {
        return Varying(vec4f(0., 0., 2., 1.), vec3f(0.), vec3f(0., 1., 0.), uv, vec4f(0.), vec4f(0.), vec3f(0.), 0., vec3f(0.));
    }
    emissive *= fade * fade;

    let world = bendPoint(world_intrinsic);
    let n_bent = normalize(bendNormal(n_intrinsic, world_intrinsic));
    let clip = f.vp * vec4f(world, 1.);
    return Varying(
        clip,
        world,
        n_bent,
        uv,
        vec4f(out_color, fade),
        vec4f(rough, metal, f32(part), f32(kind)),
        pos,
        emissive,
        world_intrinsic,
    );
}

// Stationary hillside forest screen matching vista.wgsl `woods()`: conifer crowns
// standing downhill in front of the railway cut hide parts of the passing train.
fn train_forest_cover(intr: vec3f, local_y: f32) -> f32 {
    let h = intr.y - f.channel.z;
    let to_eye = f.eye_time.xz - intr.xz;
    let to_eye_xz = to_eye * inverseSqrt(max(1e-6, dot(to_eye, to_eye)));
    let stand = max(
        woods(intr.xz + to_eye_xz * 6.0, h),
        woods(intr.xz + to_eye_xz * 2.2, h) * 0.88,
    );
    if stand <= 0.02 { return 0.0; }
    // Anchor individual spruce crowns in world space so carriages glide behind stationary trees
    // while peeking rhythmically through real forest gaps.
    let tx = intr.xz.x * 0.23 + intr.xz.y * 0.06;
    let clump = fibres(intr.xz * 0.048 + vec2f(7.3, 19.1));
    let crown = 0.54 * fibres(vec2f(tx, 3.7)) + 0.46 * fibres(vec2f(tx * 2.7 + 11.2, 9.1));
    let density = smoothstep(0.14, 0.72, stand) * (0.18 + 0.42 * clump + 0.64 * crown) - 0.14 * local_y;
    return saturate(smoothstep(0.28, 0.74, density));
}

@fragment fn townLifePixel(v: Varying) -> @location(0) vec4f {
    // Hoist derivatives before any discard or non-uniform branch for strict WGSL portability.
    let uv_fw = fwidth(v.uv);
    if clipped(v.p) { discard; }
    // Smooth 4x4 Bayer screen-door fade at path ends so opaque cars, cyclists, and
    // boats gently dissolve into the distance instead of popping out in one frame.
    if v.tint.a < 0.99 {
        let c = vec2u(v.clip.xy) & vec2u(3u);
        let b = f32(((c.x ^ c.y) & 1u) * 8u + (c.y & 1u) * 4u
            + (((c.x ^ c.y) >> 1u) & 1u) * 2u + ((c.y >> 1u) & 1u)) + 0.5;
        if v.tint.a * 16.0 <= b { discard; }
    }
    let kind = u32(round(v.params.w));
    let part = u32(round(v.params.z));
    if kind == TL_CYCLIST && (part == 1u || part == 2u) {
        // Spokes between the rim and the hub, as long as they are wide enough to see.
        let q = v.local.yz - vec2f(0.33, select(-0.54, 0.54, part == 1u));
        let d = length(q);
        let k = abs(fract(atan2(q.y, q.x) * 3.1831) - 0.5) * d * 0.314;
        if d < 0.285 && d > 0.035 && (k > 0.004 || length(v.p - f.eye_time.xyz) > 16.) { discard; }
    }
    let rough = v.params.x;
    let metal = v.params.y;
    let n = normalize(v.n);
    let base = pow(max(v.tint.rgb, vec3f(0.)), vec3f(2.2));
    let up = normalize(bendDirection(vec3f(0., 1., 0.), v.intrinsic));
    let eye = normalize(f.eye_time.xyz - v.p);
    let night = 1. - 0.92 * f.air.x;

    // Distant mountain night train: dark silhouette & roofline, analytical sub-pixel
    // window integration into a soft faint warm line, crisp white headlight, and real
    // hillside forest occlusion so the underlying vista forest pixel shows in front.
    if kind == TL_TRAIN {
        let local_y = saturate((v.local.y - 0.4) / 3.5);
        let forest = train_forest_cover(v.intrinsic, local_y);
        if forest > 0.58 { discard; }
        let forest_vis = 1. - smoothstep(0.10, 0.58, forest);
        let delta = v.p - f.eye_time.xyz;
        let dist = length(delta);
        let r = reflect(-eye, n);
        let sky_r = roof_sky(r, up);
        let ndv = saturate(abs(dot(n, eye)));
        let fresnel = pow(1. - ndv, 3.6);
        // Dark soot body & rounded roofline catch only a whisper of moonlight so the dark
        // silhouette reads cleanly against the lighter moonlit hillside behind it.
        let moon_catch = saturate(dot(n, f.moon.xyz)) * (0.022 + 0.032 * smoothstep(2.8, 3.9, v.local.y));
        var col = base * (vec3f(0.018, 0.022, 0.034) + vec3f(0.24, 0.30, 0.44) * moon_catch)
            + sky_r * fresnel * 0.055;
        if f.air.x > 0. {
            let day = base * town_light(vec3f(0.), n, up, sunlit(v.p, n), 1.0) + sky_r * fresnel * 0.30;
            col = mix(col, day, f.air.x);
        }
        if part == 2u {
            let lamp_on = 1. - smoothstep(0.18, 0.76, f.air.x);
            let is_loco = v.satin > 8.0 && v.satin < 16.0;
            let coach_h = fract(v.satin);
            let bay = floor(v.uv.x);
            let bu = fract(v.uv.x);
            let bv = v.uv.y;
            let b_rnd = grain(vec2f(bay * 13.7 + coach_h * 53.1, coach_h * 97.3));
            // Realistic sleeping-car variation: some compartments dark/curtained, others softly lit.
            let bay_lit = select(
                select(mix(0.55, 0.95, b_rnd), 0.10, b_rnd < 0.24),
                select(0.0, 0.42, v.local.z > 5.6),
                is_loco,
            );
            let aa_u = max(uv_fw.x, 0.02);
            let aa_v = max(uv_fw.y, 0.04);
            // Distinct window panes (~48% of bay width) separated by wide dark steel pillars.
            let pane_u = smoothstep(0.26 - aa_u, 0.26 + aa_u, bu)
                * (1. - smoothstep(0.74 - aa_u, 0.74 + aa_u, bu));
            let pane_v = smoothstep(0.16 - aa_v, 0.16 + aa_v, bv)
                * (1. - smoothstep(0.84 - aa_v, 0.84 + aa_v, bv));
            // Preserve dark gaps at mid-valley range and smoothly box-integrate past 1 pixel.
            let avg_coach = select(0.56, 0.03, is_loco);
            let sub_u = smoothstep(0.42, 1.30, uv_fw.x);
            let win_u = mix(pane_u * bay_lit, 0.44 * avg_coach, sub_u);
            let win_v = mix(pane_v, 0.64, smoothstep(0.40, 1.25, uv_fw.y))
                * min(1.0, 0.72 / max(0.72, uv_fw.y));
            let win = win_u * win_v * forest_vis * lamp_on;
            let frame_col = vec3f(0.004, 0.005, 0.009) + sky_r * fresnel * 0.025;
            // Warm, dim tungsten amber matching distant hillside farmhouse windows (never white dashes).
            let glow_col = vec3f(1.0, 0.60, 0.20) * 1.65;
            col = mix(frame_col, glow_col, saturate(win));
        } else if part == 3u {
            let lamp_on = 1. - smoothstep(0.18, 0.76, f.air.x);
            col = mix(col, base * v.satin * forest_vis, lamp_on);
        } else if part == 4u {
            let lamp_on = 1. - smoothstep(0.18, 0.76, f.air.x);
            col = mix(col, base * v.satin * forest_vis, lamp_on);
        }
        return floor_pack(v, vec4f(valley_air(v, col, delta, dist), 1.));
    }

    // Emissive lamps and warmly shaded riverboat cabin/skylight windows.
    if v.satin > 0.01 {
        if f.air.x > 0. {
            // Turn vehicle headlamps and boat cabins off by noon,
            // leaving reflective glass/chrome lit by the day sky instead of neon glow.
            let lamp_on = 1. - smoothstep(0.20, 0.78, f.air.x);
            var glow = base * v.satin * lamp_on;
            if kind == TL_BOAT && part == 2u {
                glow *= 0.72 + 0.55 * smoothstep(0.1, 0.85, v.uv.y);
            }
            let r_day = reflect(-eye, n);
            let fres = 0.08 + 0.72 * pow(max(0., 1. - saturate(abs(dot(n, eye)))), 4.0);
            let unlit = base * 0.14 * town_light(vec3f(0.), n, up, sunlit(v.p, n), 1.0)
                + roof_sky(r_day, up) * fres * 0.85;
            let combined = glow + unlit * (1. - lamp_on);
            return floor_pack(v, vec4f(outdoor_air(v, combined), 1.));
        }
        var glow = base * v.satin * mix(1.0, 0.25, f.air.x);
        if kind == TL_BOAT && part == 2u {
            // Deep overhanging eave shadow near window header + warm interior cabin depth.
            let eave_sh = 1.0 - 0.58 * smoothstep(0.58, 1.0, v.uv.y);
            let sill_warm = 0.78 + 0.34 * smoothstep(0.0, 0.45, v.uv.y);
            let interior = 0.74 + 0.26 * sin(v.uv.x * 18.85 + 0.7) * (0.55 + 0.45 * v.uv.y);
            let glass_tint = mix(vec3f(1.0, 0.74, 0.38), vec3f(0.95, 0.54, 0.20), smoothstep(0.4, 1.0, v.uv.y));
            glow = glow * glass_tint * eave_sh * sill_warm * interior;
        }
        return floor_pack(v, vec4f(outdoor_air(v, glow), 1.));
    }

    let field = lantern_field(v);
    let vis = sunlit(v.p, n);
    let direct = town_light(field * select(1.45, 2.25, kind == TL_PERSON), n, up, vis, 0.92);
    var lit = base * direct;

    // Crisp rim light from passing gas street lamps + cool wet sky Fresnel.
    let ndv = saturate(abs(dot(n, eye)));
    let fresnel = pow(1. - ndv, 3.6);
    let r = reflect(-eye, n);
    let sky_r = roof_sky(r, up);

    if kind == TL_PERSON {
        // Tailored wool weave variation + warm directional street-lamp rim and cool moon sheen.
        let cloth_tex = 0.84 + 0.32 * fibres(v.local.xy * 18. + v.intrinsic.xz * 2.0);
        lit *= select(cloth_tex, 1., v.uv.x > 0.5 && v.uv.x < 0.7);
        if part == 1u && v.uv.x < 0.7 && v.local.z > 0.04 && v.local.y > 1.5 {
            // Eyes under a brow, and a mouth, while they are more than a pixel.
            let q = vec2f(abs(v.local.x), v.local.y);
            let close = 1. - smoothstep(9., 24., length(v.p - f.eye_time.xyz));
            let sockets = 1. - smoothstep(0.004, 0.021, length((q - vec2f(0.030, 1.594)) * vec2f(1., 1.7)));
            let mouth = (1. - smoothstep(0.002, 0.007, abs(q.y - 1.529))) * (1. - smoothstep(0.016, 0.026, q.x));
            lit *= mix(vec3f(1.), vec3f(0.22, 0.17, 0.16), sockets * close) * mix(vec3f(1.), vec3f(0.62, 0.36, 0.34), mouth * close);
        }
        let lamp_rim = gas_hue() * (0.06 + length(field) * 4.4) * fresnel * night;
        let sky_rim = sky_r * fresnel * select(0.22, 0.68, part == 7u);
        lit += lamp_rim + sky_rim;
        if f.air.x > 0. {
            // Crisp sun edge and sky wrap so townspeople read as solid sunlit
            // figures in daylight rather than flat black silhouettes.
            let back_sun = pow(saturate(dot(-eye, f.moon.xyz) * 0.5 + 0.5), 2.5);
            let sun_rim = key_colour() * fresnel * (0.18 + 0.55 * back_sun) * vis * f.air.x;
            let day_fill = base * (0.14 + 0.22 * saturate(dot(n, up))) * vec3f(0.45, 0.56, 0.76) * f.air.x;
            lit += sun_rim + day_fill + sky_r * fresnel * 0.18 * f.air.x;
        }
    } else if kind == TL_CAR {
        let is_glass = part == 7u;
        let spec_gloss = select(1. - rough, 0.94, is_glass);
        let glints = street_lamps(v, n, eye, max(0.05, rough), metal, true).shine;
        var spec = sky_r * (0.06 + 0.82 * fresnel) * spec_gloss + glints * (0.45 + 0.8 * metal);
        if f.air.x > 0. {
            let hv = eye + f.moon.xyz;
            let h_sun = hv * inverseSqrt(max(1e-8, dot(hv, hv)));
            spec += key_colour() * pow(saturate(dot(n, h_sun)), mix(180., 28., rough)) * vis * spec_gloss * 0.65 * f.air.x;
        }
        if is_glass {
            // The cabin behind the glass is dark. The sky lies on it above a
            // hard line of roofs.
            let roofs = 0.10 + 0.07 * fibres(v.intrinsic.xz * 1.7);
            let above = smoothstep(roofs - 0.02, roofs + 0.02, dot(r, up));
            lit = vec3f(0.0022, 0.0026, 0.0034) + sky_r * above * (0.04 + 0.26 * fresnel) + glints * 0.6;
        } else {
            lit += spec * mix(vec3f(1.), base * 2.2 + vec3f(0.25), metal);
        }
    } else if kind == TL_BOAT {
        var b_rough = rough;
        var b_base = base;
        if part == 5u {
            // Cambered coachroof: caulked fore-and-aft timber planking, wood grain,
            // subtle transverse camber ribs, and rain-damp satin varnish variation.
            let plank_f = fract(v.local.x * 8.5 + 0.5);
            let seam = smoothstep(0.05, 0.14, min(plank_f, 1. - plank_f));
            let rib_f = fract(v.local.z * 1.85 + 0.5);
            let rib = 1.0 - 0.08 * (1. - smoothstep(0.04, 0.14, min(rib_f, 1. - rib_f)));
            let grain_w = 0.84 + 0.30 * fibres(vec2f(v.local.x * 16.0, v.local.z * 2.4));
            let damp = fibres(v.local.xz * 3.1 + 7.4);
            b_base *= (0.42 + 0.58 * seam) * grain_w * rib;
            b_rough = mix(0.16, 0.42, damp) * (1.0 + 0.4 * (1. - seam));
            lit = b_base * direct;
        } else if part == 6u {
            // Oiled caulked teak foredeck & side decks.
            let plank_f = fract(v.local.x * 11.0 + 0.5);
            let seam = smoothstep(0.06, 0.16, min(plank_f, 1. - plank_f));
            let grain_w = 0.86 + 0.28 * fibres(vec2f(v.local.x * 20.0, v.local.z * 3.0));
            b_base *= (0.34 + 0.66 * seam) * grain_w;
            b_rough = mix(0.24, 0.48, 1. - seam);
            lit = b_base * direct;
        } else if part == 0u {
            // Damp waterline darkening & fine hull plank sheen.
            let waterline = 0.62 + 0.38 * smoothstep(-0.08, 0.26, v.local.y);
            lit *= waterline;
        }
        // Varnished hull, planked coachroof & brass fittings catch warm lantern bounce + wet sky.
        let self_warm = gas_hue() * select(0.22, 0.14, part == 5u) * night
            * (0.35 + 0.65 * saturate(dot(n, up) + 0.30));
        let glints = street_lamps(v, n, eye, max(0.10, b_rough), metal, true).shine;
        let roof_sky_w = select(0.45, 0.72, part == 5u);
        lit += b_base * self_warm
            + sky_r * (0.04 + roof_sky_w * fresnel) * (1. - b_rough)
            + glints * select(0.50, 0.78, part == 5u || metal > 0.5);
        if f.air.x > 0. {
            let hv = eye + f.moon.xyz;
            let h_sun = hv * inverseSqrt(max(1e-8, dot(hv, hv)));
            lit += key_colour() * pow(saturate(dot(n, h_sun)), 48.) * (1. - b_rough) * vis * 0.45 * f.air.x;
        }
    } else if kind == TL_BIRD {
        // Dark crisp silhouette against moonlit clouds with a silver moon edge + warm town under-glow.
        let moon_rim = vec3f(0.45, 0.60, 0.88) * pow(saturate(dot(n, f.moon.xyz)), 2.0) * 0.35;
        let under_glow = gas_hue() * saturate(-dot(n, up)) * 0.14 * night;
        lit = base * 0.6 + moon_rim + under_glow;
        if f.air.x > 0. {
            let sun_rim = key_colour() * pow(saturate(dot(n, f.moon.xyz)), 1.8) * 0.36;
            let day_sky = overhead() * (0.55 + 0.65 * saturate(dot(n, up)));
            lit = mix(lit, base * (0.45 + day_sky) + sun_rim, f.air.x);
        }
    } else {
        // Cyclist: same crisp lamp rim and metallic bike sheen.
        lit += gas_hue() * length(field) * fresnel * 3.0 * night + sky_r * fresnel * (0.12 + 0.5 * metal);
        if f.air.x > 0. {
            lit += key_colour() * fresnel * 0.38 * vis * f.air.x;
        }
    }

    lit *= mix(vec3f(1.), f.sky_tint.rgb, 0.73);
    return floor_pack(v, vec4f(outdoor_air(v, lit), 1.));
}

// Translucent town-life FX: ground contact shadows, wet-cobble headlight cones &
// ruby taillight specular streaks, Kelvin riverboat wakes + lantern water reflections,
// and wind-bent volumetric chimney smoke.
@vertex fn townFxVertex(
    @location(0) pos: vec3f,
    @location(1) normal: vec3f,
    @location(2) uv: vec2f,
    @location(3) v_tint: vec4f,
    @location(4) v_params: vec4f,
    @location(5) c0: vec4f,
    @location(6) c1: vec4f,
    @location(7) c2: vec4f,
    @location(8) c3: vec4f,
    @location(9) tint: vec4f,
    @location(10) inst_params: vec4f,
    @location(11) motion: vec4f,
) -> Varying {
    let fx = u32(round(motion.x));
    let seed = motion.z;
    let t = f.eye_time.w;
    let dead = Varying(vec4f(0., 0., 2., 1.), vec3f(0.), vec3f(0., 1., 0.), uv, vec4f(0.), vec4f(0.), vec3f(0.), 0., vec3f(0.));

    if fx == FX_SMOKE {
        let pot = c0.xyz;
        let rise = c0.w;
        let wind = c1.xy;
        let life = c1.z;
        let phase = c1.w;
        let r0 = c2.x;
        let r1 = c2.y;
        let opacity = c2.z;

        let age = fract(t / max(1.0, life) + phase);
        let cycle = floor(t / max(1.0, life) + phase);
        let jitter = vec2f(grain(vec2f(seed * 73., cycle)), grain(vec2f(cycle, seed * 41.))) - 0.5;
        // Buoyancy rises briskly out of the pot, then bends cleanly downwind with curl.
        let dy = rise * (1. - pow(max(1. - age, 0.), 1.65));
        let drift = (wind + jitter * 0.14) * life * pow(max(age, 0.), 1.38);
        let curl = vec2f(
            sin(age * 4.8 + seed * 23. + t * 0.38),
            cos(age * 4.2 + seed * 17. - t * 0.31),
        ) * (0.38 * age);
        let center_intr = pot + vec3f(drift.x + curl.x, dy, drift.y + curl.y);
        let center = bendPoint(center_intr);
        if distance(f.eye_time.xyz, center) > 215. { return dead; }
        let radius = mix(r0, r1, pow(max(age, 0.), 0.70));
        // True orthonormal camera-facing billboard basis (never f.inv which shears with FOV/pitch).
        let to_cam_raw = f.eye_time.xyz - center;
        let to_cam = to_cam_raw * inverseSqrt(max(1e-6, dot(to_cam_raw, to_cam_raw)));
        let world_up = bendDirection(vec3f(0., 1., 0.), center_intr);
        let r_raw = cross(world_up, to_cam);
        let r_len2 = dot(r_raw, r_raw);
        let right = select(vec3f(1., 0., 0.), r_raw * inverseSqrt(max(1e-6, r_len2)), r_len2 > 1e-5);
        let up = normalize(cross(to_cam, right));
        let q = uv * 2. - 1.;
        // Stretch slightly along the rising plume axis so adjacent puffs merge seamlessly.
        let stretch = vec2f(1.0 + 0.28 * age, 1.26);
        let world = center + (right * q.x * stretch.x + up * q.y * stretch.y) * radius;
        let clip = f.vp * vec4f(world, 1.);
        return Varying(
            clip,
            world,
            up,
            uv,
            vec4f(tint.rgb, opacity),
            vec4f(f32(fx), age, seed, radius),
            vec3f(q, dy / max(1., rise)),
            age,
            center_intr,
        );
    }

    if fx == FX_BOAT_WAKE {
        // Never draw water-plane wakes into the river's own planar reflection pass.
        if f.scene.z == 3. { return dead; }
        let wake_len = c2.x;
        let wake_hw = c2.y;
        let boat_hl = c2.z;
        let sea = c2.w;
        let v_aft = uv.y; // 0 = bow/amidships, 1 = far aft wake tail
        let dir_sign = select(-1., 1., c0.w >= 0.);
        // Curve each row of the wake along the actual river spline strictly aft of amidships!
        let offset_s = (boat_hl * 0.20 - v_aft * wake_len) * dir_sign;
        let pose = town_sample_path(c0, c1, c3, -1., offset_s);
        if pose.fade < 0.01 { return dead; }
        let spread = mix(0.88, wake_hw, pow(max(v_aft, 0.), 0.75));
        let x_m = pos.x * spread; // pos.x in [-1..1]
        var intr = vec3f(pose.pos.x, sea, pose.pos.z) + pose.right * x_m;
        intr.y += riverSwell(intr.xz).z * 0.9 + 0.025;
        let world = bendPoint(intr);
        var clip = f.vp * vec4f(world, 1.);
        clip.z -= 0.0000006 * clip.w;
        return Varying(
            clip,
            world,
            normalize(bendDirection(pose.fwd, intr)),
            uv,
            vec4f(tint.rgb, pose.fade),
            vec4f(f32(fx), wake_len, wake_hw, seed),
            vec3f(x_m, v_aft, boat_hl),
            c0.w,
            intr,
        );
    }

    if fx == FX_SHADOW {
        let ping_pong = c2.w;
        let pose = town_sample_path(c0, c1, c3, ping_pong, 0.);
        if pose.fade < 0.01 { return dead; }
        let hw = c2.x;
        let hl = c2.y;
        let intr = pose.pos + pose.right * (pos.x * hw) + pose.fwd * (pos.z * hl) + vec3f(0., 0.022, 0.);
        let world = bendPoint(intr);
        // Contact shadows are sub-pixel beyond 120 m; skip fragment work.
        if distance(f.eye_time.xyz, world) > 120. { return dead; }
        var clip = f.vp * vec4f(world, 1.);
        clip.z -= 0.0000005 * clip.w;
        return Varying(
            clip,
            world,
            normalize(bendDirection(vec3f(0., 1., 0.), intr)),
            uv,
            vec4f(tint.rgb, c2.z * pose.fade),
            vec4f(f32(fx), 0., seed, 0.),
            vec3f(pos.x, pos.z, 0.),
            0.,
            intr,
        );
    }

    if fx == FX_CAR_LIGHTS {
        let is_bike = c2.x > 0.5;
        let hw = c2.y;
        let hl = c2.z;
        let power = c2.w;
        let pose = town_sample_path(c0, c1, c3, 0., 0.);
        if pose.fade < 0.01 || f.air.x > 0.96 { return dead; }
        // Quad extends far ahead for headlight beam & puddles and behind for ruby taillight streaks.
        let reach_fwd = select(13.5, 6.5, is_bike);
        let reach_aft = select(9.5, 4.5, is_bike);
        let reach_side = select(3.2, 1.5, is_bike);
        let z_m = mix(-hl - reach_aft, hl + reach_fwd, uv.y);
        let x_m = (uv.x * 2. - 1.) * reach_side;
        let intr = pose.pos + pose.right * x_m + pose.fwd * z_m + vec3f(0., 0.028, 0.);
        let world = bendPoint(intr);
        var clip = f.vp * vec4f(world, 1.);
        clip.z -= 0.0000008 * clip.w;
        return Varying(
            clip,
            world,
            normalize(bendDirection(pose.fwd, intr)),
            uv,
            vec4f(tint.rgb, power * pose.fade),
            vec4f(f32(fx), select(0., 1., is_bike), hw, hl),
            vec3f(x_m, z_m, seed),
            reach_fwd,
            intr,
        );
    }

    if fx == FX_TRAIN_BEAM {
        let pose = town_sample_path(c0, c1, c3, 0., 0.);
        if pose.fade < 0.01 || f.air.x > 0.94 { return dead; }
        let beam_len = c2.x;
        let beam_hw = c2.y;
        let loco_hl = c2.z;
        let power = c2.w;
        // Short pale white headlight beam hugging the railway cut ahead of the locomotive nose.
        let z_m = mix(loco_hl * 0.92, loco_hl + beam_len, uv.y);
        let spread = mix(0.32, 1.0, uv.y);
        let x_m = (uv.x * 2. - 1.) * beam_hw * spread;
        let intr = pose.pos + pose.right * x_m + pose.fwd * z_m + vec3f(0., 0.36, 0.);
        let world = bendPoint(intr);
        var clip = f.vp * vec4f(world, 1.);
        clip.z -= 0.0000020 * clip.w;
        return Varying(
            clip,
            world,
            normalize(bendDirection(pose.fwd, intr)),
            uv,
            vec4f(tint.rgb, power * pose.fade),
            vec4f(f32(fx), beam_len, beam_hw, seed),
            vec3f(uv.x * 2. - 1., uv.y, 0.),
            0.,
            intr,
        );
    }

    return dead;
}

// The tilt of the stone, its puddle and how much light it returns, coursed like
// setts() in township.wgsl and faded out as early.
fn road_wetness(p: vec2f, pixel: f32) -> vec4f {
    let settle = fibres(p * 0.41 + 5.) * 0.46 + fibres(p * 1.13 + 17.) * 0.36 + fibres(p * 3.1) * 0.18;
    let level = mix(0.36, 0.49, 0.55 + 0.45 * f.fabric.y) + 0.05 * f.storm[0].x;
    let puddle = smoothstep(-0.02, 0.06, level - settle) * (1. - f.weather.y);
    // Cobble arch grain breaks reflections into shimmering wet streaks.
    let fine = 1. - smoothstep(0.016, 0.05, pixel);
    let arch = (fract(p.x / 1.46) - 0.5) * 2.;
    let y = p.y + 0.34 * (1. - arch * arch) + 0.03 * (fibres(p * 1.3) - 0.5);
    let row = floor(y / 0.108);
    let x = p.x / 0.112 + 0.5 * fract(row * 0.5) * 2. + 0.35 * grain(vec2f(row, 3.));
    let q = vec2f(fract(x), fract(y / 0.108)) - 0.5;
    let tilt = mix(q * 0.55 * fine, vec2f(fibres(p * 7. + f.eye_time.w * 0.2) - 0.5) * 0.03, puddle);
    let joint = smoothstep(0.34, 0.48, max(abs(q.x), abs(q.y)));
    let stone = 0.45 + 0.9 * grain(vec2f(floor(x), row));
    let soil = 1. - 0.5 * smoothstep(0.44, 0.72, fibres(p * 0.31 + 11.) * 0.6 + fibres(p * 1.9) * 0.4);
    return vec4f(tilt.x, tilt.y, puddle, mix(0.8, stone * (1. - 0.7 * joint), fine) * soil);
}

fn wet_streak(eye: vec3f, n: vec3f, to_bulb: vec3f, rough: f32) -> f32 {
    let d2 = max(0.08, dot(to_bulb, to_bulb));
    let l = to_bulb * inverseSqrt(d2);
    let nl = saturate(dot(n, l));
    if nl <= 0. { return 0.; }
    let hv = eye + l;
    let h = hv * inverseSqrt(max(1e-8, dot(hv, hv)));
    let nh = saturate(dot(n, h));
    let a = rough + 0.045 * inverseSqrt(d2);
    let a2 = a * a;
    let denom = nh * nh * (a2 - 1.) + 1.;
    let ggx = a2 / (3.14159 * denom * denom);
    let fresnel = 0.04 + 0.96 * pow(1. - saturate(dot(h, eye)), 4.0);
    return min(ggx * fresnel * nl / (0.45 + d2 * 0.35), 4.5);
}

@fragment fn townFxPixel(v: Varying) -> @location(0) vec4f {
    let pixel = max(length(dpdx(v.p)), length(dpdy(v.p)));
    if clipped(v.p) { discard; }
    let fx = u32(round(v.params.x));

    if fx == FX_SHADOW {
        let r2 = dot(v.local.xy, v.local.xy);
        if r2 >= 1.0 { discard; }
        let soft = pow(max(1. - smoothstep(0.06, 1.0, r2), 0.), 1.35);
        let day_keep = select(1. - 0.35 * f.air.x, 1.0, f.air.x > 0.);
        let alpha = soft * v.tint.a * 1.15 * day_keep;
        return vec4f(vec3f(0.004, 0.004, 0.007), saturate(alpha));
    }

    if fx == FX_SMOKE {
        let q = v.local.xy;
        let r = length(q);
        if r >= 0.99 { discard; }
        let age = v.params.y;
        let seed = v.params.z;
        let t = f.eye_time.w;
        // Multi-octave swirling wisp noise so smoke reads as delicate curls, never cotton balls.
        let p = q * 2.1 + vec2f(seed * 41.3 - t * 0.16, seed * 19.7 - age * 1.45);
        let n1 = fibres(p);
        let n2 = fibres(p * 2.35 + vec2f(n1, -n1) * 1.45);
        let n3 = fibres(p * 5.2 + n2 * 1.8);
        let wisp = n1 * 0.50 + n2 * 0.32 + n3 * 0.18;
        let mask = (1. - smoothstep(0.18, 0.98, r + 0.36 * (0.5 - wisp))) * smoothstep(0.24, 0.78, wisp + 0.18 * (1. - r));
        let env = smoothstep(0.0, 0.10, age) * pow(max(1. - age, 0.), 1.18);
        let alpha = mask * env * v.tint.a;
        if alpha < 0.003 { discard; }
        let night = 1. - 0.88 * f.air.x;
        // Warm amber town glow lights the lower underside; cool moonlight rims the upper edge.
        let height_frac = saturate(v.local.z);
        let town_warm = gas_hue() * (0.32 * exp(-height_frac * 1.7) * (0.55 - 0.45 * q.y)) * night;
        let moon_cool = mix(vec3f(0.055, 0.072, 0.125), vec3f(0.19, 0.23, 0.31), saturate(0.45 + 0.45 * q.y + 0.35 * (wisp - 0.5)));
        // In daylight keep smoke faint and warm-neutral sunlit rather than blue smears on hills.
        let day_smoke = mix(vec3f(0.44, 0.43, 0.41), vec3f(0.64, 0.62, 0.59), wisp) * (0.60 + 0.40 * key_colour());
        let color = mix(moon_cool * (0.65 + 0.55 * wisp) + town_warm, day_smoke, f.air.x);
        let aired = outdoor_air(v, color);
        let day_fade = mix(1.0, 0.28, smoothstep(0.15, 0.85, f.air.x));
        let dist = distance(f.eye_time.xyz, v.p);
        return vec4f(aired, alpha * day_fade * exp(-0.007 * max(0., dist - 28.)));
    }

    if fx == FX_BOAT_WAKE {
        let x_m = v.local.x;
        let v_aft = v.local.y;
        let boat_hl = v.local.z;
        let t = f.eye_time.w;
        let seed = v.params.w;
        let wake_len = v.params.y;
        let dist_aft = v_aft * wake_len;
        // Smooth boundary fades keep every ripple strictly inside the ribbon (zero hard quad edges).
        let edge_u = 1. - smoothstep(0.56, 0.96, abs(v.uv.x * 2. - 1.));
        let edge_v = smoothstep(0.03, 0.15, v_aft) * (1. - smoothstep(0.64, 0.98, v_aft));
        let env = edge_u * edge_v * v.tint.a;
        if env < 0.005 { discard; }

        // Delicate narrow Kelvin V-wake arms well inside wake_hw (max arm_x = 2.18 m < 2.85 m).
        let arm_x = 0.30 + dist_aft * 0.130;
        let d_arm = abs(abs(x_m) - arm_x);
        let p_noise = v.intrinsic.xz * 2.4 - vec2f(t * 0.55, t * 0.22);
        let n1 = fibres(p_noise + seed * 17.);
        let n2 = fibres(p_noise * 3.6 + n1 * 1.7);
        let n3 = fibres(p_noise * 8.5 - n2 * 1.4);
        let froth_tex = smoothstep(0.40, 0.86, 0.42 * n1 + 0.36 * n2 + 0.22 * n3);
        let arm_w = 0.072 + dist_aft * 0.020;
        let arm_q = d_arm / arm_w;
        let v_arm = exp(-(arm_q * arm_q));
        // Fine feathered ripples trailing slightly inside the V-arms.
        let rip_s = 0.5 + 0.5 * sin(d_arm * 16.0 - dist_aft * 2.4 + n1 * 2.6);
        let ripple = (rip_s * rip_s)
            * exp(-d_arm * 2.4) * step(abs(x_m), arm_x + 0.12) * (1. - smoothstep(0.42, 0.90, v_aft));
        // Compact stern prop wash immediately behind the transom.
        let stern_d = max(0., dist_aft - boat_hl * 0.72);
        let boil_q = x_m / (0.18 + stern_d * 0.038);
        let boil = exp(-(boil_q * boil_q))
            * smoothstep(boat_hl * 0.58, boat_hl * 0.92, dist_aft)
            * exp(-stern_d * 0.34);
        let foam = saturate(v_arm * (0.30 + 0.58 * froth_tex) + boil * (0.28 + 0.52 * froth_tex) + ripple * 0.15 * froth_tex) * env;

        // Warm boat lantern & cabin glow dancing along the rippled wake at night only.
        let night = 1. - smoothstep(0.18, 0.76, f.air.x);
        let glow_q = x_m / 0.82;
        let glow_env = exp(-(glow_q * glow_q)) * exp(-dist_aft * 0.34) * env * night;
        let shimmer = 0.38 + 1.05 * pow(max(0., n2 * 0.6 + n3 * 0.4), 2.6);

        // Straight-alpha water-tinted foam (never divide by alpha, never a white sheet).
        let night_foam = vec3f(0.14, 0.20, 0.28) * (0.58 + 0.68 * froth_tex);
        let day_foam = vec3f(0.28, 0.33, 0.38) * (0.65 + 0.35 * key_colour()) * (0.60 + 0.55 * froth_tex);
        let foam_col = mix(night_foam, day_foam, f.air.x);
        let warm_mix = saturate(glow_env * shimmer * 1.15);
        let out_col = mix(foam_col, v.tint.rgb * 0.92, warm_mix) + v.tint.rgb * glow_env * shimmer * 0.34;
        let alpha = saturate(foam * mix(0.42, 0.24, f.air.x) + glow_env * shimmer * 0.22);
        if alpha < 0.006 { discard; }
        return vec4f(outdoor_air(v, out_col), alpha);
    }

    if fx == FX_CAR_LIGHTS {
        let is_bike = v.params.y > 0.5;
        let hw = v.params.z;
        let hl = v.params.w;
        let x_m = v.local.x;
        let z_m = v.local.y;
        let night = 1. - 0.94 * f.air.x;
        if night < 0.02 { discard; }

        let up = normalize(bendDirection(vec3f(0., 1., 0.), v.intrinsic));
        let fwd = normalize(v.n);
        let cr_r = cross(up, fwd);
        let right = cr_r * inverseSqrt(max(1e-8, dot(cr_r, cr_r)));
        let eye = normalize(f.eye_time.xyz - v.p);

        let wet = road_wetness(v.intrinsic.xz, pixel);
        let n_wet = normalize(up + right * wet.x * 0.24 + fwd * wet.y * 0.24);
        let puddle = wet.z;
        // Wet stone gives back a third of the beam at most. The rest is in the streaks.
        let cobble = 0.34 * mix(wet.w, 0.3, puddle);
        let rough = mix(0.28, 0.075, puddle);
        let film = mix(0.48, 1.0, puddle);

        let bulb_x = select(hw * 0.68, 0.0, is_bike);
        let bulb_y = select(0.64, 0.72, is_bike);
        var light = vec3f(0.);

        // 1. Twin warm headlamps (+Z ahead of nose): additive cobble beam pool + wet specular streaks!
        let ahead = z_m - hl;
        if ahead > -0.25 {
            let spread = select(0.36 + 0.24 * max(0., ahead), 0.22 + 0.18 * max(0., ahead), is_bike);
            let cl_q = (x_m + bulb_x) / spread;
            let cr_q = (x_m - bulb_x) / spread;
            let cone_l = exp(-(cl_q * cl_q));
            let cone_r = exp(-(cr_q * cr_q));
            let beam = select(0.55 * (cone_l + cone_r), cone_l, is_bike)
                * smoothstep(-0.15, 0.55, ahead)
                * exp(-max(0., ahead) * select(0.20, 0.36, is_bike));
            let diff = beam * cobble * mix(0.52, 0.24, puddle) * select(0.62, 0.38, is_bike);

            // Real view-dependent glossy streaks on wet cobbles & puddles from each headlamp bulb.
            let to_l = right * (-bulb_x - x_m) + fwd * (hl - z_m) + up * bulb_y;
            let to_r = right * (bulb_x - x_m) + fwd * (hl - z_m) + up * bulb_y;
            let spec = select(
                wet_streak(eye, n_wet, to_l, rough) + wet_streak(eye, n_wet, to_r, rough),
                wet_streak(eye, n_wet, to_l, rough) * 0.60,
                is_bike,
            ) * film * smoothstep(-0.15, 0.35, ahead) * select(0.85, 0.55, is_bike);
            light += vec3f(1.0, 0.78, 0.42) * (diff + spec);
        }

        // 2. Twin ruby-crimson taillights (-Z behind rear): additive wet-cobble red streaks, never a flat rug!
        let behind = -hl - z_m;
        if behind > -0.25 {
            let spread_r = select(0.26 + 0.16 * max(0., behind), 0.18 + 0.12 * max(0., behind), is_bike);
            let tl_q = (x_m + bulb_x) / spread_r;
            let tr_q = (x_m - bulb_x) / spread_r;
            let tail_l = exp(-(tl_q * tl_q));
            let tail_r = exp(-(tr_q * tr_q));
            let wash = select(0.50 * (tail_l + tail_r), tail_l, is_bike)
                * smoothstep(-0.15, 0.30, behind)
                * exp(-max(0., behind) * select(0.45, 0.65, is_bike))
                * cobble * select(0.20, 0.12, is_bike);

            let to_tl = right * (-bulb_x - x_m) + fwd * (-hl - z_m) + up * bulb_y;
            let to_tr = right * (bulb_x - x_m) + fwd * (-hl - z_m) + up * bulb_y;
            let red_spec = select(
                wet_streak(eye, n_wet, to_tl, rough) + wet_streak(eye, n_wet, to_tr, rough),
                wet_streak(eye, n_wet, to_tl, rough) * 0.45,
                is_bike,
            ) * film * (0.35 + 0.65 * cobble) * smoothstep(-0.15, 0.25, behind) * select(0.95, 0.48, is_bike);
            light += vec3f(1.0, 0.08, 0.05) * (wash + red_spec);
        }

        // Soft boundary fade & pure atmospheric transmittance (never add fog in additive pass).
        let edge_x = 1. - smoothstep(0.68, 1.0, abs(v.uv.x * 2. - 1.));
        let edge_y = smoothstep(0.0, 0.12, v.uv.y) * (1. - smoothstep(0.86, 1.0, v.uv.y));
        let air_t = exp(-0.004 * max(0., distance(f.eye_time.xyz, v.p) - 14.) * (0.3 + f.air.y));
        // The beam falls on the road only. Past the quay wall the ground drops away.
        let at = v.intrinsic.xz;
        let ground = 0.25 * (waterCell(at + vec2f(0.3, 0.3)).x + waterCell(at + vec2f(-0.3, 0.3)).x
            + waterCell(at + vec2f(0.3, -0.3)).x + waterCell(at - vec2f(0.3, 0.3)).x);
        let level = 1. - smoothstep(0.12, 0.5, abs(ground - v.intrinsic.y));
        let fold_calm = 1. - 0.65 * smoothstep(0.01, 0.06, abs(f.bend.z));
        light *= night * v.tint.a * 1.45 * edge_x * edge_y * air_t * level * fold_calm;
        if max(light.r, max(light.g, light.b)) < 0.003 { discard; }
        return vec4f(light, 1.0);
    }

    if fx == FX_TRAIN_BEAM {
        let night = 1. - smoothstep(0.18, 0.72, f.air.x);
        if night < 0.02 { discard; }
        let forest = train_forest_cover(v.intrinsic, 0.15);
        if forest > 0.68 { discard; }
        let forest_vis = 1. - smoothstep(0.10, 0.68, forest);
        let lat = v.local.x; // [-1..1] across cone
        let along = v.local.y; // [0..1] from nose forward
        let cone = exp(-(lat * lat) * (2.6 + 1.4 * along))
            * smoothstep(0.0, 0.08, along)
            * exp(-along * 2.9)
            * (1. - smoothstep(0.76, 1.0, along));
        let ground_tex = 0.70 + 0.30 * fibres(v.intrinsic.xz * 1.2 + 5.1);
        let dist = distance(f.eye_time.xyz, v.p);
        let air_t = exp(-0.0018 * max(0., dist - 40.) * (0.4 + f.air.y));
        let light = v.tint.rgb * cone * ground_tex * forest_vis * night * v.tint.a * 0.82 * air_t;
        if max(light.r, max(light.g, light.b)) < 0.002 { discard; }
        return vec4f(light, 1.0);
    }

    discard;
    return vec4f(0.);
}

// Occasional human silhouette walking past a lit residential window in township.wgsl.
// Respects the dream clock (f.eye_time.w) and passes behind mullions and curtains.
fn town_window_walker(
    colour: vec3f,
    mean: vec3f,
    q: vec2f,
    slope: vec2f,
    half_w: f32,
    lo_y: f32,
    id: vec2f,
    aa: f32,
    pixel: f32,
    front: bool,
) -> vec3f {
    let vis = 1. - smoothstep(0.06, 0.16, pixel);
    if !front || vis <= 0.01 { return colour; }
    let luma = dot(mean, vec3f(0.3, 0.5, 0.2));
    if luma < 0.04 { return colour; }
    let h0 = grain(id + vec2f(17.3, 53.1));
    if h0 < 0.64 { return colour; }
    let h1 = grain(id + vec2f(91.7, 11.4));
    let period = 11.0 + 13.0 * h1;
    let phase = fract(f.eye_time.w / period + h0 * 17.3);
    // Cross the window during the active 56% of the cycle so several windows are mid-cross at once.
    if phase > 0.56 { return colour; }
    let u = phase / 0.56;
    let dir = select(-1., 1., fract(h1 * 19.3) > 0.5);
    let x_pos = dir * mix(-half_w * 1.38, half_w * 1.38, u);
    let step_bob = abs(sin(u * 15.7)) * 0.038;
    let m = q + slope * 0.52 - vec2f(x_pos, 0.);
    let base_y = lo_y - 0.22 + step_bob;
    let head = length((m - vec2f(0., base_y + 1.38)) * vec2f(1.12, 1.0)) - 0.115;
    let neck = boxed(m - vec2f(0., base_y + 1.21), vec2f(0.050, 0.095));
    let torso = length(vec2f(m.x * 1.02, max(0., abs(m.y - base_y - 0.64) - 0.42))) - 0.220;
    let sil = proud(min(head, min(neck, torso)), aa * 1.4) * vis;
    return mix(colour, colour * 0.05 + mean * 0.02, sil);
}
