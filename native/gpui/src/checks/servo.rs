//! Focused regression tests for bounded single-stroke servo motion:
//! exact 0..1 pose driving for swing/slide/pulse, mid-stroke reversals,
//! rendering/contact/collision/path safety, restpose undo/redo & parked mounts,
//! time scale, dream layer switches, finite validation, and isolation from
//! existing continuous/rolling/lift motion.
use super::*;
use crate::geometry::Shape;
use glam::{Mat4, Quat, Vec3, vec3};

fn hall() -> Game {
    let mut g = scene(613998);
    g.automatic = false;
    g.camera.p = vec2(0., 5.2);
    for (i, p) in g.people.iter_mut().enumerate() {
        p.pos = vec2(7. + 0.022 * i as f32, -2.2);
        p.route.clear();
        p.directed = 120.;
        p.next = 120.;
    }
    focus(&mut g, 0., 1.2, 3.3);
    g
}

fn focus(g: &mut Game, x: f32, y: f32, z: f32) {
    let d = vec3(x, y, z) - xz(g.camera.p, g.camera.eye);
    g.camera.yaw = bearing(vec2(-d.x, -d.z));
    g.camera.pitch = (d.y / d.length()).asin();
    g.cut_camera();
}

fn close(a: f32, b: f32) {
    assert!((a - b).abs() < 0.002, "{a} vs {b}");
}

fn summary_of(g: &Game, name: &str) -> serde_json::Value {
    g.fleet
        .summary()
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["name"] == name)
        .cloned()
        .unwrap()
}

fn pose_of(g: &Game, name: &str) -> f32 {
    summary_of(g, name)["pose"].as_f64().unwrap() as f32
}

fn state(g: &Game) -> u16 {
    g.mood
        .props
        .iter()
        .find_map(|p| p.mechanism.as_ref())
        .unwrap()
        .state
}

fn moving_matrices(g: &Game) -> Vec<Mat4> {
    let mut entries: Vec<_> = g
        .view()
        .foreground
        .opaque
        .iter()
        .filter_map(|(k, v)| match k {
            Shape::Moving(id, _, _) => Some((*id, v[0].transform)),
            _ => None,
        })
        .collect();
    entries.sort_by_key(|(id, _)| *id);
    entries.into_iter().map(|(_, m)| m).collect()
}

#[test]
fn a_rotor_repeats_in_the_plane_of_its_offset_axle() {
    let mut g = hall();
    edit(
        &mut g,
        r#"
        const hub=[0,1,.25], axis=[0,0,1];
        animate('Rotor',[
            joint(around(4,hub,axis,box('metal',[0,1.38,.25],[.1,.62,.05])),
                {pivot:hub,axis,spin:90,solid:true})
        ],[0,0,2.4],{ground:false,face:false,solid:true})"#,
    );
    let spokes = |g: &Game, phase: f32| {
        for i in 0..8 {
            let angle = phase + i as f32 * std::f32::consts::FRAC_PI_4;
            let p = vec3(0., 1., 2.65) + Quat::from_rotation_z(angle) * Vec3::Y * 0.45;
            assert_eq!(
                g.fleet.clear_ray(p + Vec3::Z, p - Vec3::Z, None),
                i % 2 != 0
            );
        }
    };
    spokes(&g, 0.);
    advance(&mut g, 0.5);
    spokes(&g, std::f32::consts::FRAC_PI_4);
}

#[test]
fn radial_hinges_rotate_in_their_own_planes_around_the_same_hub() {
    let mut g = hall();
    edit(
        &mut g,
        r#"
        const petal=socket([0,.9,0],box('gold',[0,.3,0],[.12,.6,.1]),{axis:[1,0,0],swing:90,solid:true});
        const petals=radial(4,.42,petal);
        if(petal.articulation.pivot[2]!==0 || petals.length!==4)
            throw Error("Copy mutated its source");
        animate('Flower',petals,[0,0,2.4],{ground:false,face:false,solid:true,pose:0})"#,
    );
    assert_eq!(moving_matrices(&g).len(), 4);
    let center = vec3(0., 0., 2.4);
    let clear = |g: &Game, r: f32, i: i32| {
        let at =
            center + Quat::from_rotation_y(std::f32::consts::FRAC_PI_2 * i as f32) * Vec3::Z * r;
        g.fleet
            .clear_ray(at + Vec3::Y * 0.7, at + Vec3::Y * 1.6, None)
    };
    for i in 0..4 {
        assert!(!clear(&g, 0.42, i));
        assert!(clear(&g, 0.91, i));
    }
    edit(&mut g, "servo('Flower',1,0.4)");
    advance(&mut g, 0.45);
    for i in 0..4 {
        assert!(!clear(&g, 0.91, i));
    }
}

#[test]
fn staged_sockets_wait_for_the_cover_and_retrace_the_same_poses() {
    let mut g = hall();
    let body = r#"animate('Cabinet',[
          box('wood',[0,.05,0],[.86,.10,.66]),
          socket([0,.22,-.3],box('metal',[0,.02,.3],[.8,.04,.6]),
              {axis:[1,0,0],swing:-90,during:[0,.5],solid:true}),
          socket([0,.1,0],box('wood',[0,.5,0],[.3,1,.3]),
              {stowed:.08,during:[.5,1],solid:true})
        ],[0,0,2.4],{ground:false,face:false,solid:true,pose:0})"#;
    for bad in [
        body.replace(".08,during", "0,during"),
        body.replace("[0,.5]", "[.5,.5]"),
        body.replace("[.5,1]", "[.5,2]"),
        body.replace(",pose:0", ""),
    ] {
        assert!(g.rule(&bad, 0).is_err());
    }
    edit(&mut g, body);
    let closed = moving_matrices(&g);
    assert_eq!(closed.len(), 3);
    close(closed[2].y_axis.length(), 0.08);
    assert!(
        g.fleet
            .clear_ray(vec3(-1., 0.8, 2.4), vec3(1., 0.8, 2.4), None)
    );
    edit(&mut g, "servo('Cabinet',1,1)");
    advance(&mut g, 0.5);
    let halfway = moving_matrices(&g);
    assert!(halfway[2].abs_diff_eq(closed[2], 1e-4));
    assert!(!halfway[1].abs_diff_eq(closed[1], 1e-2));
    advance(&mut g, 0.5);
    let open = moving_matrices(&g);
    assert!(open[1].abs_diff_eq(halfway[1], 1e-4));
    assert!(open[2].abs_diff_eq(open[0], 1e-4));
    assert!(
        !g.fleet
            .clear_ray(vec3(-1., 0.8, 2.4), vec3(1., 0.8, 2.4), None)
    );
    edit(&mut g, "servo('Cabinet',0,1)");
    advance(&mut g, 0.5);
    for (a, b) in moving_matrices(&g).iter().zip(&halfway) {
        assert!(a.abs_diff_eq(*b, 1e-4));
    }
    advance(&mut g, 0.5);
    for (a, b) in moving_matrices(&g).iter().zip(&closed) {
        assert!(a.abs_diff_eq(*b, 1e-4));
    }
}

#[test]
fn local_socket_places_both_mesh_and_contact_in_the_parent_frame() {
    let mut g = hall();
    edit(
        &mut g,
        r#"
        animate('Gate',[
            socket([-1,1,0],box('wood',[1,0,0],[2,2,.12]),{axis:[0,1,0],swing:90,solid:true})
        ],[1.6,0,2.4],{ground:false,face:false,solid:true,pose:0});
    "#,
    );
    let at = vec2(1.6, 2.4);
    let open = vec2(0.6, 1.4);
    assert!(g.fleet.blocked(at, 0.));
    assert!(!g.fleet.blocked(open, 0.));
    assert!(
        g.fleet
            .surface_hit(vec3(2.45, 1.8, 3.5), -Vec3::Z, 2.)
            .is_some()
    );
    edit(&mut g, "servo('Gate',1,.4)");
    advance(&mut g, 0.5);
    assert!(!g.fleet.blocked(at, 0.));
    assert!(g.fleet.blocked(open, 0.));
    assert!(
        g.fleet
            .surface_hit(vec3(1.6, 1.8, 1.4), -Vec3::X, 2.)
            .is_some()
    );
    let before = g.mood.clone();
    assert!(
        g.rule(
            "animate('Out',socket([4,1,0],box('wood',[2,0,0],[1,1,.2])),[1,1,1])",
            0
        )
        .is_err()
    );
    assert_eq!(g.mood, before);
}

