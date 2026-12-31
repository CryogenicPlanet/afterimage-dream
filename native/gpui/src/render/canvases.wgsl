// Framed 19th-century oils, botanical copperplates, Beaux-Arts elevation and
// albumen photographs. Whole part of uv.x picks the subject; 10+ marks the
// five staff photographs. Every edge, brushstroke, crack and thread filters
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

// Analytic Gaussian bump: returns vec3f(value, d/dx, d/dy) in one pass!
fn cnv_bump(p: vec2f, c: vec2f, r: vec2f, amp: f32) -> vec3f {
    let inv = 1. / max(r, vec2f(1e-4));
    let d = (p - c) * inv;
    let g = amp * exp(-dot(d, d));
    return vec3f(g, -2. * g * d * inv);
}

// Directional hog-bristle texture & normal slope along `flow` (in metres).
fn cnv_bristle(m: vec2f, flow: vec2f, detail: f32) -> vec3f {
    let fl = length(flow);
    let dir = select(vec2f(1., 0.), flow / max(fl, 1e-5), fl > 1e-4);
    let perp = vec2f(-dir.y, dir.x);
    let u = dot(m, dir) * 24.;
    let v = dot(m, perp) * 24.;
    let s1 = fibres(vec2f(u * .75, v * 4.4));
    let s2 = fibres(vec2f(u * 1.6 + 3.7, v * 12. + 1.9));
    let tone = (s1 - .5) * .60 + (s2 - .5) * .40 * detail;
    let dv = (fibres(vec2f(u * 1.6 + 3.7, v * 12. + 2.15)) - s2) * 2.8 * detail
           + (fibres(vec2f(u * .75, v * 4.58)) - s1) * 1.8;
    let du = (fibres(vec2f(u * .90, v * 4.4)) - s1) * .9;
    let g = clamp(dir * du + perp * dv, vec2f(-1.), vec2f(1.));
    return vec3f(tone, g.x, g.y);
}

// Single-pass organic hairline Voronoi craquelure in metres: (crack, cup_x, cup_y).
fn cnv_craquelure(m: vec2f, pixel: f32) -> vec3f {
    let fade = 1. - smoothstep(.0020, .0075, pixel);
    if fade <= 0. { return vec3f(0.); }
    let sc = 23.;
    let w = vec2f(fibres(m * 9.5 + vec2f(1.3, 4.7)), fibres(m * 9.5 + vec2f(8.9, 2.1))) - .5;
    let p = m * sc + w * .72;
    let ip = floor(p); let fp = fract(p);
    var d1 = 8.; var d2 = 8.; var best = vec2f(0.);
    for (var j = -1; j <= 1; j++) {
        for (var i = -1; i <= 1; i++) {
            let g = vec2f(f32(i), f32(j));
            let cell = ip + g;
            let o = vec2f(grain(cell * 1.13 + vec2f(2.7, 5.1)), grain(cell * 1.37 + vec2f(9.2, 1.4)));
            let r = g + .18 + .64 * o - fp;
            let d = dot(r, r);
            if d < d1 { d2 = d1; d1 = d; best = r; }
            else if d < d2 { d2 = d; }
        }
    }
    let edge = sqrt(max(d2, 0.)) - sqrt(max(d1, 0.));
    let crack = (1. - smoothstep(0., max(.011, pixel * sc * 1.15), edge)) * fade;
    let cup = (best / max(length(best), 1e-4)) * (1. - smoothstep(0., .16, edge)) * fade;
    return vec3f(crack, cup.x, cup.y);
}

