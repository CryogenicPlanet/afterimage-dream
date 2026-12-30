use super::*;
use crate::geometry::Shape;
use glam::{Mat4, Vec3, Vec3Swizzles};

fn close(a: f32, b: f32) {
    assert!((a - b).abs() < 0.002, "{a} vs {b}");
}

// Sample the actual render instances. Each assembly mesh has one transform
// per copy, with a separate group for each articulated joint.
fn poses(g: &Game) -> Vec<Vec<Mat4>> {
    g.view()
        .foreground
        .opaque
        .iter()
        .filter(|(k, _)| matches!(k, Shape::Moving(..)))
        .map(|(_, copies)| copies.iter().map(|i| i.transform).collect())
        .collect()
}

#[test]
fn street_train_draws_and_blocks_at_the_live_carriages() {
    let mut g = scene(SEED);
    let body = g.camera.p;
    edit(
        &mut g,
        "animate('Midnight','train','street',{speed:8,count:2,spacing:14})",
    );
    let eye = g.viewpoint();
    let brief: serde_json::Value = serde_json::from_str(&g.world_brief()).unwrap();
    let train = &brief["environment"]["motion"][0];
    assert_eq!(train["route"], "street");
    let focus: Vec3 = serde_json::from_value(train["position"].clone()).unwrap();
    assert!(eye.frames(focus));
    assert!(!g.fleet.blocked(eye.p, eye.eye - 1.63));
    let cars = |g: &Game| {
        let mut groups = poses(g);
        groups.sort_by_key(Vec::len);
        let [bodies, bogies, axles]: [_; 3] = groups.try_into().unwrap();
        assert_eq!((bogies.len(), axles.len()), (4, 8));
        let [head, tail]: [_; 2] = bodies.try_into().unwrap();
        let (a, b) = (head.w_axis.truncate(), tail.w_axis.truncate());
        assert!(eye.frames(a + Vec3::Y));
        close(a.xz().distance(b.xz()), 14.);
        for p in [a, b] {
            assert!(g.fleet.blocked(p.xz(), p.y));
        }
        (a, b)
    };
    let (a, b) = cars(&g);
    advance(&mut g, 1.5);
    let (c, d) = cars(&g);
    close(a.xz().distance(c.xz()), 12.);
    close(b.xz().distance(d.xz()), 12.);
    assert!(!g.fleet.blocked(b.xz(), b.y));
    assert_eq!((g.camera.p, g.viewpoint().p), (body, eye.p));
}

#[test]
fn delayed_shuttle_reverses_all_copies_without_turning_or_bunching() {
    let mut g = scene(SEED);
    edit(
        &mut g,
        "animate('Tram',[
          box('wood',[0,.5,0],[1,1,1]),
          joint(box('gold',[0,1.5,0],[.2,.2,.2]),{slide:[0,.5,0]})
         ],[[0,-60],[0,-54]],{count:2,spacing:2,delay:.25,speed:4,travel:'shuttle',ground:false})",
    );
    let check = |g: &Game, z: f32, slide: f32| {
        let [cars, bells]: [_; 2] = poses(g).try_into().unwrap();
        assert_eq!((cars.len(), bells.len()), (2, 2));
        for (i, (car, bell)) in cars.iter().zip(bells).enumerate() {
            close(car.z_axis.z, 1.);
            close(car.w_axis.z, z - 2. * i as f32);
            close(bell.w_axis.z, car.w_axis.z);
            close(bell.w_axis.y, slide);
            assert!(g.fleet.blocked(car.w_axis.truncate().xz(), 0.));
        }
    };
    advance(&mut g, 0.25);
    check(&g, -58., 0.);
    advance(&mut g, 0.25);
    check(&g, -57., 0.5);
    assert!(!g.arrived("Tram"));
    advance(&mut g, 0.75);
    check(&g, -54., 0.);
    assert!(g.arrived("tram"));
    advance(&mut g, 0.25);
    check(&g, -55., 0.5);
    advance(&mut g, 0.75);
    check(&g, -58., 0.);
}

