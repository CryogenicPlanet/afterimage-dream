use super::super::*;
use glam::vec2;

fn scene() -> Game {
    let mut g = Game::new(613998).unwrap();
    g.start();
    g
}

const SWING: &str = "animate('Cradle',joint([
    rod('wood',[[-.64,.17,-.22],[-.39,.045,-.22],[.39,.045,-.22],[.64,.17,-.22]],.045),
    rod('wood',[[-.64,.17, .22],[-.39,.045, .22],[.39,.045, .22],[.64,.17, .22]],.045),
    box('metal',[.11,.48,0],[.62,.82,.48])],
    {pivot:[0,.08,0],axis:[0,0,1],swing:17,frequency:.6}),
    [-3,7],{face:false,solid:true})";

fn bottom(g: &Game, r: &Run) -> f32 {
    let patches: Vec<_> = g
        .nav
        .solids
        .iter()
        .filter(|s| !s.above_floor(0.) && s.center.y + s.size.y * 0.5 > 0.)
        .collect();
    r.frames()
        .flat_map(|(m, f)| {
            let patches = &patches;
            m.model.parts.iter().flat_map(move |part| {
                part.vertices.iter().map(move |v| {
                    let q = f.to.transform_point3(v.position.into());
                    let level = patches
                        .iter()
                        .filter(|s| (q - s.center).abs().xz().cmple(s.size.xz() * 0.5).all())
                        .map(|s| s.center.y + s.size.y * 0.5)
                        .fold(0., f32::max);
                    q.y - level
                })
            })
        })
        .fold(f32::INFINITY, f32::min)
}

#[test]
fn a_rigid_joint_is_supported_and_solid_through_both_extremes() {
    let mut g = scene();
    g.advance(4.1);
    g.execute_rule(SWING, 1, Some("Build something that moves"))
        .unwrap();
    for i in 0..=120 {
        let r = &g.fleet.runs[0];
        assert!(
            bottom(&g, r).abs() < 0.0002,
            "bottom {} at {i}",
            bottom(&g, r)
        );
        assert!(g.fleet.blocked(r.focus().xz(), 0.), "tick {i}");
        g.tick();
    }
}

#[test]
fn a_new_stand_uses_live_space_and_reports_the_result_without_turning() {
    for t in [0.0, 4.1] {
        let mut g = scene();
        g.advance(t);
        let before = g.camera;
        let (line, _) = g.execute_rule(SWING, 1, Some("Build an ornament")).unwrap();
        assert_eq!(g.camera.lens(), before.lens());
        assert!(g.excursion.is_none());
        let run = &g.fleet.runs[0];
        let at = run.path.sample(0.).p.xz();
        let clip = before.matrix(16, 10) * run.focus().extend(1.);
        assert!(
            clip.w > 0. && clip.x.abs() < clip.w * 0.9 && clip.y.abs() < clip.w * 0.95,
            "{at:?} {clip:?}"
        );
        assert!(at.distance(vec2(-3., 7.)) <= 3.001);
        assert!(
            line.contains(&format!("x={:.2}, z={:.2}", at.x, at.y)),
            "{line}"
        );
        assert!(
            g.people
                .iter()
                .enumerate()
                .all(|(i, a)| !g.set.present[i] || !g.fleet.blocked(a.pos, a.floor))
        );
    }
}

#[test]
fn a_crossing_translates_as_a_unit_and_does_not_clip_at_either_end() {
    let mut g = scene();
    g.advance(4.);
    let script = "animate('Caddy',box('wood',[0,.61,0],[1.15,1.22,1.1]),[[-5,6],[5,6]],{speed:1.1,face:false})";
    let (line, _) = g.execute_rule(script, 1, Some("Roll it past me")).unwrap();
    let r = &g.fleet.runs[0];
    let a = r.path.sample(0.).p;
    let b = r.path.sample(r.path.length()).p;
    assert!(a.distance(vec3(-5., 0., 6.)) <= 3.601);
    assert!((b - a).distance(Vec3::X * 10.) < 0.0001);
    assert_eq!(r.spec.speed, 1.1);
    for p in [a, b] {
        assert!(
            line.contains(&format!("x={:.2}, z={:.2}", p.x, p.z)),
            "{line}"
        );
    }
    for i in 0..=550 {
        let run = &g.fleet.runs[0];
        let p = run.focus();
        assert!(
            g.nav.solids.iter().all(|s| !s.above_floor(0.)
                || !(s.center - p)
                    .abs()
                    .cmplt(s.size * 0.5 + vec3(0.575, 0.61, 0.55))
                    .all()),
            "{p:?} {i}"
        );
        assert!(!g.fleet.blocked(g.camera.p, 0.));
        assert!(bottom(&g, run).abs() < 0.0002, "tick {i}");
        assert!(
            g.people
                .iter()
                .enumerate()
                .all(|(id, guest)| !g.set.present[id] || !g.fleet.blocked(guest.pos, guest.floor)),
            "tick {i}"
        );
        g.tick();
    }
}