#[test]
fn servo_drives_exact_rest_full_intermediate_and_held_states_for_swing_slide_pulse() {
    let mut g = hall();
    // Include non-zero frequency & stagger/phase on joints to confirm pose:0
    // always holds exact authored pivot rest and pose:1 hits exact full stroke.
    edit(
        &mut g,
        r#"animate('Fan',[
            box('wood',[0,.5,0],[.2,1,.2]),
            joint(box('gold',[.4,1,0],[.6,.1,.05]),{pivot:[0,1,0],axis:[0,0,1],swing:60,frequency:2,phase:90}),
            joint(box('gold',[-.4,1,0],[.6,.1,.05]),{pivot:[0,1,0],axis:[0,0,1],swing:-60,frequency:2,phase:180}),
            joint(box('brass',[0,1.2,0],[.2,.2,.2]),{pivot:[0,1.2,0],slide:[0,.5,-.25],pulse:.4,frequency:3,phase:45})
        ],[0,0,3],{ground:false,face:false,solid:false,pose:0})"#,
    );
    let root = Mat4::from_translation(vec3(0., 0., 3.));
    let check_mats = |g: &Game, u: f32| {
        let mats = moving_matrices(g);
        assert_eq!(mats.len(), 4);
        assert!(mats[0].abs_diff_eq(root, 1e-5));
        for (idx, deg) in [(1, 60.0_f32), (2, -60.0_f32)] {
            let p = vec3(0., 1., 0.);
            let q = Quat::from_axis_angle(Vec3::Z, (deg * u).to_radians());
            let expected = root * Mat4::from_scale_rotation_translation(Vec3::ONE, q, p - q * p);
            assert!(
                mats[idx].abs_diff_eq(expected, 1e-4),
                "joint {idx} at u={u}: got {:?} vs {:?}",
                mats[idx],
                expected
            );
        }
        let p = vec3(0., 1.2, 0.);
        let s = 1. + 0.4 * u;
        let expected = root
            * Mat4::from_scale_rotation_translation(
                Vec3::splat(s),
                Quat::IDENTITY,
                p - p * s + vec3(0., 0.5, -0.25) * u,
            );
        assert!(
            mats[3].abs_diff_eq(expected, 1e-4),
            "slide/pulse joint at u={u}: got {:?} vs {:?}",
            mats[3],
            expected
        );
    };

    // At pose:0, holds exact authored pivot rest across ticks with no oscillation.
    close(pose_of(&g, "Fan"), 0.);
    check_mats(&g, 0.);
    advance(&mut g, 1.0);
    close(pose_of(&g, "Fan"), 0.);
    check_mats(&g, 0.);
    assert!(!g.arrived("Fan"));

    // Default duration is 0.6s; onArrival waits for stroke completion.
    edit(&mut g, "servo('Fan',1);onArrival('Fan','w.dark=true')");
    close(pose_of(&g, "Fan"), 0.);
    advance(&mut g, 0.3);
    close(pose_of(&g, "Fan"), 0.5);
    check_mats(&g, 0.5);
    assert!(!g.mood.dark);

    // Pausing mid-stroke freezes progress and delays onArrival until resumed.
    edit(&mut g, "retime('Fan',{rate:0})");
    advance(&mut g, 0.8);
    close(pose_of(&g, "Fan"), 0.5);
    assert!(!g.mood.dark && !g.queue.is_empty());

    edit(&mut g, "retime('Fan',{rate:1})");
    advance(&mut g, 0.3);
    close(pose_of(&g, "Fan"), 1.0);
    check_mats(&g, 1.0);
    assert!(g.mood.dark && g.queue.is_empty());

    // Held at 1.0 indefinitely with zero drift.
    advance(&mut g, 1.2);
    close(pose_of(&g, "Fan"), 1.0);
    check_mats(&g, 1.0);

    // Intermediate fraction holds cleanly.
    edit(&mut g, "servo('Fan',0.25,0.4)");
    advance(&mut g, 0.2);
    close(pose_of(&g, "Fan"), 0.625);
    advance(&mut g, 0.2);
    close(pose_of(&g, "Fan"), 0.25);
    check_mats(&g, 0.25);
    advance(&mut g, 0.5);
    close(pose_of(&g, "Fan"), 0.25);

    // Return to exact 0 rest.
    edit(&mut g, "servo('Fan',0,0.4)");
    advance(&mut g, 0.4);
    close(pose_of(&g, "Fan"), 0.);
    check_mats(&g, 0.);
}

#[test]
fn lever_toggles_fan_and_reverses_stably_from_current_progress() {
    let mut g = hall();
    edit(
        &mut g,
        r#"
        const p=craft('Stand',0,3.3,[box('wood',[0,.55,0],[.22,1.1,.23]),box('brass',[0,1.2,0],[.38,.24,.28])]);
        animate('Plume',hinges([[-.1,1,0],[.1,1,0]],(pt,i)=>
            box('gold',[pt[0]+(i?.25:-.25),pt[1],0],[.5,.08,.04]),
            {axis:[0,0,1],swing:40,stagger:90}),[p.x,0,p.z],{mount:p,solid:false,pose:0});
        interact(p,{label:'Fan',onUse:"self.state^=1;servo('Plume',self.state,.6)"});
    "#,
    );
    close(pose_of(&g, "Plume"), 0.);

    // Pull lever to open, then reverse mid-stroke after 0.2s.
    assert!(g.use_fixture());
    assert_eq!(state(&g), 1);
    advance(&mut g, 0.2);
    let at_reverse = pose_of(&g, "Plume");
    assert!(at_reverse > 0.2 && at_reverse < 0.35, "{at_reverse}");

    // Reversal starts at exact current progress (no snap or jump).
    assert!(g.use_fixture());
    assert_eq!(state(&g), 0);
    assert!((pose_of(&g, "Plume") - at_reverse).abs() < 1e-6);

    // Smoothly decreases monotonically to exact 0 without overshooting.
    let mut prev = at_reverse;
    for _ in 0..36 {
        g.tick();
        let now = pose_of(&g, "Plume");
        assert!(now <= prev + 1e-6 && now >= 0., "{now} after {prev}");
        prev = now;
    }
    close(pose_of(&g, "Plume"), 0.);

    // Rapid repeated reversals stay bounded, continuous and settle cleanly.
    let mut last = 0.0_f32;
    for step in 0..10 {
        assert!(g.use_fixture());
        for _ in 0..5 {
            g.tick();
            let now = pose_of(&g, "Plume");
            assert!(
                now.is_finite() && (0.0..=1.0).contains(&now),
                "step {step}: {now}"
            );
            assert!((now - last).abs() < 0.08, "jump {last} -> {now}");
            last = now;
        }
    }
    let expected_target = state(&g) as f32;
    advance(&mut g, 0.65);
    close(pose_of(&g, "Plume"), expected_target);

    // Relocating and scaling the parent prop preserves live servo pose & stroke.
    edit(&mut g, "servo('Plume',0.75,1.0)");
    advance(&mut g, 0.5);
    let mid = pose_of(&g, "Plume");
    edit(
        &mut g,
        "styleProp('Stand',0,3.3,{scale:2});moveProp('Stand',0,3.3,1,3.3)",
    );
    assert!((pose_of(&g, "Plume") - mid).abs() < 1e-5);
    advance(&mut g, 0.5);
    close(pose_of(&g, "Plume"), 0.75);
}

#[test]
fn servo_syncs_rendering_contact_sight_collision_and_riding() {
    // 1. Solid swinging door: collision, sightline, surface_hit and path safety stay in sync.
    {
        let mut g = hall();
        edit(
            &mut g,
            r#"
            const p=craft('Latch',0,3.3,[box('wood',[0,.55,0],[.22,1.1,.23]),box('brass',[0,1.2,0],[.38,.24,.28])]);
            animate('Door',[
                joint(box('metal',[0,1,0],[2,2,.12]),{pivot:[-1,1,0],axis:[0,1,0],swing:90,solid:true})
            ],[1.6,0,2.4],{ground:false,face:false,solid:true,pose:0});
            interact(p,{label:'Door',onUse:"self.state^=1;servo('Door',self.state,.6)"});
        "#,
        );
        let doorway = vec2(1.6, 2.4);
        let swung = vec2(0.6, 1.4);
        assert!(g.fleet.blocked(doorway, 0.));
        assert!(!g.fleet.blocked(swung, 0.));
        assert!(
            !g.fleet
                .clear_ray(vec3(1.6, 1., 3.5), vec3(1.6, 1., 1.5), None)
        );
        assert!(
            g.fleet
                .surface_hit(vec3(1.6, 1., 3.5), -Vec3::Z, 2.0)
                .is_some()
        );

        // Open door smoothly to 90 degrees.
        assert!(g.use_fixture());
        advance(&mut g, 0.65);
        close(pose_of(&g, "Door"), 1.0);
        assert!(!g.fleet.blocked(doorway, 0.));
        assert!(g.fleet.blocked(swung, 0.));
        assert!(
            g.fleet
                .clear_ray(vec3(1.6, 1., 3.5), vec3(1.6, 1., 1.5), None)
        );
        assert!(
            !g.fleet
                .clear_ray(vec3(1.5, 1., 1.4), vec3(-0.5, 1., 1.4), None)
        );
        assert!(
            g.fleet
                .surface_hit(vec3(1.5, 1., 1.4), -Vec3::X, 2.0)
                .is_some()
        );

        // Instant snap closed while player stands in the doorway must reject atomically.
        g.camera.p = doorway;
        assert!(g.rule("servo('Door',0,0)", 0).is_err());
        close(pose_of(&g, "Door"), 1.0);
        assert!(!g.fleet.blocked(doorway, 0.));

        // Step clear: instant snap closed now succeeds cleanly.
        g.camera.p = vec2(0., 5.2);
        edit(&mut g, "servo('Door',0,0)");
        close(pose_of(&g, "Door"), 0.0);
        assert!(g.fleet.blocked(doorway, 0.));
    }

    // 2. Solid sliding servo platform carries a standing player up and back down.
    {
        let mut g = hall();
        g.camera.p = vec2(0., 3.0);
        edit(
            &mut g,
            r#"animate('Stage',[
                joint(box('metal',[0,.1,0],[2.4,.2,2.4],0),{pivot:[0,.1,0],slide:[0,1.2,0],solid:true})
            ],[0,0,3],{ground:false,face:false,solid:true,pose:0})"#,
        );
        advance(&mut g, 0.2);
        close(g.feet, 0.2);
        assert!(g.fleet.supported(g.camera.p, g.feet));

        edit(&mut g, "servo('Stage',1,0.6)");
        advance(&mut g, 0.3);
        close(g.feet, 0.8);
        advance(&mut g, 0.35);
        close(g.feet, 1.4);
        assert!(g.fleet.supported(g.camera.p, g.feet));

        // Held at top with no drift.
        advance(&mut g, 0.3);
        close(g.feet, 1.4);

        // Lower back to rest.
        edit(&mut g, "servo('Stage',0,0.6)");
        advance(&mut g, 0.65);
        close(g.feet, 0.2);
        assert!(g.fleet.supported(g.camera.p, g.feet));
    }

    // 3. Instant snap cannot seal the player inside a closed box (check_exits).
    {
        let mut g = hall();
        edit(
            &mut g,
            r#"animate('Sides',[
                box('wood',[0,.9,-1.3],[2.7,1.8,.1]),
                box('wood',[-1.3,.9,0],[.1,1.8,2.7]),
                box('wood',[1.3,.9,0],[.1,1.8,2.7])
            ],[0,5.2],{face:false,solid:true,ground:false});
            animate('Back',[
                joint(box('wood',[0,.9,0],[2.7,1.8,.1]),{pivot:[0,.9,0],slide:[0,2.5,0],solid:true})
            ],[0,6.5],{face:false,solid:true,ground:false,pose:1})"#,
        );
        let trapped = g.rule("servo('Back',0,0)", 0).unwrap_err();
        assert!(trapped.to_string().contains("opening"), "{trapped}");
        close(pose_of(&g, "Back"), 1.0);
    }
}