#[test]
fn spinning_floor_carries_the_contact_point_until_jump_or_removal() {
    let mut g = scene(SEED);
    g.camera.p = Vec2::X;
    edit(
        &mut g,
        "animate('Turntable',box('wood',[0,.1,0],[3,.2,3],0),[0,0],{spin:90,delay:.25})",
    );
    advance(&mut g, 1.25);
    close(g.feet, 0.2);
    assert!(g.camera.p.distance(-Vec2::Y) < 0.002, "{:?}", g.camera.p);
    assert!(g.fleet.supported(g.camera.p, g.feet));
    let takeoff = g.camera.p;
    g.jump();
    advance(&mut g, 0.25);
    assert!(g.feet > 0.7);
    assert_eq!(g.camera.p, takeoff);
    advance(&mut g, 0.75);
    close(g.feet, 0.2);
    assert!(g.camera.p.distance(takeoff) > 0.3);
    edit(&mut g, "eraseMotion('turntable')");
    advance(&mut g, 0.3);
    assert_eq!(g.feet, 0.);
    assert!(poses(&g).is_empty());
}

#[test]
fn outdoor_walker_rides_a_solid_joint_and_can_jump_from_its_top() {
    let mut g = scene(613998);
    edit(
        &mut g,
        "landscape({relief:0,river:0,town:0,forest:0,rocks:0,water:-10});roam(1,-50);
         animate('Lift',joint(box('metal',[0,.1,0],[3,.2,3],0),
            {slide:[0,1,0],frequency:0.25,solid:true}),[[0,-50],[0,-46]],{delay:0.25,speed:2})",
    );
    advance(&mut g, 1.25);
    let p = g.viewpoint();
    assert!(p.p.distance(vec2(1., -48.)) < 0.002, "{:?}", p.p);
    close(g.excursion.as_ref().unwrap().feet, 1.2);
    close(p.eye, poses(&g)[0][0].w_axis.y + 0.2 + 1.63);
    g.jump();
    advance(&mut g, 0.25);
    assert!(g.viewpoint().eye > p.eye + 0.5);
    assert_eq!(g.viewpoint().p, p.p);
}

#[test]
fn a_thin_panel_crossing_in_one_tick_pushes_both_player_and_guest() {
    for solid in [false, true] {
        let mut g = scene(SEED);
        g.camera.p = Vec2::Y;
        g.people[0].pos = -Vec2::Y;
        g.people[0].direct(vec![], "Waiting", 10.);
        edit(
            &mut g,
            &format!(
                "animate('Panel',box('metal',[0,1,0],[3,2,.04],0),[[-.6,0],[.65,0]],{{speed:75,solid:{solid}}})"
            ),
        );
        assert!(!g.fleet.blocked(g.camera.p, 0.));
        g.tick();
        // Both endpoints miss the capsule. Only the swept contact can push it.
        for (p, z) in [(g.camera.p, 1.), (g.people[0].pos, -1.)] {
            close(p.x, if solid { 0.65 + 0.02 + 0.23 } else { 0. });
            close(p.y, z);
            assert!(!g.fleet.blocked(p, 0.));
        }
    }
}

#[test]
fn guest_steps_aside_before_contact_and_watches_the_approaching_cart() {
    let mut g = scene(SEED);
    let at = vec2(0.08, 0.);
    g.people[0].pos = at;
    g.people[0].direct(vec![], "Waiting", 10.);
    edit(
        &mut g,
        "animate('Cart',box('wood',[0,.5,0],[.8,1,.6]),[[0,-2],[0,2]],{speed:3})",
    );
    g.tick();
    assert!(!g.fleet.blocked(at, 0.));
    assert!(g.people[0].pos.x > at.x + 0.04);
    assert!(g.people[0].notice.glance.unwrap().distance(vec2(0., -1.95)) < 0.002);
    let mut crossed = false;
    for _ in 0..60 {
        g.tick();
        crossed |= g.fleet.blocked(at, 0.);
        let p = g.people[0].pos;
        assert!(!g.fleet.blocked(p, 0.), "hit at {}: {p:?}", g.time());
    }
    assert!(crossed && g.people[0].pos.x > 0.63);
}

