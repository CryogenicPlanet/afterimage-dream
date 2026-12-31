// Framed 19th-century oils, botanical copperplates, Beaux-Arts elevation and
// albumen photographs. Whole part of uv.x picks the subject; 10+ marks the
// five staff photographs. Distant canvases early-out at near-zero cost; close
// views filter every edge, impasto ridge, hairline crack and linen thread
// cleanly against the pixel footprint in metres.

struct CanvasFinish {
    pigment: vec3f,
    n: vec3f,
    rough: f32,
    sheen: vec3f,
}

struct OilSample {
    col: vec3f,
    impasto: f32,
    flow: vec2f,
}

fn cnv_dab(d: f32, soft: f32) -> f32 { return 1. - smoothstep(-soft, soft, d); }
fn cnv_sq(x: f32) -> f32 { return x * x; }
fn cnv_pow(x: f32, e: f32) -> f32 { return pow(max(x, 1e-5), e); }

fn cnv_fbm2(p: vec2f) -> f32 {
    return .66 * fibres(p) + .34 * fibres(p * 2.13 + vec2f(7.3, 4.1));
}

fn cnv_fbm(p: vec2f) -> f32 {
    return .55 * fibres(p) + .29 * fibres(p * 2.09 + vec2f(7.3, 4.1)) + .16 * fibres(p * 4.31 + vec2f(3.7, 9.2));
}

fn cnv_rot(p: vec2f, a: f32) -> vec2f {
    let c = cos(a); let s = sin(a);
    return vec2f(c * p.x - s * p.y, s * p.x + c * p.y);
}

fn cnv_sd_seg(p: vec2f, a: vec2f, b: vec2f) -> f32 {
    let pa = p - a; let ba = b - a;
    return length(pa - ba * saturate(dot(pa, ba) / max(dot(ba, ba), 1e-6)));
}

fn cnv_sd_box(p: vec2f, b: vec2f) -> f32 {
    let d = abs(p) - b;
    return length(max(d, vec2f(0.))) + min(max(d.x, d.y), 0.);
}

fn cnv_gauss(p: vec2f, c: vec2f, r: vec2f) -> f32 {
    let d = (p - c) / max(r, vec2f(1e-4));
    return exp(-dot(d, d));
}

// Directional hog-bristle texture & normal slope along `flow` (in metres).
fn cnv_bristle(m: vec2f, flow: vec2f, detail: f32) -> vec3f {
    let fl = length(flow);
    let dir = select(vec2f(1., 0.), flow / max(fl, 1e-5), fl > 1e-4);
    let perp = vec2f(-dir.y, dir.x);
    let u = dot(m, dir) * 26.;
    let v = dot(m, perp) * 26.;
    let s1 = fibres(vec2f(u * .75, v * 4.2));
    let s2 = fibres(vec2f(u * 1.6 + 3.7, v * 11.5 + 1.9));
    let tone = (s1 - .5) * .60 + (s2 - .5) * .40 * detail;
    let dv = (fibres(vec2f(u * 1.6 + 3.7, v * 11.5 + 2.16)) - s2) * 2.8 * detail
           + (fibres(vec2f(u * .75, v * 4.40)) - s1) * 1.9;
    let du = (fibres(vec2f(u * .92, v * 4.2)) - s1) * .85;
    let g = clamp(dir * du + perp * dv, vec2f(-1.), vec2f(1.));
    return vec3f(tone, g.x, g.y);
}

// Loop-free organic stretcher-aligned hairline craquelure (zero honeycomb grid!).
// Returns vec3f(hairline_crack, micro_slope_x, micro_slope_y).
fn cnv_craquelure(m: vec2f, pixel: f32, seed: f32) -> vec3f {
    let fade = 1. - smoothstep(.0016, .0055, pixel);
    if fade <= 0. { return vec3f(0.); }
    let w = vec2f(
        fibres(m * 6.8 + vec2f(1.7 + seed, 4.3)) - .5,
        fibres(m * 6.8 + vec2f(8.2, 2.5 + seed)) - .5
    );
    // Primary stretcher tension cracks (stretched along canvas warp/weft) + fine secondary web.
    let p1 = m * vec2f(11.5, 22.0) + w * 1.65 + vec2f(seed * 3.1, 1.4);
    let p2 = m * vec2f(25.0, 14.0) - w * 1.45 + vec2f(4.7, seed * 2.3);
    let f1 = fibres(p1) - .5;
    let f2 = fibres(p2) - .5;
    let d1 = abs(f1);
    let d2 = abs(f2);
    // Regional intermittency mask so cracks branch and fade organically like real aged oil.
    let aged = smoothstep(.26, .74, fibres(m * 4.6 + vec2f(seed * 5.3, 6.1)));
    let w_px = max(.012, pixel * 14.5);
    let c1 = (1. - smoothstep(0., w_px, d1)) * (.45 + .55 * aged);
    let c2 = (1. - smoothstep(0., w_px * .85, d2)) * aged * .68;
    let crack = saturate(max(c1, c2)) * fade;
    // Delicate bevel catch right along the crack lip for grazing sconce sheen.
    let lip1 = sign(f1) * (1. - smoothstep(0., .065, d1)) * (.45 + .55 * aged);
    let lip2 = sign(f2) * (1. - smoothstep(0., .065, d2)) * aged * .65;
    let gx = (lip2 * .65 + lip1 * .35) * fade;
    let gy = (lip1 * .85 - lip2 * .35) * fade;
    return vec3f(crack, gx, gy);
}

// ---------------------------------------------------------------------------
// 0. ZERO-COST FAR LOD PROXY (called early when a painting is far across the
//    room or tiny in a reflection: zero noise, zero loops, flat normal).
// ---------------------------------------------------------------------------
fn cnv_far_proxy(subject: u32, kind: u32, q: vec2f, lady: bool) -> CanvasFinish {
    let is_paper = subject >= 10u || kind == 2u || kind == 8u || kind == 6u;
    var col = vec3f(.05, .04, .03);
    if subject >= 10u {
        let vig = 1. - .35 * dot(q - .5, q - .5);
        col = mix(vec3f(.18, .13, .09), vec3f(.62, .53, .39), (.35 + .45 * q.y) * vig);
    } else if kind == 2u || kind == 8u {
        let stem = exp(-cnv_sq((q.x - .5) / .14) - cnv_sq((q.y - .54) / .24));
        let flw = select(vec3f(.62, .22, .22), vec3f(.26, .20, .44), kind == 8u);
        col = mix(vec3f(.74, .66, .50), mix(vec3f(.24, .31, .16), flw, smoothstep(.42, .68, q.y)), stem * .65);
    } else if kind == 6u {
        let bldg = step(.16, q.x) * step(q.x, .84) * step(.20, q.y) * step(q.y, .64);
        col = mix(vec3f(.70, .65, .53), vec3f(.56, .50, .40), bldg * .7);
    } else if kind == 0u {
        let sky = mix(vec3f(.46, .32, .20), vec3f(.14, .18, .25), smoothstep(.35, .95, q.y));
        let pk = exp(-cnv_sq((q.x - .62) / .28)) * smoothstep(.38, .68, q.y) * smoothstep(.85, .58, q.y);
        col = select(mix(vec3f(.05, .07, .07), sky * .65, .45), mix(sky, vec3f(.58, .48, .38), pk * .7), q.y > .36);
    } else if kind == 5u {
        let sky = mix(vec3f(.38, .29, .19), vec3f(.08, .10, .13), smoothstep(.38, .92, q.y));
        let sail = exp(-cnv_sq((q.x - .58) / .18) - cnv_sq((q.y - .54) / .16));
        col = select(vec3f(.035, .058, .062), mix(sky, vec3f(.52, .43, .31), sail * .65), q.y > .37);
    } else if kind == 7u {
        let cloth = smoothstep(.38, .26, q.y) * smoothstep(.82, .52, q.x);
        let fruit = exp(-cnv_sq((q.x - .42) / .22) - cnv_sq((q.y - .36) / .12));
        col = mix(vec3f(.025, .018, .012), vec3f(.24, .19, .14), cloth) + vec3f(.22, .12, .05) * fruit;
    } else {
        // Portrait proxy: warm burnt-umber ground, lit upper-left face & collar accent.
        let face = exp(-cnv_sq((q.x - .47) / .15) - cnv_sq((q.y - .64) / .15));
        let col_acc = exp(-cnv_sq((q.x - .48) / .10) - cnv_sq((q.y - .42) / .06));
        col = vec3f(.030, .020, .013) + select(vec3f(.30, .17, .10), vec3f(.35, .21, .13), lady) * face
            + select(vec3f(.24, .20, .15), vec3f(.16, .08, .07), lady) * col_acc;
    }
    return CanvasFinish(col, vec3f(0.), select(.46, .16, is_paper), vec3f(0.));
}

fn cnv_smax(a: f32, b: f32, k: f32) -> f32 {
    let h = saturate(.5 + .5 * (b - a) / k);
    return mix(a, b, h) + k * h * (1. - h);
}

