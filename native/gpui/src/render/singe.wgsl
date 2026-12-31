// Surface fire. Only the rising sheets turn towards the current eye. The
// contact footprint stays in the receiver plane, including in reflections.
fn singeSheet(m: mat4x4f, uv: vec2f, paint: vec4f, props: vec4f) -> Varying {
    let root = m[3].xyz;
    let eye = (f.eye_time.xyz - root) / max(0.0001, distance(f.eye_time.xyz, root));
    let n = m[2].xyz;
    let rise = m[1].xyz;
    let width = paint.x;
    let q = 2. * uv - 1.;
    var p = root + width * (m[0].xyz * q.x + rise * q.y);
    var clearance = smoothstep(0.025, 0.28, dot(n, eye));
    var st = q;
    if props.w > 190.5 {
        let side = cross(eye, normalize(rise));
        let facing = length(side);
        let across = select(m[0].xyz, side / max(0.0001, facing), facing > 0.0001);
        let crown = cross(across, eye) * (1. - smoothstep(0.08, 0.71, facing));
        st = vec2f(q.x, uv.y);
        // Keep the sheet planar at grazing angles. Push the inclined
        // part of its width back into the tangent plane before the depth test.
        let lateral = across - 0.56 * n * dot(n, across);
        let spread = crown - n * dot(n, crown);
        p = root + rise * st.y + width * (lateral * st.x + spread * (st.y - 0.19));
        clearance = dot(n, p - root) / width;
    }
    return Varying(f.vp * vec4f(p, 1.), p, n, st, paint, props, root, clearance, p);
}