#[test]
fn fixed_and_scripted_routes_stay_authored() {
    for hint in [
        None,
        Some("Place it precisely here"),
        Some("Place it at x=-3 z=7"),
        Some("Place it at [-3, 7]"),
        Some("Put it in the exact spot"),
    ] {
        let mut g = scene();
        g.advance(4.);
        let before = g.camera;
        g.execute_rule(SWING, 1, hint).unwrap();
        assert_eq!(g.camera.lens(), before.lens());
        assert_eq!(g.fleet.runs[0].path.sample(0.).p, vec3(-3., 0., 7.));
    }
}

#[test]
fn an_impossible_room_route_does_not_apply_part_of_the_edit() {
    let mut g = scene();
    g.set.present.fill(false);
    let before = g.mood.clone();
    let blocked = "w.dark=true;animate('Rail',box('wood',[0,.55,0],[.75,1.1,.5]),[[0,4],[0,13]],{face:false})";
    let result = g.execute_rule(blocked, 1, Some("Start a cart"));
    assert!(result.is_err(), "{result:?}");
    assert_eq!(g.mood, before);
    assert!(!g.fleet.active());
}

#[test]
fn exclusions_leave_the_submitted_pose_and_solidity_untouched() {
    for script in [
        SWING.replace("face:false", "fit:false,face:false"),
        SWING.replace("face:false", "ground:false,face:false"),
        SWING.replace("solid:true", "solid:false"),
        SWING.replace("axis:", "solid:false,axis:"),
        SWING.replace("face:false", "lift:0.6,face:false"),
        SWING.replace("face:false", "bob:0.3,face:false"),
        SWING.replace("[-3,7]", "[-3,1,7]"),
        SWING.replace("[-3,7]", "[-3,50]"),
        SWING.replace("[-3,7]", "[[-3,7],[0,50]]"),
        SWING.replace("face:false", "start:0,face:false"),
        SWING.replace("axis:", "slide:[0,0.03,0],axis:"),
    ] {
        let expected = {
            let mut reference = scene();
            reference.execute_rule(&script, 1, None).unwrap();
            reference.fleet.runs[0].clone()
        };
        let mut g = scene();
        let (receipt, _) = g.execute_rule(&script, 1, Some("Make a display")).unwrap();
        assert_eq!(g.fleet.runs[0].spec, expected.spec, "{receipt}");
        let run = &g.fleet.runs[0];
        assert!(run.floor.is_none());
        assert_eq!(run.frames[0].to, expected.frames[0].to);
        assert_eq!(run.model.boxes, expected.model.boxes);
    }
}

#[test]
fn retime_undo_and_redo_preserve_the_floor_and_live_pose() {
    let mut g = scene();
    g.execute_rule(SWING, 1, Some("Make a display")).unwrap();
    g.advance(0.35);
    let initial = g.fleet.runs[0].clone();
    let edit = "retime('Cradle',{speed:0.05})";
    let (line, _) = g.execute_rule(edit, 1, Some("Change the speed")).unwrap();
    assert!(!line.contains("shifted"));
    let check = |g: &Game| {
        let run = &g.fleet.runs[0];
        assert_eq!(run.spec.route, initial.spec.route);
        assert_eq!(run.distance, initial.distance);
        assert_eq!(run.age, initial.age);
        assert_eq!(run.frames[0].to, initial.frames[0].to);
        assert!(bottom(g, run).abs() < 0.0002);
    };
    check(&g);
    g.quick_effect("undo").unwrap().unwrap();
    check(&g);
    g.quick_effect("redo").unwrap().unwrap();
    check(&g);
}

#[test]
fn each_playable_layer_checks_its_own_floor_and_the_viewer() {
    use dream_layers::Depth;
    for layer in [Depth::Hotel, Depth::Platform, Depth::Archive] {
        let mut g = Game::load(5617, layer, None).unwrap();
        g.start();
        let eye = g.camera;
        let script = format!(
            "animate('Stand',box('wood',[0,.36,0],[.41,.7,.42]),[{},{}])",
            eye.p.x, eye.p.y
        );
        let (line, _) = g
            .execute_rule(&script, 1, Some("Build a pedestal"))
            .unwrap();
        let run = &g.fleet.runs[0];
        let p = run.path.sample(0.).p.xz();
        let distance = p.distance(eye.p);
        assert!((0.5..=3.0001).contains(&distance), "{layer:?} {p:?} {line}");
        assert!(g.nav.player(p, 0.));
        assert!(!g.fleet.blocked(eye.p, 0.));
        assert!(bottom(&g, run).abs() < 0.0002);
        assert_eq!(g.camera.lens(), eye.lens());
    }
}

#[test]
fn placement_can_exit_an_initial_wall_but_never_cross_one() {
    let mut g = scene();
    let script = "animate('Stand',box('wood',[0,.5,0],[.4,1,.4]),[0,9])";
    let eye = crate::data::xz(g.camera.p, g.camera.eye);
    let original = vec3(0., 1.7, 9.);
    assert!(!g.nav.line(eye, original));
    g.execute_rule(script, 1, Some("Build a pedestal")).unwrap();
    let focus = g.fleet.runs[0].focus();
    assert!(g.nav.line(eye, focus));
    assert!(focus.z < 8.6 && focus.xz().distance(original.xz()) < 3.001);
    let blocked = script
        .replace("'Stand'", "'Rear'")
        .replace("[0,9]", "[0,9.3]");
    let before = g.mood.clone();
    assert!(
        g.execute_rule(&blocked, 1, Some("Build a pedestal"))
            .is_err()
    );
    assert_eq!(g.mood, before);
}