// ---------------------------------------------------------------------------
// 1. ~1900 ACADEMIC PORTRAITS (Sargent / Zorn craft: subject 1 + photo 11).
//    True 3D rotated head-space planes, single upper-left north-window light,
//    cool olive-slate Zorn halftones, warm burnt-sienna imprimatura showing
//    through thin darks, lost shadow-side edges, and loaded impasto strictly
//    in the lights. East walls: bearded Founder; west walls: Chatelaine.
// ---------------------------------------------------------------------------
fn cnv_portrait(q_in: vec2f, soft: f32, lady: bool) -> OilSample {
    let p = vec2f((q_in.x - .5) * .7714, q_in.y);
    let bs = cnv_fbm2(p * 7.5 + vec2f(2.1, 5.4));
    let fine = cnv_fbm2(p * 28. + vec2f(6.7, 1.3));
    // Visible Sargent/Zorn hog-bristle plane modulation!
    let stroke1 = fibres(vec2f(p.x * 18. + p.y * 7. + 2.1, p.y * 42. - p.x * 11. + 4.3)) - .5;
    let stroke2 = fibres(vec2f(p.x * 34. - p.y * 9. + 8.2, p.y * 16. + p.x * 6. + 1.5)) - .5;
    let brush = .65 * stroke1 + .35 * stroke2;

    // Deep ~1900 burnt-umber ground with warm raw-sienna imprimatura glowing behind sitter.
    let imprim = vec3f(.074, .034, .015) * (.72 + .56 * bs);
    let halo = exp(-3.4 * dot(p - vec2f(.06, .62), p - vec2f(.06, .62)));
    var col = vec3f(.016, .010, .007) * (.65 + .70 * bs)
            + imprim * (.18 + .68 * halo * (.70 + .60 * fine));
    var imp = .08 + .06 * bs;
    var flow = normalize(vec2f(.80, .60) + .30 * vec2f(bs - .5, fine - .5));

    // Single decisive upper-left north-window studio light!
    let L = normalize(vec3f(-.82, .44, .36));

    // 1) Sculpted proportional neck & collarbone drawn first so gown/coat wraps cleanly over it.
    let neck_x = select(-.018, -.019, lady);
    let neck_w = select(.074, .062, lady) + select(.045, .110, lady) * smoothstep(.475, .330, p.y);
    let neck_d = max(abs(p.x - neck_x) - neck_w, max(p.y - .515, select(.360, .300, lady) - p.y));
    let neck_m = cnv_dab(neck_d, soft + mix(.005, .024, smoothstep(0., .09, p.x - neck_x)));
    if neck_m > .001 {
        let nx = clamp((p.x - neck_x) / max(neck_w, .02), -1., 1.);
        let cyl_n = normalize(vec3f(nx * .86, select(-.10, .18 * smoothstep(.42, .33, p.y), lady), sqrt(max(.12, 1. - nx * nx * .82))));
        let ndl = saturate(dot(cyl_n, L));
        let jaw_sh = smoothstep(.505, .410, p.y - .10 * nx);
        let clav = select(0., exp(-cnv_sq((p.y - (.366 + .018 * abs(p.x - neck_x))) / .014)) * smoothstep(.17, .01, abs(p.x - neck_x)), lady);
        let lit_n = saturate(ndl * (.26 + .74 * jaw_sh) + .24 * clav * smoothstep(.10, -.11, p.x));
        let n_cool = select(vec3f(.14, .10, .078), vec3f(.17, .125, .098), lady);
        var ncol = mix(select(vec3f(.034, .015, .009), vec3f(.045, .020, .012), lady), n_cool, smoothstep(.05, .34, lit_n));
        ncol = mix(ncol, select(vec3f(.32, .18, .11), vec3f(.40, .24, .16), lady), smoothstep(.28, .82, lit_n)) * (.90 + .18 * fine + .10 * brush);
        if lady {
            let cy_p = .412 + 1.25 * cnv_sq(p.x - neck_x);
            let bead = length(vec2f((fract((p.x - neck_x) * 42.) - .5) / 42., p.y - cy_p));
            let pm = cnv_dab(bead - .0058, soft + .0022) * smoothstep(.074, .052, abs(p.x - neck_x));
            let p_lit = .12 + .88 * smoothstep(.055, -.058, p.x);
            ncol = mix(ncol, vec3f(.68, .58, .44) * p_lit, pm * .85);
            imp = mix(imp, .86 * p_lit, pm);
        }
        col = mix(col, ncol, neck_m);
        imp = mix(imp, .14 + .46 * lit_n, neck_m);
        flow = mix(flow, vec2f(.18, -.98), neck_m);
    }

    // 2) Broad dignified shoulders & dark wool coat / scooped crimson-burgundy velvet bodice.
    //    Lost shadow-side edge merges naturally into the deep burnt-umber ground.
    let cx_sh = select(-.018, -.015, lady);
    let sh_rise = select(.032, .008, lady) * exp(-cnv_sq((p.x - cx_sh) / .14));
    let sh_y = select(.434, .395, lady) + sh_rise - select(.48, .58, lady) * cnv_sq(p.x - cx_sh) - .045 * smoothstep(.05, .34, p.x);
    let scoop_y = select(1., .332 + 1.85 * cnv_sq(p.x - cx_sh), lady);
    let body_top = select(sh_y, min(sh_y, scoop_y), lady);
    let edge_sh = soft + mix(.007, .045, smoothstep(-.02, .30, p.x));
    let torso_m = cnv_dab(p.y - body_top, edge_sh);
    if torso_m > .001 {
        let tex = cnv_fbm2(p * vec2f(14., 7.) + vec2f(3.2, 1.7));
        let sh_lit = smoothstep(.18, -.30, p.x) * smoothstep(.04, .45, p.y);
        var garment: vec3f;
        if lady {
            let fold = .55 + .45 * sin(p.x * 20. + p.y * 9. + tex * 2.6);
            let dark_v = mix(vec3f(.015, .007, .007), imprim * .30, .40);
            garment = mix(dark_v, vec3f(.135, .028, .032), sh_lit * fold) * (.84 + .32 * tex);
        } else {
            let lap_l = smoothstep(.052, .010, abs(p.x + .055 + .18 * (.42 - p.y))) * smoothstep(.12, .42, p.y) * smoothstep(.46, .39, p.y);
            let lap_r = smoothstep(.045, .010, abs(p.x - .032 - .16 * (.42 - p.y))) * smoothstep(.14, .42, p.y) * smoothstep(.46, .39, p.y);
            let dark_w = mix(vec3f(.010, .008, .008), imprim * .26, .38);
            garment = mix(dark_w, vec3f(.045, .034, .026), sh_lit * (.60 + .40 * tex))
                    + vec3f(.034, .026, .019) * (lap_l * (.45 + .55 * sh_lit) + lap_r * .22);
        }
        col = mix(col, garment, torso_m);
        imp = mix(imp, .10 + .22 * sh_lit, torso_m);
        flow = mix(flow, normalize(vec2f(-.38 * sign(p.x + .02), -.92)), torso_m);
    }

    // 3) Founder's starched 1890s wing collar & broad silk Ascot cravat / Lady's scooped lace fichu.
    if !lady {
        let sw = .005 + .056 * smoothstep(.31, .445, p.y);
        let shirt = cnv_dab(max(abs(p.x + .012) - sw, max(p.y - .450, .31 - p.y)), soft + .004) * torso_m;
        let cw = .030 + .018 * smoothstep(.425, .31, p.y);
        let crav = cnv_dab(max(abs(p.x + .012) - cw, max(p.y - .430, .28 - p.y)), soft + .004) * torso_m;
        let wing_y = .448 + .10 * abs(p.x + .014);
        let wing = cnv_dab(max(abs(p.y - wing_y) - .018, abs(p.x + .014) - .060), soft + .004);
        let w_lit = .12 + .88 * smoothstep(.052, -.055, p.x + .014);
        let b_sh = .30 + .70 * smoothstep(.470, .425, p.y);
        col = mix(col, vec3f(.54, .46, .36) * w_lit * b_sh, shirt * .92);
        col = mix(col, vec3f(.028, .016, .016) * (.40 + .90 * w_lit) * (.78 + .22 * sin(p.x * 75. + p.y * 24.)), crav);
        let pin = cnv_dab(length(p - vec2f(-.012, .366)) - .0056, soft + .0014);
        col = mix(col, vec3f(.74, .55, .22), pin);
        col = mix(col, vec3f(.64, .56, .44) * w_lit * b_sh * (.92 + .16 * fine), wing);
        imp = mix(imp, .82 * w_lit * b_sh, max(wing, pin));
    } else {
        let span_l = smoothstep(.195, .125, abs(p.x - cx_sh));
        let lace = cnv_dab(abs(p.y - scoop_y) - .022, soft + .006) * span_l;
        let fil = .35 + .65 * smoothstep(.36, .72, cnv_fbm2(p * 78.));
        let l_lit = .10 + .90 * smoothstep(.12, -.15, p.x);
        col = mix(col, vec3f(.56, .48, .36) * l_lit, lace * fil * .78);
        imp = mix(imp, .74 * l_lit, lace * fil);
    }

    // 4) Classical human head proportions & unified sculpted hair masses (no floating cap!).
    let head_c = select(vec2f(-.016, .642), vec2f(-.014, .636), lady);
    let head_r = select(vec2f(.146, .178), vec2f(.138, .168), lady);
    let t = (p - head_c) / head_r;

    if lady {
        let bun = cnv_dab(length((t - vec2f(-.44, .78)) / vec2f(.52, .48)) - 1., soft * 5. + .07);
        let pomp = cnv_dab(length((t - vec2f(-.04, .30)) / vec2f(1.20, 1.08)) - 1., soft * 5. + .07) * smoothstep(-.30, .12, t.y);
        let hm = max(bun, pomp);
        if hm > .001 {
            let str = cnv_fbm2(cnv_rot(t, .36) * vec2f(5.5, 22.));
            let hl = smoothstep(.55, -.78, t.x) * smoothstep(-.25, .92, t.y);
            let hdark = mix(vec3f(.016, .009, .007), imprim * .32, .30);
            col = mix(col, mix(hdark, vec3f(.17, .085, .042), hl * (.40 + .70 * str)), hm * mix(.55, 1., smoothstep(.95, -.10, t.x)));
            imp = mix(imp, .18 + .32 * hl, hm);
        }
    } else {
        let crown_bg = cnv_dab(length((t - vec2f(-.04, .26)) / vec2f(1.09, .96)) - 1., soft * 5. + .07) * smoothstep(-.18, .24, t.y);
        if crown_bg > .001 {
            let str = cnv_fbm2(t * vec2f(10., 16.));
            let hl = smoothstep(.50, -.75, t.x) * smoothstep(-.10, .95, t.y);
            let hdark = mix(vec3f(.015, .010, .008), imprim * .28, .28);
            col = mix(col, mix(hdark, vec3f(.105, .074, .052), hl * (.42 + .68 * str)), crown_bg * mix(.50, 1., smoothstep(.92, -.15, t.x)));
            imp = mix(imp, .16 + .24 * hl, crown_bg);
        }
    }

    let ear_m = cnv_dab(length((t - vec2f(-.90, -.06)) / vec2f(.10, .19)) - 1., soft * 4. + .05);
    if ear_m > .001 {
        let es = .20 + .36 * smoothstep(.10, -.20, t.x + .90) * smoothstep(-.25, .15, t.y);
        col = mix(col, select(vec3f(.26, .13, .08), vec3f(.34, .18, .11), lady) * es, ear_m * .80);
        if lady {
            let drop = cnv_dab(length(t - vec2f(-.90, -.27)) - .060, soft * 4. + .02);
            col = mix(col, vec3f(.74, .66, .52), drop);
            imp = mix(imp, .86, drop);
        }
    }

    // 5) Fuller oval jaw & rounded sculpted chin (zero pinched V-chin!).
    let jaw_w = select(.95, .92, lady)
              - .08 * smoothstep(-.28, -.92, t.y)
              - .030 * exp(-cnv_sq((t.y - .34) / .24))
              + .075 * exp(-cnv_sq((t.y + .44) / .28));
    let sx = t.x / max(jaw_w, .58);
    let sy = t.y;
    let chin_round = smoothstep(-.58, -.94, sy);
    let r2 = sx * sx + sy * sy - .12 * chin_round * exp(-cnv_sq(sx / .52));
    let sk_soft = mix(.042, .19, smoothstep(.26, .92, t.x));
    let skull_m = 1. - smoothstep(.95 - sk_soft, 1.02 + sk_soft * .45, sqrt(max(r2, 0.)));

    if skull_m > .001 {
        // Subtle 8-deg regal 3/4 turn into symmetric head-local 3D coordinates (hx, hy, hz).
        let cy = .9903; let sy_r = .1392;
        let z0 = sqrt(max(.06, 1. - min(r2, .94)));
        let hx = sx * cy - z0 * sy_r;
        let hz = sx * sy_r + z0 * cy;
        let hy = sy;

        // ---- STRUCTURAL SARGENT / ASARO CRANIAL PLANES ----
        var hn = vec3f(hx * .82, hy * .64, max(.26, hz));
        let temp_m = smoothstep(.38, .65, abs(hx)) * smoothstep(-.12, .24, hy) * smoothstep(.84, .46, hy);
        hn.x += sign(hx) * .68 * temp_m;
        hn.z -= .22 * temp_m;

        // Brow ridge overhang + deep recessed upper eye sockets (no bright lower eye rings!).
        let brow = exp(-cnv_sq((hy - .21) / .080)) * smoothstep(.72, .10, abs(hx));
        hn.y += .36 * brow;
        hn.z += .20 * brow;
        let orb = exp(-cnv_sq((hx + .40) / .22) - cnv_sq((hy - .065) / .095))
                + exp(-cnv_sq((hx - .40) / .22) - cnv_sq((hy - .065) / .095));
        hn.y -= select(1.02, .82, lady) * orb;
        hn.z -= .24 * orb;

        // Zygomatic cheekbones (carving luminous lit cheek & Rembrandt shadow cheek triangle!).
        let cheek_l = exp(-cnv_sq((hx + .48) / .24) - cnv_sq((hy + .16) / .16));
        let cheek_r = exp(-cnv_sq((hx - .48) / .24) - cnv_sq((hy + .16) / .16));
        hn.y += .28 * (cheek_l + cheek_r);
        hn.z += .30 * (cheek_l + cheek_r);
        let buccal = (exp(-cnv_sq((hx + .52) / .22)) + exp(-cnv_sq((hx - .52) / .22))) * exp(-cnv_sq((hy + .40) / .17));
        hn.y -= select(.24, .16, lady) * buccal;

        // Three-plane anatomical nose (dorsal ridge, sharp shadow side plane, flared alae, dark base).
        let n_span = smoothstep(.15, .05, hy) * smoothstep(-.30, -.18, hy);
        let nw = .108 + .054 * smoothstep(.05, -.24, hy);
        let n_side = exp(-cnv_sq((abs(hx) - nw * .76) / (nw * .52))) * n_span;
        let n_ridge = exp(-cnv_sq(hx / (nw * .56))) * n_span;
        let n_tip = exp(-cnv_sq(hx / .120) - cnv_sq((hy + .240) / .070));
        let n_wings = (exp(-cnv_sq((hx + .135) / .058)) + exp(-cnv_sq((hx - .135) / .058))) * exp(-cnv_sq((hy + .255) / .048));
        let n_base = exp(-cnv_sq(hx / .175) - cnv_sq((hy + .295) / .038));
        hn.x += sign(hx) * (.92 * n_side + .46 * n_wings);
        hn.z += .44 * n_ridge + .42 * n_tip + .22 * n_wings;
        hn.y += .16 * n_tip - 1.05 * n_base;

        // Mouth barrel & rounded chin boss.
        let mouth_w = smoothstep(.35, .06, abs(hx));
        hn.y -= .34 * exp(-cnv_sq((hy + .448) / .038)) * mouth_w;
        hn.y += .40 * exp(-cnv_sq((hy + .518) / .042)) * mouth_w;
        hn.y -= .30 * exp(-cnv_sq((hy + .605) / .046)) * smoothstep(.30, .05, abs(hx));
        let chin_b = exp(-cnv_sq(hx / .25) - cnv_sq((hy + .76) / .14));
        hn.y += .30 * chin_b;
        hn.z += .28 * chin_b;

        let hn_u = normalize(hn);
        let N = normalize(vec3f(hn_u.x * cy + hn_u.z * sy_r, hn_u.y, -hn_u.x * sy_r + hn_u.z * cy));
        let ndl_raw = dot(N, L);

        // Decisive cast shadows from nose & brow overhang + warm Rembrandt far-cheek triangle!
        let nose_sh = smoothstep(.03, .18, hx) * smoothstep(.56, .22, hx) * smoothstep(.04, -.12, hy) * smoothstep(-.46, -.24, hy);
        let brow_sh = smoothstep(-.06, .14, hy) * smoothstep(.23, .10, hy)
                    * (smoothstep(.08, .28, hx) * smoothstep(.76, .40, hx) * .84
                     + smoothstep(-.64, -.34, hx) * smoothstep(-.14, -.34, hx) * .36);
        let rembrandt = .32 * cheek_r * (1. - nose_sh);
        let key_vis = saturate(1. - .76 * nose_sh - .66 * brow_sh);

        let ndl_p = ndl_raw + .11 * brush;
        let light_v = saturate(ndl_p * key_vis + rembrandt * .45);
        let shadow_fam = smoothstep(-.12, .40, ndl_p * (.30 + .70 * key_vis) + rembrandt * .35);
        let ao = 1. - .46 * orb - .52 * n_base;

        // ---- ZORN 4-COLOR OLD-MASTER FLESH PALETTE (calibrated: zero flat white blowout!) ----
        let flesh_sh = select(vec3f(.034, .014, .009), vec3f(.044, .019, .012), lady);
        let flesh_cool = select(vec3f(.165, .130, .102), vec3f(.20, .155, .128), lady);
        let flesh_mid = select(vec3f(.28, .155, .095), vec3f(.35, .20, .135), lady);
        let flesh_hi = select(vec3f(.50, .32, .21), vec3f(.58, .39, .28), lady);

        // Warm burnt-sienna imprimatura subtly glowing inside transparent thin shadows!
        var skin = mix(mix(flesh_sh, imprim * .88, .34), flesh_mid, shadow_fam * ao);
        // Cool Zorn olive-slate halftone along turning planes (temple, lower cheek, jaw)!
        let cool_zone = exp(-cnv_sq((ndl_p - .20) / .22)) * (.45 + .55 * temp_m + .45 * smoothstep(.12, -.55, hy));
        skin = mix(skin, flesh_cool * (.85 + .30 * ao), saturate(cool_zone) * .52);
        // Warm loaded lights strictly on planes catching the upper-left light!
        skin = mix(skin, flesh_hi, smoothstep(.32, .88, light_v * ao));
        // Warm vermilion blood transition at shadow terminator + rosy cheeks & nose tip!
        skin += vec3f(.13, .028, .012) * exp(-cnv_sq((ndl_p - .03) / .20)) * key_vis;
        let blush = (cheek_l + .72 * cheek_r + .45 * n_tip) * (.24 + .76 * light_v);
        skin += vec3f(.082, .015, .010) * blush * select(.85, 1.25, lady);
        // Warm reflected light tucked strictly inside shadow cheek (capped below midtone!).
        skin += vec3f(.052, .023, .011) * saturate(N.x) * (1. - shadow_fam) * (.5 + .5 * smoothstep(.2, -.6, hy));
        skin *= .88 + .20 * fine + .14 * brush;

        // Oily impasto specular highlight ONLY on brow ridge, nose bridge/tip & lit cheekbone!
        let H_p = normalize(L + vec3f(0., 0., 1.));
        let spec = cnv_pow(saturate(dot(N, H_p)), 22.) * key_vis * ao;
        skin += vec3f(.24, .18, .125) * spec;

        // ---- REGAL DEEP-SET HOODED EYES (true midpoint hy = 0.016, 5-eye width canon!) ----
        for (var e = 0; e < 2; e++) {
            let re = e == 1;
            let ec = vec2f(select(-.40, .40, re), .016);
            let er = vec2f(.158, .046);
            let ep = (vec2f(hx, hy) - ec) / er;
            let arch = sqrt(max(1. - ep.x * ep.x, 0.));
            let lid_sh = exp(-cnv_sq((ep.y - .62 * arch) / .42)) * smoothstep(1.22, .20, abs(ep.x));
            let crease = exp(-cnv_sq((ep.y - 1.15 * arch - .22) / .38)) * smoothstep(1.24, .28, abs(ep.x));
            let lo_lid = exp(-cnv_sq((ep.y + .80 * arch + .18) / .44)) * smoothstep(1.15, .28, abs(ep.x));
            skin *= 1. - .60 * lid_sh - .38 * crease - .20 * lo_lid;
            let eye_open = smoothstep(.02, .24, 1. - ep.x * ep.x) * smoothstep(.94, .44, abs(ep.y + .10) / max(arch, .10));
            if eye_open > .01 {
                let esh = select(.52, .18, re) * smoothstep(.70, -.60, ep.y);
                var eye_c = vec3f(.17, .14, .12) * (.24 + .76 * esh);
                let ic = ec + vec2f(-.012, .008);
                let ir = length((vec2f(hx, hy) - ic) / vec2f(.072, .062));
                let iris_c = mix(vec3f(.024, .015, .010), vec3f(.088, .052, .028), smoothstep(.42, .88, ir)) * select(1., .52, re);
                eye_c = mix(eye_c, iris_c, 1. - smoothstep(.72, 1.06, ir));
                eye_c = mix(eye_c, vec3f(.006, .004, .004), 1. - smoothstep(.34, .58, ir));
                let gl = length((vec2f(hx, hy) - (ic + vec2f(-.022, .016))) / vec2f(.018, .016));
                eye_c += vec3f(.64, .56, .44) * exp(-gl * gl * 2.6) * select(.95, .35, re);
                skin = mix(skin, eye_c, eye_open * select(.90, .80, re));
            }
            let bc = vec2f(select(-.41, .41, re), select(.152, .168, lady));
            let bp = vec2f(hx - bc.x, hy - bc.y);
            let bx = bp.x * select(-1., 1., re);
            let arch_y = select(.012 * sin(saturate((bx + .20) / .40) * 3.14159) - .018 * smoothstep(.08, .26, bx) + .014 * smoothstep(.04, -.18, bx),
                                .036 * sin(saturate((bx + .20) / .40) * 3.14159) - .022 * smoothstep(.06, .24, bx), lady);
            let bm = exp(-cnv_sq(bp.x / .22) - cnv_sq((bp.y - arch_y) / select(.042, .027, lady)));
            let b_hair = .58 + .42 * fibres(vec2f(hx * 34., hy * 16.));
            let b_col = select(vec3f(.028, .018, .013), vec3f(.030, .016, .011), lady) * select(.90, .52, re);
            skin = mix(skin, b_col, saturate(bm * b_hair * select(.88, .72, lady)));
        }

        skin *= 1. - .65 * (cnv_gauss(vec2f(hx, hy), vec2f(-.082, -.280), vec2f(.040, .021))
                          + cnv_gauss(vec2f(hx, hy), vec2f(.086, -.280), vec2f(.038, .020)));

        // Expressive proportional mouth + soft corner warmth/dimples.
        let lx = hx / select(.28, .26, lady);
        let bow = .018 * (1. - 2. * lx * lx);
        let up_l = exp(-lx * lx - cnv_sq((hy + .445 - bow) / .032));
        let lo_l = exp(-cnv_sq(lx * 1.12) - cnv_sq((hy + .512) / .042));
        let pline = exp(-cnv_sq(lx * .98) - cnv_sq((hy + .475) / .011));
        let corners = cnv_gauss(vec2f(hx, hy), vec2f(-.25, -.478), vec2f(.048, .026))
                    + cnv_gauss(vec2f(hx, hy), vec2f(.25, -.478), vec2f(.048, .026));
        let lip_c = select(vec3f(.22, .075, .052), vec3f(.34, .095, .075), lady);
        skin = mix(skin, lip_c * (.24 + .44 * shadow_fam), up_l * .68);
        skin = mix(skin, lip_c * (.42 + .88 * light_v) + vec3f(.12, .08, .05) * spec, lo_l * .78);
        skin *= 1. - .58 * pline - .34 * corners;

        // ---- UNIFIED DARK WALNUT / CHESTNUT HAIR MASSES & FOUNDER'S FULL BEARD ----
        let sf = cnv_fbm2(vec2f(hx * 9. + .28 * hy, hy * 4.8));
        let sfin = fibres(vec2f(hx * 24., hy * 9.));
        if !lady {
            let cheek_line = -.36 + .16 * min(cnv_sq(hx), .70) + .05 * (sf - .5);
            let beard = smoothstep(cheek_line + .14, cheek_line - .15, hy);
            let sideb = (smoothstep(-.60, -.80, hx) + smoothstep(.60, .80, hx)) * smoothstep(.34, .06, hy) * smoothstep(-.84, -.34, hy);
            // Gracefully drooping 1890s chevron moustache curving around mouth corners!
            let stache = saturate(1.15 * (cnv_gauss(cnv_rot(vec2f(hx + .11, hy + .415), -.28), vec2f(0.), vec2f(.20, .058))
                                        + cnv_gauss(cnv_rot(vec2f(hx - .11, hy + .415), .28), vec2f(0.), vec2f(.19, .056))));
            let b_mask = saturate(max(max(beard, sideb), stache) - lo_l * .75 * (1. - stache));
            let b_lit = .12 + .88 * saturate(light_v * .85 + .08);
            let b_col = mix(vec3f(.018, .012, .009), vec3f(.115, .084, .062),
                            smoothstep(.35, .88, sf + .22 * sfin + .18 * smoothstep(.05, -.55, hx)));
            skin = mix(skin, b_col * b_lit, b_mask * .95);

            // Natural swept gentleman's hairline curving smoothly down into temples & sideburns!
            let hl = .50 - .28 * cnv_sq(hx) - .06 * hx + .045 * (sf - .5);
            let crown_m = smoothstep(hl - .10, hl + .10, hy);
            let clit = .10 + .90 * smoothstep(.50, -.68, hx) * smoothstep(.15, .92, hy);
            let crown_c = mix(vec3f(.016, .011, .008), vec3f(.105, .076, .056), .45 * sf + .35 * sfin + .25 * smoothstep(-.10, -.72, hx));
            skin = mix(skin, crown_c * clit, crown_m * .96);
        } else {
            let part_v = .07 * exp(-cnv_sq((hx + .03) / .12));
            let hl = .52 - .30 * cnv_sq(hx) - part_v + .04 * (sf - .5);
            let hm = saturate(max(smoothstep(hl - .09, hl + .08, hy),
                                  (smoothstep(-.70, -.90, hx) + smoothstep(.66, .86, hx)) * smoothstep(-.12, .28, hy) * .88));
            let hlit = .12 + .88 * smoothstep(.48, -.70, hx) * smoothstep(-.05, .92, hy);
            let sheen_b = exp(-cnv_sq((hy - .58 + .16 * hx) / .14)) * smoothstep(.25, -.58, hx);
            let hc = mix(vec3f(.018, .010, .007), vec3f(.175, .086, .042), .42 * sf + .32 * sfin + .58 * sheen_b);
            skin = mix(skin, hc * hlit, hm * .96);
        }

        let contour_w = skull_m * mix(.68, 1., smoothstep(.92, -.08, t.x));
        col = mix(col, skin, contour_w);
        // Impasto STRICTLY in the loaded lights (dark shadow side stays thin & velvety!).
        let face_imp = .10 + .72 * smoothstep(.26, .86, light_v * ao) + .26 * spec;
        imp = mix(imp, face_imp, contour_w);
        let face_flow = normalize(mix(vec2f(-.32, -.94), vec2f(.92, -.24 * t.x), smoothstep(-.12, .45, t.y)));
        flow = mix(flow, face_flow, contour_w);
    }

    // Founder's sculpted chin beard overhanging naturally down onto the standing wing collar!
    if !lady {
        let bt = cnv_dab(length((t - vec2f(.03, -.90)) / vec2f(.58, .26)) - 1., soft * 5. + .12) * smoothstep(-.56, -.88, t.y);
        if bt > .001 {
            let sf2 = cnv_fbm2(t * vec2f(10., 14.));
            let b_lit = .10 + .78 * smoothstep(.45, -.55, t.x);
            let bc = mix(vec3f(.018, .012, .009), vec3f(.098, .072, .052), sf2);
            col = mix(col, bc * b_lit, bt * .90);
            imp = mix(imp, .14 + .20 * b_lit, bt);
        }
    }
    return OilSample(col, saturate(imp), flow);
}