#[test]
fn retiming_and_undo_preserve_the_return_leg_and_elapsed_time() {
    let mut g = scene(SEED);
    edit(
        &mut g,
        "timeScale(.5);animate('Ferry','bench',[[0,-50],[0,-46]],{speed:4,travel:'shuttle'})",
    );
    let z = |g: &Game| poses(g)[0][0].w_axis.z;
    g.advance(2.5);
    close(z(&g), -47.);
    edit(&mut g, "retime('FERRY',1)");
    close(z(&g), -47.);
    g.advance(1.);
    close(z(&g), -47.5);
    g.quick_effect("undo").unwrap().unwrap();
    close(z(&g), -47.5);
    g.advance(0.5);
    close(z(&g), -48.5);
    g.quick_effect("redo").unwrap().unwrap();
    close(z(&g), -48.5);
    g.advance(1.);
    close(z(&g), -49.);
    assert_eq!(g.step_no, 150);
}

#[test]
fn both_arrival_orders_wait_for_live_travel_and_survive_a_dream_visit() {
    let mut g = scene(SEED);
    g.enable_frame();
    edit(
        &mut g,
        r#"animate('Cab','car',[[0,-50],[0,-44]],{speed:2});
         inSeconds(1,"retime('Cab',4)");
         onArrival('cab',"eraseMotion('Cab')");
         onArrival('Cab','w.dark=true')"#,
    );
    g.advance(1.);
    assert_eq!(g.queue.ids(), [2, 3]);
    let before = g.fleet.summary();
    descend(&mut g, 0);
    assert!(!g.fleet.active() && g.queue.is_empty());
    g.advance(4.);
    g.wake().unwrap();
    assert_eq!(g.fleet.summary(), before);
    g.advance(59. / 60.);
    assert!(g.fleet.active() && !g.mood.dark);
    g.tick();
    assert!(!g.fleet.active() && g.mood.dark && g.queue.is_empty());
}

#[test]
fn invalid_retimes_reject_the_entire_rule_and_keep_the_live_run() {
    let mut g = scene(SEED);
    edit(&mut g, "animate('Cab','car',[[0,-50],[0,-40]],{speed:2})");
    advance(&mut g, 0.5);
    let before = g.fleet.summary();
    let mood = g.mood.clone();
    for bad in [
        "retime('Cab',{count:3,spacing:6})",
        "retime('Cab',{travel:'loop'})",
        "retime('Cab',{speed:Infinity})",
        "retime('Cab',{parts:joint(box('metal',[0,1,0],[1,1,1]),{flex:.5,solid:true})})",
        r#"inSeconds(1,"retime('Cab',{count:3,spacing:6})")"#,
    ] {
        assert!(g.rule(&format!("w.dark=true;{bad}"), 0).is_err(), "{bad}");
        assert_eq!(g.mood, mood);
        assert_eq!(g.fleet.summary(), before);
        assert!(g.queue.is_empty());
    }
    g.quick_effect("undo").unwrap().unwrap();
    assert!(!g.fleet.active());
}

#[test]
fn a_loop_in_either_direction_arrives_after_the_first_full_lap() {
    // A 3-4-5 triangle takes exactly four seconds. Leaving the seam in
    // reverse must not be reported as returning to it.
    for speed in [3, -3] {
        let mut g = scene(SEED);
        edit(
            &mut g,
            &format!(
                "animate('Loop','bench',[[0,-50],[0,-47],[4,-47]],
            {{smooth:false,speed:{speed},travel:'loop'}});onArrival('Loop','w.dark=true')"
            ),
        );
        g.advance(239. / 60.);
        assert!(
            !g.mood.dark && !g.queue.is_empty(),
            "speed {speed} arrived early"
        );
        g.tick();
        assert!(
            g.mood.dark && g.queue.is_empty(),
            "speed {speed} missed the lap"
        );
    }
}

#[test]
fn queuing_halfway_back_waits_for_the_next_shuttle_arrival() {
    let mut g = scene(SEED);
    edit(
        &mut g,
        "animate('Cab','car',[[0,-50],[0,-44]],{speed:6,travel:'shuttle'})",
    );
    advance(&mut g, 1.5);
    edit(&mut g, "onArrival('Cab','w.dark=true')");
    g.advance(29. / 60.);
    assert!(!g.mood.dark && !g.queue.is_empty());
    g.tick();
    assert!(g.mood.dark && g.queue.is_empty());
}

