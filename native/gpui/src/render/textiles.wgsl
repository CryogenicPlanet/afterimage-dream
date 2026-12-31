// Grand hotel Axminster wool runner & suite rugs, bound-edge marble contact
// shadow, and heavyweight pleated silk-velvet arch curtains.
struct TextileSurface {
    pigment: vec3f,
    n: vec3f,
    rough: f32,
    metal: f32,
    sheen: vec3f,
    shade: f32,
}

fn axm_hash2(p: vec2f) -> vec2f {
    return vec2f(grain(p), grain(p + vec2f(37.17, 91.43)));
}

// Analytically filtered stroke and fill so woven motifs never alias at distance.
fn axm_stroke(d: f32, half_w: f32, aa: f32) -> f32 {
    let fw = max(aa, .00045);
    let cover = 1. - smoothstep(max(0., half_w - fw), half_w + fw, abs(d));
    return cover * min(1., half_w / max(half_w, fw * .72));
}

fn axm_fill(d: f32, aa: f32) -> f32 {
    let fw = max(aa, .00045);
    return 1. - smoothstep(-fw, fw, d);
}

// Scalloped lotus-palmette motif for borders and field compartments.
// Returns (outer_body, mid_petals, inner_heart, outline_gold).
fn axm_palmette(p: vec2f, aa: f32) -> vec4f {
    let r = length(p);
    if r > 1.11 + aa { return vec4f(0.); }
    let a = atan2(p.x, select(p.y, 1e-5, abs(p.x) + abs(p.y) < 1e-5));
    let lobes = cos(6. * a) * .11 + cos(12. * a) * .028;
    let crown = .74 + .12 * sin(a) * sin(a) + .08 * cos(a) + lobes;
    let outer_d = r - crown;
    let outer = axm_fill(outer_d, aa);
    let mid_r = .45 + .075 * cos(6. * a) + .05 * cos(a);
    let mid_d = r - mid_r;
    let mid = axm_fill(mid_d, aa);
    let heart_d = r - (.19 + .035 * cos(4. * a));
    let heart = axm_fill(heart_d, aa);
    let edge_gold = max(
        axm_stroke(outer_d, .024, aa),
        max(axm_stroke(mid_d, .018, aa), axm_stroke(heart_d, .020, aa))
    );
    return vec4f(outer, mid, heart, edge_gold);
}

// 8-petal heraldic rosette for alternating border blooms and field accents.
// Returns (outer_petals, inner_core, outline_gold, stamen_ivory).
fn axm_rosette(p: vec2f, aa: f32) -> vec4f {
    let r = length(p);
    if r > .85 + aa { return vec4f(0.); }
    let a = atan2(p.x, select(p.y, 1e-5, abs(p.x) + abs(p.y) < 1e-5));
    let w8 = cos(8. * a);
    let outer_d = r - (.68 + .13 * w8);
    let inner_d = r - (.31 + .05 * cos(4. * a));
    let core_d = r - .12;
    let outer = axm_fill(outer_d, aa);
    let inner = axm_fill(inner_d, aa);
    let gold = max(axm_stroke(outer_d, .026, aa), axm_stroke(inner_d, .022, aa));
    let ivory = axm_fill(core_d, aa);
    return vec4f(outer, inner, gold, ivory);
}