// ---------------------------------------------------------------------------
// 2. ALPINE TARN AT DUSK (subject 0 + photo 10): Bierstadt / Calame alpine oil.
//    Smooth-max jagged alpine granite spires (zero vertical cliff cuts!), 4-plane
//    aerial perspective, shaggy irregular alpine spruces, moored wooden skiff.
// ---------------------------------------------------------------------------
fn cnv_alpine_ridge(x: f32) -> f32 {
    let pk1 = .76 - .56 * abs(x - .92) - .16 * max(0., x - .92);
    let pk2 = .64 - .64 * abs(x - .54);
    let pk3 = .64 - .62 * abs(x - 1.26);
    let base = cnv_smax(cnv_smax(pk1, pk2, .045), cnv_smax(pk3, .45, .045), .045);
    return base + .052 * (cnv_fbm(vec2f(x * 5.8, 1.7)) - .5) + .018 * (fibres(vec2f(x * 22., 3.1)) - .5);
}

fn cnv_lake(q: vec2f, soft: f32) -> OilSample {
    let p = vec2f(q.x * 1.50, q.y);
    let shore = .360;
    let in_water = p.y < shore;

    let depth = max(shore - p.y, .003);
    let z_w = .08 / (depth + .04);
    let rip1 = cnv_fbm2(vec2f(p.x * 8. + z_w * .7, z_w * 4.5)) - .5;
    let rip2 = fibres(vec2f(p.x * 32., z_w * 12.5)) - .5;
    let disp = vec2f(rip1 * .034 + rip2 * .010, rip1 * .016 + rip2 * .007) * smoothstep(0., .08, depth);
    let sp = select(p, vec2f(p.x + disp.x, clamp(2. * shore - p.y + disp.y, shore + .005, .98)), in_water);
    let sf = soft * select(1., 2.0, in_water);

    let sun_pos = vec2f(.42, .56);
    let sun_glow = exp(-2.5 * dot((sp - sun_pos) * vec2f(.85, 1.25), (sp - sun_pos) * vec2f(.85, 1.25)));
    var col = mix(vec3f(.86, .54, .26), vec3f(.10, .18, .32), smoothstep(.32, .96, sp.y + .06 * (sp.x - .5)));
    col = mix(col, vec3f(.50, .30, .28), .38 * exp(-cnv_sq((sp.y - .60) / .18))) + vec3f(.38, .22, .09) * sun_glow;

    let cw = cnv_fbm2(vec2f(sp.x * 2.3 + sp.y * 1.1, sp.y * 6.5 + .35 * sin(sp.x * 2.2)));
    let cw_hi = cnv_fbm2(vec2f(sp.x * 2.3 + sp.y * 1.1 - .14, sp.y * 6.5 - .20));
    let cl_m = smoothstep(.46, .74, cw) * smoothstep(.36, .58, sp.y);
    let cl_l = saturate(.35 + 1.5 * (cw - cw_hi) + .65 * sun_glow);
    col = mix(col, mix(vec3f(.15, .18, .27), vec3f(.92, .67, .40), cl_l), cl_m * .74);
    var imp = .16 + .48 * cl_m * cl_l + .26 * sun_glow;
    var flow = normalize(vec2f(.96, .18 * (cw - .5)));

    // Plane 1: Seamless jagged alpine granite & glacier massif (zero vertical cliff seams!).
    let ridge = cnv_alpine_ridge(sp.x);
    let m1 = cnv_dab(sp.y - ridge, sf * 1.05);
    if m1 > .001 {
        let slope = (cnv_alpine_ridge(sp.x + .018) - cnv_alpine_ridge(sp.x - .018)) / .036;
        let facet = cnv_fbm(vec2f(sp.x * 14. + sp.y * 16., sp.y * 12. - sp.x * 9.));
        let couloir = cnv_fbm2(vec2f(sp.x * 22. - sp.y * 16., sp.y * 9. + sp.x * 7.));
        let sunlit = smoothstep(-.42, .42, slope + 1.05 * (facet - .5));
        let snow = smoothstep(.54, .78, facet * .62 + couloir * .42 + .95 * (sp.y - .56) + .14 * sunlit);
        var pk = mix(mix(vec3f(.075, .105, .185), vec3f(.32, .22, .17), sunlit),
                     mix(vec3f(.24, .31, .45), vec3f(.94, .70, .46), sunlit), snow);
        let mist = smoothstep(.62, .38, sp.y);
        pk = mix(pk, mix(vec3f(.28, .35, .46), vec3f(.64, .48, .35), sun_glow), mist * .70);
        col = mix(col, pk, m1);
        imp = mix(imp, .20 + .68 * snow * sunlit * (1. - mist), m1);
        flow = mix(flow, normalize(vec2f(select(.72, -.72, slope > 0.), -.68)), m1);
    }

    // Plane 2: Mid-ground forested alpine foothills wrapped in blue evening mist.
    let spur = .435 + .11 * exp(-4. * cnv_sq(sp.x - .20)) + .10 * exp(-3.5 * cnv_sq(sp.x - 1.35))
             + .045 * (cnv_fbm2(vec2f(sp.x * 3.4 + 4.2, 6.1)) - .5) + .016 * (fibres(vec2f(sp.x * 24., 8.4)) - .5);
    let m2 = cnv_dab(sp.y - spur, sf * 1.15);
    if m2 > .001 {
        let can = cnv_fbm2(vec2f(sp.x * 16., sp.y * 24.));
        var sc = mix(vec3f(.038, .062, .078), vec3f(.11, .14, .10), can * (.5 + .7 * smoothstep(.9, .3, sp.x)));
        sc = mix(sc, vec3f(.32, .35, .40) + vec3f(.18, .10, .05) * sun_glow, smoothstep(.45, .34, sp.y) * .48);
        col = mix(col, sc, m2);
        imp = mix(imp, .18 + .16 * can, m2);
    }

    // Plane 3: Near pine headland on the right.
    let head_y = .360 + .068 * smoothstep(.88, 1.48, sp.x) + .020 * (cnv_fbm2(vec2f(sp.x * 9., 2.)) - .5);
    let m3 = cnv_dab(sp.y - head_y, sf * 1.2) * smoothstep(.80, .94, sp.x);
    col = mix(col, mix(vec3f(.025, .040, .032), vec3f(.090, .078, .048), cnv_fbm2(sp * 22.)), m3);

    // Alpine water tint, Fresnel & fine delicate horizontal dusk glints.
    if in_water {
        let fres = mix(.68, .32, smoothstep(0., .32, depth));
        col = mix(vec3f(.016, .032, .044), col * vec3f(.74, .79, .84), fres);
        let glint = smoothstep(.68, .90, fibres(vec2f(p.x * 14. + rip1 * 4., z_w * 30.)))
                  * exp(-cnv_sq((p.x - .44) / (.22 + .38 * depth)));
        col += vec3f(.62, .42, .20) * glint * (.22 + .50 * smoothstep(.30, .02, depth));
        imp = .16 + .56 * glint;
        flow = vec2f(.99, .04 * rip1);
    }

    // Plane 4: Broad, ragged Bierstadt alpine conifers with irregular drooping boughs!
    for (var i = 0; i < 4; i++) {
        let tx = array<f32, 4>(.12, .26, 1.38, 1.25)[i];
        let tall = array<f32, 4>(.86, .65, .74, .50)[i];
        let by = array<f32, 4>(.10, .14, .17, .22)[i];
        if p.y > by && p.y < tall + .03 {
            let hu = (p.y - by) / max(tall - by, .1);
            let sway = array<f32, 4>(.020, -.016, -.022, .012)[i] * sin(hu * 3.1);
            let dx = p.x - (tx + sway);
            let trunk_m = cnv_dab(abs(dx) - (.011 - .008 * hu), soft * 1.1);
            let adx = abs(dx);
            let side_s = sign(dx);
            let limb_phase = hu * 16. + adx * 16. + side_s * 1.7 + f32(i) * 3.1;
            let limb = .5 + .5 * sin(limb_phase + 2.4 * fibres(vec2f(dx * 14. + f32(i) * 5., hu * 12.)));
            let spiky = cnv_fbm(vec2f(dx * 26. + f32(i) * 4.7, hu * 24. + adx * 22.));
            let gap = fibres(vec2f(side_s * 4.3 + f32(i) * 7.1, hu * 9.));
            let env = array<f32, 4>(.185, .135, .158, .115)[i] * (1. - .88 * cnv_pow(hu, .80)) * smoothstep(.08, .20, hu);
            let reach = env * (.32 + .54 * limb + .46 * spiky) * (.65 + .70 * gap);
            let fol_m = cnv_dab(adx - reach, soft + .0035) * step(.14, hu);
            let tip_hole = smoothstep(.40, .86, adx / max(reach, .01)) * smoothstep(.56, .76, fibres(vec2f(p.x * 52. + f32(i) * 5., p.y * 44. + f32(i) * 3.)));
            let tm = max(trunk_m, fol_m * (1. - .82 * tip_hole));
            if tm > .001 {
                let sky_s = smoothstep(-.05, .08, select(dx, -dx, i >= 2));
                let bc = mix(vec3f(.012, .022, .015), vec3f(.085, .090, .042), saturate(.30 * spiky + .65 * sky_s * limb));
                col = mix(col, mix(bc, vec3f(.045, .028, .018) * (.55 + .6 * sky_s), trunk_m * (1. - fol_m * .6)), tm);
                imp = mix(imp, .20 + .34 * spiky * sky_s, tm);
                flow = mix(flow, normalize(vec2f(sign(dx + .001) * .72, -.64)), tm);
            }
        }
    }

    // Foreground rocky mossy shore bank & weathered wooden skiff.
    let bank_y = .152 - .072 * smoothstep(0., 1., p.x) + .044 * smoothstep(1.05, 1.50, p.x) + .030 * (cnv_fbm2(vec2f(p.x * 4.5, 3.2)) - .5);
    let bank_m = cnv_dab(p.y - bank_y, soft + .004);
    if bank_m > .001 {
        let soil = cnv_fbm2(p * vec2f(18., 30.));
        let rock = smoothstep(.56, .74, cnv_fbm2(p * vec2f(14., 22.) + vec2f(4.1, 1.7)));
        let bl = smoothstep(0., .14, p.y) * smoothstep(0., .6, p.x);
        var bc = mix(vec3f(.026, .022, .014), vec3f(.11, .085, .042), soil * (.4 + .7 * bl));
        bc = mix(bc, vec3f(.17, .15, .11) * (.5 + .7 * bl), rock * .72);
        col = mix(col, bc, bank_m);
        imp = mix(imp, .30 + .34 * rock * bl, bank_m);
        flow = mix(flow, vec2f(.92, -.32), bank_m);
    }
    let bx = p.x - .86; let by = p.y - .205;
    let sheer = .012 * bx * bx / .008;
    let hull_m = cnv_dab(max(abs(bx) - .095 + .42 * max(.012 - by, 0.), max(by - .015 - sheer, -by - .022)), soft * 1.1);
    col = mix(col, mix(vec3f(.040, .022, .015), vec3f(.24, .16, .09), smoothstep(.004, .018, by - sheer) * smoothstep(.09, -.08, bx)), hull_m);
    return OilSample(col, saturate(imp), flow);
}

