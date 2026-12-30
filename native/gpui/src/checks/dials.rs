//! A dial grows out of its contact surface. Nothing in front of the enamel
//! may hide it, on any axis, and its needles must read true and clockwise.
use super::*;
use crate::geometry::Shape as Drawn;
use anyhow::{Context, Result};
use dream_scenery::{Asset, Detail, design::Design};
use glam::{Mat4, Vec3, vec3};

fn parse(code: &str) -> Result<Vec<Design>> {
    let w = Mood::new(&Dream::new(613998));
    let props = Change::parse(&w, code)?.w.props;
    Ok(props.into_iter().filter_map(|p| p.design).collect())
}
/// A dial on the end of a rod along its normal, over a floor stand.
fn design(finish: &str, r: f32, normal: [f32; 3], options: &str) -> Result<Design> {
    let mut all = parse(&format!(
        "const n={normal:?},l=Math.hypot(...n),at=n.map((v,i)=>[0,3.5,0][i]+.5*v/l);
        craft('Dial',0,0,[drum('metal',[[.2,0],[.03,.1],[.03,3.5]]),rod('metal',[[0,3.5,0],at],.03),
            ...dial('{finish}',at,{r},{{normal:n,{options}}})])"
    ))?;
    all.pop().context("No design")
}
/// Nearest surface along a ray, as its distance and part of the mesh.
fn first(mesh: &Asset, from: Vec3, d: Vec3) -> Option<(f32, usize)> {
    let mut best = None;
    for (slot, part) in mesh.parts.iter().enumerate() {
        for tri in part.indices.as_chunks::<3>().0 {
            let [a, b, c] = tri.map(|i| Vec3::from(part.vertices[i as usize].position));
            let (u, v) = (b - a, c - a);
            let h = d.cross(v);
            let det = u.dot(h);
            if det.abs() < 1e-12 {
                continue;
            }
            let s = from - a;
            let (x, y) = (s.dot(h) / det, d.dot(s.cross(u)) / det);
            let t = v.dot(s.cross(u)) / det;
            if x >= 0. && y >= 0. && x + y <= 1. && t > 0. && best.is_none_or(|(b, _)| t < b) {
                best = Some((t, slot));
            }
        }
    }
    best
}
/// Normal, right and up of the face, as seen by its reader.
fn frame(normal: [f32; 3]) -> [Vec3; 3] {
    let n = Vec3::from(normal).normalize();
    let right = if n.x.hypot(n.z) < 1e-4 {
        Vec3::X
    } else {
        Vec3::Y.cross(n).normalize()
    };
    [n, right, n.cross(right)]
}

#[test]
fn enamel_and_marks_stay_ahead_of_the_case_on_every_axis_and_scale() {
    let cases = [
        ("porcelain", "mode:'clock'", 11),
        ("porcelain#101722", "mode:'gauge',arc:[-120,120]", 10),
        ("ink", "mode:'compass',value:70", 13),
    ];
    for (finish, options, parts) in cases {
        for (r, normal) in [
            (0.05, [0., 0., 1.]),
            (0.14, [0., 0., -1.]),
            (0.2, [1., 0., 0.]),
            (0.3, [0., 1., 0.]),
            (0.4, [0., -1., 0.]),
            (0.6, [-1., 2., 0.5]),
            (2.5, [0., 0., 1.]),
        ] {
            let label = format!("{options} r={r} {normal:?}");
            let d = design(finish, r, normal, options).unwrap_or_else(|e| panic!("{label}: {e}"));
            assert_eq!(d.parts.len(), parts + 2, "{label}");
            let bytes = serde_json::to_vec(&d).unwrap().len();
            assert!(bytes < 12 * 1024, "{label}: {bytes} bytes");
            let [n, right, up] = frame(normal);
            let at = vec3(0., 3.5, 0.) + 0.5 * n;
            let (near, far) = (
                d.generate(Detail::Near).unwrap(),
                d.generate(Detail::Far).unwrap(),
            );
            assert!(near.triangles() < 60_000, "{label}: {}", near.triangles());
            assert_eq!(near.boxes, far.boxes, "{label}");
            for mesh in [&near, &far] {
                let case = mesh
                    .parts
                    .iter()
                    .position(|p| p.material == "polished brass");
                for i in 0..90 {
                    // Off the lathe seams, where a ray can slip between two facets.
                    let (s, c) = (4. * i as f32 + 1.3).to_radians().sin_cos();
                    for k in [0.3, 0.6, 0.79] {
                        let p = at + (right * s + up * c) * (k * r) + n * r;
                        let (t, part) = first(mesh, p, -n).expect("open dial");
                        assert_ne!(Some(part), case, "{label}: case covers {k} at {}°", 4 * i);
                        // The deepest print is still well clear of the seat.
                        let ahead = 1. - t / r;
                        assert!((0.08..0.27).contains(&ahead), "{label}: {k} {ahead}");
                    }
                }
            }
        }
    }
}