#[test]
fn an_idle_guest_rides_the_moving_deck() {
    let mut g = scene(SEED);
    g.people[0].pos = Vec2::ZERO;
    g.people[0].direct(vec![], "Waiting", 10.);
    edit(
        &mut g,
        "animate('Plate',box('metal',[0,.1,0],[2,.2,2],0),[[0,0],[0,2]],{delay:.25,speed:2})",
    );
    advance(&mut g, 0.25);
    for n in 0..2 {
        if n == 1 {
            edit(&mut g, "kill('Mira')");
        }
        advance(&mut g, 0.5);
        let p = g.people[0].pos;
        let plate = poses(&g)[0][0].w_axis.truncate();
        assert!(
            p.distance(plate.xz()) < 0.002,
            "at {}: guest {p:?}, deck {plate:?}",
            g.time()
        );
        assert!(g.fleet.supported(p, plate.y + 0.2));
    }

    assert!((g.people[0].floor - 0.2).abs() < 0.002);
    assert!(
        g.people[0].travel < 0.005,
        "carried feet shouldn't play a walk clip"
    );
    edit(&mut g, "eraseMotion('Plate')");
    advance(&mut g, 0.35);
    assert_eq!(g.people[0].floor, 0.);
    assert_eq!(g.people[0].fall, 0.);
}

fn projection_batch(g: &Game) -> crate::geometry::Batch {
    let mut batch = crate::geometry::Batch::default();
    g.fleet.draw(&mut batch);
    batch
}

#[test]
fn projection_uses_the_delayed_clock_for_every_copy_and_never_blocks() {
    let mut g = scene(SEED);
    edit(
        &mut g,
        "animate('Fold',hyperwire([[0,0,0,-1],[0,0,0,1],[0,1,0,1]],
          [[0,1,0xff0000],[1,2,0x00ff00]],[['xw',0,90]],[0,1,0]),
          [[0,0],[0,12]],{count:2,spacing:3,scale:1.5,delay:.25,speed:2})",
    );
    let red = |g: &Game| {
        projection_batch(g).opaque[&Shape::Cylinder]
            .iter()
            .filter(|i| i.tint == crate::geometry::rgb(0xff0000))
            .map(|i| i.transform)
            .collect::<Vec<_>>()
    };
    advance(&mut g, 0.25);
    assert!(red(&g).is_empty());
    advance(&mut g, 1.);
    let rods = red(&g);
    assert_eq!(rods.len(), 2);
    for (m, z) in rods.iter().zip([5., 2.]) {
        let center = Vec3::new(0., 1.5, z);
        for sign in [-1., 1.] {
            let p = m.transform_point3(Vec3::Y * sign * 0.5);
            assert!(p.distance(center - Vec3::X * sign * 0.75) < 1e-5);
        }
        assert!(!g.fleet.blocked(center.xz(), 0.));
    }
    edit(&mut g, "retime('fold',0)");
    advance(&mut g, 1.);
    assert!(red(&g).is_empty());
}

#[test]
fn projection_watch_frames_all_tesseract_vertices_and_edges() {
    let mut g = scene(SEED);
    edit(
        &mut g,
        "landscape({relief:0,river:0,town:0,forest:0,rocks:0,water:-10});
       animate('Cube',tesseract({colors:['#ff0000','#00ff00','#0000ff']}),[0,-50],{watch:true,ground:false,solid:false})",
    );
    let view = g.viewpoint();
    let brief = g.fleet.summary();
    assert_eq!(brief[0]["kind"], "projection");
    let center: Vec3 = serde_json::from_value(brief[0]["position"].clone()).unwrap();
    assert!(
        center.distance(Vec3::new(0., 1.65, -50.)) < 1e-4,
        "{center:?}"
    );
    for dt in [0., 0.75, 0.75] {
        advance(&mut g, dt);
        let b = projection_batch(&g);
        let jewels = &b.opaque[&Shape::Gem];
        assert_eq!(jewels.len(), 16);
        assert!(
            jewels
                .iter()
                .all(|v| view.frames(v.transform.w_axis.truncate()))
        );
        let counts = [0xff0000, 0x00ff00, 0x0000ff].map(|color| {
            b.opaque[&Shape::Cylinder]
                .iter()
                .filter(|i| i.tint == crate::geometry::rgb(color))
                .count()
        });
        assert_eq!(counts, [12, 12, 8]);
    }
}