// ---------------------------------------------------------------------------
// 3. CLIPPER IN A DUSK SWELL (subject 5): Turner / Aivazovsky marine oil.
// ---------------------------------------------------------------------------
fn cnv_clipper(q: vec2f, soft: f32) -> OilSample {
    let p = vec2f(q.x * 1.52, q.y);
    let horizon = .375;
    let sun = vec2f(.44, .63);
    let ds = p - sun;
    let glow = exp(-2.8 * dot(ds * vec2f(.9, 1.1), ds * vec2f(.9, 1.1)));
    let cf = cnv_fbm2(vec2f(p.x * 2.1 + p.y * 1.4, p.y * 3.8 - p.x * .6));
    let cu = cnv_fbm2(vec2f(p.x * 2.1 + p.y * 1.4 - .16, p.y * 3.8 - p.x * .6 - .18));
    let shafts = (.5 + .5 * sin(atan2(ds.y, ds.x) * 11. + 1.2)) * smoothstep(-.1, -.75, ds.y) * exp(-1.6 * abs(ds.x + ds.y * .45));

    var col = mix(vec3f(.042, .062, .088), vec3f(.24, .27, .30), smoothstep(.30, .74, cf));
    let rim_lit = saturate((cf - cu) * 2.2 + .55) * glow;
    col = mix(col, vec3f(.76, .58, .36), saturate(.58 * glow * (.4 + .8 * cf) + .45 * rim_lit));
    col += vec3f(.92, .68, .35) * cnv_pow(glow, 2.2) * .55 + vec3f(.32, .25, .16) * shafts * .35;
    col = mix(col, vec3f(.36, .35, .33) + vec3f(.26, .18, .09) * glow, exp(-cnv_sq((p.y - horizon) / .085)) * .55);
    var imp = .14 + .54 * rim_lit + .38 * glow * glow;
    var flow = normalize(vec2f(.82, .52 - .3 * cf));

    let cape_y = horizon + .042 * exp(-12. * cnv_sq(p.x - .18)) + .014 * (cnv_fbm2(vec2f(p.x * 11., 2.)) - .5);
    col = mix(col, vec3f(.15, .18, .22), cnv_dab(p.y - cape_y, soft * 2. + .004) * step(horizon - .01, p.y) * smoothstep(.50, .28, p.x) * .42);

    let sp = cnv_rot(p - vec2f(.92, .365), -.115);
    let rig = min(min(cnv_sd_seg(sp, vec2f(-.20, .34), vec2f(-.38, .07)), cnv_sd_seg(sp, vec2f(-.02, .44), vec2f(-.20, .24))),
                  min(cnv_sd_seg(sp, vec2f(.15, .36), vec2f(-.02, .24)), cnv_sd_seg(sp, vec2f(.15, .36), vec2f(.26, .04))));
    col = mix(col, vec3f(.045, .040, .036), cnv_dab(rig - .0016, soft * 1.1) * .68);

    for (var j = 0; j < 2; j++) {
        let fj = f32(j);
        let ju = (sp.y - (.065 + .01 * fj)) / max(.235 - .07 * fj, .05);
        if ju > 0. && ju < 1. {
            let le = mix(-.39 + .05 * fj, -.20 - .05 * fj, ju) - .018 * sin(ju * 3.14159);
            let re = mix(-.23 - .05 * fj, -.195 - .05 * fj, ju) - .022 * sin(ju * 3.14159);
            let jm = cnv_dab(max(le - sp.x, sp.x - re), soft * 1.1);
            if jm > .001 {
                let st = saturate((sp.x - le) / max(re - le, .01));
                col = mix(col, mix(vec3f(.86, .72, .50), vec3f(.24, .22, .21), smoothstep(.15, .95, st)), jm);
                imp = mix(imp, .62 * (1. - st), jm);
            }
        }
    }

    for (var m = 0; m < 3; m++) {
        let mx = array<f32, 3>(-.19, -.01, .16)[m] + .055 * sp.y;
        let tall = array<f32, 3>(.39, .46, .34)[m];
        if sp.y > -.02 && sp.y < tall {
            col = mix(col, vec3f(.035, .024, .016), cnv_dab(abs(sp.x - mx) - (.0042 - .002 * sp.y / tall), soft));
        }
        for (var k = 0; k < 3; k++) {
            let y0 = .055 + .118 * f32(k);
            let hs = .098 - .014 * f32(k);
            if y0 + hs > tall - .015 { continue; }
            let u = (sp.y - y0) / hs;
            let hw = (array<f32, 3>(.076, .084, .064)[m] - .013 * f32(k)) * (1. - .16 * u);
            col = mix(col, vec3f(.030, .022, .015), cnv_dab(max(abs(sp.y - (y0 + hs)) - .0024, abs(sp.x - mx) - hw * 1.12), soft));
            if u > 0. && u < 1. {
                let belly = sin(3.14159 * u);
                let dx = sp.x - (mx - .028 * belly);
                let sm = cnv_dab(max(abs(dx) - hw, (y0 + .012 * (1. - cnv_sq(dx / max(hw, .01)))) - sp.y), soft * 1.1);
                if sm > .001 {
                    let across = dx / max(hw, .01);
                    let lit = saturate(.55 - .48 * across + .24 * belly - .28 * smoothstep(.55, 1., u)) * select(1., .78, m == 2);
                    col = mix(col, mix(vec3f(.17, .17, .19), vec3f(.88, .74, .52), lit) * (.90 + .20 * cnv_fbm2(sp * 38.)), sm);
                    imp = mix(imp, .28 + .58 * lit, sm);
                    flow = mix(flow, normalize(vec2f(-.35, .93)), sm);
                }
            }
        }
    }

    col = mix(col, vec3f(.032, .022, .015), cnv_dab(cnv_sd_seg(sp, vec2f(-.25, .025), vec2f(-.42, .085)) - .0035, soft));
    let sheer = .028 + .16 * sp.x * sp.x + .018 * smoothstep(.14, .28, sp.x);
    let hm = cnv_dab(max(abs(sp.x) - (.265 + .32 * sp.y), max(sp.y - sheer, -sp.y - .072)), soft * 1.1);
    if hm > .001 {
        let hlit = smoothstep(.18, -.26, sp.x);
        var hc = mix(vec3f(.016, .014, .015), vec3f(.075, .052, .034), hlit * smoothstep(-.05, .03, sp.y));
        let stripe = cnv_dab(abs(sp.y - (.004 + .12 * sp.x * sp.x)) - .007, soft) * step(abs(sp.x), .23);
        hc = mix(hc, vec3f(.44, .32, .16) * (.45 + .55 * hlit) * (.4 + .6 * step(.38, fract(sp.x * 26.))), stripe);
        col = mix(col, hc, hm);
        imp = mix(imp, .24, hm);
    }
    let lant = exp(-dot((sp - vec2f(.225, .026)) * 55., (sp - vec2f(.225, .026)) * 55.));
    col += vec3f(.95, .62, .20) * lant;
    imp = max(imp, .88 * lant);

    for (var i = 0; i < 6; i++) {
        let k = f32(i) / 5.;
        let yb = mix(horizon - .005, .065, cnv_pow(k, 1.35));
        let amp = mix(.008, .042, k);
        let freq = mix(15., 4.8, k);
        let ph = f32(i) * 2.37;
        let wn = cnv_fbm2(vec2f(p.x * mix(10., 3.2, k) + f32(i) * 1.7, f32(i) * 4.3)) - .5;
        let ang = p.x * freq + ph + wn * 2.2;
        let crest = yb + amp * (sin(ang) + .28 * cos(2. * ang) + .65 * wn);
        let wm = cnv_dab(p.y - crest, soft * 1.15);
        if wm > .001 {
            let depth = saturate((crest - p.y) / max(.045 + .095 * k, .02));
            let sw = cos(ang);
            let sun_b = exp(-cnv_sq((p.x - .48) / (.36 + .25 * k)));
            let trans = smoothstep(.44, .02, depth) * (.40 + .60 * sun_b) * (.55 + .45 * smoothstep(-.4, .6, sw));
            let lace = cnv_fbm2(vec2f(p.x * mix(28., 14., k) + depth * 4., p.y * mix(65., 34., k)));
            var sea = mix(vec3f(.036, .088, .094), vec3f(.013, .028, .042), smoothstep(.18, .85, depth));
            sea = mix(sea, vec3f(.14, .30, .23), trans * .82);
            let sref = smoothstep(.1, .85, -sw) * (.25 + .75 * sun_b) * (.6 + .6 * lace);
            sea += vec3f(.48, .36, .21) * sref * smoothstep(.85, .10, depth) * (.45 + .55 * (1. - k));
            let foam = saturate(smoothstep(.22, 0., depth - .06 * (lace - .3)) * smoothstep(.26, .66, lace + .25 * sw)
                              + smoothstep(.62, .84, lace) * smoothstep(.65, .05, depth) * .48);
            let fc = mix(vec3f(.36, .40, .42), vec3f(.85, .75, .58), .35 + .65 * sun_b);
            sea = mix(sea, fc, foam * .86);
            if i == 1 || i == 2 {
                let bow = exp(-dot((p - vec2f(.66, .325)) * vec2f(14., 22.), (p - vec2f(.66, .325)) * vec2f(14., 22.)));
                sea = mix(sea, fc * 1.05, saturate(bow * (.55 + .7 * lace)));
            }
            col = mix(col, sea, wm);
            imp = mix(imp, .18 + .66 * foam + .24 * sref, wm);
            flow = mix(flow, normalize(vec2f(.92, sw * .38)), wm);
        }
    }
    return OilSample(col, saturate(imp), flow);
}