#[test]
fn a_dial_seats_on_its_surface_without_reaching_through_it() {
    for r in [0.05, 0.2, 2.] {
        let code = format!(
            "craft('Dial',0,0,[box('wood',[0,2.5,-.05],[5,5,.1],0),...dial('porcelain',[0,2.5,0],{r})])"
        );
        let d = parse(&code).unwrap().pop().unwrap();
        let solo = Design {
            parts: d.parts[1..].to_vec(),
            suspended: true,
            ..d
        };
        let mesh = solo.generate(Detail::Near).unwrap();
        let points = || mesh.parts.iter().flat_map(|p| &p.vertices);
        let low = points()
            .map(|v| v.position[2])
            .fold(f32::INFINITY, f32::min);
        assert!((-0.0031..-0.0004).contains(&low), "{r}: {low}");
        let wide = points()
            .map(|v| v.position[0].hypot(v.position[1] - 2.5))
            .fold(0., f32::max);
        assert!((wide / r - 1.).abs() < 0.01, "{r}: {wide}");
    }
}

/// Transforms of the moving needles, in the order they were authored.
fn needles(g: &Game) -> Vec<Mat4> {
    let mut all: Vec<_> = (g.view().foreground.opaque.iter())
        .filter_map(|(k, v)| match k {
            Drawn::Moving(id, ..) => Some((*id, v[0].transform)),
            _ => None,
        })
        .collect();
    all.sort_by_key(|p| p.0);
    all.dedup_by_key(|p| p.0);
    all.into_iter().map(|p| p.1).collect()
}
fn turned(from: Mat4, to: Mat4) -> f32 {
    // Clockwise degrees seen from +Z, from the direction of twelve o'clock.
    let top = (to * from.inverse()).transform_vector3(Vec3::Y);
    top.x.atan2(top.y).to_degrees()
}

#[test]
fn needles_leave_the_craft_and_turn_clockwise_or_follow_a_servo() {
    let mut g = scene(613998);
    g.automatic = false;
    let stand = "drum('metal',[[.2,0],[.03,.1],[.03,1.3]]),box('wood',[0,1.4,0],[.3,.3,.1],0)";
    let mount = |options: &str, motion: &str| {
        format!(
            "const d=dial('porcelain',[0,1.4,.05],.2,{{{options}}});
            const p=craft('Dial',0,2.4,[{stand},d]);
            animate('Needle',d.moving,[p.x,0,p.z],{{mount:p,solid:false{motion}}})"
        )
    };
    edit(&mut g, &mount("mode:'gauge',run:'servo'", ",pose:0"));
    let rest = needles(&g);
    assert_eq!(rest.len(), 1);
    edit(&mut g, "servo('Needle',.5,.2)");
    advance(&mut g, 0.5);
    let half = turned(rest[0], needles(&g)[0]);
    assert!((half - 135.).abs() < 0.1, "{half}");

    let mut g = scene(613998);
    g.automatic = false;
    edit(&mut g, &mount("run:10", ""));
    let rest = needles(&g);
    assert_eq!(rest.len(), 3);
    advance(&mut g, 1.);
    let mut turns: Vec<_> = (rest.iter().zip(needles(&g)))
        .map(|(a, b)| turned(*a, b))
        .collect();
    turns.sort_by(f32::total_cmp);
    for (turn, expected) in turns.iter().zip([1. / 12., 1., 60.]) {
        assert!(
            (turn - expected).abs() < 0.03 * expected.max(1.),
            "{turns:?}"
        );
    }
}