#[test]
fn servo_restpose_undo_redo_and_parked_mount_restore() {
    // 1. Solid door undo/redo matches state and refuses to drop on an occupied doorway.
    {
        let mut g = hall();
        edit(
            &mut g,
            r#"
            const p=craft('Latch',0,3.3,[box('wood',[0,.55,0],[.22,1.1,.23]),box('brass',[0,1.2,0],[.38,.24,.28])]);
            animate('Door',[
                joint(box('metal',[0,1,0],[2,2,.12]),{pivot:[-1,1,0],axis:[0,1,0],swing:90,solid:true})
            ],[1.6,0,2.4],{ground:false,face:false,solid:true,pose:0});
            interact(p,{label:'Door',onUse:"self.state^=1;servo('Door',self.state,.6)"});
        "#,
        );
        let closed = |g: &Game| g.fleet.blocked(vec2(1.6, 2.4), 0.);
        assert!(closed(&g));
        assert!(g.use_fixture());
        advance(&mut g, 0.7);
        assert!(!closed(&g));

        // Occupied doorway rejects undo atomically.
        g.camera.p = vec2(1.6, 2.4);
        assert!(g.replay_edit(false, true).is_err());
        assert_eq!(state(&g), 1);
        assert!(!closed(&g));

        // Step clear: undo restores closed rest pose immediately.
        g.camera.p = vec2(0., 5.2);
        g.replay_edit(false, true).unwrap();
        assert_eq!(state(&g), 0);
        assert!(closed(&g));
        close(pose_of(&g, "Door"), 0.0);

        // Redo restores open pose immediately; undo closes; lever re-opens.
        g.replay_edit(true, true).unwrap();
        assert_eq!(state(&g), 1);
        assert!(!closed(&g));
        close(pose_of(&g, "Door"), 1.0);
        g.replay_edit(false, true).unwrap();
        assert!(closed(&g));
        assert!(g.use_fixture());
        advance(&mut g, 0.7);
        assert!(!closed(&g));
    }

    // 2. Paused mid-stroke mounted servo survives removeProp, unrelated edit,
    //    undoRemoval, history undo/redo, and reversal from the paused fraction.
    {
        let mut g = hall();
        edit(
            &mut g,
            r#"
            const p=craft('Base',0,3.3,[box('wood',[0,.1,0],[.3,.2,.2])]);
            animate('Wing',[
                joint(box('brass',[0,1.2,0],[.6,.12,.12]),{pivot:[0,1.2,0],axis:[0,0,1],swing:80})
            ],[p.x,0,p.z],{solid:false,mount:p,pose:0});
        "#,
        );
        edit(&mut g, "servo('Wing',1,2)");
        advance(&mut g, 1.0);
        edit(&mut g, "retime('Wing',{rate:0})");
        close(pose_of(&g, "Wing"), 0.5);
        let paused_mats = moving_matrices(&g);

        edit(&mut g, "removeProp('Base',0,3.3)");
        assert!(!g.fleet.active());
        edit(&mut g, "w.dark=true");
        edit(&mut g, "undoRemoval()");
        close(pose_of(&g, "Wing"), 0.5);
        assert_eq!(moving_matrices(&g), paused_mats);

        // History undo back across undoRemoval, w.dark, removeProp.
        g.replay_edit(false, true).unwrap();
        assert!(!g.fleet.active());
        g.replay_edit(false, true).unwrap();
        g.replay_edit(false, true).unwrap();
        close(pose_of(&g, "Wing"), 0.5);
        assert_eq!(moving_matrices(&g), paused_mats);

        // Resuming finishes smoothly from 0.5 -> 1.0, and undo restores paused 0.5.
        edit(&mut g, "retime('Wing',{rate:1})");
        close(pose_of(&g, "Wing"), 0.5);
        advance(&mut g, 0.5);
        let mid = pose_of(&g, "Wing");
        assert!(mid > 0.7 && mid < 0.95, "{mid}");
        advance(&mut g, 0.6);
        close(pose_of(&g, "Wing"), 1.0);
        g.replay_edit(false, true).unwrap();
        close(pose_of(&g, "Wing"), 0.5);
        assert_eq!(moving_matrices(&g), paused_mats);

        // Reverse from parked paused pose via undoRemoval() + servo(): starts from 0.5, not 1.0.
        edit(&mut g, "removeProp('Base',0,3.3)");
        edit(&mut g, "undoRemoval();servo('Wing',0,1)");
        close(pose_of(&g, "Wing"), 0.5);
        advance(&mut g, 0.5);
        close(pose_of(&g, "Wing"), 0.25);
        advance(&mut g, 0.55);
        close(pose_of(&g, "Wing"), 0.0);
    }

    // 3. Erasing a mid-stroke servo with onArrival recovers pose & arrival on undo.
    for erase in ["eraseMotion('Wing')", "clearMotion()", "clearProps()"] {
        let mut g = hall();
        edit(
            &mut g,
            r#"
            const p=craft('Base',0,3.3,[box('wood',[0,.1,0],[.3,.2,.2])]);
            animate('Wing',[
                joint(box('brass',[0,1.2,0],[.6,.12,.12]),{pivot:[0,1.2,0],axis:[0,0,1],swing:80})
            ],[p.x,0,p.z],{solid:false,mount:p,pose:0});
        "#,
        );
        edit(&mut g, "servo('Wing',1,1);onArrival('Wing','w.dark=true')");
        advance(&mut g, 0.3);
        let u = pose_of(&g, "Wing");
        assert!(u > 0.15 && u < 0.3, "{u}");
        edit(&mut g, erase);
        assert!(!g.fleet.active());
        g.replay_edit(false, true).unwrap();
        assert!((pose_of(&g, "Wing") - u).abs() < 1e-4, "{erase}");
        advance(&mut g, 0.35);
        assert!(!g.mood.dark);
        advance(&mut g, 0.45);
        assert!(g.mood.dark && g.queue.is_empty(), "{erase}");
        close(pose_of(&g, "Wing"), 1.0);
    }

    // 4. Undoing a mid-stroke reversal restores the interrupted forward stroke.
    {
        let mut g = hall();
        edit(
            &mut g,
            r#"animate('Dial',[
                joint(box('brass',[0,1,0],[.4,.1,.1]),{pivot:[0,1,0],axis:[0,0,1],swing:90})
            ],[0,0,3],{solid:false,pose:0})"#,
        );
        edit(&mut g, "servo('Dial',1,1)");
        advance(&mut g, 0.5);
        close(pose_of(&g, "Dial"), 0.5);
        edit(&mut g, "servo('Dial',0,1)");
        advance(&mut g, 0.25);
        assert!(pose_of(&g, "Dial") < 0.45);
        g.replay_edit(false, true).unwrap();
        close(pose_of(&g, "Dial"), 0.5);
        advance(&mut g, 0.55);
        close(pose_of(&g, "Dial"), 1.0);
    }
}

#[test]
fn servo_respects_time_scale_and_dream_layer_switches() {
    // Time scale scales real time while preserving identical dream-tick progression.
    let run_at = |rate: f64| {
        let mut g = hall();
        edit(
            &mut g,
            &format!(
                r#"timeScale({rate});
                animate('Fan',[
                    joint(box('gold',[.3,1,0],[.6,.1,.05]),{{pivot:[0,1,0],axis:[0,0,1],swing:45}})
                ],[0,0,3],{{solid:false,pose:0}})"#
            ),
        );
        edit(&mut g, "servo('Fan',1,0.6)");
        g.advance(0.3 / rate);
        let mid = pose_of(&g, "Fan");
        let ticks = g.step_no;
        g.advance(0.3 / rate);
        let end = pose_of(&g, "Fan");
        (ticks, mid, end)
    };
    let normal = run_at(1.0);
    assert_eq!(normal.0, 18);
    close(normal.1, 0.5);
    close(normal.2, 1.0);
    for rate in [0.25, 0.5, 2.0] {
        let s = run_at(rate);
        assert_eq!(s.0, normal.0, "rate {rate}");
        close(s.1, normal.1);
        close(s.2, normal.2);
    }

    // Dream layer descent suspends servo stroke and arrival, waking at the exact pose.
    let mut g = scene(SEED);
    g.enable_frame();
    edit(
        &mut g,
        r#"animate('Fan',[
            joint(box('gold',[.3,1,0],[.6,.1,.05]),{pivot:[0,1,0],axis:[0,0,1],swing:45})
        ],[0,0,3],{solid:false,pose:0})"#,
    );
    edit(&mut g, "servo('Fan',1,1.0);onArrival('Fan','w.dark=true')");
    g.advance(0.5);
    close(pose_of(&g, "Fan"), 0.5);
    let before = moving_matrices(&g);
    descend(&mut g, 0);
    assert!(!g.fleet.active() && g.queue.is_empty());
    g.advance(4.0);
    g.wake().unwrap();
    close(pose_of(&g, "Fan"), 0.5);
    assert_eq!(moving_matrices(&g), before);
    assert!(!g.mood.dark && g.queue.ids().len() == 1);
    g.advance(0.45);
    assert!(!g.mood.dark);
    g.advance(0.1);
    close(pose_of(&g, "Fan"), 1.0);
    assert!(g.mood.dark && g.queue.is_empty());
}