// ---------------------------------------------------------------------------
// 4. CHIAROSCURO STILL LIFE (subject 7, "larder"): Chardin / Kalf mood.
// ---------------------------------------------------------------------------
fn cnv_larder(q: vec2f, soft: f32) -> OilSample {
    let p = vec2f(q.x * .839, q.y);
    let L = normalize(vec3f(-.66, .56, .50));
    let H = normalize(L + vec3f(0., 0., 1.));
    let bg_n = cnv_fbm2(p * 7.5 + vec2f(1.4, 3.8));
    var col = vec3f(.022, .014, .009) * (.70 + .60 * bg_n)
            + vec3f(.062, .036, .018) * exp(-2.5 * dot(p - vec2f(.22, .68), p - vec2f(.22, .68)));
    var imp = .08 + .06 * bg_n;
    var flow = normalize(vec2f(.72, .68));

    let table_m = cnv_dab(p.y - (.345 + .008 * sin(p.x * 5.2)), soft + .003);
    if table_m > .001 {
        let on_c = cnv_dab(p.x - (.66 + .045 * sin(p.y * 14. + .5) + .08 * smoothstep(.34, 0., p.y)), soft + .005);
        var tbl = mix(vec3f(.064, .038, .022), vec3f(.024, .015, .010), smoothstep(.275, .255, p.y))
                * (.75 + .5 * cnv_fbm2(vec2f(p.x * 14., p.y * 42.)));
        let fp = p.x * 19. + p.y * select(4.5, 11., p.y > .26) + 1.8 * cnv_fbm2(p * 7.);
        let cn = normalize(vec3f(-cos(fp) * .42, select(-.35, .75, p.y > .26), .65));
        let cndl = saturate(dot(cn, L));
        let cfall = smoothstep(.72, .08, p.x) * (.55 + .45 * smoothstep(.02, .33, p.y));
        var linen = mix(vec3f(.085, .068, .050), vec3f(.62, .53, .40), saturate(cndl * (.42 + .68 * cfall) + .12 * (.5 + .35 * sin(fp))));
        linen = mix(linen, linen * vec3f(.72, .38, .32), exp(-cnv_sq((p.y - .13 - .015 * sin(p.x * 14.)) / .012)) * .45);
        tbl = mix(tbl, linen, on_c);
        let csh = max(max(cnv_gauss(p, vec2f(.62, .31), vec2f(.11, .026)), cnv_gauss(p, vec2f(.45, .30), vec2f(.10, .028))),
                      max(cnv_gauss(p, vec2f(.31, .285), vec2f(.085, .024)),
                          max(cnv_gauss(p, vec2f(.18, .255), vec2f(.085, .022)), cnv_gauss(p, vec2f(.47, .235), vec2f(.11, .035)))));
        col = mix(col, tbl * (1. - .78 * saturate(csh)), table_m);
        imp = mix(imp, .16 + .38 * on_c * cndl, table_m);
        flow = mix(flow, normalize(vec2f(.32, -.94)), table_m);
    }

    // Tarnished brass goblet (shifted cleanly left of the pear for crisp silhouette separation!).
    let g = p - vec2f(.215, .33);
    if g.y > 0. && g.y < .26 && abs(g.x) < .09 {
        let gw = select(.044 * smoothstep(.045, 0., g.y) + .009, .012 + .046 * cnv_pow(saturate((g.y - .11) / .14), .55), g.y > .11);
        let gm = cnv_dab(abs(g.x) - gw, soft);
        if gm > .001 {
            let gx = clamp(g.x / max(gw, .005), -1., 1.);
            let gn = normalize(vec3f(gx, .15, sqrt(max(.04, 1. - gx * gx))));
            let gs = cnv_pow(saturate(dot(gn, H)), 28.);
            col = mix(col, mix(vec3f(.045, .028, .012), vec3f(.48, .33, .13), saturate(dot(gn, L))) + vec3f(.86, .72, .44) * gs, gm);
            imp = mix(imp, .34 + .54 * gs, gm);
        }
    }

    // Cut-crystal claret decanter with glowing ruby caustic & window highlights.
    let dc = p - vec2f(.60, .32);
    if dc.y > 0. && dc.y < .44 && abs(dc.x) < .11 {
        var dw = .021;
        if dc.y < .25 {
            let u = (dc.y - .115) / .135;
            dw = max(.088 * sqrt(max(.06, 1. - min(u * u, .94))), .062 * smoothstep(.05, 0., dc.y));
        } else if dc.y < .37 {
            dw = .021 + .007 * exp(-cnv_sq((dc.y - .31) / .012)) + .009 * smoothstep(.34, .37, dc.y);
        } else {
            let su = (dc.y - .405) / .034;
            dw = .026 * sqrt(max(0., 1. - min(su * su, 1.)));
        }
        let dm = cnv_dab(abs(dc.x) - dw, soft);
        if dm > .001 {
            let dx = clamp(dc.x / max(dw, .005), -1., 1.);
            let ef = cnv_pow(abs(dx), 2.6);
            let in_w = smoothstep(.183, .167, dc.y);
            let caust = exp(-cnv_sq((dc.x - .022) / .028) - cnv_sq((dc.y - .075) / .042));
            var gc = mix(mix(col * .85, vec3f(.14, .13, .11), .28 + .45 * ef), vec3f(.055, .007, .009) + vec3f(.38, .038, .022) * caust, in_w * .92);
            gc += vec3f(.32, .06, .04) * exp(-cnv_sq((dc.y - .175) / .005)) * smoothstep(.98, .2, abs(dx));
            let spec = exp(-cnv_sq((dx + .52) / .14)) * smoothstep(.04, .21, dc.y) * smoothstep(.24, .14, dc.y)
                     + .75 * exp(-cnv_sq((dx + .45) / .18)) * smoothstep(.25, .36, dc.y)
                     + .90 * exp(-cnv_sq((dx + .38) / .24)) * smoothstep(.37, .43, dc.y);
            gc += vec3f(.88, .80, .68) * spec + vec3f(.24, .21, .17) * ef * smoothstep(.2, -.8, dx);
            col = mix(col, gc, dm);
            imp = mix(imp, .22 + .72 * spec, dm);
        }
    }

    // Velvety crimson peach.
    let fd = (p - vec2f(.42, .385)) / vec2f(.074, .072);
    let dimp = .12 * exp(-cnv_sq((fd.x - .05) / .35)) * step(0., fd.y);
    let fr2 = dot(fd, fd) + dimp * smoothstep(.4, 1., fd.y);
    let fm = 1. - smoothstep(.92, 1.04, sqrt(max(fr2, 0.)));
    if fm > .001 {
        let fn_v = normalize(vec3f(fd.x, fd.y + .18 * dimp, sqrt(max(.01, 1. - min(fr2, .99)))));
        let ndl = saturate(dot(fn_v, L));
        let blush = smoothstep(-.4, .65, -fd.x * .6 + fd.y * .5 + .35 * (cnv_fbm2(p * 32.) - .5));
        let fs = cnv_pow(saturate(dot(fn_v, H)), 22.);
        col = mix(col, mix(vec3f(.52, .30, .065), vec3f(.48, .068, .032), blush) * (.10 + .92 * ndl)
                     + vec3f(.16, .11, .06) * smoothstep(0., -.8, fn_v.y) + vec3f(.62, .52, .40) * fs, fm);
        imp = mix(imp, .30 + .52 * fs + .24 * ndl, fm);
    }

    // Leaning Bosc russet pear + woody stem.
    let pp = cnv_rot(p - vec2f(.295, .365), .22);
    let py = pp.y / .115;
    let pw = (.064 * sqrt(max(0., 1. - cnv_sq(clamp((py + .22) / .65, -1., 1.))))
            + .035 * exp(-cnv_sq((py - .42) / .38))) * smoothstep(.92, .72, py);
    let pm = cnv_dab(abs(pp.x) - pw, soft * 1.1) * step(-.82, py) * step(py, .90);
    if pm > .001 {
        let px = clamp(pp.x / max(pw, .005), -1., 1.);
        let pn = normalize(vec3f(px * .9, py * .45, sqrt(max(.05, 1. - px * px * .82))));
        let ndl = saturate(dot(pn, L));
        let rus = mix(vec3f(.38, .26, .065), vec3f(.26, .14, .042), smoothstep(.42, .76, cnv_fbm2(p * 44.)));
        let pb = mix(rus, vec3f(.48, .24, .065), smoothstep(.1, .75, -px + .2 * py) * .55);
        let ps = cnv_pow(saturate(dot(pn, H)), 16.);
        col = mix(col, pb * (.12 + .92 * ndl) + vec3f(.14, .11, .06) * smoothstep(0., -.7, py) + vec3f(.52, .44, .30) * ps, pm);
        imp = mix(imp, .34 + .46 * ps, pm);
    }
    col = mix(col, vec3f(.055, .034, .018), cnv_dab(cnv_sd_seg(pp, vec2f(0., .096), vec2f(-.016, .135)) - .0038, soft));

    // Luminous cadmium-gold lemon focal accent.
    let lp = cnv_rot(p - vec2f(.185, .282), -.18);
    let lx = lp.x / .072;
    let ly = lp.y * (1. + .22 * cnv_pow(abs(lx), 2.5)) / .050;
    let lr2 = lx * lx + ly * ly;
    let lm = 1. - smoothstep(.90, 1.04, sqrt(max(lr2, 0.)));
    if lm > .001 {
        let pr = fibres(p * 135.) - .5;
        let ln = normalize(vec3f(lx, ly, sqrt(max(.01, 1. - min(lr2, .99)))) + vec3f(pr, -pr, 0.) * .08);
        let ndl = saturate(dot(ln, L));
        let ls = cnv_pow(saturate(dot(ln, H)), 26.);
        col = mix(col, mix(vec3f(.16, .10, .015), vec3f(.78, .58, .085), ndl)
                     + vec3f(.20, .15, .04) * smoothstep(0., -.8, ly) + vec3f(.86, .78, .54) * ls, lm);
        imp = mix(imp, .48 * ndl + .48 * ls, lm);
    }

    // Cascading cluster of dusty-bloom purple grapes.
    let g_pos = array<vec3f, 12>(
        vec3f(.368, .320, .025), vec3f(.416, .326, .026), vec3f(.464, .318, .025), vec3f(.506, .306, .024),
        vec3f(.386, .286, .027), vec3f(.434, .290, .028), vec3f(.482, .282, .026),
        vec3f(.410, .256, .027), vec3f(.458, .258, .026), vec3f(.498, .248, .024),
        vec3f(.438, .226, .025), vec3f(.472, .212, .023)
    );
    for (var i = 0; i < 12; i++) {
        let gp = g_pos[i];
        let gd = (p - gp.xy) / gp.z;
        let r2 = dot(gd, gd);
        if r2 < 1.12 {
            let gm = 1. - smoothstep(.88, 1.04, sqrt(max(r2, 0.)));
            let gn = normalize(vec3f(gd.x, gd.y, sqrt(max(.01, 1. - min(r2, .99)))));
            let ndl = saturate(dot(gn, L));
            let csh = .45 + .55 * smoothstep(.20, .33, gp.y) * smoothstep(.52, .36, gp.x);
            let gs = cnv_pow(saturate(dot(gn, H)), 36.) * csh;
            var gc = mix(vec3f(.020, .009, .022), vec3f(.12, .038, .095), ndl * csh);
            gc = mix(gc, vec3f(.24, .22, .30), smoothstep(.15, .85, ndl) * .42 * csh);
            gc += vec3f(.14, .025, .045) * smoothstep(.25, -.75, dot(gn, L)) * .22 + vec3f(.72, .68, .66) * gs;
            col = mix(col, gc, gm);
            imp = mix(imp, .24 + .62 * gs, gm);
        }
    }
    return OilSample(col, saturate(imp), flow);
}