#[test]
fn handheld_faces_are_readable_and_the_needles_run_clockwise_in_lens_space() {
    use crate::geometry::Batch;
    for normal in [-Vec3::Z, Vec3::X, Vec3::Y, Vec3::Z] {
        let mut g = scene(613998);
        let watch = |options: &str| {
            format!(
                "const d=dial('porcelain',[0,0,0],.12,{{normal:{:?}{options}}});
             wield('Watch',[d],'timeScale(.2)')",
                normal.to_array()
            )
        };
        edit(&mut g, &watch(""));
        let draw = |g: &Game, time: f32| {
            let id = g.equipment.device.as_ref().unwrap().id;
            let mut batch = Batch::default();
            g.equipment.draw(&mut batch, Mat4::IDENTITY, time, 0., 0.);
            let mut pieces = std::collections::BTreeMap::new();
            for (key, instances) in &batch.opaque {
                if let Drawn::Moving(part, ..) = key {
                    pieces.insert(*part, instances[0].transform);
                }
            }
            let root = pieces.remove(&id).unwrap();
            let face = root.transform_vector3(normal).normalize();
            let eye = -root.w_axis.truncate().normalize();
            assert!(
                face.dot(eye) > 0.90,
                "{normal:?} read from {eye:?}, face {face:?}"
            );
            pieces
                .into_values()
                // The glove and cuff are also drawn as moving meshes, but
                // only the pointers share the fitted scale of the case.
                .filter(|p| (p.x_axis.length() - root.x_axis.length()).abs() < 1e-5)
                .map(|p| root.inverse() * p)
                .collect::<Vec<_>>()
        };
        let start = draw(&g, 0.);
        let end = draw(&g, 1.);
        assert_eq!(start.len(), 3);
        let radial = normal.any_orthonormal_vector();
        let mut angles: Vec<_> = start
            .iter()
            .zip(end)
            .map(|(a, b)| {
                let v = (b * a.inverse()).transform_vector3(radial);
                -normal
                    .dot(radial.cross(v))
                    .atan2(radial.dot(v))
                    .to_degrees()
            })
            .collect();
        angles.sort_by(f32::total_cmp);
        for (a, b) in angles.iter().zip([1. / 120., 0.1, 6.]) {
            assert!((a - b).abs() < 0.001, "{normal:?}, {angles:?}");
        }
        edit(&mut g, &watch(",run:0"));
        assert!(draw(&g, 0.).is_empty());
    }
}

#[test]
fn a_held_watch_keeps_its_case_and_moving_hands_in_one_tool() {
    let mut g = scene(613998);
    edit(
        &mut g,
        "const d=dial('porcelain',[0,0,.018],.14,{run:1});
        wield('Watch',[drum('brass',[[.128,-.018],[.128,.018]],[0,0,0],[90,0,0]),
            rod('leather',[[0,-.29,0],[0,-.12,0]],.02),d,d.moving],'w.dark=true')",
    );
    assert_eq!(g.equipment.name(), Some("Watch"));
}

#[test]
fn a_bad_dial_names_the_option_to_fix() {
    for (options, hint) in [
        ("mode:'sundial'", "mode"),
        ("mode:'gauge',value:1.2", "fractions"),
        ("mode:'gauge',zone:[.8,.2]", "zone"),
        ("ticks:[24,10]", "120"),
        ("ticks:5", "ticks"),
        ("arc:[-90,90]", "full circles"),
        ("mode:'gauge',arc:[90,-90]", "clockwise"),
        ("value:NaN", "value"),
        ("run:'servo'", "servo"),
        ("run:999", "run"),
        ("hand:'spoon'", "hand"),
    ] {
        let err = design("porcelain", 0.2, [0., 0., 1.], options).unwrap_err();
        assert!(format!("{err:#}").contains(hint), "{options}: {err:#}");
    }
    let small = design("porcelain", 0.02, [0., 0., 1.], "").unwrap_err();
    assert!(format!("{small:#}").contains("auto-fit"));
}