#[test]
fn watch_and_multi_motion_edits_keep_their_own_staging() {
    use crate::data::{Change, Edit};
    let g = scene();
    for script in [
        format!("{SWING};watch('Cradle')"),
        SWING.replace("face:false", "watch:true,face:false"),
        format!("{SWING};animate('Partner',box('wood',[0,.2,0],[.4,.4,.4]),[2,4])"),
    ] {
        let mut change = Change::parse(&g.mood, &script).unwrap();
        assert!(
            change.w.environment.motion.len() == 2
                || matches!(change.edits.as_slice(), [Edit::Roam { .. }])
        );
        let before = change.w.clone();
        assert_eq!(
            g.place_motion(&mut change, "Build a display", None)
                .unwrap(),
            None
        );
        assert_eq!(change.w, before);
    }
}

#[test]
fn a_new_neighbor_respects_living_geometry_without_refitting_an_older_motion() {
    let mut g = scene();
    let script = "animate('Cabinet',box('wood',[0,.6,0],[.85,1.2,.94]),[0,5])";
    g.execute_rule(script, 1, None).unwrap();
    g.advance(0.45);
    let old = g.fleet.runs[0].clone();
    let script = script.replace("Cabinet", "Twin");
    let (receipt, _) = g.execute_rule(&script, 1, Some("Make another")).unwrap();
    let current = &g.fleet.runs[0];
    let new = &g.fleet.runs[1];
    assert_eq!(old.spec, current.spec);
    assert_eq!(old.frames[0].to, current.frames[0].to);
    assert_eq!(old.age, current.age);
    assert!(receipt.contains("shifted"), "{receipt}");
    let offset = (current.focus() - new.focus()).abs();
    assert!(offset.x >= 0.85 || offset.z >= 0.94);
}

#[test]
fn a_thin_handle_near_a_guest_leaves_room_in_an_empty_corner() {
    let mut g = scene();
    g.set.present.fill(false);
    g.set.present[1] = true;
    g.people[1].pos = vec2(1.6, 5.54);
    let script = "animate('Trunk',[box('wood',[0,.43,0],[1.2,.76,1]),box('metal',[1.12,.38,0],[1.2,.1,.06])],[[0,5],[0,4]],{speed:.3,face:false})";
    let (line, _) = g.execute_rule(script, 1, Some("Slide a box")).unwrap();
    let r = &g.fleet.runs[0];
    assert_eq!(r.path.sample(0.).p, vec3(0., 0., 5.), "{line}");
    assert!(bottom(&g, r).abs() < 0.0002);
    assert!(!g.fleet.blocked(g.people[1].pos, 0.));
}

#[test]
fn the_launch_check_reserves_room_for_wider_clothes() {
    let mut g = scene();
    g.set.present.fill(false);
    g.set.present[0] = true;
    g.people[0].pos = vec2(0.90, 4.);
    let script = "animate('Pedestal',box('wood',[0,.43,0],[.70,.86,.70]),[0,4])";
    g.execute_rule(script, 1, Some("Show a pedestal")).unwrap();
    let at = g.fleet.runs[0].path.sample(0.).p.xz();
    assert!(at.distance(g.people[0].pos) >= 0.35 + super::super::contact::stride(0));
}

#[test]
fn sweep_uses_actual_curves_and_the_closing_loop_chord() {
    use super::Sweep;
    use crate::navigation::Solid;
    let g = scene();
    let script =
        "animate('Pin',box('wood',[0,.09,0],[.04,.18,.04]),[[0,0],[2,0],[2,2]],{face:false})";
    let mut change = crate::data::Change::parse(&g.mood, script).unwrap();
    let s = &mut change.w.environment.motion[0];
    let model = Assembly::build(s, g.hotel.seed, Detail::Near).unwrap();
    let points = s.floor_route(&g.hotel).unwrap().to_vec();
    let path = Path::new(&points, Travel::Once, true).unwrap();
    let edge = path.sample(path.length() * 0.25).p;
    assert!(edge.z.abs() > 0.06);
    let pin = Solid::base(edge.x, edge.z, 0.008, 1., 0.008);
    let middle = Solid::base(1., 1., 0.008, 1., 0.008);
    let curved = Sweep::new(&model, s, &points).unwrap();
    assert!(curved.intersects(pin, Vec3::ZERO));
    s.smooth = false;
    let straight = Sweep::new(&model, s, &points).unwrap();
    assert!(!straight.intersects(pin, Vec3::ZERO));
    assert!(!straight.intersects(middle, Vec3::ZERO));
    s.travel = Travel::Loop;
    let ring = Sweep::new(&model, s, &points).unwrap();
    assert!(ring.intersects(middle, Vec3::ZERO));
}

