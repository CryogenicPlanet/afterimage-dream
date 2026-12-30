//! One wheel constructor covers wire cycles, carts, cars and rollers. Its
//! build follows width over radius while the envelope and part count hold.
use super::*;
use dream_scenery::{
    Detail,
    design::{Design, Shape},
};
use glam::{Vec3, vec3};

fn design(code: &str) -> Design {
    let w = Mood::new(&Dream::new(613998));
    let change = Change::parse(&w, code).unwrap_or_else(|e| panic!("{code}: {e}"));
    change.w.props.last().unwrap().design.clone().unwrap()
}
fn wheel(finish: &str, r: f32, options: &str) -> Design {
    design(&format!(
        "craft('Wheel',0,0,wheel('{finish}',[0,{r},0],{r},{{{options}}}))"
    ))
}
/// Radial span of a turned band, as fractions of the wheel's radius.
fn band(d: &Design, i: usize, r: f32) -> [f32; 2] {
    let Shape::Turn { profile, .. } = &d.parts[i].form else {
        panic!("part {i} is not turned")
    };
    profile.iter().fold([f32::INFINITY, 0.], |[lo, hi], p| {
        [lo.min(p.0 / r), hi.max(p.0 / r)]
    })
}

#[test]
fn sidewall_follows_the_tyre_width_until_it_reaches_the_regular_build() {
    let r = 0.5;
    let mut last = [0.; 3];
    for i in 0..=60 {
        let ratio = 0.04 + 0.01 * i as f32;
        let d = wheel("rubber", r, &format!("width:{}", ratio * r));
        let tyre = 1. - band(&d, 0, r)[0];
        let now = [tyre, band(&d, 2, r)[1], 1. - band(&d, 1, r)[0]];
        if ratio < 0.34 {
            assert!((0.8..1.1).contains(&(tyre / ratio)), "{ratio}: {tyre}");
        } else if ratio > 0.365 {
            assert!((tyre - 0.34).abs() < 1e-4 && (now[1] - 0.22).abs() < 1e-4);
        }
        // No threshold where a slightly wider tyre becomes another wheel.
        for (a, b) in last.into_iter().zip(now) {
            assert!(
                i == 0 || (-1e-4..0.02).contains(&(b - a)),
                "{ratio}: {a} {b}"
            );
        }
        last = now;
    }
    // A wooden felloe slims the same way under its metal tyre.
    let slim = wheel("wood", r, "width:.03");
    assert!(band(&slim, 0, r)[0] > 0.88);
    assert!((band(&wheel("wood", r, ""), 0, r)[0] - 0.68).abs() < 1e-4);
}

#[test]
fn every_build_keeps_its_axle_radius_and_full_width() {
    for finish in ["rubber", "wood", "brass"] {
        for (r, width) in [
            (0.04, 0.02),
            (0.35, 0.025),
            (0.35, 0.09),
            (0.35, 0.22),
            (1.5, 0.05),
        ] {
            for spokes in [0, 3, 16] {
                let d = wheel(finish, r, &format!("width:{width},spokes:{spokes}"));
                assert_eq!(d.parts.len(), if spokes == 0 { 6 } else { 5 + spokes });
                let near = d.generate(Detail::Near).unwrap();
                let far = d.generate(Detail::Far).unwrap();
                assert_eq!(near.boxes, far.boxes);
                for mesh in [&near, &far] {
                    let (lo, hi) = mesh.parts.iter().flat_map(|p| &p.vertices).fold(
                        (Vec3::INFINITY, Vec3::NEG_INFINITY),
                        |(lo, hi), v| {
                            let p = Vec3::from(v.position);
                            assert!(p.is_finite() && Vec3::from(v.normal).is_finite());
                            (lo.min(p), hi.max(p))
                        },
                    );
                    let label = format!("{finish} {r} {width} {spokes}: {lo} {hi}");
                    assert!(lo.y.abs() < 1e-4 && (hi.y - 2. * r).abs() < 1e-4, "{label}");
                    assert!((hi.x - width / 2.).abs() < 1e-4, "{label}");
                    assert!((lo.x + width / 2.).abs() < 1e-4, "{label}");
                }
            }
        }
    }
}