#[test]
fn dense_and_extreme_dial_scales_and_api_boundaries_build_cleanly() {
    use dream_scenery::design::Shape as PartShape;

    // Dense ticks, narrow arcs, high-vertex scales, and near-360° gauges must
    // produce valid non-crossing extrusions within the 192-point budget.
    for (r, options) in [
        (0.05, "mode:'clock',ticks:[12,10]"),
        (0.2, "mode:'clock',ticks:[12,10]"),
        (0.05, "mode:'gauge',arc:[-35,35]"),
        (0.2, "mode:'gauge',arc:[-35,35]"),
        (0.05, "mode:'gauge',arc:[-150,150],ticks:[10,3]"),
        (0.2, "mode:'gauge',arc:[-150,150],ticks:[10,3]"),
        (0.05, "mode:'gauge',arc:[-179,179],ticks:[6,1]"),
        (0.2, "mode:'gauge',arc:[-179,179],ticks:[6,1]"),
        (0.2, "mode:'gauge',arc:[-180,180],zone:[0,1]"),
        (0.05, "mode:'gauge',arc:[-15,15],ticks:[10,5]"),
        (0.05, "mode:'gauge',arc:[-15,15],ticks:[12,5]"),
        (0.05, "mode:'gauge',arc:[-15,15],ticks:[24,5]"),
        (0.08, "mode:'gauge',arc:[-15,15],ticks:[24,5]"),
        (0.2, "mode:'gauge',arc:[-15,15],ticks:[24,5]"),
    ] {
        let label = format!("r={r} {options}");
        let d = design("porcelain", r, [0., 0., 1.], options)
            .unwrap_or_else(|e| panic!("{label}: {e:#}"));
        for part in &d.parts {
            if let PartShape::Extrude {
                outline,
                holes,
                thickness,
                ..
            } = &part.form
            {
                let total = outline.len() + holes.iter().map(Vec::len).sum::<usize>();
                assert!(total <= 192, "{label}: {total} points");
                assert!(*thickness >= 0.002, "{label}: thickness {thickness}");
            }
        }
        let near = d
            .generate(Detail::Near)
            .unwrap_or_else(|e| panic!("{label} near: {e}"));
        let far = d
            .generate(Detail::Far)
            .unwrap_or_else(|e| panic!("{label} far: {e}"));
        assert!(near.triangles() < 60_000, "{label}: {}", near.triangles());
        assert_eq!(near.boxes, far.boxes, "{label}");
    }

    // Small radii prone to IEEE-754 (.002 / r) * r < .002 underflow stay valid.
    for r in [0.05, 0.055, 0.06, 0.07, 0.09, 0.11, 0.13, 0.1333] {
        let d = design("porcelain", r, [0., 0., 1.], "mode:'clock'")
            .unwrap_or_else(|e| panic!("r={r}: {e:#}"));
        d.generate(Detail::Near)
            .unwrap_or_else(|e| panic!("r={r} near: {e}"));
    }

    // zone:null and zone:false both omit the gauge highlight band; invalid zone fails.
    let with_zone = design("porcelain", 0.2, [0., 0., 1.], "mode:'gauge'").unwrap();
    let null_zone = design("porcelain", 0.2, [0., 0., 1.], "mode:'gauge',zone:null").unwrap();
    let false_zone = design("porcelain", 0.2, [0., 0., 1.], "mode:'gauge',zone:false").unwrap();
    assert_eq!(null_zone.parts.len() + 1, with_zone.parts.len());
    assert_eq!(false_zone.parts.len() + 1, with_zone.parts.len());
    for bad in ["mode:'gauge',zone:0", "mode:'gauge',zone:true"] {
        let err = design("porcelain", 0.2, [0., 0., 1.], bad).unwrap_err();
        assert!(format!("{err:#}").contains("zone"), "{bad}: {err:#}");
    }

    // Passing run:'servo' into wield() must be rejected instead of oscillating at 1 Hz.
    let mut g = scene(613998);
    let err = g
        .rule(
            "const d=dial('porcelain',[0,0,.018],.14,{mode:'gauge',run:'servo'});
            wield('Gauge',[drum('brass',[[.128,-.018],[.128,.018]],[0,0,0],[90,0,0]),
                rod('leather',[[0,-.29,0],[0,-.12,0]],.02),d,d.moving],'w.dark=true')",
            0,
        )
        .unwrap_err();
    assert!(
        format!("{err:#}").contains("swing") || format!("{err:#}").contains("spin"),
        "unexpected error for servo in wield: {err:#}"
    );

    // Non-+Z gauge needles turn clockwise as viewed along their own normal.
    for normal in [[1., 0., 0.], [0., 1., 0.], [-1., 0., 0.]] {
        let mut g = scene(613998);
        g.automatic = false;
        let [n, right, up] = frame(normal);
        edit(
            &mut g,
            &format!(
                "const n={normal:?},at=n.map((v,i)=>[0,1.4,0][i]+.15*v);
                const d=dial('porcelain',at,.2,{{mode:'gauge',arc:[-90,90],run:'servo',normal:n}});
                const p=craft('Dial',0,2.4,[drum('metal',[[.2,0],[.03,.1],[.03,1.4]]),
                    box('wood',[0,1.4,0],[.3,.3,.3],0),d]);
                animate('Needle',d.moving,[p.x,0,p.z],{{mount:p,pose:0,solid:false}})"
            ),
        );
        let rest = needles(&g)[0];
        edit(&mut g, "servo('Needle',.5,.2)");
        advance(&mut g, 0.5);
        let moved = needles(&g)[0];
        let delta = moved * rest.inverse();
        let top = delta.transform_vector3(up);
        let cw = top.dot(right).atan2(top.dot(up)).to_degrees();
        assert!(
            (cw - 90.).abs() < 0.2,
            "normal {normal:?} expected +90° clockwise, got {cw}° (n dot top = {})",
            top.dot(n)
        );
    }
}