#[test]
fn servo_validation_isolation_simultaneous_lift_and_serde_roundtrip() {
    let mut g = hall();
    edit(
        &mut g,
        r#"
        animate('Fan',[
            joint(box('gold',[.3,1,0],[.6,.1,.05]),{pivot:[0,1,0],axis:[0,0,1],swing:45})
        ],[0,0,3],{solid:false,pose:0});
        animate('Plain',box('wood',[0,.5,0],[.4,1,.4]),[2,0,3],{solid:false});
        animate('Pendulum',[
            joint(box('brass',[0,1,0],[.2,.6,.1]),{pivot:[0,1.5,0],axis:[0,0,1],swing:30,frequency:1})
        ],[-2,0,3],{solid:false});
        animate('Cart',rollingWheel('rubber',[0,.25,0],.25),[[-2,-50],[2,-50]],{ground:false,speed:2,travel:'shuttle'});
    "#,
    );
    let before_mood = g.mood.clone();
    let before_summary = g.fleet.summary();
    for bad in [
        "servo('Missing',1)",
        "servo('Plain',1)",
        "servo('Cart',1)",
        "servo('Fan',-0.01)",
        "servo('Fan',1.01)",
        "servo('Fan',NaN)",
        "servo('Fan',Infinity)",
        "servo('Fan','1')",
        "servo('Fan',true)",
        "servo('Fan',0.5,-0.1)",
        "servo('Fan',0.5,30.1)",
        "servo('Fan',0.5,NaN)",
        "servo('Fan',0.5,Infinity)",
        "servo('Fan',0.5,'0.6')",
        "animate('Bad',[joint(box('wood',[0,1,0],[.2,.2,.2]),{swing:30})],[[0,0],[1,0]],{pose:0})",
        "animate('Bad',box('wood',[0,1,0],[.2,.2,.2]),[0,0,3],{pose:0})",
        "animate('Bad',[joint(box('wood',[0,1,0],[.2,.2,.2]),{swing:30})],[0,0,3],{pose:1.5})",
        "animate('Bad',[joint(box('wood',[0,1,0],[.2,.2,.2]),{swing:30})],[0,0,3],{poseSeconds:1})",
    ] {
        assert!(g.rule(&format!("w.dark=true;{bad}"), 0).is_err(), "{bad}");
        assert_eq!(g.mood, before_mood, "{bad}");
        assert_eq!(g.fleet.summary(), before_summary, "{bad}");
    }

    // Existing oscillating joint & rolling shuttle continue unaffected alongside servo.
    assert!(summary_of(&g, "Pendulum")["pose"].is_null());
    assert!(summary_of(&g, "Cart")["pose"].is_null());
    let pend_start = summary_of(&g, "Pendulum")["position"].clone();
    let cart_start = summary_of(&g, "Cart")["distance"].as_f64().unwrap();

    // Simultaneous lift and servo run independently; onArrival waits for both.
    edit(
        &mut g,
        "retime('Fan',{lift:1.2,seconds:0.8});servo('Fan',1,0.4);onArrival('Fan','w.dark=true')",
    );
    advance(&mut g, 0.45);
    close(pose_of(&g, "Fan"), 1.0);
    assert!(!g.mood.dark, "arrival must wait for slower lift slide too");
    assert_ne!(summary_of(&g, "Pendulum")["position"], pend_start);
    assert!(summary_of(&g, "Cart")["distance"].as_f64().unwrap() > cart_start + 0.5);
    advance(&mut g, 0.4);
    assert!(g.mood.dark && g.queue.is_empty());

    // Serde round-trip preserves servo pose/poseSeconds and omits them on non-servo specs.
    let raw = serde_json::to_value(&g.mood.environment.motion).unwrap();
    let arr = raw.as_array().unwrap();
    assert_eq!(arr[0]["pose"], 1.0);
    assert!(arr[0]["poseSeconds"].as_f64().unwrap() > 0.39);
    assert!(arr[1].get("pose").is_none() && arr[1].get("poseSeconds").is_none());
    let roundtrip: Mood = serde_json::from_str(&serde_json::to_string(&g.mood).unwrap()).unwrap();
    assert_eq!(roundtrip.environment.motion, g.mood.environment.motion);

    // Servo unpauses a rate:0 pinned assembly when seconds > 0, and snaps without unpausing when seconds == 0.
    edit(&mut g, "retime('Fan',{rate:0})");
    edit(&mut g, "servo('Fan',0.2,0)");
    close(pose_of(&g, "Fan"), 0.2);
    assert_eq!(summary_of(&g, "Fan")["rate"], 0.0);
    edit(&mut g, "servo('Fan',0.8,0.4)");
    assert_eq!(summary_of(&g, "Fan")["rate"], 1.0);
    advance(&mut g, 0.45);
    close(pose_of(&g, "Fan"), 0.8);

    // Switching an oscillating pinned motion into servo mode and undoing restores oscillation.
    edit(&mut g, "servo('Pendulum',1,0.4)");
    advance(&mut g, 0.45);
    close(pose_of(&g, "Pendulum"), 1.0);
    let held = summary_of(&g, "Pendulum")["position"].clone();
    advance(&mut g, 0.2);
    assert_eq!(summary_of(&g, "Pendulum")["position"], held);
    g.replay_edit(false, true).unwrap();
    assert!(summary_of(&g, "Pendulum")["pose"].is_null());
    let resumed = summary_of(&g, "Pendulum")["position"].clone();
    advance(&mut g, 0.25);
    assert_ne!(summary_of(&g, "Pendulum")["position"], resumed);

    // retime({pose: null}) cleanly returns a servo to continuous oscillation.
    edit(&mut g, "retime('Fan',{pose:null})");
    assert!(summary_of(&g, "Fan")["pose"].is_null());
}

#[test]
fn a_floor_socket_alone_can_be_a_solid_hinged_gate() {
    let mut g = hall();
    g.execute_rule(
        r#"animate("Gate",[
            socket([-.4,.5,0],box("metal",[.4,0,0],[.8,1,.08]),{axis:[0,1,0],swing:90})
        ],[-3,7],{face:false,solid:true,pose:0})"#,
        1,
        Some("Build a hinged gate"),
    )
    .unwrap();
    let spec = serde_json::to_value(&g.mood.environment.motion[0]).unwrap();
    assert_eq!(spec["fit"], true);
    assert_eq!(spec["joints"][0]["solid"], true);
    let at = &spec["route"][0];
    let x = at[0].as_f64().unwrap() as f32;
    let z = at[2].as_f64().unwrap() as f32;
    assert!(g.fleet.blocked(vec2(x, z), 0.));
    edit(&mut g, "servo('Gate',1,0.4)");
    advance(&mut g, 0.45);
    assert!(g.fleet.blocked(vec2(x - 0.4, z - 0.4), 0.));
}

#[test]
fn floor_placed_solid_servo_reserves_its_stroke_and_stays_grounded() {
    let mut g = hall();
    g.execute_rule(
        r#"animate('Gate',[
            box('wood',[-.45,.5,0],[.1,1,.1]),
            joint(box('metal',[0,.5,0],[.8,1,.08]),{pivot:[-.4,.5,0],axis:[0,1,0],swing:90,solid:true})
        ],[-3,7],{face:false,solid:true,pose:0})"#,
        1,
        Some("Build a hinged gate"),
    )
    .unwrap();
    assert_eq!(g.mood.environment.motion[0].name, "Gate");
    close(pose_of(&g, "Gate"), 0.0);
    edit(&mut g, "servo('Gate',1,0.6)");
    advance(&mut g, 0.65);
    close(pose_of(&g, "Gate"), 1.0);
    // Swung leaf remains solid and clear of all present guests.
    assert!(
        g.people
            .iter()
            .enumerate()
            .all(|(i, a)| !g.set.present[i] || !g.fleet.blocked(a.pos, a.floor))
    );
}