// Woven Axminster drawing: multi-band ink-blue & old-gold border plus three
// harmonic scales across the figured field so every distance reads cleanly.
fn axm_pattern(
    q: vec2f,
    ratio: f32,
    aisle: bool,
    aa_q: f32,
    base_tint: vec3f,
    wear_fade: f32,
) -> vec4f {
    let a = abs(q);
    let edge_x = 1. - a.x;
    let edge_y = ratio - a.y;
    let d = min(edge_x, edge_y);
    let along_y = edge_x <= edge_y;
    let braid = select(q.x, q.y, along_y);
    let mitre_diff = abs(edge_x - edge_y);

    // Antique Axminster wool dye palette (linear RGB). Restrained chroma sits
    // back under warm chandeliers while keeping clean claret-crimson hue (B > G
    // in the deep reds prevents warm tungsten from pushing the wool brown).
    // Ink-blue wool sits at ~0.035-0.046 albedo so borders and dark suite rugs
    // stay richly readable instead of collapsing into black holes.
    let def_runner = vec3f(.242, .024, .029);
    let base_luma = max(.012, dot(base_tint, vec3f(.2126, .7152, .0722)));
    var ground_red = vec3f(.102, .0135, .0180);
    var deep_maroon = vec3f(.050, .0068, .0125);
    var madder_red = vec3f(.148, .024, .021);
    var rose_red = vec3f(.125, .028, .036);
    var ink = vec3f(.024, .034, .058);
    var old_gold = vec3f(.205, .126, .048);
    var ivory = vec3f(.215, .168, .115);
    var border_ground = ink;

    if aisle {
        let delta_dye = length(base_tint - def_runner);
        if delta_dye > .08 {
            let norm_tint = clamp(base_tint / max(base_luma, .04), vec3f(.25), vec3f(2.4));
            ground_red = norm_tint * .044;
            deep_maroon = ground_red * .52;
            madder_red = ground_red * 1.48 + vec3f(.016, .007, .004);
            rose_red = mix(ground_red * 1.25, vec3f(.078, .052, .054), .30);
        }
    } else {
        // Dark suite rugs (14-suites): readable ink-blue wool ground (~0.046 albedo)
        // with bold old-gold and wine figures that hold crisply at 5 m.
        let ink_field = vec3f(.030, .044, .078);
        let warm_override = smoothstep(.10, .24, base_tint.r - base_tint.b);
        ground_red = mix(ink_field, clamp(base_tint * .9 + vec3f(.02), vec3f(.03), vec3f(.14)), warm_override * .65);
        deep_maroon = vec3f(.074, .015, .024);
        madder_red = vec3f(.165, .028, .036);
        rose_red = vec3f(.185, .056, .056);
        old_gold = vec3f(.265, .172, .068);
        ivory = vec3f(.275, .222, .152);
        ink = vec3f(.022, .032, .056);
        border_ground = mix(vec3f(.074, .015, .024), ink, warm_override);
    }

    let motif_contrast = 1. - .15 * wear_fade;
    let bold = select(1.42, 1., aisle);
    var col = ground_red;
    var gilt = 0.;

    if d < .228 {
        // ---- MULTI-BAND WOVEN BORDER ----
        if d < .024 {
            col = mix(ink, deep_maroon, .45);
            let stitch = axm_stroke(d - .020, .0032 * bold, aa_q);
            col = mix(col, old_gold * .88, stitch * .78);
            gilt = max(gilt, stitch * .55);
        } else if d < .066 {
            col = deep_maroon;
            let mid_d = d - .045;
            let cell_u = fract(braid * 9.5 + .5) - .5;
            let cell_v = mid_d / .015;
            let diamond = abs(cell_u) * 1.55 + abs(cell_v) - .58;
            let leaf_fill = axm_fill(diamond, aa_q * 18.);
            let leaf_ring = axm_stroke(diamond, .16 * bold, aa_q * 18.);
            let bead = axm_fill(length(vec2f(cell_u, cell_v * .85)) - .20, aa_q * 18.);
            let zig = axm_stroke(mid_d - .0075 * sin(braid * 59.69), .0026 * bold, aa_q);
            col = mix(col, madder_red, leaf_fill * .78);
            col = mix(col, old_gold, max(leaf_ring * .84, zig * .74));
            col = mix(col, ivory, bead * .72);
            gilt = max(gilt, max(leaf_ring * .62, zig * .52));
        } else if d < .180 {
            col = border_ground;
            let bd = d - .123;
            let vine_wave = .024 * sin(braid * 11.781);
            let vine_d = bd - vine_wave;
            let vine_stem = axm_stroke(vine_d, .0050 * bold, aa_q);
            let counter_stem = axm_stroke(bd + vine_wave * .88, .0030 * bold, aa_q);
            let leaf_phase = fract(braid * 3.75 + .25) - .5;
            let tendril_p = vec2f(leaf_phase * .267, bd - .016 * cos(braid * 23.562));
            let tendril = axm_stroke(length(tendril_p * vec2f(1.2, 2.2)) - .022, .0040 * bold, aa_q);

            let slot_id = floor(braid * 3.75 + .5);
            let slot_u = fract(braid * 3.75 + .5) - .5;
            let parity = slot_id - 2. * floor(slot_id * .5);
            let flip_v = select(-1., 1., parity > .5);
            let bloom_p = vec2f(slot_u * 2.55, (bd - .012 * flip_v) * 23.5);
            let bloom_aa = aa_q * 23.5;

            if parity > .5 {
                let pal = axm_palmette(vec2f(bloom_p.x, bloom_p.y * flip_v), bloom_aa);
                col = mix(col, select(ink, deep_maroon * 1.25, aisle), pal.x);
                col = mix(col, madder_red, pal.y * .94);
                col = mix(col, rose_red, pal.z * .90);
                col = mix(col, old_gold, pal.w * .90);
                let dot_c = axm_fill(length(bloom_p) - .13, bloom_aa);
                col = mix(col, ivory, dot_c * .84);
                gilt = max(gilt, pal.w * .74);
            } else {
                let ros = axm_rosette(bloom_p * 1.05, bloom_aa);
                col = mix(col, madder_red, ros.x * .95);
                col = mix(col, rose_red, ros.y * .92);
                col = mix(col, old_gold, ros.z * .90);
                col = mix(col, ivory, ros.w * .85);
                gilt = max(gilt, ros.z * .76);
            }
            let scroll_gold = max(vine_stem, max(counter_stem * .72, tendril * .78));
            col = mix(col, old_gold, scroll_gold * .88);
            gilt = max(gilt, scroll_gold * .66);

            if mitre_diff < .075 && d > .066 && d < .180 {
                let cp = vec2f(edge_x - .123, edge_y - .123) * 19.5;
                let cr = axm_rosette(cp, aa_q * 19.5);
                let corner_mask = 1. - smoothstep(.045, .075, mitre_diff);
                var ccol = mix(border_ground, madder_red, cr.x);
                ccol = mix(ccol, rose_red, cr.y);
                ccol = mix(ccol, old_gold, cr.z * .95);
                ccol = mix(ccol, ivory, cr.w * .90);
                col = mix(col, ccol, corner_mask);
                gilt = max(gilt, cr.z * corner_mask * .84);
            }
        } else {
            col = mix(ground_red, deep_maroon, .55);
            let mid_d = d - .203;
            let cell_u = fract(braid * 11. + .5) - .5;
            let reel = axm_fill(length(vec2f(cell_u * 1.45, mid_d * 52.)) - .48, aa_q * 52.);
            let fret = axm_stroke(mid_d - .0065 * cos(braid * 69.115), .0028 * bold, aa_q);
            col = mix(col, ink, reel * .75);
            col = mix(col, old_gold, max(fret * .88, axm_fill(length(vec2f(cell_u * 1.45, mid_d * 52.)) - .24, aa_q * 52.) * .92));
            gilt = max(gilt, fret * .64);
        }

        let ink_rails = max(
            max(axm_stroke(d - .025, .0036, aa_q), axm_stroke(d - .066, .0045, aa_q)),
            max(axm_stroke(d - .180, .0045, aa_q), axm_stroke(d - .224, .0042, aa_q))
        );
        let gold_rails = max(
            max(axm_stroke(d - .030, .0032 * bold, aa_q), axm_stroke(d - .060, .0032 * bold, aa_q)),
            max(axm_stroke(d - .186, .0032 * bold, aa_q), axm_stroke(d - .218, .0036 * bold, aa_q))
        );
        let ivory_pins = max(axm_stroke(d - .072, .0020 * bold, aa_q), axm_stroke(d - .174, .0020 * bold, aa_q));
        col = mix(col, ink, ink_rails * .90);
        col = mix(col, old_gold, gold_rails * .90);
        col = mix(col, ivory, ivory_pins * .76);
        gilt = max(gilt, gold_rails * .82);
    } else {
        // ---- RICH FIGURED INTERIOR FIELD ----
        if d < .265 {
            let tooth = .230 + .018 * (.5 + .5 * cos(braid * 37.7));
            let fringe = axm_fill(d - tooth, aa_q);
            let fringe_g = axm_stroke(d - tooth, .0028, aa_q);
            col = mix(col, deep_maroon, fringe * .75);
            col = mix(col, ink, axm_stroke(d - tooth - .004, .0024, aa_q) * .76);
            col = mix(col, old_gold, fringe_g * .74);
            gilt = max(gilt, fringe_g * .52);
        }

        // Continuous all-over ogival damask trellis & staggered woven floral sprigs.
        let t_scale = vec2f(4.2, 4.2);
        let g = q * t_scale;
        let t_aa = aa_q * 4.2;
        let og_a = cos(3.14159265 * (g.x + .26 * sin(3.14159265 * g.y)));
        let og_b = cos(3.14159265 * (g.y + .26 * sin(3.14159265 * g.x)));
        let trellis_band = abs(og_a * og_b);
        let rib_dark = axm_stroke(trellis_band - .34, .092 * bold, t_aa * 1.4);
        let rib_ink = axm_stroke(trellis_band - .34, .034 * bold, t_aa * 1.4);
        let rib_gold = axm_stroke(trellis_band - .25, .026 * bold, t_aa * 1.4);
        let damask_tone = smoothstep(.18, .68, abs(sin(3.14159265 * g.x) * sin(3.14159265 * g.y)));
        col = mix(col, select(ground_red * 1.28, deep_maroon, aisle), .34 * damask_tone * motif_contrast);
        col = mix(col, deep_maroon * .95, rib_dark * .60 * motif_contrast);
        col = mix(col, ink, rib_ink * select(.26, .40, aisle) * motif_contrast);
        col = mix(col, old_gold * select(1., .86, aisle), rib_gold * select(.84, .36, aisle) * motif_contrast);
        gilt = max(gilt, rib_gold * select(.60, .26, aisle));

        let row = floor(g.y + .5);
        let stagger = .5 * (row - 2. * floor(row * .5));
        let cell_id = vec2f(floor(g.x + stagger), row);
        let cell_p = vec2f(fract(g.x + stagger) - .5, fract(g.y + .5) - .5);
        let sprig_parity = abs(cell_id.x + cell_id.y - 2. * floor(.5 * (cell_id.x + cell_id.y)));
        let sprig_gold_w = select(.88, .44, aisle);
        if sprig_parity > .5 {
            let sp = axm_palmette(cell_p * 2.45, t_aa * 2.45);
            col = mix(col, deep_maroon, sp.x * .62 * motif_contrast);
            col = mix(col, madder_red, sp.y * select(.92, .74, aisle) * motif_contrast);
            col = mix(col, rose_red, sp.z * select(.88, .68, aisle) * motif_contrast);
            col = mix(col, old_gold * .94, sp.w * sprig_gold_w * motif_contrast);
            gilt = max(gilt, sp.w * select(.64, .32, aisle));
        } else {
            let sr = axm_rosette(cell_p * 2.65, t_aa * 2.65);
            col = mix(col, madder_red * .94, sr.x * select(.88, .64, aisle) * motif_contrast);
            col = mix(col, rose_red, sr.y * select(.86, .66, aisle) * motif_contrast);
            col = mix(col, ink, axm_stroke(length(cell_p * 2.65) - .68, .045, t_aa * 2.65) * .38 * motif_contrast);
            col = mix(col, old_gold * .92, sr.z * sprig_gold_w * motif_contrast);
            col = mix(col, ivory * .94, sr.w * select(.80, .44, aisle) * motif_contrast);
            gilt = max(gilt, sr.z * select(.66, .34, aisle));
        }

        // Repeating grand scalloped medallions, pointed Persian diamond pendants,
        // and side demi-medallion brackets anchoring the ballroom aisle.
        let repeat_y = 1.18;
        let cy = select(q.y, fract(q.y / repeat_y + .5) * repeat_y - .5 * repeat_y, aisle);
        let mp = vec2f(q.x / .53, cy / .45);
        let m_aa = aa_q * 2.15;
        let mr = length(mp);
        if mr < .98 + m_aa {
            let ma = atan2(mp.x, select(mp.y, 1e-5, abs(mp.x) + abs(mp.y) < 1e-5));
            let scallop = .78 + .095 * cos(8. * ma) + .034 * cos(16. * ma) + .065 * cos(2. * ma);
            let outer_md = mr - scallop;
            let in_med = axm_fill(outer_md, m_aa);
            if in_med > .001 {
                let well_md = mr - (scallop - .062);
                let star_md = mr - (.47 + .095 * pow(abs(cos(4. * ma)), 2.2) + .03 * cos(8. * ma));
                let inner_lotus_md = mr - (.31 + .042 * cos(16. * ma));
                let core_md = mr - (.19 + .028 * cos(8. * ma));
                let jewel_md = mr - .085;
                var mcol = mix(col, ink, in_med * .84);
                let in_well = axm_fill(well_md, m_aa);
                mcol = mix(mcol, deep_maroon * .96, in_well);
                // 8 radiating woven arabesque leaves + fine dotted filigree inside the well.
                let ray_leaf = axm_fill(abs(sin(4. * ma)) * mr - .082 - .048 * sin(mr * 9.), m_aa * 1.4)
                    * in_well * (1. - axm_fill(star_md, m_aa));
                let lacy_ring = axm_stroke(mr - (scallop - .135), .012, m_aa)
                    * (.5 + .5 * cos(24. * ma)) * in_well;
                mcol = mix(mcol, madder_red * .90, ray_leaf * .80);
                mcol = mix(mcol, old_gold * .90, lacy_ring * .65);
                let in_star = axm_fill(star_md, m_aa);
                mcol = mix(mcol, madder_red, in_star * .94);
                let petal_rib = axm_stroke(sin(8. * ma) * mr, .014, m_aa) * in_star;
                mcol = mix(mcol, deep_maroon, petal_rib * .55);
                mcol = mix(mcol, rose_red, axm_fill(inner_lotus_md, m_aa) * .72);
                let in_core = axm_fill(core_md, m_aa);
                mcol = mix(mcol, ink, in_core * .84);
                mcol = mix(mcol, rose_red, axm_fill(core_md + .032, m_aa) * .92);
                mcol = mix(mcol, ivory, axm_fill(jewel_md, m_aa) * .78);

                // Finer, heirloom-weight woven gold outlines.
                let med_gold = max(
                    max(axm_stroke(outer_md, .014 * bold, m_aa), axm_stroke(well_md, .013 * bold, m_aa)),
                    max(axm_stroke(star_md, .015 * bold, m_aa), max(axm_stroke(core_md, .015 * bold, m_aa), axm_stroke(jewel_md, .014 * bold, m_aa)))
                );
                let med_ivory = axm_stroke(outer_md - .026, .008 * bold, m_aa);
                mcol = mix(mcol, old_gold, med_gold * select(.94, .80, aisle));
                mcol = mix(mcol, ivory, med_ivory * .48);
                col = mix(col, mcol, in_med * motif_contrast);
                gilt = max(gilt, med_gold * in_med * .72);
            }
        }

        // Graceful pointed Persian diamond-lotus finial linking successive medallions.
        let pp = vec2f(q.x / .145, (abs(cy) - .468) / .115);
        let pd_base = abs(pp.x) * 1.12 + abs(pp.y) * .88;
        if pd_base < .70 + aa_q * 7.5 {
            let pa = atan2(pp.x, select(pp.y, 1e-5, abs(pp.x) + abs(pp.y) < 1e-5));
            let pd = pd_base - .64 - .055 * cos(4. * pa);
            let in_pend = axm_fill(pd, aa_q * 7.5);
            if in_pend > .001 {
                var pcol = mix(deep_maroon, ink, .48);
                pcol = mix(pcol, madder_red, axm_fill(pd + .18, aa_q * 7.5) * .90);
                pcol = mix(pcol, rose_red, axm_fill(pd + .38, aa_q * 7.5) * .85);
                let pg = max(axm_stroke(pd, .036 * bold, aa_q * 7.5), axm_stroke(pd + .18, .024 * bold, aa_q * 7.5));
                pcol = mix(pcol, old_gold, pg * .82);
                col = mix(col, pcol, in_pend * motif_contrast);
                gilt = max(gilt, pg * in_pend * .62);
            }
        }

        // Side demi-medallion brackets emerging from the inner border between medallions.
        if a.x <= .775 {
            let cy2 = select(q.y, fract(q.y / repeat_y) * repeat_y - .5 * repeat_y, aisle);
            let sp_pos = vec2f((.775 - a.x) / .24, cy2 / .34);
            let sr_len = length(sp_pos);
            if sr_len < .87 + aa_q * 4.2 {
                let sa = atan2(sp_pos.x, select(sp_pos.y, 1e-5, abs(sp_pos.x) + abs(sp_pos.y) < 1e-5));
                let sd = sr_len - (.76 + .10 * cos(8. * sa));
                let in_side = axm_fill(sd, aa_q * 4.2);
                if in_side > .001 {
                    var scol = mix(deep_maroon, ink, .44);
                    scol = mix(scol, madder_red, axm_fill(sd + .22, aa_q * 4.2) * .86);
                    scol = mix(scol, rose_red, axm_fill(sd + .44, aa_q * 4.2) * .84);
                    let sg = max(axm_stroke(sd, .030 * bold, aa_q * 4.2), axm_stroke(sd + .22, .024 * bold, aa_q * 4.2));
                    scol = mix(scol, old_gold, sg * .82);
                    col = mix(col, scol, in_side * motif_contrast);
                    gilt = max(gilt, sg * in_side * .60);
                }
            }
        }

        // Bold wine & old-gold corner spandrels on suite rugs so corners hold at 5 m.
        if !aisle {
            let corner_p = (a - vec2f(.775, ratio - .225)) * 2.35;
            if length(corner_p) < 1.18 {
                let cp_r = axm_rosette(corner_p, aa_q * 2.35);
                col = mix(col, deep_maroon, cp_r.x * .88);
                col = mix(col, madder_red, cp_r.y * .94);
                col = mix(col, old_gold, cp_r.z * .95);
                col = mix(col, ivory, cp_r.w * .88);
                gilt = max(gilt, cp_r.z * .78);
            }
        }
    }

    return vec4f(max(col, vec3f(.003)), saturate(gilt));
}