#[test]
fn filled_shallow_steep_shoulder_and_shell_null_boundaries() {
    use dream_scenery::design::Shape as PartShape;

    // Shallow wide vessels clamp default gap to height and build cleanly.
    for code in [
        "craft('Dish',0,0,filled('glass','amber',[[.3,0],[.3,.02]]))",
        "craft('Dish2',0,0,filled('glass','amber',[[.3,0],[.3,.021]]))",
        "craft('Thin',0,0,filled('glass','amber',[[.3,0],[.3,.002]]))",
    ] {
        let d = parse(code)
            .unwrap_or_else(|e| panic!("{code}: {e:#}"))
            .pop()
            .unwrap();
        let fill = d
            .parts
            .iter()
            .find_map(|p| match &p.form {
                PartShape::Fill { profile, .. } => Some(profile),
                _ => None,
            })
            .expect("fill part");
        assert!(fill.len() >= 2, "{code}: {fill:?}");
        assert!(
            fill.windows(2).all(|w| w[1].1 - w[0].1 >= 1e-4),
            "{code}: {fill:?}"
        );
        d.generate(Detail::Near)
            .unwrap_or_else(|e| panic!("{code} near: {e}"));
    }

    // Steep convex shoulder stays strictly monotonic, inside the glass, and single-chamber.
    let bottle = parse(
        "craft('Bottle',0,0,filled('glass','amber',[[.2,0],[.2,.2],[.05,.202],[.05,.23]],{smooth:false,drain:5}))",
    )
    .unwrap()
    .pop()
    .unwrap();
    let profile = bottle
        .parts
        .iter()
        .find_map(|p| match &p.form {
            PartShape::Fill { profile, .. } => Some(profile),
            _ => None,
        })
        .expect("bottle fill");
    assert!(profile.len() >= 3, "{profile:?}");
    assert!(
        profile.windows(2).all(|w| w[1].1 - w[0].1 >= 5e-4),
        "non-monotonic y: {profile:?}"
    );
    assert!(
        profile.windows(2).all(|w| w[1].0 <= w[0].0 + 1e-5),
        "shoulder pinch inversion: {profile:?}"
    );
    let wall = |y: f32| -> f32 {
        let outer = [(0.2_f32, 0.0_f32), (0.2, 0.2), (0.05, 0.202), (0.05, 0.23)];
        let i = outer.partition_point(|p| p.1 < y).clamp(1, outer.len() - 1);
        let ((r0, y0), (r1, y1)) = (outer[i - 1], outer[i]);
        r0 + (r1 - r0) * ((y - y0) / (y1 - y0)).clamp(0., 1.)
    };
    for &(r, y) in profile {
        assert!(r < wall(y), "fill ({r}, {y}) outside wall {}", wall(y));
    }
    bottle.generate(Detail::Near).unwrap();

    // Thin convex flange and sharp concave V-notch stay monotonic and build cleanly.
    for code in [
        "craft('Flange',0,0,filled('glass','amber',[[.1,0],[.2,.05],[.2,.052],[.1,.10]],{smooth:false}))",
        "craft('Notch',0,0,filled('glass','amber',[[.2,0],[.2,.05],[.18,.052],[.2,.054],[.2,.2]],{smooth:false}))",
    ] {
        let d = parse(code)
            .unwrap_or_else(|e| panic!("{code}: {e:#}"))
            .pop()
            .unwrap();
        let fill = d
            .parts
            .iter()
            .find_map(|p| match &p.form {
                PartShape::Fill { profile, .. } => Some(profile),
                _ => None,
            })
            .expect("fill");
        assert!(
            fill.windows(2).all(|w| w[1].1 - w[0].1 >= 1e-4),
            "{code}: {fill:?}"
        );
        d.generate(Detail::Near)
            .unwrap_or_else(|e| panic!("{code} near: {e}"));
    }

    // shell:null preserves authored interior rows verbatim (default gap 0).
    let custom = parse(
        "craft('Custom',0,0,[drum('glass',[[.06,0],[.06,.16]]),...filled(null,'amber',[[.05,.01],[.05,.15]],{smooth:false})])",
    )
    .unwrap()
    .pop()
    .unwrap();
    let custom_fill = custom
        .parts
        .iter()
        .find_map(|p| match &p.form {
            PartShape::Fill { profile, .. } => Some(profile),
            _ => None,
        })
        .expect("custom fill");
    assert_eq!(custom_fill.as_slice(), &[(0.05, 0.01), (0.05, 0.15)]);
    custom.generate(Detail::Near).unwrap();

    // Negative, NaN, and oversized gap are rejected with a clear message.
    for opts in ["gap:-.01", "gap:NaN", "gap:.05"] {
        let err = parse(&format!(
            "craft('Bad',0,0,filled('glass','amber',[[.2,0],[.2,.02]],{{{opts}}}))"
        ))
        .unwrap_err();
        assert!(format!("{err:#}").contains("gap"), "{opts}: {err:#}");
    }
}