// ---------------------------------------------------------------------------
// 5. RAG PAPER, FOXING, RECESSED MAT & CALLIGRAPHIC CAPTION (for prints/photos)
// ---------------------------------------------------------------------------
fn cnv_rag_paper(q: vec2f, m: vec2f, seed: f32, pixel: f32) -> vec3f {
    let cloud = cnv_fbm2(q * 4.5 + vec2f(seed * 3.1, seed * 1.7));
    let close = 1. - smoothstep(.0006, .0024, pixel);
    let pulp = (fibres(m * 280. + vec2f(seed * 7.3, 2.1)) - .5) * .05 * close;
    let laid = (.5 + .5 * cos(m.y * 2800.)) * .022 * close;
    var paper = vec3f(.82, .74, .57) * (.94 + .09 * cloud + pulp - laid);
    let edge_age = smoothstep(.18, .01, min(min(q.x, 1. - q.x), min(q.y, 1. - q.y)));
    paper = mix(paper, paper * vec3f(.91, .84, .70), edge_age * (.35 + .35 * cloud));
    let fox = saturate(smoothstep(.69, .84, cnv_fbm2(q * 19. + vec2f(seed * 5.7, seed * 2.9))) * (.45 + .55 * edge_age) * .75
                     + smoothstep(.78, .88, fibres(q * 54. + vec2f(seed * 11.1, 4.3))) * .45);
    return mix(paper, vec3f(.52, .34, .18), fox * .42);
}

fn cnv_print_mat(q: vec2f, dims: vec2f, col_in: vec3f, soft: f32, plate_mark: bool) -> vec3f {
    var col = col_in;
    let border = vec2f(.009) / max(dims, vec2f(.10));
    if plate_mark {
        let pmb = border + vec2f(.011) / max(dims, vec2f(.10));
        let pm_d = cnv_sd_box(q - .5, vec2f(.5) - pmb);
        let tl = step(0., (q.y - .5) - (q.x - .5) * .6);
        col *= 1. + mix(.04, -.07, tl) * smoothstep(.006, -.002, abs(pm_d));
        let rule_d = abs(cnv_sd_box(q - .5, vec2f(.5) - pmb - vec2f(.004) / max(dims, vec2f(.10))));
        col = mix(col, vec3f(.12, .09, .07), .30 * cnv_dab(rule_d - .0015, soft));
    }
    let in_x = min(q.x, 1. - q.x);
    let in_y = min(q.y, 1. - q.y);
    let win_d = min(in_x - border.x, in_y - border.y);
    let drop_t = smoothstep(border.y * .9, 0., (1. - border.y) - q.y) * step(border.x, q.x) * step(q.x, 1. - border.x);
    let drop_l = smoothstep(border.x * .8, 0., q.x - border.x) * step(border.y, q.y) * step(q.y, 1. - border.y);
    col *= 1. - .34 * max(drop_t, drop_l * .85);
    let bev = cnv_dab(abs(win_d) - .0045, soft);
    let mat_col = vec3f(.81, .74, .58) * (.97 + .05 * fibres(q * 40.));
    col = mix(col, mat_col, cnv_dab(win_d, soft));
    col = mix(col, vec3f(.90, .85, .74) * select(.72, 1.06, q.y < .5 || q.x > .5), bev * .82);
    return col;
}

fn cnv_caption(q: vec2f, soft: f32, y_line: f32, half_w: f32, seed: f32) -> f32 {
    let ax = abs(q.x - .5);
    if ax > half_w || abs(q.y - y_line) > .028 { return 0.; }
    let letter = fibres(vec2f(q.x * 165. + seed * 7., q.y * 95.));
    let space = smoothstep(.28, .44, fibres(vec2f(q.x * 26. + seed * 3., 1.7)));
    let stroke = cnv_dab(abs(q.y - y_line) - .0055, soft * 1.1) * smoothstep(.42, .68, letter) * space;
    let sub = cnv_dab(abs(q.y - (y_line - .016)) - .0024, soft * 1.1) * step(ax, half_w * .55) * smoothstep(.44, .70, fibres(vec2f(q.x * 195., 9.3)));
    return saturate(stroke * .85 + sub * .65);
}

// ---------------------------------------------------------------------------
// 6. BOTANICAL COPPERPLATES (subjects 2 & 8): Two completely distinct species!
// ---------------------------------------------------------------------------
fn cnv_botanical(q: vec2f, m: vec2f, dims: vec2f, soft: f32, pixel: f32, foxglove: bool) -> vec3f {
    var col = cnv_rag_paper(q, m, select(2.3, 8.7, foxglove), pixel);
    let p = vec2f((q.x - .5) * .781, q.y);
    let ink = vec3f(.085, .062, .048);
    let wc = cnv_fbm2(p * 26. + vec2f(1.2, 4.5));

    if !foxglove {
        let sx = .038 * sin((p.y - .20) * 6.2) - .012 * (p.y - .45);
        let sd = abs(p.x - sx) - (.0058 - .0016 * smoothstep(.20, .70, p.y));
        if p.y > .17 && p.y < .66 {
            col = mix(col, mix(vec3f(.17, .24, .10), vec3f(.30, .36, .16), smoothstep(.005, -.005, p.x - sx)) * (.88 + .22 * wc), cnv_dab(sd, soft) * .86);
            col = mix(col, ink, cnv_dab(abs(sd) - .0014, soft) * .78);
        }
        for (var i = 0; i < 6; i++) {
            let k = f32(i); let side = select(-1., 1., i % 2 == 0);
            let ry = .26 + .064 * k;
            let rx = .038 * sin((ry - .20) * 6.2) - .012 * (ry - .45);
            let len = .165 - .012 * k;
            let d = cnv_rot(p - vec2f(rx, ry), -side * (.52 + .08 * k));
            let along = (d.x * side) / len; let across = d.y / len;
            if along > -.05 && along < 1.05 && abs(across) < .45 {
                let hw = .26 * sin(3.14159 * saturate(along)) * cnv_pow(saturate(1. - .35 * along), .5) * (1. + .09 * sin(along * 46.));
                let ld = (abs(across) - hw) * len;
                let lm = cnv_dab(ld, soft);
                if lm > .001 {
                    let lw = mix(vec3f(.24, .34, .14), vec3f(.11, .21, .085), along * .5 + .45 * smoothstep(-.018, -.001, ld) + .3 * (wc - .5));
                    col = mix(col, lw, lm * .84);
                    let ink_m = saturate(cnv_dab(abs(ld) - .0013, soft) * .76 + cnv_dab(abs(across) * len - .0013, soft) * .58
                                       + cnv_dab(abs(fract(along * 8.5 - abs(across) * 5.2) - .5) * .018 - .0009, soft * 1.1) * .28 * step(.06, along));
                    col = mix(col, ink, ink_m * lm);
                }
            }
        }
        let broot = vec2f(.038 * sin((.52 - .20) * 6.2) - .012 * (.52 - .45), .52);
        let btip = vec2f(.155, .645);
        col = mix(col, vec3f(.18, .25, .10), cnv_dab(cnv_sd_seg(p, broot, btip) - .0026, soft) * .85);
        let bp = cnv_rot(p - btip, .42);
        let bd = length((bp - vec2f(0., .024)) / vec2f(.024 * (1. - .35 * smoothstep(0., .05, bp.y)), .038)) - 1.;
        let bm = cnv_dab(bd * .026, soft);
        if bm > .001 {
            col = mix(col, mix(vec3f(.16, .24, .10), vec3f(.62, .11, .14), smoothstep(.002, .036, bp.y)) * (.88 + .22 * wc), bm * .88);
            col = mix(col, ink, cnv_dab(abs(bd * .026) - .0013, soft) * .80);
        }
        let rd = (p - vec2f(-.012, .725)) * vec2f(1., 1.06);
        let r = length(rd); let a = atan2(rd.x, rd.y);
        for (var tier = 0; tier < 4; tier++) {
            let tf = f32(tier); let reach = .148 - .029 * tf; let petals = 5. + tf;
            let as_a = a + .62 * tf + .12 * sin(a * 2. + tf);
            let lobe = abs(sin(.5 * petals * as_a));
            let edge = r - reach * (.66 + .34 * cnv_pow(max(lobe, .001), .65) + .06 * sin(as_a * petals * 2. + tf));
            let pm = cnv_dab(edge, soft);
            if pm > .001 {
                let rad = saturate(r / max(reach, .01));
                var pet = mix(vec3f(.44, .052, .078), vec3f(.68, .15, .19), smoothstep(.18, .75, rad + .15 * tf));
                pet = mix(pet, vec3f(.86, .52, .50), smoothstep(.62, .98, rad) * (1. - .22 * tf) * (.6 + .4 * lobe));
                pet *= (.92 + .16 * wc - .14 * smoothstep(-.014, -.001, edge)) * (1. - .24 * smoothstep(reach * .65, reach * .32, r));
                col = mix(col, pet, pm * .86);
                col = mix(col, ink, cnv_dab(abs(edge) - .0012, soft) * .62);
            }
        }
        let hm = cnv_dab(r - .022, soft);
        col = mix(col, mix(vec3f(.38, .22, .04), vec3f(.72, .52, .12), fibres(p * 260.)), hm * .92);
        col = mix(col, ink, cnv_dab(abs(r - .022) - .0012, soft) * .65);
    } else {
        for (var l = 0; l < 3; l++) {
            let ang = array<f32, 3>(-.68, .62, -1.05)[l];
            let len = array<f32, 3>(.22, .20, .15)[l];
            let d = cnv_rot(p - vec2f(-.01, .21), -ang);
            let along = d.y / len; let across = d.x / len;
            if along > 0. && along < 1. && abs(across) < .45 {
                let ld = (abs(across) - .24 * sin(3.14159 * cnv_pow(saturate(along), .72))) * len;
                let lm = cnv_dab(ld, soft);
                if lm > .001 {
                    let lc = mix(vec3f(.16, .27, .14), vec3f(.09, .18, .10), .45 * smoothstep(-.015, -.001, ld) + .35 * along + .3 * (wc - .5));
                    col = mix(col, lc, lm * .84);
                    col = mix(col, ink, saturate(cnv_dab(abs(ld) - .0013, soft) * .74 + cnv_dab(abs(across) * len - .0014, soft) * .55) * lm);
                }
            }
        }
        let sx = -.035 * sin((p.y - .18) * 3.8) + .018 * (p.y - .50);
        let sd = abs(p.x - sx) - (.0054 - .0032 * smoothstep(.20, .86, p.y));
        if p.y > .18 && p.y < .86 {
            col = mix(col, vec3f(.16, .25, .12) * (.9 + .2 * wc), cnv_dab(sd, soft) * .86);
            col = mix(col, ink, cnv_dab(abs(sd) - .0012, soft) * .76);
        }
        for (var b = 0; b < 7; b++) {
            let bf = f32(b); let side = select(1., -1., b % 2 == 0);
            let by = .35 + .072 * bf;
            let bx = -.035 * sin((by - .18) * 3.8) + .018 * (by - .50);
            let sz = 1. - .095 * bf;
            let bo = vec2f(bx + side * .058 * sz, by - .015 * sz);
            col = mix(col, vec3f(.15, .23, .11), cnv_dab(cnv_sd_seg(p, vec2f(bx, by + .016), bo + vec2f(-side * .02 * sz, .025 * sz)) - .0018, soft) * .85);
            let bp = cnv_rot(p - bo, side * .58);
            let u = (bp.y + .055 * sz) / (.105 * sz);
            if u > -.08 && u < 1.08 && abs(bp.x) < .06 * sz {
                let bw = (.034 * cnv_pow(saturate(1. - u), .55) + .012 * (1. - u * .45)) * sz;
                let bd = max(abs(bp.x) - bw, max(bp.y - .048 * sz, -.054 * sz + .006 * sz * cos(bp.x * 110. / max(sz, .3)) - bp.y));
                let bm = cnv_dab(bd, soft);
                if bm > .001 {
                    let thr = smoothstep(.36, .02, u);
                    var bc = mix(vec3f(.28, .20, .54), vec3f(.14, .11, .38), smoothstep(.2, .85, u) + .35 * smoothstep(0., .03 * sz, abs(bp.x)));
                    bc = mix(bc, vec3f(.72, .64, .78), thr * .72);
                    bc = mix(bc, vec3f(.16, .06, .18), smoothstep(.72, .86, fibres(bp * 260. + vec2f(bf * 4.1, 2.3))) * thr * .75) * (.90 + .20 * wc);
                    col = mix(col, bc, bm * .88);
                    col = mix(col, ink, cnv_dab(abs(bd) - .0012, soft) * .70);
                }
            }
        }
        let sc = vec2f(.20, .23); let sr = length(p - sc);
        if sr < .065 {
            let star = sr - (.034 + .012 * cos(5. * atan2(p.x - sc.x, p.y - sc.y)));
            col = mix(col, vec3f(.30, .24, .52), cnv_dab(star, soft) * .35);
            col = mix(col, ink, cnv_dab(abs(star) - .0011, soft) * .68);
        }
    }
    col = mix(col, ink, cnv_caption(q, soft, .105, .24, select(2.1, 8.4, foxglove)) * .82);
    return cnv_print_mat(q, dims, col, soft, true);
}