// Gentle macro undulation of a heavy 17m woven wool runner laid over marble.
// Returns (dh/dx, dh/dz, height_m).
fn axm_undulation(p: vec2f, edge_m: f32) -> vec3f {
    let ph1 = p.x * 1.72 + p.y * .86 + .45;
    let ph2 = p.x * .74 - p.y * 1.42 + 2.15;
    let ph3 = p.y * 2.55 + .42 * sin(p.x * 1.25);
    let edge_env = exp(-max(edge_m, 0.) * 4.2);
    let ph_e = p.y * 3.9 + p.x * 1.4;
    let h = .0019 * sin(ph1) + .0014 * sin(ph2) + .0009 * sin(ph3) + .0024 * edge_env * sin(ph_e);
    let gx = .0019 * 1.72 * cos(ph1) + .0014 * .74 * cos(ph2)
        + .0009 * cos(ph3) * (.42 * 1.25 * cos(p.x * 1.25))
        + .0024 * edge_env * 1.4 * cos(ph_e);
    let gz = .0019 * .86 * cos(ph1) - .0014 * 1.42 * cos(ph2)
        + .0009 * 2.55 * cos(ph3)
        + .0024 * edge_env * 3.9 * cos(ph_e);
    return vec3f(gx * 8.5, gz * 8.5, h);
}