#[test]
fn dry_contents_hold_a_slope_and_liquids_run_level_by_default() {
    use dream_scenery::design::Shape as PartShape;

    for (contents, options, expected) in [
        ("sand#D9B975", "{}", 33.),
        ("canvas#D9B975", "{drain:12}", 33.),
        ("canvas", "{repose:0}", 0.),
        ("sand", "{repose:25}", 25.),
        ("amber", "{}", 0.),
        ("glass#E8860C", "{drain:12}", 0.),
        ("ink", "{}", 0.),
    ] {
        let code =
            format!("craft('Jar',0,0,filled('glass','{contents}',[[.05,0],[.05,.2]],{options}))");
        let d = parse(&code).unwrap().pop().unwrap();
        let repose = d.parts.iter().find_map(|p| match &p.form {
            PartShape::Fill { repose, .. } => Some(*repose),
            _ => None,
        });
        assert_eq!(repose, Some(expected), "{code}");
        let near = d.generate(Detail::Near).unwrap();
        let sand = near.parts.iter().any(|p| p.material == "sand");
        assert_eq!(sand, expected > 0. || contents == "sand", "{code}");
    }
    // The finish also works on anything else that is made of sand.
    parse("craft('Dune',0,0,[drum('sand',[[.4,0],[.2,.1],[.02,.16]])])").unwrap();
}