// ---------------------------------------------------------------------------
// 1. CHIAROSCURO PORTRAITS (subject 1 + photo 11): Single-pass analytic 3D
//    cranial relief shaded in three-quarter Rembrandt light. East walls show
//    the bearded Founder; west walls show the Chatelaine in burgundy velvet.
// ---------------------------------------------------------------------------
fn cnv_portrait(q_in: vec2f, soft: f32, lady: bool) -> OilSample {
    let p = vec2f((q_in.x - .5) * .7714, q_in.y);
    let bs = cnv_fbm(p * 11. + vec2f(2.1, 5.4));
    let fine = cnv_fbm(p * 34. + vec2f(6.7, 1.3));

    // Dark burnt-umber ground with warm atmospheric counter-change behind shadow side.
    let bg_glow = exp(-3.5 * dot(p - vec2f(.10, .63), p - vec2f(.10, .63)));
    var col = vec3f(.022, .015, .010) * (.70 + .62 * bs)
            + vec3f(.065, .038, .019) * bg_glow * (.75 + .5 * fine);
    var imp = .10 + .08 * bs;
    var flow = normalize(vec2f(.75, .66) + .3 * vec2f(bs - .5, fine - .5));

    // 1) 3/4 turned shoulders & dark coat / velvet evening bodice, lost into umber on shadow side.
    let collar_rise = select(.038, .0, lady) * exp(-cnv_sq((p.x + .005) / .115));
    let sh_y = select(.438, .412, lady) + collar_rise
             - select(.74, 1.00, lady) * cnv_sq(p.x + .018)
             - .07 * smoothstep(.04, .32, p.x)
             - .22 * smoothstep(.26, .40, abs(p.x + .015));
    let torso_m = cnv_dab(p.y - sh_y, soft + .009);
    let coat_m = torso_m * mix(.38, 1., smoothstep(.26, -.10, p.x));
    if coat_m > .001 {
        let tex = cnv_fbm(p * vec2f(17., 8.) + vec2f(3.2, 1.7));
        let sh_lit = smoothstep(.16, -.28, p.x) * smoothstep(.06, .45, p.y);
        var garment: vec3f;
        if lady {
            let fold = .65 + .35 * sin(p.x * 24. + p.y * 9. + tex * 3.);
            garment = mix(vec3f(.015, .008, .010), vec3f(.092, .024, .032), sh_lit * fold) * (.8 + .4 * tex);
        } else {
            let lap_u = p.x + .038 + .16 * (.44 - p.y);
            let lapel = smoothstep(.055, .010, abs(lap_u)) * smoothstep(.18, .44, p.y) * smoothstep(.48, .41, p.y);
            garment = mix(vec3f(.009, .008, .010), vec3f(.036, .029, .024), sh_lit * (.6 + .4 * tex))
                    + vec3f(.026, .020, .015) * lapel * sh_lit;
        }
        col = mix(col, garment, coat_m);
        imp = mix(imp, .16 + .16 * sh_lit, coat_m);
        flow = mix(flow, normalize(vec2f(-.35 * sign(p.x + .01), -.92)), coat_m);
    }

    // 2) Modelled cylindrical neck with cast jaw shadow (never a floating head!).
    let neck_x = select(-.012, -.008, lady);
    let neck_w = select(.058, .045, lady) + .028 * smoothstep(.53, .38, p.y);
    let neck_d = max(abs(p.x - neck_x) - neck_w, max(p.y - .575, select(.395, .315, lady) - p.y));
    let neck_m = cnv_dab(neck_d, soft + .005);
    if neck_m > .001 {
        let nx = clamp((p.x - neck_x) / max(neck_w, .02), -1., 1.);
        let cyl_n = normalize(vec3f(nx * .92, -.12, sqrt(max(.08, 1. - nx * nx * .94))));
        let L = normalize(vec3f(-.64, .54, .55));
        let ndl = saturate(dot(cyl_n, L));
        let jaw_sh = smoothstep(.545, .445, p.y - .08 * nx);
        let scm = exp(-cnv_sq((p.x + .026 - .09 * (.52 - p.y)) / .014)) * smoothstep(.38, .51, p.y);
        var ncol = mix(select(vec3f(.052, .022, .013), vec3f(.065, .029, .018), lady),
                       select(vec3f(.46, .27, .16), vec3f(.58, .36, .24), lady),
                       saturate(ndl * (.20 + .80 * jaw_sh) + .12 * scm * jaw_sh));
        if lady {
            let cy = .398 + 1.8 * cnv_sq(p.x - neck_x);
            let bead = length(vec2f((fract((p.x - neck_x) * 44.) - .5) / 44., p.y - cy));
            let pm = cnv_dab(bead - .0065, soft + .0012) * step(abs(p.x - neck_x), .058);
            ncol = mix(ncol, vec3f(.75, .67, .54) * (.45 + .55 * smoothstep(.05, -.05, p.x)), pm);
            imp = mix(imp, .82, pm);
        }
        col = mix(col, ncol, neck_m);
        imp = mix(imp, .28 + .22 * ndl * jaw_sh, neck_m);
        flow = mix(flow, vec2f(.15, -.98), neck_m);
    }

    // 3) Tight 1880s standing wing collar & dark silk cravat tucked inside coat lapels.
    if !lady {
        let vw = .008 + .052 * smoothstep(.27, .442, p.y);
        let vest = cnv_dab(max(abs(p.x - .002) - vw, max(p.y - .448, .27 - p.y)), soft + .003) * torso_m;
        let crav = cnv_dab(max(abs(p.x - .002) - (.024 + .016 * smoothstep(.440, .31, p.y)), max(p.y - .444, .28 - p.y)), soft + .003) * torso_m;
        let wing = cnv_dab(max(abs(p.y - .456 - .10 * abs(p.x + .004)) - .017, abs(p.x + .004) - .054), soft + .0025);
        let w_lit = .18 + .82 * smoothstep(.050, -.048, p.x);
        // Beard/chin shadow gently falls over the top of the collar!
        let chin_sh = .45 + .55 * smoothstep(.480, .442, p.y);
        col = mix(col, vec3f(.52, .44, .34) * w_lit * chin_sh, vest * .88);
        col = mix(col, vec3f(.028, .015, .018) * (.55 + .85 * w_lit) * (.7 + .3 * sin(p.x * 95. + p.y * 28.)), crav * vest);
        let pin = cnv_dab(length(p - vec2f(.002, .380)) - .0058, soft + .001);
        col = mix(col, vec3f(.76, .56, .24), pin);
        col = mix(col, vec3f(.64, .55, .43) * w_lit * chin_sh * (.9 + .2 * fine), wing);
        imp = mix(imp, .58 * w_lit, max(wing, pin));
    } else {
        let nv = .325 + 2.4 * cnv_sq(p.x + .005);
        let lace = cnv_dab(abs(p.y - nv) - .025, soft + .005) * step(abs(p.x + .005), .185) * torso_m;
        let fil = .45 + .55 * smoothstep(.38, .72, cnv_fbm(p * 95.));
        let l_lit = .18 + .82 * smoothstep(.14, -.12, p.x);
        col = mix(col, vec3f(.58, .50, .40) * l_lit, lace * fil * .78);
        imp = mix(imp, .58 * l_lit, lace * fil);
    }

    // 4) Head coordinates + back hair chignon + near ear.
    let head_c = vec2f(.002, select(.652, .655, lady));
    let head_r = select(vec2f(.118, .156), vec2f(.106, .146), lady);
    let t = (p - head_c) / head_r;

    if lady {
        let bun = cnv_dab(length((t - vec2f(-.46, .72)) / vec2f(.54, .46)) - 1., soft * 6. + .06);
        let mass = cnv_dab(length((t - vec2f(-.12, .24)) / vec2f(1.08, 1.04)) - 1., soft * 5. + .05);
        let hm = max(bun, mass);
        if hm > .001 {
            let str = cnv_fbm(cnv_rot(t, .45) * vec2f(4.5, 22.));
            let hl = smoothstep(.6, -.7, t.x) * smoothstep(-.4, .9, t.y);
            col = mix(col, mix(vec3f(.018, .011, .008), vec3f(.13, .074, .042), hl * (.55 + .65 * str)), hm);
            imp = mix(imp, .30 + .22 * hl, hm);
        }
    }
    let ear_m = cnv_dab(length((t - vec2f(-.89, -.05)) / vec2f(.12, .23)) - 1., soft * 4. + .05);
    if ear_m > .001 {
        let es = .20 + .34 * smoothstep(.1, -.2, t.x + .89);
        col = mix(col, select(vec3f(.34, .18, .11), vec3f(.44, .24, .15), lady) * es, ear_m * .85);
        if lady {
            let drop = cnv_dab(length(t - vec2f(-.89, -.32)) - .080, soft * 4. + .02);
            col = mix(col, vec3f(.76, .67, .54), drop);
            imp = mix(imp, .85, drop);
        }
    }

    // 5) Single-pass analytic 3D skull, brow ridge, eye sockets, cheekbones, nose, lips & chin!
    let jaw_w = select(.94, .85, lady) - select(.14, .21, lady) * smoothstep(-.10, -.85, t.y)
              - .08 * exp(-cnv_sq((t.y - .26) / .24))
              + .055 * exp(-cnv_sq((t.y + .06) / .26)) * step(0., t.x);
    let sx = (t.x - .04 * smoothstep(-.2, -.8, t.y)) / max(jaw_w, .45);
    let sy = t.y / 1.04;
    let r2 = sx * sx + sy * sy;
    let skull_m = 1. - smoothstep(.86, 1.02, sqrt(max(r2, 0.)));

    if skull_m > .001 {
        // Base ellipsoid normal + analytic sum of anatomical relief gradients!
        let bz = sqrt(max(.04, 1. - min(r2, .96)));
        var dz = vec2f(-sx / (bz * max(jaw_w, .45)), -sy / (bz * 1.04)) * .80;
        // Forehead & brow ridge overhang.
        dz += cnv_bump(t, vec2f(-.10, .44), vec2f(.48, .26), .12).yz;
        dz += cnv_bump(t, vec2f(-.24, .24), vec2f(.27, .075), select(.14, .09, lady)).yz;
        dz += cnv_bump(t, vec2f(.34, .23), vec2f(.22, .072), select(.14, .09, lady)).yz;
        // Deep orbital eye sockets + subtle eyeball mounds.
        dz += cnv_bump(t, vec2f(-.30, .09), vec2f(.22, .135), select(-.25, -.19, lady)).yz;
        dz += cnv_bump(t, vec2f(.34, .085), vec2f(.19, .125), select(-.25, -.19, lady)).yz;
        dz += cnv_bump(t, vec2f(-.29, .085), vec2f(.105, .058), .075).yz;
        dz += cnv_bump(t, vec2f(.34, .080), vec2f(.092, .054), .068).yz;
        // Cheekbones & cheek hollows (creates classic Rembrandt triangle on shadow cheek!).
        dz += cnv_bump(t, vec2f(-.42, -.09), vec2f(.24, .17), .14).yz;
        dz += cnv_bump(t, vec2f(.44, -.08), vec2f(.20, .15), .15).yz;
        dz += cnv_bump(t, vec2f(-.38, -.32), vec2f(.20, .17), select(-.09, -.055, lady)).yz;
        dz += cnv_bump(t, vec2f(.36, -.30), vec2f(.16, .15), select(-.08, -.048, lady)).yz;
        // Sculpted 3/4 nasal bridge, tip & alae.
        let nose_x = .08 + .055 * smoothstep(.18, -.24, t.y);
        dz += cnv_bump(t, vec2f(nose_x, -.02), vec2f(.085, .21), .26).yz;
        dz += cnv_bump(t, vec2f(.145, -.20), vec2f(.105, .082), .26).yz;
        dz += cnv_bump(t, vec2f(.03, -.22), vec2f(.065, .052), .09).yz;
        dz += cnv_bump(t, vec2f(.23, -.22), vec2f(.055, .048), .09).yz;
        // Lips & sculpted chin.
        dz += cnv_bump(t, vec2f(.10, -.40), vec2f(.21, .042), .08).yz;
        dz += cnv_bump(t, vec2f(.10, -.495), vec2f(.18, .052), .10).yz;
        dz += cnv_bump(t, vec2f(.09, -.70), vec2f(.21, .14), .14).yz;

        let N = normalize(vec3f(-dz.x * .68, -dz.y * .68, 1.));
        let L = normalize(vec3f(-.64, .54, .55));
        let ndl_raw = dot(N, L);
        let ndl = saturate(ndl_raw);
        let wrap = saturate((ndl_raw + .28) / 1.28);

        // Cast diagonal nose shadow falling across far cheek & philtrum.
        let nose_sh = smoothstep(.08, .22, t.x) * smoothstep(.52, .22, t.x)
                    * smoothstep(-.02, -.16, t.y) * smoothstep(-.38, -.22, t.y);
        let key_vis = 1. - .68 * nose_sh;

        // Socket & subnasal ambient occlusion.
        let ao = 1. - .50 * (cnv_gauss(t, vec2f(-.30, .10), vec2f(.21, .12))
                           + 1.12 * cnv_gauss(t, vec2f(.34, .095), vec2f(.18, .11)))
                    - .46 * cnv_gauss(t, vec2f(.12, -.275), vec2f(.13, .048));

        let flesh_hi = select(vec3f(.74, .48, .32), vec3f(.82, .58, .42), lady);
        let flesh_mid = select(vec3f(.43, .22, .13), vec3f(.52, .29, .18), lady);
        let flesh_sh = select(vec3f(.058, .025, .015), vec3f(.072, .033, .021), lady);
        var skin = mix(flesh_sh, flesh_mid, smoothstep(.02, .48, wrap * ao));
        skin = mix(skin, flesh_hi, smoothstep(.34, .90, ndl * key_vis * ao));
        // Warm subsurface red glow at shadow terminator + cool studio fill on shadow temple.
        skin += vec3f(.24, .055, .025) * exp(-cnv_sq((ndl_raw - .06) / .24)) * key_vis;
        skin += vec3f(.022, .026, .030) * saturate(N.x) * (1. - ndl);
        // Rosy cheeks & nose tip + painterly oil scumble + subtle brow/nose highlight.
        let blush = cnv_gauss(t, vec2f(-.36, -.12), vec2f(.24, .16))
                  + .75 * cnv_gauss(t, vec2f(.40, -.11), vec2f(.19, .14))
                  + .45 * cnv_gauss(t, vec2f(.14, -.20), vec2f(.10, .07));
        skin += vec3f(.11, .018, .012) * blush * (.35 + .65 * ndl) * select(.85, 1.15, lady);
        skin *= .90 + .20 * fine;
        let spec = cnv_pow(saturate(dot(N, normalize(L + vec3f(0., 0., 1.)))), 18.) * key_vis * ao;
        skin += vec3f(.28, .21, .14) * spec;

        // Deeply set eyes (shadowed sclera, warm dark iris, pinpoint catchlight, upper-lid crease, brows).
        for (var e = 0; e < 2; e++) {
            let re = e == 1;
            let ec = select(vec2f(-.30, .085), vec2f(.34, .080), re);
            let er = select(vec2f(.132, .040), vec2f(.114, .038), re);
            let ep = (t - ec) / er;
            let arch = sqrt(max(1. - ep.x * ep.x, 0.));
            let eye_open = smoothstep(-.04, .16, 1. - ep.x * ep.x) * smoothstep(1.05, .62, abs(ep.y) / max(arch, .08));
            let crease = exp(-cnv_sq((ep.y - .85 * arch - .25) / .28)) * smoothstep(1.25, .4, abs(ep.x));
            let lash = exp(-cnv_sq((ep.y - .72 * arch) / .22)) * smoothstep(1.15, .3, abs(ep.x));
            skin *= 1. - .45 * crease - .58 * lash;
            if eye_open > .01 {
                let esh = select(.76, .44, re) * smoothstep(.85, -.35, ep.y);
                var eye_c = vec3f(.28, .24, .20) * (.26 + .74 * esh);
                let ir = length((t - (ec + vec2f(.012, -.004))) / vec2f(.050, .046));
                eye_c = mix(eye_c, mix(vec3f(.050, .032, .020), vec3f(.15, .095, .055), smoothstep(.45, .90, ir)), 1. - smoothstep(.82, 1.04, ir));
                eye_c = mix(eye_c, vec3f(.010, .007, .006), 1. - smoothstep(.38, .56, ir));
                let gl = length((t - (ec + vec2f(-.010, .014))) / vec2f(.020, .018));
                eye_c += vec3f(.72, .64, .52) * exp(-gl * gl * 2.4) * select(1., .68, re);
                skin = mix(skin, eye_c, eye_open * .90);
            }
            let bc = select(vec2f(-.30, .225), vec2f(.33, .215), re);
            let bp = cnv_rot(t - bc, select(.10, -.14, re));
            let bw = select(.21, .17, re);
            let bm = exp(-cnv_sq(bp.x / bw) - cnv_sq((bp.y + .02 * cnv_sq(bp.x / bw)) / .038));
            skin = mix(skin, select(vec3f(.055, .040, .030), vec3f(.040, .022, .016), lady),
                       saturate(bm * (.65 + .45 * fibres(t * vec2f(32., 14.))) * select(.80, .66, lady)));
        }

        // Nostrils & muted rose-umber lips.
        skin *= 1. - .68 * (cnv_gauss(t, vec2f(.055, -.252), vec2f(.038, .022))
                          + cnv_gauss(t, vec2f(.205, -.252), vec2f(.034, .020)));
        let lx = (t.x - .10) / select(.23, .20, lady);
        let bow = .018 * (1. - 2. * lx * lx);
        let up_l = exp(-lx * lx - cnv_sq((t.y + .395 - bow) / .034));
        let lo_l = exp(-cnv_sq(lx * 1.12) - cnv_sq((t.y + .470) / .042));
        let pline = exp(-cnv_sq(lx * .95) - cnv_sq((t.y + .430) / .013));
        let lip_c = select(vec3f(.28, .10, .075), vec3f(.40, .12, .098), lady);
        skin = mix(skin, lip_c * (.35 + .45 * wrap), up_l * .68);
        skin = mix(skin, lip_c * (.55 + .85 * ndl * key_vis), lo_l * .78);
        skin *= 1. - .65 * pline;

        // Hair masses, swept crown, and Founder's sculpted silver-streaked beard & moustache.
        let sf = cnv_fbm(vec2f(t.x * 11. + .35 * t.y, t.y * 5.2));
        let sfin = fibres(vec2f(t.x * 26., t.y * 10.));
        if !lady {
            let cy = -.33 + .28 * cnv_sq(t.x - .08) + .05 * (sf - .5);
            let beard = smoothstep(cy + .12, cy - .14, t.y);
            let burns = max(smoothstep(-.54, -.76, t.x) * smoothstep(.42, .12, t.y),
                            smoothstep(.58, .74, t.x) * smoothstep(.32, .06, t.y)) * smoothstep(-.75, -.25, t.y);
            let stache = saturate(1.15 * (cnv_gauss(cnv_rot(t - vec2f(-.02, -.355), .24), vec2f(0.), vec2f(.18, .062))
                                        + cnv_gauss(cnv_rot(t - vec2f(.22, -.360), -.26), vec2f(0.), vec2f(.15, .058))));
            let b_mask = saturate(max(max(beard, burns), stache) - lo_l * .62 * (1. - stache));
            let b_lit = .14 + .86 * saturate(ndl * .9 + .15) * key_vis;
            let silver = mix(vec3f(.048, .038, .030), vec3f(.24, .20, .165),
                             smoothstep(.32, .84, sf + .22 * sfin + .22 * smoothstep(0., -.6, t.x)));
            skin = mix(skin, silver * b_lit, b_mask * .92);
            let hl = .65 + .22 * t.x * t.x - .10 * t.x - .06 * exp(-cnv_sq((t.x + .42) / .24)) + .06 * (sf - .5);
            let crown_m = smoothstep(hl - .12, hl + .12, t.y);
            let clit = .12 + .84 * smoothstep(.65, -.55, t.x) * smoothstep(.2, .95, t.y);
            let crown_c = mix(vec3f(.030, .022, .017), vec3f(.18, .145, .118), .45 * sf + .35 * sfin + .28 * smoothstep(-.2, -.75, t.x));
            skin = mix(skin, crown_c * clit, crown_m * .95);
        } else {
            let hl = min(.60 + .48 * cnv_sq(t.x + .05) + .10 * t.x, .58 + .54 * cnv_sq(t.x - .08) - .09 * t.x) + .05 * (sf - .5);
            let hm = saturate(max(smoothstep(hl - .08, hl + .09, t.y),
                                  (smoothstep(-.62, -.85, t.x) + smoothstep(.68, .86, t.x)) * smoothstep(-.18, .28, t.y) * .85));
            let hlit = .15 + .85 * smoothstep(.55, -.65, t.x) * smoothstep(0., .95, t.y);
            let sheen_b = exp(-cnv_sq((t.y - .72 + .18 * t.x) / .14)) * smoothstep(.35, -.45, t.x);
            let hc = mix(vec3f(.022, .013, .009), vec3f(.15, .080, .044), .45 * sf + .35 * sfin + .55 * sheen_b);
            skin = mix(skin, hc * hlit, hm * .96);
        }

        col = mix(col, skin, skull_m * mix(.84, 1., smoothstep(.95, -.20, t.x)));
        imp = mix(imp, .28 + .56 * saturate(ndl * key_vis * ao) + .24 * spec, skull_m);
        // Smooth form-following facial brushwork (horizontal brow arc -> diagonal cheek/jaw).
        let face_flow = normalize(mix(vec2f(-.35, -.94), vec2f(.92, -.25 * t.x), smoothstep(-.15, .45, t.y)));
        flow = mix(flow, face_flow, skull_m);
    }

    // Soft hair volume extending cleanly over crown & temples (lost into umber on shadow side).
    let top_m = cnv_dab(length((t - vec2f(-.04, .46)) / vec2f(1.12, .80)) - 1., soft * 6. + .10)
              * smoothstep(.38, .66, t.y) * (1. - skull_m * .92);
    if top_m > .001 {
        let top_c = select(vec3f(.075, .060, .048), vec3f(.058, .032, .020), lady)
                  * (.12 + .72 * smoothstep(.55, -.65, t.x)) * (.75 + .5 * fine);
        col = mix(col, top_c, top_m * mix(.55, 1., smoothstep(.85, -.25, t.x)));
        imp = mix(imp, .20, top_m);
    }
    return OilSample(col, saturate(imp), flow);
}