#[test]
fn same_rule_animate_servo_and_arrival_strokes_from_zero_and_fires_once() {
    let mut g = hall();
    edit(
        &mut g,
        r#"
        animate('Gate',[
            joint(box('metal',[0,1,0],[2,2,.12]),{pivot:[-1,1,0],axis:[0,1,0],swing:90,solid:true})
        ],[1.6,0,2.4],{ground:false,face:false,solid:true,pose:0});
        servo('Gate',1,.6);
        onArrival('Gate','w.snow=Math.min(1,(w.snow||0)+.5)');
    "#,
    );
    let doorway = vec2(1.6, 2.4);
    let swung = vec2(0.6, 1.4);
    // Starts closed at pose 0 and waits for the full stroke before opening/arriving.
    close(pose_of(&g, "Gate"), 0.0);
    assert!(g.fleet.blocked(doorway, 0.));
    assert!(!g.fleet.blocked(swung, 0.));
    assert_eq!(g.mood.snow, 0.0);
    assert_eq!(g.queue.ids().len(), 1);

    advance(&mut g, 0.3);
    close(pose_of(&g, "Gate"), 0.5);
    assert_eq!(g.mood.snow, 0.0);
    assert_eq!(g.queue.ids().len(), 1);

    advance(&mut g, 0.35);
    close(pose_of(&g, "Gate"), 1.0);
    assert!(!g.fleet.blocked(doorway, 0.));
    assert!(g.fleet.blocked(swung, 0.));
    assert!((g.mood.snow - 0.5).abs() < 1e-6);
    assert!(g.queue.is_empty());

    // Remains open and never fires arrival a second time.
    advance(&mut g, 0.5);
    close(pose_of(&g, "Gate"), 1.0);
    assert!((g.mood.snow - 0.5).abs() < 1e-6);

    // Erasing and undoing after settling restores the open pose without replaying the stroke.
    edit(&mut g, "eraseMotion('Gate')");
    assert!(!g.fleet.active());
    g.replay_edit(false, true).unwrap();
    close(pose_of(&g, "Gate"), 1.0);
    assert!(!g.fleet.blocked(doorway, 0.));

    // Replacing an existing settled pose:1 motion in one rule with pose:0 + servo(1,.6) strokes from 0.
    edit(
        &mut g,
        r#"animate('Leaf',[
            joint(box('gold',[.3,1,0],[.6,.1,.05]),{pivot:[0,1,0],axis:[0,0,1],swing:60})
        ],[0,0,3],{solid:false,pose:1})"#,
    );
    close(pose_of(&g, "Leaf"), 1.0);
    edit(
        &mut g,
        r#"
        animate('Leaf',[
            joint(box('gold',[.3,1,0],[.6,.1,.05]),{pivot:[0,1,0],axis:[0,0,1],swing:60})
        ],[0,0,3],{solid:false,pose:0});
        servo('Leaf',1,.6);
        onArrival('Leaf','w.dark=true');
    "#,
    );
    close(pose_of(&g, "Leaf"), 0.0);
    assert!(!g.mood.dark);
    advance(&mut g, 0.3);
    close(pose_of(&g, "Leaf"), 0.5);
    assert!(!g.mood.dark);
    advance(&mut g, 0.35);
    close(pose_of(&g, "Leaf"), 1.0);
    assert!(g.mood.dark && g.queue.is_empty());
}

#[test]
fn mid_stroke_snap_and_stop_resolve_arrival_while_settled_noop_does_not() {
    // 1. Mid-stroke snap to end resolves queued onArrival on the next tick.
    {
        let mut g = hall();
        edit(
            &mut g,
            r#"animate('Fan',[
                joint(box('gold',[.3,1,0],[.6,.1,.05]),{pivot:[0,1,0],axis:[0,0,1],swing:60})
            ],[0,0,3],{solid:false,pose:0})"#,
        );
        edit(&mut g, "servo('Fan',1,1);onArrival('Fan','w.dark=true')");
        advance(&mut g, 0.3);
        assert!(!g.mood.dark && !g.queue.is_empty());
        edit(&mut g, "servo('Fan',1,0)");
        close(pose_of(&g, "Fan"), 1.0);
        g.tick();
        assert!(g.mood.dark && g.queue.is_empty());

        // Arrival edge clears after one tick; a later onArrival does not spuriously fire.
        edit(&mut g, "onArrival('Fan','w.snow=1')");
        advance(&mut g, 0.2);
        assert_eq!(g.mood.snow, 0.0);
        assert_eq!(g.queue.ids().len(), 1);
    }

    // 2. Mid-stroke snap while paused (rate:0) still resolves arrival without unpausing.
    {
        let mut g = hall();
        edit(
            &mut g,
            r#"animate('Fan',[
                joint(box('gold',[.3,1,0],[.6,.1,.05]),{pivot:[0,1,0],axis:[0,0,1],swing:60})
            ],[0,0,3],{solid:false,pose:0})"#,
        );
        edit(&mut g, "servo('Fan',1,1);onArrival('Fan','w.dark=true')");
        advance(&mut g, 0.3);
        edit(&mut g, "retime('Fan',{rate:0})");
        edit(&mut g, "servo('Fan',1,0)");
        close(pose_of(&g, "Fan"), 1.0);
        assert_eq!(summary_of(&g, "Fan")["rate"], 0.0);
        g.tick();
        assert!(g.mood.dark && g.queue.is_empty());
    }

    // 3. Stopping at current progress mid-stroke resolves arrival.
    {
        let mut g = hall();
        edit(
            &mut g,
            r#"animate('Fan',[
                joint(box('gold',[.3,1,0],[.6,.1,.05]),{pivot:[0,1,0],axis:[0,0,1],swing:60})
            ],[0,0,3],{solid:false,pose:0})"#,
        );
        edit(&mut g, "servo('Fan',1,1);onArrival('Fan','w.dark=true')");
        advance(&mut g, 0.5);
        close(pose_of(&g, "Fan"), 0.5);
        assert!(!g.mood.dark);
        edit(&mut g, "servo('Fan',0.5,0.6)");
        close(pose_of(&g, "Fan"), 0.5);
        g.tick();
        assert!(g.mood.dark && g.queue.is_empty());
    }

    // 4. Mid-stroke snap while a slower lift is still running waits for the lift.
    {
        let mut g = hall();
        edit(
            &mut g,
            r#"animate('Fan',[
                joint(box('gold',[.3,1,0],[.6,.1,.05]),{pivot:[0,1,0],axis:[0,0,1],swing:60})
            ],[0,0,3],{solid:false,pose:0})"#,
        );
        edit(
            &mut g,
            "retime('Fan',{lift:1.2,seconds:0.8});servo('Fan',1,0.6);onArrival('Fan','w.dark=true')",
        );
        advance(&mut g, 0.2);
        edit(&mut g, "servo('Fan',1,0)");
        close(pose_of(&g, "Fan"), 1.0);
        advance(&mut g, 0.2);
        assert!(!g.mood.dark && !g.queue.is_empty());
        advance(&mut g, 0.45);
        assert!(g.mood.dark && g.queue.is_empty());
    }

    // 5. Settled snap to a new pose resolves arrival, while settled no-op does NOT.
    {
        let mut g = hall();
        edit(
            &mut g,
            r#"animate('Fan',[
                joint(box('gold',[.3,1,0],[.6,.1,.05]),{pivot:[0,1,0],axis:[0,0,1],swing:60})
            ],[0,0,3],{solid:false,pose:0})"#,
        );
        // No-op on settled pose:0 must NOT resolve arrival.
        edit(&mut g, "servo('Fan',0,0.6);onArrival('Fan','w.dark=true')");
        advance(&mut g, 0.2);
        assert!(!g.mood.dark && !g.queue.is_empty());

        // Snap from settled 0 to different pose 1 DOES resolve arrival.
        edit(&mut g, "servo('Fan',1,0)");
        close(pose_of(&g, "Fan"), 1.0);
        g.tick();
        assert!(g.mood.dark && g.queue.is_empty());

        // Settled at 0 after timed stroke: redundant servo('Fan',0,0) is a no-op, no arrival.
        edit(&mut g, "servo('Fan',0,0.4)");
        advance(&mut g, 0.45);
        assert!(g.rule("servo('Fan',0,0)", 0).is_err());
        edit(&mut g, "servo('Fan',0,0.4);onArrival('Fan','w.snow=1')");
        advance(&mut g, 0.2);
        assert_eq!(g.mood.snow, 0.0);
        assert_eq!(g.queue.ids().len(), 1);
    }
}

#[test]
fn undoing_erase_on_delayed_stroke_resumes_saved_age_without_replaying_delay() {
    for erase in ["eraseMotion('Wing')", "clearMotion()", "clearProps()"] {
        // A. Erased partway through delay: undo resumes remaining delay, not full delay.
        {
            let mut g = hall();
            edit(
                &mut g,
                r#"
                const p=craft('Base',0,3.3,[box('wood',[0,.1,0],[.3,.2,.2])]);
                animate('Wing',[
                    joint(box('brass',[0,1.2,0],[.6,.12,.12]),{pivot:[0,1.2,0],axis:[0,0,1],swing:80})
                ],[p.x,0,p.z],{solid:false,mount:p,pose:0,delay:1.0});
                servo('Wing',1,1.0);
                onArrival('Wing','w.dark=true');
            "#,
            );
            advance(&mut g, 0.6);
            close(pose_of(&g, "Wing"), 0.0);
            edit(&mut g, erase);
            assert!(!g.fleet.active());
            g.replay_edit(false, true).unwrap();
            close(pose_of(&g, "Wing"), 0.0);
            // Still 0.4s of delay remaining.
            advance(&mut g, 0.35);
            close(pose_of(&g, "Wing"), 0.0);
            assert!(!g.mood.dark);
            // 0.55s later -> 0.5s into stroke (would still be 0.0 if 1.0s delay replayed).
            advance(&mut g, 0.55);
            close(pose_of(&g, "Wing"), 0.5);
            assert!(!g.mood.dark);
            advance(&mut g, 0.55);
            close(pose_of(&g, "Wing"), 1.0);
            assert!(g.mood.dark && g.queue.is_empty(), "mid-delay {erase}");
        }

        // B. Erased after delay elapsed (mid-stroke): undo resumes stroke immediately.
        {
            let mut g = hall();
            edit(
                &mut g,
                r#"
                const p=craft('Base',0,3.3,[box('wood',[0,.1,0],[.3,.2,.2])]);
                animate('Wing',[
                    joint(box('brass',[0,1.2,0],[.6,.12,.12]),{pivot:[0,1.2,0],axis:[0,0,1],swing:80})
                ],[p.x,0,p.z],{solid:false,mount:p,pose:0,delay:1.0});
                servo('Wing',1,1.0);
                onArrival('Wing','w.dark=true');
            "#,
            );
            advance(&mut g, 1.3);
            let u = pose_of(&g, "Wing");
            assert!(u > 0.15 && u < 0.3, "{erase}: {u}");
            edit(&mut g, erase);
            assert!(!g.fleet.active());
            g.replay_edit(false, true).unwrap();
            assert!((pose_of(&g, "Wing") - u).abs() < 1e-4, "{erase}");
            advance(&mut g, 0.35);
            assert!(
                pose_of(&g, "Wing") > u + 0.3,
                "post-delay {erase} replayed delay: {}",
                pose_of(&g, "Wing")
            );
            assert!(!g.mood.dark);
            advance(&mut g, 0.4);
            close(pose_of(&g, "Wing"), 1.0);
            assert!(g.mood.dark && g.queue.is_empty(), "post-delay {erase}");
        }
    }
}