#[test]
fn projection_rejects_invalid_recipes_without_disturbing_the_live_pose() {
    let mut g = scene(SEED);
    edit(&mut g, "animate('Cube',tesseract(),[0,0])");
    advance(&mut g, 0.5);
    let mood = g.mood.clone();
    let vertices = |g: &Game| {
        projection_batch(g).opaque[&Shape::Gem]
            .iter()
            .map(|v| v.transform)
            .collect::<Vec<_>>()
    };
    let before = vertices(&g);
    assert_eq!(before.len(), 16);
    for patch in [
        "solid:true",
        "joints:[joint(box('metal',[0,1,0],[1,1,1])).articulation]",
        "parts:tesseract({radius:.001})",
        "parts:tesseract({planes:[['xx',0,1]]})",
        "parts:tesseract({planes:[['xw',0,721]]})",
        "parts:tesseract({distance:2.049,scale:.01})",
        "parts:tesseract({center:[4,0,0]})",
        "parts:hyperwire([[0,0,0,0],[0,0,0,1]],[[0,2,0]])",
        "parts:hyperwire([[0,0,0,0],[0,0,0,1]],[[0,1,0]])",
        "parts:hyperwire([[0,0,0,0],[0,0,0,0]],[[0,1,0]])",
        "parts:tesseract({colors:[0,1,0x1000000]})",
        "parts:{...tesseract(),typo:1}",
        "parts:{...tesseract(),edges:Array(49).fill([0,1,0])}",
    ] {
        assert!(
            g.rule(&format!("w.dark=true;retime('Cube',{{{patch}}})"), 0)
                .is_err(),
            "{patch}"
        );
        assert_eq!(g.mood, mood);
        assert_eq!(vertices(&g), before);
    }
}

#[test]
fn projection_fits_the_whole_spin_between_aisle_deck_and_roof() {
    let mut g = scene(SEED);
    edit(
        &mut g,
        "animate('Glow',tesseract({center:[0,0,0]}),'aisle',{lift:3.5,bob:.1,scale:4})",
    );
    let summary = g.fleet.summary();
    assert!(summary[0]["scale"].as_f64().unwrap() < 4.);
    for _ in 0..48 {
        let batch = projection_batch(&g);
        let jewels = &batch.opaque[&Shape::Gem];
        assert_eq!(jewels.len(), 16);
        for jewel in jewels {
            let m = jewel.transform;
            let radius = m.y_axis.length();
            assert!(m.w_axis.y - radius >= 2.08 && m.w_axis.y + radius <= 4.84);
        }
        advance(&mut g, 0.25);
    }
}

#[test]
fn projection_never_silently_overrides_an_explicit_solid_setting() {
    let mut g = scene(SEED);
    edit(&mut g, "animate('Cube',tesseract(),[0,0])");
    let mood = g.mood.clone();
    for code in [
        "animate('New',tesseract(),[0,0],{solid:true})",
        "animate('New',tesseract(),[0,0],{solid:0})",
        "retime('Cube',{parts:tesseract({radius:.03}),solid:true})",
        "retime('Cube',{parts:tesseract({radius:.03}),solid:null})",
        "retime('Cube',{solid:null})",
    ] {
        let err = g.rule(code, 0).expect_err(code).to_string();
        assert!(err.contains("solid:false"), "{code}: {err}");
        assert_eq!(g.mood, mood);
    }
}