// ---------------------------------------------------------------------------
// 2. ALPINE TARN AT DUSK (subject 0 + photo 10): 4-plane aerial perspective,
//    alpenglow glacier massif, misty foothills, broken lake reflections,
//    layered foreground spruces with sky gaps, moored skiff. Single sky pass!
// ---------------------------------------------------------------------------
fn cnv_lake(q: vec2f, soft: f32) -> OilSample {
    let p = vec2f(q.x * 1.50, q.y);
    let shore = .365;
    let in_water = p.y < shore;

    // Single unified coordinate for sky/peaks (reflected & rippled if in_water).
    let depth = max(shore - p.y, .003);
    let z_w = .08 / (depth + .04);
    let rip1 = cnv_fbm(vec2f(p.x * 7. + z_w * .8, z_w * 4.2)) - .5;
    let rip2 = fibres(vec2f(p.x * 28., z_w * 11.5)) - .5;
    let disp = vec2f(rip1 * .045 + rip2 * .014, rip1 * .022 + rip2 * .010) * smoothstep(0., .09, depth);
    let sp = select(p, vec2f(p.x + disp.x, clamp(2. * shore - p.y + disp.y, shore + .005, .98)), in_water);
    let sf = soft * select(1., 2.2, in_water);

    let sun_pos = vec2f(.48, .54);
    let sun_glow = exp(-2.4 * dot((sp - sun_pos) * vec2f(.85, 1.25), (sp - sun_pos) * vec2f(.85, 1.25)));
    var col = mix(vec3f(.86, .56, .28), vec3f(.13, .21, .34), smoothstep(.32, .96, sp.y + .08 * (sp.x - .5)));
    col = mix(col, vec3f(.56, .34, .30), .42 * exp(-cnv_sq((sp.y - .58) / .18))) + vec3f(.42, .25, .10) * sun_glow;

    // Sunlit evening clouds.
    let cw = cnv_fbm(vec2f(sp.x * 2.4 + sp.y * 1.1, sp.y * 6.8 + .4 * sin(sp.x * 2.1)));
    let cw_hi = cnv_fbm(vec2f(sp.x * 2.4 + sp.y * 1.1 - .14, sp.y * 6.8 - .22));
    let cl_m = smoothstep(.46, .74, cw) * smoothstep(.34, .54, sp.y);
    let cl_l = saturate(.35 + 1.4 * (cw - cw_hi) + .65 * sun_glow);
    col = mix(col, mix(vec3f(.17, .20, .28), vec3f(.92, .68, .42), cl_l), cl_m * .78);
    var imp = .18 + .42 * cl_m * cl_l + .25 * sun_glow;
    var flow = normalize(vec2f(.96, .18 * (cw - .5)));

    // Plane 1: Far snow-clad alpine massif with warm rosy alpenglow & blue shadow faces.
    let ridge = .61 + .24 * exp(-5.2 * cnv_sq(sp.x - .94)) + .15 * exp(-8.5 * cnv_sq(sp.x - .62))
              + .13 * exp(-7.0 * cnv_sq(sp.x - 1.24)) + .08 * (cnv_fbm(vec2f(sp.x * 3.8, 1.7)) - .5)
              + .026 * (fibres(vec2f(sp.x * 18., 3.1)) - .5);
    let m1 = cnv_dab(sp.y - ridge, sf * 1.1);
    if m1 > .001 {
        let slope = -.48 * 5.2 * (sp.x - .94) * exp(-5.2 * cnv_sq(sp.x - .94))
                  - .30 * 8.5 * (sp.x - .62) * exp(-8.5 * cnv_sq(sp.x - .62))
                  - .26 * 7.0 * (sp.x - 1.24) * exp(-7.0 * cnv_sq(sp.x - 1.24));
        let facet = cnv_fbm(vec2f(sp.x * 10. + sp.y * 13., sp.y * 9. - sp.x * 6.));
        let sunlit = smoothstep(-.55, .55, slope + 1.1 * (facet - .48));
        let snow = smoothstep(.42, .68, facet + 2.1 * (sp.y - .60) + .25 * sunlit);
        var pk = mix(mix(vec3f(.12, .15, .24), vec3f(.38, .28, .24), sunlit),
                     mix(vec3f(.28, .35, .49), vec3f(.95, .74, .54), sunlit), snow);
        let mist = smoothstep(.66, .38, sp.y);
        pk = mix(pk, mix(vec3f(.32, .38, .48), vec3f(.68, .52, .38), sun_glow), mist * .68);
        col = mix(col, pk, m1);
        imp = mix(imp, .28 + .58 * snow * sunlit * (1. - mist), m1);
        flow = mix(flow, normalize(vec2f(select(.7, -.7, slope < 0.), -.65)), m1);
    }

    // Plane 2: Mid-ground forested alpine spur + shore mist.
    let spur = .44 + .13 * exp(-4. * cnv_sq(sp.x - .22)) + .11 * exp(-3.5 * cnv_sq(sp.x - 1.32))
             + .055 * (cnv_fbm(vec2f(sp.x * 3.1 + 4.2, 6.1)) - .5) + .018 * (fibres(vec2f(sp.x * 24., 8.4)) - .5);
    let m2 = cnv_dab(sp.y - spur, sf * 1.2);
    if m2 > .001 {
        let can = cnv_fbm(vec2f(sp.x * 16., sp.y * 24.));
        var sc = mix(vec3f(.045, .072, .085), vec3f(.13, .16, .12), can * (.5 + .7 * smoothstep(.9, .3, sp.x)));
        sc = mix(sc, vec3f(.36, .38, .40) + vec3f(.20, .12, .05) * sun_glow, smoothstep(.46, .34, sp.y) * .45);
        col = mix(col, sc, m2);
        imp = mix(imp, .24 + .18 * can, m2);
    }

    // Plane 3: Near headland on the right.
    let head_y = .365 + .075 * smoothstep(.85, 1.48, sp.x) + .022 * (cnv_fbm(vec2f(sp.x * 9., 2.)) - .5);
    let m3 = cnv_dab(sp.y - head_y, sf * 1.2) * smoothstep(.78, .92, sp.x);
    col = mix(col, mix(vec3f(.028, .042, .034), vec3f(.095, .082, .052), cnv_fbm(sp * 24.)), m3);

    // Apply alpine water tint, Fresnel & golden dusk shimmer when below shoreline!
    if in_water {
        let fres = mix(.72, .38, smoothstep(0., .32, depth));
        col = mix(vec3f(.022, .042, .052), col * vec3f(.78, .82, .85), fres);
        let glint = smoothstep(.56, .80, fibres(vec2f(p.x * 18. + rip1 * 6., z_w * 16.)))
                  * exp(-cnv_sq((p.x - .48) / (.22 + .45 * depth)));
        col += vec3f(.72, .50, .25) * glint * (.35 + .65 * smoothstep(.32, .02, depth));
        imp = .22 + .52 * glint;
        flow = vec2f(.99, .05 * rip1);
    }

    // Plane 4: Foreground gnarled alpine spruces (layered boughs with visible sky gaps!).
    for (var i = 0; i < 4; i++) {
        let tx = array<f32, 4>(.13, .25, 1.38, 1.27)[i];
        let tall = array<f32, 4>(.88, .68, .74, .52)[i];
        let by = array<f32, 4>(.10, .14, .18, .22)[i];
        if p.y > by && p.y < tall + .03 {
            let hu = (p.y - by) / max(tall - by, .1);
            let dx = p.x - (tx + array<f32, 4>(.022, -.018, -.025, .012)[i] * sin(hu * 3.1));
            let trunk_m = cnv_dab(abs(dx) - (.011 - .008 * hu), soft * 1.1);
            let tf = hu * array<f32, 4>(11., 9., 10., 8.)[i];
            let ty = fract(tf + abs(dx) * 1.65);
            let reach = (1. - hu * .86) * array<f32, 4>(.145, .105, .125, .090)[i]
                      * (.55 + .55 * smoothstep(0., .75, fract(tf)))
                      * (.70 + .60 * fibres(vec2f(p.x * 16. + f32(i) * 5., floor(tf) * 2.3)));
            let ng = cnv_fbm(vec2f(p.x * 36. + f32(i) * 3.1, p.y * 52.));
            let fol_m = cnv_dab(abs(dx) - reach * smoothstep(.05, .55, ty) * (.62 + .58 * ng), soft + .004) * step(.16, hu);
            let tm = max(trunk_m, fol_m);
            if tm > .001 {
                let sky_s = smoothstep(-.06, .08, select(dx, -dx, i >= 2));
                let bc = mix(vec3f(.016, .026, .018), vec3f(.078, .084, .042), saturate(.35 * ng + .55 * sky_s * smoothstep(.2, .8, ty)));
                col = mix(col, mix(bc, vec3f(.045, .028, .018) * (.55 + .6 * sky_s), trunk_m * (1. - fol_m * .6)), tm);
                imp = mix(imp, .42 + .25 * ng, tm);
                flow = mix(flow, normalize(vec2f(sign(dx + .001) * .75, -.55)), tm);
            }
        }
    }

    // Foreground rocky mossy shore bank & weathered wooden skiff.
    let bank_y = .155 - .075 * smoothstep(0., 1., p.x) + .045 * smoothstep(1.05, 1.50, p.x) + .032 * (cnv_fbm(vec2f(p.x * 4.5, 3.2)) - .5);
    let bank_m = cnv_dab(p.y - bank_y, soft + .004);
    if bank_m > .001 {
        let soil = cnv_fbm(p * vec2f(18., 30.));
        let rock = smoothstep(.56, .74, cnv_fbm(p * vec2f(14., 22.) + vec2f(4.1, 1.7)));
        let bl = smoothstep(0., .14, p.y) * smoothstep(0., .6, p.x);
        var bc = mix(vec3f(.028, .024, .015), vec3f(.11, .085, .042), soil * (.4 + .7 * bl));
        bc = mix(bc, vec3f(.16, .14, .11) * (.5 + .7 * bl), rock * .72);
        col = mix(col, bc, bank_m);
        imp = mix(imp, .48 + .25 * rock, bank_m);
        flow = mix(flow, vec2f(.92, -.32), bank_m);
    }
    let bx = p.x - .86; let by = p.y - .205;
    let sheer = .012 * bx * bx / .008;
    let hull_m = cnv_dab(max(abs(bx) - .095 + .42 * max(.012 - by, 0.), max(by - .015 - sheer, -by - .022)), soft * 1.1);
    col = mix(col, mix(vec3f(.042, .024, .016), vec3f(.24, .16, .09), smoothstep(.004, .018, by - sheer) * smoothstep(.09, -.08, bx)), hull_m);
    return OilSample(col, saturate(imp), flow);
}

