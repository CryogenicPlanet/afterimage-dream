// Framed 19th-century oils, botanical copperplates, Beaux-Arts elevation and
// albumen photographs. Whole part of uv.x picks the subject; 10+ marks the
// five albumen photographs. Distant canvases early-out at near-zero cost; close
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

// Ultra-fine dense antique oil hairline craquelure (zero honeycomb grid!).
// Strictly fades out beyond ~1 m; thin & dense; never reads as big dark cracks.
// Returns vec3f(hairline_crack, micro_slope_x, micro_slope_y).
fn cnv_craquelure(m: vec2f, pixel: f32, seed: f32) -> vec3f {
    let fade = 1. - smoothstep(.00058, .00105, pixel);
    if fade <= 0. { return vec3f(0.); }
    let w = vec2f(
        fibres(m * 22.0 + vec2f(1.7 + seed, 4.3)) - .5,
        fibres(m * 22.0 + vec2f(8.2, 2.5 + seed)) - .5
    );
    // Dense ~1.5-2 cm stretcher-aligned antique crackle web (thin brittle hairlines).
    let p1 = m * vec2f(42.0, 78.0) + w * .52 + vec2f(seed * 3.1, 1.4);
    let p2 = m * vec2f(82.0, 46.0) - w * .48 + vec2f(4.7, seed * 2.3);
    let f1 = fibres(p1) - .5;
    let f2 = fibres(p2) - .5;
    let d1 = abs(f1);
    let d2 = abs(f2);
    // Regional intermittency mask so hairlines cluster naturally in aged lights.
    let aged = smoothstep(.30, .76, fibres(m * 11.0 + vec2f(seed * 5.3, 6.1)));
    let w_px = max(.0055, pixel * 22.0);
    let c1 = (1. - smoothstep(0., w_px, d1)) * (.40 + .60 * aged);
    let c2 = (1. - smoothstep(0., w_px * .85, d2)) * aged * .65;
    let crack = saturate(max(c1, c2)) * fade;
    // Whisper-fine bevel catch along the crack lip for close grazing sheen.
    let lip1 = sign(f1) * (1. - smoothstep(0., .036, d1)) * (.40 + .60 * aged);
    let lip2 = sign(f2) * (1. - smoothstep(0., .036, d2)) * aged * .60;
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
        // Light from the left on umber, a white cloth, and each thing on it as one dab.
        let p = vec2f(q.x * .839, q.y);
        let cloth = smoothstep(.36, .31, p.y) * smoothstep(.76, .62, p.x) * smoothstep(0., .30, p.y);
        col = mix(vec3f(.044, .028, .018) + vec3f(.13, .076, .038) * exp(-2.5 * dot(p - vec2f(.22, .68), p - vec2f(.22, .68))),
            vec3f(.44, .37, .28), .8 * cloth);
        col = mix(col, vec3f(.30, .20, .08), smoothstep(.2, .6, cnv_gauss(p, vec2f(.215, .50), vec2f(.052, .10))));
        col = mix(col, vec3f(.20, .06, .045), smoothstep(.2, .6, cnv_gauss(p, vec2f(.60, .43), vec2f(.085, .14))));
        col = mix(col, vec3f(.32, .21, .065), smoothstep(.2, .6, cnv_gauss(p, vec2f(.295, .39), vec2f(.07, .12))));
        col = mix(col, vec3f(.44, .13, .05), smoothstep(.2, .6, cnv_gauss(p, vec2f(.42, .385), vec2f(.08, .08))));
        col = mix(col, vec3f(.15, .09, .17), smoothstep(.2, .6, cnv_gauss(p, vec2f(.44, .27), vec2f(.085, .075))));
        col = mix(col, vec3f(.62, .46, .08), smoothstep(.2, .6, cnv_gauss(p, vec2f(.185, .282), vec2f(.075, .055))));
    } else {
        // Portrait proxy: warm brown umber ground with soft halo, lit face & white shirt/lace.
        let halo = exp(-cnv_sq((q.x - .50) / .30) - cnv_sq((q.y - .64) / .26));
        let face = exp(-cnv_sq((q.x - .47) / .14) - cnv_sq((q.y - .64) / .14));
        let col_acc = exp(-cnv_sq((q.x - .48) / .11) - cnv_sq((q.y - .39) / .08));
        col = vec3f(.085, .052, .028) + vec3f(.13, .080, .042) * halo
            + select(vec3f(.62, .42, .28), vec3f(.68, .47, .32), lady) * face
            + select(vec3f(.68, .63, .54), vec3f(.56, .48, .38), lady) * col_acc;
    }
    return CanvasFinish(col, vec3f(0.), select(.46, .16, is_paper), vec3f(0.));
}

fn cnv_smax(a: f32, b: f32, k: f32) -> f32 {
    let h = saturate(.5 + .5 * (b - a) / k);
    return mix(a, b, h) + k * h * (1. - h);
}

// ---------------------------------------------------------------------------
// 1. ~1900 OIL PORTRAITS (Founder & Lady painted from the cast in `album`).
//    Sampled from the mipmapped atlas (zero new binding), deriving luminance-
//    gradient brush flow and light-only impasto for hog-bristle relief,
//    <1 m hairline craquelure, and yellowed dammar varnish sheen on top.
// ---------------------------------------------------------------------------
fn cnv_portrait(q: vec2f, pixel: f32, lady: bool) -> OilSample {
    let u = select(mix(1. / 1024., 503. / 1024., q.x), mix(521. / 1024., 1023. / 1024., q.x), lady);
    let v = mix(1153. / 2048., 1855. / 2048., 1. - q.y);
    let lod = clamp(log2(max(pixel * 930., 1.)), 0., 3.5);
    let col = textureSampleLevel(album, clamp_linear, vec2f(u, v), lod).rgb;
    let lum = dot(col, vec3f(.2126, .7152, .0722));
    let du = select(1.5 / 1024., -1.5 / 1024., q.x > .98);
    let dv = select(-1.5 / 2048., 1.5 / 2048., q.y > .98);
    let gx = dot(textureSampleLevel(album, clamp_linear, vec2f(u + du, v), lod).rgb - col, vec3f(.2126, .7152, .0722));
    let gy = dot(textureSampleLevel(album, clamp_linear, vec2f(u, v + dv), lod).rgb - col, vec3f(.2126, .7152, .0722));
    let flow = normalize(vec2f(-gy, gx) + vec2f(.004, .003));
    let imp = saturate(.08 + .82 * smoothstep(.12, .44, lum));
    return OilSample(col, imp, flow);
}