fn singePixel(v: Varying, style: u32, pixel: f32) -> vec4f {
    let x = v.uv.x;
    let y = v.uv.y;
    let heat = v.params.x;
    let gain = v.params.y;
    let t = v.tint.y;
    let seed = v.tint.z;
    let offset = seed * vec2f(62.1, 25.7);
    if style == 190u {
        // Fractures stay put as the heat retreats through them.
        let p = v.uv + offset;
        let soot_radius = length(v.uv);
        if soot_radius > 0.97 {
            return vec4f(0.);
        }
        let grainy = mix(fibres(p * 39.), 0.5, smoothstep(0.021, 0.064, pixel));
        let lump = fibres(p * 6.);
        let crushed = fibres(p * 14.3 + lump * 1.4);
        let d = soot_radius + 0.38 * (lump - 0.5) + 0.23 * (crushed - 0.5) + 0.16 * (grainy - 0.5);
        let glow = fibres(p * 8. + vec2f(0., -1.4 * t));
        let soot = 1. - smoothstep(0.36, 0.82, d);
        let live = heat * smoothstep(0.28, 0.88, glow + 0.26 * grainy);
        let cracks = 1. - smoothstep(0.005, 0.066, abs(crushed - 0.43 + 0.21 * (grainy - 0.5)));
        let rim = 1. - smoothstep(0.005, 0.062, abs(d - 0.56));
        let room = energy(volume_uv(v.p + v.n * 0.06)).rgb * f.weather.x + vec3f(0.03);
        let char_base = vec3f(0.011, 0.008, 0.009) * (0.28 + grainy * crushed * 1.8) * (0.4 + 0.6 * room);
        let ash_mask = smoothstep(0.52, 0.90, gain * (1. - heat * 0.70))
            * smoothstep(0.46, 0.80, lump * 0.55 + crushed * 0.45);
        let ash_col = vec3f(0.22, 0.20, 0.19) * (0.45 + 0.55 * grainy) * room;
        let spark = smoothstep(0.50, 0.92, grainy * 0.84 + 0.42 * crushed);
        let coal = live * (0.14 * soot + 0.42 * rim * grainy + soot * (cracks * 0.52 + 0.30 * glow + 1.15 * spark));
        let rgb = mix(char_base, ash_col, ash_mask)
            + fire_blackbody(saturate(0.16 + 0.55 * coal)) * coal * 0.52;
        let alpha = max(0.97 * gain, 0.99 * heat) * (0.88 * soot + 0.12 * (1. - smoothstep(0.5, 0.93, d)) + 0.82 * live * rim);
        return vec4f(rgb, saturate(alpha) * v.satin * (1. - smoothstep(0.61, 0.97, soot_radius)));
    }
    let fade = gain * smoothstep(0.012, 0.34, heat);
    if style == 193u {
        let dx = x + 0.34 * (1. - y) * sin(4.2 * y + seed * 8.);
        let trail = exp2(-13. * dx * dx) * smoothstep(0., 0.78, y) * (1. - smoothstep(0.84, 1., y));
        let temp = saturate(0.32 + 0.55 * y * (0.5 + 0.5 * heat) + 0.18 * (1. - abs(dx)));
        let ember = fire_blackbody(temp) * (0.75 + 0.45 * y);
        return vec4f(ember, fade * trail);
    }
    if style == 192u {
        if y < 0.10 || v.satin <= 0. {
            return vec4f(0.);
        }
        let p = vec2f(x * 2.2, y * 4.8 - 1.45 * t) + offset;
        let curl = vec2f(fibres(p), fibres(p.yx + 7.)) - 0.5;
        let q = p + curl * 1.48;
        let roll = fibres(q * 2.15);
        let wisp = fibres(6.0 * q + roll * 1.82);
        let edge = fibres(13. * q + wisp * 0.85);
        let reach = abs(x + 0.52 * curl.x + 0.18 * (roll - 0.5));
        let trace = 1. - smoothstep(0.04, 0.28 + 0.70 * y, reach);
        let density = smoothstep(0.10, 0.96, roll + 0.42 * curl.y + 0.48 * (wisp - 0.5) + 0.22 * (edge - 0.5));
        let air = smoothstep(0.10, 0.34, y) * (1. - smoothstep(0.64, 1., y)) * (1. - smoothstep(0.64, 0.98, abs(x)));
        let room = energy(volume_uv(v.p)).rgb * f.weather.x + vec3f(0.032, 0.034, 0.046);
        let under = fire_blackbody(0.42) * 0.24 * (1. - smoothstep(0.12, 0.55, y)) * heat;
        let soot = mix(vec3f(0.018, 0.016, 0.020), vec3f(0.13, 0.12, 0.125), 0.35 + 0.65 * wisp) * (0.35 + 0.75 * room);
        return vec4f(soot + under, fade * 0.86 * air * trace * density * smoothstep(0.0, 0.21, v.satin));
    }

    // Advect broad folds and finer rips at different rates. Fresh fuel at
    // the root stays continuous as the cooling edge tears into filaments.
    let flow = vec2f(x * 1.85, y * 3.5 - t * 2.95) + offset;
    let roll = vec2f(fibres(flow), fibres(flow.yx + 14.)) - 0.5;
    let q = vec2f(x, y - t * 0.92) + roll * vec2f(0.24 + 0.72 * y, 0.12);
    let swirl = vec2f(fibres(q * vec2f(4.8, 6.1) + offset), fibres(q * vec2f(3.9, 6.9) + offset.yx)) - 0.5;
    let fold = q + swirl * vec2f(0.215, 0.105);
    let tear = fibres(fold * vec2f(11., 12.) + offset);
    let lace = fibres(fold * vec2f(25., 24.) + 1.5 * swirl + offset.yx);
    var vein = 0.5;
    if pixel < 0.04 {
        let fine = fibres(fold * vec2f(53., 44.) + 2.1 * swirl + offset);
        vein = mix(fine, 0.5, smoothstep(0.012, 0.04, pixel));
    }
    let r = abs(fold.x + 0.075 * (tear - 0.5));
    let fuel = 0.53 + 0.48 * roll.y + 0.60 * swirl.y + 0.36 * (tear - 0.5) + 0.27 * (lace - 0.5) + 0.16 * (vein - 0.5);
    let core = 0.38 - 1.24 * y - 0.84 * abs(x + 0.18 * roll.x) + 0.26 * swirl.y + 0.18 * (tear - 0.5);
    let fire = max(core, fuel - y - 0.38 * r - 0.66 * r * r);
    let foot = y - 0.040 - 0.072 * r + 0.095 * roll.y + 0.085 * swirl.x + 0.075 * (lace - 0.5) + 0.040 * (vein - 0.5);
    let edge = smoothstep(0.0, 0.036, y) * smoothstep(-0.060, 0.074, foot)
        * (1. - smoothstep(0.76, 1., y)) * (1. - smoothstep(0.56, 0.99, abs(x)));
    let hot = smoothstep(-0.048, 0.064, fire);
    let ribbon = 1. - smoothstep(0.015, 0.105, abs(tear - 0.47 + 0.22 * (lace - 0.5)));
    let temp = saturate(fire * 1.15 + 0.30 * (1. - smoothstep(0.04, 0.34, y)) + 0.18 * ribbon - 0.52 * y);
    let soot_tip = smoothstep(0.45, 0.86, y) * (1. - smoothstep(0.14, 0.42, temp));
    let colour = mix(fire_blackbody(temp) * (0.76 + 0.38 * ribbon), vec3f(0.018, 0.014, 0.016), soot_tip * 0.82);
    let glow = smoothstep(-0.20, 0.072, fire);
    let air = smoothstep(0.0, 0.065 + 0.072 * lace, v.satin);
    return vec4f(colour, fade * edge * air * (0.74 * hot + 0.16 * glow));
}