#[test]
fn a_stationary_addition_leaves_a_shuttle_lane_clear() {
    let mut g = scene();
    g.set.present.fill(false);
    g.execute_rule("animate('Shuttle',box('wood',[0,.4,0],[.6,.8,.8]),[[-2,5],[2,5]],{travel:'shuttle',speed:1.2,face:false})",1,None).unwrap();
    let original = g.fleet.runs[0].spec.clone();
    let (line, _) = g
        .execute_rule(
            "animate('Box',box('wood',[0,.4,0],[.6,.8,.8]),[0,5])",
            1,
            Some("Put down a box"),
        )
        .unwrap();
    assert_eq!(g.fleet.runs[0].spec, original);
    let p = g.fleet.runs[1].focus();
    assert!((p.z - 5.).abs() >= 0.8, "{p:?} {line}");
    for _ in 0..240 {
        g.tick();
        let delta = (p - g.fleet.runs[0].focus()).abs();
        assert!(delta.x >= 0.6 || delta.z >= 0.8);
    }
}

#[test]
fn optional_flags_still_reject_explicit_null() {
    let g = scene();
    for script in [
        SWING.replace("axis:", "solid:null,axis:"),
        SWING.replace("face:false", "fit:null,face:false"),
    ] {
        assert!(crate::data::Change::parse(&g.mood, &script).is_err());
    }
}

#[test]
fn removing_a_floor_cover_reseats_the_same_object_in_place() {
    let mut g = scene();
    g.execute_rule(
        "animate('Footstool',box('wood',[0,.25,0],[.5,.5,.5]),[0,5])",
        1,
        Some("Make a stool"),
    )
    .unwrap();
    let at = g.fleet.runs[0].focus();
    assert!((at.y - 0.266).abs() < 0.0001, "{at:?}");
    g.rule("alter('runner.1',{hidden:true})", 1).unwrap();
    let next = g.fleet.runs[0].focus();
    assert_eq!(at.xz(), next.xz());
    assert!((next.y - 0.25).abs() < 0.0001, "{next:?}");
    g.quick_effect("undo").unwrap().unwrap();
    assert!(g.fleet.runs[0].focus().distance(at) < 0.0001);
}

#[test]
fn queued_proposals_check_the_placement_at_release() {
    let mut g = scene();
    let body = r#"inSeconds(1,"animate('Stand',box('metal',[0,.5,0],[.7,1,.8]),[0,5])")"#;
    g.execute_rule(body, 1, Some("Build the stand shortly"))
        .unwrap();
    assert!(!g.fleet.active());
    g.camera.p = vec2(0., 5.);
    g.advance(1.);
    assert!(g.queue.is_empty() && g.fleet.active());
    assert!(!g.fleet.blocked(g.camera.p, 0.));
    assert!(g.fleet.runs[0].focus().xz().distance(g.camera.p) > 0.5);
}

#[test]
fn a_guest_and_a_new_load_look_ahead_for_the_same_duration() {
    for assisted in [false, true] {
        let mut g = scene();
        g.set.present.fill(false);
        let script =
            "animate('Load',box('wood',[0,.35,0],[.7,.7,.7]),[[-1,4],[1,4]],{speed:1.,face:false})";
        g.execute_rule(script, 1, assisted.then_some("Start a moving display"))
            .unwrap();
        g.tick();
        let at = g.fleet.runs[0].focus().xz() + vec2(0.6, 1.4);
        g.set.present[0] = true;
        g.people[0].pos = at - Vec2::Y * 0.025;
        let (reacting, _) = g.avoid_motion(0, at);
        assert_eq!(reacting, assisted);
        if assisted {
            assert!(g.people[0].pos.y > at.y);
        }
    }
}

#[test]
fn guests_give_stationary_loads_room_for_a_stride() {
    for assisted in [false, true] {
        let mut g = scene();
        g.set.present.fill(false);
        g.execute_rule(
            "animate('Stand',box('wood',[0,.35,0],[.7,.7,.7]),[0,4],{face:false})",
            1,
            assisted.then_some("Make a display"),
        )
        .unwrap();
        g.tick();
        let at = g.fleet.runs[0].focus().xz() + vec2(0.74, 0.92);
        g.set.present[0] = true;
        g.people[0].route = vec![at - Vec2::Y * 2.];
        g.people[0].pos = at - Vec2::Y * 0.025;
        let (reacting, _) = g.avoid_motion(0, at);
        assert_eq!(reacting, assisted);
        if assisted {
            let diff = g.people[0].pos - at;
            assert!(diff.x > 0. && diff.length() < 0.03, "{diff:?}");
        }
    }
}

#[test]
fn a_clear_visible_crossing_keeps_its_off_centre_route() {
    let mut g = scene();
    g.set.present.fill(false);
    let (line, _) = g
        .execute_rule(
            "animate('Case',box('wood',[0,.18,0],[.36,.36,.32]),[[1.2,4],[2.0,4]],{speed:.7})",
            1,
            Some("Set a case in motion"),
        )
        .unwrap();
    let r = &g.fleet.runs[0];
    assert_eq!(r.path.sample(0.).p, vec3(1.2, 0., 4.), "{line}");
    assert_eq!(r.path.sample(r.path.length()).p, vec3(2., 0., 4.));
    assert!(!line.contains("shifted"), "{line}");
}