// ---------------------------------------------------------------------------
// 7. ARCHITECT'S BEAUX-ARTS ELEVATION (subject 6): 0.68 x 0.40 m.
// ---------------------------------------------------------------------------
fn cnv_elevation(q: vec2f, m: vec2f, dims: vec2f, soft: f32, pixel: f32) -> vec3f {
    var col = cnv_rag_paper(q, m, 6.2, pixel);
    let ink = vec3f(.075, .058, .050);
    let wc = cnv_fbm2(q * vec2f(14., 9.) + vec2f(2.3, 5.1));
    let px = abs(q.x - .5); let sx = q.x - .5;
    let hair = max(.0013, soft * .9);

    let in_f = step(.065, q.x) * step(q.x, .935) * step(.16, q.y) * step(q.y, .91);
    col = mix(col, mix(col, vec3f(.62, .68, .72), .30 * (.85 + .3 * wc)), smoothstep(.18, .88, q.y) * in_f);
    let my = .52 + .18 * exp(-9. * cnv_sq(q.x - .18)) + .20 * exp(-7. * cnv_sq(q.x - .84)) + .05 * (cnv_fbm2(vec2f(q.x * 7., 2.1)) - .5);
    col = mix(col, col * vec3f(.86, .89, .93), cnv_dab(q.y - my, soft * 3.) * in_f * step(.18, q.y) * .55);

    for (var t = 0; t < 4; t++) {
        let tx = array<f32, 4>(.115, .148, .852, .885)[t];
        let th = array<f32, 4>(.42, .32, .34, .44)[t];
        let tw = array<f32, 4>(.022, .018, .019, .023)[t];
        let ty = (q.y - .18) / th;
        if ty > 0. && ty < 1. {
            let cr = tw * sin(3.14159 * cnv_pow(ty, .65)) * (.75 + .45 * fibres(vec2f(q.x * 65., q.y * 55.)));
            col = mix(col, vec3f(.34, .38, .28) * (.75 + .35 * smoothstep(tx + tw, tx - tw, q.x)), cnv_dab(abs(q.x - tx) - cr, soft * 1.4) * .58);
            col = mix(col, ink, cnv_dab(abs(abs(q.x - tx) - cr) - hair, soft) * .42);
        }
    }

    let bw = .335; let pw = .088;
    let in_body = px < bw && q.y > .21 && q.y < .60;
    let in_pav = px < pw && q.y > .21 && q.y < .68;
    if in_body || in_pav {
        col = mix(col, mix(vec3f(.76, .67, .53), vec3f(.82, .74, .60), f32(in_pav)) * (.94 + .12 * wc), .82);
        if !in_pav && sx > pw && sx < pw + .024 && q.y < .60 { col *= .74; }
    }
    let rw = bw - .24 * (q.y - .60);
    if q.y >= .60 && q.y <= .725 && px < rw && !in_pav {
        col = mix(col, vec3f(.34, .37, .40) * (.90 + .12 * cos(q.x * 180.)) * (.9 + .2 * wc), .80);
    }
    let dd = length(vec2f(px / .084, (q.y - .68) / .135)) - 1.;
    if q.y >= .68 && dd < .02 {
        let rib = exp(-cnv_sq(abs(fract(sx * 42. + .5) - .5) / .08));
        col = mix(col, vec3f(.38, .50, .44) * (.62 + .45 * smoothstep(.07, -.07, sx)) * (1. - .18 * rib), cnv_dab(dd * .084, soft) * .84);
        col = mix(col, ink, cnv_dab(abs(dd * .084) - hair, soft) * .85);
    }
    let cup = cnv_sd_box(vec2f(px, q.y - .832), vec2f(.018, .022));
    col = mix(col, vec3f(.68, .62, .52), cnv_dab(cup, soft) * .80);
    col = mix(col, ink, max(cnv_dab(abs(cup) - hair, soft), cnv_dab(max(px - .0016, max(.854 - q.y, q.y - .905)), soft)) * .86);

    var line = 0.;
    let pod = cnv_sd_box(vec2f(px, q.y - .195), vec2f(.375, .016));
    col = mix(col, vec3f(.68, .60, .48), cnv_dab(pod, soft) * .78);
    line = max(cnv_dab(abs(pod) - hair, soft), cnv_dab(abs(q.y - .179) - hair * 1.4, soft) * step(px, .43));
    for (var i = 0; i < 5; i++) {
        let cy = array<f32, 5>(.21, .34, .455, .56, .60)[i];
        line = max(line, cnv_dab(abs(q.y - cy) - hair * select(1., 1.6, i == 4), soft) * step(px, select(bw + .008, bw, i < 4)));
        if i >= 1 && px < bw { col *= 1. - .22 * smoothstep(cy - .014, cy, q.y) * step(q.y, cy) * select(.6, 1.2, i == 4); }
    }
    if in_body { line = max(line, cnv_dab(abs(px - bw) - hair * 1.2, soft)); }
    if q.y >= .60 && q.y <= .725 { line = max(line, cnv_dab(abs(px - rw) - hair * 1.2, soft)); }
    line = max(line, cnv_dab(abs(q.y - .725) - hair * 1.2, soft) * step(px, bw - .03));

    if px < bw - .016 && in_body {
        let bx = (fract(px * 15. + .5) - .5) / 15.;
        let bid = floor(px * 15. + .5);
        line = max(line, .38 * cnv_dab(abs(abs(bx) - .5 / 15.) - hair * .8, soft));
        let is_g = q.y < .34; let is_1 = q.y >= .34 && q.y < .455; let is_2 = q.y >= .455 && q.y < .56;
        let wy = select(select(select(.58, .506, is_2), .398, is_1), .272, is_g);
        let wh = select(select(select(.012, .031, is_2), .036, is_1), .044, is_g);
        let ww = select(.012, .014, is_g);
        var wd = cnv_sd_box(vec2f(bx, q.y - wy), vec2f(ww, wh));
        if is_g && q.y > wy + wh * .35 { wd = length(vec2f(bx, (q.y - (wy + wh * .35)) * .62)) - ww; }
        let wm = cnv_dab(wd, soft);
        if wm > .001 && bid >= 1.5 {
            col = mix(col, mix(vec3f(.16, .18, .20), vec3f(.34, .37, .40), smoothstep(wy + wh, wy - wh, q.y)), wm * .86);
            col = mix(col, vec3f(.72, .65, .54), max(cnv_dab(abs(bx) - .001, soft), cnv_dab(abs(q.y - wy) - .001, soft)) * wm * .55);
        }
        if bid >= 1.5 {
            line = max(line, cnv_dab(abs(wd) - hair, soft));
            if is_1 { line = max(line, cnv_dab(abs(q.y - (wy + wh + .012 - .55 * abs(bx))) - hair * .9, soft) * step(abs(bx), ww * 1.25)); }
        }
    }
    if in_pav {
        line = max(line, cnv_dab(abs(px - pw) - hair * 1.4, soft));
        if q.y >= .60 && q.y <= .68 {
            line = max(line, max(cnv_dab(abs(q.y - (.675 - .78 * px)) - hair * 1.4, soft), cnv_dab(abs(q.y - .605) - hair * 1.4, soft)));
        }
        let door = min(cnv_sd_box(vec2f(px, q.y - .265), vec2f(.030, .055)), length(vec2f(px, (q.y - .315) * .68)) - .030);
        let bwin = min(cnv_sd_box(vec2f(px, q.y - .47), vec2f(.028, .052)), length(vec2f(px, (q.y - .52) * .65)) - .028);
        col = mix(col, vec3f(.12, .11, .10), cnv_dab(door, soft) * .88);
        col = mix(col, vec3f(.18, .21, .24), cnv_dab(bwin, soft) * .86);
        line = max(line, max(cnv_dab(abs(door) - hair * 1.2, soft), cnv_dab(abs(bwin) - hair, soft)));
        for (var c = 0; c < 2; c++) {
            let cx = array<f32, 2>(.050, .072)[c];
            let cm = cnv_dab(abs(px - cx) - .0055, soft) * step(.21, q.y) * step(q.y, .59);
            col = mix(col, vec3f(.84, .78, .66), cm * .75);
            line = max(line, cnv_dab(abs(abs(px - cx) - .0055) - hair * .8, soft) * step(.21, q.y) * step(q.y, .59));
        }
    }
    col = mix(col, ink, cnv_dab(abs(q.y - .132) - .003, soft) * step(px, .12) * (.35 + .65 * step(.5, fract((q.x - .5) * 42.))));
    line = max(line, max(cnv_dab(abs(cnv_sd_box(q - .5, vec2f(.435, .41))) - hair, soft),
                         cnv_dab(abs(cnv_sd_box(q - .5, vec2f(.445, .42))) - hair * 1.3, soft)));
    line = max(line, cnv_caption(q, soft, .092, .22, 6.6));
    col = mix(col, ink, saturate(line) * .86);
    return cnv_print_mat(q, dims, col, soft, false);
}

// ---------------------------------------------------------------------------
// 8. FIVE BESPOKE ALBUMEN PHOTOGRAPHS (subjects 10, 11, 15, 16, 18).
// ---------------------------------------------------------------------------
fn cnv_albumen(q: vec2f, m: vec2f, dims: vec2f, lum: f32, soft: f32, pixel: f32, seed: f32) -> vec3f {
    let dc = (q - .5) * vec2f(1.05, 1.12);
    let close = 1. - smoothstep(.0006, .0032, pixel);
    let gr = (grain(floor(m * 1100. + seed * 37.)) - .5) * .085 * close;
    let v = saturate(cnv_pow(max(lum * (1. - .42 * dot(dc, dc)) + (cnv_fbm2(q * 6. + seed * 3.1) - .5) * .07 + gr, .0001), .90));
    var col = mix(vec3f(.032, .021, .016), vec3f(.30, .215, .148), smoothstep(0., .52, v));
    col = mix(col, vec3f(.79, .70, .54), smoothstep(.42, 1., v));
    let fade = smoothstep(.09, .015, min(min(q.x, 1. - q.x), min(q.y, 1. - q.y)));
    col = mix(col, mix(col, vec3f(.62, .52, .38), .38), fade);
    return cnv_print_mat(q, dims, col, soft, false);
}

fn cnv_photo_extra(q: vec2f, kind: u32, soft: f32) -> f32 {
    var lum = .5;
    if kind == 5u {
        // Subject 15 (0.36 x 0.13 m, 2.77:1): Panoramic Hotel Staff Group Photo on the Terrace!
        let p = vec2f(q.x * 2.77, q.y);
        let mtn = .60 + .18 * exp(-3.5 * cnv_sq(p.x - .65)) + .22 * exp(-2.8 * cnv_sq(p.x - 2.15)) + .07 * (cnv_fbm2(vec2f(p.x * 2.4, 3.1)) - .5);
        lum = mix(.86 - .12 * q.y, .46 + .16 * cnv_fbm2(p * 6.), cnv_dab(p.y - mtn, soft * 2.));
        lum = mix(lum, .56 - .16 * smoothstep(.35, .65, abs(sin(p.x * 28.))) * smoothstep(.42, .38, p.y), cnv_dab(p.y - .46, soft * 1.2));
        lum = mix(lum, .48 + .08 * (cnv_fbm2(vec2f(p.x * 8., p.y * 24.)) - .5), cnv_dab(p.y - .18, soft * 1.5));
        for (var i = 0; i < 9; i++) {
            let fi = f32(i); let fx = .42 + .24 * fi + .024 * sin(fi * 2.7);
            let hy = .61 + .05 * sin(fi * 1.9 + .5) + .04 * f32(i == 4);
            let sw = .098 + .014 * sin(fi * 3.1);
            let dx = p.x - fx;
            let sh_y = hy - .095 - 3.0 * dx * dx;
            let bm = cnv_dab(max(abs(dx) - (sw + .018 * smoothstep(hy - .14, .08, p.y)), p.y - sh_y), soft * 1.4) * step(.06, p.y);
            var cl = .08 + .08 * smoothstep(.08, -.08, dx);
            if i <= 1 { cl = .72 + .14 * smoothstep(.07, -.07, dx); }
            else if i >= 6 { cl = mix(.09, .74, cnv_dab(abs(dx) - .046, soft * 1.2) * step(p.y, hy - .19)); }
            else { cl = mix(.07, .76, cnv_dab(abs(dx) - .022 * smoothstep(hy - .28, hy - .10, p.y), soft * 1.1) * step(hy - .28, p.y)); }
            lum = mix(lum, cl, bm);
            // Softly connected neck + naturally shaded oval head (no detached lollipop dots!).
            let nm = cnv_dab(max(abs(dx) - .022, abs(p.y - (hy - .072)) - .030), soft * 1.4);
            lum = mix(lum, .24 + .18 * smoothstep(.02, -.02, dx), nm);
            let hd = vec2f(dx / .044, (p.y - hy) / .060);
            let hm = 1. - smoothstep(.82, 1.08, length(hd));
            if hm > .001 {
                let eyes = exp(-cnv_sq((abs(hd.x) - .30) / .22) - cnv_sq((hd.y - .06) / .16));
                let hl = (.22 + .54 * smoothstep(.75, -.65, hd.x) * smoothstep(-.7, .6, hd.y)) * (1. - .38 * eyes);
                lum = mix(lum, mix(hl, .10, smoothstep(.40, .68, hd.y + .35 * hd.x * hd.x)), hm);
            }
            if i <= 1 { lum = mix(lum, .82 - .14 * smoothstep(-.03, .04, dx), cnv_dab((length(vec2f(dx / .046, (p.y - hy - .090) / .052)) - 1.) * .05, soft * 1.6)); }
            else if i >= 6 { lum = mix(lum, .80, cnv_dab((length(vec2f(dx / .046, (p.y - hy - .054) / .018)) - 1.) * .03, soft * 1.6)); }
        }
    } else if kind == 6u {
        // Subject 16 (0.24 x 0.16 m): Vintage Grand Hotel Exterior in Winter Dusk!
        let p = vec2f(q.x * 1.50, q.y);
        let ridge = .58 + .20 * exp(-5. * cnv_sq(p.x - 1.15)) + .14 * exp(-6. * cnv_sq(p.x - .30)) + .05 * (cnv_fbm2(vec2f(p.x * 4.5, 2.2)) - .5);
        lum = mix(.84 - .14 * p.y, .56 + .20 * smoothstep(.58, .78, p.y), cnv_dab(p.y - ridge, soft * 1.8));
        lum = mix(lum, .72 - .14 * (cnv_fbm2(p * 12.) - .5), cnv_dab(p.y - (.32 + .03 * sin(p.x * 2.8)), soft * 1.5));
        let hx = p.x - .75;
        let bldg = max(cnv_dab(cnv_sd_box(vec2f(hx, p.y - .46), vec2f(.42, .14)), soft * 1.2),
                       max(cnv_dab(max(abs(hx) - (.42 - .35 * (p.y - .60)), max(.60 - p.y, p.y - .68)), soft * 1.2),
                           cnv_dab((length(vec2f(hx / .095, (p.y - .68) / .095)) - 1.) * .095, soft * 1.2) * step(.68, p.y)));
        if bldg > .001 {
            let win = step(abs(fract(hx * 16. + .5) - .5), .20) * step(abs(fract((p.y - .34) * 14.) - .5), .26)
                    * step(.34, p.y) * step(p.y, .58) * step(abs(hx), .39);
            lum = mix(lum, mix(.28 + .10 * smoothstep(.35, -.35, hx), .14 + .52 * step(.45, grain(floor(vec2f(hx * 16., p.y * 14.)))), win), bldg);
        }
        for (var i = 0; i < 3; i++) {
            let tx = array<f32, 3>(.12, .22, 1.38)[i]; let th = array<f32, 3>(.66, .50, .62)[i];
            if p.y < th { lum = mix(lum, .09, cnv_dab(abs(p.x - tx) - (th - p.y) * .18 * (.65 + .65 * fibres(p * 32.)), soft * 1.6)); }
        }
    } else {
        // Subject 18 (0.18 x 0.26 m): 1890s Alpine Spire Expedition Photograph!
        let p = vec2f(q.x * .692, q.y);
        lum = .80 - .22 * smoothstep(.42, 1., p.y) + .08 * cnv_fbm2(p * 5.);
        let peak1 = .82 - 1.85 * abs(p.x - .36 - .05 * (p.y - .5));
        let peak2 = .52 - 1.20 * abs(p.x - .12);
        let spire = max(peak1, max(peak2, .28)) + .042 * (cnv_fbm2(vec2f(p.x * 14., 4.1)) - .5);
        let sm = cnv_dab(p.y - spire, soft * 1.2);
        if sm > .001 {
            let lit = smoothstep(.38, .31, p.x - .05 * (p.y - .5));
            lum = mix(lum, mix(.14, .82, smoothstep(.26, .74, lit * .82 + .42 * cnv_fbm2(p * vec2f(22., 18.)))), sm);
        }
        let fg = .26 + .14 * smoothstep(.45, 0., p.x) + .035 * (cnv_fbm2(vec2f(p.x * 10., 8.)) - .5);
        lum = mix(lum, .11 + .06 * cnv_fbm2(p * 24.), cnv_dab(p.y - fg, soft * 1.4));
        // Two tiny expedition climbers silhouetted on the foreground snow ridge.
        for (var c = 0; c < 2; c++) {
            let cx = select(.22, .29, c == 1); let cy = select(.34, .31, c == 1);
            let fig = min(cnv_sd_box(p - vec2f(cx, cy), vec2f(.009, .022)), length(p - vec2f(cx, cy + .028)) - .008);
            lum = mix(lum, .08, cnv_dab(fig, soft * 1.2));
        }
    }
    return lum;
}