// The ray enters at -pull on this axis. The cloth pulls towards the
// facing panel at zero. Keep the whole split fixed in the bind mesh.
fn snagged(v: Varying, light: vec3f, dye: vec3f) -> vec3f {
    let seam = f.tears[u32(round(v.intrinsic.z))];
    let d = v.local - seam[0].xyz;
    if dot(d, d) > 0.0256 {
        return light;
    }
    // An oblique hit can tug a long thread around a lapel, but only
    // the point where the thread caught splits open.
    let pull = seam[2].w;
    let contact = d + pull * seam[1].xyz;
    if dot(contact, contact) > 0.0036 {
        return light;
    }
    let along = dot(contact, seam[1].xyz);
    let y = dot(d, seam[2].xyz);
    let z = dot(d, cross(seam[1].xyz, seam[2].xyz));
    // Follow the bend of the panel without flipping sides at a crease.
    let x = along * sqrt(1. + z * z / (along * along + 0.0001));
    let graze = smoothstep(0., 0.58, seam[1].w);
    let pixel = min(0.018, 2. / (v.clip.w * f.screen.y * f.screen.z));
    let fine = 1. - smoothstep(0.0012, 0.0046, pixel);
    let seed = seam[0].xy * 163. + seam[0].z * 71.;
    let p = vec2f(x, y) * 2.6;
    let clump = fibres(p * vec2f(41., 64.) + seed) - 0.5;
    let grain = fibres(p * vec2f(89., 147.) + seed.yx) - 0.5;
    let yarn = (fibres(p * vec2f(147., 573.) + seed) - 0.5) * fine;
    // A broken, tapered opening follows the pull. Keep the outer nap
    // coarser than the exposed threads so the scuff survives minification.
    let lengthwise = 0.015 + 0.011 * graze + min(0.004, pull * 0.15);
    let u = (x + 0.009) / (lengthwise + 0.009);
    let gap = saturate(4. * u * (1. - u));
    let path = 0.002 * sin(128. * x + seed.x) + clump * 0.005 + grain * 0.003;
    let dy = y - path - max(x, 0.) * 0.32;
    let rough = grain * 0.004 + clump * 0.006 + yarn * 0.004;
    let width = gap * (0.006 + 0.003 * graze + rough * 0.62);
    var dist = max(abs(dy) - width, max(-u, u - 1.) * 0.042) + rough * 0.79;
    // Fitted jackets join at x=0 in the back. Only unravel stitching
    // reached by this split, leaving the trousers and dresses alone.
    if v.params.w > 24. && v.local.z < -0.02 && v.local.y > 0.49 * v.tint.w && abs(v.local.x - contact.x) < 0.02 {
        let opened = abs(v.local.x + 0.0015 * grain) - 0.002 + rough * 0.35;
        dist = min(dist, max(opened, 0.55 * (dist - 0.012)));
    }
    let aa = max(0.0013, pixel * 0.65);
    let split = 1. - smoothstep(-aa, aa, dist);
    let soot = 1. - smoothstep(-0.001, 0.012, dist + rough);
    let dirt = 1. - smoothstep(0.002, 0.020, dist + clump * 0.009 + grain * 0.006);
    let dull = light * (1. - vec3f(0.45, 0.55, 0.64) * dirt);
    let ash = mix(dull, dull * vec3f(0.25, 0.19, 0.16), soot * (0.84 - 0.32 * grain));
    let fold = smoothstep(-0.005, 0.006, dy + 0.007 * grain);
    let crease = dy + 0.007 * smoothstep(-0.012, 0.01, x) - 0.004 + 0.002 * grain;
    let ridge = (1. - smoothstep(0.0, 0.003 + aa, abs(crease))) * (1. - smoothstep(0.004, 0.016, abs(x + 0.002)));
    // Folded charcoal on ivory, pale backing under dark wool.
    let dark = 1. - smoothstep(0.025, 0.21, dot(dye, vec3f(0.27, 0.58, 0.15)));
    let backing = light * vec3f(0.09, 0.034, 0.042) + dark * f.weather.x * vec3f(0.041, 0.034, 0.027);
    let lining = backing * (0.54 + fold + 0.46 * grain + 0.53 * yarn + 2.2 * ridge);
    let under = mix(ash, lining, split);
    let lift = 1. - smoothstep(0.0004, 0.002 + aa, abs(dist - 0.0006));
    let tufts = lift * smoothstep(-0.12, 0.46, grain + 0.56 * clump + 0.98 * yarn + fold * 0.17);
    let lint = light * 0.94 + vec3f(0.29, 0.25, 0.19) * f.weather.x;
    let edge = mix(under, lint, tufts * 0.59);
    // The short crosswise threads start at the actual contact, even if
    // the facing panel is several centimetres away around a curved seam.
    var entry = v;
    entry.local = seam[0].xyz + contact * 2.3;
    let layer = 1. - smoothstep(0.012 + abs(x) * 0.59, 0.026 + abs(x) * 0.70, abs(z));
    let fray = mix(edge, frayed(entry, edge), 0.38);
    return mix(light, fray, layer * (1. - smoothstep(0.036, 0.060, length(contact))));
}