// ---------------------------------------------------------------------------
// 3. CLIPPER IN A DUSK SWELL (subject 5): Turner / Aivazovsky marine oil.
//    Storm cloud break, slanting light shafts, misty headland, translucent
//    backlit jade swells, wind-torn foam, three-masted heeled full-rigged ship.
// ---------------------------------------------------------------------------
fn cnv_clipper(q: vec2f, soft: f32) -> OilSample {
    let p = vec2f(q.x * 1.52, q.y);
    let horizon = .375;
    let sun = vec2f(.44, .63);
    let ds = p - sun;
    let glow = exp(-2.8 * dot(ds * vec2f(.9, 1.1), ds * vec2f(.9, 1.1)));
    let cf = cnv_fbm(vec2f(p.x * 2.1 + p.y * 1.4, p.y * 3.8 - p.x * .6));
    let cu = cnv_fbm(vec2f(p.x * 2.1 + p.y * 1.4 - .16, p.y * 3.8 - p.x * .6 - .18));
    let shafts = (.5 + .5 * sin(atan2(ds.y, ds.x) * 11. + 1.2)) * smoothstep(-.1, -.75, ds.y) * exp(-1.6 * abs(ds.x + ds.y * .45));

    var col = mix(vec3f(.042, .062, .088), vec3f(.24, .27, .30), smoothstep(.30, .74, cf));
    let rim_lit = saturate((cf - cu) * 2.2 + .55) * glow;
    col = mix(col, vec3f(.76, .58, .36), saturate(.58 * glow * (.4 + .8 * cf) + .45 * rim_lit));
    col += vec3f(.92, .68, .35) * cnv_pow(glow, 2.2) * .55 + vec3f(.32, .25, .16) * shafts * .35;
    col = mix(col, vec3f(.36, .35, .33) + vec3f(.26, .18, .09) * glow, exp(-cnv_sq((p.y - horizon) / .085)) * .55);
    var imp = .18 + .52 * rim_lit + .35 * glow * glow;
    var flow = normalize(vec2f(.82, .52 - .3 * cf));

    // Distant coastal headland fading into sea spray mist.
    let cape_y = horizon + .042 * exp(-12. * cnv_sq(p.x - .18)) + .014 * (cnv_fbm(vec2f(p.x * 11., 2.)) - .5);
    col = mix(col, vec3f(.15, .18, .22), cnv_dab(p.y - cape_y, soft * 2. + .004) * step(horizon - .01, p.y) * smoothstep(.50, .28, p.x) * .42);

    // Three-masted heeled full-rigged barque.
    let sp = cnv_rot(p - vec2f(.92, .365), -.115);
    let rig = min(min(cnv_sd_seg(sp, vec2f(-.20, .34), vec2f(-.38, .07)), cnv_sd_seg(sp, vec2f(-.02, .44), vec2f(-.20, .24))),
                  min(cnv_sd_seg(sp, vec2f(.15, .36), vec2f(-.02, .24)), cnv_sd_seg(sp, vec2f(.15, .36), vec2f(.26, .04))));
    col = mix(col, vec3f(.045, .040, .036), cnv_dab(rig - .0016, soft * 1.1) * .68);

    // Headsails (jibs).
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
                imp = mix(imp, .58 * (1. - st), jm);
            }
        }
    }

    // Three raked masts & billowing 3D-shaded square sails.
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
                    col = mix(col, mix(vec3f(.17, .17, .19), vec3f(.88, .74, .52), lit) * (.90 + .20 * cnv_fbm(sp * 38.)), sm);
                    imp = mix(imp, .42 + .46 * lit, sm);
                    flow = mix(flow, normalize(vec2f(-.35, .93)), sm);
                }
            }
        }
    }

    // Timber hull, bowsprit, ochre gunport stripe & warm stern lantern.
    col = mix(col, vec3f(.032, .022, .015), cnv_dab(cnv_sd_seg(sp, vec2f(-.25, .025), vec2f(-.42, .085)) - .0035, soft));
    let sheer = .028 + .16 * sp.x * sp.x + .018 * smoothstep(.14, .28, sp.x);
    let hm = cnv_dab(max(abs(sp.x) - (.265 + .32 * sp.y), max(sp.y - sheer, -sp.y - .072)), soft * 1.1);
    if hm > .001 {
        let hlit = smoothstep(.18, -.26, sp.x);
        var hc = mix(vec3f(.016, .014, .015), vec3f(.075, .052, .034), hlit * smoothstep(-.05, .03, sp.y));
        let stripe = cnv_dab(abs(sp.y - (.004 + .12 * sp.x * sp.x)) - .007, soft) * step(abs(sp.x), .23);
        hc = mix(hc, vec3f(.44, .32, .16) * (.45 + .55 * hlit) * (.4 + .6 * step(.38, fract(sp.x * 26.))), stripe);
        col = mix(col, hc, hm);
        imp = mix(imp, .35, hm);
    }
    let lant = exp(-dot((sp - vec2f(.225, .026)) * 55., (sp - vec2f(.225, .026)) * 55.));
    col += vec3f(.95, .62, .20) * lant;
    imp = max(imp, .85 * lant);

    // 6 perspective-foreshortened ocean swells with backlit translucent jade crests & foam lace!
    for (var i = 0; i < 6; i++) {
        let k = f32(i) / 5.;
        let yb = mix(horizon - .005, .065, cnv_pow(k, 1.35));
        let amp = mix(.008, .042, k);
        let freq = mix(15., 4.8, k);
        let ph = f32(i) * 2.37;
        let wn = cnv_fbm(vec2f(p.x * mix(10., 3.2, k) + f32(i) * 1.7, f32(i) * 4.3)) - .5;
        let ang = p.x * freq + ph + wn * 2.2;
        let crest = yb + amp * (sin(ang) + .28 * cos(2. * ang) + .65 * wn);
        let wm = cnv_dab(p.y - crest, soft * 1.15);
        if wm > .001 {
            let depth = saturate((crest - p.y) / max(.045 + .095 * k, .02));
            let sw = cos(ang);
            let sun_b = exp(-cnv_sq((p.x - .48) / (.36 + .25 * k)));
            let trans = smoothstep(.42, .02, depth) * (.35 + .65 * sun_b) * (.55 + .45 * smoothstep(-.4, .6, sw));
            let lace = cnv_fbm(vec2f(p.x * mix(28., 14., k) + depth * 4., p.y * mix(65., 34., k)));
            var sea = mix(vec3f(.036, .085, .092), vec3f(.014, .030, .044), smoothstep(.18, .85, depth));
            sea = mix(sea, vec3f(.12, .26, .21), trans * .78);
            let sref = smoothstep(.1, .85, -sw) * (.25 + .75 * sun_b) * (.6 + .6 * lace);
            sea += vec3f(.46, .34, .20) * sref * smoothstep(.85, .10, depth) * (.45 + .55 * (1. - k));
            let foam = saturate(smoothstep(.22, 0., depth - .06 * (lace - .3)) * smoothstep(.28, .68, lace + .25 * sw)
                              + smoothstep(.62, .84, lace) * smoothstep(.65, .05, depth) * .45);
            let fc = mix(vec3f(.34, .38, .40), vec3f(.82, .72, .56), .35 + .65 * sun_b);
            sea = mix(sea, fc, foam * .84);
            if i == 1 || i == 2 {
                let bow = exp(-dot((p - vec2f(.66, .325)) * vec2f(14., 22.), (p - vec2f(.66, .325)) * vec2f(14., 22.)));
                sea = mix(sea, fc * 1.05, saturate(bow * (.55 + .7 * lace)));
            }
            col = mix(col, sea, wm);
            imp = mix(imp, .26 + .58 * foam + .22 * sref, wm);
            flow = mix(flow, normalize(vec2f(.92, sw * .38)), wm);
        }
    }
    return OilSample(col, saturate(imp), flow);
}

