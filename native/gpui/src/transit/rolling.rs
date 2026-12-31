use super::*;
use crate::{
    data::{Change, Dream, Mood},
    geometry::Shape,
};

#[test]
fn four_wheels_fit_one_grounded_craft_at_both_detail_levels() {
    let w = Mood::new(&Dream::new(613998));
    let change = Change::parse(
        &w,
        r#"
        craft("Axles",0,0,[-.5,.5].flatMap(x=>[-.6,.6].map(z=>
            wheel(x<0?"rubber":"wood",[x,.32,z],.32,{rim:"brass"}))))"#,
    )
    .unwrap();
    let design = change.w.props.last().unwrap().design.as_ref().unwrap();
    assert!(design.parts.len() <= 40 && !design.suspended);
    let near = design.generate(Detail::Near).unwrap();
    let far = design.generate(Detail::Far).unwrap();
    assert_eq!(near.boxes, far.boxes);
    for mesh in [near, far] {
        for x in [-0.5, 0.5] {
            for z in [-0.6, 0.6] {
                assert!(mesh.parts.iter().flat_map(|p| &p.vertices).any(|v| {
                    let p = Vec3::from(v.position);
                    p.y < 1e-5 && (p.x - x).abs() < 0.1 && (p.z - z).abs() < 1e-4
                }));
            }
        }
    }
    for opt in [
        "roll:0",
        "roll:-1",
        "roll:4.01",
        "roll:.3,spin:90",
        "roll:.3,pulse:.1",
    ] {
        let code = format!("animate('Bad',joint(box('metal',[0,0,0],[1,1,1]),{{{opt}}}),[0,0])");
        assert!(Change::parse(&w, &code).is_err(), "{opt}");
    }
}

fn check(g: &mut Game, ticks: u32, angle: f32) {
    for _ in 0..ticks {
        g.fleet.advance(0.);
    }
    let run = &g.fleet.runs[0];
    let mut batch = Batch::default();
    g.fleet.draw(&mut batch);
    let (mesh, frame) = run.frames().next().unwrap();
    let drawn = batch.opaque[&Shape::Moving(mesh.id, 0, false)][0].transform;
    assert_eq!(drawn, frame.to);
    let up = drawn.y_axis.truncate().normalize();
    assert!(
        up.distance(Quat::from_rotation_x(angle) * Vec3::Y) < 1e-4,
        "{angle}: {up}"
    );
}

#[test]
fn delayed_wheel_keeps_its_contact_and_phase_through_stops_and_resize() {
    let mut g = Game::new(613998).unwrap();
    g.start();
    g.rule(
        r#"animate("Axle",rollingWheel("rubber",[.31,.25,0],.25),
        [[0,-60],[0,-59]],{ground:false,scale:2,delay:.25,speed:3})"#,
        0,
    )
    .unwrap();
    check(&mut g, 15, 0.);
    let run = &g.fleet.runs[0];
    let (lo, hi) = run.model.swept_bounds(&run.spec);
    assert!(lo.y.abs() < 1e-5 && (hi.y - 0.5).abs() < 1e-5);
    let eye = vec3(0.62, 1.1, -60.);
    let (d, _, hit) = g.fleet.surface_hit(eye, -Vec3::Y, 0.2).unwrap();
    assert!((d - 0.1).abs() < 1e-4);
    check(&mut g, 55, 2.);
    assert!(!g.fleet.blocked(Vec2::new(0.62, -60.), 0.));
    assert!(g.fleet.blocked(Vec2::new(0.62, -59.), 0.));
    let point = g.fleet.surface_at(&hit).unwrap().0;
    let expected = vec3(0.62, 0.5, -59.) + Quat::from_rotation_x(2.) * Vec3::Y * 0.5;
    assert!(point.distance(expected) < 1e-4);
    g.rule("retime('Axle',{speed:0,scale:1})", 0).unwrap();
    check(&mut g, 30, 2.);
    g.rule("retime('Axle',-3)", 0).unwrap();
    check(&mut g, 10, 0.);
    check(&mut g, 40, -2.);
}