// Single tuft dome height in [0, 1] with natural yarn jitter and 2-ply split.
fn axm_tuft_height(tuft_coord: vec2f, lay: vec2f) -> vec4f {
    let tid = floor(tuft_coord);
    let tf = fract(tuft_coord) - .5;
    let j = axm_hash2(tid);
    let j2 = axm_hash2(tid + vec2f(17.3, 63.9));
    let center = (j - .5) * .20 + lay * .13;
    let d = tf - center;
    let twist_a = j2.x * 6.2831853;
    let cs = vec2f(cos(twist_a), sin(twist_a));
    let rot_d = vec2f(dot(d, cs), dot(d, vec2f(-cs.y, cs.x)));
    let ply_a = length((rot_d - vec2f(.08, 0.)) * vec2f(1.15, 1.38));
    let ply_b = length((rot_d + vec2f(.08, 0.)) * vec2f(1.15, 1.38));
    let r = min(ply_a, ply_b);
    let peak = .72 + .28 * j2.y;
    let h = saturate(1. - smoothstep(.16, .54, r)) * peak;
    let grad = d * (1. - smoothstep(.10, .56, r));
    return vec4f(h, grad.x, grad.y, j.x - .5);
}

// Full Axminster cut-pile wool carpet shader (ballroom runner id==8, suite rug id==7).
fn axminster_carpet(v: Varying, raw_base: vec3f, face: vec3f, aisle: bool, pixel: f32) -> TextileSurface {
    let p = v.p.xz;
    let view = normalize(f.eye_time.xyz - v.p);
    let ratio = select(1.5, 17. / 4.75, aisle);
    let q = (v.uv - .5) * vec2f(2., 2. * ratio);
    let half_w = select(1.55, 2.375, aisle);
    let edge_q = min(1. - abs(q.x), ratio - abs(q.y));
    let edge_m = edge_q * half_w;

    // 1. Smooth C1 macro fields (avoid sharp plaster-texture blotches).
    let macro_swirl_a = fibres(p * .34 + vec2f(2.7, 5.1));
    let macro_swirl_b = fibres(p * .72 + vec2f(9.3, 1.4));
    let meso = fibres(p * 3.1 + vec2f(4.2, 7.8));

    // 2. Wear down the middle of the ballroom aisle (soft organic corridor).
    var wear = 0.;
    if aisle {
        let sway = .28 * (macro_swirl_a - .5) + .12 * (macro_swirl_b - .5);
        let corridor = 1. - smoothstep(.15, 1.34, abs(p.x + sway));
        let ends = smoothstep(8.6, 5.2, abs(p.y - .5));
        let dance_hub = exp(-.15 * dot(p - vec2f(0., .8), p - vec2f(0., .8)));
        wear = saturate((corridor * .80 + dance_hub * .42) * ends * (.70 + .45 * macro_swirl_b));
    } else {
        wear = saturate((1. - smoothstep(.2, 1.25, length(v.local.xz))) * .32 * macro_swirl_b);
    }

    // 3. Broad silky cut-pile direction: alternating ~0.62m vacuum passes along Z,
    //    broad walked-on traffic tracking down the centre, and soft pressed footprints.
    let vac_x = p.x + .075 * sin(p.y * .46 + .3) + .035 * sin(p.y * 1.15);
    let pass_wave = sin(vac_x * 5.05 + .25 * sin(p.y * .78));
    let vac_sign = smoothstep(-.46, .46, pass_wave) * 2. - 1.;
    let vac_ang = .22 * sin(p.y * .42 + vac_x * .62) + .24 * sin(p.y * 1.05 + .75 * vac_x) * (1. - smoothstep(.2, 1., abs(pass_wave)));
    var lay = vec2f(sin(vac_ang), vac_sign * cos(vac_ang));

    // Broad smooth traffic-lane pooling (never harsh dark puddles).
    let pool_ang = 2.65 * (macro_swirl_a - .5) + 1.15 * (macro_swirl_b - .5);
    let walked_lay = vec2f(sin(pool_ang), cos(pool_ang));
    let disturb = saturate(.18 + .66 * wear);
    lay = mix(lay, walked_lay, disturb);
    var print_press = 0.;

    // Soft pressed-nap shoe footprints along walked lanes (read via sheen/nap, never ink stamps).
    if aisle && pixel < .030 && abs(p.x) < 1.55 {
        let print_fade = 1. - smoothstep(.012, .030, pixel);
        for (var i = 0; i < 4; i++) {
            let fi = f32(i);
            let way = select(-1., 1., (i & 1) == 0);
            let lane_x = select(-.72, .68, i >= 2) * way + .24 * (fi - 1.5);
            if abs(p.x - lane_x) > .45 { continue; }
            let stride = .68 + .07 * fi;
            let meander = .16 * sin(p.y * (.52 + .11 * fi) + fi * 1.9);
            let walk_x = (p.x - lane_x - meander) * way;
            if abs(walk_x) > .26 { continue; }
            let walk = vec2f(walk_x, (p.y + fi * .37) * way / stride);
            let step_n = floor(walk.y);
            let foot = step_n - 2. * floor(step_n * .5);
            let seed_s = grain(vec2f(step_n + 11.3 * fi, fi + 3.1));
            if seed_s > .28 {
                let splay = (2. * foot - 1.) * .15;
                let qf = vec2f(walk.x + .105 * (2. * foot - 1.), (walk.y - step_n - .5) * stride);
                let cs = vec2f(cos(splay), sin(splay));
                let rf = vec2f(qf.x * cs.x - qf.y * cs.y, qf.x * cs.y + qf.y * cs.x);
                let sole = length(rf / vec2f(.050, .086) - vec2f(0., .52));
                let heel = length(rf / vec2f(.035, .042) + vec2f(0., 2.05));
                let print_m = (1. - smoothstep(.60, 1.14, min(sole, heel))) * print_fade;
                let step_dir = vec2f(sin(splay) * way, cos(splay) * way);
                lay = mix(lay, step_dir, .82 * print_m);
                print_press = max(print_press, print_m);
            }
        }
    }
    // Where somebody has just walked, the nap lies the way they went.
    let tread = trodden(v.p, pixel);
    let fresh = (1. - smoothstep(-.008, .010, tread.edge)) * exp(-tread.age / 45.);
    lay = mix(lay, tread.toes, .9 * fresh);
    print_press = max(print_press, fresh);
    lay = lay * inverseSqrt(max(1e-6, dot(lay, lay)));

    // 4. Discrete Axminster wool tuft grid (248 warp x 216 weft tufts per metre).
    let tuft_freq = vec2f(248., 216.);
    let world_m = v.uv * vec2f(select(3.1, 4.75, aisle), select(4.65, 17.0, aisle));
    let tuft_coord = world_m * tuft_freq;
    let close_tuft = 1. - smoothstep(.0016, .0095, pixel);
    let close_snap = 1. - smoothstep(.0010, .0048, pixel);
    let snapped_uv = (floor(tuft_coord) + .5) / (tuft_freq * vec2f(select(3.1, 4.75, aisle), select(4.65, 17.0, aisle)));
    let q_tuft = (snapped_uv - .5) * vec2f(2., 2. * ratio);
    let q_eval = mix(q, q_tuft, .84 * close_snap);
    let aa_q = max(pixel / half_w, .00045);

    let pat = axm_pattern(q_eval, ratio, aisle, aa_q, raw_base, wear);
    var col = pat.rgb;
    let gilt = pat.a;

    // 5. Wool dye-lot variation, subtle warp/weft barré, and clean centre wear.
    let dye_lot = .94 + .12 * fibres(vec2f(world_m.y * 2.6, 3.7 + macro_swirl_a * .5));
    let weft_bar = .975 + .05 * cos(world_m.y * 42.) * (1. - smoothstep(.018, .06, pixel));
    col *= dye_lot * weft_bar * (.92 + .16 * meso);

    let luma = dot(col, vec3f(.2126, .7152, .0722));
    let dusty_wool = vec3f(luma) * vec3f(1.10, .92, .90) + vec3f(.0042, .0024, .0026);
    col = mix(col, dusty_wool, .17 * wear);
    col *= 1. - .48 * wet_print(tread, v.p, pixel);

    // 6. Broad silky cut-pile shading (with-nap lighter / against-nap deeper).
    let view_xz = view.xz * inverseSqrt(max(1e-6, dot(view.xz, view.xz)));
    let view_lay = dot(view_xz, lay);
    let nap_strength = mix(.22, .16, wear) + .09 * print_press;
    let nap_shade = 1. + nap_strength * view_lay + .04 * (view_lay * view_lay - .5);
    col *= nap_shade;
    col = mix(col, col * vec3f(1.06, 1.04, 1.07) + vec3f(.0040, .0024, .0028), saturate(view_lay) * .16);

    // 7. Dominant raking lamp direction (volume + fire) for tuft self-shadowing & sheen.
    let lookup = volume_uv(v.p + .14 * face);
    let vol_lamp = energy(lookup);
    let vol_beam = textureSampleLevel(direct, tiles, lookup, 0.);
    let vol_dir = vol_beam.xyz * 2. - 1.;
    var dom_light_dir = normalize(vol_dir + vec3f(-.18, .35, .12));
    var dom_rake_weight = saturate(length(vol_dir) * 1.3);
    if f.fire.w > .02 {
        let fd = (f.fire.xyz + vec3f(0., .22, 0.)) - v.p;
        let fd2 = dot(fd, fd);
        if fd2 < 24. {
            let f_w = f.fire.w / (.4 + fd2);
            let f_dir = fd * inverseSqrt(max(1e-5, fd2));
            let mix_f = saturate(f_w * .65);
            dom_light_dir = normalize(mix(dom_light_dir, f_dir, mix_f));
            dom_rake_weight = max(dom_rake_weight, mix_f);
        }
    }
    let lamp_xz = dom_light_dir.xz * inverseSqrt(max(1e-6, dot(dom_light_dir.xz, dom_light_dir.xz)));
    let lamp_rake = saturate(1.15 - dom_light_dir.y * 1.1) * dom_rake_weight;

    // 8. Macro undulation + thick bound-edge bevel + close-up tufts with real self-shadowing.
    let und = axm_undulation(p, edge_m);
    var n = face + vec3f(und.x, 0., und.y) + vec3f(lay.x, 0., lay.y) * (.13 + .06 * print_press);
    let dented = dent(tread, .007, pixel).slope * (.22 * exp(-tread.age / 45.));
    n += vec3f(dented.x, 0., dented.y);
    var shade = 1.;
    var tuft_h = .65;

    if edge_m < .095 {
        let out_dir = select(
            vec2f(0., sign(q.y)),
            vec2f(sign(q.x), 0.),
            (1. - abs(q.x)) <= (ratio - abs(q.y))
        );
        let roll = 1. - smoothstep(0., .048, edge_m);
        let em = (edge_m - .054) / .012;
        let tuck = exp(-(em * em));
        let along_edge = select(world_m.x, world_m.y, (1. - abs(q.x)) <= (ratio - abs(q.y)));
        let whip = sin(along_edge * 220.) * (1. - smoothstep(.003, .016, pixel)) * roll;
        n += vec3f(out_dir.x, 0., out_dir.y) * (roll * .68 - tuck * .22) + vec3f(out_dir.y, 0., -out_dir.x) * whip * .18;
        col *= (1. - .24 * tuck) * (1. + .10 * whip);
        shade *= 1. - .22 * tuck - .14 * roll * roll;
    }

    if close_tuft > .001 {
        let tf = axm_tuft_height(tuft_coord, lay);
        tuft_h = mix(.65, tf.x * mix(1., .76, wear) * (1. - .22 * print_press), close_tuft);
        // Sample neighbour tuft height toward the lamp for true micro self-shadowing.
        let ahead = axm_tuft_height(tuft_coord + lamp_xz * .44, lay);
        let self_occ = saturate((ahead.x - tf.x) * 2.5);
        let valley_ao = mix(.44, 1.10, tf.x);
        let tuft_self_shadow = 1. - .48 * self_occ * (.35 + .65 * lamp_rake);
        let yarn_jitter = 1. + .24 * tf.w * close_tuft;
        let micro_fuzz = (fibres(world_m * 1150. + vec2f(tf.w * 7.)) - .5) * (1. - smoothstep(.0006, .0028, pixel));
        col *= yarn_jitter * (1. + .22 * micro_fuzz);
        shade *= mix(1., valley_ao * tuft_self_shadow, close_tuft);
        let splay = (axm_hash2(floor(tuft_coord) + vec2f(5.1, 19.7)) - .5) * .32;
        n += vec3f(tf.y * 1.18 + splay.x, 0., tf.z * 1.18 + splay.y) * close_tuft * mix(1., .72, wear);
    }

    // 9. Pressed-in rose petals and fine lint / loose wool threads.
    var rough = mix(.95, .91, wear);
    var metal = 0.;
    if pixel < .014 {
        let debris_fade = 1. - smoothstep(.005, .014, pixel);
        let p_cell_sz = .42;
        let p_grid = p / p_cell_sz;
        let p_id = floor(p_grid);
        let p_h1 = axm_hash2(p_id + vec2f(41.3, 17.9));
        let p_h2 = axm_hash2(p_id + vec2f(83.7, 29.1));
        let aisle_bias = select(.12, .20 * (1. - smoothstep(1.2, 2.3, abs(p.x))), aisle);
        if p_h1.x < aisle_bias && edge_m > .10 {
            let p_pos = (fract(p_grid) - (.22 + .56 * p_h2)) * p_cell_sz;
            let p_ang = p_h1.y * 6.2831853;
            let pcs = vec2f(cos(p_ang), sin(p_ang));
            let lp = vec2f(dot(p_pos, pcs), dot(p_pos, vec2f(-pcs.y, pcs.x)));
            let p_rad = .011 + .009 * fract(p_h1.x * 37.3);
            let np = lp / p_rad;
            let pinch = 1. + .28 * np.y;
            let notch = .14 * exp(-12. * np.x * np.x) * smoothstep(.1, .8, np.y);
            let p_dist = length(vec2f(np.x * pinch, np.y + .18 * np.x * np.x)) - (.82 - notch);
            let p_aa = max(pixel / p_rad, .06);
            let embed = (tuft_h - .55) * .22 * close_tuft;
            let p_mask = (1. - smoothstep(-p_aa, p_aa, p_dist + embed)) * debris_fade;
            let p_ring = (1. - smoothstep(.0, .55, max(0., p_dist))) * (1. - p_mask) * debris_fade;
            shade *= 1. - .34 * p_ring;
            if p_mask > .001 {
                let tone_sel = fract(p_h2.x * 19.7);
                let p_ivory = vec3f(.275, .220, .165);
                let p_blush = vec3f(.245, .112, .115);
                let p_crimson = vec3f(.130, .018, .025);
                var p_col = select(select(p_crimson, p_blush, tone_sel > .32), p_ivory, tone_sel > .68);
                let vein = .84 + .16 * smoothstep(-.6, .5, np.y) - .10 * abs(sin(np.x * 9.));
                p_col *= vein * (.85 + .30 * p_h2.y);
                col = mix(col, p_col, p_mask * .92);
                n = mix(n, normalize(face + vec3f(lp.x, 0., lp.y) * 14.), p_mask * .55);
                rough = mix(rough, .62, p_mask);
            }
        }

        if pixel < .0048 {
            let lint_fade = 1. - smoothstep(.0016, .0048, pixel);
            let l_grid = p / .068;
            let l_id = floor(l_grid);
            let lh1 = axm_hash2(l_id + vec2f(113.1, 7.3));
            let lh2 = axm_hash2(l_id + vec2f(19.7, 211.5));
            if lh1.x < .34 {
                let l_off = (fract(l_grid) - (.2 + .6 * lh2)) * .068;
                let la = lh1.y * 6.2831853;
                let lcs = vec2f(cos(la), sin(la));
                let lq = vec2f(dot(l_off, lcs), dot(l_off, vec2f(-lcs.y, lcs.x)));
                let l_len = .0055 + .0075 * fract(lh1.x * 23.1);
                let curve = .0016 * sin(lq.x / max(l_len, .001) * 3.14159);
                let seg_d = length(vec2f(max(0., abs(lq.x) - l_len), lq.y - curve));
                let lint_w = max(.00065, pixel * .65);
                let lint_m = (1. - smoothstep(lint_w * .4, lint_w * 1.4, seg_d)) * lint_fade * (.55 + .45 * tuft_h);
                let lint_col = mix(vec3f(.21, .185, .155), vec3f(.15, .135, .125), lh2.x);
                col = mix(col, lint_col, lint_m * .68);
            }
        }
    }

    n = n * inverseSqrt(max(1e-6, dot(n, n)));
    // Keep perturbed pile normals in the camera hemisphere so low grazing
    // cameras (0.5 m above the pile) never trigger radiance()'s back-face flip.
    let nv_carpet = dot(n, view);
    if nv_carpet < .08 {
        n = normalize(n + view * (.08 - nv_carpet) + face * .12);
    }

    // 10. Lamps and wall sconces raking across the cut wool pile + subtle gilt glint.
    let facing = saturate(dot(n, view));
    let graze = 1. - facing;
    let power = .05 + .95 * f.weather.x;
    // Keep runner wool sheen crimson-true (never beige mud), while giving dark
    // suite rugs and ink-blue borders enough neutral-warm wool fibre bounce to
    // catch sconces cleanly at grazing angles.
    let dark_area = select(1., 1. - smoothstep(.18, .24, edge_q), aisle);
    let wool_floor = mix(vec3f(.024, .015, .020), vec3f(.062, .058, .068), dark_area);
    let wool_tint = mix(col * 1.65 + wool_floor, vec3f(.17, .11, .105), select(.36, .20, aisle));
    let pile_gain = (.64 + .48 * view_lay) * mix(.62, 1.24, tuft_h);
    var rake_sheen = vec3f(0.);

    let ray_s = traced_light(v.clip);
    var shadow_vis = 1.;
    if ray_s.share > 0. {
        shadow_vis = mix(.22, 1., ray_s.open);
    } else {
        let proj = abs(from_light(v.p).xy);
        let cov = (1. - smoothstep(3.6, 4.4, v.p.y)) * (1. - smoothstep(.92, 1., max(proj.x, proj.y)));
        if cov > 0. {shadow_vis = mix(1., incident(v.p, face, v.clip.xy), cov);}
    }

    // Grazing sconce & room light along the raking reflection direction.
    let graze_dir = normalize(mix(n, reflect(-view, n), .76));
    let graze_band = pow(max(graze, 0.), 2.05) * pile_gain;
    let sconce_gain = mix(.58, 1.05, dark_area);
    if ray_s.share > 0. {
        let sconce_in = received(ray_s.light, graze_dir);
        rake_sheen += sconce_in * wool_tint * graze_band * sconce_gain;
    } else {
        let wall_glint = gallery_light(graze_dir, .55);
        rake_sheen += (vol_lamp.rgb * .70 + wall_glint * .28) * wool_tint * graze_band * (.46 * sconce_gain) * power * shadow_vis;
    }

    let vol_wi = normalize(vol_dir + vec3f(0., .12, 0.));
    let vol_rake = (1. - saturate(vol_wi.y * .85)) * saturate(vol_wi.y * 4.5);
    let vol_sheen = cloth_sheen(n, view, vol_wi, .62) * (.55 + 1.45 * vol_rake);
    rake_sheen += vol_lamp.rgb * wool_tint * vol_sheen * power * shadow_vis * pile_gain * 1.45;

    for (var i = 0u; i < 4u; i++) {
        let lamp = f.practicals[i];
        let reach = lamp.center.w;
        if reach == 0. {break;}
        let delta = lamp.center.xyz - v.p;
        let d2 = dot(delta, delta);
        if d2 >= reach * reach {continue;}
        let wi = delta * inverseSqrt(max(1e-5, d2));
        let cutoff = 1. - d2 / (reach * reach);
        let atten = cutoff * cutoff / (.06 + d2 + lamp.power.w * lamp.power.w * 2.);
        let low_rake = (1. - saturate(wi.y * .92)) * saturate(wi.y * 6.5);
        let aniso = .72 + .38 * dot(wi.xz, lay);
        let cs_p = cloth_sheen(n, view, wi, .55) * (.55 + 1.85 * low_rake) * aniso;
        rake_sheen += lamp.power.rgb * atten * wool_tint * cs_p * pile_gain * shadow_vis * 1.35;
    }

    if f.fire.w > .005 {
        let fd = (f.fire.xyz + vec3f(0., .24, 0.)) - v.p;
        let fd2 = dot(fd, fd);
        if fd2 < 28. {
            let fwi = fd * inverseSqrt(max(1e-5, fd2));
            let f_atten = f.fire.w * (3.1 + .35 * sin(15. * f.eye_time.w)) / (.42 + fd2);
            let f_rake = (1. - saturate(fwi.y * .95)) * saturate(fwi.y * 7.5 + .25);
            let f_aniso = .68 + .44 * dot(fwi.xz, lay);
            let f_cs = cloth_sheen(n, view, fwi, .52) * (1.2 + 2.2 * f_rake) * f_aniso;
            rake_sheen += vec3f(1., .36, .08) * f_atten * wool_tint * f_cs * pile_gain * 1.25;
        }
    }

    let amb_graze = pow(max(graze, 0.), 2.7) * (.35 + .65 * shadow_vis) * pile_gain;
    rake_sheen += wool_tint * vec3f(.050, .042, .046) * amb_graze * power;

    if gilt > .01 {
        let g_id = floor(tuft_coord);
        let ply = axm_hash2(g_id + vec2f(29.3, 47.1)) - .5;
        let strand = normalize(n + vec3f(ply.x, 0., ply.y) * mix(.28, .62, close_tuft));
        let half_v = normalize(view + dom_light_dir);
        let spark = pow(saturate(dot(strand, half_v)), 28.);
        let dream = saturate(1.4 * f.focus.w - .25 + 6. * abs(f.bend.z));
        let gilt_tint = mix(
            vec3f(.86, .58, .24),
            .5 + .5 * cos(6.2832 * (v.uv.y * 9. + dot(view, vec3f(1.7, .6, .9))) + vec3f(0., 2.1, 4.2)),
            dream
        );
        rake_sheen += gilt * gilt_tint * spark * (.24 + .75 * dream) * power * shadow_vis * mix(.40, 1., close_tuft);
        rough = mix(rough, .56, gilt * .65);
        metal = .42 * gilt;
    }

    return TextileSurface(col, n, rough, metal, rake_sheen * shade, shade);
}