// ---------------------------------------------------------------------------
// 4. CHIAROSCURO STILL LIFE (subject 7, "larder"): Chardin / Kalf mood.
//    Draped damask cloth over oak ledge, tarnished brass goblet, cut-crystal
//    claret decanter, russet pear, velvety peach, lemon, dusty-bloom grapes.
// ---------------------------------------------------------------------------
fn cnv_larder(q: vec2f, soft: f32) -> OilSample {
    let p = vec2f(q.x * .839, q.y);
    let L = normalize(vec3f(-.62, .58, .53));
    let H = normalize(L + vec3f(0., 0., 1.));
    let bg_n = cnv_fbm(p * 7.5 + vec2f(1.4, 3.8));
    var col = vec3f(.018, .013, .009) * (.70 + .60 * bg_n)
            + vec3f(.058, .036, .019) * exp(-2.6 * dot(p - vec2f(.22, .68), p - vec2f(.22, .68)));
    var imp = .10 + .08 * bg_n;
    var flow = normalize(vec2f(.72, .68));

    // Table ledge, cascading damask linen cloth & grounded cast shadows.
    let table_m = cnv_dab(p.y - (.345 + .008 * sin(p.x * 5.2)), soft + .003);
    if table_m > .001 {
        let on_c = cnv_dab(p.x - (.66 + .045 * sin(p.y * 14. + .5) + .08 * smoothstep(.34, 0., p.y)), soft + .005);
        var tbl = mix(vec3f(.062, .038, .022), vec3f(.024, .015, .010), smoothstep(.275, .255, p.y))
                * (.75 + .5 * cnv_fbm(vec2f(p.x * 14., p.y * 42.)));
        let fp = p.x * 19. + p.y * select(4.5, 11., p.y > .26) + 1.8 * cnv_fbm(p * 7.);
        let cn = normalize(vec3f(-cos(fp) * .42, select(-.35, .75, p.y > .26), .65));
        let cndl = saturate(dot(cn, L));
        let cfall = smoothstep(.72, .08, p.x) * (.55 + .45 * smoothstep(.02, .33, p.y));
        var linen = mix(vec3f(.085, .068, .050), vec3f(.62, .53, .40), saturate(cndl * (.42 + .68 * cfall) + .12 * (.5 + .35 * sin(fp))));
        linen = mix(linen, linen * vec3f(.72, .38, .32), exp(-cnv_sq((p.y - .13 - .015 * sin(p.x * 14.)) / .012)) * .45);
        tbl = mix(tbl, linen, on_c);
        let csh = max(max(cnv_gauss(p, vec2f(.62, .31), vec2f(.11, .026)), cnv_gauss(p, vec2f(.45, .30), vec2f(.10, .028))),
                      max(cnv_gauss(p, vec2f(.29, .285), vec2f(.085, .024)),
                          max(cnv_gauss(p, vec2f(.19, .255), vec2f(.085, .022)), cnv_gauss(p, vec2f(.47, .235), vec2f(.11, .035)))));
        col = mix(col, tbl * (1. - .78 * saturate(csh)), table_m);
        imp = mix(imp, .22 + .32 * on_c * cndl, table_m);
        flow = mix(flow, normalize(vec2f(.32, -.94)), table_m);
    }

    // Tarnished brass goblet.
    let g = p - vec2f(.27, .33);
    if g.y > 0. && g.y < .25 && abs(g.x) < .09 {
        let gw = select(.044 * smoothstep(.045, 0., g.y) + .009, .012 + .046 * cnv_pow(saturate((g.y - .11) / .135), .55), g.y > .11);
        let gm = cnv_dab(abs(g.x) - gw, soft);
        if gm > .001 {
            let gx = clamp(g.x / max(gw, .005), -1., 1.);
            let gn = normalize(vec3f(gx, .15, sqrt(max(.04, 1. - gx * gx))));
            let gs = cnv_pow(saturate(dot(gn, H)), 28.);
            col = mix(col, mix(vec3f(.045, .028, .012), vec3f(.46, .31, .12), saturate(dot(gn, L))) + vec3f(.85, .70, .42) * gs, gm);
            imp = mix(imp, .45 + .45 * gs, gm);
        }
    }

    // Cut-crystal claret decanter with glowing ruby caustic & window highlights.
    let dc = p - vec2f(.59, .32);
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
            var gc = mix(mix(col * .85, vec3f(.14, .13, .11), .28 + .45 * ef), vec3f(.055, .007, .009) + vec3f(.36, .035, .022) * caust, in_w * .92);
            gc += vec3f(.30, .06, .04) * exp(-cnv_sq((dc.y - .175) / .005)) * smoothstep(.98, .2, abs(dx));
            let spec = exp(-cnv_sq((dx + .52) / .14)) * smoothstep(.04, .21, dc.y) * smoothstep(.24, .14, dc.y)
                     + .75 * exp(-cnv_sq((dx + .45) / .18)) * smoothstep(.25, .36, dc.y)
                     + .90 * exp(-cnv_sq((dx + .38) / .24)) * smoothstep(.37, .43, dc.y);
            gc += vec3f(.86, .78, .66) * spec + vec3f(.24, .21, .17) * ef * smoothstep(.2, -.8, dx);
            col = mix(col, gc, dm);
            imp = mix(imp, .28 + .65 * spec, dm);
        }
    }

    // Velvety crimson peach.
    let fd = (p - vec2f(.40, .385)) / vec2f(.074, .072);
    let dimp = .12 * exp(-cnv_sq((fd.x - .05) / .35)) * step(0., fd.y);
    let fr2 = dot(fd, fd) + dimp * smoothstep(.4, 1., fd.y);
    let fm = 1. - smoothstep(.92, 1.04, sqrt(max(fr2, 0.)));
    if fm > .001 {
        let fn_v = normalize(vec3f(fd.x, fd.y + .18 * dimp, sqrt(max(.01, 1. - min(fr2, .99)))));
        let ndl = saturate(dot(fn_v, L));
        let blush = smoothstep(-.4, .65, -fd.x * .6 + fd.y * .5 + .35 * (cnv_fbm(p * 32.) - .5));
        let fs = cnv_pow(saturate(dot(fn_v, H)), 22.);
        col = mix(col, mix(vec3f(.52, .30, .065), vec3f(.48, .068, .032), blush) * (.10 + .92 * ndl)
                     + vec3f(.16, .11, .06) * smoothstep(0., -.8, fn_v.y) + vec3f(.62, .52, .40) * fs, fm);
        imp = mix(imp, .40 + .45 * fs + .2 * ndl, fm);
    }

    // Leaning Bosc russet pear + woody stem.
    let pp = cnv_rot(p - vec2f(.265, .365), .24);
    let py = pp.y / .115;
    let pw = (.066 * sqrt(max(0., 1. - cnv_sq(clamp((py + .22) / .65, -1., 1.))))
            + .036 * exp(-cnv_sq((py - .42) / .38))) * smoothstep(.92, .72, py);
    let pm = cnv_dab(abs(pp.x) - pw, soft * 1.1) * step(-.82, py) * step(py, .90);
    if pm > .001 {
        let px = clamp(pp.x / max(pw, .005), -1., 1.);
        let pn = normalize(vec3f(px * .9, py * .45, sqrt(max(.05, 1. - px * px * .82))));
        let ndl = saturate(dot(pn, L));
        let rus = mix(vec3f(.38, .26, .065), vec3f(.26, .14, .042), smoothstep(.42, .76, cnv_fbm(p * 44.)));
        let pb = mix(rus, vec3f(.48, .24, .065), smoothstep(.1, .75, -px + .2 * py) * .55);
        let ps = cnv_pow(saturate(dot(pn, H)), 16.);
        col = mix(col, pb * (.12 + .92 * ndl) + vec3f(.14, .11, .06) * smoothstep(0., -.7, py) + vec3f(.52, .44, .30) * ps, pm);
        imp = mix(imp, .44 + .38 * ps, pm);
    }
    col = mix(col, vec3f(.055, .034, .018), cnv_dab(cnv_sd_seg(pp, vec2f(0., .096), vec2f(-.016, .135)) - .0038, soft));

    // Luminous cadmium-gold lemon focal accent.
    let lp = cnv_rot(p - vec2f(.185, .285), -.18);
    let lx = lp.x / .072;
    let ly = lp.y * (1. + .22 * cnv_pow(abs(lx), 2.5)) / .050;
    let lr2 = lx * lx + ly * ly;
    let lm = 1. - smoothstep(.90, 1.04, sqrt(max(lr2, 0.)));
    if lm > .001 {
        let pr = fibres(p * 135.) - .5;
        let ln = normalize(vec3f(lx, ly, sqrt(max(.01, 1. - min(lr2, .99)))) + vec3f(pr, -pr, 0.) * .08);
        let ls = cnv_pow(saturate(dot(ln, H)), 26.);
        col = mix(col, mix(vec3f(.16, .10, .015), vec3f(.78, .58, .085), saturate(dot(ln, L)))
                     + vec3f(.20, .15, .04) * smoothstep(0., -.8, ly) + vec3f(.86, .78, .54) * ls, lm);
        imp = mix(imp, .62 + .35 * ls, lm);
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
            imp = mix(imp, .35 + .55 * gs, gm);
        }
    }
    return OilSample(col, saturate(imp), flow);
}