#[test]
fn a_blocked_side_does_not_trap_a_guest_in_front_of_a_crossing() {
    let mut g = Game::new(995567).unwrap();
    g.start();
    for _ in 0..411 {
        g.tick()
    }
    let facing = -crate::data::heading(g.camera.yaw);
    let mid = g.camera.p + facing * (2.5 + 3. * 0.31);
    let a = mid - facing.perp() * 2.1;
    let b = mid + facing.perp() * 2.1;
    let script = format!(
        "animate('Chest',joint([
        box('wood',[0,.22,0],[.88,.44,.60]),box('metal',[.25,.54,0],[.26,.2,.5])],
        {{pivot:[0,.11,0],axis:[.60,.68,-.2],swing:21,frequency:.52}}),
        [[{},{}],[{},{}]],{{scale:{},yaw:393,speed:1.15,face:false}})",
        a.x,
        a.y,
        b.x,
        b.y,
        0.7_f32 + 3. * 0.18
    );
    g.execute_rule(&script, 1, Some("Build a moving display"))
        .unwrap();
    for tick in 0..=240 {
        assert!(
            g.people
                .iter()
                .enumerate()
                .all(|(i, p)| !g.set.present[i] || !g.fleet.blocked(p.pos, p.floor)),
            "tick {tick}"
        );
        g.tick();
    }
}

#[test]
fn rolling_wheel_chassis_stays_grounded_over_the_runner_and_rolls_true() {
    let mut g = scene();
    g.advance(4.);
    let before = g.camera;
    let script = r#"animate('Cart',[
        box('wood',[0,.55,0],[.9,.22,1.2]),
        ...[-.4,.4].flatMap(x=>[-.45,.45].map(z=>rollingWheel('rubber',[x,.25,z],.25,{rim:'brass'})))
    ],[[-4,6],[4,6]],{speed:1.2,face:false})"#;
    let (line, _) = g
        .execute_rule(script, 1, Some("Roll a cart past me"))
        .unwrap();
    assert_eq!(g.camera.lens(), before.lens());
    let run = &g.fleet.runs[0];
    assert_eq!(run.spec.fit, Some(true), "{line}");
    assert!(run.floor.is_some());
    for tick in 0..=360 {
        let r = &g.fleet.runs[0];
        assert!(
            bottom(&g, r).abs() < 0.0005,
            "bottom {} at tick {tick}",
            bottom(&g, r)
        );
        assert!(!g.fleet.blocked(g.camera.p, 0.), "player blocked at {tick}");
        assert!(
            g.people
                .iter()
                .enumerate()
                .all(|(i, p)| !g.set.present[i] || !g.fleet.blocked(p.pos, p.floor)),
            "guest blocked at {tick}"
        );
        g.tick();
    }
    assert!(g.fleet.runs[0].rolled > 5.);
}

#[test]
fn standalone_rolling_wheel_seats_unless_marked_nonsolid() {
    {
        let mut g = scene();
        g.set.present.fill(false);
        g.execute_rule(
            "animate('Hoop',rollingWheel('wood',[0,.28,0],.25),[[0,5],[0,3]],{speed:.8,face:false})",
            1,
            Some("Roll a wheel across"),
        )
        .unwrap();
        let r = &g.fleet.runs[0];
        assert_eq!(r.spec.fit, Some(true));
        assert!(bottom(&g, r).abs() < 0.0005, "bottom {}", bottom(&g, r));
    }
    let mut g2 = scene();
    g2.set.present.fill(false);
    g2.execute_rule(
        "animate('GhostHoop',rollingWheel('wood',[0,.28,0],.25,{solid:false}),[[0,5],[0,3]],{speed:.8,face:false})",
        1,
        Some("Roll a ghostly wheel"),
    )
    .unwrap();
    assert_eq!(g2.fleet.runs[0].spec.fit, None);
    assert!(g2.fleet.runs[0].floor.is_none());
}

#[test]
fn mounted_assemblies_stay_attached_and_validate_mount() {
    {
        let mut g = scene();
        g.set.present.fill(false);
        g.execute_rule(
            "craft('Plinth',0,5,[box('wood',[0,.3,0],[.6,.6,.6])])",
            1,
            None,
        )
        .unwrap();
        // Mounting a solid motion on an existing craft must not detach or shift it
        // away from the craft pivot even when the craft occupies that spot.
        let script = r#"
            const p = nearestProp('Plinth',0,5);
            animate('Dial',joint(box('brass',[0,.7,0],[.2,.4,.2]),{axis:[0,1,0],spin:60,solid:true}),
                [p.x,0,p.z],{mount:p})
        "#;
        g.execute_rule(script, 1, Some("Attach a spinning dial"))
            .unwrap();
        let run = &g.fleet.runs[0];
        assert_eq!(run.spec.mount, Some(g.mood.props.len() - 1));
        assert_eq!(run.spec.fit, None);
        assert_eq!(run.path.sample(0.).p.xz(), vec2(0., 5.));
        run.spec.validate_mount(&g.mood.props).unwrap();
    }

    // Creating a new craft and mounted motion together still lets accommodate
    // shift both together and keeps validate_mount satisfied.
    let mut g2 = scene();
    g2.set.present.fill(false);
    let cam = g2.camera.p;
    let combined = format!(
        r#"
        const p = craft('Stand',{},{},[box('wood',[0,.3,0],[.5,.6,.5])]);
        animate('Arm',joint(box('brass',[0,.8,0],[.15,.35,.15]),{{axis:[0,1,0],spin:45}}),
            [p.x,0,p.z],{{mount:p,solid:false,rate:0}})
    "#,
        cam.x, cam.y
    );
    g2.execute_rule(&combined, 1, Some("Place a stand with a dial"))
        .unwrap();
    let prop = g2.mood.props.last().unwrap();
    let mounted = &g2.fleet.runs[0];
    assert_eq!(mounted.spec.mount, Some(g2.mood.props.len() - 1));
    assert!((mounted.path.sample(0.).p.xz() - prop.at()).length() < 1e-4);
    mounted.spec.validate_mount(&g2.mood.props).unwrap();
}

