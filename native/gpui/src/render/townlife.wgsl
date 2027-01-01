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
    gait: f32,
}

// People on foot walk to the end of their path, turn around where they stand
// and walk back. passers.rs follows the same rule, and a test holds it to this
// number of seconds from one leg to the next.
const TOWN_REST: f32 = 3.2;
// Every party turns at a place of its own, `c3.xy` metres from the ends.
fn town_stroll(c0: vec4f, c1: vec4f, c3: vec4f, total: f32) -> TownPose {
    let span = total - c3.x - c3.y;
    let rest = c0.w * TOWN_REST;
    let soft = rest * 0.25;
    let ahead = c1.x + c0.w * f.eye_time.w;
    let leg = floor(ahead / (span + rest));
    let x = ahead - leg * (span + rest) - rest * 0.5;
    // Slow to a stop at both ends.
    let from_start = clamp(x + soft, 0., 2. * soft);
    let to_end = clamp(span - x + soft, 0., 2. * soft);
    var s = select(x, from_start * from_start / (4. * soft), x < soft);
    s = select(s, span - to_end * to_end / (4. * soft), x > span - soft);
    let turned = smoothstep(0., 1., select((x - span - soft) / (2. * soft), 1. + (x + soft) / (2. * soft), x < 0.));
    let back = leg - 2. * floor(leg * 0.5) > 0.5;
    var pose = town_on_path(c0, c3.x + select(s, span - s, back));
    let yaw = 3.14159265 * (turned + select(0., 1., back != (x < 0.)));
    pose.fwd = normalize(vec3f(pose.fwd.x, 0., pose.fwd.z));
    pose.fwd = vec3f(pose.fwd.x * cos(yaw) + pose.fwd.z * sin(yaw), 0., pose.fwd.z * cos(yaw) - pose.fwd.x * sin(yaw));
    pose.right = vec3f(pose.fwd.z, 0., -pose.fwd.x);
    pose.up = vec3f(0., 1., 0.);
    pose.pos += pose.right * c1.y + pose.fwd * c1.z;
    pose.travel = leg * span + s;
    pose.gait = min(from_start, to_end) / (2. * soft);
    return pose;
}
// The point `s` metres along a path and the directions there.
fn town_on_path(c0: vec4f, s: f32) -> TownPose {
    let start = u32(round(c0.x));
    let count = u32(round(c0.y));
    let uf = clamp(s / c0.z, 0., f32(count - 1u) - 0.0005);
    let i = u32(floor(uf));
    let frac = fract(uf);
    let p0 = town_paths[start + i].xyz;
    let p1 = town_paths[start + i + 1u].xyz;
    let pm = town_paths[start + select(i - 1u, 0u, i == 0u)].xyz;
    let p2 = town_paths[start + min(i + 2u, count - 1u)].xyz;
    let t0 = normalize(p1 - pm + vec3f(0., 0., 1e-6));
    let t1 = normalize(p2 - p0 + vec3f(0., 0., 1e-6));
    let fwd = normalize(mix(t0, t1, frac));
    return TownPose(mix(p0, p1, frac), fwd, vec3f(1., 0., 0.), vec3f(0., 1., 0.), 1., 0., s, 1.);
}
fn town_sample_path(c0: vec4f, c1: vec4f, c3: vec4f, mode: f32, extra_s: f32) -> TownPose {
    let count = u32(round(c0.y));
    if count < 2u {
        let yaw = c3.w;
        let fwd = vec3f(sin(yaw), 0., cos(yaw));
        let right = vec3f(cos(yaw), 0., -sin(yaw));
        return TownPose(c3.xyz + vec3f(0., c1.z, 0.), fwd, right, vec3f(0., 1., 0.), 1., 0., 0., 0.);
    }
    let speed = c0.w;
    let total = f32(count - 1u) * c0.z;
    let t = f.eye_time.w;
    let travel = abs(speed) * t;
    var s = 0.;
    var dir_sign = select(-1., 1., speed >= 0.);
    var fade = 1.;
    if mode > 0.5 {
        return town_stroll(c0, c1, c3, total);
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
        } else if mode < -0.5 {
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
    var pose = town_on_path(c0, s);
    pose.fwd *= dir_sign;
    let fwd = pose.fwd;
    let horiz = normalize(vec3f(fwd.x, 0., fwd.z) + vec3f(1e-6, 0., 0.));
    pose.right = vec3f(horiz.z, 0., -horiz.x);
    pose.up = normalize(cross(fwd, pose.right));
    pose.pos += pose.right * c1.y + vec3f(0., c1.z, 0.);
    pose.fade = fade;
    pose.travel = travel;
    return pose;
}

// A colour that passers.rs packed into one number.
fn town_swatch(packed: f32) -> vec3f {
    return unpack4x8unorm(u32(packed)).xyz;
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
        let pose = town_sample_path(c0, c1, c3, select(0., c2.w, kind == TL_PERSON), 0.);
        let scale = c1.w;
        // A rider steps out of the mesh and leaves the bicycle.
        let body = kind == TL_PERSON || (kind == TL_CYCLIST && part >= 3u && part <= 5u);
        fade = pose.fade * select(1., motion.w, body);
        // What passers.rs chose for the person this stands in for.
        let looks = u32(c2.x);
        let cloth = vec3f((vec3u(looks) >> vec3u(4u, 10u, 16u)) & vec3u(63u)) / 63.;

        if kind == TL_PERSON {
            let has_umb = (looks & 1u) != 0u;
            if part >= 7u && ((looks >> (part - 7u)) & 1u) == 0u {
                return Varying(vec4f(0., 0., 2., 1.), vec3f(0.), vec3f(0., 1., 0.), uv, vec4f(0.), vec4f(0.), vec3f(0.), 0., vec3f(0.));
            }
            // Material zones via uv.x: coat, dark trouser/shoe, skin, hair, scarf/umbrella.
            if uv.x < 0.25 {
                out_color = tint.rgb;
            } else if uv.x > 0.90 {
                out_color = inst_params.rgb;
            } else if uv.x > 0.70 {
                out_color = town_swatch(inst_params.w);
            } else if uv.x > 0.50 {
                out_color = town_swatch(tint.w);
            } else if part == 8u {
                out_color = tint.rgb * 0.85;
            } else if part < 4u && w < 0.99 {
                // A skirt ends above bare shins.
                out_color = select(cloth, town_swatch(tint.w), (looks & 8u) != 0u && w > 0.6);
            }
            // A hat and long hair turn with the head.
            let part = select(part, 1u, part > 7u);
            if act == 0u {
                // Real walk cycle driven by accumulated travel distance.
                let ph = pose.travel * c2.y + c2.z;
                let swing = sin(ph) * pose.gait;
                let lift = abs(swing);
                let bob = lift * 0.032;
                let twist = swing * 0.065;
                if part == 2u || part == 3u {
                    let leg_ph = select(ph + 3.14159265, ph, part == 2u);
                    let hip_a = sin(leg_ph) * 0.44 * pose.gait;
                    let knee_a = max(0., -cos(leg_ph)) * 0.48 * pose.gait;
                    let hx = select(0.092, -0.092, part == 2u);
                    if w > 0.48 {
                        lp = rot_x(lp, vec3f(hx, 0.45, 0.), knee_a * smoothstep(0.45, 0.65, w));
                        ln = rot_x_n(ln, knee_a * smoothstep(0.45, 0.65, w));
                    }
                    lp = rot_x(lp, vec3f(hx, 0.86, 0.), hip_a);
                    ln = rot_x_n(ln, hip_a);
                } else if part == 4u {
                    // The skirt opens before and behind, or the knees come through it.
                    let sway = swing * 0.056 * w * clamp(-lp.x * 12., -1., 1.);
                    lp.z += sway + lift * 0.15 * w * clamp(lp.z * 12., -1., 1.);
                } else if part == 5u {
                    let arm_a = -swing * 0.34;
                    lp = rot_x(lp, vec3f(-0.180, 1.34, 0.), arm_a);
                    ln = rot_x_n(ln, arm_a);
                } else if part == 6u {
                    let arm_a = select(swing * 0.34, -0.68 + swing * 0.04, has_umb);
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
            if part == 0u || part == 7u || rough > 1. {
                out_color = tint.rgb;
            }
            if part == 2u || part == 3u {
                let axle = vec3f(0., CAR_ARCH.x, select(-CAR_AXLE, CAR_AXLE, part == 2u));
                let spin = pose.travel / (CAR_ARCH.x * scale);
                lp = rot_x(lp, axle, spin);
                ln = rot_x_n(ln, spin);
            }
            // The fragment program needs to know where the car points.
            emissive = atan2(pose.fwd.x, pose.fwd.z);
            // Subtle cobble-road suspension tremor on the sprung chassis.
            if part != 2u && part != 3u {
                lp.y += 0.004 * sin(pose.travel * 5.8 + seed * 19.);
            }
            lp *= scale;
            world_intrinsic = pose.pos + pose.right * lp.x + pose.up * lp.y + pose.fwd * lp.z;
            n_intrinsic = normalize(pose.right * ln.x + pose.up * ln.y + pose.fwd * ln.z);
        } else if kind == TL_CYCLIST {
            if body {
                out_color = select(cloth, town_swatch(tint.w), uv.x > 0.50 && uv.x < 0.70);
            }
            if part == 1u {
                let spin = pose.travel / 0.33;
                lp = rot_x(lp, vec3f(0., 0.33, 0.54), spin);
                ln = rot_x_n(ln, spin);
            } else if part == 2u {
                let spin = pose.travel / 0.33;
                lp = rot_x(lp, vec3f(0., 0.33, -0.54), spin);
                ln = rot_x_n(ln, spin);
            } else if part == 4u || part == 5u {
                let crank = pose.travel / 0.58 + select(0., 3.14159265, part == 4u);
                lp.y += cos(crank) * 0.165 * w;
                lp.z += sin(crank) * 0.165 * w;
            } else if part == 8u {
                let spin = pose.travel / 0.58;
                lp = rot_x(lp, vec3f(0., 0.30, -0.06), spin);
                ln = rot_x_n(ln, spin);
            } else if part == 9u {
                let crank = pose.travel / 0.58 + 3.14159265 * w;
                lp += vec3f(0., cos(crank), sin(crank)) * 0.165;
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
    // A car keeps its heading there, and its lamps go with its body.
    emissive *= select(fade * fade, 1., kind == TL_CAR);

    let world = bendPoint(world_intrinsic);
    let n_bent = normalize(bendNormal(n_intrinsic, world_intrinsic));
    let clip = f.vp * vec4f(world, 1.);
    return Varying(
        clip,
        world,
        n_bent,
        uv,
        vec4f(out_color, fade),
        vec4f(rough, metal, f32(part) + select(0., 0.4 * seed, kind == TL_CAR), f32(kind)),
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

// Town cars. cars.rs builds the same measures and a test there compares them.
const CAR_WIDE = 0.79;
const CAR_AXLE = 1.27;
const CAR_ARCH = vec2f(0.315, 0.372);
const CAR_BELT = 0.955;
const CAR_SCUTTLE = 0.93;
const CAR_SCREEN = vec3f(0.7, 0.27, 0.13);
const CAR_CABIN = vec2f(0.625, 0.515);
const CAR_GRILLE = vec3f(0.335, 0.125, 0.575);
const CAR_HEADLAMP = vec2f(0.745, 0.68);
const CAR_TAIL_LAMP = vec2f(0.8, 0.655);

fn round_max(a: f32, b: f32, k: f32) -> f32 {
    let h = max(k - abs(a - b), 0.) / k;
    return max(a, b) + h * h * k * 0.25;
}

// The frame of a car in the folded world, and the light around it.
struct CarView {
    right: vec3f,
    up: vec3f,
    fwd: vec3f,
    lamps: vec3f,
    night: f32,
}

// What lies along a ray from the car: wet road, the shopfronts on one side, the
// river on the other, roofs and sky. Chrome and lacquer are drawn with this, and
// so is the street behind the cabin. spread is the angle that one pixel covers.
fn car_street(v: Varying, c: CarView, ray: vec3f, spread: f32) -> vec3f {
    let h = dot(ray, c.up);
    let day = f.air.x;
    let sky = roof_sky(ray, c.up);
    // The road under the bumpers lies in the shade of the car.
    let road = mix(vec3f(0.011, 0.011, 0.016) + c.lamps * 0.045, vec3f(0.17, 0.16, 0.15), day)
        * mix(1., 0.25, smoothstep(0.05, -0.75, h));
    let side = dot(ray, c.right);
    let out = sign(side);
    let heading = vec2f(sin(v.satin), cos(v.satin));
    let across = vec2f(heading.y, -heading.x) * out;
    let open = waterCell(v.intrinsic.xz + across * 9.).x < v.intrinsic.y - v.local.y - 0.9;
    let run = select(4.6, 42., open) / max(abs(side), 0.04);
    let y = v.local.y + h * run;
    let s = dot(v.intrinsic.xz, heading) + dot(ray, c.fwd) * run;
    let aa = clamp(run * spread, 0.05, 1.6);
    let bay = floor(s / 3.3);
    let roofline = select(8.2, 9.5, open) + 1.7 * grain(vec2f(floor(s / 7.), out));
    // A tall shop window in every bay, and two small ones on each floor above.
    let shop = vec2f(abs(fract(s / 3.3) - 0.5) * 3.3 - 1.25, abs(y - 1.62) - 0.92);
    let room = vec2f(fract(s / 1.65) - 0.5, fract((y - 3.1) / 2.9) - 0.42);
    let pane = vec2f(abs(room.x) * 1.65 - 0.36, abs(room.y) * 2.9 - 0.72);
    let id = vec2f(floor(s / 1.65), floor((y - 3.1) / 2.9) + 11. * out);
    let lit_shop = (1. - smoothstep(-aa, aa, max(shop.x, shop.y))) * step(0.22, grain(vec2f(bay, out)));
    let lit_room = (1. - smoothstep(-aa, aa, max(pane.x, pane.y))) * step(3.1, y) * step(0.56, grain(id));
    let warm = vec3f(1.0, 0.66, 0.34);
    let stone = mix(vec3f(0.020, 0.017, 0.022) + c.lamps * 0.10 * exp(-0.25 * abs(y - 2.)), vec3f(0.34, 0.31, 0.27), day);
    // Goods stand dark along the foot of a shop window. Over the river they are points.
    let goods = select(1.25 * mix(0.35, 1., smoothstep(0.8, 2.2, y)), 0.12, open);
    let wall = stone + warm * (lit_shop * goods + lit_room * select(0.42, 0.20, open)) * c.night;
    var far = mix(wall, sky, smoothstep(-aa, aa, y - roofline));
    if open {
        // Under the far quay the same lights lie broken on the water.
        let river = mix(vec3f(0.016, 0.018, 0.034), vec3f(0.16, 0.22, 0.28), day);
        far = mix(river + warm * 0.10 * c.night * smoothstep(-2.6, 0., y), far, smoothstep(-aa, aa, y));
    }
    let edge = 0.012 + spread;
    return mix(road, far, smoothstep(-edge, edge, h + select(0.28 / max(run, 1.), 0., open)));
}

// Where a ray meets an ellipsoid, in lengths of d.
fn ray_egg(p: vec3f, d: vec3f, at: vec3f, half: vec3f) -> f32 {
    let o = (p - at) / half;
    let r = d / half;
    let a = dot(r, r);
    let b = dot(o, r);
    let q = b * b - a * (dot(o, o) - 1.);
    return select(1e3, (-b - sqrt(max(q, 0.))) / a, q > 0. && b < 0.);
}

// A round bar from a to b, open at the ends.
fn ray_bar(p: vec3f, d: vec3f, a: vec3f, b: vec3f, r: f32) -> f32 {
    let ba = b - a;
    let oa = p - a;
    let bb = dot(ba, ba);
    let bd = dot(ba, d);
    let bo = dot(ba, oa);
    let k = vec3f(bb * dot(d, d) - bd * bd, bb * dot(d, oa) - bo * bd, bb * (dot(oa, oa) - r * r) - bo * bo);
    let h = k.y * k.y - k.x * k.z;
    let t = (-k.y - sqrt(max(h, 0.))) / k.x;
    let y = bo + t * bd;
    return select(1e3, t, h > 0. && t > 0. && y > 0. && y < bb);
}

// Somebody who sits at x and faces z behind a pane of glass: pigment and shade,
// and how far along the ray. The face is painted on an egg with a nose. hand is
// where the one at the right is, from between the hips.
fn seated(p: vec3f, d: vec3f, x: f32, own: f32, gaze: f32, hand: vec3f, hatted: bool, far: f32) -> vec4f {
    let chest = vec3f(x, 0.84, 0.02);
    // Most sightlines pass by.
    if ray_egg(p, d, vec3f(x, 1.02, 0.14), vec3f(0.34, 0.44, 0.36)) >= far { return vec4f(0., 0., 0., 1e3); }
    let lady = own > 0.52;
    let turn = gaze + 0.25 * sin(f.eye_time.w * 0.37 + own * 40.);
    let ahead = vec3f(sin(turn), 0., cos(turn));
    let skull = vec3f(x, 1.165, 0.05);
    let half = vec3f(0.076, 0.108, 0.092);
    let head = ray_egg(p, d, skull, half);
    let nose = ray_egg(p, d, skull + ahead * 0.088 - vec3f(0., 0.016, 0.), vec3f(0.013, 0.024, 0.019));
    let neck = ray_bar(p, d, vec3f(x, 1.0, 0.02), vec3f(x, 1.12, 0.035), 0.050);
    let hair = ray_egg(p, d, skull - ahead * select(0.014, 0.022, lady) + vec3f(0., select(0.022, 0.004, lady), 0.), half * select(vec3f(1.07, 1.02, 1.05), vec3f(1.20, 1.10, 1.10), lady));
    let crown = ray_egg(p, d, skull + vec3f(0., 0.075, -0.008), vec3f(0.084, 0.064, 0.100));
    let brim = ray_egg(p, d, skull + vec3f(0., 0.062, 0.), select(vec3f(0.128, 0.008, 0.142), vec3f(0.104, 0.014, 0.118), lady));
    let felt = select(1e3, min(crown, brim), hatted);
    var body = min(ray_egg(p, d, chest, vec3f(0.205, 0.235, 0.12)), ray_egg(p, d, chest + vec3f(0., 0.12, 0.), vec3f(0.215, 0.085, 0.095)));
    body = min(body, ray_bar(p, d, vec3f(x, 0.46, 0.0), vec3f(x, 0.86, 0.015), 0.128));
    var arms = 1e3;
    var hands = 1e3;
    for (var side = -1.; side < 2.; side += 2.) {
        let palm = vec3f(x + side * hand.x, hand.yz);
        let elbow = vec3f(x + side * 0.235, 0.77, 0.16);
        arms = min(arms, ray_bar(p, d, vec3f(x + side * 0.185, 0.96, 0.02), elbow, 0.052));
        arms = min(arms, min(ray_bar(p, d, elbow, palm, 0.042), ray_egg(p, d, elbow, vec3f(0.050))));
        hands = min(hands, ray_egg(p, d, palm, vec3f(0.032, 0.040, 0.034)));
    }
    let face = min(head, nose);
    let skin = min(min(face, neck), hands);
    let cloth = min(body, arms);
    // Hair falls from the brow past the temples, and a lady's to her collar.
    let u = (p + d * hair - skull) / half;
    let brow_line = 0.60 + 0.10 * sin(u.x * 5. + own * 30.);
    let temple = (u.y > brow_line || dot(u, ahead) < select(0.18, 0.45, lady) - 0.25 * abs(u.y - 0.2)) && u.y > select(-0.45, -1.2, lady);
    let locks = select(1e3, hair, temple);
    let near = min(min(skin, felt), min(cloth, locks));
    if near >= far { return vec4f(0., 0., 0., 1e3); }
    let q = p + d * near;
    let flesh = mix(vec3f(0.52, 0.31, 0.21), vec3f(0.20, 0.105, 0.065), smoothstep(0.35, 0.95, fract(own * 17.3)));
    var wool = mix(vec3f(0.045, 0.055, 0.095), vec3f(0.22, 0.055, 0.055), step(0.3, fract(own * 5.7)));
    wool = mix(wool, mix(vec3f(0.06, 0.10, 0.065), vec3f(0.20, 0.13, 0.065), step(0.8, fract(own * 5.7))), step(0.55, fract(own * 5.7)));
    var n = normalize(q - vec3f(x, q.y - 0.02, 0.02));
    var col = wool;
    if near == felt {
        n = normalize((q - skull - vec3f(0., 0.06, 0.)) * vec3f(1., 1.6, 1.));
        col = wool * 0.55 * mix(1., 0.35, step(abs(q.y - skull.y - 0.078), 0.014));
    } else if near == locks {
        n = normalize((q - skull) / half);
        col = mix(vec3f(0.035, 0.022, 0.016), vec3f(0.19, 0.115, 0.055), fract(own * 29.1)) * (0.55 + 0.9 * fibres(vec2f(atan2(q.x - x, q.z - skull.z) * 9., q.y * 14.) + own * 7.));
    } else if near == face {
        n = normalize((q - skull) / (half * half));
        let w = (q - skull) / half;
        let m = vec2f(abs(w.x * ahead.z - w.z * ahead.x), w.y);
        let eye = (m - vec2f(0.37, 0.06)) / vec2f(0.17, 0.075);
        let lid = 1. - smoothstep(0.8, 1.15, length(eye));
        let brow = 1. - smoothstep(0.03, 0.07, abs(m.y - 0.25 + 0.25 * (m.x - 0.4) * (m.x - 0.4)) + 0.3 * max(0., abs(m.x - 0.38) - 0.17));
        let socket = exp(-dot(m - vec2f(0.33, 0.11), m - vec2f(0.33, 0.11)) * 18.);
        let mouth = (1. - smoothstep(0.04, 0.085, abs(m.y + 0.50))) * (1. - smoothstep(0.20, 0.27, m.x));
        let cheek = exp(-dot(m - vec2f(0.5, -0.22), m - vec2f(0.5, -0.22)) * 9.);
        col = flesh * (1. - 0.42 * socket) * mix(vec3f(1.), vec3f(1.15, 0.90, 0.86), cheek);
        // Under the nose and the chin it is darker.
        col *= 1. - 0.35 * exp(-dot(m - vec2f(0., -0.31), m - vec2f(0., -0.31)) * 60.) - 0.4 * smoothstep(-0.72, -0.98, m.y);
        col = mix(col, flesh * vec3f(0.95, 0.42, 0.40), mouth * select(0.55, 0.95, lady));
        col = mix(col, mix(vec3f(0.34, 0.32, 0.30), vec3f(0.03, 0.025, 0.02), 1. - smoothstep(0.30, 0.46, abs(eye.x))), lid);
        col = mix(col, vec3f(0.05, 0.03, 0.02), 0.8 * brow);
        col = select(col, flesh * 1.12, near == nose);
    } else if near == skin {
        col = flesh;
    } else if near == body && q.z > 0.02 {
        // Lapels lie dark beside a shirt or a scarf.
        let v = abs(q.x - x) - 0.44 * max(0., q.y - 0.83);
        col = mix(select(vec3f(0.50, 0.48, 0.44), vec3f(0.42, 0.27, 0.10), lady), wool, smoothstep(-0.004, 0.004, v));
        col *= 1. - 0.45 * (1. - smoothstep(0., 0.012, abs(v - 0.040)));
    }
    let shade = 0.30 + 0.9 * saturate(0.30 * n.y + 0.45 * abs(n.x) + 0.40 * max(n.z, 0.));
    return vec4f(col * shade, near);
}

// Small tables along the window of a café, seen from the street: whoever sits
// at them, as `seated` gives it. p is over the floor on the glass, and d runs
// one metre into the room.
fn cafe_party(p: vec3f, d: vec3f, id: f32, far: f32) -> vec4f {
    const PITCH = 2.1;
    const ROW = 1.25;
    var found = vec4f(0., 0., 0., far);
    let begin = min(p.x + d.x * (ROW - 0.5), p.x + d.x * (ROW + 0.5)) - 1.;
    let first = ceil(begin / PITCH - 0.5);
    for (var k = 0.; k < 3.; k += 1.) {
        let at = vec3f((first + k + 0.5) * PITCH - 0.5 * PITCH, 0., ROW);
        let o = p - at;
        if ray_egg(o, d, vec3f(0., 0.65, 0.), vec3f(1.25, 1.05, 0.72)) > far { continue; }
        let r = grain(vec2f(first + k, id + 4.));
        let wood = vec3f(0.11, 0.055, 0.032);
        let top = ray_egg(o, d, vec3f(0., 0.745, 0.), vec3f(0.33, 0.014, 0.33));
        let foot = min(ray_bar(o, d, vec3f(0., 0.02, 0.), vec3f(0., 0.74, 0.), 0.019),
            ray_egg(o, d, vec3f(0., 0.02, 0.), vec3f(0.19, 0.035, 0.19)));
        if top < found.w { found = vec4f(vec3f(0.34, 0.31, 0.28), top); }
        if foot < found.w { found = vec4f(wood * 0.5, foot); }
        for (var side = -1.; side < 2.; side += 2.) {
            let own = fract(r * 17.3 + side * 0.31);
            // They face each other, and the window a little.
            let way = normalize(vec2f(-side, -0.35 - 0.3 * own));
            let hip = vec2f(side * 0.60, 0.12);
            let q = vec3f(dot(o.xz - hip, vec2f(way.y, -way.x)), o.y, dot(o.xz - hip, way));
            let v = vec3f(dot(d.xz, vec2f(way.y, -way.x)), d.y, dot(d.xz, way));
            // A bentwood chair.
            var chair = ray_egg(q, v, vec3f(0., 0.45, 0.), vec3f(0.21, 0.022, 0.21));
            chair = min(chair, ray_bar(q, v, vec3f(-0.15, 0.87, -0.215), vec3f(0.15, 0.87, -0.215), 0.014));
            for (var leg = -1.; leg < 2.; leg += 2.) {
                chair = min(chair, ray_bar(q, v, vec3f(leg * 0.17, 0., -0.20), vec3f(leg * 0.15, 0.87, -0.215), 0.014));
                chair = min(chair, ray_bar(q, v, vec3f(leg * 0.17, 0., 0.18), vec3f(leg * 0.15, 0.45, 0.15), 0.014));
            }
            if chair < found.w { found = vec4f(wood, chair); }
            if fract(r * 7.7 + side * 0.23) < 0.34 { continue; }
            let cup = ray_egg(o, d, vec3f(side * 0.17, 0.785, -0.06), vec3f(0.038, 0.032, 0.038));
            if cup < found.w { found = vec4f(vec3f(0.62, 0.59, 0.54), cup); }
            // One hand is at the cup, and now and then they lean in to talk.
            let lean = 0.035 * sin(f.eye_time.w * (0.3 + 0.3 * own) + own * 31.);
            let who = seated(q - vec3f(0., 0.04, lean), v, 0., own, 0.25 * side, vec3f(0.10, 0.765, 0.30), own > 0.7, found.w);
            if who.w < found.w { found = who; }
            let skirt = own > 0.52;
            var legs = 1e3;
            var shoes = 1e3;
            for (var leg = -1.; leg < 2.; leg += 2.) {
                let knee = vec3f(leg * 0.085, 0.52, 0.40);
                let heel = vec3f(leg * 0.085, 0.07, 0.34 + 0.05 * leg * (own - 0.5));
                legs = min(legs, min(ray_bar(q, v, vec3f(leg * 0.085, 0.53, 0.), knee, 0.074), ray_egg(q, v, knee, vec3f(0.072))));
                shoes = min(shoes, ray_egg(q, v, heel + vec3f(0., -0.03, 0.06), vec3f(0.042, 0.042, 0.125)));
                let shin = ray_bar(q, v, knee, heel, select(0.055, 0.040, skirt));
                if skirt && shin < found.w {
                    found = vec4f(vec3f(0.36, 0.22, 0.16), shin);
                } else {
                    legs = min(legs, shin);
                }
            }
            if legs < found.w {
                let fold = 0.75 + 0.25 * sin((q.x + v.x * legs) * 70.);
                found = vec4f(mix(vec3f(0.05, 0.05, 0.06), vec3f(0.13, 0.045, 0.05), step(0.75, own)) * fold, legs);
            }
            if shoes < found.w { found = vec4f(vec3f(0.02, 0.014, 0.012), shoes); }
        }
    }
    return found;
}

// The cabin seen through the glass: two rows of seats, the wheel, whoever is
// driving, and the street again through the windows on the far side.
fn car_cabin(v: Varying, c: CarView, d: vec3f, ray: vec3f, roof: f32, seed: f32, spread: f32) -> vec3f {
    let p = v.local;
    let inv = 1. / select(d, vec3f(1e-4), abs(d) < vec3f(1e-4));
    let tail = -1.16;
    let tx = (sign(d.x) * 0.57 - p.x) * inv.x;
    let tz = (select(tail, 0.60, d.z > 0.) - p.z) * inv.z;
    let t_floor = (select(0.50, roof - 0.05, d.y > 0.) - p.y) * inv.y;
    var t = max(0., min(t_floor, min(tx, tz)));
    let hit = p + d * t;
    // Light falls in from above through the glass, so seats are lit on top only.
    let glow = c.lamps * 0.11 + mix(vec3f(0.010, 0.012, 0.020), vec3f(0.20, 0.22, 0.25), f.air.x);
    let pane = min(hit.y - CAR_BELT, roof - 0.12 - hit.y);
    let post = select(abs(hit.z + 0.30) - 0.03, 0.47 - abs(hit.x), tz < tx);
    var col = mix(vec3f(0.11, 0.085, 0.065) * glow, car_street(v, c, ray, spread + 0.03) * 0.62,
        smoothstep(-0.01, 0.01, min(pane, post)) * step(t, t_floor - 1e-4));
    let hide = mix(vec3f(0.30, 0.075, 0.055), vec3f(0.34, 0.25, 0.16), step(0.5, fract(seed * 23.7)));
    for (var row = 0; row < 2; row++) {
        // A bench is a box with its top edge rolled over.
        let at = vec3f(0., 0.735, select(-0.93, -0.17, row == 1));
        let o = (at - p) * inv;
        let e = abs(vec3f(0.53, 0.245, 0.075) * inv);
        let enter = max(o.x - e.x, max(o.y - e.y, o.z - e.z));
        if enter <= 0. || enter >= min(t, min(o.x + e.x, min(o.y + e.y, o.z + e.z))) { continue; }
        t = enter;
        let q = p + d * enter;
        let pleat = 0.88 + 0.12 * cos(q.x * 62.);
        col = hide * glow * pleat * (0.25 + 0.55 * smoothstep(0.84, 0.975, q.y));
    }
    // The driver sits on the left, often with company.
    for (var seat = 0; seat < 2; seat++) {
        if seat == 1 && fract(seed * 13.1) < 0.45 { break; }
        let own = fract(seed * 7.9 + f32(seat) * 0.37);
        let found = seated(p, d, select(-0.30, 0.31, seat == 1), own, -0.3 * f32(seat),
            select(vec3f(0.165, 0.95, 0.35), vec3f(0.07, 0.72, 0.30), seat == 1), true, t);
        if found.w < t {
            t = found.w;
            col = found.rgb * glow * 1.6;
        }
    }
    // Steering wheel, facing the driver.
    let tw = (0.36 - p.z) * inv.z;
    if tw > 0. && tw < t {
        let q = (p + d * tw).xy - vec2f(-0.30, 0.90);
        let rim = abs(length(q) - 0.185) - 0.011;
        let spoke = max(abs(q.y + 0.02) - 0.008, abs(q.x) - 0.18);
        col = mix(col, vec3f(0.55, 0.50, 0.40) * glow, 1. - smoothstep(-0.003, 0.003, min(rim, spoke)));
    }
    return col;
}

// Standing drops on waxed paint, chrome and glass, as a tilt in the frame of the
// car. They fade out before they are smaller than a pixel.
fn car_beads(p: vec3f, n: vec3f, pixel: f32) -> vec4f {
    let fade = f.storm[0].x * (1. - smoothstep(0.0022, 0.0060, pixel));
    if fade <= 0.01 { return vec4f(0.); }
    let a = abs(n);
    let top = a.y > max(a.x, a.z);
    let flank = a.x > a.z;
    let q = select(select(p.xy, p.zy, flank), p.xz, top);
    var tilt = vec2f(0.);
    var cover = 0.;
    for (var layer = 0; layer < 2; layer++) {
        let size = select(0.021, 0.0105, layer == 1);
        // On the sides they have run, and stand longer than they are wide.
        let g = q / size * select(vec2f(1., 0.72), vec2f(1.), top) + f32(layer) * 17.3;
        let cell = floor(g);
        let r1 = grain(cell + vec2f(3.1, 9.7));
        let r2 = grain(cell + vec2f(27.9, 51.3));
        let o = fract(g) - 0.5 - (vec2f(r1, r2) - 0.5) * 0.44;
        let radius = 0.12 + 0.20 * fract(r1 * 7.3 + r2 * 3.1);
        let d = length(o) / radius;
        if d < 1. && fract(r2 * 11.7) < 0.62 {
            tilt = o / radius * 0.75;
            cover = 1. - smoothstep(0.8, 1., d);
        }
    }
    let t = tilt * cover * fade;
    return vec4f(select(select(vec3f(t, 0.), vec3f(0., t.y, t.x), flank), vec3f(t.x, 0., t.y), top), cover * fade);
}

// Plate letters on a 3 by 5 grid, read smoothly so that the strokes come out round.
fn car_plate(uv: vec2f, seed: f32, aa: f32) -> f32 {
    let q = vec2f(uv.x * 7.6 - 0.3, (uv.y - 0.2) / 0.6);
    let slot = i32(floor(q.x));
    let edge = 1. - smoothstep(0.014, 0.014 + aa, abs(max(abs(uv.x - 0.5) - 0.5, (abs(uv.y - 0.5) - 0.5) * 0.24) + 0.018));
    if slot < 0 || slot == 2 || slot > 6 || q.y < -0.1 || q.y > 1.1 { return edge; }
    var glyphs = array<u32, 16>(31599u, 11415u, 29671u, 29647u, 23497u, 31183u, 31215u, 29257u,
        31727u, 31695u, 11245u, 27566u, 31015u, 31012u, 23533u, 24557u);
    let roll = grain(vec2f(f32(slot) * 7.1 + 3., floor(seed * 4093.)));
    let id = select(u32(roll * 9.99), 10u + u32(roll * 5.99), slot < 2);
    let at = vec2f(fract(q.x) * 1.35 - 0.175, 1. - q.y) * vec2f(3., 5.) - 0.5;
    let cell = floor(at);
    let k = at - cell;
    var ink = 0.;
    for (var i = 0u; i < 4u; i++) {
        let o = vec2f(f32(i & 1u), f32(i >> 1u));
        let s = cell + o;
        if any(s < vec2f(0.)) || s.x > 2. || s.y > 4. { continue; }
        let bit = f32((glyphs[id] >> (14u - u32(s.y * 3. + s.x))) & 1u);
        let w = mix(1. - k, k, o);
        ink += bit * w.x * w.y;
    }
    return max(edge, smoothstep(0.5 - 0.1 - aa * 6., 0.5 + 0.1 + aa * 6., ink));
}

// pixel is the width of a pixel on the car in metres, curve the turn of the
// normal across it.
fn car_pixel(v: Varying, part: u32, pixel: f32, curve: f32) -> vec3f {
    let p = v.local;
    let x = abs(p.x);
    let aa = pixel * 0.6;
    let hub = vec2f(p.y - CAR_ARCH.x, abs(p.z) - CAR_AXLE);
    if part == 0u && x > 0.45 && dot(hub, hub) < CAR_ARCH.y * CAR_ARCH.y {
        discard;
        return vec3f(0.);
    }
    // Nothing comes back out of the wheel wells.
    if part == 1u && v.params.x > 0.9 && v.params.x < 1. { return vec3f(0.0015); }
    let seed = fract(v.params.z) * 2.5;
    let day = f.air.x;
    let heading = vec3f(sin(v.satin), 0., cos(v.satin));
    var c: CarView;
    c.fwd = bendDirection(heading, v.intrinsic);
    c.up = bendDirection(vec3f(0., 1., 0.), v.intrinsic);
    c.right = cross(c.up, c.fwd);
    c.night = 1. - smoothstep(0.20, 0.78, day);
    let eye = normalize(f.eye_time.xyz - v.p);
    let turned = normalize(v.n);
    let n0 = vec3f(dot(turned, c.right), dot(turned, c.up), dot(turned, c.fwd));

    if part == 5u || part == 6u {
        // Fluted glass over a silvered bowl, and ringed ruby glass.
        let front = part == 5u;
        let at = select(CAR_TAIL_LAMP, CAR_HEADLAMP, front);
        let q = (vec2f(x, p.y) - vec2f(at.x * CAR_WIDE, at.y)) / select(vec2f(0.053, 0.081), vec2f(0.104), front);
        let r = length(q);
        let fine = 1. - smoothstep(0.0015, 0.005, pixel);
        let facing = saturate(dot(eye, c.fwd) * select(-1., 1., front));
        let gleam = roof_sky(reflect(-eye, turned), c.up) * (0.05 + 0.6 * pow(1. - saturate(dot(turned, eye)), 4.));
        if front {
            let flute = 1. - 0.30 * fine * (0.5 + 0.5 * cos(p.x * 520.));
            let bowl = mix(1.0, 0.45, smoothstep(0.25, 0.95, r)) * flute;
            // From afar the whole lamp is one bright point.
            let core = mix(exp(-r * r * 6.), 0.8, smoothstep(0.006, 0.03, pixel));
            let beam = 0.35 + (1.9 * bowl + 13. * core * facing) * facing * facing;
            let off = vec3f(0.30, 0.31, 0.32) * (0.3 + 0.7 * bowl) * mix(0.1, 0.9, day);
            return mix(off, vec3f(1.0, 0.70, 0.36) * beam, c.night) + gleam;
        }
        let rings = 1. - 0.45 * fine * (0.5 + 0.5 * cos(r * 26.));
        let bulb = exp(-dot(q - vec2f(0., -0.1), q - vec2f(0., -0.1)) * 4.5);
        let ruby = vec3f(1.0, 0.016, 0.012) * (0.55 + 2.6 * bulb) * rings + vec3f(1.0, 0.20, 0.10) * 3.4 * bulb * bulb * bulb;
        return ruby * mix(0.16, 0.35 + 0.65 * facing, c.night) + gleam;
    }

    var base = pow(max(v.tint.rgb, vec3f(0.)), vec3f(2.2));
    var rough = v.params.x;
    var metal = v.params.y;
    // Lacquer over the base coat: bodywork, the cabin and the painted wheels.
    var lacquer = part == 0u || part == 7u || rough > 1.;
    var glass = false;
    var bright = 0.;
    var shut = 0.;
    var tilt = vec3f(0.);
    if part == 0u {
        // Doors, bonnet and boot lid, cut as 7 mm gaps.
        let doors = v.uv;
        let lid = v.params.x;
        let hang = max(0.30 - p.y, p.y - 0.94);
        let sides = max(hang, 0.44 - x);
        let front_edge = p.z - 0.63 + 0.05 * smoothstep(0.62, 0.30, p.y);
        var gap = max(min(abs(front_edge), min(abs(p.z - doors.x), abs(p.z - doors.y))), sides);
        gap = min(gap, max(abs(p.y - 0.305), max(doors.y - p.z, max(front_edge, 0.44 - x))));
        let bonnet = mix(0.53, 0.36, saturate((p.z - 0.76) / 0.98));
        gap = min(gap, max(abs(round_max(x - bonnet, p.z - 1.74, 0.16)), max(0.76 - p.z, 0.72 - p.y)));
        gap = min(gap, max(abs(p.z - 0.76), x - bonnet));
        let boot = max(x - 0.44, max(p.z - lid, 0.50 - p.y));
        gap = min(gap, max(abs(round_max(x - 0.44, max(p.z - lid, 0.50 - p.y), 0.10)), p.z + 1.1));
        shut = facade_line(gap, 0.0035, aa);
        // The mouth behind the grille.
        let mouth = abs(vec2f(x, p.y - CAR_GRILLE.z)) / vec2f(CAR_GRILLE.x, CAR_GRILLE.y * select(0.86, 1., p.y > CAR_GRILLE.z));
        shut = max(shut, step(1.5, p.z) * (1. - smoothstep(0.94, 1., pow(mouth.x, 2.78) + pow(mouth.y, 2.78))));
        // One edge of each gap catches light.
        tilt = vec3f(0., 0.35, 0.) * facade_line(gap - 0.007, 0.0035, aa);
        // The underside and the sill are never clean.
        let dirt = (1. - smoothstep(0.24, 0.46, p.y)) * (0.45 + 0.55 * fibres(vec2f(p.z * 3.1, p.y * 7.)));
        base = mix(base, vec3f(0.045, 0.040, 0.036), dirt * 0.5);
        shut = max(shut, smoothstep(0.35, 0.75, -n0.y) * (1. - smoothstep(0.26, 0.34, p.y)));
    } else if part == 7u {
        let roof = p.y + v.uv.y;
        let t = (p.y - CAR_SCUTTLE) / (roof - CAR_SCUTTLE);
        let half = mix(CAR_CABIN.x, CAR_CABIN.y, t);
        let screen = mix(CAR_SCREEN.x, CAR_SCREEN.y, t);
        let tall = max(CAR_BELT - p.y, p.y - roof + 0.125);
        var side = round_max(tall, round_max(p.z - screen + CAR_SCREEN.z + 0.055, 0.17 - v.uv.x, 0.06), 0.06);
        side = max(side, 0.020 - min(abs(p.z - v.params.x), abs(p.z - v.params.y)));
        side = max(side, 0.24 - x);
        let wrap = x / 0.6;
        var front = round_max(max(CAR_BELT + 0.012 - p.y, p.y - roof + 0.115), x - half + 0.085, 0.07);
        front = max(front, screen - CAR_SCREEN.z * wrap * wrap - 0.05 - p.z);
        var rear = round_max(max(CAR_BELT + 0.05 - p.y, p.y - roof + 0.135), x - 0.40, 0.09);
        rear = max(rear, v.uv.x - 0.12);
        let d = min(side, min(front, rear));
        glass = d < 0.;
        // A black seal, then a bright frame standing proud of the pillar.
        let seal = facade_line(d - 0.005, 0.005, aa);
        bright = facade_line(d - 0.018, 0.008, aa);
        shut = seal * 0.9;
        lacquer = !glass;
        if fract(seed * 5.7) > 0.58 {
            // Some have the roof in another colour, parted at the waist by a moulding.
            let other = select(vec3f(0.61, 0.53, 0.37), vec3f(0.018, 0.029, 0.043), base.r > 0.33);
            base = mix(base, other, smoothstep(-aa, aa, p.y - CAR_BELT));
            bright = max(bright, facade_line(p.y - CAR_BELT, 0.006, aa));
        }
        tilt = vec3f(0., 0.5, 0.) * bright * clamp((d - 0.018) / 0.008, -1., 1.);
    } else if part == 4u && metal > 0.5 {
        let ink = car_plate(v.uv, seed, clamp(pixel * 3., 0.004, 0.08));
        base = mix(base, vec3f(0.012, 0.012, 0.016), ink);
        metal = 0.;
    } else if part == 2u || part == 3u {
        let r = length(hub);
        let wall = facade_line(r - 0.248, 0.017, aa) * step(0.5, fract(seed * 3.7));
        if r > 0.207 {
            // Ribs on the tread, mouldings and a white band on the sidewall.
            base = mix(base, vec3f(0.50, 0.48, 0.43), wall);
            let rib = facade_line(fract(p.x * 62.) - 0.5, 0.16, aa * 62.) * step(0.302, r);
            shut = 0.75 * rib;
            tilt = vec3f(0., hub) * 1.2 * (facade_line(r - 0.281, 0.003, aa) - facade_line(r - 0.226, 0.003, aa));
        } else if lacquer {
            // Cooling slots between the rim and the cap.
            let turn = fract(atan2(hub.x, hub.y) * 1.59155) - 0.5;
            let slot = length(max(abs(vec2f(turn * r * 0.628, r - 0.166)) - vec2f(0.017, 0.), vec2f(0.))) - 0.0065;
            shut = 1. - smoothstep(-aa, aa, slot);
        }
    }

    let beads = select(vec4f(0.), car_beads(p, n0, pixel), lacquer || glass || metal > 0.5);
    tilt += beads.xyz;
    let n = normalize(turned + c.right * tilt.x + c.up * tilt.y + c.fwd * tilt.z);
    let spread = 2. * curve + 0.35 * beads.w;
    let ndv = saturate(dot(n, eye));
    let graze = pow(1. - ndv, 5.);
    let wet = f.storm[0].x;
    if lacquer || glass { rough = 0.045; }
    else if metal <= 0.5 { rough = mix(rough, rough * 0.45, wet); }
    let f0 = select(select(0.035, 0.055, lacquer || glass), metal, metal > 0.5 && !lacquer && !glass);
    let light = street_lamps(v, n, eye, max(0.05, rough), f0, true);
    let reach = length(light.field);
    c.lamps = lamp_hue * reach * 8.6;
    let vis = sunlit(v.p, n);
    let arriving = town_light(light.field, n, c.up, vis, 0.92);
    let r = reflect(-eye, n);
    var sun = vec3f(0.);
    if day > 0. {
        let h = normalize(eye + f.moon.xyz);
        sun = key_colour() * pow(saturate(dot(n, h)), mix(380., 24., rough)) * vis * day * (f0 + 0.35);
    }
    if glass {
        let d = vec3f(dot(-eye, c.right), dot(-eye, c.up), dot(-eye, c.fwd));
        let roof = p.y + v.uv.y;
        let bent = normalize(d - beads.xyz * 0.5);
        let inside = car_cabin(v, c, bent, -eye, roof, seed, 0.3 * beads.w) * vec3f(0.80, 0.90, 0.86);
        let mirror = car_street(v, c, r, spread);
        return mix(mix(inside, mirror, 0.055 + 0.945 * graze) + light.shine * 0.9 + sun, vec3f(0.004), shut);
    }
    if lacquer {
        // Flakes under the lacquer spread the lamps into a broad sheen of the paint.
        let h = normalize(light.field / max(reach, 1e-4) + eye);
        let sheen = base * c.lamps * pow(saturate(dot(n, h)), 14.) * 0.9;
        let coat = 0.055 + 0.945 * graze;
        let mirror = car_street(v, c, r, spread);
        // The sky lies softly on the base coat as well.
        let soft = roof_sky(normalize(r + n), c.up) * base * (0.35 + 0.65 * saturate(dot(n, c.up)));
        let weight = mix(vec3f(coat), vec3f(0.72, 0.75, 0.78), bright);
        let col = (base * arriving + sheen + soft) * (1. - coat) * (1. - bright) + mirror * weight + light.shine + sun;
        return mix(col, vec3f(0.003), shut * 0.94);
    }
    if metal > 0.5 {
        let mirror = car_street(v, c, r, spread + 0.15 * rough);
        let col = base * mirror * (0.92 + 0.08 * graze) + base * arriving * 0.02 + light.shine * 0.7 + sun;
        return mix(col, vec3f(0.003), shut);
    }
    let film = (f0 + (1. - f0) * graze) * (1. - rough);
    var col = base * arriving * (1. - 0.3 * wet) + roof_sky(r, c.up) * film + light.shine * (1. - rough) + sun;
    if part == 4u && p.z < 0. {
        // The plate lamp above it.
        col += base * vec3f(1.0, 0.78, 0.50) * 0.45 * c.night * smoothstep(0.48, 0.62, p.y);
    }
    return mix(col, vec3f(0.003), shut);
}

@fragment fn townLifePixel(v: Varying) -> @location(0) vec4f {
    // Hoist derivatives before any discard or non-uniform branch for strict WGSL portability.
    let uv_fw = fwidth(v.uv);
    let local_fw = max(length(dpdx(v.local)), length(dpdy(v.local)));
    let n_fw = length(fwidth(v.n));
    if clipped(v.p) { discard; }
    // Smooth 4x4 Bayer screen-door fade at path ends so opaque cars, cyclists, and
    // boats gently dissolve into the distance instead of popping out in one frame.
    if v.tint.a < 0.99 {
        if !dissolved(v.clip, v.tint.a * 0.5) { discard; }
    }
    let kind = u32(round(v.params.w));
    let part = u32(round(v.params.z));
    if kind == TL_CAR {
        let lit = car_pixel(v, part, local_fw, n_fw) * mix(vec3f(1.), f.sky_tint.rgb, 0.73);
        return floor_pack(v, vec4f(outdoor_air(v, lit), 1.));
    }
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
        let glints = street_lamps(v, n, eye, max(0.08, rough), max(0.04, metal), true).shine;
        lit += gas_hue() * length(field) * fresnel * 3.0 * night + sky_r * mix(fresnel * 0.12, 0.55 + 0.45 * fresnel, metal) + glints * (1. - rough);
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
        let pose = town_sample_path(c0, c1, c3, c2.w, 0.);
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
            vec4f(f32(fx), hw, hl, 0.),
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
        var soft = pow(max(1. - smoothstep(0.06, 1.0, r2), 0.), 1.35);
        if v.params.z > 1.5 {
            // A car stands on four tyres and darkens the whole plan of its floor.
            let q = abs(v.local.xy) * v.params.yz;
            let plan = length(max(q - vec2f(0.46, 1.62), vec2f(0.))) - 0.28;
            let tyre = length((q - vec2f(0.655, CAR_AXLE)) / vec2f(0.15, 0.24));
            soft = max(0.86 * (1. - smoothstep(-0.30, 0.26, plan)), 1. - smoothstep(0.45, 1.15, tyre));
        }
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

        let bulb_x = select(hw * CAR_HEADLAMP.x, 0.0, is_bike);
        let bulb_y = select(CAR_HEADLAMP.y, 0.72, is_bike);
        let tail_x = select(hw * CAR_TAIL_LAMP.x, 0.0, is_bike);
        let tail_y = select(CAR_TAIL_LAMP.y, 0.72, is_bike);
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
            let tl_q = (x_m + tail_x) / spread_r;
            let tr_q = (x_m - tail_x) / spread_r;
            let tail_l = exp(-(tl_q * tl_q));
            let tail_r = exp(-(tr_q * tr_q));
            let wash = select(0.50 * (tail_l + tail_r), tail_l, is_bike)
                * smoothstep(-0.15, 0.30, behind)
                * exp(-max(0., behind) * select(0.45, 0.65, is_bike))
                * cobble * select(0.20, 0.12, is_bike);

            let to_tl = right * (-tail_x - x_m) + fwd * (-hl - z_m) + up * tail_y;
            let to_tr = right * (tail_x - x_m) + fwd * (-hl - z_m) + up * tail_y;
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

// Somebody at home behind a window of township.wgsl, who crosses the room now
// and then or stands and looks out. The room shines around them and the street
// lights their front a little.
fn town_lodger(
    colour: vec3f,
    mean: vec3f,
    outside: vec3f,
    q: vec2f,
    slope: vec2f,
    half_w: f32,
    lo_y: f32,
    id: vec2f,
    aa: f32,
    pixel: f32,
) -> vec3f {
    let vis = 1. - smoothstep(0.06, 0.16, pixel);
    let own = grain(id + vec2f(17.3, 53.1));
    if own < 0.64 || vis <= 0.01 || dot(mean, vec3f(0.3, 0.5, 0.2)) < 0.04 { return colour; }
    let h1 = grain(id + vec2f(91.7, 11.4));
    let time = f.eye_time.w;
    // A walk takes the first 56% of a round, so several are on their way at once.
    let u = fract(time / (11.0 + 13.0 * h1) + own * 17.3) / 0.56;
    let stands = own > 0.93;
    if u > 1. && !stands { return colour; }
    let way = select(-1., 1., fract(h1 * 19.3) > 0.5);
    let at = select(way * half_w * mix(-1.38, 1.38, u), way * 0.3 * half_w + 0.02 * sin(time * 0.43 + own * 40.), stands);
    let bob = select(0.030 * abs(sin(u * 15.7)), 0., stands);
    let m = q + slope * select(0.52, 0.36, stands) - vec2f(at, lo_y - 0.24 + bob);
    let lady = fract(own * 71.) > 0.5;
    let x = abs(m.x);
    // Walkers turn their face where they go.
    let gaze = select(0.030 * way, 0.012 * sin(time * 0.31 + own * 9.), stands);
    let skull = m - vec2f(0.4 * gaze, 1.385);
    let head = length(skull * vec2f(1.32, 1.)) - 0.112;
    let hair = length((skull - vec2f(-0.5 * gaze, select(0.018, 0.004, lady))) * vec2f(select(1.24, 1.02, lady), 1.)) - 0.122;
    let neck = max(x - 0.046, abs(m.y - 1.25) - 0.07);
    // Shoulders fall to the arms, and the arms hang by a waist.
    let broad = select(0.212, 0.182, lady);
    let arch = saturate((m.y - 1.04) / 0.19);
    let arm = x - broad * mix(0.28, 1., sqrt(1. - arch * arch)) - 0.012 * smoothstep(1., 0.7, m.y);
    let trunk = max(arm, m.y - 1.235);
    let edge = min(min(head, hair), min(neck, trunk));
    let fine = aa * 1.4;
    let skin = mix(vec3f(0.55, 0.34, 0.24), vec3f(0.22, 0.12, 0.08), smoothstep(0.5, 1., fract(h1 * 31.)));
    let cloth = mix(mix(vec3f(0.42, 0.40, 0.36), vec3f(0.30, 0.07, 0.07), step(0.35, h1)), vec3f(0.07, 0.11, 0.20), step(0.7, h1));
    let seam = (x - broad + 0.062) / 0.010;
    var tone = cloth * (1. - 0.5 * exp(-seam * seam) * step(m.y, 1.08));
    tone = mix(tone, skin, proud(min(neck, max(x - 0.30 * (m.y - 1.03), 1.03 - m.y)), fine));
    tone = mix(tone, mix(vec3f(0.03, 0.02, 0.015), vec3f(0.22, 0.13, 0.06), fract(h1 * 13.)), proud(hair, fine));
    let g = (skull - vec2f(gaze, 0.)) * vec2f(1.32, 1.) / 0.112;
    let face = max(length(g * vec2f(1.14, 1.) + vec2f(0., 0.14)) - 0.88, g.y - 0.62);
    let eyes = length((vec2f(abs(g.x), g.y) - vec2f(0.38, 0.06)) * vec2f(1., 1.9)) - 0.15;
    let lips = length((g + vec2f(0., 0.50)) * vec2f(0.34, 1.)) - 0.075;
    let features = skin * (1. - 0.75 * proud(eyes, fine * 9.) - 0.4 * proud(lips, fine * 9.));
    tone = mix(tone, features, proud(face * 0.1, fine));
    // Round toward the edges, where the room catches them from behind.
    let rim = smoothstep(-0.030, 0., edge);
    let lit = tone * (outside * 1.1 + mean * 0.16) * (1. - 0.35 * rim) + mean * tone * 0.8 * rim * rim;
    return mix(colour, lit, proud(edge, fine) * vis);
}