// ---------------------------------------------------------------------------
// 5. RAG PAPER, FOXING, RECESSED MAT & CALLIGRAPHIC CAPTION (for prints/photos)
// ---------------------------------------------------------------------------
fn cnv_rag_paper(q: vec2f, m: vec2f, seed: f32, pixel: f32) -> vec3f {
    let cloud = cnv_fbm(q * 4.5 + vec2f(seed * 3.1, seed * 1.7));
    let close = 1. - smoothstep(.0006, .0024, pixel);
    let pulp = (fibres(m * 280. + vec2f(seed * 7.3, 2.1)) - .5) * .05 * close;
    let laid = (.5 + .5 * cos(m.y * 2800.)) * .022 * close;
    var paper = vec3f(.82, .74, .57) * (.94 + .09 * cloud + pulp - laid);
    let edge_age = smoothstep(.18, .01, min(min(q.x, 1. - q.x), min(q.y, 1. - q.y)));
    paper = mix(paper, paper * vec3f(.91, .84, .70), edge_age * (.35 + .35 * cloud));
    let fox = saturate(smoothstep(.69, .84, cnv_fbm(q * 19. + vec2f(seed * 5.7, seed * 2.9))) * (.45 + .55 * edge_age) * .75
                     + smoothstep(.78, .88, fibres(q * 54. + vec2f(seed * 11.1, 4.3))) * .45);
    return mix(paper, vec3f(.52, .34, .18), fox * .42);
}