#[test]
fn oscillating_to_servo_blends_from_sampled_waves_including_zero_and_phased_joints() {
    let joint_mat = |root: Mat4, pivot: Vec3, deg: f32| {
        let q = Quat::from_axis_angle(Vec3::Z, deg.to_radians());
        root * Mat4::from_scale_rotation_translation(Vec3::ONE, q, pivot - q * pivot)
    };

    // 1. Single oscillating joint commanding 0 blends from sampled +1.0 without snapping.
    {
        let mut g = hall();
        edit(
            &mut g,
            r#"animate('Pend',[
                joint(box('brass',[0,1,0],[.2,.6,.1]),{pivot:[0,1.5,0],axis:[0,0,1],swing:60,frequency:1,phase:0})
            ],[0,0,3],{ground:false,face:false,solid:false})"#,
        );
        advance(&mut g, 0.25);
        let before = moving_matrices(&g);
        let root = Mat4::from_translation(vec3(0., 0., 3.));
        assert!(before[0].abs_diff_eq(joint_mat(root, vec3(0., 1.5, 0.), 60.), 1e-3));

        edit(
            &mut g,
            "servo('Pend',0,0.4);onArrival('Pend','w.dark=true')",
        );
        // Exact continuity at transition start (no snap to 0).
        let at_start = moving_matrices(&g);
        assert!(at_start[0].abs_diff_eq(before[0], 1e-4));
        close(pose_of(&g, "Pend"), 1.0);
        assert!(!g.mood.dark);

        advance(&mut g, 0.2);
        close(pose_of(&g, "Pend"), 0.5);
        assert!(moving_matrices(&g)[0].abs_diff_eq(joint_mat(root, vec3(0., 1.5, 0.), 30.), 1e-3));
        assert!(!g.mood.dark);

        advance(&mut g, 0.25);
        close(pose_of(&g, "Pend"), 0.0);
        assert!(moving_matrices(&g)[0].abs_diff_eq(root, 1e-4));
        assert!(g.mood.dark && g.queue.is_empty());
    }

    // 2. Differently phased joints blend independently from their actual sampled waves to 0,
    //    support snap-free mid-blend reversal, and survive mid-blend erase undo.
    {
        let mut g = hall();
        edit(
            &mut g,
            r#"animate('Phased',[
                joint(box('gold',[-.3,1,0],[.4,.1,.05]),{pivot:[0,1,0],axis:[0,0,1],swing:45,frequency:1,phase:0}),
                joint(box('gold',[0,1.2,0],[.4,.1,.05]),{pivot:[0,1.2,0],axis:[0,0,1],swing:45,frequency:1,phase:90}),
                joint(box('gold',[.3,1.4,0],[.4,.1,.05]),{pivot:[0,1.4,0],axis:[0,0,1],swing:45,frequency:1,phase:180})
            ],[0,0,3],{ground:false,face:false,solid:false})"#,
        );
        advance(&mut g, 0.25);
        let root = Mat4::from_translation(vec3(0., 0., 3.));
        let pivots = [vec3(0., 1., 0.), vec3(0., 1.2, 0.), vec3(0., 1.4, 0.)];
        let before = moving_matrices(&g);
        assert_eq!(before.len(), 3);
        // At t=0.25s, phases 0/90/180 produce waves +1, 0, -1 -> +45°, 0°, -45°.
        for (i, deg) in [45.0_f32, 0.0, -45.0].into_iter().enumerate() {
            assert!(
                before[i].abs_diff_eq(joint_mat(root, pivots[i], deg), 1e-3),
                "joint {i} pre-servo"
            );
        }

        // Command target 0: mean of (+1, 0, -1) is 0, yet every joint blends smoothly without snap.
        edit(
            &mut g,
            "servo('Phased',0,0.4);onArrival('Phased','w.dark=true')",
        );
        let at_start = moving_matrices(&g);
        for i in 0..3 {
            assert!(
                at_start[i].abs_diff_eq(before[i], 1e-4),
                "joint {i} snapped at servo start"
            );
        }

        // Halfway through blend to 0: joints sit at +22.5°, 0°, -22.5°.
        advance(&mut g, 0.2);
        let mid = moving_matrices(&g);
        for (i, deg) in [22.5_f32, 0.0, -22.5].into_iter().enumerate() {
            assert!(
                mid[i].abs_diff_eq(joint_mat(root, pivots[i], deg), 1e-3),
                "joint {i} mid-blend"
            );
        }
        assert!(!g.mood.dark);

        // Mid-blend erase + undo preserves per-joint progress without snapping.
        edit(&mut g, "eraseMotion('Phased')");
        g.replay_edit(false, true).unwrap();
        let restored = moving_matrices(&g);
        for i in 0..3 {
            assert!(restored[i].abs_diff_eq(mid[i], 1e-4), "joint {i} restored");
        }

        // Reverse mid-blend toward 1.0: starts from exact (+22.5°, 0°, -22.5°), no snap.
        edit(&mut g, "servo('Phased',1,0.4)");
        let at_rev = moving_matrices(&g);
        for i in 0..3 {
            assert!(
                at_rev[i].abs_diff_eq(mid[i], 1e-4),
                "joint {i} snapped on mid-blend reversal"
            );
        }

        advance(&mut g, 0.45);
        let end = moving_matrices(&g);
        for i in 0..3 {
            assert!(
                end[i].abs_diff_eq(joint_mat(root, pivots[i], 45.), 1e-3),
                "joint {i} end pose"
            );
        }
        close(pose_of(&g, "Phased"), 1.0);
        assert!(g.mood.dark && g.queue.is_empty());
    }
}

#[test]
fn redundant_settled_servo_skips_history_and_retime_pose_undefined_is_noop() {
    let mut g = hall();
    edit(
        &mut g,
        r#"
        animate('Fan',[
            joint(box('gold',[.3,1,0],[.6,.1,.05]),{pivot:[0,1,0],axis:[0,0,1],swing:45})
        ],[0,0,3],{solid:false,pose:0});
        animate('Pend',[
            joint(box('brass',[0,1,0],[.2,.6,.1]),{pivot:[0,1.5,0],axis:[0,0,1],swing:30,frequency:1})
        ],[-2,0,3],{solid:false});
    "#,
    );

    // Redundant servo() and retime() on settled pose:0 report no visible change
    // and push no history steps.
    for noop in [
        "servo('Fan',0)",
        "servo('Fan',0,0.6)",
        "servo('Fan',0,0)",
        "retime('Fan',{pose:0})",
        "retime('Fan',{pose:undefined})",
        "retime('Pend',{pose:undefined})",
    ] {
        let err = g.rule(noop, 0).unwrap_err();
        assert!(
            err.to_string().contains("No visible change"),
            "{noop}: {err}"
        );
    }
    close(pose_of(&g, "Fan"), 0.0);
    assert!(summary_of(&g, "Pend")["pose"].is_null());

    // A single undo removes both motions, proving none of the no-op calls pushed history.
    g.replay_edit(false, true).unwrap();
    assert!(!g.fleet.active());
    g.replay_edit(true, true).unwrap();
    close(pose_of(&g, "Fan"), 0.0);

    // Settled timed servo: repeating the same or different duration skips history.
    edit(&mut g, "servo('Fan',1,0.6)");
    advance(&mut g, 0.65);
    close(pose_of(&g, "Fan"), 1.0);
    for noop in [
        "servo('Fan',1,0.6)",
        "servo('Fan',1,0.3)",
        "servo('Fan',1,0)",
        "retime('Fan',{pose:undefined})",
    ] {
        let err = g.rule(noop, 0).unwrap_err();
        assert!(
            err.to_string().contains("No visible change"),
            "{noop}: {err}"
        );
    }
    g.replay_edit(false, true).unwrap();
    close(pose_of(&g, "Fan"), 0.0);

    // Settled snap (seconds:0): subsequent redundant servo with any duration skips history.
    edit(&mut g, "servo('Fan',1,0)");
    close(pose_of(&g, "Fan"), 1.0);
    let err = g.rule("servo('Fan',1,0.6)", 0).unwrap_err();
    assert!(err.to_string().contains("No visible change"), "{err}");
    g.replay_edit(false, true).unwrap();
    close(pose_of(&g, "Fan"), 0.0);

    // Combined with a real edit, redundant servo / pose:undefined leaves pose intact.
    edit(
        &mut g,
        "w.dark=true;servo('Fan',0,0.6);retime('Pend',{pose:undefined})",
    );
    assert!(g.mood.dark);
    close(pose_of(&g, "Fan"), 0.0);
    assert!(summary_of(&g, "Pend")["pose"].is_null());
    g.replay_edit(false, true).unwrap();
    assert!(!g.mood.dark);

    // retime({pose: undefined, rate: 0}) preserves pose while applying other fields.
    edit(&mut g, "retime('Fan',{pose:undefined,rate:0})");
    close(pose_of(&g, "Fan"), 0.0);
    assert_eq!(summary_of(&g, "Fan")["rate"], 0.0);

    // retime({pose: undefined, route: ...}) unpins cleanly and clears pose fields.
    edit(&mut g, "retime('Fan',{pose:undefined,route:[[0,0],[4,0]]})");
    assert!(summary_of(&g, "Fan")["pose"].is_null());

    // Invalid poseFrom is rejected atomically.
    let before = g.mood.clone();
    for bad in [
        "animate('Bad',[joint(box('wood',[0,1,0],[.2,.2,.2]),{swing:30})],[0,0,3],{poseFrom:0})",
        "animate('Bad',[joint(box('wood',[0,1,0],[.2,.2,.2]),{swing:30})],[0,0,3],{pose:0,poseFrom:1.5})",
        "animate('Bad',[joint(box('wood',[0,1,0],[.2,.2,.2]),{swing:30})],[0,0,3],{poseResume:1})",
    ] {
        assert!(g.rule(bad, 0).is_err(), "{bad}");
        assert_eq!(g.mood, before, "{bad}");
    }
}