// ---------------------------------------------------------------------------
// 2. ALPINE TARN AT DUSK (subject 0): Bierstadt / Calame alpine oil.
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

// Winter sanatorium. The three snow shelves are seen from below, with
// dark ribbon windows cut well back beneath each cantilever.
fn cnv_fort(p: vec2f, aa: f32, background: f32) -> f32 {
    let x = p.x;
    let y = p.y - .11 * min(x+.18,0.) + .065 * max(x+.18,0.);
    let wall = select(.69,.32,x>-.18) + .08*grain(floor(vec2f(x*38.,y*14.)));
    var lum = background;
    for (var j = 0; j < 3; j++) {
        let u = f32(j);
        let dx = x+.037*u;
        let roof = .117 + u*.106;
        let width = .48-.12*u;
        let box = max(abs(dx)-width,max(y-roof,roof-.13-y));
        let mullion = abs(fract(dx*24.)-.5);
        let glass = cnv_dab(max(abs(y-roof+.060)-.019,(mullion-.38)*.042),aa);
        let band = mix(wall,.072+.097*smoothstep(-.65,.45,x),glass);
        let lip = max(abs(dx)-width-.018,abs(y-roof)-.014);
        lum = mix(lum,band,cnv_dab(box,aa));
        lum = mix(lum,mix(.12,1.,smoothstep(-.008,.003,y-roof)),cnv_dab(lip,aa));
    }
    let vent = cnv_sd_box(p-vec2f(-.12,.36),vec2f(.069,.042));
    let aerial = cnv_sd_box(p-vec2f(-.10,.444),vec2f(.004,.062));
    return mix(lum, .18, cnv_dab(min(vent,aerial),aa));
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

    // A shelf of snow, viaduct and a wisp of steam, also in the
    // reflection. Let the pines hide the feet of the piers.
    if sf < .012 && sp.x > .34 && sp.x < .99 && sp.y > .435 && sp.y < .76 {
        let x = sp.x;
        let y = sp.y;
        let deck = .551-.36*cnv_sq(x-.63);
        let arch = length(vec2f((fract(x*15.)-.5)/15.,max(y-deck+.046,0.)));
        let viaduct = max(max(y-deck,.0275-arch),abs(x-.62)-.25);
        col = mix(col,vec3f(.093,.086,.093),.83*cnv_dab(viaduct,sf));
        let train = max(abs(x-.602)-.064,abs(y-deck-.006)-.007);
        let stack = cnv_sd_box(sp-vec2f(.652,.568),vec2f(.004,.008));
        col = mix(col,vec3f(.046,.048,.062),.86*cnv_dab(min(train,stack),sf));
        let vapor = cnv_gauss(sp,vec2f(.589,.601),vec2f(.084,.014+.12*abs(x-.65)));
        col += vec3f(.64,.50,.39)*vapor*cnv_fbm2(sp*83.);
        let bluff = .52 + .066*smoothstep(.74,.90,x) + .011*(fibres(sp*79.)-.5);
        let haze = smoothstep(.73,.886,x);
        col = mix(col,vec3f(.13,.145,.19),cnv_dab(y-bluff,.006)*haze*smoothstep(.987,.91,x));
        let local = (sp-vec2f(.797,.624))/.241;
        if abs(local.x)<.57 && local.y>-.4 {
            let ridgelet = .026 - max(abs(local.x)-.25,0.)*.63 + .07*(fibres(sp*74.)-.5);
            let fort = cnv_fort(local,sf/.241,-1.);
            let tint = mix(vec3f(.041,.052,.086),vec3f(1.,.79,.56),saturate(fort));
            col = mix(col,tint,.94*smoothstep(-1.,.05,fort));
            let cliff = mix(vec3f(.071,.076,.102),vec3f(.93,.73,.55),
                smoothstep(.31,.74,cnv_fbm(vec2f(x*75.-y*46.,y*17.))+.26+local.y));
            col = mix(col,cliff,cnv_dab(local.y-ridgelet,sf/.241)*smoothstep(.57,.4,abs(local.x))*smoothstep(-.40,-.18,local.y));
        }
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

    // Broken façades lean seaward. The tide eats away the lower floors
    // first, opening up the terraces to the light behind them.
    if soft < .012 && p.y > horizon && p.y < .70 && (p.x < .59 || p.x > 1.14) {
        let h = p.y-horizon;
        let x = min(p.x,1.52-p.x);
        let fog = smoothstep(.003,.12,h+.035*(cf-.5)) * smoothstep(.56,.35,x);
        for (var j = 0; j < 2; j++) {
            let pitch = select(.041,.079,j==1);
            let u = (x-h*select(.06,.23,j==1))/pitch + .31;
            let id = floor(u);
            let side = fract(u);
            let n = grain(vec2f(id,2.6+pitch*49.));
            let crown = (.075+.20*n)*smoothstep(.55,.11,x)*select(.72,1.,j==1);
            let broken = .055*grain(vec2f(floor(u*6.),floor(h*75.)))+.056*side*side;
            let d = max((abs(side-.48)-.415)*pitch,h-crown+broken*.6);
            let courses = smoothstep(.28,.48,abs(fract(h*85.+n)-.5));
            let sunward = smoothstep(.59,.66,side);
            let dusk = mix(vec3f(.058,.075,.104),vec3f(.39,.29,.22),sunward*.68+.22*courses);
            col = mix(col,dusk,cnv_dab(d,soft+.0014)*(.18+.78*fog)*select(.54,.89,j==1));
        }
    }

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
// The same pewter profile appears in oil and in silver nitrate. The
// shoulder catches a window in its upper ellipse and the table below.
fn cnv_pewter(p: vec2f, aa: f32) -> vec2f {
    let x = abs(p.x);
    let h = p.y;
    let brim = length(vec2f(p.x,(h-.435)*4.6));
    let bell = .015+.16*h+1.99*h*h;
    let edge = max(x-bell,max(-h,h-.428));
    let stem = .052+.072*cnv_sq((h-.78)*4.5)+.068*smoothstep(.89,.99,h);
    let post = max(x-stem,abs(h-.74)-.245);
    let d = min(min(edge,brim-.493),min(post, length(vec2f(p.x,(h-.98)*4.))-.098));
    let u = p.x/max(.01,select(bell,stem,h>.50));
    let streak = .66*exp(-cnv_sq((u+.43)*4.4))+.39*exp(-cnv_sq((u-.81)*8.));
    var lum = .035 + .38*streak + .13*smoothstep(.05,.33,h);
    let grain_r = abs(brim-.468);
    let cap = .20 + .66*exp(-cnv_sq((p.x+.245-.54*(h-.45))/.16))
        + .18*sin(p.x*22.) + .19*exp(-cnv_sq((p.x-.27)*9.));
    lum = mix(lum,cap,cnv_dab(brim-.49,aa*3.));
    lum += .64*cnv_dab(grain_r-.018,aa*3.);
    lum = mix(lum,.107+streak+.32*smoothstep(.89,.97,h),cnv_dab(post,aa));
    lum += .59*cnv_dab(length(vec2f(p.x,(h-.98)*4.))-.085,aa*2.);
    return vec2f(lum,cnv_dab(d,aa));
}

fn cnv_painted_curios(p: vec2f, paper: vec3f, aa: f32) -> vec3f {
    let gold = vec3f(1.,.62,.20);
    let top = p-vec2f(.599,.231);
    let die = p-vec2f(.691,.236);
    let bishop = p-vec2f(.753,.259);
    let contact = max(cnv_gauss(top,vec2f(.022,0.),vec2f(.059,.009)),
        max(cnv_gauss(die,vec2f(.022,-.01),vec2f(.053,.008)),cnv_gauss(bishop,vec2f(.02,0.),vec2f(.05,.008))));
    var col = paper*(1.-.87*contact);
    let b = cnv_rot(bishop,-.18)/.14;
    let head = length((b-vec2f(0.,.753))*vec2f(1.,.76))-.138;
    let foot = max(abs(b.x)-(.224-.11*smoothstep(.07,.19,b.y)),abs(b.y-.086)-.086);
    let stem = max(abs(b.x)-.064-1.04*cnv_sq(b.y-.416),abs(b.y-.34)-.24);
    let lip = max(abs(b.x)-.147,abs(b.y-.54)-.037);
    let d = min(min(foot,head),min(min(stem,lip),length(b-vec2f(0.,.962))-.043));
    let glint = .60*exp(-cnv_sq((b.x+.052)*24.))+.24*exp(-cnv_sq((b.x-.095)*49.));
    let rings = .36*exp(-cnv_sq((b.y-.551)*50.))+.34*exp(-cnv_sq((b.y-.102)*53.));
    let cut = cnv_sd_seg(b,vec2f(-.021,.732),vec2f(.106,.863));
    col = mix(col,gold*(.071+glint+rings)*(1.-cnv_dab(cut-.015,aa/.14)),cnv_dab(d,aa/.14));
    let q = vec2f(die.x,die.y-.13*die.x);
    let face = cnv_sd_box(q-vec2f(0.,.019),vec2f(.026))-.003;
    let lid = cnv_sd_box(vec2f(q.x+(q.y-.048)*1.32,q.y-.055),vec2f(.027,.005))-.002;
    let side = cnv_sd_box(vec2f(q.x+.038,q.y+(q.x+.029)*.72-.019),vec2f(.007,.027))-.002;
    let pip = length(vec2f(abs(q.x)-.014,abs(abs(q.y-.019)-.009)-.009));
    let red = mix(vec3f(.38,.008,.019),vec3f(.91,.054,.03),cnv_dab(side,aa))
             * (.75+.38*smoothstep(-.01,.048,q.y));
    col = mix(col,red,cnv_dab(min(side,face),aa));
    col = mix(col,vec3f(.82,.14,.084),cnv_dab(lid,aa));
    col = mix(col,vec3f(.98,.81,.52),cnv_dab(pip-.0046,aa));
    let flank_pips = length(vec2f((q.x+.038)*1.5,abs(abs(q.y+.72*(q.x+.029)-.019)-.008)-.008));
    let crown_pips = length(vec2f(abs(q.x+.010)-.014,abs(q.y-.055)*2.));
    col = mix(col,vec3f(.97,.73,.41),cnv_dab(min(flank_pips,crown_pips)-.0036,aa));
    let metal = cnv_pewter(cnv_rot(top,.102)/.126,aa/.126);
    let pewter = vec3f(.63,.62,.61)*metal.x + vec3f(.40,.25,.093)*smoothstep(.36,.85,metal.x);
    return mix(col,pewter,metal.y);
}

fn cnv_larder(q: vec2f, soft: f32) -> OilSample {
    let p = vec2f(q.x * .839, q.y);
    let L = normalize(vec3f(-.66, .56, .50));
    let H = normalize(L + vec3f(0., 0., 1.));
    let bg_n = cnv_fbm2(p * 7.5 + vec2f(1.4, 3.8));
    var col = vec3f(.044, .028, .018) * (.70 + .60 * bg_n)
            + vec3f(.13, .076, .038) * exp(-2.5 * dot(p - vec2f(.22, .68), p - vec2f(.22, .68)));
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
    if soft < .012 && p.x > .509 && p.y > .184 && p.y < .419 {
        col = cnv_painted_curios(p,col,soft);
        imp = max(imp,smoothstep(.25,.81,col.r));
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
// Copperplate figures, in units of one figure height. Shared by the
// architect's plate and the bow of the little key in the last print.
fn cnv_number(p: vec2f, aa: f32) -> f32 {
    if abs(p.x) > 2.6 || abs(p.y) > .62 { return 0.; }
    let i = round(p.x / .74);
    let q = vec2f(p.x - .74*i, p.y);
    var d = length(q) - .071;
    if i == -3. {
        d = min(cnv_sd_seg(q, vec2f(-.22,.45), vec2f(.23,.45)), cnv_sd_seg(q, vec2f(-.22,.45), vec2f(-.24,.02)));
        d = min(d, max(abs(length(q-vec2f(-.028,-.185))-.27), min(-q.x-.094, .205-abs(q.y+.185))));
    } else if i == -2. {
        d = max(abs(length(q-vec2f(0.,.21))-.24), min(.21-q.y,-q.x));
        d = min(d, min(cnv_sd_seg(q, vec2f(.20,.075), vec2f(-.24,-.44)), cnv_sd_seg(q, vec2f(-.24,-.44), vec2f(.25,-.44))));
    } else if i == -1. || i == 2. {
        d = abs(length(q-vec2f(0.,.23))-.222);
        if i < 0. { d = min(d, abs(length(q+vec2f(0.,.22))-.242)); }
        else { d = min(d, max(abs(length((q+vec2f(.22,-.19))*vec2f(1.,.70))-.445), max(q.y-.21,-q.x-.18))); }
    } else if i == 1. {
        d = min(cnv_sd_seg(q,vec2f(.12,.45),vec2f(.12,-.46)), cnv_sd_seg(q,vec2f(-.29,-.15),vec2f(.27,-.15)));
        d = min(d, cnv_sd_seg(q,vec2f(.12,.45),vec2f(-.29,-.15)));
    } else if i == 3. {
        d = min(cnv_sd_seg(q,vec2f(0.,.45),vec2f(0.,-.46)), cnv_sd_seg(q,vec2f(-.19,.33),vec2f(0.,.45)));
        d = min(d, cnv_sd_seg(q,vec2f(-.18,-.46),vec2f(.18,-.46)));
    }
    return cnv_dab(d-.049,aa);
}

// A circular plan pricked through vellum. Evaluate only the nearest ring
// and the partitions of the corridor beneath the nib.
fn cnv_labyrinth(p: vec2f, paper: vec3f, aa: f32) -> vec3f {
    let r = length(p);
    let theta = atan2(p.x, -p.y + .000001);
    let ink = vec3f(.037,.071,.086);
    let compass = min(abs(r-.177),min(abs(r-.164), min(abs(p.x),abs(p.y))));
    let ticks = abs(fract(theta * 11.45916 + .5)-.5);
    var col = mix(paper,ink,.34 * cnv_dab(compass-.00065,aa));
    col = mix(col,ink,.62 * cnv_dab(max(abs(r-.17)-.005,(ticks-.06)*.014),aa));
    if r < .159 {
        let pitch = .015;
        let ring = clamp(round(r/pitch),2.,10.);
        // Stagger the gates. Small dead ends branch off the through route.
        let gates = array<f32,9>(-1.3,2.5,.45,-2.25,.04,2.65,-.88,1.20,0.);
        let ix = u32(ring)-2u;
        let inner = gates[max(ix,1u)-1u];
        // Two radial walls enclose each blind alley. Only the outer wall
        // of that alley has a door. The outermost circuit has one entry.
        let corridor = gates[u32(clamp(floor(r/pitch),2.,9.))-2u];
        let angle = abs(fract((theta-corridor-.74)*.159155+.5)-.5)*6.283185;
        let spur = abs(angle-.41)*r;
        let door = abs(fract((theta-gates[ix])*.159155+.5)-.5)*6.283185;
        let blind = abs(fract((theta-inner-.74)*.159155+.5)-.5)*6.283185;
        let gap = select(door,min(door,blind),ix>0u && ix<8u)*r;
        let wall = max(abs(r-ring*pitch)-.0023,.008-gap);
        let divider = max(spur-.002, max(.030-r,r-.15));
        let line = min(wall,divider);
        col = mix(col,ink,.96 * cnv_dab(line,aa));
        col = mix(col,ink,.62 * cnv_dab(r-.004,aa));
    }
    // The surveyor stopped tracing after the second turn.
    let chalk = min(cnv_sd_seg(p,vec2f(0.,-.187),vec2f(0.,-.1425)),
        min(max(abs(r-.1425),max(-theta,theta-1.20)*r),
            cnv_sd_seg(p,vec2f(.1328,-.0516),vec2f(.1188,-.0462))));
    return mix(col,vec3f(.66,.034,.009),cnv_dab(chalk-.003,aa));
}

// Four flights drawn in oblique projection. Each landing is the high end
// of one flight and the low end of the next, closing on the same point.
fn cnv_stair(p: vec2f, paper: vec3f, aa: f32) -> vec3f {
    let ink = vec3f(.060,.064,.068);
    let x = abs(p.x);
    let y = p.y - .043;
    let lo = .52*(x-.178);
    let hi = -.52*(x-.178);
    let shell = max(x-.178,max(y-hi,lo-.095-y));
    let hatch = abs(fract((p.x+.47*p.y)*173.)-.5);
    let pier = abs(fract(x*33.7+.5)-.5);
    var col = mix(paper,ink, .22*cnv_dab(min(abs(x-.178),min(abs(x-.112),abs(y)))-.0007,aa));
    if shell < aa {
        let shade = select(.25,.52,p.x>0.);
        let panel = cnv_dab(max((pier-.28)*.03,abs(y-lo+.045)-.029),aa);
        let base = min(abs(y-lo+.083),abs(y-lo+.012));
        col = mix(col,ink,shade+.16*panel+.16*cnv_dab((hatch-.09)*.006,aa));
        col = mix(col,ink,cnv_dab(min(base,abs(shell))-.0014,aa));
    }
    let court = x + abs(y)/.52;
    if court < .112 {
        let left = select(.46,.27,p.x>0.);
        col = mix(paper,ink,left+.22*cnv_dab((pier-.22)*.03,aa));
    }
    // Use the two projected ground axes so the tread ends stay parallel.
    let uv = vec2f(p.x+y/.52,y/.52-p.x);
    let along = select(-uv.x*sign(uv.y),uv.y*sign(uv.x),abs(uv.x)>abs(uv.y));
    let t = fract((along+.108)/.036);
    let climb = (.5-t)*.020*sign(y);
    let run = max(abs(uv.x),abs(uv.y)) + climb;
    let tread = max(run-.178,.112-run);
    let step_edge = min(t,1.-t)*.015;
    let riser = cnv_dab((t-.32)*.018,aa);
    let rule = cnv_dab(min(step_edge,abs(tread)*.53)-.001,aa);
    let paint = mix(paper,ink,saturate(.03+.61*riser+.58*rule));
    return mix(col,paint,cnv_dab(tread,aa*1.7));
}

fn cnv_elevation(sheet: vec2f, m: vec2f, dims: vec2f, soft: f32, pixel: f32) -> vec3f {
    var col = cnv_rag_paper(sheet, m, 6.2, pixel);
    let q = (sheet - vec2f(.5,.136))/.73 + vec2f(.5,.136);
    let ink = vec3f(.075, .058, .050);
    let wc = cnv_fbm2(q * vec2f(14., 9.) + vec2f(2.3, 5.1));
    let px = abs(q.x - .5); let sx = q.x - .5;
    let hair = max(.0013, soft * .9);

    let in_f = step(.055, sheet.x) * step(sheet.x, .945) * step(.14, sheet.y) * step(sheet.y, .92);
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
    line = max(line, max(cnv_dab(abs(cnv_sd_box(sheet-.5,vec2f(.441,.417)))-hair,soft),
                         cnv_dab(abs(cnv_sd_box(sheet-.5,vec2f(.449,.431)))-hair*1.3,soft)));
    let plate = (sheet-vec2f(.5,.805))*vec2f(1.7,1.);
    if abs(plate.y) < .055 && abs(plate.x) < .23 {
        let rules = max(abs(abs(plate.y)-.036)-.001,abs(plate.x)-.177);
        line = max(line, max(cnv_dab(rules,soft),cnv_number(plate/.047,soft/.047)));
    }
    let inset = vec2f(abs(plate.x)-.537, sheet.y-.716);
    if abs(inset.x)<.205 && abs(inset.y)<.19 {
        if sheet.x < .5 { col = cnv_labyrinth(vec2f(-inset.x,inset.y),col,soft); }
        else { col = cnv_stair(inset,col,soft); }
    }
    line = max(line, cnv_caption(sheet, soft, .109, .14, 6.6));
    col = mix(col, ink, saturate(line) * .86);
    return cnv_print_mat(sheet, dims, col, soft, false);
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
    let edge = min(min(q.x, 1. - q.x), min(q.y, 1. - q.y));
    let fade = smoothstep(.09,.015,edge);
    let fox = smoothstep(.71,.89,fibres(q*42.+vec2f(seed,1.)));
    col *= 1.-vec3f(.18,.32,.43)*fox*close*smoothstep(.31,.05,edge);
    col = mix(col, mix(col, vec3f(.62, .52, .38), .38), fade);
    return cnv_print_mat(q, dims, col, soft, false);
}

// Lines of stone, mansards, tall casements, iron balconies and wet setts.
// In the boulevard negative the upper street curls over the vanishing
// point. On the narrow railway plate only the lower street is exposed.
fn cnv_avenue(p: vec2f, fold: bool, aa: f32) -> f32 {
    let x = abs(p.x);
    let cloud = cnv_fbm(p*vec2f(4.,7.));
    var lum = .73+.39*cloud-.16*p.y;
    let d = max(.008,x);
    let depth = 2.7/d;
    let h = (p.y-.425)/d + .68;
    let stone = cnv_fbm2(p*vec2f(74.,34.));
    let block = floor(depth*.13);
    let course = grain(vec2f(block,sign(p.x)));
    let cornice = 1.26+.23*course;
    if h < cornice+.31 && h > 0. {
        let floor_y = h*4.25;
        let cell = vec2f(depth,floor_y);
        let bay = abs(fract(cell)-.5);
        let blur = clamp(aa*5./d,.014,.49);
        let lintel = max(bay.x-.266,bay.y-.333);
        let sash = min(bay.x-.031,abs(bay.y-.063)-.019);
        let win = cnv_dab(max(lintel,-sash),blur);
        let bal = cnv_dab(abs(fract(floor_y)-.137)-.047,blur);
        let wall = .48+.18*course+.18*stone + .09*sign(p.x);
        let glass = .044+.24*grain(floor(cell));
        let rail = cnv_dab(abs(fract(floor_y)-.249)-.021,blur);
        let posts = cnv_dab(max(abs(fract(depth*6.)-.5)*.17-.014,abs(fract(floor_y)-.187)-.073),blur);
        let balcony = max(rail,posts)*step(1.,floor_y);
        let rustication = cnv_dab(abs(fract(h*29.)-.5)*.15-.009,blur);
        let ashlar = wall*(1.-.22*rustication-.24*step(h,.255));
        let house = mix(ashlar,glass,win)*(.99-.47*bal-.68*balcony);
        let roof = .114+.16*stone+.36*cnv_dab(max(bay.x-.20,abs(h-cornice-.096)*3.-.16),blur);
        let fascia = mix(house,roof,smoothstep(cornice-.02,cornice,h));
        let chimneys = step(.7,fract(depth*.56))*step(.52,course)*.1;
        lum = mix(lum,fascia,cnv_dab((h-cornice-.202-chimneys)*d,aa));
        lum *= 1.-.45*cnv_dab((abs(h-cornice)-.024)*d,aa);
        lum = mix(lum,.83, .78*smoothstep(.26,.015,x));
    }
    let street = .425-p.y;
    let cover = cnv_dab(.68*x-street,aa);
    let z = max(.022,street);
    let slip = cnv_fbm2(p*vec2f(57.,183.));
    let glow = exp(-cnv_sq((x/z-.28)/.53));
    var road = .086+.28*slip+.49*glow*(.24+slip);
    road += .30*cnv_dab(abs(x-z*.86)-.003,aa);
    road *= 1.-.49*cnv_dab(abs(x-z*.93)-.008,aa);
    lum = mix(lum,road,cover);
    if fold && p.y > .44 {
        // The horizon bends into a second, foreshortened city plan.
        let y = p.y-.44;
        let u = p.x+.14*y+.56*y*y;
        let w = .083+.84*y;
        let plan = vec2f(u/w,1.74/w);
        let blocks = vec2f((abs(plan.x)-.29)*2.19,plan.y*.81);
        let id = floor(blocks);
        let b = fract(blocks);
        let ridges = abs(b.x-.54);
        let roof = .13+.20*grain(id)+.16*stone+.11*step(.54,b.x)+.16*cnv_dab(ridges-.024,aa/w);
        let lane = min(min(b.x,1.-b.x),min(b.y,1.-b.y));
        let lights = step(.48,fract(plan.y*9.))*step(.32,fract(plan.x*23.));
        let edge = cnv_dab(abs(b.x-.222)-.148,aa/w);
        let blocks_lum = mix(mix(roof,.63-.32*lights,edge),.18+.33*stone,cnv_dab(lane-.062,aa/w));
        let axis = abs(plan.x);
        let grove = cnv_dab(length(vec2f(axis-.21,(fract(plan.y*6.)-.5)*.131))-.028-.053*stone,aa/w);
        let avenue = .55+.22*slip-.32*grove-.27*cnv_dab(abs(axis-.145)-.012,aa/w);
        let city = mix(avenue,blocks_lum,cnv_dab(.29-axis,aa/w));
        let arc = y-.022-.11*abs(u)-.034*(cloud-.5);
        let fade = smoothstep(-.02,.094,arc);
        lum = mix(lum,city,fade*smoothstep(.74,.14,h-cornice+1.25*y)*smoothstep(.43,.26,x-y*.77));
        // Near returns on either side of the fold catch the skylight.
        lum = mix(lum,city,fade*smoothstep(.14,-.04,x-w*.62));
    }
    // A row of lit, hexagonal gas lanterns with glints down the wet paving.
    for (var i = 0; i < 3; i++) {
        let k = 1./(1.+f32(i)*1.06);
        let base = select(.264,.475,fold)*k;
        let l = vec2f(x-base,p.y-.425+.601*base)/k;
        let tip = l.y-.346;
        let pole = max(abs(l.x)-.005-.004*smoothstep(.082,.045,l.y),abs(l.y-.15)-.156);
        let lantern = max(abs(l.x)-.021-.079*tip,abs(tip)-.042);
        let cap = max(abs(l.x)*.81+tip-.067,.041-tip);
        let bead = min(length(vec2f(l.x,tip-.072))-.006,max(abs(l.x)-.012,abs(tip+.049)-.006));
        lum = mix(lum,.036,cnv_dab(min(min(pole,bead),min(lantern,cap)),aa/k));
        lum += .91*cnv_dab(lantern+.005,aa/k) + .37*exp(-380.*dot(vec2f(l.x,tip),vec2f(l.x,tip)));
        lum += .56*slip*exp(-cnv_sq(l.x/.016))*smoothstep(.01,-.054,l.y);
    }
    return lum;
}

fn cnv_locomotive(p: vec2f, aa: f32) -> f32 {
    var lum = cnv_avenue(p,false,aa);
    let water = cnv_fbm2(p*vec2f(34.,178.));
    let rail = abs(abs(p.x+.027)-(.075+(.32-p.y)*.278));
    lum = mix(lum,.045+.78*smoothstep(.001,.004,rail),cnv_dab(rail-.006,aa)*step(p.y,.32));
    let steam = cnv_fbm(p*vec2f(10.,13.));
    let plume = p-vec2f(-.01,.707);
    let smoke = abs(plume.x+.59*plume.y+.086*(steam-.5))-.034-.68*plume.y;
    lum = mix(lum,.095+.63*steam,cnv_dab(smoke+.14*(steam-.5),.058)*smoothstep(-.02,.05,plume.y));
    let ballast = cnv_gauss(p,vec2f(-.021,.227),vec2f(.163,.046));
    lum *= 1.-.91*ballast;
    // Tender and cab seen a little to the right of the smokebox.
    let c = p-vec2f(-.034,.444);
    let cab = cnv_sd_box(c-vec2f(.057,.013),vec2f(.122,.129));
    let roof = cnv_sd_box(c-vec2f(.057,.148),vec2f(.138,.012));
    lum = mix(lum,.084+.09*steam,cnv_dab(min(cab,roof),aa));
    lum += .39*cnv_dab(cnv_sd_box(c-vec2f(.139,.082),vec2f(.021,.035)),aa);
    let stack = max(abs(c.x-.024)-.025-.15*max(c.y-.16,0.),abs(c.y-.19)-.083);
    let chimney = .041+.32*exp(-cnv_sq((c.x-.007)*92.))+.19*cnv_dab(abs(c.y-.184)-.004,aa);
    let rim = cnv_sd_box(c-vec2f(.024,.263),vec2f(.048,.012));
    lum = mix(lum,chimney,cnv_dab(min(stack,rim),aa));
    let whistle = cnv_sd_box(c-vec2f(-.068,.143),vec2f(.008,.043));
    let valve = length(c-vec2f(-.068,.181))-.012;
    lum = mix(lum,.061+.24*cnv_dab(c.x+.072,aa),cnv_dab(min(whistle,valve),aa));
    let r = length(c);
    let iron = .096+.086*steam+.18*smoothstep(.11,-.15,c.x);
    let bolts = abs(fract(atan2(c.y,c.x+.000001)*3.8197+.5)-.5);
    let door = iron-.14*cnv_dab(r-.115,aa)+.41*cnv_dab(abs(r-.113)-.003,aa)
              +.47*cnv_dab(max(abs(r-.126)-.003,(bolts-.11)*.03),aa);
    lum = mix(lum,door,cnv_dab(r-.136,aa));
    let hub = c+vec2f(0.,.028);
    let crank = min(cnv_sd_seg(hub,vec2f(-.033,-.019),vec2f(.033,.019)),
                    cnv_sd_seg(hub,vec2f(.019,-.033),vec2f(-.019,.033)));
    let latch = min(abs(length(hub)-.036),crank);
    let hinge = cnv_sd_box(vec2f(c.x-.095,abs(hub.y)-.043),vec2f(.033,.006));
    lum = mix(lum,.56-.27*smoothstep(-.02,.026,hub.y),cnv_dab(min(latch-.003,hinge),aa));
    lum += .27*cnv_dab(abs(r-.134)-.0025,aa)*smoothstep(.09,-.09,c.x);
    let light = length(c-vec2f(0.,.068));
    lum = mix(lum,.034,cnv_dab(light-.041,aa)) + .96*cnv_dab(light-.031,aa) + .64*exp(-cnv_sq(light/.078));
    let pilot = vec2f(abs(c.x),c.y+.17);
    let buffer = length(pilot-vec2f(.105,.035));
    let grill = max(pilot.x-.16-.26*pilot.y,abs(pilot.y)-.045);
    lum = mix(lum,.061+.23*step(.79,fract(pilot.x*47.)),cnv_dab(grill,aa));
    lum = mix(lum,.047+.27*step(.021,buffer),cnv_dab(buffer-.027,aa));
    let bleed = cnv_gauss(vec2f(pilot.x,p.y),vec2f(.154,.268),vec2f(.085,.043));
    lum = mix(lum,.96,.83*bleed*smoothstep(.22,.76,steam));
    lum += .59*water*exp(-cnv_sq(c.x/.042))*smoothstep(.24,.13,p.y);
    return lum;
}

// Iron spans diminishing in a pair of facing mirrors. The wet deck
// repeats their silhouettes below, with broken reflections at the joins.
fn cnv_colonnade(p: vec2f, aa: f32) -> f32 {
    let x = abs(p.x);
    let sky = cnv_fbm2(p*vec2f(4.,7.));
    let wet = cnv_fbm2(p*vec2f(22.,102.));
    let horizon = .455;
    let y = abs(p.y-horizon)+select(.013*(wet-.5),0.,p.y>horizon);
    let deck = p.y < horizon;
    var lum = .76+.28*sky-.19*exp(-cnv_sq(y/.037));
    let beam = abs(y-.415*x);
    lum = mix(lum,.105+.17*sky,cnv_dab(.335*x-y,aa));
    lum -= .090*step(.53,fract(x/max(y,.015)*5.));
    lum = mix(lum,.072,cnv_dab(beam-.015,aa));
    for (var i = 0; i < 8; i++) {
        let s = 1./(1.+f32(i)*.67);
        let u = x/s;
        let v = y/s;
        let column = max(abs(u-1.025)-.045,v-.41);
        let inset = max(abs(u-1.025)-.019,v-.275);
        let collar = max(abs(u-1.025)-.078,abs(v-.262)-.018);
        let curve = .443-.235*cnv_pow(u,5.);
        let cut = abs(v-curve)-.024;
        let arc = max(u-.998,cut);
        let lintel = max(u-1.13,abs(v-.47)-.024);
        let joint = min(min(column,collar),min(arc,lintel));
        let iron = .036+.09*step(1.02,u)+.17*cnv_dab(inset,aa/s);
        let bolt = max(abs(v-curve)-.004,abs(fract(u*23.)-.5)*.044-.005);
        lum = mix(lum,iron+.47*cnv_dab(bolt,aa/s),cnv_dab(joint,aa/s));
        let pendant = max(abs(v-.361)-.062,u-.006);
        let bulb = length(vec2f(u,v-.306));
        lum = mix(lum,.073,cnv_dab(min(bulb-.033,pendant),aa/s));
        lum += .87*cnv_dab(bulb-.022,aa/s);
    }
    if deck {
        lum = mix(lum,.12+.43*wet,.61);
        lum += .33*cnv_dab(abs(x-.91*y)-.006,aa);
        lum *= 1.-.47*cnv_dab(abs(x-y)-.011,aa);
    }
    return lum;
}

fn cnv_snow_print(p: vec2f, aa: f32) -> f32 {
    let snow = cnv_fbm(p*vec2f(12.,22.));
    let ridge = .72-.43*abs(p.x+.22)+.21*(cnv_fbm(vec2f(p.x*7.,4.))-.5);
    let crag = cnv_fbm(vec2f(p.x*22.-p.y*18.,p.y*7.));
    let x = p.x-.099;
    let ledge = .521-.97*max(0.,abs(x)-.318)+.082*(crag-.5);
    var lum = mix(.93-.14*snow,.51+.38*crag,cnv_dab(p.y-ridge,aa));
    lum = cnv_fort(vec2f(x,p.y-.51)/.755,aa/.755,lum);
    let granite = mix(.064+.33*snow,.76+.23*snow,smoothstep(.39,.66,crag+.171+1.43*(p.y-ledge)+.34*(snow-.5)));
    lum = mix(lum,granite,cnv_dab(p.y-ledge,aa));
    lum = mix(lum,.88,.86*cnv_dab(p.y-.272-.114*(snow-.5),.155));
    for (var i = 0; i < 3; i++) {
        let j = f32(i);
        let tree = p.x*(18.-4.*j)+3.61*j;
        let h = (.21+.29*grain(vec2f(floor(tree),j))-.064*j)*(.51+.97*abs(p.x));
        let branch = fibres(vec2f(p.x*106.,p.y*109.+abs(fract(tree)-.5)*4.1));
        let d = abs(fract(tree)-.5)/(18.-4.*j) - (h-p.y)*(.033+.171*branch);
        lum = mix(lum,.37-.15*j+.12*snow,cnv_dab(d,aa));
    }
    return lum;
}

fn cnv_key_print(p: vec2f, aa: f32) -> f32 {
    let top = cnv_rot(p-vec2f(-.046,.365),.045)/.423;
    let fluting = .12+.40*exp(-cnv_sq((p.x+.151)*7.))+.088*sin(p.x*27.);
    let window = cnv_gauss(p,vec2f(.17,.781),vec2f(.17,.24));
    var lum = fluting + .79*window + .09*cnv_fbm2(p*8.);
    lum *= 1.-.43*window*max(cnv_dab(abs(p.x-.181)-.017,.021),cnv_dab(abs(p.y-.736)-.012,.026));
    let table = cnv_dab(p.y-.462,aa*3.);
    let varnish = cnv_fbm2(p*vec2f(7.,124.));
    let refl = cnv_pewter(vec2f(top.x,-top.y),.022);
    let wood = .11+.17*varnish + .26*fluting + .23*(refl.x-.37)*refl.y;
    lum = mix(lum,wood,table);
    lum *= 1.-.81*cnv_gauss(p,vec2f(.023,.365),vec2f(.145,.014));
    let metal = cnv_pewter(top,aa/.423);
    lum = mix(lum,metal.x,metal.y);
    // Oval room fob and the pierced wards of a bit key.
    let k = cnv_rot(p-vec2f(.117,.244),-.227);
    let bow = length(k*vec2f(.68,1.));
    let stem = cnv_sd_box(k+vec2f(.225,0.),vec2f(.138,.011));
    let teeth = cnv_sd_box(k+vec2f(.313,.023),vec2f(.032,.021));
    let bit = max(teeth,min(.006-abs(k.x+.322),-.025-k.y));
    let key = min(stem,bit);
    let dark = max(cnv_dab(bow-.087,.012),cnv_dab(key-.009,.012));
    lum *= 1.-.81*dark;
    lum = mix(lum,.29+.52*cnv_dab(abs(k.y-.004)-.004,aa),cnv_dab(key,aa));
    let gold = .45+.36*smoothstep(.087,-.087,k.x)+.18*cnv_dab(abs(bow-.071)-.003,aa);
    lum = mix(lum,gold,cnv_dab(bow-.081,aa));
    let bevel = cnv_dab(abs(bow-.078)-.003,aa);
    lum = mix(lum,.38+.49*step(0.,k.y),bevel);
    return mix(lum,.043,cnv_number(k/.038,aa/.038));
}

fn cnv_photo(q: vec2f, subject: u32, aa: f32) -> f32 {
    let p = q-vec2f(.5,0.);
    switch subject {
        case 10u: { return cnv_avenue(p*vec2f(1.556,1.),true,aa); }
        case 11u: { return cnv_locomotive(p*vec2f(.696,1.),aa); }
        case 15u: { return cnv_colonnade(p*vec2f(2.769,1.),aa); }
        case 16u: { return cnv_snow_print(p*vec2f(1.5,1.),aa); }
        default: { return cnv_key_print(p*vec2f(.692,1.),aa); }
    }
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

    var oil = OilSample(vec3f(0.), 0., vec2f(1., 0.));
    if !is_paper {
        let drag_fade = (1. - smoothstep(.0024, .010, pixel)) * select(1., .22, kind == 1u);
        let drag = (vec2f(fibres(m * vec2f(64., 22.)), fibres(m * vec2f(24., 70.))) - .5) * .0032 * drag_fade;
        let q = clamp(q_raw + drag, vec2f(.001), vec2f(.999));
        switch kind {
            case 0u: { oil = cnv_lake(q, soft); }
            case 1u: { oil = cnv_portrait(q, pixel, v.p.x < 0.); }
            case 5u: { oil = cnv_clipper(q, soft); }
            default: { oil = cnv_larder(q, soft); }
        }
    }

    if is_paper {
        var col: vec3f;
        if is_photo {
            let lum = cnv_photo(q_raw,subject,soft);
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

    // Ultra-fine dense hairline craquelure (only within ~1 m, never dark cracks across dark grounds!).
    let crack = cnv_craquelure(m, pixel, f32(subject) * 1.37);
    let lum_vis = saturate(dot(col, vec3f(.35, .52, .13)) * 2.2);
    if crack.x > 0. || dot(crack.yz, crack.yz) > 0. {
        col *= 1. - .10 * crack.x * smoothstep(.14, .48, lum_vis) * (.35 + .65 * imp_l);
        slope += crack.yz * (.006 + .022 * imp_l);
    }

    let smoke = cnv_fbm2(q_raw * 3.2 + vec2f(f32(subject) * 1.7, 2.3));
    let is_port = kind == 1u;
    let vig = 1. - select(.34, .14, is_port) * smoothstep(select(.52, .48, is_port), select(1.06, 1.02, is_port), length((q_raw - .5) * 1.40));
    let soot = 1. - select(.15, .08, is_port) * smoothstep(.62, 1., q_raw.y) * (.55 + .45 * smoke);
    let rab_m = min(min(m.x, dims.x - m.x), min(m.y, dims.y - m.y));
    let rab_sh = (.54 + .46 * smoothstep(0., .016, rab_m)) * (.72 + .28 * smoothstep(0., .026, dims.y - m.y));
    // Yellowed aged dammar varnish tint + darker aged corners.
    let var_amt = select(.28 + .24 * smoke, .12 + .10 * smoke, is_port);
    col = col * mix(vec3f(1.), vec3f(.95, .83, .60), var_amt) * vig * soot * rab_sh;

    let paint_n = normalize(face_n + tang * slope.x + bitang * slope.y);
    let rough = clamp(.48 - .18 * imp_l + .05 * (smoke - .5) + .08 * crack.x, .26, .54);

    // Yellowed dammar varnish sheen catching the room & nearby wall sconces at grazing angles!
    let graze = pow5(ndv);
    let var_tint = vec3f(1., .84, .54);
    var sheen = gallery_light(reflect(-view, paint_n), .34) * var_tint * (.08 + .92 * f.weather.x)
              * (.010 + .16 * graze) * (1. - .35 * crack.x);
    if is_port {
        // Warm overhead hotel picture-wash illumination calibrated to ballroom wall exposure
        // (lit face L* 60-70, warm umber halo L* 18-28, crisp collar & cream pearls; vanishes in blackout).
        let beam_x = exp(-1.25 * cnv_sq(q_raw.x - .48));
        let beam_y = smoothstep(-.14, .56, q_raw.y) * (1. - .18 * smoothstep(.84, 1.0, q_raw.y));
        let wash = (.38 + .62 * beam_x * beam_y) * (.04 + .96 * f.weather.x);
        let imp_catch = .88 + .16 * saturate(dot(paint_n, normalize(face_n * .82 + bitang * .52 - tang * .18)));
        let wall_gain = select(.215, .198, v.p.x < 0.);
        sheen += col * vec3f(1.06, .88, .66) * (wall_gain * wash * imp_catch);
    }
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