#[test]
fn gear_pairs_keep_pitch_and_flared_lips_share_the_sheet_edge() {
    let mut g = scene(613998);
    edit(
        &mut g,
        r#"
        const a=[-.4,0,.5],b=[.2,-.16,.5];
        const wheels=gears("gold",a,b,{teeth:[18,12],spin:36});
        for(const [i,{articulation:j}] of wheels.entries()){
            if(j.spin!==[36,-54][i]||j.pivot.some((v,k)=>v!==[a,b][i][k]))
                throw Error("lost pitch or pivot");
            const teeth=j.parts.filter(p=>p.form.kind==="sheet");
            const n=[18,12][i];
            if(teeth.length!==n)throw Error("lost teeth");
            const [[x,y],[u,v]]=teeth[0].form.rows.at(-1);
            const aim=Math.atan2(-.16,.6)+(i?Math.PI+Math.PI/n:0);
            if(Math.cos(Math.atan2(y+v,x+u)-aim)<.99999)
                throw Error("tooth doesn't face its gap");
        }
        const wrap=volute("opal",[0,0,0],.72,{ribs:10,turns:-1.86,flare:.35,echo:true});
        if(wrap.length!==23)throw Error("missing edge");
        for(let i=1;i<=20;i+=2){
            const edge=wrap[i].form.rows.at(-1),trim=wrap[i+1].form.path;
            if(edge.length!==trim.length||edge.some((p,k)=>p.some((v,l)=>v!==trim[k][l])))
                throw Error("detached lip");
        }
        animate("Flywheel",[wrap,wheels],"aisle",{lift:3.2,solid:false,face:false});
        "#,
    );
    for invalid in [
        r#"gears("gold",[0,0,0],[0,0,1])"#,
        r#"gears("gold",[0,0,0],[1,0,0],{teeth:[24,12],spin:721})"#,
        r#"volute("metal",[0,0,0],.8,{ribs:23,flare:.2})"#,
    ] {
        assert!(g.rule(invalid, 0).is_err());
    }
}

#[test]
fn street_train_rides_both_rails_across_the_grade() {
    use crate::geometry::Batch;
    use dream_scenery::line::{HALF_GAUGE, WHEEL};
    let mut g = scene(613998);
    edit(&mut g, "animate('Midnight','train','street',{speed:6})");
    let mut worst = 0_f32;
    let mut lateral = 0_f32;
    let mut count = 0;
    for step in 0..=500 {
        if step > 0 {
            g.fleet.advance(step as f32 / 60.);
        }
        let mut batch = Batch::default();
        g.fleet.draw(&mut batch);
        let rails = &batch.opaque[&Shape::Block];
        let (_, axles) = batch
            .opaque
            .iter()
            .find(|(kind, group)| matches!(kind, Shape::Moving(..)) && group.len() == 4)
            .expect("four independent wheelsets");
        for axle in axles {
            let m = axle.transform;
            let x = m.x_axis.truncate();
            let scale = x.length();
            let up = Vec3::Y.reject_from_normalized(x / scale).normalize();
            for side in [-HALF_GAUGE, HALF_GAUGE] {
                let tread = m.w_axis.truncate() + x * side - up * (scale * WHEEL);
                // Use the visible rail heads, including any chord simplification.
                let (drift, gap) = rails
                    .iter()
                    .filter(|rail| rail.params[1] > 0.9)
                    .map(|rail| {
                        let t = rail.transform;
                        let z = t.z_axis.truncate();
                        let p = t.transform_point3(Vec3::Y * 0.5) - tread;
                        let h =
                            p - z * (p.xz().dot(z.xz()) / z.xz().length_squared()).clamp(-0.5, 0.5);
                        (h.xz().length(), h.y.abs())
                    })
                    .min_by(|a, b| a.0.total_cmp(&b.0))
                    .expect("rail under the axle");
                worst = worst.max(gap);
                lateral = lateral.max(drift);
                count += 1;
            }
        }
    }
    assert_eq!(count, 501 * 8);
    assert!(
        worst < 0.008 && lateral < 0.015,
        "Tread error {worst} m vertical, {lateral} m lateral"
    );
}

#[test]
fn retiming_a_single_train_to_fifteen_cars_stays_under_the_mesh_budget() {
    let mut g = scene(SEED);
    edit(
        &mut g,
        "animate('Express','train',[[75,-200],[75,200]],{speed:6,ground:false})",
    );
    let counts = |g: &Game| {
        let mut instances = poses(g).iter().map(Vec::len).collect::<Vec<_>>();
        instances.sort();
        instances
    };
    assert_eq!(counts(&g), [1, 2, 4]);
    edit(&mut g, "retime('Express',{count:15})");
    assert_eq!(counts(&g), [15, 30, 60]);
    edit(&mut g, "retime('Express',{count:1})");
    assert_eq!(counts(&g), [1, 2, 4]);
}