#[test]
fn oscillator_retime_to_stowed_socket_clamps_scale_and_strokes_cleanly() {
    // 1. Switching an oscillator at phase -1 to a stowed-only socket (0.5 and 0.08)
    //    never yields a singular or negative matrix and strokes smoothly to target.
    for stowed in [0.5_f32, 0.08_f32] {
        let mut g = hall();
        edit(
            &mut g,
            r#"animate('Osc',[
                joint(box('brass',[0,1,0],[.2,.6,.1]),{pivot:[0,1.5,0],axis:[0,0,1],swing:60,frequency:1,phase:0})
            ],[0,0,3],{ground:false,face:false,solid:true})"#,
        );
        // t = 0.75s -> sin(2*pi*1*0.75) = -1.0.
        advance(&mut g, 0.75);
        edit(
            &mut g,
            &format!(
                r#"retime('Osc',{{
                    parts:[socket([0,1,0],box('wood',[0,.5,0],[.3,1,.3]),{{stowed:{stowed},solid:true}})],
                    pose:1,poseSeconds:1
                }});
                onArrival('Osc','w.dark=true')"#
            ),
        );
        let at_start = moving_matrices(&g);
        assert_eq!(at_start.len(), 1);
        assert!(
            at_start[0].is_finite() && at_start[0].determinant() > 0.,
            "stowed={stowed}"
        );
        close(at_start[0].y_axis.length(), stowed);
        close(pose_of(&g, "Osc"), 0.0);
        assert!(!g.mood.dark);
        // Ray query against the stowed solid mesh stays valid (invertible transform).
        let _ = g
            .fleet
            .clear_ray(vec3(-1., 1.2, 3.), vec3(1., 1.2, 3.), None);

        advance(&mut g, 0.5);
        let at_mid = moving_matrices(&g);
        assert!(at_mid[0].determinant() > 0., "stowed={stowed} mid");
        close(at_mid[0].y_axis.length(), stowed + (1. - stowed) * 0.5);
        close(pose_of(&g, "Osc"), 0.5);
        assert!(!g.mood.dark);

        advance(&mut g, 0.55);
        let at_end = moving_matrices(&g);
        close(at_end[0].y_axis.length(), 1.0);
        close(pose_of(&g, "Osc"), 1.0);
        assert!(g.mood.dark && g.queue.is_empty(), "stowed={stowed}");
    }

    // 2. Mid-blend from negative oscillating wave -> retime to stowed socket clamps stowed start >= 0
    //    while keeping non-stowed sibling smooth.
    {
        let mut g = hall();
        edit(
            &mut g,
            r#"animate('Pair',[
                joint(box('brass',[-.3,1,0],[.2,.6,.1]),{pivot:[-.3,1.5,0],axis:[0,0,1],swing:60,frequency:1,phase:0}),
                joint(box('brass',[.3,1,0],[.2,.6,.1]),{pivot:[.3,1.5,0],axis:[0,0,1],swing:60,frequency:1,phase:180})
            ],[0,0,3],{ground:false,face:false,solid:false})"#,
        );
        // At t = 0.75s: joint 0 is at wave -1.0, joint 1 is at wave +1.0.
        advance(&mut g, 0.75);
        edit(&mut g, "servo('Pair',0,1)");
        advance(&mut g, 0.1);
        edit(
            &mut g,
            r#"retime('Pair',{
                parts:[
                    socket([-.3,1,0],box('wood',[0,.5,0],[.2,.6,.2]),{stowed:.5}),
                    socket([.3,1,0],box('brass',[0,.5,0],[.2,.6,.1]),{axis:[0,0,1],swing:60})
                ],
                pose:1,poseSeconds:1
            })"#,
        );
        let start = moving_matrices(&g);
        assert_eq!(start.len(), 2);
        assert!(start[0].determinant() > 0.);
        close(start[0].y_axis.length(), 0.5);
        advance(&mut g, 1.05);
        let end = moving_matrices(&g);
        close(end[0].y_axis.length(), 1.0);
        close(pose_of(&g, "Pair"), 1.0);
    }

    // 3. Changing joint count from 2 oscillators to 1 stowed-only socket at t=0.25s
    //    (where sin = +1) still starts stowed at 0 and strokes cleanly to 1.
    {
        let mut g = hall();
        edit(
            &mut g,
            r#"animate('Morph',[
                joint(box('brass',[-.3,1,0],[.2,.6,.1]),{pivot:[-.3,1.5,0],axis:[0,0,1],swing:60,frequency:1,phase:0}),
                joint(box('brass',[.3,1,0],[.2,.6,.1]),{pivot:[.3,1.5,0],axis:[0,0,1],swing:60,frequency:1,phase:0})
            ],[0,0,3],{ground:false,face:false,solid:false})"#,
        );
        advance(&mut g, 0.25);
        edit(
            &mut g,
            r#"retime('Morph',{
                parts:[socket([0,1,0],box('wood',[0,.5,0],[.3,1,.3]),{stowed:.5})],
                pose:1,poseSeconds:1
            });
            onArrival('Morph','w.dark=true')"#,
        );
        let start = moving_matrices(&g);
        close(start[0].y_axis.length(), 0.5);
        close(pose_of(&g, "Morph"), 0.0);
        advance(&mut g, 1.05);
        close(moving_matrices(&g)[0].y_axis.length(), 1.0);
        assert!(g.mood.dark && g.queue.is_empty());
    }
}

#[test]
fn replacing_same_name_servo_honors_pose_from_without_replaying_ongoing_edits() {
    let mut g = hall();
    // Create initial assembly with same-rule pose:0 + servo(1, .6) (sets poseFrom: 0 on spec).
    edit(
        &mut g,
        r#"
        animate('Leaf',[
            joint(box('gold',[.3,1,0],[.6,.1,.05]),{pivot:[0,1,0],axis:[0,0,1],swing:60})
        ],[0,0,3],{solid:false,pose:0});
        servo('Leaf',1,.6);
    "#,
    );
    advance(&mut g, 0.65);
    close(pose_of(&g, "Leaf"), 1.0);

    // 1. Replacing same-name assembly with a new assembly via same-rule animate({pose:0})+servo(1,.6)
    //    must stroke from 0 -> 1 and fire onArrival (not skip stroke / hang arrival).
    edit(
        &mut g,
        r#"
        animate('Leaf',[
            joint(box('brass',[.4,1,0],[.8,.12,.06]),{pivot:[0,1,0],axis:[0,0,1],swing:75})
        ],[0,0,3],{solid:false,pose:0});
        servo('Leaf',1,.6);
        onArrival('Leaf','w.dark=true');
    "#,
    );
    close(pose_of(&g, "Leaf"), 0.0);
    assert!(!g.mood.dark && g.queue.ids().len() == 1);
    advance(&mut g, 0.3);
    close(pose_of(&g, "Leaf"), 0.5);
    assert!(!g.mood.dark);
    advance(&mut g, 0.35);
    close(pose_of(&g, "Leaf"), 1.0);
    assert!(g.mood.dark && g.queue.is_empty());

    // Undo restores the previous assembly already settled at 1.0 without replaying its stroke.
    g.replay_edit(false, true).unwrap();
    close(pose_of(&g, "Leaf"), 1.0);
    g.replay_edit(true, true).unwrap();
    close(pose_of(&g, "Leaf"), 1.0);

    // 2. Ongoing edits on a settled same-rule servo do NOT replay stale poseFrom.
    edit(
        &mut g,
        r#"retime('Leaf',{
            parts:[joint(box('wood',[.35,1,0],[.7,.12,.06]),{pivot:[0,1,0],axis:[0,0,1],swing:50})]
        })"#,
    );
    close(pose_of(&g, "Leaf"), 1.0);

    // Re-create via same-rule animate+servo, then test reshapeMotion and mid-stroke retime({parts}).
    edit(
        &mut g,
        r#"
        animate('Leaf',[
            box('wood',[0,.5,0],[.2,1,.2]),
            joint(box('gold',[.3,1,0],[.6,.1,.05]),{pivot:[0,1,0],axis:[0,0,1],swing:60})
        ],[0,0,3],{solid:false,pose:0});
        servo('Leaf',1,1.0);
    "#,
    );
    advance(&mut g, 0.5);
    close(pose_of(&g, "Leaf"), 0.5);
    // Ongoing retime({parts}) mid-stroke preserves progress at 0.5 without restarting from 0.
    edit(
        &mut g,
        r#"retime('Leaf',{
            parts:[
                box('wood',[0,.5,0],[.2,1,.2]),
                joint(box('brass',[.35,1,0],[.7,.1,.05]),{pivot:[0,1,0],axis:[0,0,1],swing:60})
            ]
        })"#,
    );
    close(pose_of(&g, "Leaf"), 0.5);
    advance(&mut g, 0.55);
    close(pose_of(&g, "Leaf"), 1.0);

    // Settled reshapeMotion on same-rule servo keeps settled pose 1.0.
    edit(
        &mut g,
        r#"
        animate('Leaf',[
            box('wood',[0,.5,0],[.2,1,.2]),
            joint(box('gold',[.3,1,0],[.6,.1,.05]),{pivot:[0,1,0],axis:[0,0,1],swing:60})
        ],[0,0,3],{solid:false,pose:0});
        servo('Leaf',1,.4);
    "#,
    );
    advance(&mut g, 0.45);
    close(pose_of(&g, "Leaf"), 1.0);
    edit(
        &mut g,
        "reshapeMotion('Leaf',(body,joints)=>{joints[0].swing=80})",
    );
    close(pose_of(&g, "Leaf"), 1.0);

    // 3. Explicit poseFrom on an assembly-changing retime IS honored.
    edit(
        &mut g,
        r#"
        retime('Leaf',{
            parts:[joint(box('metal',[.3,1,0],[.6,.1,.05]),{pivot:[0,1,0],axis:[0,0,1],swing:45})],
            pose:1,poseFrom:0,poseSeconds:.6
        });
        onArrival('Leaf','w.snow=1');
    "#,
    );
    close(pose_of(&g, "Leaf"), 0.0);
    advance(&mut g, 0.3);
    close(pose_of(&g, "Leaf"), 0.5);
    assert_eq!(g.mood.snow, 0.0);
    advance(&mut g, 0.35);
    close(pose_of(&g, "Leaf"), 1.0);
    assert_eq!(g.mood.snow, 1.0);
    assert!(g.queue.is_empty());
}