#[test]
fn delayed_lifts_and_paused_rate_preserve_seating_and_smooth_travel() {
    let mut g = scene();
    g.set.present.fill(false);
    g.execute_rule(
        "animate('Gate',box('wood',[0,.55,0],[1.2,1.0,.18]),[0,5],{face:false,rate:0})",
        1,
        Some("Place a paused gate"),
    )
    .unwrap();
    let base_y = g.fleet.runs[0].frames[0].to.w_axis.y;
    assert!(bottom(&g, &g.fleet.runs[0]).abs() < 0.0002);
    for _ in 0..20 {
        g.tick();
    }
    assert_eq!(g.fleet.runs[0].frames[0].to.w_axis.y, base_y);

    // Resume rate and smoothly slide lift up, then reverse back down to floor.
    g.execute_rule(
        "retime('Gate',{rate:1,lift:2.0,seconds:1.0})",
        1,
        Some("Raise the gate"),
    )
    .unwrap();
    assert!((g.fleet.runs[0].frames[0].to.w_axis.y - base_y).abs() < 1e-4);
    for _ in 0..30 {
        g.tick();
    }
    let mid_y = g.fleet.runs[0].frames[0].to.w_axis.y;
    assert!(
        (mid_y - (base_y + 1.0)).abs() < 0.01,
        "mid_y={mid_y} base={base_y}"
    );

    g.execute_rule(
        "retime('Gate',{lift:0,seconds:0.5})",
        1,
        Some("Lower the gate"),
    )
    .unwrap();
    assert!((g.fleet.runs[0].frames[0].to.w_axis.y - mid_y).abs() < 1e-4);
    for _ in 0..31 {
        g.tick();
    }
    assert!(
        (g.fleet.runs[0].frames[0].to.w_axis.y - base_y).abs() < 0.001,
        "landed={} base={base_y}",
        g.fleet.runs[0].frames[0].to.w_axis.y
    );
    assert!(bottom(&g, &g.fleet.runs[0]).abs() < 0.0002);
}

#[test]
fn paused_and_delayed_vehicles_use_stationary_guest_steering() {
    let mut g = scene();
    g.set.present.fill(false);
    g.execute_rule(
        "animate('Parked',box('wood',[0,.35,0],[.7,.7,.7]),[[-1,4],[1,4]],{speed:1.,rate:0,face:false})",
        1,
        Some("Start a paused display"),
    )
    .unwrap();
    g.tick();
    let at = g.fleet.runs[0].focus().xz() + vec2(0.74, 0.92);
    g.set.present[0] = true;
    g.people[0].route = vec![at - Vec2::Y * 2.];
    g.people[0].pos = at - Vec2::Y * 0.025;
    let (reacting, _) = g.avoid_motion(0, at);
    assert!(reacting);
    let diff = g.people[0].pos - at;
    assert!(diff.x > 0. && diff.length() < 0.03, "{diff:?}");
}

#[test]
fn porous_stationary_frame_leaves_an_exit_and_closed_cage_never_traps() {
    // Open arch with a swinging bell allows a guest inside the open mouth.
    {
        let mut g = scene();
        g.set.present.fill(false);
        g.set.present[1] = true;
        g.people[1].pos = vec2(0., 5.);
        let arch = "animate('Arch',[
            box('wood',[-1.4,1.1,0],[.2,2.2,.2]),
            box('wood',[ 1.4,1.1,0],[.2,2.2,.2]),
            box('wood',[0,2.2,0],[3.0,.2,.2]),
            joint(box('brass',[0,2.0,0],[.2,.2,.2]),{pivot:[0,2.1,0],axis:[0,0,1],swing:15})
        ],[0,5],{face:false})";
        let (line, _) = g
            .execute_rule(arch, 1, Some("Place an arch with a bell"))
            .unwrap();
        assert_eq!(
            g.fleet.runs[0].path.sample(0.).p.xz(),
            vec2(0., 5.),
            "{line}"
        );
        assert!(!g.fleet.blocked(g.people[1].pos, 0.));
    }

    // Closed four-wall cage around a guest must not trap them inside.
    let mut g2 = scene();
    g2.set.present.fill(false);
    g2.set.present[1] = true;
    g2.people[1].pos = vec2(0., 4.);
    let cage = "animate('Cage',[
        box('wood',[0,.9,-1.3],[2.7,1.8,.1]),
        box('wood',[0,.9, 1.3],[2.7,1.8,.1]),
        box('wood',[-1.3,.9,0],[.1,1.8,2.7]),
        box('wood',[ 1.3,.9,0],[.1,1.8,2.7])
    ],[0,4],{face:false})";
    if g2
        .execute_rule(cage, 1, Some("Put a closed court here"))
        .is_ok()
    {
        let p = g2.fleet.runs[0].path.sample(0.).p.xz();
        assert!(
            (g2.people[1].pos - p).abs().max_element() > 1.3,
            "guest trapped inside cage at {p:?}"
        );
    }
}