#[test]
fn signed_roll_follows_a_turnaround_and_crosses_a_loop_seam_both_ways() {
    let mut g = Game::new(613998).unwrap();
    g.start();
    g.rule(
        r#"animate("Axle",joint(wheel("brass",[0,.25,0],.25,{spokes:0}),
        {axis:[1,0,0],pivot:[0,.25,0],roll:.25}),[[0,-60],[0,-59]],
        {travel:"shuttle",start:.75,speed:30,ground:false,face:false})"#,
        0,
    )
    .unwrap();
    // The first tick spends half its travel on each side of the reversal.
    check(&mut g, 1, 0.);
    check(&mut g, 1, -2.);
    check(&mut g, 2, 0.);
    g.rule(
        r#"retime("Axle",{travel:"loop",smooth:false,route:[[0,-60],[0,-57],[4,-57]],
        start:.02,speed:-3})"#,
        0,
    )
    .unwrap();
    check(&mut g, 1, -0.2);
    check(&mut g, 239, -48.);
    g.rule("retime('Axle',3)", 0).unwrap();
    check(&mut g, 240, 0.);
}

#[test]
fn a_refitted_aisle_uses_the_visible_radius() {
    let mut g = Game::new(613998).unwrap();
    g.start();
    g.rule(
        r#"animate("Axle",rollingWheel("wood",[0,0,0],.32),"aisle",
        {scale:10,lift:3.2,speed:1.25,face:false,solid:false})"#,
        0,
    )
    .unwrap();
    let scale = g.fleet.runs[0].frames[0].to.x_axis.length();
    assert!(scale < 10.);
    check(&mut g, 30, 0.625 / (0.32 * scale));
}

#[test]
fn a_drive_holds_its_pose_across_move_pause_and_resume() {
    let mut g = Game::new(613998).unwrap();
    g.start();
    for (i, p) in g.people.iter_mut().enumerate() {
        p.pos = Vec2::new(7. + 0.01 * i as f32, -2.2);
        p.route.clear();
    }
    g.rule(
        r#"
      const p=craft('Base',0,3,[box('wood',[0,.2,0],[.5,.4,.5])])
      animate('Pointer',joint(box('metal',[0,.9,0],[.12,1,.12]),{axis:[1,0,0],spin:90}),
              [p.x,0,p.z],{solid:false,rate:0})
    "#,
        0,
    )
    .unwrap();
    let sample = |g: &Game| g.fleet.runs[0].frames().next().unwrap().1.to;
    let start = sample(&g);
    for _ in 0..30 {
        g.fleet.advance(0.);
    }
    assert_eq!(sample(&g), start);
    g.rule("retime('Pointer',{rate:1})", 0).unwrap();
    for _ in 0..30 {
        g.fleet.advance(0.);
    }
    let tilted = sample(&g);
    assert!(!tilted.abs_diff_eq(start, 1e-3));
    g.rule("retime('Pointer',{rate:0})", 0).unwrap();
    for _ in 0..30 {
        g.fleet.advance(0.);
    }
    assert_eq!(sample(&g), tilted);
    g.rule("moveProp('Base',0,3,1,3)", 0).unwrap();
    let moved = sample(&g);
    assert_eq!(moved.y_axis, tilted.y_axis);
    assert!((moved.w_axis.x - tilted.w_axis.x - 1.).abs() < 1e-5);
    g.rule("retime('Pointer',{rate:1})", 0).unwrap();
    assert_eq!(sample(&g), moved);
    g.fleet.advance(0.);
    assert!(!sample(&g).abs_diff_eq(moved, 1e-4));
}

#[test]
fn lift_reverses_continuously_and_moves_the_physical_block() {
    let mut g = Game::new(613998).unwrap();
    g.start();
    g.rule(
        "animate('Port',[box('wood',[0,1,0],[2,2,.1])],[0,0,-40],{ground:false})",
        0,
    )
    .unwrap();
    let sample = |g: &Game| g.fleet.runs[0].frames().next().unwrap().1.to.w_axis.y;
    let blocked = |g: &Game| g.fleet.blocked(Vec2::new(0., -40.), 0.);
    assert!(blocked(&g));
    g.rule("retime('Port',{lift:2.6,seconds:1})", 0).unwrap();
    assert_eq!(sample(&g), 0.);
    for _ in 0..30 {
        g.fleet.advance(0.)
    }
    let half = sample(&g);
    assert!((half - 1.3).abs() < 0.002);
    assert!(blocked(&g));
    g.rule("retime('Port',{lift:0,seconds:.5})", 0).unwrap();
    assert_eq!(sample(&g), half);
    for _ in 0..31 {
        g.fleet.advance(0.)
    }
    assert_eq!(sample(&g), 0.);
    assert!(blocked(&g));
    g.rule("retime('Port',{lift:2.6})", 0).unwrap();
    for _ in 0..66 {
        g.fleet.advance(0.)
    }
    assert!(!blocked(&g));
}