#[test]
fn redundant_servo_on_settled_paused_motion_stays_paused_while_resuming_and_reversals_work() {
    let mut g = hall();
    edit(
        &mut g,
        r#"
        animate('Static',[
            joint(box('gold',[.3,1,0],[.6,.1,.05]),{pivot:[0,1,0],axis:[0,0,1],swing:45})
        ],[-1,0,3],{solid:false,pose:1,rate:0});
        animate('Stroked',[
            joint(box('brass',[.3,1,0],[.6,.1,.05]),{pivot:[0,1,0],axis:[0,0,1],swing:45})
        ],[1,0,3],{solid:false,pose:0});
    "#,
    );
    edit(&mut g, "servo('Stroked',1,0.6)");
    advance(&mut g, 0.65);
    close(pose_of(&g, "Stroked"), 1.0);
    edit(&mut g, "retime('Stroked',{rate:0})");
    assert_eq!(summary_of(&g, "Static")["rate"], 0.0);
    assert_eq!(summary_of(&g, "Stroked")["rate"], 0.0);

    // 1. Redundant servo to current pose on BOTH settled paused motions is a no-op and stays paused.
    for cmd in [
        "servo('Static',1,0.6)",
        "servo('Static',1,0.3)",
        "servo('Static',1,0)",
        "servo('Stroked',1,0.6)",
        "servo('Stroked',1,0.3)",
        "servo('Stroked',1,0)",
        "retime('Stroked',{rate:0})",
    ] {
        let err = g.rule(cmd, 0).unwrap_err();
        assert!(
            err.to_string().contains("No visible change"),
            "{cmd}: {err}"
        );
        assert_eq!(summary_of(&g, "Static")["rate"], 0.0, "{cmd}");
        assert_eq!(summary_of(&g, "Stroked")["rate"], 0.0, "{cmd}");
    }

    // Combined with a real edit, redundant servo still keeps settled paused motion paused.
    edit(&mut g, "w.dark=true;servo('Stroked',1,0.6)");
    assert!(g.mood.dark);
    assert_eq!(summary_of(&g, "Stroked")["rate"], 0.0);
    close(pose_of(&g, "Stroked"), 1.0);
    g.replay_edit(false, true).unwrap();
    assert!(!g.mood.dark);
    assert_eq!(summary_of(&g, "Stroked")["rate"], 0.0);

    // Starting a paused stroke via retime({pose:0,poseSeconds:1}) stays paused,
    // and then servo('Stroked',0,1) resumes that mid-stroke cleanly.
    edit(&mut g, "retime('Stroked',{pose:0,poseSeconds:1})");
    assert_eq!(summary_of(&g, "Stroked")["rate"], 0.0);
    advance(&mut g, 0.3);
    close(pose_of(&g, "Stroked"), 1.0);
    edit(
        &mut g,
        "servo('Stroked',0,1);onArrival('Stroked','w.dark=true')",
    );
    assert_eq!(summary_of(&g, "Stroked")["rate"], 1.0);
    advance(&mut g, 0.5);
    close(pose_of(&g, "Stroked"), 0.5);
    assert!(!g.mood.dark);
    // Re-pausing an already-resumed stroke via retime({rate:0}) pauses cleanly.
    edit(&mut g, "retime('Stroked',{rate:0})");
    assert_eq!(summary_of(&g, "Stroked")["rate"], 0.0);
    advance(&mut g, 0.4);
    close(pose_of(&g, "Stroked"), 0.5);
    assert!(!g.mood.dark);

    // 2. Resuming a paused mid-stroke with same target (and undo back to paused 0.5).
    edit(&mut g, "servo('Stroked',0,1)");
    assert_eq!(summary_of(&g, "Stroked")["rate"], 1.0);
    // Already running at rate 1 -> retime({rate:1}) is a no-op.
    assert!(
        g.rule("retime('Stroked',{rate:1})", 0)
            .unwrap_err()
            .to_string()
            .contains("No visible change")
    );
    advance(&mut g, 0.25);
    let resumed_mid = pose_of(&g, "Stroked");
    assert!(resumed_mid < 0.35 && resumed_mid > 0.1, "{resumed_mid}");
    g.replay_edit(false, true).unwrap();
    assert_eq!(summary_of(&g, "Stroked")["rate"], 0.0);
    close(pose_of(&g, "Stroked"), 0.5);

    // Resume mid-stroke with a shorter duration finishes in that duration and fires onArrival.
    edit(&mut g, "servo('Stroked',0,0.4)");
    assert_eq!(summary_of(&g, "Stroked")["rate"], 1.0);
    advance(&mut g, 0.45);
    close(pose_of(&g, "Stroked"), 0.0);
    assert!(g.mood.dark && g.queue.is_empty());

    // 3. Reversals from paused mid-stroke and paused settled still unpause and stroke cleanly.
    edit(&mut g, "servo('Stroked',1,1.0)");
    advance(&mut g, 0.5);
    edit(&mut g, "retime('Stroked',{rate:0})");
    close(pose_of(&g, "Stroked"), 0.5);
    edit(&mut g, "servo('Stroked',0,0.4)");
    assert_eq!(summary_of(&g, "Stroked")["rate"], 1.0);
    close(pose_of(&g, "Stroked"), 0.5);
    advance(&mut g, 0.45);
    close(pose_of(&g, "Stroked"), 0.0);

    // Paused settled snap stays paused; paused settled timed move to different pose unpauses.
    edit(&mut g, "retime('Stroked',{rate:0})");
    edit(&mut g, "servo('Stroked',0.25,0)");
    assert_eq!(summary_of(&g, "Stroked")["rate"], 0.0);
    close(pose_of(&g, "Stroked"), 0.25);
    edit(&mut g, "servo('Stroked',0.75,0.4)");
    assert_eq!(summary_of(&g, "Stroked")["rate"], 1.0);
    advance(&mut g, 0.45);
    close(pose_of(&g, "Stroked"), 0.75);
}

#[test]
fn the_documented_lift_can_be_placed_and_called() {
    let mut g = hall();
    let code = include_str!("../../README.md")
        .split_once("### Build a lift in the room")
        .unwrap()
        .1
        .split_once("```js")
        .unwrap()
        .1
        .split_once("```")
        .unwrap()
        .0;
    edit(&mut g, code);
    edit(&mut g, "servo('Lift',1,.9)");
    advance(&mut g, 1.);
    assert!(!moving_matrices(&g).is_empty());
}

#[test]
fn rebuilding_an_identical_stroke_replays_but_retiming_does_not() {
    let mut g = hall();
    let start = r#"animate("Leaf",[joint(box("brass",[0,1,0],[.3,.2,.1]),{slide:[0,.6,0]})],
        [0,0,3],{solid:false,pose:0});servo("Leaf",1,.6);onArrival("Leaf","w.dark=!w.dark")"#;
    for dark in [true, false, true] {
        edit(&mut g, start);
        close(pose_of(&g, "Leaf"), 0.);
        advance(&mut g, 0.7);
        close(pose_of(&g, "Leaf"), 1.);
        assert_eq!(g.mood.dark, dark);
        assert!(g.queue.ids().is_empty());
    }
    edit(
        &mut g,
        r#"retime("Leaf",{pose:0,rate:0});servo("Leaf",0,.4);onArrival("Leaf","w.dark=false")"#,
    );
    advance(&mut g, 0.6);
    close(pose_of(&g, "Leaf"), 0.);
    assert!(!g.mood.dark);
}