// Heavy bound wool selvedge & overcast piping cord around runner/rug edges.
fn carpet_selvedge(v: Varying, raw_base: vec3f, face: vec3f, pixel: f32) -> TextileSurface {
    let is_cord = v.params.x < .76;
    let along = select(v.p.x, v.p.z, abs(v.p.x) > 2.25 && abs(v.p.x) < 2.55);
    let whip = .5 + .5 * cos(along * 260.);
    let seen = 1. - smoothstep(.002, .012, pixel);
    let rib = mix(.5, whip, seen);
    let oxblood = vec3f(.042, .014, .022);
    let antique_cord = vec3f(.145, .088, .036);
    var col = select(oxblood, mix(oxblood, antique_cord, .54 + .28 * rib), is_cord);
    col *= .82 + .34 * rib;
    let floor_ao = smoothstep(0., .014, v.p.y);
    let shade = mix(.42, 1., floor_ao);
    let view = normalize(f.eye_time.xyz - v.p);
    let graze = pow(saturate(1. - abs(dot(face, view))), 2.3);
    let sheen = col * vec3f(.28, .18, .12) * graze * (.06 + .94 * f.weather.x) * floor_ao;
    return TextileSurface(col, face, .88, 0., sheen, shade);
}

// Contact shadow & reflection occlusion cast by the thick bound edge of the
// ballroom runner onto the polished marble floor right outside it.
fn carpet_marble_shadow(p: vec3f, pixel: f32) -> vec2f {
    if f.scene.x != 0. {return vec2f(1.);}
    let dx = abs(p.x) - 2.375;
    let dz = abs(p.z - .5) - 8.5;
    let outside_d = max(dx, dz);
    if outside_d <= -.012 || outside_d > .18 {return vec2f(1.);}
    let side_dir = select(vec2f(0., sign(p.z - .5)), vec2f(sign(p.x), 0.), dx >= dz);
    let key_throw = saturate(.55 + .45 * dot(side_dir, normalize(vec2f(.41, -.28))));
    let d = max(outside_d, 0.);
    let crease = exp(-d / .013);
    let penumbra = exp(-d / (.032 + .030 * key_throw));
    let lift = .88 + .24 * (.5 + .5 * sin(p.z * 3.9 + p.x * 1.4));
    let lit_mul = 1. - saturate(.52 * crease + .26 * penumbra * lift) * (1. - smoothstep(.045, .14, pixel));
    let refl_mul = 1. - saturate(.68 * crease + .22 * penumbra);
    return vec2f(lit_mul, refl_mul);
}