// ---------------------------------------------------------------------------
// MASTER ENTRYPOINT
// ---------------------------------------------------------------------------
fn painting_dims(subject: u32) -> vec2f {
    switch subject {
        case 0u:  { return vec2f(.84, .56); }
        case 1u:  { return vec2f(.54, .70); }
        case 2u, 8u: { return vec2f(.25, .32); }
        case 5u:  { return vec2f(.76, .50); }
        case 6u:  { return vec2f(.68, .40); }
        case 7u:  { return vec2f(.52, .62); }
        case 10u: { return vec2f(.28, .18); }
        case 11u: { return vec2f(.16, .23); }
        case 15u: { return vec2f(.36, .13); }
        case 16u: { return vec2f(.24, .16); }
        case 18u: { return vec2f(.18, .26); }
        default:  { return vec2f(.56, .56); }
    }
}

fn painting_surface(v: Varying, face_n: vec3f, pixel: f32) -> CanvasFinish {
    let subject = u32(max(v.uv.x, 0.));
    let kind = subject % 10u;
    let dims = painting_dims(subject);
    let q_raw = vec2f(fract(v.uv.x), v.uv.y);

    // Near-zero cost when far from the camera or tiny in a reflection!
    // Keeps full fidelity at 1.2 m & 4 m (texel <= 0.019), early-outs past ~10-16 m.
    let span = sqrt(dims.x * dims.y);
    if pixel / max(span, .15) >= .028 {
        var far = cnv_far_proxy(subject, kind, q_raw, v.p.x < 0.);
        far.n = face_n;
        return far;
    }

    let m = q_raw * dims;
    let soft = clamp(1.35 * pixel / max(min(dims.x, dims.y), .10), .0010, .06);

    let up_ref = select(vec3f(0., 1., 0.), vec3f(0., 0., 1.), abs(face_n.y) > .95);
    let tang = normalize(cross(up_ref, face_n));
    let bitang = normalize(cross(face_n, tang));
    let view = normalize(f.eye_time.xyz - v.p);
    let ndv = saturate(dot(face_n, view));

    let is_photo = subject >= 10u;
    let is_paper = is_photo || kind == 2u || kind == 8u || kind == 6u;

    let needs_oil = !is_paper || (is_photo && (kind == 0u || kind == 1u));
    var oil = OilSample(vec3f(0.), 0., vec2f(1., 0.));
    if needs_oil {
        let drag_fade = (1. - smoothstep(.0024, .010, pixel)) * select(1., 0., is_photo);
        let drag = (vec2f(fibres(m * vec2f(64., 22.)), fibres(m * vec2f(24., 70.))) - .5) * .0032 * drag_fade;
        let q = clamp(q_raw + drag, vec2f(.001), vec2f(.999));
        switch kind {
            case 0u: { oil = cnv_lake(q, soft); }
            case 1u: { oil = cnv_portrait(q, soft, is_photo || v.p.x < 0.); }
            case 5u: { oil = cnv_clipper(q, soft); }
            default: { oil = cnv_larder(q, soft); }
        }
    }

    if is_paper {
        var col: vec3f;
        if is_photo {
            var lum: f32;
            if kind == 1u {
                let oval_r = length((q_raw - vec2f(.5, .52)) / vec2f(.42, .44));
                lum = mix(dot(oil.col, vec3f(.35, .52, .13)) * 1.48, .16 + .10 * cnv_fbm2(q_raw * 5.), smoothstep(.78, 1.08, oval_r));
            } else if kind == 0u {
                let jetty = cnv_dab(max(abs(q_raw.y - (.19 + .05 * (1. - q_raw.x))) - .014, q_raw.x - .92), soft * 1.2) * step(.52, q_raw.x);
                lum = mix(dot(oil.col, vec3f(.32, .54, .14)) * 1.45, .12, jetty);
            } else {
                lum = cnv_photo_extra(q_raw, kind, soft);
            }
            col = cnv_albumen(q_raw, m, dims, lum, soft, pixel, f32(subject));
        } else if kind == 2u || kind == 8u {
            col = cnv_botanical(q_raw, m, dims, soft, pixel, kind == 8u);
        } else {
            col = cnv_elevation(q_raw, m, dims, soft, pixel);
        }

        let gw = 1. - smoothstep(.003, .012, pixel);
        let glass_n = normalize(face_n
            + tang * (fibres(m * vec2f(6.5, 2.2) + vec2f(1.7, 3.1)) - .5) * .022 * gw
            + bitang * (fibres(m * vec2f(2.4, 7.1) + vec2f(5.3, .9)) - .5) * .018 * gw);
        let refl = reflect(-view, glass_n);
        let fres = .028 + .26 * pow5(ndv);
        let room_ref = (gallery_light(refl, .18) * .34 + energy(volume_uv(v.p + .35 * face_n)).rgb * .18)
                     * vec3f(.94, .98, 1.01) * (.08 + .92 * f.weather.x);
        let rab_sh = smoothstep(0., .012, min(min(m.x, dims.x - m.x), min(m.y, dims.y - m.y)));
        return CanvasFinish(col * (.84 + .16 * rab_sh), glass_n, mix(.13, .22, 1. - rab_sh), room_ref * fres);
    }

    // 19th-century oil paint finish:
    // - Warm burnt-umber imprimatura subtly breathes through thin transparent darks.
    // - Thick hog-bristle impasto strictly in the lights (`imp_l = smoothstep(.32, .86, imp)`).
    // - Fine woven linen canvas tooth visible in thin darks & midtones, hidden under impasto.
    // - Organic stretcher-aligned hairline craquelure (zero polygonal honeycomb!).
    // - Yellowed dammar varnish catching the nearby wall sconces at grazing angles.
    var col = oil.col;
    let imp = oil.impasto;
    let imp_l = smoothstep(.32, .86, imp);
    let close_d = 1. - smoothstep(.0009, .0042, pixel);
    let mid_d = 1. - smoothstep(.0026, .0095, pixel);
    var slope = vec2f(0.);

    if mid_d > 0. {
        let br = cnv_bristle(m, oil.flow, close_d);
        let dab_t = br.x * (.045 + .115 * imp_l) * mid_d;
        col = col * (1. + dab_t) + vec3f(.012, .007, -.004) * dab_t * imp_l;
        // Impasto normal relief strictly in the loaded lights! Darks stay thin & velvety!
        slope += br.yz * (.125 * imp_l * imp_l) * mid_d;
    }

    // Fine woven linen canvas tooth showing subtly through thin darks & warm imprimatura!
    let wf = (1. - smoothstep(.00030, .0014, pixel)) * (1. - .88 * imp_l);
    if wf > 0. {
        let a = m * 1750. * 6.2831853;
        let cw = cos(a);
        let weave_t = .5 * (cw.x + cw.y) - .25 * cw.x * cw.y;
        col = col * (1. + .065 * weave_t * wf) + vec3f(.012, .005, .002) * max(weave_t, 0.) * wf * (1. - smoothstep(.08, .35, imp));
        slope += -.020 * sin(a) * wf;
    }

    // Organic stretcher-aligned hairline craquelure (most visible in aged light paint & grazing sheen!).
    let crack = cnv_craquelure(m, pixel, f32(subject) * 1.37);
    let lum_vis = saturate(dot(col, vec3f(.35, .52, .13)) * 2.8);
    if crack.x > 0. || dot(crack.yz, crack.yz) > 0. {
        col *= 1. - .16 * crack.x * (.25 + .75 * max(imp_l, lum_vis));
        slope += crack.yz * (.010 + .034 * imp_l);
    }

    let smoke = cnv_fbm2(q_raw * 3.2 + vec2f(f32(subject) * 1.7, 2.3));
    let vig = 1. - .34 * smoothstep(.52, 1.06, length((q_raw - .5) * 1.40));
    let soot = 1. - .15 * smoothstep(.62, 1., q_raw.y) * (.55 + .45 * smoke);
    let rab_m = min(min(m.x, dims.x - m.x), min(m.y, dims.y - m.y));
    let rab_sh = (.54 + .46 * smoothstep(0., .016, rab_m)) * (.72 + .28 * smoothstep(0., .026, dims.y - m.y));
    // Yellowed aged dammar varnish tint + darker aged corners.
    col = col * mix(vec3f(1.), vec3f(.93, .80, .56), .28 + .24 * smoke) * vig * soot * rab_sh;

    let paint_n = normalize(face_n + tang * slope.x + bitang * slope.y);
    let rough = clamp(.48 - .18 * imp_l + .05 * (smoke - .5) + .12 * crack.x, .26, .54);

    // Yellowed dammar varnish sheen catching the room & nearby wall sconces at grazing angles!
    let graze = pow5(ndv);
    let var_tint = vec3f(1., .84, .54);
    var sheen = gallery_light(reflect(-view, paint_n), .34) * var_tint * (.08 + .92 * f.weather.x)
              * (.010 + .16 * graze) * (1. - .45 * crack.x);
    if mid_d > 0. && graze > .015 {
        let r_var = clamp(.28 - .09 * imp_l + .14 * crack.x, .16, .42);
        let a2 = r_var * r_var;
        let a4 = a2 * a2;
        var sconce = vec3f(0.);
        for (var i = 0u; i < 4u; i++) {
            let lp = f.practicals[i];
            let reach = lp.center.w;
            if reach <= 0. { break; }
            let dl = lp.center.xyz - v.p;
            let d2 = dot(dl, dl);
            if d2 >= reach * reach { continue; }
            let wi = dl * inverseSqrt(max(d2, 1e-6));
            let ndl = saturate(dot(face_n, wi));
            if ndl <= 0. { continue; }
            let hv = wi + view;
            let ndh = saturate(dot(paint_n, hv * inverseSqrt(max(dot(hv, hv), 1e-6))));
            let denom = ndh * ndh * (a4 - 1.) + 1.;
            let spec_d = a4 / max(3.14159 * denom * denom, 1e-4);
            let cut = 1. - d2 / (reach * reach);
            sconce += lp.power.rgb * (cut * cut / (.12 + d2)) * min(spec_d, 14.) * ndl;
        }
        sheen += sconce * var_tint * (.22 * graze * (1. - .50 * crack.x)) * mid_d;
    }
    return CanvasFinish(col, paint_n, rough, sheen);
}