#[test]
fn slender_spokes_run_from_a_hub_flange_into_the_rim() {
    let (r, width) = (1.05, 0.045);
    for spokes in [3, 7, 10, 16] {
        let d = wheel("ink", r, &format!("width:{width},spokes:{spokes}"));
        let (rim, hub) = (band(&d, 1, r), band(&d, 2, r));
        assert!(hub[1] < 0.1 && rim[0] > 0.93, "{hub:?} {rim:?}");
        let mut feet = vec![];
        for p in &d.parts[5..] {
            let Shape::Sweep { sections } = &p.form else {
                panic!("expected a swept spoke")
            };
            let at = |i: usize| Vec3::from_slice(&sections[i][..3]) / r;
            let (foot, tip) = (at(0), at(sections.len() - 1));
            assert!(foot.truncate().length() < hub[1], "{foot} {hub:?}");
            let reach = tip.truncate().length();
            assert!((rim[0]..rim[1]).contains(&reach), "{reach} {rim:?}");
            // Within the flanges, never out past the end of the axle.
            assert!((0.3..0.84).contains(&(foot.z.abs() * r / (width / 2.))));
            assert!(sections.iter().all(|s| s[3].max(s[4]) < 0.01));
            feet.push(foot.z);
        }
        assert!(
            feet.windows(2).all(|p| p[0] * p[1] < 0.),
            "one flange carries all"
        );
    }
}

#[test]
fn a_whole_cycle_and_four_wire_wheels_fit_the_part_and_mesh_budgets() {
    let cycle = design(
        "craft('Cycle',0,0,[...wheel('ink',[0,1.05,.68],1.05,{width:.045,spokes:16}),
        ...wheel('ink',[0,.29,-1.12],.29,{width:.04,spokes:10}),
        rod('metal',[[.04,1.05,.68],[.04,2.2,.68],[.04,.29,-1.12]],.02)])",
    );
    assert!(cycle.parts.len() <= 37);
    let cart = design(
        "craft('Cart',0,0,[-.5,.5].flatMap(x=>[-.6,.6].map(z=>
        wheel('rubber',[x,.35,z],.35,{width:.03,spokes:7}))))",
    );
    assert_eq!(cart.parts.len(), 48);
    for d in [cycle, cart] {
        d.validate_craft().unwrap();
        assert!(serde_json::to_vec(&d).unwrap().len() < 16 * 1024);
        assert!(d.generate(Detail::Near).unwrap().triangles() < 60_000);
    }
}

#[test]
fn a_slender_wheel_blocks_at_its_tread_and_rolls_on_it() {
    let mut g = scene(613998);
    g.automatic = false;
    g.set.present.fill(false);
    edit(
        &mut g,
        "craft('Wheel',-2.2,3.2,wheel('rubber',[0,.8,0],.8,{width:.04,spokes:12}))",
    );
    for z in [2.5, 3.2, 3.9] {
        assert!(!g.nav.player(vec2(-2.2, z), 0.), "open at {z}");
    }
    assert!(g.nav.player(vec2(-1.5, 3.2), 0.));
    // The open space between rim and hub is real, the tread is solid.
    let ray = |y: f32, z: f32| {
        g.raycast(vec3(-1.4, y, z), Vec3::NEG_X, 0.9, false)
            .is_some()
    };
    assert!(ray(0.8 + 0.785, 3.2) && ray(0.8, 3.2));
    let a = std::f32::consts::PI / 12.;
    assert!(!ray(0.8 + 0.6 * a.sin(), 3.2 + 0.6 * a.cos()));
    edit(
        &mut g,
        "animate('Hoop',rollingWheel('rubber',[0,.35,0],.35,{width:.03,spokes:12}),[[2,3],[2,5]],{speed:1,face:false})",
    );
    // Follow a mark on the tread and one on the axle's end through the roll.
    let find = |g: &Game, from: Vec3, d: Vec3| g.fleet.surface_hit(from, d, 0.6).unwrap().2;
    let tread = find(&g, vec3(2., 1.1, 3.), Vec3::NEG_Y);
    let axle = find(&g, vec3(2.4, 0.352, 3.), Vec3::NEG_X);
    let at = |g: &Game| {
        let end = g.fleet.surface_at(&axle).unwrap().0;
        (g.fleet.surface_at(&tread).unwrap().0 - end, end)
    };
    let (spoke, start) = at(&g);
    advance(&mut g, 1.);
    let (turned, end) = at(&g);
    let travel = end.z - start.z;
    // The mark sits 2 mm off the exact centre, so it circles that far.
    assert!(travel > 0.5, "{start} {end}");
    assert!(
        (start.y - 0.35).abs().max((end.y - 0.35).abs()) < 0.003,
        "{start} {end}"
    );
    let expected = glam::Quat::from_rotation_x(travel / 0.35) * spoke;
    assert!(turned.distance(expected) < 0.01, "{turned} {expected}");
}