#[test]
fn stationary_placement_does_not_seal_a_guest_into_an_alcove() {
    let mut g = scene();
    g.set.present.fill(false);
    // Build a three-sided alcove opening toward +Z at x=0, z=4..5.5.
    g.rule(
        "craft('Alcove',0,4.5,[
            box('wood',[0,.9,-0.8],[2.0,1.8,.12]),
            box('wood',[-0.95,.9,0],[.12,1.8,1.7]),
            box('wood',[ 0.95,.9,0],[.12,1.8,1.7])
        ])",
        1,
    )
    .unwrap();
    g.set.present[1] = true;
    g.people[1].pos = vec2(0., 4.5);
    assert!(g.nav.clear(g.people[1].pos));
    // Placing a wide barrier across the alcove mouth at (0, 5.65) would seal
    // the guest in without overlapping them; placement must shift it aside.
    let (line, _) = g
        .execute_rule(
            "animate('Barrier',box('wood',[0,.9,0],[2.1,1.8,.3]),[0,5.65],{face:false})",
            1,
            Some("Place a partition"),
        )
        .unwrap();
    let at = g.fleet.runs[0].path.sample(0.).p.xz();
    assert!(
        at.distance(vec2(0., 5.65)) > 0.25,
        "barrier stayed sealing alcove at {at:?}: {line}"
    );
}

#[test]
fn resting_rug_straddler_and_arrived_wheels_cache_without_slip_or_stale_support() {
    // Resting solid with an animated non-support joint straddling the runner at x=2.375.
    {
        let mut g = scene();
        g.set.present.fill(false);
        g.execute_rule(
            r#"animate('Pedestal',[
                box('wood',[0,.3,0],[.8,.6,.8]),
                joint(box('brass',[0,.85,0],[.18,.3,.18]),{pivot:[0,.7,0],axis:[0,1,0],spin:90})
            ],[2.375,5],{face:false})"#,
            1,
            Some("Place a stand"),
        )
        .unwrap();
        let initial_y = g.fleet.runs[0].frames[0].to.w_axis.y;
        assert!(initial_y > 0.015, "expected rug rise at edge: {initial_y}");
        for tick in 0..30 {
            g.tick();
            let run = &g.fleet.runs[0];
            assert_eq!(run.frames[0].to.w_axis.y, initial_y, "tick {tick}");
            assert!(bottom(&g, run).abs() < 0.0002, "tick {tick}");
        }
        // Hiding and restoring the runner must immediately drop and restore seating.
        g.rule("alter('runner.1',{hidden:true})", 1).unwrap();
        let bare_y = g.fleet.runs[0].frames[0].to.w_axis.y;
        assert!(bare_y.abs() < 1e-4, "stale rug support: {bare_y}");
        assert!(bottom(&g, &g.fleet.runs[0]).abs() < 0.0002);
        g.quick_effect("undo").unwrap().unwrap();
        assert!((g.fleet.runs[0].frames[0].to.w_axis.y - initial_y).abs() < 1e-4);
    }

    // Moving rolling-wheel cart arriving on the runner must settle frame.from == frame.to
    // so standing riders never slip after arrival, while still matching uncached seating.
    let mut g = scene();
    g.set.present.fill(false);
    g.execute_rule(
        r#"animate('Cart',[
            box('wood',[0,.55,0],[1.0,.22,1.2]),
            ...[-.4,.4].flatMap(x=>[-.45,.45].map(z=>rollingWheel('rubber',[x,.25,z],.25,{rim:'brass'})))
        ],[[2.9,5],[2.375,5]],{speed:1.2,face:false})"#,
        1,
        Some("Roll a cart onto the rug"),
    )
    .unwrap();
    // Advance until arrival, checking bit-exact parity with fresh floor_offset along the way.
    for tick in 0..45 {
        g.tick();
        let mut probe = g.fleet.runs[0].clone();
        probe.seating = None;
        let t = probe.age.max(0.) as f32;
        let mut unseated = probe.frames[0].to;
        let cached_offset = g.fleet.runs[0].seating.unwrap().offset;
        unseated.w_axis.y -= cached_offset;
        let fresh = probe.floor_offset(unseated, t);
        assert_eq!(fresh, cached_offset, "seating mismatch at tick {tick}");
        assert!(bottom(&g, &g.fleet.runs[0]).abs() < 0.0005, "tick {tick}");
    }
    assert!(g.fleet.runs[0].arrived);
    // One tick after arrival every frame must settle with zero delta (no foot slip).
    g.tick();
    assert!(
        g.fleet.runs[0].frames.iter().all(|f| f.from == f.to),
        "stale frame delta after arrival causes foot slip"
    );
    let top = g.fleet.runs[0].frames[0].to.w_axis.y + 0.66;
    let at = g.fleet.runs[0].focus();
    let rider = vec3(at.x, top, at.z);
    for tick in 0..10 {
        g.tick();
        let mut vel = Vec2::ZERO;
        let mut lift = 0.;
        let next = g.fleet.ride(rider, rider, &mut vel, &mut lift);
        assert!(
            next.xz().distance(rider.xz()) < 1e-6,
            "rider slipped on stopped cart at tick {tick}: {next:?} vs {rider:?}"
        );
    }
    // Hiding the runner reseats the arrived wheeled cart cleanly.
    let on_rug = g.fleet.runs[0].frames[0].to.w_axis.y;
    g.rule("alter('runner.1',{hidden:true})", 1).unwrap();
    let off_rug = g.fleet.runs[0].frames[0].to.w_axis.y;
    assert!(
        on_rug - off_rug > 0.015,
        "wheeled cart kept stale rug support: on={on_rug} off={off_rug}"
    );
    assert!(bottom(&g, &g.fleet.runs[0]).abs() < 0.0005);
}