#[test]
fn train_axles_roll_by_signed_distance_and_hold_at_a_stop() {
    let mut g = scene(SEED);
    edit(
        &mut g,
        "animate('Express','train',[[0,-60],[0,-30]],{speed:3,scale:.5,ground:false})",
    );
    let check = |g: &Game, distance: f32| {
        let angle = distance / (dream_scenery::line::WHEEL * 0.5);
        let axles = poses(g).into_iter().find(|a| a.len() == 4).unwrap();
        for m in axles {
            close(m.y_axis.y, 0.5 * angle.cos());
            close(m.y_axis.z, 0.5 * angle.sin());
        }
    };
    advance(&mut g, 0.25);
    check(&g, 0.75);
    edit(&mut g, "retime('Express',0)");
    advance(&mut g, 0.25);
    check(&g, 0.75);
    edit(&mut g, "retime('Express',-3)");
    advance(&mut g, 0.25);
    check(&g, 0.);
}

#[test]
fn lantern_folds_without_orphans_and_fits_each_scaled_copy() {
    let mut g = scene(613998);
    edit(
        &mut g,
        "animate('Fold',hyperwire([[.5,0,0,-1],[.3,0,0,1]],[[0,1,0xdc29ba]],
          [['yw',0,90]],[0,1.65,0],.54,.022,4),[[0,0],[0,12]],
          {count:2,spacing:3,scale:1.5,speed:0,ground:false,face:false,solid:false})",
    );
    // The two different 4D points project onto the same ray at 0 and 4 s.
    for tick in 0..=240 {
        let b = projection_batch(&g);
        if tick == 0 || tick == 240 {
            assert!(b.opaque.is_empty() && b.alpha.is_empty(), "tick {tick}");
        } else {
            let rods = &b.opaque[&Shape::Cylinder];
            assert_eq!(rods.len(), 2);
            assert_eq!(b.opaque[&Shape::Gem].len(), 4);
            if tick == 1 {
                assert!(!b.opaque.contains_key(&Shape::Filigree));
                assert!(!b.opaque.contains_key(&Shape::Ferrule));
            }
            if tick == 60 {
                assert_eq!(b.opaque[&Shape::Filigree].len(), 2);
                assert_eq!(b.opaque[&Shape::Ferrule].len(), 4);
            }
            for rod in rods {
                assert_eq!(rod.tint, crate::geometry::rgb(0xdc29ba));
                close(rod.transform.x_axis.length(), 1.5 * 0.022);
            }
            for (&shape, items) in &b.opaque {
                let mesh = crate::geometry::Mesh::make(shape, &b);
                assert!(!mesh.vertices.is_empty());
                for item in items {
                    let m = item.transform;
                    assert!(m.is_finite() && m.determinant() > 0., "{shape:?}");
                    for v in &mesh.vertices {
                        let p = m.transform_point3(v.position.into());
                        assert!(
                            rods.iter().any(|r| {
                                let d = p - r.transform.w_axis.truncate();
                                let y = r.transform.y_axis.truncate();
                                let along = (d.dot(y) / y.length_squared()).clamp(-0.5, 0.5);
                                (d - y * along).length() <= 2.25 * 0.022 * 1.5
                            }),
                            "outside bounds at tick {tick}, {shape:?}: {p:?}"
                        );
                    }
                }
            }
        }
        if tick != 240 {
            g.tick();
        }
    }
}

#[test]
fn lantern_watch_keeps_every_mesh_vertex_in_frame() {
    let mut g = scene(613998);
    edit(
        &mut g,
        "landscape({relief:0,river:0,town:0,forest:0,rocks:0,water:-10});
         animate('Cube',tesseract(),[0,-50],{watch:true,ground:false,solid:false})",
    );
    let view = g.viewpoint();
    let mut checked = 0;
    for step in 0..=48 {
        let b = projection_batch(&g);
        for (shape, count) in [
            (Shape::Cylinder, 32),
            (Shape::Filigree, 32),
            (Shape::Ferrule, 64),
            (Shape::Gem, 16),
        ] {
            let items = &b.opaque[&shape];
            assert_eq!(items.len(), count);
            let mesh = crate::geometry::Mesh::make(shape, &b);
            assert!(!mesh.vertices.is_empty());
            for item in items {
                for v in &mesh.vertices {
                    let p = item.transform.transform_point3(v.position.into());
                    assert!(view.frames(p), "step {step}, {shape:?}: {p:?}");
                    checked += 1;
                }
            }
        }
        if step < 48 {
            advance(&mut g, 0.25);
        }
    }
    println!("{} transformed vertices in the 12 s watch cycle", checked);
}