// Physical-metre uniform cream mat border, cast inner drop shadow, crisp bevel & platemark.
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
//    Subject 2: Rosa gallica (Damask rose, serrated leaflets, side bud).
//    Subject 8: Alpine Foxglove / Gentian raceme (7 cobalt-violet bells + calyx study).
// ---------------------------------------------------------------------------
fn cnv_botanical(q: vec2f, m: vec2f, dims: vec2f, soft: f32, pixel: f32, foxglove: bool) -> vec3f {
    var col = cnv_rag_paper(q, m, select(2.3, 8.7, foxglove), pixel);
    let p = vec2f((q.x - .5) * .781, q.y);
    let ink = vec3f(.085, .062, .048);
    let wc = cnv_fbm(p * 26. + vec2f(1.2, 4.5));

    if !foxglove {
        // Rosa gallica: arching stem, 6 serrated compound leaflets, side rosebud, cupped multi-whorl rose.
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
        // Side nodding rosebud.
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
        // 4-tier Redouté Damask rose petals.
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
        // Alpine Foxglove / Gentian raceme: basal rosette leaves, tall stalk, 7 drooping cobalt-violet bells, calyx study.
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
//    India ink drafting, pale cerulean sky & warm cream limestone washes,
//    ribbed verdigris central dome, arched loggia, pediments & 45-deg shadows.
// ---------------------------------------------------------------------------
fn cnv_elevation(q: vec2f, m: vec2f, dims: vec2f, soft: f32, pixel: f32) -> vec3f {
    var col = cnv_rag_paper(q, m, 6.2, pixel);
    let ink = vec3f(.075, .058, .050);
    let wc = cnv_fbm(q * vec2f(14., 9.) + vec2f(2.3, 5.1));
    let px = abs(q.x - .5); let sx = q.x - .5;
    let hair = max(.0013, soft * .9);

    let in_f = step(.065, q.x) * step(q.x, .935) * step(.16, q.y) * step(q.y, .91);
    col = mix(col, mix(col, vec3f(.62, .68, .72), .30 * (.85 + .3 * wc)), smoothstep(.18, .88, q.y) * in_f);
    let my = .52 + .18 * exp(-9. * cnv_sq(q.x - .18)) + .20 * exp(-7. * cnv_sq(q.x - .84)) + .05 * (cnv_fbm(vec2f(q.x * 7., 2.1)) - .5);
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
//    11 & 10 reuse the single portrait/lake calls from painting_surface!
// ---------------------------------------------------------------------------
fn cnv_albumen(q: vec2f, m: vec2f, dims: vec2f, lum: f32, soft: f32, pixel: f32, seed: f32) -> vec3f {
    let dc = (q - .5) * vec2f(1.05, 1.12);
    let close = 1. - smoothstep(.0006, .0032, pixel);
    let gr = (grain(floor(m * 1100. + seed * 37.)) - .5) * .085 * close;
    let v = saturate(cnv_pow(max(lum * (1. - .42 * dot(dc, dc)) + (cnv_fbm(q * 6. + seed * 3.1) - .5) * .07 + gr, .0001), .90));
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
        let mtn = .60 + .18 * exp(-3.5 * cnv_sq(p.x - .65)) + .22 * exp(-2.8 * cnv_sq(p.x - 2.15)) + .07 * (cnv_fbm(vec2f(p.x * 2.4, 3.1)) - .5);
        lum = mix(.86 - .12 * q.y, .46 + .16 * cnv_fbm(p * 6.), cnv_dab(p.y - mtn, soft * 2.));
        lum = mix(lum, .56 - .16 * smoothstep(.35, .65, abs(sin(p.x * 28.))) * smoothstep(.42, .38, p.y), cnv_dab(p.y - .46, soft * 1.2));
        lum = mix(lum, .48 + .08 * (cnv_fbm(vec2f(p.x * 8., p.y * 24.)) - .5), cnv_dab(p.y - .18, soft * 1.5));
        for (var i = 0; i < 9; i++) {
            let fi = f32(i); let fx = .42 + .24 * fi + .02 * sin(fi * 2.7);
            let hy = .62 + .05 * sin(fi * 1.9 + .5) + .04 * f32(i == 4);
            let dx = p.x - fx;
            let bm = cnv_dab(max(abs(dx) - (.088 + .022 * smoothstep(hy - .14, .10, p.y)), p.y - (hy - .11 - 4.2 * dx * dx)), soft * 1.2) * step(.06, p.y);
            var cl = .08 + .06 * smoothstep(.07, -.07, dx);
            if i <= 1 { cl = .74 + .12 * smoothstep(.06, -.06, dx); }
            else if i >= 6 { cl = mix(.09, .76, cnv_dab(abs(dx) - .048, soft * 1.2) * step(p.y, hy - .20)); }
            else { cl = mix(.07, .78, cnv_dab(abs(dx) - .024 * smoothstep(hy - .30, hy - .11, p.y), soft * 1.1) * step(hy - .30, p.y)); }
            lum = mix(lum, cl, bm);
            let hd = vec2f(dx / .042, (p.y - hy) / .058);
            let hm = 1. - smoothstep(.85, 1.05, length(hd));
            if hm > .001 {
                let eyes = exp(-cnv_sq((abs(hd.x) - .32) / .20) - cnv_sq((hd.y - .08) / .14));
                let hl = (.26 + .52 * smoothstep(.7, -.6, hd.x) * smoothstep(-.7, .6, hd.y)) * (1. - .42 * eyes);
                lum = mix(lum, mix(hl, .10, smoothstep(.42, .65, hd.y + .35 * hd.x * hd.x)), hm);
            }
            if i <= 1 { lum = mix(lum, .84 - .12 * smoothstep(-.03, .04, dx), cnv_dab((length(vec2f(dx / .048, (p.y - hy - .095) / .055)) - 1.) * .05, soft * 1.5)); }
            else if i >= 6 { lum = mix(lum, .82, cnv_dab((length(vec2f(dx / .046, (p.y - hy - .055) / .018)) - 1.) * .03, soft * 1.5)); }
        }
    } else if kind == 6u {
        // Subject 16 (0.24 x 0.16 m): Vintage Grand Hotel Exterior in Winter Dusk!
        let p = vec2f(q.x * 1.50, q.y);
        let ridge = .58 + .20 * exp(-5. * cnv_sq(p.x - 1.15)) + .14 * exp(-6. * cnv_sq(p.x - .30)) + .05 * (cnv_fbm(vec2f(p.x * 4.5, 2.2)) - .5);
        lum = mix(.84 - .14 * p.y, .56 + .20 * smoothstep(.58, .78, p.y), cnv_dab(p.y - ridge, soft * 1.8));
        lum = mix(lum, .72 - .14 * (cnv_fbm(p * 12.) - .5), cnv_dab(p.y - (.32 + .03 * sin(p.x * 2.8)), soft * 1.5));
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
        lum = .82 - .22 * smoothstep(.45, 1., p.y) + .08 * cnv_fbm(p * 5.);
        let spire = .30 + .56 * exp(-16. * cnv_sq(p.x - .37 - .06 * (p.y - .5))) + .18 * exp(-9. * cnv_sq(p.x - .12))
                  + .045 * (cnv_fbm(vec2f(p.x * 14., 4.1)) - .5);
        let sm = cnv_dab(p.y - spire, soft * 1.2);
        if sm > .001 {
            let lit = smoothstep(.39, .31, p.x - .05 * (p.y - .5));
            lum = mix(lum, mix(.16, .84, smoothstep(.28, .72, lit * .8 + .45 * cnv_fbm(p * vec2f(22., 18.)))), sm);
        }
        let fg = .26 + .14 * smoothstep(.45, 0., p.x) + .04 * (cnv_fbm(vec2f(p.x * 10., 8.)) - .5);
        lum = mix(lum, .11 + .06 * cnv_fbm(p * 24.), cnv_dab(p.y - fg, soft * 1.4));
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
    let m = q_raw * dims;
    let soft = clamp(1.35 * pixel / max(min(dims.x, dims.y), .10), .0010, .06);

    let up_ref = select(vec3f(0., 1., 0.), vec3f(0., 0., 1.), abs(face_n.y) > .95);
    let tang = normalize(cross(up_ref, face_n));
    let bitang = normalize(cross(face_n, tang));
    let view = normalize(f.eye_time.xyz - v.p);
    let ndv = saturate(dot(face_n, view));

    let is_photo = subject >= 10u;
    let is_paper = is_photo || kind == 2u || kind == 8u || kind == 6u;

    // Single shared oil evaluation (prevents Metal inliner duplication for photos 10 & 11!).
    let needs_oil = !is_paper || (is_photo && (kind == 0u || kind == 1u));
    var oil = OilSample(vec3f(0.), 0., vec2f(1., 0.));
    if needs_oil {
        let drag_fade = (1. - smoothstep(.003, .016, pixel)) * select(1., 0., is_photo);
        let drag = (vec2f(fibres(m * vec2f(64., 22.)), fibres(m * vec2f(24., 70.))) - .5) * .0038 * drag_fade;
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
                lum = mix(dot(oil.col, vec3f(.35, .52, .13)) * 1.48, .16 + .10 * cnv_fbm(q_raw * 5.), smoothstep(.78, 1.08, oval_r));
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

        // Antique cylinder-glass undulation + faint Fresnel room reflection!
        let gw = 1. - smoothstep(.003, .014, pixel);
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

    // 19th-century oil paint finish: subtle form-following impasto, fine linen tooth,
    // delicate hairline craquelure, yellowed satin dammar varnish & darker corners.
    var col = oil.col;
    let imp = oil.impasto;
    let close_d = 1. - smoothstep(.0010, .0048, pixel);
    let mid_d = 1. - smoothstep(.0030, .012, pixel);
    var slope = vec2f(0.);
    if mid_d > 0. {
        let br = cnv_bristle(m, oil.flow, close_d);
        let dab_t = br.x * (.065 + .095 * imp) * mid_d;
        col = col * (1. + dab_t) + vec3f(.010, .006, -.004) * dab_t * imp;
        // Thin dark umber glazes stay velvety smooth; thick lit impasto catches the sconce!
        slope += br.yz * (.012 + .085 * imp * imp) * mid_d;
    }
    let wf = (1. - smoothstep(.00030, .0012, pixel)) * (1. - .75 * imp);
    if wf > 0. {
        let a = m * 1750. * 6.2831853;
        let cw = cos(a);
        col *= 1. + .055 * (.5 * (cw.x + cw.y) - .25 * cw.x * cw.y) * wf;
        slope += -.022 * sin(a) * wf;
    }
    let crack = cnv_craquelure(m, pixel);
    if crack.x > 0. || dot(crack.yz, crack.yz) > 0. {
        col *= 1. - .24 * crack.x * (.55 + .45 * imp);
        slope += crack.yz * (.016 + .022 * imp);
    }

    let smoke = cnv_fbm(q_raw * 3.2 + vec2f(f32(subject) * 1.7, 2.3));
    let vig = 1. - .36 * smoothstep(.50, 1.05, length((q_raw - .5) * 1.42));
    let soot = 1. - .16 * smoothstep(.62, 1., q_raw.y) * (.55 + .45 * smoke);
    let rab_m = min(min(m.x, dims.x - m.x), min(m.y, dims.y - m.y));
    let rab_sh = (.54 + .46 * smoothstep(0., .016, rab_m)) * (.72 + .28 * smoothstep(0., .026, dims.y - m.y));
    col = col * mix(vec3f(1.), vec3f(.94, .82, .60), .26 + .24 * smoke) * vig * soot * rab_sh;

    let paint_n = normalize(face_n + tang * slope.x + bitang * slope.y);
    let rough = clamp(.48 - .15 * imp + .06 * (smoke - .5) + .08 * crack.x, .30, .56);
    let fres = .014 + .09 * pow5(ndv);
    let sheen = gallery_light(reflect(-view, paint_n), .42) * vec3f(1., .90, .72) * (.08 + .92 * f.weather.x) * fres;
    return CanvasFinish(col, paint_n, rough, sheen);
}