#[test]
fn sweep_launch_ignores_nonsolid_joints_but_still_blocks_solid_joints() {
    // Non-solid curtain hanging across an open arch mouth must not block a guest
    // or the player inside the mouth, matching live non-solid physics.
    for opt in ["", ",solid:false"] {
        let mut g = scene();
        g.set.present.fill(false);
        g.set.present[1] = true;
        g.people[1].pos = vec2(0., 5.);
        let arch = format!(
            "animate('Arch',[
                box('wood',[-1.4,1.1,0],[.2,2.2,.2]),
                box('wood',[ 1.4,1.1,0],[.2,2.2,.2]),
                box('wood',[0,2.2,0],[3.0,.2,.2]),
                joint(box('velvet',[0,1.1,0],[2.2,1.8,.08]),{{pivot:[0,2.0,0],axis:[1,0,0],swing:10{opt}}})
            ],[0,5],{{face:false}})"
        );
        let (line, _) = g
            .execute_rule(&arch, 1, Some("Place a draped arch"))
            .unwrap();
        assert_eq!(
            g.fleet.runs[0].path.sample(0.).p.xz(),
            vec2(0., 5.),
            "non-solid curtain shifted arch ({opt}): {line}"
        );
        assert!(!g.fleet.blocked(g.people[1].pos, 0.));
    }

    // Non-solid curtain across an alcove mouth must not trap the player inside
    // or shift the arch away, while a solid barrier in the same mouth must shift.
    {
        let mut g = scene();
        g.set.present.fill(false);
        g.rule(
            "craft('Alcove',0,4.5,[
                box('wood',[0,.9,-0.8],[2.0,1.8,.12]),
                box('wood',[-0.95,.9,0],[.12,1.8,1.7]),
                box('wood',[ 0.95,.9,0],[.12,1.8,1.7])
            ])",
            1,
        )
        .unwrap();
        g.camera.p = vec2(0., 4.5);
        g.camera.yaw = std::f32::consts::PI; // facing +Z out of alcove toward arch
        let draped = "animate('Arch',[
            box('wood',[-1.4,1.1,0],[.2,2.2,.2]),
            box('wood',[ 1.4,1.1,0],[.2,2.2,.2]),
            box('wood',[0,2.2,0],[3.0,.2,.2]),
            joint(box('velvet',[0,1.0,0],[2.4,1.9,.08]),{pivot:[0,2.0,0],axis:[1,0,0],swing:10})
        ],[0,5.65],{face:false})";
        let (line, _) = g
            .execute_rule(draped, 1, Some("Place a draped arch"))
            .unwrap();
        assert_eq!(
            g.fleet.runs[0].path.sample(0.).p.xz(),
            vec2(0., 5.65),
            "non-solid curtain falsely sealed player in alcove: {line}"
        );
        assert!(!g.fleet.blocked(vec2(0., 5.65), 0.));
    }

    // Marking that same hanging joint solid:true must shift the arch clear of the guest.
    let mut g = scene();
    g.set.present.fill(false);
    g.set.present[1] = true;
    g.people[1].pos = vec2(0., 5.);
    let solid_gate = "animate('Arch',[
        box('wood',[-1.4,1.1,0],[.2,2.2,.2]),
        box('wood',[ 1.4,1.1,0],[.2,2.2,.2]),
        box('wood',[0,2.2,0],[3.0,.2,.2]),
        joint(box('wood',[0,1.1,0],[2.2,1.8,.12]),{pivot:[0,2.0,0],axis:[1,0,0],swing:10,solid:true})
    ],[0,5],{face:false})";
    let (line, _) = g
        .execute_rule(solid_gate, 1, Some("Place a gated arch"))
        .unwrap();
    let at = g.fleet.runs[0].path.sample(0.).p.xz();
    assert!(
        at.distance(vec2(0., 5.)) > 0.25,
        "solid hanging joint failed to shift clear of guest at {at:?}: {line}"
    );
    assert!(!g.fleet.blocked(g.people[1].pos, 0.));
}