// Heavy pleated silk-velvet curtains at the ballroom arches (style == 3u).
// Deep ruby-crimson velvet with almost-black occluded valleys and luminous
// rose-crimson grazing edges along every exposed fold shoulder.
fn velvet_drapery(v: Varying, raw_base: vec3f, face: vec3f, pixel: f32) -> TextileSurface {
    let view = normalize(f.eye_time.xyz - v.p);
    let vertical = abs(face.y) < .65;
    let is_curtain = vertical && v.local.y >= -.005 && abs(v.local.z) < .14;

    // Regal Venetian ruby-crimson silk velvet (B > G keeps the dye crimson-ruby
    // under warm tungsten chandeliers instead of shifting brown).
    let def_silk = vec3f(.251, .021, .058);
    let ruby_velvet = vec3f(.155, .0075, .0195);
    let custom_d = length(raw_base - def_silk);
    let dye = select(ruby_velvet, raw_base * vec3f(.62, .45, .52), custom_d > .12);
    var col = select(raw_base * .62, dye, vertical);
    var n = face;
    var fold_open = .68;
    var valley_ao = 1.;
    var tie_pinch = 0.;

    if is_curtain {
        // Recover the curtain sheet's outward +Z world plane normal so both faces
        // (including the Suites arch whose patch faces away from the ballroom)
        // orient crests toward the viewer and valleys away into near-black.
        let phi = v.uv.x * 56.548668 + sin(v.uv.y) * .39;
        let sa = -.95 * cos(phi);
        let sb = .48;
        let plane_z = normalize(sb * face + sa * cross(face, vec3f(0., 1., 0.)) + vec3f(1e-5, 0., 0.));
        let sheet_side = select(-1., 1., dot(plane_z, view) >= 0.);
        n = face * sheet_side;

        let h0 = clamp(v.local.z / .105, -1., 1.) * sheet_side;
        let waist_d = abs(v.uv.y - .36);
        tie_pinch = exp(-waist_d * waist_d * 22.);

        let flute_phase = phi * 2. + .75 * sin(v.uv.y * 5.2 + v.uv.x * 9.);
        let flute_fade = 1. - smoothstep(.008, .038, pixel);
        let h_sec = .20 * sin(flute_phase) * flute_fade * (.70 + .55 * tie_pinch);
        let h = clamp(h0 + h_sec * .40, -1., 1.);

        let tang_u = normalize(cross(vec3f(0., 1., 0.), plane_z) + vec3f(1e-5, 0., 0.));
        let nap_f = fibres(vec2f(v.uv.x * 5.5, v.uv.y * 2.4));
        let nap_fine = fibres(vec2f(v.uv.x * 24., v.uv.y * 9.5));
        let d_flute = cos(flute_phase) * .26 * flute_fade * (.70 + .55 * tie_pinch);
        let d_crush = (nap_f - .5) * .20 + (nap_fine - .5) * .10 * (1. - smoothstep(.002, .012, pixel));
        n = normalize(n + tang_u * (d_flute + d_crush) + vec3f(0., (nap_f - .5) * .10, 0.));

        // Deep fold self-occlusion: plush crimson-oxblood valleys without harsh
        // binary black stripe cuts.
        fold_open = smoothstep(-.85, .82, h);
        let deep_trough = smoothstep(-.94, .45, h0);
        let hem_ao = smoothstep(0., .075, v.uv.y) * smoothstep(1.02, .91, v.uv.y);
        valley_ao = mix(.085, 1., pow(max(deep_trough, .0001), 1.35) * (.52 + .48 * fold_open));
        valley_ao *= mix(1., .68, tie_pinch * (1. - fold_open));
        valley_ao *= .58 + .42 * hem_ao;

        let crushed = .84 + .32 * nap_f;
        let pile_grain = 1. + .11 * (nap_fine - .5) * (1. - smoothstep(.001, .008, pixel));
        col *= crushed * pile_grain;
    } else if vertical {
        // Pelmet / valance above the Garden arch: plush gathered crimson velvet.
        let across = select(v.p.z, v.p.x, abs(face.z) > abs(face.x));
        let pleat_ph = across * 11.2 + .35 * sin(v.p.y * 2.8);
        let pleat_fade = 1. - smoothstep(.008, .04, pixel);
        let h = sin(pleat_ph) * pleat_fade;
        let tang_u = normalize(cross(vec3f(0., 1., 0.), face) + vec3f(1e-5, 0., 0.));
        n = normalize(face + tang_u * (cos(pleat_ph) * .34 * pleat_fade));
        fold_open = smoothstep(-.88, .85, h);
        valley_ao = mix(.22, 1., fold_open);
        let nap_f = fibres(vec2f(across * 1.4, v.p.y * 1.2));
        col *= .84 + .32 * nap_f;
    } else {
        let nap_f = fibres(v.p.xz * 1.2);
        col *= .82 + .36 * nap_f;
        return TextileSurface(col, face, .86, 0., vec3f(0.), 1.);
    }

    let nv_drape = dot(n, view);
    if nv_drape < .03 {
        n = normalize(n + view * (.03 - nv_drape));
    }

    // Silk-velvet retro-grazing response: deep claret core straight on, restrained
    // Venetian ruby-crimson silk sheen along exposed fold shoulders (never stacked
    // across both volume and traced light so side views stay plush, not neon-striped).
    let facing = saturate(dot(n, view));
    let graze = 1. - facing;
    let core_depth = mix(.70, 1., pow(max(graze, .0001), 1.3));
    col *= core_depth;

    let power = .05 + .95 * f.weather.x;
    let lookup = volume_uv(v.p + .18 * n);
    let vol_lamp = energy(lookup);
    let vol_beam = textureSampleLevel(direct, tiles, lookup, 0.);
    let vol_wi = normalize(vol_beam.xyz * 2. - 1. + vec3f(0., .24, 0.));

    // Restrained antique Venetian crimson silk fibre highlight (B > G avoids brown mud).
    let velvet_rim_col = vec3f(.38, .042, .068) + col * 1.35;
    let edge_band = pow(max(graze, .0001), 2.15) * smoothstep(.18, .88, fold_open);
    let crest_highlight = pow(max(graze, .0001), 3.4) * smoothstep(.38, .96, fold_open);

    let lamp_cs = cloth_sheen(n, view, vol_wi, .38) * 1.45;
    let lamp_wrap = saturate(.38 + .62 * dot(n, vol_wi));
    let vol_sheen = vol_lamp.rgb * velvet_rim_col * (edge_band * .68 * lamp_wrap + lamp_cs * .78) * power;

    let ray_d = traced_light(v.clip);
    var ray_sheen = vec3f(0.);
    if ray_d.share > 0. {
        let rim_in = received(ray_d.light, normalize(mix(n, reflect(-view, n), .55)));
        ray_sheen = rim_in * velvet_rim_col * (edge_band * .62 + crest_highlight * .42);
    }
    var velvet_sheen = mix(vol_sheen, ray_sheen, ray_d.share);

    let key_dir = normalize(vec3f(-.41, 1., .28));
    let key_cs = cloth_sheen(n, view, key_dir, .40) * .85;
    velvet_sheen += vec3f(.72, .48, .36) * velvet_rim_col * (key_cs + crest_highlight * .26) * power * (1. - .65 * ray_d.share);

    for (var i = 0u; i < 4u; i++) {
        let lamp = f.practicals[i];
        let reach = lamp.center.w;
        if reach == 0. {break;}
        let delta = lamp.center.xyz - v.p;
        let d2 = dot(delta, delta);
        if d2 >= reach * reach {continue;}
        let wi = delta * inverseSqrt(max(1e-5, d2));
        let cutoff = 1. - d2 / (reach * reach);
        let atten = cutoff * cutoff / (.08 + d2 + lamp.power.w * lamp.power.w * 2.);
        let pcs = cloth_sheen(n, view, wi, .36) * 1.65;
        velvet_sheen += lamp.power.rgb * atten * velvet_rim_col * (pcs + edge_band * .38 * saturate(dot(n, wi) + .25));
    }

    // Subtle cool night-sky edge catch on curtains framing the open Garden arch.
    let cool_edge = pow(max(graze, .0001), 3.0) * smoothstep(.35, .92, fold_open) * (.10 + .28 * f.air.x);
    velvet_sheen += vec3f(.24, .26, .44) * velvet_rim_col * cool_edge;

    velvet_sheen *= valley_ao * (1. + .18 * tie_pinch);

    return TextileSurface(col, n, .88, 0., velvet_sheen, valley_ao);
}
