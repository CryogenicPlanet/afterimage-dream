//! Cross-system regression checks. These run on the actual native libraries.
use crate::{
    data::*,
    events::Phase,
    game::{Channel, Game, Mode},
    wardrobe::{PALETTE, Wardrobe, trim::nearest},
};
use glam::{Mat4, Vec2, Vec3, vec2};

mod equipment;
mod liquid;
mod mechanism;
mod playtest_break;
mod plots;
mod pops;
mod pressure;
mod restpose;
mod servo;
mod sound;
mod spokes;
mod stasis;
mod studies;
mod threshold;

const SEED: u32 = 1737324;
fn scene(seed: u32) -> Game {
    let mut g = Game::new(seed).unwrap();
    g.start();
    g
}
fn advance(g: &mut Game, seconds: f32) {
    for _ in 0..(60. * seconds).round() as usize {
        g.tick();
    }
}
fn at_cue(g: &mut Game, id: &str, offset: f32) {
    let remaining = g.dream.program().at(id) + offset - g.time();
    assert!(remaining >= 0.);
    advance(g, remaining);
}
fn edit(g: &mut Game, s: &str) {
    g.rule(s, 0)
        .unwrap_or_else(|e| panic!("{} at {}: {e}", s, g.time()));
}
fn phase(g: &Game) -> Phase {
    g.director.current.as_ref().unwrap().phase
}

#[test]
fn environment_landmarks_can_be_built_repeated_edited_and_removed() {
    let mut g = scene(613998);
    let original = g.mood.clone();
    let make = r#"landmark("clock",0,-49,7,[hoop("gold",[0,0,0],1.2,.042,[90,0,0])],{lift:4,spin:8});echoLandmark("clock",20,-54,3,{bob:1.6})"#;
    edit(&mut g, make);
    let built = g.mood.clone();
    assert_eq!(built.environment.landscape.landmarks[0].placements.len(), 2);
    assert_eq!(built.props, original.props);
    let brief = g.world_brief();
    assert!(brief.contains("clock") && !brief.contains("tube"));
    let scene = dream_scenery::vista::generate(
        g.hotel.seed,
        g.hotel.site.unwrap(),
        &built.environment.landscape,
    )
    .unwrap();
    let ring = &scene.assemblies[0].model;
    let min = ring
        .parts
        .iter()
        .flat_map(|p| &p.vertices)
        .map(|v| v.position[1])
        .fold(f32::INFINITY, f32::min);
    assert_eq!(min, 0.);
    assert!(
        ring.parts
            .iter()
            .flat_map(|p| &p.vertices)
            .any(|v| v.position[1] > 2.4)
    );
    assert!(
        g.rule(
            r#"craft("bad",2,3,[hoop("gold",[0,0,0],1.2,.042,[90,0,0])])"#,
            0
        )
        .is_err()
    );
    assert_eq!(scene.assemblies[0].anchors.len(), 2);
    assert_eq!(scene.assemblies[0].anchors[1].bob, 1.6);
    for code in [
        r#"echoLandmark("clock",0,0,7)"#,
        r#"eraseLandmark("clock");echoLandmark("clock",0,-70,7)"#,
        r#"echoLandmark("clock",4,-55,77)"#,
        r#"for(let i=0;i<80;i++)echoLandmark("clock",0,-50,2)"#,
        r#"landmark("clock",6,-53,3,[box("plastic",[0,0,0],[9,9,9])])"#,
    ] {
        assert!(g.rule(&format!("w.dark=true;{code}"), 0).is_err(), "{code}");
        assert_eq!(g.mood, built);
    }
    edit(&mut g, r#"adjustLandmark("clock",{x:21,lift:6,spin:-5},2)"#);
    let p = &g.mood.environment.landscape.landmarks[0].placements;
    assert_eq!(p[0].spin, 8.);
    assert_eq!((p[1].x, p[1].lift, p[1].spin), (21., 6., -5.));
    assert!(g.rule(r#"adjustLandmark("clock",{x:1},0)"#, 0).is_err());
    edit(
        &mut g,
        r#"landmark("clock",12,-52,4,[box("gold",[0,1,0],[1,2,1])])"#,
    );
    assert_eq!(
        g.mood.environment.landscape.landmarks[0].placements.len(),
        1
    );
    edit(&mut g, r#"eraseLandmark("clock")"#);
    assert_eq!(g.mood, original);
}

#[test]
fn outside_each_samples_the_new_map_and_reuses_the_original_lot_ids() {
    let mut g = scene(613998);
    let initial = g.mood.clone();
    edit(&mut g, "landscape({town:0})");
    let rule = r##"landscape({town:1,modern:1});
        outsideEach("building",({x,key})=>({lift:8+Math.sin(x*.2),spin:key%2?12:-12,color:"#FFAC11"}))"##;
    edit(&mut g, rule);
    let mapped = g.mood.clone();
    let l = &mapped.environment.landscape;
    let view = crate::environment::survey(g.hotel.seed, g.hotel.footprint_site(), l).unwrap();
    let samples = &l.districts[0].samples;
    assert_eq!(l.districts.len(), 1);
    assert!(samples.len() > 64);
    let buildings = view
        .parcels
        .iter()
        .filter(|p| p.kind == "building")
        .collect::<Vec<_>>();
    assert_eq!(samples.len(), buildings.len());
    for p in &buildings {
        let patch = samples[&p.key];
        assert!((patch.lift.unwrap() - (8. + (p.base.x * 0.2).sin())).abs() < 1e-4);
        assert_eq!(patch.color, Some(0xffac11));
        let spin = if p.key % 2 != 0 { 12f32 } else { -12f32 };
        assert_eq!(view.instances[p.range.start].motion[2], spin.to_radians());
    }
    let brief = g.world_brief();
    assert!(brief.contains("sampledLots") && !brief.contains("\"samples\":{"));
    let saved = serde_json::to_string(l).unwrap();
    assert!(!saved.contains("outsideEach"));
    assert_eq!(*l, serde_json::from_str(&saved).unwrap());
    edit(
        &mut g,
        &format!("outside('{}',{{spin:0}})", buildings[0].id()),
    );
    edit(&mut g, r#"outsideEach("building",p=>({bob:2}))"#);
    let next = crate::environment::survey(
        g.hotel.seed,
        g.hotel.footprint_site(),
        &g.mood.environment.landscape,
    )
    .unwrap();
    let singled = next
        .parcels
        .iter()
        .find(|p| p.id() == buildings[0].id())
        .unwrap();
    assert_eq!(next.instances[singled.range.start].motion[2..], [0., 2.]);
    edit(&mut g, "restoreOutside()");
    edit(&mut g, rule);
    assert_eq!(g.mood, mapped);
    for bad in [
        "outsideEach('building',()=>null)",
        "outsideEach('building',()=>({lift:90}))",
        "outsideEach('building',()=>({lift:0,typo:7}))",
        "outsideEach('building',()=>({roll:180,stretch:5,scale:5}))",
        "outsideEach('building',()=>({bob:2}),[0,0,1])",
        "outsideEach('building',()=>{landscape({town:0});return {spin:4}})",
        "outsideEach('building.7',()=>({scale:1}))",
    ] {
        assert!(g.rule(&format!("w.dark=true;{bad}"), 0).is_err(), "{bad}");
        assert_eq!(g.mood, mapped);
    }
    edit(&mut g, "resetEnvironment()");
    assert_eq!(g.mood, initial);
}

#[test]
fn environment_aim_at_one_house_change_it_and_restore_it() {
    let mut g = scene(613998);
    g.camera.p = vec2(1., -16.6);
    g.camera.yaw = 0.;
    g.camera.pitch = 0.;
    let initial = g.mood.clone();
    let brief = |g: &Game| serde_json::from_str::<serde_json::Value>(&g.world_brief()).unwrap();
    let b = brief(&g);
    let target = b["aimedOutside"]
        .as_str()
        .unwrap_or_else(|| panic!("No house in {b}"));
    assert!(target.starts_with("building."), "{target}");
    for bad in [
        "outside('building.4294967294',{lift:4})",
        "outside('tree',{lift:12},[0,0,1])",
        "outside('tree',{color:Infinity})",
        "outside('building',{roll:180,scale:5,stretch:5})",
        "outside('house',{hidden:true})",
    ] {
        assert!(g.rule(&format!("w.dark=true;{bad}"), 0).is_err(), "{bad}");
        assert_eq!(g.mood, initial);
    }
    edit(
        &mut g,
        &format!(
            "outside('{target}',{{color:'#fcba51',roll:180}});outside('{target}',{{lift:23,bob:3,spin:7}})"
        ),
    );
    let l = &g.mood.environment.landscape;
    assert_eq!(l.districts.len(), 1);
    let order = &l.districts[0];
    assert_eq!(order.patch.color, Some(0xfcba51));
    assert_eq!(order.patch.lift, Some(23.));
    assert_ne!(brief(&g)["aimedOutside"], target);
    let map = crate::environment::survey(g.hotel.seed, g.hotel.footprint_site(), l).unwrap();
    let at = map
        .parcels
        .iter()
        .find(|p| p.id() == target)
        .unwrap()
        .center;
    let v = at - crate::data::xz(g.camera.p, g.camera.eye);
    g.camera.pitch = (v.y + 1.5).atan2(-v.z);
    advance(&mut g, 1.4);
    assert_eq!(brief(&g)["aimedOutside"], target);
    edit(&mut g, &format!("restoreOutside('{target}')"));
    assert_eq!(g.mood, initial);
    edit(
        &mut g,
        "outside('lamp',{hidden:true});outside('tree',{hidden:true})",
    );
    edit(&mut g, "restoreOutside()");
    assert_eq!(g.mood, initial);
}
#[test]
fn environment_target_a_screen_but_look_through_a_ring() {
    let mut g = scene(613998);
    g.camera.p = vec2(1., -16.6);
    g.camera.yaw = 0.;
    g.camera.pitch = 0.;
    let brief = |g: &Game| serde_json::from_str::<serde_json::Value>(&g.world_brief()).unwrap();
    let start = brief(&g);
    edit(
        &mut g,
        r#"landmark('Screen',1,-24,3,[box('stone',[0,2.5,0],[1.5,5,.5],0)])"#,
    );
    let b = brief(&g);
    assert!(b["aimedOutside"].is_null());
    assert_eq!(b["aimedLandmark"]["name"], "Screen");
    assert_eq!(b["aimedLandmark"]["index"], 1);
    let base = crate::environment::survey(
        g.hotel.seed,
        g.hotel.footprint_site(),
        &g.mood.environment.landscape,
    )
    .unwrap()
    .assemblies[0]
        .anchors[0]
        .transform
        .w_axis
        .y;
    // A suspended, upright hoop with its opening at eye height.
    let lift = g.camera.eye - (base - 0.08) - 3.4;
    edit(
        &mut g,
        &format!(
            "eraseLandmark('Screen');landmark('Gate',1,-24,3,[hoop('gold',[0,1.13,0],1,.075,[90,0,0])],{{lift:{lift}}})"
        ),
    );
    let looking = brief(&g);
    assert_eq!(looking["aimedOutside"], start["aimedOutside"]);
    assert!(looking["aimedLandmark"].is_null());
    g.camera.yaw = -(3f32 / 7.4).atan();
    assert_eq!(brief(&g)["aimedLandmark"]["name"], "Gate");
}

#[test]
fn environment_overlapping_selections_maintain_per_field_precedence() {
    let mut g = scene(613998);
    edit(
        &mut g,
        "outside('building',{color:0xff0000});outside('building.14',{color:0x0000ff});outside('building',{bob:2})",
    );
    let map = crate::environment::survey(
        g.hotel.seed,
        g.hotel.footprint_site(),
        &g.mood.environment.landscape,
    )
    .unwrap();
    let blue = map
        .parcels
        .iter()
        .find(|p| p.id() == "building.14")
        .unwrap();
    let parts = &map.instances[blue.range.clone()];
    assert!(parts.iter().all(|i| i.color < 256 && i.motion[3] == 2.));
    edit(&mut g, "restoreOutside('building.14')");
    let map = crate::environment::survey(
        g.hotel.seed,
        g.hotel.footprint_site(),
        &g.mood.environment.landscape,
    )
    .unwrap();
    assert!(
        map.instances[blue.range.clone()]
            .iter()
            .all(|i| i.color >= 65536 && i.motion[3] == 2.)
    );
}

#[test]
fn environment_edits_are_atomic_and_do_not_restart_the_set() {
    let mut g = scene(613998);
    let before = g.mood.clone();
    let revision = g.hotel.revision;
    for invalid in [
        "landscape({town:4})",
        "sky({ridges:10})",
        "landscape({sno:1})",
        "sculpt(1,2,3,Infinity)",
        "planet(1,2,3,0xff000000)",
        "for(let i=0;i<25;i++)sculpt(7,8,9,1)",
    ] {
        assert!(
            g.rule(&format!("w.dark=true;{invalid}"), 0).is_err(),
            "{invalid}"
        );
        assert_eq!(g.mood, before);
    }
    let bad = g
        .rule("landscape({waterOffset:-5})", 0)
        .unwrap_err()
        .to_string();
    assert!(bad.contains("waterOffset") && bad.contains("town"), "{bad}");
    edit(&mut g, "fallCandle()");
    advance(&mut g, 1.);
    let fallen = g.world.stands.iter().filter(|s| !s.upright).count();
    assert!(fallen > 0);
    let until = g.people[2].directed;
    let result=g.rule("sky({aurora:1,moon:0});landscape({town:0,lake:'#7744f9'});planet(8,24,6,0x9a42bc,true);sculpt(1,-50,20,14)",0).unwrap();
    assert!(result.contains("town") && result.contains("aurora"));
    assert_eq!(g.hotel.revision, revision);
    assert_eq!(g.world.stands.iter().filter(|s| !s.upright).count(), fallen);
    assert_eq!(g.people[2].directed, until);
    assert_eq!(g.mood.environment.landscape.lake, 0x7744f9);
    assert!(g.mood.environment.sky.bodies[0].rings);
    edit(&mut g, "undoSculpt();clearPlanets()");
    assert!(g.mood.environment.landscape.brushes.is_empty());
    assert!(g.mood.environment.sky.bodies.is_empty());
    edit(&mut g, "resetEnvironment()");
    assert_eq!(g.mood.environment, before.environment);
}
#[test]
fn environment_fields_have_real_scale_aim_and_witnesses() {
    let mut g = scene(SEED);
    g.camera.p = vec2(5.49, -16.62);
    g.camera.yaw = 0.;
    g.camera.pitch = -0.55;
    g.people[0].pos = vec2(0., -14.);
    g.people[7].pos = vec2(0., 12.35);
    let brief: serde_json::Value = serde_json::from_str(&g.world_brief()).unwrap();
    let view = &brief["view"];
    assert!(view["terrainHitXYZ"][2].as_f64().unwrap() < -25.);
    assert!(
        view["ahead_X_Z_surfaceY_clearRadius_liftOverRidge"]
            .as_array()
            .unwrap()
            .len()
            >= 6
    );
    edit(&mut g, "sculpt(5,-54,14,11)");
    assert!(
        g.people[0]
            .observation
            .as_ref()
            .is_some_and(|s| s.contains("ground rises"))
    );
    assert!(g.people[7].observation.is_none());
    assert!(
        !g.prompt_for(Channel::Guest(7), "Hi", false)
            .contains("ground rises")
    );
    edit(
        &mut g,
        r#"mapField("rise",(x,z)=>8*Math.cos(Math.hypot(x,z)*0.15));mapField("forest",(x,z)=>x<0?.94:0);mapField("town",(x,z)=>z<-72?1:0)"#,
    );
    let land = &g.mood.environment.landscape;
    assert_eq!(land.fields.rise_at(Vec2::ZERO), 8.);
    assert!((land.fields.forest_at(vec2(-32., 0.), 0.) - 0.94).abs() < 1e-5);
    assert_eq!(land.fields.town_at(vec2(-4., 0.), 1.), 0.);
    assert!(
        g.world_brief().len() < 5000,
        "{} bytes",
        g.world_brief().len()
    );
    let before = g.mood.clone();
    for s in [
        "mapField('snow',()=>1)",
        "mapField('forest',()=>200)",
        "mapField('rise',()=>NaN)",
        "landscape({fields:{rise:[2,4,8]}})",
    ] {
        assert!(g.rule(s, 0).is_err(), "{s}");
        assert_eq!(g.mood, before);
    }
    edit(&mut g, "clearField('rise');landscape({forest:1,town:0})");
    assert_eq!(g.mood.environment.landscape.fields, Default::default());
}
#[test]
fn a_cached_script_library_keeps_each_world_isolated() {
    let mut a = scene(SEED);
    let mut b = scene(SEED + 1);
    let baseline = b.mood.environment.clone();
    for _ in 0..3 {
        edit(
            &mut a,
            "globalThis.leak=42;Array.prototype.secret=1;sky({moon:3});sky=()=>{throw Error('stale function')}",
        );
        assert!(
            a.rule("while(true){}", 0)
                .unwrap_err()
                .to_string()
                .contains("interrupted")
        );
        assert!(
            a.rule("globalThis.leak=new Array(1e7).fill('x')", 0)
                .is_err()
        );
        for world in [&mut a, &mut b] {
            edit(
                world,
                "if('leak' in globalThis||[].secret)throw Error('shared');sky({moon:2});resetEnvironment();w.dark=!w.dark",
            );
        }
        assert_eq!(b.mood.environment, baseline);
    }
}

#[test]
fn environment_dense_repeated_edit_and_reset() {
    let mut g = scene(SEED);
    let original = g.mood.environment.clone();
    let mut times = vec![];
    for _ in 0..6 {
        let start = std::time::Instant::now();
        edit(
            &mut g,
            r#"mapField("rise",(x,z)=>Math.sin(x*.13)*Math.cos(z*.1)*25);mapField("town",(x,z)=>1-Math.min(1,Math.abs(x*z)*.001));mapField("forest",(x,z)=>Math.abs(Math.cos((x+z)*.08)));sky({moon:5.5})"#,
        );
        times.push(start.elapsed());
        assert!(g.mood.environment.landscape.fields.forest.len() > 3000);
        edit(&mut g, "sky({aurora:1})");
        edit(&mut g, "resetEnvironment()");
        assert_eq!(g.mood.environment, original);
    }
    eprintln!("Triple field timings {times:?}");
    assert!(g.rule("while(true){}", 0).is_err());
    assert_eq!(g.mood.environment, original);
}
#[test]
fn environment_edits_follow_the_active_visit_and_queue() {
    let mut g = Game::new(SEED).unwrap();
    g.enable_frame();
    g.start();
    edit(
        &mut g,
        "inSeconds(3,'sky({aurora:1.5});landscape({forest:0.81})')",
    );
    edit(&mut g, "sky({stars:2});landscape({town:0})");
    assert_eq!(g.mood.environment.sky.aurora, 0.);
    let hotel = g.mood.environment.clone();
    descend(&mut g, 0);
    edit(&mut g, "holdTrain()");
    let rail = g.mood.environment.clone();
    assert_ne!(rail, hotel);
    assert!(g.persona(Channel::Architect).contains("sculpt("));
    edit(&mut g, "landscape({relief:2.9});sky({moon:6})");
    let snowy = g.mood.environment.clone();
    descend(&mut g, 2);
    let glass = g.mood.environment.clone();
    assert_eq!(glass.landscape.town, 0.);
    assert_ne!(snowy, glass);
    edit(&mut g, "planet(2,37,3,'#884422')");
    advance(&mut g, 4.);
    edit(&mut g, "resetEnvironment()");
    assert_eq!(g.mood.environment, glass);
    g.wake().unwrap();
    assert_eq!(g.mood.environment, snowy);
    edit(&mut g, "resetEnvironment()");
    assert_eq!(g.mood.environment, rail);
    g.wake().unwrap();
    assert_eq!(g.mood.environment, hotel);
    advance(&mut g, 4.);
    assert!(g.queue.is_empty());
    assert_eq!(g.mood.environment.sky.aurora, 1.5);
    assert_eq!(g.mood.environment.sky.stars, 2.);
    assert_eq!(g.mood.environment.landscape.town, 0.);
}

#[test]
fn scenery_edit_a_car_and_walk_below_the_real_mesh() {
    let mut g = scene(613998);
    let point = vec2(-6., 13.5);
    let start = vec2(-6., 10.);
    assert!(!g.nav.player(point, 0.));
    g.camera.p = start;
    g.camera.yaw = std::f32::consts::PI;
    g.camera.pitch = -0.27;
    let brief: serde_json::Value = serde_json::from_str(&g.world_brief()).unwrap();
    assert_eq!(brief["aimedFixture"], "car.1");
    let count = g.hotel.solids.len();
    g.walk(point - start);
    assert!(g.camera.p.distance(point) > 1.);
    g.camera.p = start;
    edit(&mut g, "alter('car.1',{lift:2.5,metal:.9,color:'#8194d3'})");
    assert!(g.nav.player(point, 0.) && g.nav.clear(point));
    assert!(!g.nav.player(point, 1.));
    assert!(!g.nav.player(vec2(-12., 13.5), 0.));
    assert_eq!(g.hotel.solids.len(), count);
    g.walk(point - start);
    assert!(g.camera.p.distance(point) < 0.03);
    let old = g.hotel.revision;
    assert!(g.rule("restoreFixture('car')", 0).is_err());
    assert_eq!(old, g.hotel.revision);
    g.camera.p = start;
    edit(&mut g, "alter('car',{hidden:true})");
    assert!(g.nav.player(vec2(-12., 13.5), 0.));
    assert!(g.hotel.solids.len() < count);
    edit(&mut g, "restoreFixture('car')");
    assert_eq!(g.hotel.solids.len(), count);
    assert!(!g.nav.player(point, 0.));
}
#[test]
fn scenery_clue_moves_with_suitcase_and_undo_recovers_it() {
    let mut g = scene(613998);
    let trace = |g: &Game| {
        g.hotel
            .traces
            .iter()
            .find(|t| t.room == "garage")
            .map(|t| t.point)
    };
    let start = trace(&g).unwrap();
    let old = g.mood.clone();
    for s in [
        "alter('imaginary',{hidden:true})",
        "alter('floor',{hidden:true})",
        "alter('table',{scale:-1})",
        "alter('car',{x:1,z:3})",
        "alter('wall.1',{lift:1})",
        "alter('chair.1',{glow:12})",
        "alter('car',{color:0xfefefe,lift:Infinity})",
        "alter('table.1',{texture:'wood'})",
        "sky({moon:7});alter('car.1',{x:0/0,color:1})",
    ] {
        assert!(g.rule(&format!("w.dark=true;{s}"), 0).is_err(), "{s}");
        assert_eq!(g.mood, old);
    }
    edit(
        &mut g,
        "alter('suitcase.2',{x:3.1,z:14.2,yaw:45,scale:1.5})",
    );
    let moved = trace(&g).unwrap();
    assert!(moved.distance(glam::vec3(3.1, 0.825, 14.2)) < 0.001);
    assert!(!g.nav.player(vec2(3.1, 14.2), 0.));
    edit(&mut g, "alter('suitcase.2',{hidden:true})");
    assert!(trace(&g).is_none());
    edit(&mut g, "restoreFixture()");
    assert_eq!(trace(&g), Some(start));
    assert_eq!(g.mood, old);
}
#[test]
fn scenery_changes_follow_the_active_room_and_a_custom_object() {
    let mut g = Game::new(SEED).unwrap();
    g.enable_frame();
    g.start();
    edit(
        &mut g,
        "alter('chair',{lift:2.4});alter('floor',{texture:'wood',color:'#c58565'})",
    );
    let count = g.hotel.solids.len();
    let start = g.mood.fixes.clone();
    descend(&mut g, 0);
    assert!(g.mood.fixes.is_empty());
    let n = g.hotel.solids.len();
    edit(&mut g, "alter('bench',{hidden:true})");
    assert!(g.hotel.solids.len() < n);
    assert!(g.rule("alter('car',{hidden:true})", 0).is_err());
    descend(&mut g, 2);
    edit(&mut g, "alter('tree',{hidden:true})");
    assert!(
        g.hotel
            .fixtures
            .all
            .iter()
            .filter(|f| f.kind == "tree")
            .all(|f| f.hidden())
    );
    assert!(g.rule("alter('cabinet',{hidden:true})", 0).is_err());
    g.wake().unwrap();
    assert!(g.hotel.fixtures.get("bench.1").unwrap().hidden());
    g.wake().unwrap();
    assert_eq!(g.mood.fixes, start);
    assert_eq!(g.hotel.solids.len(), count);
    edit(
        &mut g,
        "craft('column',-6,10,[box('stone',[0,1,0],[1,2,1])])",
    );
    assert!(!g.nav.player(vec2(-6., 10.), 0.));
    edit(
        &mut g,
        "moveProp('column',-6,10,-5,10);styleProp('column',-5,10,{glow:2,lift:2,scale:.5})",
    );
    assert!(g.nav.player(vec2(-6., 10.), 0.) && g.nav.player(vec2(-5., 10.), 0.));
    assert!(!g.nav.player(vec2(-5., 10.), 1.));
}
#[test]
fn scenery_colliders_follow_the_composed_transform() {
    let mut g = scene(SEED);
    edit(&mut g, "alter('chair.2',{yaw:-45})");
    let solids =
        |id: &str| g.hotel.solids[g.hotel.fixtures.get(id).unwrap().solids.clone()].to_vec();
    let a = solids("chair.1");
    let b = solids("chair.2");
    assert!(!a.is_empty() && a.len() == b.len());
    for (a, b) in a.iter().zip(b) {
        assert!(a.size.abs_diff_eq(b.size, 0.0001));
    }
    edit(
        &mut g,
        "craft('plaque',-6,10,[box('stone',[0,.02,0],[.8,.04,.8])])",
    );
    let p = || vec2(-6., 10.);
    assert!(g.nav.player(p(), 0.));
    edit(&mut g, "styleProp('plaque',-6,10,{lift:1.26})");
    assert!(!g.nav.player(p(), 0.));
    edit(&mut g, "styleProp('plaque',-6,10,{lift:0,scale:5})");
    assert!(!g.nav.player(p(), 0.));
}
#[test]
fn scenery_colliders_use_the_final_vertices_of_authored_rotated_parts() {
    let mut g = scene(SEED);
    edit(
        &mut g,
        "craft('thin',-6,10,[box('stone',[0,1,0],[4,2,.1],0,[0,45,0])]);styleProp('thin',-6,10,{yaw:-45})",
    );
    let slab = g.hotel.solids.iter().find(|s| {
        s.size.x > 3.99 && s.size.x < 4.01 && s.size.y > 1.99 && s.size.y < 2.01 && s.size.z < 0.11
    });
    assert!(slab.is_some());
    assert!(!g.nav.player(vec2(-6., 10.), 0.));
    assert!(g.nav.player(vec2(-6., 10.6), 0.));
}
#[test]
fn intro_controls_clock_and_ending() {
    let mut g = Game::new(SEED).unwrap();
    assert_eq!(g.focus(), Some(0));
    g.camera.pitch = 1.1;
    assert_eq!(g.focus(), None);
    g.camera.pitch = -0.06;
    g.advance(0.5);
    assert_eq!(g.r.ticks, 0);
    g.start();
    g.input.forward = 1.;
    g.advance(1.0);
    assert!(g.can_talk(0));
    assert_eq!(g.focus(), Some(0));
    g.walk(vec2(0., -3.));
    assert!(g.camera.p.distance(g.people[0].pos) >= 0.949);
    g.mode(Mode::Chat(Channel::Guest(0)));
    g.advance(0.25);
    let at = g.r.ticks;
    assert!((36..=38).contains(&at));
    g.mode(Mode::Notes(None));
    g.advance(5.);
    assert_eq!(g.r.ticks, at);
    let correct = g.dream.answer;
    g.answer(if correct == 2 { 3 } else { 2 });
    assert_eq!(g.r.tension, 35);
    g.answer(correct);
    assert_eq!(g.r.outcome, 0);
    advance(&mut g, 12.1);
    g.answer(correct);
    assert_eq!(g.r.outcome, 1);
    assert!(g.ending().contains(NAMES[correct]));
}
#[test]
fn immediate_duet_directions_and_palms() {
    let mut g = scene(SEED);
    edit(&mut g, "postpone('toast',12)");
    assert_eq!(
        g.director.pending[0].at,
        g.dream.program().at("toast") + 12.
    );
    edit(&mut g, "cancel('toast')");
    assert_eq!(g.director.pending[0].id, "portrait");
    g.quick_effect("Start the first dance!").unwrap().unwrap();
    assert_eq!(phase(&g), Phase::Assembling);
    assert_ne!(g.people[0].gesture, Gesture::Duet);
    advance(&mut g, 9.);
    assert_eq!(phase(&g), Phase::Live);
    assert_eq!(g.people[0].gesture, Gesture::Duet);
    assert!(g.mood.balcony);
    let folder = Resources::locate().unwrap().wardrobe;
    let rack = Wardrobe::load(&folder).unwrap();
    let (skin, corners) = rack.actors()[0].mesh(&folder).unwrap();
    // Her back, sides and shoulders, without her arms.
    let body: Vec<_> = (corners.as_chunks::<3>().0.iter())
        .map(|t| t.map(|k| &skin[usize::from(k)]))
        .filter(|t| t.iter().all(|v| matches!(v.joints[0], 2..=5 | 15)))
        .collect();
    // How far a point is outside of her.
    let outside = |p: Vec3, bones: &[Mat4; PALETTE]| {
        let far = body.iter().map(|t| {
            let at = t.map(|v| {
                let held = v.joints.iter().zip(v.weights);
                held.map(|(&j, w)| bones[usize::from(j)].transform_point3(v.pos.into()) * w)
                    .sum::<Vec3>()
            });
            let share = nearest(at, p);
            let away = p - (at[0] * share.x + at[1] * share.y + at[2] * share.z);
            let bone = bones[usize::from(t[0].joints[0])];
            away.length()
                .copysign(away.dot(bone.transform_vector3(t[0].normal.into())))
        });
        far.min_by(|a, b| a.abs().total_cmp(&b.abs())).unwrap()
    };
    let (mut gap, mut rest) = (0_f32, [f32::MAX, f32::MIN]);
    for _ in 0..360 {
        g.tick();
        let [a, b] = [0, 1].map(|i| rack.sample(i, &g.people[i], g.time(), g.director.pose()));
        // Her right hand in his left, palm against palm. His right hand is
        // on her back.
        gap = gap.max((a.palms[0].distance(b.palms[1]) - 0.026).abs());
        let palm = outside(b.palms[0], &a.bones);
        rest = [rest[0].min(palm), rest[1].max(palm)];
    }
    println!("The middle of his hand is {rest:?} m outside of her");
    // The middle of a hand is 13 mm under its palm. Skin gives a little, and a
    // palm is hollow by less than a centimetre.
    assert!(rest[0] > 0.005 && rest[1] < 0.023, "{rest:?}");
    println!("Live duet maximum palm slip {:.3} mm", gap * 1000.);
    assert!(gap < 0.001, "palm slip {:.3} mm", gap * 1000.);
    assert!(!g.decide(4, "invite", "Mira", "Taking a walk", false));
    assert!(!g.decide(0, "visit", "garage", "Leaving", false));
    edit(&mut g, "gather('Mira','garden')");
    assert_eq!(phase(&g), Phase::Waiting);
    assert_ne!(g.people[0].gesture, Gesture::Duet);
    advance(&mut g, 6.);
    assert!(g.people[0].pos.y < -7.);
    edit(&mut g, "cancel('dance')");
    assert!(g.director.current.is_none());
}
#[test]
fn interrupted_reception_and_witnessed_key() {
    let mut g = scene(SEED);
    at_cue(&mut g, "dance", -1.);
    edit(&mut g, "ignite(1,2)");
    advance(&mut g, 2.);
    assert_eq!(phase(&g), Phase::Waiting);
    edit(&mut g, "extinguish()");
    advance(&mut g, 24.);
    assert_eq!(
        g.status(),
        "First dance",
        "at {}, {}",
        g.time(),
        g.director.summary()
    );
    assert!(g.people[0].pos.distance(g.people[1].pos) < 1.1);
    assert!(!g.opened.contains("observed"));
    advance(&mut g, 6.); // continue watching the duet before following the key
    g.camera.p = vec2(-0.2, 15.6);
    g.camera.pitch = 1.35;
    advance(&mut g, 8.);
    assert!(!g.opened.contains("observed"), "Looking at the ceiling");
    g.camera.pitch = -0.12;
    edit(&mut g, "roam('outside')");
    advance(&mut g, 1.1);
    assert!(
        !g.opened.contains("observed"),
        "Only the body is facing the key"
    );
    assert!(g.return_inside());
    advance(&mut g, 0.45);
    assert!(g.director.current.as_ref().unwrap().sight > 0.);
    edit(
        &mut g,
        "animate('Screen',box('stone',[0,1.5,0],[3,3,.1]),[0,14.3],{solid:false,ground:false,face:false})",
    );
    advance(&mut g, 1.);
    assert!(!g.opened.contains("observed"));
    assert_eq!(g.director.current.as_ref().unwrap().sight, 0.);
    edit(&mut g, "eraseMotion('Screen')");
    advance(&mut g, 0.5);
    assert!(!g.opened.contains("observed"), "Sight must be continuous");
    advance(&mut g, 0.5);
    assert!(
        g.opened.contains("observed"),
        "{:?} {} {}",
        g.people[g.dream.answer].pos,
        g.people[g.dream.answer].activity,
        g.director.summary()
    );
    edit(&mut g, "ignite(0,1)");
    assert_eq!(phase(&g), Phase::Waiting);
    assert_ne!(g.people[1].gesture, Gesture::Duet);
    assert!(g.people[0].activity.contains("Escaping"));
}
#[test]
fn damaged_film_waits_for_the_photographer_to_try_the_shutter() {
    let mut g = scene(613998);
    at_cue(&mut g, "portrait", -8.);
    let ada = role("photographer");
    let request = "make the camera film broken so when they try to take a photo it doesn't work";
    let observed = g.people[ada].observation.clone();
    let mut company = crate::bridge::Company::new(&Resources::locate().unwrap(), true);
    company.ask(&mut g, Channel::Architect, request, false);
    let line = g.dialogue.context(Channel::Architect);
    assert!(line.contains("film"), "{line}");
    assert_eq!(g.people[ada].observation, observed);
    assert!(
        !g.prompt_for(Channel::Guest(ada), "How’s the camera?", false)
            .contains("jammed")
    );
    assert!(
        g.prompt_for(Channel::Architect, "", false)
            .contains("jammed")
    );
    edit(&mut g, "after('portrait','hem(true)')");
    advance(&mut g, 10.);
    assert_eq!(phase(&g), Phase::Live);
    assert!(g.director.flash_until < g.time());
    assert!(!g.status().contains("jam"));
    advance(&mut g, 1.6);
    assert!(g.status().contains("jam"), "{}", g.status());
    assert!(
        g.people[ada]
            .observation
            .as_deref()
            .unwrap_or("")
            .contains("film")
    );
    assert!(
        g.local_reply(ada, "What happened to the film?")
            .contains("film")
    );
    assert!(g.director.flash_until < g.time());
    assert_eq!(g.people[ada].gesture, Gesture::Camera);
    for _ in 0..20 * 60 {
        g.tick();
        assert!(g.director.flash_until < g.time());
    }
    assert!(g.queue.is_empty() && g.people[0].hem_since.is_none());
    assert!(g.director.current.is_none());
    at_cue(&mut g, "dance", 2.);
    assert!(g.director.live() && g.director.current.as_ref().unwrap().duet());
}

#[test]
fn repairing_the_film_saves_the_same_group_photo() {
    let mut g = scene(613998);
    g.queue_request("when the photo starts, jam the camera", true)
        .unwrap()
        .unwrap();
    g.queue_request("after the photo, lights out", true)
        .unwrap()
        .unwrap();
    at_cue(&mut g, "portrait", 3.5);
    assert!(g.status().contains("jam"));
    assert!(g.director.pose().camera_down > 0.9);
    assert!(!g.mood.dark && !g.queue.is_empty());
    g.quick_effect("reload Ada’s camera").unwrap().unwrap();
    advance(&mut g, 0.8);
    assert!(g.director.flash_until < 0. && g.director.pose().camera_down == 0.);
    advance(&mut g, 1.);
    assert!(g.director.flash_until > g.dream.program().at("portrait") + 4.);
    advance(&mut g, 20.);
    assert!(g.mood.dark && g.queue.is_empty());
    assert!(g.quick_effect("don't break the camera").is_none());
    assert!(g.quick_effect("break Nico's camera").is_none());
    assert!(g.quick_effect("when it snows jam the film").is_none());
}

#[test]
fn film_and_failed_exposures_are_local_to_a_visit_and_recoverable() {
    use crate::photograph::Film;
    let mut g = scene(SEED);
    g.enable_frame();
    edit(&mut g, "jamCamera()");
    descend(&mut g, 0);
    assert_eq!(g.set.film, Film::Ready);
    edit(&mut g, "holdTrain()");
    descend(&mut g, 2);
    assert!(g.rule("w.dark=true;jamCamera()", 0).is_err());
    assert!(!g.mood.dark);
    use_at(&mut g, "lamp", vec2(1.45, 0.));
    use_at(&mut g, "negative", vec2(0., 1.36));
    g.wake().unwrap();
    g.queue_request("when the photo starts, break the film", true)
        .unwrap()
        .unwrap();
    g.queue_request("after the photo, set gravity to 20%", true)
        .unwrap()
        .unwrap();
    g.request_picture(dream_layers::Method::Timer).unwrap();
    g.camera.p = vec2(-3.77, 7.9);
    advance(&mut g, 25.);
    assert!(g.set.countdown_started && g.set.shoot.is_some());
    assert_eq!(g.set.film, Film::Stalled);
    assert!(g.set.exposure.is_none() && g.contract().unwrap().idea().is_none());
    assert!(g.mood.gravity == 1. && !g.queue.is_empty());
    g.quick_effect("replace the film").unwrap().unwrap();
    advance(&mut g, 1.);
    assert!(g.set.exposure.is_none());
    advance(&mut g, 8.);
    assert!(g.set.exposure.is_some() && g.contract().unwrap().idea().is_some());
    assert!(
        (g.mood.gravity - 0.2).abs() < 0.001 && g.queue.is_empty(),
        "gravity {}, queue {:?}, {}",
        g.mood.gravity,
        g.queue.ids(),
        g.dialogue.context(Channel::Architect)
    );
    g.wake().unwrap();
    assert_eq!(g.set.film, Film::Jammed);
    advance(&mut g, 40.);
    assert!(g.r.outcome == 0 && g.set.exposure.is_none() && g.set.film == Film::Stalled);
    edit(&mut g, "reloadCamera()");
    advance(&mut g, 12.);
    assert!(g.r.outcome == 1 && g.set.exposure.is_some());
}

#[test]
fn group_photo_needs_light() {
    let mut g = scene(SEED);
    edit(&mut g, "stage('toast')");
    advance(&mut g, 10.);
    assert_eq!(g.people[1].gesture, Gesture::Toast);
    edit(&mut g, "stage('portrait')");
    advance(&mut g, 10.);
    assert_eq!(g.people[2].gesture, Gesture::Camera);
    edit(&mut g, "w.dark=true");
    advance(&mut g, 1.);
    assert_eq!(phase(&g), Phase::Waiting);
    edit(&mut g, "w.dark=false");
    advance(&mut g, 3.);
    assert_eq!(phase(&g), Phase::Live);
    drop(g);
    let mut g = scene(SEED + 1);
    at_cue(&mut g, "portrait", 2.);
    assert_eq!(g.r.deadline, 720 * 30);
    assert_eq!(phase(&g), Phase::Live);
    assert_eq!(
        g.director.current.as_ref().unwrap().cue.location(),
        "garden"
    );
}
#[test]
fn pursuit_and_game_over() {
    let mut g = scene(SEED);
    g.blood(75);
    assert_eq!(g.people.iter().filter(|a| a.hunter.is_some()).count(), 3);
    advance(&mut g, 0.42);
    assert_eq!(g.hits, 0);
    g.blood(25);
    assert_eq!(g.people.iter().filter(|a| a.hunter.is_some()).count(), 7);
    advance(&mut g, 16.);
    assert_eq!(g.r.outcome, 2);
    assert_eq!(g.hits, 3);
}
#[test]
fn seeing_through_a_hole_is_different_from_walking_through_it() {
    let mut g = scene(SEED);
    let eye = |z| glam::vec3(0., 1.54, z);
    let at = vec2(0., 9.);
    let approach = vec2(0., 7.5);
    let beyond = vec2(0., 10.3);
    assert!(!g.nav.line(eye(8.), eye(10.)));
    g.quick_effect("make a peephole in the garage wall")
        .unwrap()
        .unwrap();
    assert!(g.nav.line(eye(8.), eye(10.)));
    assert!(!g.nav.player(at, 0.) && !g.nav.clear(at));
    assert!(g.nav.route(approach, beyond).unwrap().len() > 1);
    g.camera.p = approach;
    g.walk(beyond - approach);
    assert!(g.camera.p.y < 8.6);
    // Neither additional opening is full height. Their union is.
    edit(&mut g, "carve(0,0.43,0.72); carve(0,1.34,0.74)");
    assert!(g.nav.player(at, 0.) && g.nav.clear(at));
    assert_eq!(g.nav.route(approach, beyond).unwrap().len(), 1);
    g.walk(at - g.camera.p);
    assert!(g.camera.p.distance(at) < 0.002);
    assert!(g.rule("restoreWall()", 0).is_err());
    assert_eq!(g.mood.cuts.len(), 3);
    g.walk(beyond - at);
    edit(&mut g, "restoreWall()");
    assert!(g.mood.cuts.is_empty());
    assert!(!g.nav.line(eye(8.), eye(10.)));
}

#[test]
fn body_blocking_and_low_gravity() {
    let mut g = scene(SEED);
    g.walk(vec2(0., 4.));
    assert!(g.camera.p.y < 9.);
    let prev = g.mood.clone();
    assert!(g.rule("create('wall',0,8.62); w.dark=true", 0).is_err());
    assert_eq!(g.mood, prev);
    edit(&mut g, "carve()");
    g.walk(vec2(0., 0.5));
    assert!((g.camera.p.y - 9.).abs() < 0.35);
    assert!(g.rule("restoreWall()", 0).is_err());
    g.walk(vec2(0., 2.));
    assert!(g.camera.p.y > 10.);
    edit(&mut g, "restoreWall()");
    g.quick_effect("Set gravity to 20%").unwrap().unwrap();
    g.jump();
    advance(&mut g, 1.);
    assert!(g.feet > 2.4);
    advance(&mut g, 3.);
    assert_eq!(g.feet, 0.);
    g.quick_effect("no gravity").unwrap().unwrap();
    g.jump();
    advance(&mut g, 3.);
    assert_eq!(g.feet, 0.);
    g.camera.p = Vec2::ZERO;
    g.look(40., 10.);
    assert!(g.camera.yaw < 0.);
}
#[test]
fn evidence_on_every_route() {
    for seed in SEED..SEED + 3 {
        let mut g = scene(seed);
        assert_eq!(g.dream.mission().clues.len(), g.hotel.traces.len());
        for trace in g.hotel.traces.clone() {
            let p = vec2(trace.point.x, trace.point.z);
            let offset = match trace.room {
                "garage" => vec2(-1.1, -1.3),
                "suites" => vec2(-1.6, 0.),
                _ => vec2(0., 1.55),
            };
            face(&mut g, p, offset);
            g.camera.pitch = -0.53;
            g.tick();
            assert!(!g.opened.contains(trace.room));
            assert_eq!(
                g.fixture().map(|t| t.0),
                Some(trace.room),
                "{} at {:?}",
                trace.room,
                p
            );
            if g.has_sealed_safe() && trace.room == "suites" {
                assert!(g.use_fixture());
                assert!(!g.opened.contains(trace.room));
                g.quick_effect("crack the safe").unwrap().unwrap();
                assert!(!g.has_sealed_safe());
            }
            assert!(g.use_fixture());
            assert!(g.opened.contains(trace.room));
            let before = g.notes.len();
            assert!(g.use_fixture());
            assert_eq!(g.notes.len(), before);
        }
        assert_eq!(g.notes.len(), g.dream.mission().clues.len());
    }
}
#[test]
fn both_programmes_run_in_real_time() {
    for seed in SEED..SEED + 3 {
        let mut g = scene(seed);
        let mut events = Vec::new();
        for _ in 0..g.dream.program().seconds as usize * 60 {
            g.tick();
            if let Some(r) = &g.director.current
                && r.phase == Phase::Live
                && events.last() != Some(&r.cue.id)
            {
                println!("{seed} {} {:.2}s {}", r.cue.id, g.time(), r.cue.location());
                events.push(r.cue.id.clone());
            }
        }
        assert_eq!(
            events,
            g.dream
                .program()
                .cues
                .iter()
                .map(|c| c.id.clone())
                .collect::<Vec<_>>()
        );
        assert_eq!(g.r.outcome, 3);
    }
}

#[test]
fn entrances_and_all_clue_routes_across_seeds() {
    for seed in (0..48).chain([SEED, u32::MAX]) {
        let g = scene(seed);
        assert_eq!(g.focus(), Some(0), "seed {seed}, no initial lead");
        for room in g.dream.mission().clues.keys() {
            let where_at = g
                .hotel
                .traces
                .iter()
                .find(|t| t.room == room.as_str())
                .unwrap()
                .point;
            let target = vec2(where_at.x, where_at.z);
            let goal = g.nav.nearest(target);
            assert!(
                goal.distance(target) < 1.6,
                "seed {seed}, {room} out of reach"
            );
            assert!(
                g.nav.route(g.camera.p, goal).is_some(),
                "seed {seed}, {room} disconnected"
            );
            assert!(
                g.nav.line(xz(goal, 1.45), xz(target, 1.25)),
                "seed {seed}, {room} sightline blocked"
            );
        }
    }
}

#[test]
fn all_architect_props_have_a_representation() {
    use crate::{dragon::Section, geometry::Shape, hotel::Hotel};
    let d = Dream::new(SEED);
    let mut w = Mood::new(&d);
    for (i, asset) in ASSETS.iter().enumerate() {
        w.props.push(Prop::new(
            asset,
            (i % 7) as f32 * 4. - 12.,
            (i / 7) as f32 * 4. - 4.,
        ));
    }
    let h = Hotel::new(&d, &w);
    assert!(h.loose.iter().any(|p| p.asset == "case"));
    assert!(h.loose.iter().any(|p| p.asset == "gift"));
    assert_eq!(h.dragons.len(), 1);
    assert!(!h.stands.is_empty());
    for &kind in &[
        "chair",
        "camera",
        "rangefinder",
        "bench",
        "door",
        "tree",
        "table",
        "car",
        "fountain",
        "waterfall",
        "rug",
    ] {
        assert!(
            h.room
                .opaque
                .keys()
                .chain(h.room.alpha.keys())
                .any(|shape| matches!(shape,Shape::Recipe(used,..) if *used==kind)),
            "missing {kind}"
        );
    }
    for part in [
        Section::Head,
        Section::Jaw,
        Section::Body,
        Section::Tail,
        Section::Wing,
    ] {
        let m = crate::geometry::Mesh::make(Shape::Dragon(part), &Default::default());
        assert!(
            !m.indices.is_empty() && m.indices.iter().all(|&i| (i as usize) < m.vertices.len())
        );
        assert!(
            m.vertices
                .iter()
                .all(|v| v.position.iter().chain(&v.normal).all(|n| n.is_finite()))
        );
    }
}

#[test]
fn an_existing_prop_cannot_keep_its_validation_after_the_geometry_changes() {
    let base = Mood::new(&Dream::new(SEED));
    let placed = Change::parse(
        &base,
        "craft('Block',1,-3,[box('wood',[0,.24,0],[.52,.48,.45])])",
    )
    .unwrap()
    .w;
    let prop = placed.props.last().unwrap();
    let invalid = "w.props.at(-1).design.parts[0].at[1]=4";
    let reason = Change::parse(&placed, invalid)
        .expect_err("detached geometry")
        .to_string();
    assert!(reason.contains(".design"), "{reason}");
    let moved = Change::parse(&placed, "w.props.at(-1).x = 0").unwrap().w;
    let last = moved.props.last().unwrap();
    assert!(std::sync::Arc::ptr_eq(&prop.instance, &last.instance));
    assert_eq!(last.x, 0.);
    assert_eq!(prop.design, last.design);
}

#[test]
fn craft_rejects_disconnected_parts_then_projects_undo_and_collision() {
    use crate::geometry::{Mesh, Shape};
    let mut g = scene(SEED);
    let p = vec2(1., -3.);
    assert!(g.nav.clear(p));
    let before = g.hotel.revision;
    assert!(
        g.rule("craft('scope',1,-3,[box('wood',[0,1,0],[1,1,1])])", 1)
            .is_err()
    );
    assert_eq!(g.hotel.revision, before);
    let result = g.rule(r#"const a = [0,1.3,0];
        craft('brass telescope',1,-3,[
            tripod('wood',a,.47),
            spindle(a,[.55,2.65,.25],[['brass',0,.12,.1],['wood',.12,.82,.075],['brass',.82,.94,.11],['glass#143D81',.94,1,.09]])])"#, 1).unwrap();
    assert!(result.contains("brass telescope"));
    assert!(g.world_brief().contains("brass telescope"));
    assert!(!g.world_brief().contains("profile"));
    assert!(!g.nav.clear(p));
    for alpha in [false, true] {
        let part = Mesh::make(Shape::Craft(0, alpha), &g.hotel.room);
        assert!(!part.indices.is_empty());
    }
    edit(&mut g, "removeProp('brass telescope',1,-3)");
    assert!(g.nav.clear(p));
    edit(&mut g, "undoRemoval()");
    assert!(!g.nav.clear(p));
    edit(&mut g, "clearProps()");
    assert!(g.nav.clear(p));
}

#[test]
fn frozen_jolt_world_resumes_in_flight() {
    let hotel = crate::native::Physics::new();
    let id = hotel.cuboid(glam::vec3(4., 2., -1.), glam::Vec3::splat(0.2), true);
    for _ in 0..12 {
        hotel.step(1. / 60., Vec2::ZERO, 0.);
    }
    let y = hotel.pose(id).w_axis.y;
    assert!(y > 1.65 && y < 1.92);
    let platform = hotel.layer(1);
    platform.gravity(0.);
    let near = platform.cuboid(glam::vec3(4., 5., -1.), glam::Vec3::splat(0.2), true);
    for _ in 0..120 {
        platform.step(1. / 60., Vec2::ZERO, 0.);
    }
    assert_eq!(platform.pose(near).w_axis.y, 5.);
    assert_eq!(hotel.pose(id).w_axis.y, y);
    hotel.step(1. / 60., Vec2::ZERO, 0.);
    assert!(hotel.pose(id).w_axis.y < y - 0.023);
    assert_eq!(platform.pose(near).w_axis.y, 5.);
}

fn face(g: &mut Game, point: Vec2, offset: Vec2) {
    g.camera.p = point + offset;
    g.camera.yaw = bearing(offset);
    g.camera.pitch = -0.36;
}
fn descend(g: &mut Game, i: usize) {
    face(g, g.people[i].pos, vec2(0., 1.96));
    assert_eq!(g.focus(), Some(i));
    assert!(g.can_talk(i));
    g.enter_dream().unwrap();
}
fn use_at(g: &mut Game, id: &str, offset: Vec2) {
    let p = g.location(id).unwrap();
    face(g, p, offset);
    assert!(g.nav.player(g.camera.p, 0.), "{id} at {:?}", g.camera.p);
    assert!(
        g.fixture().is_some_and(|(k, _)| k == id),
        "{id} at {:?} instead {:?}",
        g.camera.p,
        g.fixture()
    );
    assert!(g.use_fixture());
}
#[test]
fn the_whole_album_in_three_directions() {
    use dream_layers::{Depth, Method};
    for (id, method) in [
        ("camera", Method::Timer),
        ("bell", Method::StandIn),
        ("window", Method::Reflection),
    ] {
        let mut g = scene(SEED);
        g.enable_frame();
        assert!(g.enter_dream().is_err());
        descend(&mut g, 0);
        let v = g.visit();
        edit(&mut g, "w.gravity=0.2");
        advance(&mut g, 1.);
        let left = g.contract().unwrap().platform_seconds();
        descend(&mut g, 2);
        assert_eq!(g.set.depth, Depth::Archive);
        assert_eq!(g.mood.gravity, 1.);
        advance(&mut g, 2.);
        use_at(&mut g, "lamp", vec2(1.45, 0.));
        use_at(&mut g, "negative", vec2(0., 1.36));
        assert!(g.contract().unwrap().memory().is_some());
        g.wake().unwrap();
        assert_eq!(g.set.depth, Depth::Platform);
        assert_ne!(v, g.visit());
        assert_eq!(g.mood.gravity, 0.2);
        assert_eq!(g.contract().unwrap().platform_seconds(), left);
        use_at(
            &mut g,
            id,
            match id {
                "camera" => vec2(1.46, 0.),
                "bell" => vec2(1.22, 0.),
                _ => vec2(-1.43, 0.),
            },
        );
        g.camera.p = vec2(-3.77, 7.9);
        advance(&mut g, 24.);
        assert_eq!(
            g.contract().unwrap().idea(),
            Some(method),
            "{id}, {:?} {:?} {:?}, {}",
            g.people[0].pos,
            g.people[2].pos,
            g.people[7].pos,
            g.speech
        );
        g.wake().unwrap();
        assert_eq!(g.time(), 0.);
        assert_eq!(g.mood.gravity, 1.);
        let mut held = 0;
        let mut resumed = false;
        for _ in 0..2400 {
            g.tick();
            if id == "bell" && !resumed && g.contract().unwrap().invited() && g.set.shoot.is_some()
            {
                // Isolate the lifecycle interruption. Applying both effects
                // in full view of the wedding can end the dream immediately.
                let mut changes = crate::perception::Changes::default();
                g.affect(2, crate::life::Effect::Kill, &mut changes)
                    .unwrap();
                assert!(g.set.shoot.is_none());
                advance(&mut g, 1.2);
                g.affect(2, crate::life::Effect::Revive, &mut changes)
                    .unwrap();
                resumed = true;
            }
            if g.r.outcome != 0 {
                break;
            }
            if g.people[0].lean.abs() > 0.12 {
                for i in [0, 2] {
                    assert_eq!(
                        g.people[i].gesture,
                        Gesture::Pose,
                        "lost handclasp on step {}",
                        g.step_no
                    );
                }
                assert!(g.people[0].clasp.distance(g.people[2].clasp) < 0.04);
                held += 1;
            }
        }
        assert!(resumed || id != "bell");
        assert!(
            held > 54,
            "No sustained clasp during {id}, outcome {}, tension {}, time {}, {}",
            g.r.outcome,
            g.r.tension,
            g.time(),
            g.speech
        );
        assert_eq!(
            g.r.outcome, 1,
            "{id} {:?} {:?} {}",
            g.people[0].pos, g.people[2].pos, g.speech
        );
    }
}

#[test]
fn revisiting_the_hotel_does_not_softlock_the_final_photo() {
    let mut g = scene(SEED);
    g.enable_frame();
    descend(&mut g, 0);

    let old = g.contract().unwrap().platform_seconds().unwrap();
    assert!(g.quick_effect("Is the train delayed?").is_none());
    assert!(g.quick_effect("Do not release the train").is_none());
    g.quick_effect("Delay the train by one minute and thirty seconds")
        .unwrap()
        .unwrap();
    assert_eq!(g.contract().unwrap().platform_seconds(), Some(old + 90));
    descend(&mut g, 2);
    face(&mut g, vec2(0.82, 2.17), vec2(0., 1.82));
    assert!(g.can_talk(2));
    assert!(!g.decide(2, "confide", "Nico", "Speaking to the printer", true));
    assert!(!g.decide(2, "confide", "player", "A private decision", false));
    assert!(g.contract().unwrap().memory().is_none());
    assert!(g.decide(2, "confide", "player", "Sharing a photograph", true));
    g.wake().unwrap();
    let porter = g.people[7].pos;
    face(&mut g, porter, vec2(1.24, 0.));
    assert!(!g.decide(0, "photograph", "camera", "Watching", true));
    assert!(g.decide(7, "photograph", "camera", "Taking a picture", true));
    advance(&mut g, 18.);
    assert_eq!(
        g.contract().unwrap().idea(),
        Some(dream_layers::Method::StandIn)
    );
    advance(&mut g, 7.);
    assert_eq!(g.contract().unwrap().platform_seconds(), None);
    g.wake().unwrap();
    g.camera.p = vec2(0.48, -0.52);
    advance(&mut g, 45.);
    assert_eq!(
        g.r.outcome, 1,
        "{} / {:?} {:?}",
        g.speech, g.people[0].pos, g.people[2].pos
    );
}

#[test]
fn stop_means_stop_and_hunters_can_lose_sight() {
    let mut g = scene(SEED);
    assert!(g.decide(7, "follow", "player", "Following", true));
    assert!(g.people[7].follow.is_some());
    assert!(g.decide(7, "stay", "here", "Waiting", true));
    assert!(g.people[7].follow.is_none() && g.people[7].route.is_empty());
    g.blood(80);
    advance(&mut g, 0.3);
    assert!(g.hunted());
    g.camera.p = g.nav.nearest(vec2(-19., 10.));
    advance(&mut g, 5.6);
    assert!(!g.hunted());
    assert_eq!(g.r.tension, 48);
    g.blood(27);
    assert!(g.hunted());
}

#[test]
#[ignore = "long full-cast simulation, set VOWS_STRESS_SEEDS for more runs"]
fn varied_full_receptions() {
    let n = std::env::var("VOWS_STRESS_SEEDS")
        .ok()
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or(24);
    let mut failures = vec![];
    let trace = std::env::var("VOWS_TRACE_SEED")
        .ok()
        .map(|s| s.parse::<u32>().unwrap());
    for run in 0..n {
        let seed = trace.unwrap_or(SEED) + run * 733;
        let mut g = scene(seed);
        let schedule = g.dream.program();
        let opportunity = g.dream.mission().opportunity.as_ref().unwrap();
        let mut shows = vec![];
        let mut seen = 0;
        let mut gap = f32::MAX;
        let mut last = String::new();
        let mut maximum = 0.;
        for tick in 0..(schedule.seconds * 60) {
            g.tick();
            if tick % 6 != 0 {
                continue;
            }
            if trace.is_some() && tick % 180 == 0 {
                let state = (0..8)
                    .filter_map(|i| {
                        let a = &g.people[i];
                        let goal = g.director.mark(i);
                        if i > 2 && i != g.dream.answer && !goal.is_some_and(|v| v.required) {
                            return None;
                        }
                        let q = a.route.last().copied().unwrap_or(a.pos);
                        let near = g
                            .people
                            .iter()
                            .enumerate()
                            .filter(|(j, b)| *j != i && b.pos.distance(a.pos) < 0.78)
                            .map(|(j, _)| j)
                            .collect::<Vec<_>>();
                        Some(format!(
                            "{i}: {:.2},{:.2}{} to {:.2},{:.2} #{} {:?}",
                            a.pos.x,
                            a.pos.y,
                            if goal.is_some() { "*" } else { "" },
                            q.x,
                            q.y,
                            a.route.len(),
                            near
                        ))
                    })
                    .collect::<Vec<_>>()
                    .join(" | ");
                println!("{:3} {} {state}", tick / 60, g.director.status());
            }
            for (i, p) in g.people.iter().enumerate() {
                for other in &g.people[..i] {
                    gap = gap.min(p.pos.distance(other.pos));
                }
                assert!(
                    g.nav.player(p.pos, 0.),
                    "seed {seed} guest {i} at {tick} doing {} inside solid at {:?} route {:?} obstacles {:?}",
                    p.activity,
                    p.pos,
                    p.route,
                    g.nav
                        .solids
                        .iter()
                        .filter(|s| s.hits(p.pos, 0., 0.22))
                        .collect::<Vec<_>>()
                );
            }
            if let Some(r) = &g.director.current
                && r.phase == Phase::Live
            {
                if shows.last() != Some(&r.cue.id) {
                    shows.push(r.cue.id.clone());
                }
                let a = &g.people[g.dream.answer];
                if r.cue.id == opportunity.during {
                    let d = a.pos.distance(place(&opportunity.place).unwrap());
                    last = format!(
                        "{} {} @ {:.1},{:.1} {d:.1}m to go",
                        g.dream.answer, a.activity, a.pos.x, a.pos.y
                    );
                    if d < 1.6 && a.gesture == opportunity.action {
                        seen += 1;
                    }
                    if a.activity == "Stepping away" {
                        maximum = f32::max(maximum, r.clock);
                    }
                }
            }
        }
        if seen < 15 || shows.len() != schedule.cues.len() || gap < 0.547 {
            failures.push(seed);
            println!(
                "MISS {seed} {:?}, {seen} sightings, gap {gap:.3}, {last}",
                shows
            );
        } else {
            println!(
                "PASS {seed} gap {gap:.3}, errand {maximum:.1}s, visible {:.1}s",
                seen as f32 * 0.1
            );
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {n} failed {failures:?}",
        failures.len()
    );
}

#[test]
fn local_changes_have_local_witnesses() {
    let mut g = scene(SEED);
    g.automatic = true;
    let target = vec2(-0.7, 12.35);
    assert!(g.sees(7, target, 0.29));
    assert!(!g.sees(0, target, 0.29));
    edit(&mut g, "create('gift',-0.7,12.35)");
    assert!(
        g.people[7]
            .observation
            .as_ref()
            .is_some_and(|s| s.contains("gift"))
    );
    assert!(g.requests.contains(&7));
    assert!(g.people[0].observation.is_none());
    assert!(
        !g.prompt_for(Channel::Guest(0), "Hi", false)
            .contains("gift")
    );
    assert!(g.people[7].notice.glance.is_some());
    edit(&mut g, "create('lantern',-0.8,14.7);w.gravity=0.2");
    let mira = g.prompt_for(Channel::Guest(0), "What just happened?", false);
    assert!(
        mira.contains("Gravity") && !mira.contains("lantern"),
        "{mira}"
    );
    let omar = g.prompt_for(Channel::Guest(7), "Did you see that?", false);
    assert!(
        omar.contains("Gravity") && omar.contains("lantern"),
        "{omar}"
    );
    assert_eq!(g.people[0].anxiety, 0);
    assert_eq!(g.requests.iter().filter(|i| **i == 7).count(), 1);
    let events = g.requests.clone();
    let old = g.people[0].observation.clone();
    assert!(g.rule("create('wall',0,3.3)", 4).is_err());
    assert_eq!(g.requests, events);
    assert_eq!(g.people[0].observation, old);
    assert_eq!(g.r.tension, 0);
}

#[test]
fn evacuation_distributes_real_walks() {
    let mut g = scene(SEED);
    edit(&mut g, "ignite(1,2)");
    let mut exits = std::collections::BTreeSet::new();
    for (i, a) in g.people.iter().enumerate() {
        assert!(
            a.activity.starts_with("Escaping"),
            "guest {i} at {:?} clear {}, nearest {:?}, reach {:?}: {}",
            a.pos,
            g.nav.clear(a.pos),
            g.nav.nearest(a.pos),
            g.nav.route(a.pos, Vec2::ZERO),
            a.activity
        );
        let q = *a.route.first().unwrap_or(&a.pos);
        assert!(g.nav.clear(q));
        for p in &g.people[..i] {
            assert!(q.distance(*p.route.first().unwrap_or(&p.pos)) > 0.93);
        }
        exits.insert(a.activity.clone());
    }
    assert!(exits.len() >= 3, "{exits:?}");
    advance(&mut g, 12.);
    let outside = g
        .people
        .iter()
        .filter(|a| a.pos.x.abs() > 10. || a.pos.y.abs() > 8.)
        .count();
    println!(
        "{outside} out of {} guests outside by 12s, via {exits:?}",
        g.people.len()
    );
    assert!(outside >= 30);
    edit(&mut g, "extinguish()");
    assert!(!g.mood.fire);
    assert!(g.people.iter().all(|a| !a.activity.starts_with("Escaping")));
}

#[test]
fn local_danger_interrupts_the_party_and_leaves_the_room_to_escape() {
    let mut g = scene(SEED);
    let site = vec2(0., 1.5);
    let from = g.people[0].pos;
    g.rule("create('dragon',0,1.5)", 0).unwrap();
    assert!(g.people[0].notice.startled(0.0).is_some());
    let witnesses = g.people.iter().filter(|a| a.notice.shock.is_some()).count();
    assert!((6..g.people.len()).contains(&witnesses));
    // They flinch, then their feet find somewhere to go.
    advance(&mut g, 0.6);
    let projected = g
        .people
        .iter()
        .filter(|a| a.notice.shock.is_some() && !a.route.is_empty())
        .count();
    assert!(projected >= 3, "{projected} retreats");
    advance(&mut g, 0.8);
    assert!(g.people[0].pos.distance(site) > from.distance(site) + 0.32);
    assert!(g.people[0].look_at.y > 2.5);
    let flight = g.hotel.dragons[0];
    let pose = |d: crate::dragon::Flight| {
        let mut b = crate::geometry::Batch::default();
        d.draw(&mut b, 1.);
        b.opaque[&crate::geometry::Shape::Dragon(crate::dragon::Section::Wing)][0].transform
    };
    g.camera.p = vec2(3., 2.);
    g.rule("w.gravity=0.66", 0).unwrap();
    assert_eq!(pose(flight), pose(g.hotel.dragons[0]));
    advance(&mut g, 6.);
    // Fear lasts as long as the dragon remains live in the hall.
    assert!(g.people[0].notice.startled(g.time()).is_some());
    assert!(g.people[0].reaction.is_some());
    g.rule("removeProp('dragon',0,1.5)", 0).unwrap();
    advance(&mut g, 16.5);
    assert!(g.people[0].notice.startled(g.time()).is_none());
    assert!(g.people[0].reaction.is_none());
}

#[test]
fn familiar_combinations_use_one_validated_change_or_no_changes() {
    let mut g = scene(SEED);
    g.enable_frame();
    descend(&mut g, 0);

    assert_eq!(g.contract().unwrap().platform_seconds(), Some(210));
    let before = g.mood.clone();
    for s in [
        "Delay the train and conjure a violet storm",
        "Delay the train and don't change gravity",
        "Make it snow and freeze the tracks",
        "Set gravity to 20% and restore gravity",
        "Hold the train and release the train",
        "Is the train delayed?",
    ] {
        assert!(g.quick_effect(s).is_none(), "{s}");
    }
    assert_eq!(g.mood, before);
    assert_eq!(g.contract().unwrap().platform_seconds(), Some(210));
    g.quick_effect("Delay the train by 90 seconds and make gravity 20 percent of normal.")
        .unwrap()
        .unwrap();
    assert_eq!(g.contract().unwrap().platform_seconds(), Some(300));
    assert!((g.mood.gravity - 0.2).abs() < 0.001);
    g.quick_effect(
        "Reset gravity, delay the train by one minute and thirty seconds and make it snow",
    )
    .unwrap()
    .unwrap();
    assert_eq!(g.contract().unwrap().platform_seconds(), Some(390));
    assert!(g.mood.gravity == 1. && g.mood.snow > 0.);
}

#[test]
fn house_props_and_performer_share_a_stage() {
    use dream_scenery::piano::STAND_Z;
    let mut g = scene(SEED);
    let piano = g
        .mood
        .props
        .iter()
        .find(|p| p.asset == "piano")
        .unwrap()
        .clone();
    let spot = piano.at() + Vec2::Y * STAND_Z;
    assert!(g.nav.clear(spot));
    assert!(!g.nav.player(piano.at(), 0.));
    assert!(g.nav.approach(spot, Vec2::ZERO).is_some());
    advance(&mut g, 1.);
    assert_eq!(g.people[3].gesture, Gesture::Piano);
    assert_eq!(g.people[3].pos, spot);
    assert_eq!(g.people[3].seated, 1.);
    edit(&mut g, "removeProp('piano',-3,-6)");
    assert!(g.nav.player(piano.at(), 0.));
    advance(&mut g, 0.65);
    assert_eq!(g.people[3].seated, 0.);
    assert_ne!(g.people[3].gesture, Gesture::Piano);
    edit(&mut g, "undoRemoval(); clearProps()");
    assert!(!g.nav.player(piano.at(), 0.));
    assert!(g.mood.props.contains(&piano));
    for i in 0..g.people.len() {
        // A diner's way out begins beside the chair, where they get up to.
        let p = g.party.route_origin(i).unwrap_or(g.people[i].pos);
        assert!(
            g.nav.approach(p, Vec2::ZERO).is_some(),
            "{i} starts in a pocket at {p:?}"
        );
    }
    assert!(g.go(3, Vec2::ZERO, "Taking a bow", 10.));
    advance(&mut g, 5.);
    assert!(g.people[3].pos.distance(spot) > 2.);
    assert!(g.people[3].seated < 0.01);
}

#[test]
fn freeform_stand_fits_feet_and_joins_the_head() {
    use dream_scenery::Detail;
    let w = Mood::new(&Dream::new(SEED));
    // Short, collinear braces with an omitted swivel came from a live turn.
    let rule = r##"craft("brass telescope",1,-3,[
        rod("wood",[[0,0,0],[0,0.78,0]],0.045),
        rod("wood",[[-0.42,0,0],[0,0.78,0]],0.045),
        rod("wood",[[0.42,0,0],[0,0.78,0]],0.045),
        spindle([0,1.05,0],[0.45,1.42,-0.25],[["brass",0,0.08,0.13],["brass",0.08,0.88,0.105],["brass",0.88,1,0.15],["glass#143D81",0.98,1,0.12]]),
        hoop("brass",[0.43,1.42,-0.25],0.15,0.025)])"##;
    let change = Change::parse(&w, rule).unwrap();
    let prop = change.w.props.last().unwrap();
    let design = prop.design.as_ref().unwrap();
    let a = design.generate(Detail::Near).unwrap();
    assert_eq!(a.boxes, design.generate(Detail::Far).unwrap().boxes);
    let mut legs = vec![];
    for v in a.parts.iter().flat_map(|p| &p.vertices) {
        assert!(v.position[1] >= 0.);
        if v.position[1] < 0.001 {
            let p = vec2(v.position[0], v.position[2]);
            if legs.iter().all(|&q| p.distance(q) > 0.12) {
                legs.push(p);
            }
        }
    }
    assert_eq!(legs.len(), 3);
    assert!(((legs[1] - legs[0]).perp_dot(legs[2] - legs[0])).abs() > 0.22);
    assert!(
        Change::parse(
            &w,
            r#"craft("ruin",1,1,[rod("wood",[[0,-1,0],[0,1,0]],0.1)])"#
        )
        .is_err()
    );
}

#[test]
#[ignore = "Test the whole family of hotel schedules, memories and camera positions"]
fn varied_albums() {
    let n = std::env::var("VOWS_ALBUM_SEEDS")
        .ok()
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or(24);
    let begin = std::env::var("VOWS_FIRST_ALBUM")
        .ok()
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or(0);
    check_albums(begin, n);
}

#[test]
fn spectators_leave_a_path_to_the_wedding_portrait() {
    // The timer invitation arrives while a crowd is crossing from the right.
    check_albums(6, 1);
}

fn check_albums(begin: u32, n: u32) {
    use dream_layers::Method;
    let mut misses = vec![];
    for run in begin..begin + n {
        let mut g = scene(SEED + run * 3413);
        g.enable_frame();
        let near = |g: &mut Game, id: usize| {
            let at = g.people[id].pos;
            for r in [1.9, 1.4, 1.06] {
                for i in 0..24 {
                    let offset = heading(i as f32 * std::f32::consts::TAU / 24.) * r;
                    face(g, at, offset);
                    if g.nav.player(g.camera.p, 0.)
                        && g.focus() == Some(id)
                        && g.can_talk(id)
                        && !g.people.iter().enumerate().any(|(j, a)| {
                            g.set.present[j]
                                && a.pos.distance(g.camera.p) < crate::game::clearance(j)
                        })
                    {
                        g.enter_dream().unwrap();
                        return true;
                    }
                }
            }
            false
        };
        let start = (run * 29) % 233;
        advance(&mut g, start as f32);
        if !near(&mut g, 0) {
            advance(&mut g, 4.);
            assert!(near(&mut g, 0), "Mira not reachable, case {run}");
        }
        let held = g.contract().unwrap().platform_seconds();
        advance(&mut g, ((run * 21) % 58) as f32);
        if !near(&mut g, 2) {
            advance(&mut g, 4.);
            assert!(near(&mut g, 2), "Ada not reachable, case {run}");
        }
        advance(&mut g, ((run * 17) % 25) as f32);
        if run % 2 == 0 {
            use_at(&mut g, "lamp", vec2(1.45, 0.));
            use_at(&mut g, "negative", vec2(0., 1.36));
        } else {
            assert!(g.perceive(dream_layers::Perception::Confession { by_keeper: true }));
        }
        assert!(g.contract().unwrap().memory().is_some());
        g.wake().unwrap();
        let method = [Method::Timer, Method::StandIn, Method::Reflection][run as usize % 3];
        g.request_picture(method).unwrap();
        g.camera.p = vec2(-3.77, 7.9);
        for _ in 0..45 * 60 {
            g.tick();
            if g.contract().unwrap().idea().is_some() {
                break;
            }
        }
        if g.contract().unwrap().idea() != Some(method) {
            println!(
                "MISS {run} {method:?} platform {:?} reason {:?} {} {:?}",
                g.set.shoot.as_ref().map(|s| s.method),
                g.latest,
                g.speech,
                [0, 2, 7].map(|i| (g.people[i].pos, g.people[i].route.last()))
            );
            misses.push(run);
            continue;
        }
        g.wake().unwrap();
        assert!(g.step_no >= start * 60);
        let pos = g.nav.nearest(vec2(0., 6.8));
        g.camera.p = pos;
        for _ in 0..85 * 60 {
            g.tick();
            if g.r.outcome != 0 {
                break;
            }
        }
        if g.r.outcome != 1 {
            println!(
                "MISS {run} {method:?} hotel {start}s {:?} reason {:?} {} {:?} {held:?}",
                g.set.shoot.as_ref().map(|s| s.method),
                g.latest,
                g.speech,
                [0, 2].map(|i| (
                    g.people[i].pos,
                    g.people[i].route.last(),
                    &g.people[i].activity
                ))
            );
            misses.push(run);
        } else {
            println!("PASS {run} {method:?} {start}s → {:.1}s", g.time());
        }
    }
    assert!(
        misses.is_empty(),
        "{}/{} failed {misses:?}",
        misses.len(),
        n
    );
}

// Keep physics, navigation, social orders and the photograph in one run.
#[test]
fn the_shutter_and_the_railway_are_independent() {
    let mut g = scene(SEED);
    g.enable_frame();
    descend(&mut g, 0);
    g.quick_effect("Hold the train").unwrap().unwrap();
    g.quick_effect("Release the shutter before the train leaves.")
        .unwrap()
        .unwrap();
    assert_eq!(
        g.set.shoot.as_ref().unwrap().method,
        dream_layers::Method::Timer
    );
    advance(&mut g, 21.);
    assert_eq!(g.contract().unwrap().platform_seconds(), None);
    g.quick_effect("Release the train in 15 seconds")
        .unwrap()
        .unwrap();
    assert_eq!(g.contract().unwrap().platform_seconds(), Some(15));
}

#[test]
fn witnessing_the_drawer_uses_pitch_and_keeps_the_print_in_hand() {
    let mut g = scene(SEED);
    g.enable_frame();
    descend(&mut g, 0);
    descend(&mut g, 2);
    let cabinet = g.location("cabinet").unwrap();
    face(&mut g, cabinet, vec2(0., 2.2));
    g.camera.pitch = 1.35;
    g.people[2].pos = cabinet;
    g.people[2].direct(vec![], "Holding a print", 9.);
    for _ in 0..60 {
        g.tick();
        assert!(g.set.drawer);
        assert_eq!(g.people[2].gesture, Gesture::Print);
    }
    assert!(g.contract().unwrap().memory().is_none());
    g.camera.pitch = -0.15;
    edit(&mut g, "roam('outside')");
    advance(&mut g, 0.1);
    assert!(
        g.contract().unwrap().memory().is_none(),
        "Outside the archive"
    );
    assert!(g.return_inside());
    g.camera.pitch = -0.35; // Aim at the drawer instead of starting a conversation.
    assert_eq!(g.fixture().map(|(id, _)| id), Some("cabinet"));
    edit(
        &mut g,
        "animate('Screen',box('stone',[0,1.5,0],[3,3,.1]),[2.96,-4.63],{solid:false,ground:false,face:false})",
    );
    advance(&mut g, 0.1);
    assert!(g.contract().unwrap().memory().is_none());
    assert!(g.fixture().is_none_or(|(id, _)| id != "cabinet"));
    edit(
        &mut g,
        "retime('Screen',{route:[[2.96,-4.63],[0,-4.63]],speed:4})",
    );
    advance(&mut g, 0.75);
    assert!(g.contract().unwrap().memory().is_some());
}

#[test]
fn a_moving_screen_resets_the_shutter_but_a_glazed_opening_does_not() {
    let mut g = scene(SEED);
    g.enable_frame();
    descend(&mut g, 0);
    g.camera.p = vec2(-3.77, 7.9);
    g.request_picture(dream_layers::Method::Timer).unwrap();
    for _ in 0..20 * 60 {
        g.tick();
        if g.set.countdown_started {
            break;
        }
    }
    assert!(g.set.countdown_started);
    advance(&mut g, 1.);
    assert!(g.set.shoot.as_ref().unwrap().ready());
    edit(
        &mut g,
        "animate('Screen',box('stone',[0,1.63,0],[3.5,3.2,.12]),[-2,1.5],{solid:false,ground:false,face:false})",
    );
    advance(&mut g, 4.);
    assert!(g.set.exposure.is_none());
    assert!(!g.set.shoot.as_ref().unwrap().ready());

    // Both rays pass through the mesh bounds and glass, missing the rim.
    edit(
        &mut g,
        "retime('Screen',{parts:[hoop('stone',[0,1.48,0],.74,.065,[90,0,0]),box('glass',[0,1.48,0],[1.6,1.6,.05])]})",
    );
    advance(&mut g, 2.5);
    assert!(
        g.set.exposure.is_none(),
        "The three-second timer must restart"
    );
    advance(&mut g, 5.);
    assert!(g.set.exposure.is_some());
}

#[test]
fn motion_between_the_keeper_and_mirror_blocks_the_reflection() {
    let mut g = scene(SEED);
    g.enable_frame();
    descend(&mut g, 0);
    g.camera.p = vec2(-3.77, 7.9);
    // At z=1.5 the two rays from the lens pass to the left of this strip.
    edit(
        &mut g,
        "animate('Strip',box('stone',[0,1.5,0],[.26,2,.1]),[-.295,1.5],{solid:false,ground:false,face:false})",
    );
    g.request_picture(dream_layers::Method::Reflection).unwrap();
    advance(&mut g, 16.);
    assert!(!g.set.countdown_started && g.set.exposure.is_none());
    edit(&mut g, "eraseMotion('Strip')");
    advance(&mut g, 7.);
    assert!(g.set.exposure.is_some());
}

#[test]
fn clue_occlusion_tracks_the_eye_and_the_performers_floor() {
    let mut g = scene(SEED);
    g.camera.p = vec2(0., 7.5);
    g.camera.eye = 2.37;
    g.camera.pitch = -0.2;
    g.people[2].pos = vec2(0., 4.5);
    edit(
        &mut g,
        "animate('Strip',box('stone',[0,1.82,0],[2,.14,.1]),[0,6],{solid:false,ground:false,face:false})",
    );
    assert!(!g.sees_clue(2));
    g.people[2].floor = 0.75;
    assert!(g.sees_clue(2));
    g.camera.eye = 1.63;
    assert!(!g.sees_clue(2));
}

#[test]
fn altered_frame_still_requires_two_visible_people() {
    use crate::game::Follow;
    use dream_layers::Method;
    let mut g = scene(SEED);
    g.enable_frame();
    descend(&mut g, 0);
    g.quick_effect("Release the train in 90 seconds")
        .unwrap()
        .unwrap();
    assert_eq!(g.contract().unwrap().platform_seconds(), Some(90));
    descend(&mut g, 2);
    face(&mut g, vec2(0.82, 2.17), vec2(0., 1.82));
    assert!(g.decide(2, "confide", "player", "Sharing a photograph", true));
    g.wake().unwrap();
    g.camera.p = vec2(-3.77, 7.9);
    edit(&mut g, "w.gravity=0; create('gift',-2,2.35)");
    assert!(!g.decide(6, "follow", "Inez", "", true));
    assert!(!g.decide(6, "follow", "bench", "", true));
    g.request_picture(Method::Timer).unwrap();
    advance(&mut g, 16.);
    assert_eq!(g.contract().unwrap().idea(), None);
    assert!(g.set.exposure.is_none());
    // A directed follower stands between the lens and Mira. The gift
    // falls out of shot when gravity returns. The follower makes way.
    g.people[6].pos = vec2(-1.74, 0.63);
    g.people[6].route.clear();
    g.people[6].follow = Some(Follow::Guest(0));
    edit(&mut g, "w.gravity=1");
    advance(&mut g, 13.);
    assert_eq!(g.people[6].follow, Some(Follow::Guest(0)));
    assert!(g.set.stepped_aside[6]);
    assert_eq!(
        g.contract().unwrap().idea(),
        Some(Method::Timer),
        "{}",
        g.speech
    );
    g.wake().unwrap();
    for (id, p) in [(2, vec2(0., 0.)), (0, vec2(0., 1.32))] {
        g.people[id].pos = p;
        g.people[id].direct(Vec::new(), "Waiting", 12.);
    }
    edit(&mut g, "create('wall',0,0.66)");
    advance(&mut g, 41.);
    assert_eq!(
        g.r.outcome, 1,
        "{:?} {:?} {}",
        g.people[0].pos, g.people[2].pos, g.speech
    );
}

#[test]
fn explicit_train_times_survive_the_whole_command_path() {
    let mut g = scene(SEED);
    g.enable_frame();
    descend(&mut g, 0);
    for (phrase, seconds) in [
        ("Release the train in twenty-five seconds.", 25),
        (
            "Release the train in one hundred and twenty-four seconds.",
            124,
        ),
        ("Release the train in two and a half minutes.", 150),
    ] {
        g.quick_effect("Hold the train").unwrap().unwrap();
        assert_eq!(g.contract().unwrap().platform_seconds(), None);
        g.quick_effect(phrase)
            .unwrap_or_else(|| panic!("{phrase}"))
            .unwrap();
        assert_eq!(
            g.contract().unwrap().platform_seconds(),
            Some(seconds),
            "{phrase}"
        );
    }
}

#[test]
fn negative_requests_leave_the_dance_intact() {
    let mut g = scene(SEED);
    edit(&mut g, "stage('dance')");
    advance(&mut g, 10.);
    assert_eq!(g.people[0].gesture, Gesture::Duet);
    let books = g.opened.clone();
    for phrase in [
        "Don’t inspect the garage.",
        "Don't check the cases.",
        "Do not go to the car.",
        "Please don’t follow me.",
        "DON'T inspect the garage and report back.",
    ] {
        let line = g.local_reply(0, phrase);
        assert!(!line.contains("case"), "{line}");
        advance(&mut g, 0.5);
        assert!(g.people[0].errand.is_none(), "{phrase}");
        assert_eq!(g.people[0].gesture, Gesture::Duet);
        assert!(g.director.live());
        assert_eq!(g.opened, books);
    }
}

#[test]
fn before_inception_the_subject_stays_behind_the_lens() {
    for staged in [false, true] {
        let mut g = Game::new(1737325).unwrap();
        g.enable_frame();
        g.start();
        if staged {
            g.quick_effect("group photo").unwrap().unwrap();
        }
        let mut live = false;
        for _ in 0..(if staged {
            18
        } else {
            g.dream.program().at("portrait") as usize + 2
        }) * 60
        {
            g.tick();
            assert_ne!(g.people[0].gesture, Gesture::Pose);
            if g.director.live() {
                let mark = g.director.mark(0).unwrap();
                let lens = g.director.mark(2).unwrap();
                assert_eq!(mark.action, Gesture::Watch);
                assert_eq!(lens.action, Gesture::Camera);
                let center = g.director.current.as_ref().unwrap().center;
                assert!((mark.point - lens.point).dot(center - lens.point) < 0.);
                live = true;
            }
        }
        assert!(live, "staged={staged}: {}", g.director.summary());
        assert!(g.director.summary().contains("behind the lens"));
    }
    let mut g = scene(1737325);
    at_cue(&mut g, "portrait", 2.);
    assert_eq!(g.people[0].gesture, Gesture::Pose);
}

#[test]
fn train_and_picture_orders_belong_to_their_own_subjects() {
    use dream_layers::Method;
    let mut g = scene(SEED);
    g.enable_frame();
    descend(&mut g, 0);
    g.quick_effect("Hold the train.").unwrap().unwrap();
    let before = g.r.tension;
    let answer = g
        .quick_effect("Don’t let anyone release the train.")
        .unwrap()
        .unwrap();
    assert!(answer.contains("still held"));
    assert_eq!(g.r.tension, before);
    advance(&mut g, 20.);
    assert_eq!(g.contract().unwrap().platform_seconds(), None);
    assert_eq!(g.r.outcome, 0);
    let porter = g.people[7].pos;
    face(&mut g, porter, vec2(1.24, 0.));
    g.request_picture(Method::Reflection).unwrap();
    for question in [
        "How long does the train take?",
        "Where is the camera?",
        "Did you take this picture?",
        "What does the camera do?",
    ] {
        g.local_reply(7, question);
        assert_eq!(
            g.set.shoot.as_ref().unwrap().method,
            Method::Reflection,
            "{question}"
        );
    }
    g.local_reply(7, "Can you please take the photo?");
    assert_eq!(g.set.shoot.as_ref().unwrap().method, Method::StandIn);
}

#[test]
fn ambient_portrait_respects_the_subjects_choice() {
    for seed in 1737324..1737332 {
        let mut g = Game::new(seed).unwrap();
        g.enable_frame();
        g.start();
        for _ in 0..35 * 60 {
            g.tick();
            assert_ne!(g.people[0].gesture, Gesture::Pose, "{seed}");
            assert_ne!(g.people[0].activity, "Standing for a portrait", "{seed}");
        }
    }
}

#[test]
fn a_bystander_crossing_the_aisle_during_craft_keeps_their_space() {
    // A live recipe had an airborne base and braces meeting at the bottom.
    let rule = r##"craft("brass instrument",1,-3,[
        box("wood",[0,0.45,0],[0.9,0.08,0.9]),
        rod("wood",[[0,0.48,0],[-0.42,1.3,0.35]],0.045),
        rod("wood",[[0,0.48,0],[0.42,1.3,0.35]],0.045),
        rod("wood",[[0,0.48,0],[0,1.3,-0.42]],0.045),
        spindle([-0.35,1.28,0],[0.4,1.92,-0.55],[["brass",0,1,0.09],["brass",0.05,0.12,0.12],["brass",0.88,0.94,0.12],["glass#143D81",0.94,1,0.085]])])"##;
    for (seed, t) in [(SEED, 9.), (SEED, 16.), (SEED + 1, 3.), (SEED + 2, 11.)] {
        let mut g = scene(seed);
        advance(&mut g, t);
        let requested = vec2(1., -3.);
        assert!(g.nav.clear(requested));
        g.people[3].pos = requested;
        let base = g.mood.props.len();
        assert!(
            g.rule(rule, 1).is_err(),
            "an exact script must preserve its anchor"
        );
        assert_eq!(g.mood.props.len(), base);
        let mut change = Change::parse(&g.mood, rule).unwrap();
        let receipt = g
            .accommodate(&mut change)
            .unwrap()
            .unwrap_or_else(|| panic!("seed={seed} t={t}"));
        let object = change.w.props.last().unwrap();
        let actual = object.at();
        assert!(receipt.contains(&format!("x={:.2}, z={:.2}", actual.x, actual.y)));
        assert!(actual.distance(requested) <= 1.801);
        assert!(g.nav.straight(requested, actual));
        assert!(object.design.as_ref().unwrap().parts.len() >= 20);
        g.apply_change(change, 1).unwrap();
        assert_eq!(g.mood.props.len(), base + 1);
        assert!(g.nav.clear(requested));
        assert!(!g.nav.clear(actual));
        assert_eq!(g.people[3].pos, requested);
    }
}

#[test]
fn open_frame_fits_the_occupied_aisle() {
    let mut g = scene(613998);
    advance(&mut g, 8.05);
    assert_eq!(g.step_no, 483);
    let recipe = r#"craft('Soccer goal',0,5,[rod('metal#F4F4F0',[[-3.66,.045,0],[-3.66,2.44,0],[3.66,2.44,0],[3.66,.045,0]],.045),
        rod('metal#F4F4F0',[[-3.66,.035,0],[-3.66,.035,-1.5],[3.66,.035,-1.5],[3.66,.035,0]],.035),
        rod('metal#F4F4F0',[[-3.66,2.44,0],[-3.66,2.44,-1.5],[3.66,2.44,-1.5],[3.66,2.44,0]],.03),
        rod('metal#F4F4F0',[[-3.66,2.44,-1.5],[-3.66,.035,-1.5]],.025),
        rod('metal#F4F4F0',[[3.66,2.44,-1.5],[3.66,.035,-1.5]],.025),
        ...Array.from({length:13},(_,i)=>rod('fibre#EEEEEE',[[-3.6+i*.6,.035,-1.5],[-3.6+i*.6,2.44,-1.5],[-3.6+i*.6,2.44,0]],.006)),
        ...Array.from({length:7},(_,i)=>rod('fibre#EEEEEE',[[-3.66,.35+i*.34,0],[-3.66,.35+i*.34,-1.5],[3.66,.35+i*.34,-1.5],[3.66,.35+i*.34,0]],.006))]);"#;
    let requested = vec2(0., 5.);
    let body = g.camera.p;
    let cast = g.people.each_ref().map(|a| a.pos);
    let (receipt, _) = g
        .execute_rule(
            recipe,
            0,
            Some("Put a soccer goal here that I can walk into."),
        )
        .unwrap();
    let prop = g.mood.props.last().unwrap();
    let actual = prop.at();
    assert!(receipt.contains(&format!("x={:.2}, z={:.2}", actual.x, actual.y)));
    assert!(actual.distance(requested) <= 1.801);
    assert_eq!(g.camera.p, body);
    assert_eq!(g.people.each_ref().map(|a| a.pos), cast);
    // The design is centred on its footprint. Enter through the mouth,
    // keep the back net solid, and walk back out between the posts.
    assert!(!g.nav.player(actual - Vec2::Y * 0.75, 0.));
    g.walk(actual - body);
    assert!(g.camera.p.distance(actual) < 0.02);
    g.walk(body - actual);
    assert!(g.camera.p.distance(body) < 0.02);
    let mut inside = 0;
    for (i, pos) in cast.into_iter().enumerate() {
        if g.set.present[i] && (pos - actual).abs().cmplt(vec2(3.66, 0.77)).all() {
            inside += 1;
            assert!(g.nav.approach(pos, body).is_some(), "guest {i} at {pos:?}");
        }
    }
    assert!(inside > 0);
}

#[test]
fn an_open_partition_can_wrap_around_an_occupant_with_a_bent_exit() {
    let code = "craft('screening room',0,-3,[
        box('wood',[0,.9,-1.15],[3,1.8,.1],0),
        box('wood',[-1.45,.9,0],[.1,1.8,2.4],0),
        box('wood',[1.45,.9,0],[.1,1.8,2.4],0),
        box('wood',[-.5,.9,1.15],[2,1.8,.1],0),
        box('wood',[.5,.9,0],[2,1.8,.1],0)])";
    for guest in [true, false] {
        let mut g = scene(SEED);
        let pos = vec2(-0.95, -3.55);
        if guest {
            g.people[0].pos = pos;
        } else {
            g.camera.p = pos;
        }
        g.execute_rule(code, 0, Some("Put up the partition"))
            .unwrap();
        assert_eq!(g.mood.props.last().unwrap().at(), vec2(0., -3.));
        if guest {
            assert_eq!(g.people[0].pos, pos);
            assert!(g.nav.approach(pos, vec2(1., -1.)).is_some());
        } else {
            assert_eq!(g.camera.p, pos);
            g.walk(Vec2::Y * 1.1);
            g.walk(Vec2::X * 1.9);
            g.walk(Vec2::Y * 1.45);
            assert!(g.camera.p.distance(vec2(0.95, -1.)) < 0.02);
        }
    }
}

#[test]
fn a_long_walk_inside_a_closed_frame_is_not_an_exit() {
    let cage = "craft('court',0,-3,[radial(4,0,box('wood',[0,.9,2.5],[5.1,1.8,.1],0))])";
    // Leave no furniture or other bystanders to veto the cage first.
    use crate::navigation::{Routes, Solid};
    for guest in [true, false] {
        let mut g = scene(SEED);
        g.set.present.fill(false);
        g.set.present[0] = guest;
        let pos = vec2(0.65, -3.);
        if guest {
            g.people[0].pos = pos;
        } else {
            g.camera.p = pos;
        }
        for solids in [vec![], vec![Solid::base(0., -3., 0.1, 1., 0.1)]] {
            g.nav = Routes::within(solids, &[], None).unwrap();
            let mut proposal = Change::parse(&g.mood, cage).unwrap();
            assert!(
                g.accommodate(&mut proposal).is_err(),
                "guest={guest}, clear anchor={}",
                g.nav.clear(vec2(0., -3.))
            );
            assert_eq!(proposal.w.props.last().unwrap().at(), vec2(0., -3.));
        }
    }
}

#[test]
fn a_fitted_frame_keeps_the_opening_clear_of_an_existing_wall() {
    let mut g = scene(SEED);
    let start = vec2(0., -3.);
    let wall = "craft('backstop',0,-2.05,[box('wood',[0,.9,0],[3,1.8,.1],0)])";
    edit(&mut g, wall);
    g.people[0].pos = start;
    g.execute_rule(BOOTH, 0, Some("Put the booth here"))
        .unwrap();
    let at = g.mood.props.last().unwrap().at();
    assert!(at.distance(start) <= 1.801 && at.y < start.y - 0.5);
    assert_eq!(g.people[0].pos, start);
    assert!(g.nav.approach(start, vec2(0., 1.)).is_some());
}

#[test]
fn fitting_the_outside_of_a_hollow_prop_preserves_an_exit() {
    let code = "craft('planter',0,-3,[radial(4,0,box('wood',[0,.4,.55],[1.2,.8,.1],0))])";
    for is_guest in [true, false] {
        for pos in [vec2(0., -2.65), vec2(0., -3.)] {
            let mut g = scene(SEED);
            if is_guest {
                g.people[0].pos = pos;
            } else {
                g.camera.p = pos;
            }
            let mut change = Change::parse(&g.mood, code).unwrap();
            assert!(g.accommodate(&mut change).unwrap().is_some());
            g.apply_change(change, 0).unwrap();
            let footprint = g.mood.props.last().unwrap().at();
            assert!((pos - footprint).abs().max_element() > 0.8);
            assert!(g.nav.approach(pos, vec2(0., 1.)).is_some());
        }
    }
}

#[test]
fn a_hollow_prop_cannot_seal_the_return_point_while_roaming() {
    let mut g = scene(613998);
    g.camera.p = vec2(0., -3.);
    let body = g.camera.p;
    edit(&mut g, "roam('bridge')");
    let eye = g.viewpoint().p;
    let old = g.mood.clone();
    let revision = g.hotel.revision;
    let cage = "craft('planter',0,-3,[radial(4,0,box('wood',[0,.4,.55],[1.2,.8,.1],0))])";
    for suffix in ["", ";returnInside()"] {
        let err = g
            .rule(&format!("w.dark=true;{cage}{suffix}"), 0)
            .unwrap_err();
        assert!(err.to_string().contains("way out"), "{err}");
        assert_eq!(g.mood, old);
        assert_eq!(g.hotel.revision, revision);
        assert_eq!(g.viewpoint().p, eye);
    }
    assert!(g.return_inside());
    assert_eq!(g.viewpoint().p, body);
    g.walk(Vec2::Y);
    assert!(g.camera.p.distance(body) > 0.99);
}

const BOOTH: &str = "craft('booth',0,-3,[
    box('wood',[0,.9,-.75],[2,1.8,.1],0),
    box('wood',[-.95,.9,0],[.1,1.8,1.6],0),
    box('wood',[.95,.9,0],[.1,1.8,1.6],0)])";

#[test]
fn a_screen_across_the_last_opening_moves_only_when_placement_is_flexible() {
    let mut g = scene(SEED);
    g.camera.p = vec2(0., -3.);
    edit(&mut g, BOOTH);
    let screen = "craft('screen',0,-2.25,[box('wood',[0,.9,0],[1.8,1.8,.1],0)])";
    assert!(
        g.execute_rule(screen, 0, Some("Place it exactly here"))
            .is_err()
    );
    let (receipt, _) = g.execute_rule(screen, 0, Some("Put up a screen")).unwrap();
    let at = g.mood.props.last().unwrap().at();
    assert!(receipt.contains(&format!("x={:.2}, z={:.2}", at.x, at.y)));
    assert!((0.5..=1.801).contains(&at.distance(vec2(0., -2.25))));
    // Walk around the corner through the gap between booth and screen.
    g.walk(vec2(0., 1.05));
    g.walk(Vec2::X * 1.7);
    assert!(g.camera.p.x > 1.6);
}

#[test]
fn restoring_two_stands_together_keeps_an_exit_open() {
    let mut g = scene(SEED);
    g.camera.p = vec2(0., -3.);
    edit(
        &mut g,
        "create('candelabra',-.35,-2.25);create('candelabra',.35,-2.25);
        fallCandle(-.35,-2.25);fallCandle(.35,-2.25)",
    );
    edit(&mut g, BOOTH);
    edit(&mut g, "restoreCandles()");
    let upright = g
        .world
        .stands
        .iter()
        .filter(|s| s.upright && s.prop.z == -2.25)
        .count();
    assert_eq!(upright, 1);
    assert!(g.rule("restoreCandles()", 0).is_err());
}

#[test]
fn a_bent_player_sized_passage_is_an_exit_even_when_guests_cannot_fit() {
    use crate::navigation::{Routes, Solid};
    let origin = Vec2::ZERO;
    let open = Routes::within(vec![], &[], None).unwrap();
    let mut walls = vec![
        Solid::base(0.5, -0.32, 2., 2., 0.1),
        Solid::base(-0.32, 0., 0.1, 2., 1.5),
        Solid::base(0.95, 1., 0.1, 2., 3.),
        Solid::base(-0.1, 1.5, 1., 2., 2.46),
    ];
    let bent = Routes::within(walls.clone(), &[], None).unwrap();
    assert!(bent.player(origin, 0.) && !bent.clear(origin));
    assert!(!open.seals_player_in(origin, |q| bent.player(q, 0.)));
    walls.push(Solid::base(0.65, 1.1, 0.6, 2., 0.1));
    let shut = Routes::within(walls, &[], None).unwrap();
    assert!(bent.seals_player_in(origin, |q| shut.player(q, 0.)));
    assert!(!shut.seals_player_in(origin, |q| shut.player(q, 0.)));
}

#[test]
fn vessel_passage_admits_the_player_and_stops_them_at_the_side() {
    let mut g = scene(SEED);
    edit(
        &mut g,
        r#"craft("passage",0,0,vessel("wood",[[0,1.17,1.31,.25],[.394,1.037,1.31,.25],[.788,1.17,1.31,.25]],
        {through:true,inside:"ink",thickness:.021,angles:[90,0,0],at:[0,1.32,-.394]}))"#,
    );
    let at = g.mood.props.last().unwrap().at();
    g.camera.p = at - Vec2::Y;
    assert!(g.walk(2. * Vec2::Y) > 1.99);
    assert!(g.walk(-Vec2::Y) > 0.99);
    // The player's 22 cm radius reaches the rising sill before the upright wall.
    let distance = g.walk(1.6 * Vec2::X);
    assert!((0.45..0.91).contains(&distance), "walked {distance} m");
    let eye = glam::vec3(at.x, 1.5, at.y);
    assert!(!g.nav.line(eye, eye + 1.6 * glam::Vec3::X));
}

#[test]
fn vessel_keeps_the_floor_lining_and_open_bore_at_both_distances() {
    use dream_scenery::Detail;
    let w = Mood::new(&Dream::new(SEED));
    let change = Change::parse(
        &w,
        r#"
        craft("basin",0,0,vessel("wood",[[0,.32,.22,.25],[.2,.45,.3,.5],[.5,.54,.37,1,.08,-.03]],
            {inside:"porcelain",trim:"gold",thickness:.04,ribs:8}));
        craft("duct",1,0,vessel("metal",[[0,.4,.25],[1,.4,.25]],
            {through:true,at:[0,1,-.5],angles:[90,0,0],thickness:.04}),true);
        craft("tilted",2,0,vessel("metal",[[0,.4,.3],[3,.4,.3]],
            {through:true,inside:"ink",at:[0,1,0],angles:[45,45,0]}),true);
        craft("sleeve",3,0,vessel("metal",[[0,.14,.10],[2.5,.14,.10]],
            {through:true,at:[0,2,0],angles:[45,45,0]}),true);
    "#,
    )
    .unwrap();
    let mut designs = change.w.props.iter().filter_map(|p| p.design.as_ref());
    let mut mesh = || {
        let d = designs.next().unwrap();
        let near = d.local_mesh(Detail::Near).unwrap();
        let far = d.local_mesh(Detail::Far).unwrap();
        assert_eq!(near.boxes, far.boxes);
        near
    };
    let basin = mesh();
    assert_eq!(basin.parts.len(), 3);
    // The base keeps the exterior underneath and the lining on top.
    for (layer, y, sign) in [(0, 0.0072, -1.), (1, 0.0472, 1.)] {
        assert!(
            basin.parts[layer]
                .vertices
                .iter()
                .any(|v| (v.position[1] - y).abs() < 1e-5 && v.normal[1] * sign > 0.999)
        );
    }
    let points = basin.parts.iter().flat_map(|part| &part.vertices);
    assert!(points.clone().any(|v| v.position[1] < 0.0001));
    assert!(points.clone().any(|v| v.position[1] > 0.4999));
    // The native thickness offset must leave both halves on the joining plane.
    let seam = basin.parts[0]
        .vertices
        .iter()
        .map(|v| v.position)
        .filter(|[x, y, z]| x.abs() > 0.4 && (y - 0.2).abs() < 0.03 && z.abs() < 0.01);
    assert!(seam.clone().count() >= 4 && seam.into_iter().all(|[_, _, z]| z.abs() < 1e-6));
    let solid = |mesh: &dream_scenery::Asset, p: [f32; 3]| {
        mesh.boxes
            .iter()
            .any(|b| (0..3).all(|k| (p[k] - b[k]).abs() <= b[k + 3] * 0.5 + 1e-5))
    };
    assert!(solid(&basin, [0., 0.03, 0.]) && solid(&basin, [0.45, 0.2, 0.]));
    let duct = mesh();
    assert!(solid(&duct, [0.39, 1., 0.]) && solid(&duct, [0.41, 1., 0.]));
    assert!(!solid(&duct, [0.362, 1., 0.]) && !solid(&duct, [0.44, 1., 0.]));
    let tilt = mesh();
    let sleeve = mesh();
    for i in 0..=100 {
        let t = i as f32 / 100.;
        assert!(!solid(&basin, [0., 0.06 + 0.44 * t, 0.]));
        assert!(!solid(&duct, [0., 1., t - 0.5]));
        let up = t * std::f32::consts::FRAC_1_SQRT_2;
        assert!(!solid(&tilt, [1.5 * t, 1. + 3. * up, 1.5 * t]));
        assert!(!solid(&sleeve, [1.25 * t, 2. + 2.5 * up, 1.25 * t]));
    }
}

#[test]
fn vessel_rejects_collapsed_or_unbounded_sections_before_meshing() {
    let w = Mood::new(&Dream::new(SEED));
    for args in [
        "[[0,1,1]]",
        "samples(9,t=>[t,1,1])",
        "[[0,1,1],[0,1,1]]",
        "[[0,.01,1],[1,1,1]]",
        "[[0,1,1],[1,1,1,.1]]",
        "[[0,1,1],[1,1,1,1,NaN]]",
        "[[0,1,1],[1,1,1]],{thickness:0}",
        "[[0,1,1],[1,1,1]],{angles:[0,361,0]}",
        "[[0,1,1],[1,1,1]],{ribs:14}",
    ] {
        let err = Change::parse(&w, &format!("vessel('wood',{args})")).unwrap_err();
        assert!(err.to_string().contains("Use "), "{args}: {err}");
    }
}

#[test]
fn drape_hangs_an_open_lined_shell_with_deepening_folds() {
    use dream_scenery::Detail;
    let w = Mood::new(&Dream::new(SEED));
    let change = Change::parse(
        &w,
        r#"
        const cut=[[1.6,.08,.06],[1.54,.19,.09],[1.1,.22,.12],[.5,.34,.22]];
        const c=drape("velvet#B98A2C",cut,{gap:[24,40],folds:7,depth:.05,panels:3,lining:"ink"});
        const same=(a,b)=>JSON.stringify(a)===JSON.stringify(b);
        const sheets=c.filter(p=>p.form.kind==="sheet");
        if(sheets.length!==6||c.length!==13)throw Error("parts "+c.length);
        // Neighbouring panels share their seam and the binding meets the front edges.
        for(const [a,b] of [[0,2],[2,4]])
            if(!same(sheets[a].form.rows.map(r=>r.at(-1)),sheets[b].form.rows.map(r=>r[0])))throw Error("open seam");
        if(!same(c.at(-1).form.path.slice(1,-1),c.rows.map(r=>r.at(-1))))throw Error("loose edge");
        // Second differences measure the ripple independently of the overall cut.
        const ripple=r=>r.slice(1,-1).reduce((s,p,i)=>s+Math.hypot(...p.map((v,k)=>r[i][k]-2*v+r[i+2][k])),0);
        if(!(ripple(c.rows.at(-1))>4*ripple(c.rows[0])))throw Error("flat hem");
        if(JSON.stringify(c).length>14000)throw Error("too large");
        craft("shell",0,0,c,true);
    "#,
    )
    .unwrap();
    let d = change.w.props.last().unwrap().design.as_ref().unwrap();
    d.validate_craft().unwrap();
    let near = d.local_mesh(Detail::Near).unwrap();
    assert_eq!(near.boxes, d.local_mesh(Detail::Far).unwrap().boxes);
    let solid = |p: [f32; 3]| {
        near.boxes
            .iter()
            .any(|b| (0..3).all(|k| (p[k] - b[k]).abs() <= b[k + 3] * 0.5 + 1e-5))
    };
    // Reach through the front to the inside of the back, at chest and hem.
    for y in [0.6, 0.9, 1.2] {
        for z in [0., 0.05, 0.15, 0.3] {
            assert!(!solid([0., y, z]), "blocked at {y}, {z}");
        }
        assert!((1..40).any(|i| solid([0., y, i as f32 * -0.01])));
        assert!((1..50).any(|i| solid([i as f32 * 0.01, y, 0.])));
    }
}

#[test]
fn drape_relaxes_folds_that_would_turn_inside_out() {
    let w = Mood::new(&Dream::new(SEED));
    // At full depth this hem folds through itself and the native sheet refuses it.
    let change = Change::parse(
        &w,
        r#"craft("bell",0,0,drape("velvet",[[1.8,.28,.43],[1.5,.35,.48],[1.36,.41,.27]],
        {folds:7,depth:.1,gather:.48}),true)"#,
    )
    .unwrap();
    let d = change.w.props.last().unwrap().design.as_ref().unwrap();
    d.validate_craft().unwrap();
}

#[test]
fn wide_drape_joins_split_hems_and_rejects_invalid_fill() {
    let w = Mood::new(&Dream::new(SEED));
    Change::parse(
        &w,
        r#"
        // Oversize hems span two rods. They share a single endpoint.
        const wide=drape("canvas",[[3,.3,.3],[2,1.5,1.5],[1,.4,.4]],{panels:6,folds:0,trim:"gold"});
        const hoops=wide.slice(-4).map(x=>x.form.path);
        for(const [start,row] of [[0,wide.rows[0]],[2,wide.rows.at(-1)]])
            if(hoops[start].length!==28||String(hoops[start].at(-1))!==String(hoops[start+1][0])||
               JSON.stringify(hoops[start].concat(hoops[start+1].slice(1)))!==JSON.stringify(row))throw Error("split hoop");
        let rejected=false;
        try{drape("canvas",[[2,.2,.2],[1,1,1]],{puff:null})}catch{rejected=true}
        if(!rejected)throw Error("invalid puff");
        craft("silk",2,0,wide,true);
        "#,
    )
    .unwrap();
}

#[test]
fn unfolded_drape_stretches_round_and_fills_only_closed_cuts() {
    use dream_scenery::Detail;
    let w = Mood::new(&Dream::new(SEED));
    let change = Change::parse(
        &w,
        r#"
        const cut=[[4.2,.05,.05],[4,.65,.65],[3.4,1,1],[2.8,.85,.85],[2.15,.4,.4]],r=p=>Math.hypot(p[0],p[2]);
        const c=drape("canvas",cut,{panels:6,folds:0,trim:"gold"}),ends=c.filter(p=>p.form.kind!=="sheet").slice(-2);
        const at=y=>c.rows.find(row=>row[0][1]===y);
        for(const [y,w] of cut)if(!at(y)||Math.abs(r(at(y)[0])-w)>.002)throw Error("moved row "+y);
        // The cloth fills between seams, but keeps to its authored ends.
        if(!(r(at(3.4)[2])>1.04)||c.rows.at(-1).some(p=>Math.abs(r(p)-.4)>.002))throw Error("flat gores");
        // Chords stay close to the round, and a crown starts out flatter than it continues.
        if(c.rows[0].length!==25)throw Error("faceted");
        const fall=i=>(c.rows[i][0][1]-c.rows[i+1][0][1])/(r(c.rows[i+1][0])-r(c.rows[i][0]));
        if(!(fall(0)<fall(1)&&fall(1)<fall(2)))throw Error("pointed crown");
        // One closed hoop binds each end.
        for(const [hoop,row] of [[ends[0],c.rows[0]],[ends[1],c.rows.at(-1)]])
            if(JSON.stringify(hoop.form.path)!==JSON.stringify(row)||String(row[0])!==String(row.at(-1)))throw Error("open hoop");
        if(c.length!==14||JSON.stringify(c).length>10500)throw Error("too large");
        craft("envelope",0,0,c,true);
    "#,
    )
    .unwrap();
    let prop = change.w.props.last().unwrap();
    let d = prop.design.as_ref().unwrap();
    d.validate_craft().unwrap();
    let near = d.local_mesh(Detail::Near).unwrap();
    assert_eq!(near.boxes, d.local_mesh(Detail::Far).unwrap().boxes);
}

#[test]
fn explicit_zero_fill_and_cones_keep_a_level_profile() {
    use dream_scenery::Detail;
    let w = Mood::new(&Dream::new(SEED));
    let change = Change::parse(
        &w,
        r#"
        const cut=[[4.2,.05,.05],[4,.65,.65],[3.4,1,1],[2.8,.85,.85],[2.15,.4,.4]],r=p=>Math.hypot(p[0],p[2]);
        const level=(...a)=>drape("canvas",...a).rows.every(row=>row.every(p=>Math.abs(r(p)-r(row[0]))<.0021));
        if(!level(cut,{panels:6,folds:0,puff:0})||!level([[2,.05,.05],[1.8,.5,.5],[1.6,.78,.78]],{panels:6,folds:0}))throw Error("taut cloth filled");
        // Too abrupt to stretch. It keeps the plain form.
        craft("crushed",2,0,drape("canvas",[[1.6,.36,.36],[1.56,.44,.44,.38],[1,.12,.12]],{folds:0,panels:4}),true);
    "#,
    )
    .unwrap();
    let prop = change.w.props.last().unwrap();
    let d = prop.design.as_ref().unwrap();
    d.validate_craft().unwrap();
    let near = d.local_mesh(Detail::Near).unwrap();
    assert_eq!(near.boxes, d.local_mesh(Detail::Far).unwrap().boxes);
}

#[test]
fn drape_curtains_stop_the_player_only_at_the_cloth() {
    let mut g = scene(SEED);
    edit(
        &mut g,
        r#"const side=s=>drape("velvet",[[2.3,.5,0,s*1.05],[.02,.5,0,s*1.05]],{folds:12,depth:.3,gather:1,thickness:.02});
        craft("curtains",0,0,[side(-1),side(1),rod("brass",[[-1.6,2.31,0],[1.6,2.31,0]],.03)])"#,
    );
    let at = g.mood.props.last().unwrap().at();
    g.camera.p = at - Vec2::Y;
    assert!(g.walk(2. * Vec2::Y) > 1.99);
    g.camera.p = at + vec2(1.05, -1.);
    let distance = g.walk(2. * Vec2::Y);
    assert!((0.5..0.95).contains(&distance), "walked {distance} m");
}

#[test]
fn drape_explains_unusable_cloth_before_meshing() {
    let w = Mood::new(&Dream::new(SEED));
    for args in [
        "[[1,.2,.2]]",
        "samples(9,t=>[t,.2,.2])",
        "[[1,.2,.2],[1,.3,.2]]",
        "[[1,.2,.2],[0,.3,0]]",
        "[[1,.2],[0,.3]],{gap:30}",
        "[[1,.2,.2],[0,.3,NaN]]",
        "[[1,.2,.2],[0,.3,.2]],{gap:[0,40]}",
        "[[1,.2,.2],[0,.3,.2]],{folds:13,panels:2}",
        "[[1,.2,.2],[0,.3,.2]],{thickness:0}",
        "[[1,.05,.05],[.9,.05,.05,3],[.8,.05,.05]],{thickness:.03}",
    ] {
        let err = Change::parse(&w, &format!("drape('velvet',{args})")).unwrap_err();
        let err = err.to_string();
        assert!(
            ["Use ", "Space ", "This cloth"]
                .iter()
                .any(|s| err.contains(s)),
            "{args}: {err}"
        );
    }
}

#[test]
fn fluted_glass_tracks_the_ribs_at_both_distances() {
    use dream_scenery::Detail;
    let w = Mood::new(&Dream::new(SEED));
    let change = Change::parse(&w,
        r#"craft("pendant",0,0,fluted("roseglass",[[0.5,1],[0.5,2]],{count:12,twist:30,scallop:.06}),true)"#,
    ).unwrap();
    let design = change.w.props.last().unwrap().design.as_ref().unwrap();
    let near = design.generate(Detail::Near).unwrap();
    let far = design.generate(Detail::Far).unwrap();
    assert_eq!(near.boxes, far.boxes);
    for mesh in [near, far] {
        let skin = &mesh.parts[0];
        assert!(skin.color[0] > skin.color[2] && skin.color[3] < 1.);
        let vertices = &skin.vertices;
        for y in [1., 2.] {
            let offset = (y - 1.) * std::f32::consts::PI / 6.;
            for i in 0..12 {
                let a = i as f32 * std::f32::consts::TAU / 12. + offset;
                let p = glam::vec3(a.sin() * 0.5, y, a.cos() * 0.5);
                assert!(
                    vertices
                        .iter()
                        .any(|v| glam::Vec3::from(v.position).distance(p) < 1e-5)
                );
            }
        }
        assert!(
            vertices
                .iter()
                .any(|v| v.position[0].hypot(v.position[2]) > 0.51
                    && (v.position[1] - 1.06).abs() < 1e-5)
        );
    }
    // A directly supplied design must obey the same limits as the helper.
    for invalid in ["[1,0,0]", "[33,0,0]", "[8,361,0]", "[8,0,.51]"] {
        let rule = format!(
            r#"const p=turn("glass",[[.5,1],[.5,2]]);p.form.flutes={invalid};craft("pendant",0,0,[p],true)"#
        );
        assert!(Change::parse(&w, &rule).is_err());
    }
}

#[test]
fn fluted_fringe_keeps_the_rim_and_spreads_ribbons_across_phases() {
    let mut g = scene(613998);
    edit(
        &mut g,
        r#"
        const parts=fringe("light",.4,0,2,{count:36,ribbons:12});
        for (const {articulation:{parts:rows}} of parts) {
            if (rows.filter(p=>p.finish==="prism").length!==4 ||
                rows.filter(p=>p.finish==="fibre").length!==8) throw Error("uneven phases");
            for (const p of rows) {
                const a=p.form.sections[0], b=p.form.sections.at(-1);
                if (Math.abs(Math.hypot(a[0],a[2])-.4)>1e-6 || a[1]!==0 ||
                    b[3]!==0 || b[4]!==0) throw Error("loose rim or blunt tip");
            }
        }
        animate("pendant",[fluted("prism",[[.4,0],[.6,.23],[.2,.5]],
            {count:32,trim:"prism",beads:"opal"}),parts],"aisle",{lift:3,solid:false});
    "#,
    );
    assert!(
        g.rule(r#"fringe("light",.4,0,2,{count:5,ribbons:6})"#, 0)
            .is_err()
    );
}

#[test]
fn a_closed_turn_supports_an_axle_but_a_sleeve_remains_hollow() {
    let w = Mood::new(&Dream::new(SEED));
    let script = r#"
        const profile=[[.88,0],[.89,.16],[.85,.2]];
        const drumPart=drum('wood',profile);
        if(profile.length!==3 || drumPart.form.profile.length!==5)
            throw Error("Axis closure must not modify shared control points");
        craft('Motor',2,-3,[drumPart,rod('brass',[[0,.18,0],[0,1.5,0]],.04)])
    "#;
    Change::parse(&w, script).unwrap();
    let open = script.replace("[drumPart,rod", "[turn('wood',profile),rod");
    assert!(
        Change::parse(&w, &open)
            .err()
            .unwrap()
            .to_string()
            .contains("hollow turn")
    );
}

#[test]
fn spindle_exposes_caps_at_both_ends_in_any_order_and_preserves_length() {
    let w = Mood::new(&Dream::new(SEED));
    let script = r#"
        const core=["gold",0,1,.125], bezel=["metal",.7,1,.116],
            dial=["porcelain",.9,1,.105], rear=["wood",0,.09,.06];
        for(const stack of [[core,bezel,dial,rear],[rear,dial,bezel,core]]) {
            const parts=spindle([0,.6,0],[0,.63,0],stack);
            const profile=band=>parts[stack.indexOf(band)].form.profile;
            const low=b=>profile(b)[0][1], high=b=>profile(b).at(-1)[1];
            if(low(rear)!==0||low(core)<=0||Math.abs(high(dial)-.03)>1e-7||
                high(dial)<=high(bezel)||high(bezel)<=high(core))
                throw Error("Exposed cap is buried or protruding.");
            if(stack[0]===core)craft("Inset",1,-3,[box("wood",[0,.3,0],[.15,.6,.15]),parts])
        }
    "#;
    Change::parse(&w, script).unwrap();
}

#[test]
fn an_aimed_mount_keeps_its_lens_and_collars_on_the_sight_line() {
    use dream_scenery::{
        Detail,
        design::{Material, Shape},
    };
    let w = Mood::new(&Dream::new(SEED));
    for pitch in [-28., 0., 35., 76.] {
        let rule = format!(
            r##"craft('signal lamp',1,-3,mounted('wood',1.26,1.0,{pitch},180,[
            ['leather',0,.16,.07],['brass',.16,.83,.08,.1],['metal',.2,.26,.095],['brass',.83,.98,.12],['glass#5898FA',.98,1,.104]
        ]))"##
        );
        let change = Change::parse(&w, &rule).unwrap();
        let design = change.w.props.last().unwrap().design.as_ref().unwrap();
        let near = design.generate(Detail::Near).unwrap();
        assert_eq!(near.boxes, design.generate(Detail::Far).unwrap().boxes);
        let lens = design
            .parts
            .iter()
            .find(|p| p.finish == Material::Glass)
            .unwrap();
        assert!(matches!(lens.form, Shape::Turn { .. }));
        assert!((90. - lens.angles[0] - pitch).abs() < 0.001);
        assert!((180. - lens.angles[1].abs()).abs() < 0.001);
        assert!(
            design
                .parts
                .iter()
                .rev()
                .take(5)
                .all(|p| p.angles == lens.angles && p.at == lens.at)
        );
    }
}

#[test]
fn queued_jobs_stay_in_their_layer_and_apply_to_current_state_only() {
    let mut g = scene(SEED);
    g.enable_frame();
    edit(&mut g, "inSeconds(2,'w.dark=true')");
    edit(&mut g, "w.gravity=.2");
    advance(&mut g, 1.);
    descend(&mut g, 0);
    advance(&mut g, 4.);
    assert!(g.queue.is_empty() && !g.mood.dark);
    assert!(g.results().next().is_none());
    g.wake().unwrap();
    assert_eq!(
        g.results().next().unwrap().stage,
        crate::construction::Stage::Applied
    );
    assert_eq!(g.queue.ids(), vec![1]);
    assert!(!g.mood.dark);
    advance(&mut g, 1.1);
    assert!(g.queue.is_empty() && g.mood.dark && g.mood.gravity == 0.2);
}

#[test]
fn an_assembly_order_cannot_reserve_the_floor_or_fire_after_the_dance_begins() {
    let mut g = scene(613998);
    assert!(
        g.queue_request("as they prepare to dance, start the toast", true)
            .unwrap()
            .is_err()
    );
    assert!(!g.queue.wants_floor());
    g.queue_request("as they prepare to dance turn the air to frost", false)
        .unwrap()
        .unwrap();
    at_cue(&mut g, "dance", -4.);
    assert!(g.queue.contains(1) && phase(&g) == Phase::Assembling);
    advance(&mut g, 5.);
    assert!(!g.queue.contains(1) && g.director.live());
    assert!(g.prepare_job(1, "w.snow=1", 0).is_err());
    assert_eq!(g.mood.snow, 0.);
    assert!(g.dialogue.context(Channel::Architect).contains("Too late"));
    assert!(
        g.queue_request("make it snow as they prepare to dance", true)
            .unwrap()
            .is_err()
    );
}

#[test]
fn scheduled_assembly_tracks_the_actual_call_after_postponement() {
    let mut g = scene(613998);
    edit(&mut g, "onAssemble('dance','w.snow=1')");
    edit(&mut g, "postpone('dance',12)");
    at_cue(&mut g, "dance", -15.);
    assert_eq!(g.mood.snow, 0.);
    advance(&mut g, 15.);
    assert_eq!(phase(&g), Phase::Assembling);
    assert_eq!(g.mood.snow, 1.);
    assert!(g.queue.is_empty() && !g.queue.wants_floor());
}

#[test]
fn nearby_edits_mark_the_real_site_and_point_back_only_when_out_of_view() {
    let mut g = scene(613998);
    g.camera.p = vec2(0., 4.);
    edit(&mut g, "ignite(0,0,0)");
    let mut points = Vec::new();
    crate::effects::construction(&mut points, &g.construction, g.step_no);
    assert!(!points.is_empty() && points.iter().all(|p| p.pos[0].hypot(p.pos[2]) < 0.75));
    assert!(g.results().next().unwrap().hint.is_empty());
    g.camera.yaw = std::f32::consts::PI;
    assert!(g.results().next().unwrap().hint.contains("behind"));
    edit(&mut g, "w.gravity=0.5");
    assert!(g.results().next().unwrap().hint.is_empty());
    points.clear();
    advance(&mut g, 1.2);
    crate::effects::construction(&mut points, &g.construction, g.step_no);
    assert!(points.is_empty());
    let n = g.step_no;
    g.mode(Mode::Paused);
    g.advance(10.);
    assert_eq!(g.step_no, n);
    assert!(g.results().next().is_some());
    g.mode(Mode::Play);
    advance(&mut g, 4.);
    assert!(g.results().next().is_none());
}

#[test]
fn partially_applied_edits_include_the_skipped_effect() {
    let mut g = scene(613998);
    let result = g
        .quick_effect("soak the carpet and ignite the carpet")
        .unwrap()
        .unwrap();
    assert!(!g.mood.fire && result.contains("won't catch"));
    let change = g.results().next().unwrap();
    assert_eq!(change.stage, crate::construction::Stage::Partial);
    assert_eq!(change.action, result);
}

#[test]
fn queued_mixed_actions_show_the_same_outcome_in_tab_and_history() {
    let mut g = scene(613998);
    g.queue_request("in 1 second soak the carpet and ignite the carpet", true)
        .unwrap()
        .unwrap();
    advance(&mut g, 1.1);
    let change = g.results().next().unwrap();
    assert_eq!(change.stage, crate::construction::Stage::Partial);
    assert!(change.action.contains("won't catch") && !g.mood.fire);
    let receipt = g.dialogue.context(Channel::Architect);
    assert!(receipt.starts_with("Partly applied #1"), "{receipt}");
    assert_eq!(g.dialogue.history.front().unwrap().said, receipt);
}

#[test]
fn blackout_standby_expires_with_the_cue_and_allows_direction() {
    let mut g = scene(613998);
    edit(&mut g, "stage('portrait')");
    advance(&mut g, 12.);
    assert!(g.director.live());
    edit(&mut g, "w.dark=true");
    advance(&mut g, 1.);
    assert!(g.director.waiting_in_dark(2, g.time()));
    assert!(!g.director.waiting_in_dark(2, g.time() + 8.));
    g.release(2);
    let start = g.people[2].pos;
    assert!(g.go(2, start + vec2(1., 0.), "Stepping aside", 8.));
    advance(&mut g, 0.6);
    assert!(start.distance(g.people[2].pos) > 0.25);
    edit(&mut g, "cancel('portrait')");
    assert!(!g.director.waiting_in_dark(0, g.time()));
}

#[test]
fn held_delayed_and_cancelled_photos_do_not_fire_early() {
    let mut g = scene(613998);
    edit(&mut g, "after('portrait','hem(true)')");
    edit(&mut g, "onStart('portrait','w.gravity=.5')");
    at_cue(&mut g, "portrait", 1.);
    assert_eq!(g.mood.gravity, 0.5);
    let cast = [0, 1, 2].map(|i| g.people[i].pos);
    edit(&mut g, "w.dark=true");
    advance(&mut g, 6.);
    assert!(!g.director.live() && g.people[0].hem_since.is_none());
    for (i, position) in cast.iter().enumerate() {
        assert!(g.people[i].pos.distance(*position) < 0.2);
        assert!(!g.director.owns(i));
    }
    edit(&mut g, "w.dark=false");
    advance(&mut g, 16.);
    assert!(g.people[0].hem_since.is_none());
    advance(&mut g, 12.);
    assert!(g.people[0].hem_since.is_some());
    edit(&mut g, "hem(false)");
    edit(&mut g, "stage('portrait')");
    advance(&mut g, 4.);
    assert!(g.people[0].hem_since.is_none());
    edit(&mut g, "after('portrait','hem(true)')");
    edit(&mut g, "postpone('portrait',10)");
    assert_eq!(g.queue.ids(), vec![3]);
    edit(&mut g, "cancel('portrait')");
    assert!(g.queue.is_empty() && g.people[0].hem_since.is_none());
}

#[test]
fn sequences_validate_every_body_before_mutating_the_world() {
    let mut g = scene(613998);
    let before = g.mood.clone();
    for invalid in [
        "afterSeconds(2,'timeScale(4)')",
        "afterSeconds(0,'w.dark=true')",
        "afterSeconds(999,'w.dark=true')",
        "onLap(0,'w.dark=true')",
        "onArrival('  ','w.dark=true')",
        "onArrival('a\\nb','w.dark=true')",
        "onArrival('x'.repeat(37),'w.dark=true')",
        "onFold(' ')",
        "onFold('broken(')",
        r#"onFold("inSeconds(2,'hem(true)')")"#,
        "after('curtain','w.dark=true')",
        "afterSeconds(1,'holdTrain()')",
        "cancel('dance');after('dance','w.dark=true')",
        "for(let i=0;i<8;++i)onFold('w.dark=true')",
    ] {
        let script = format!("fold({{seconds:2}});inSeconds(1,'w.gravity=.2');{invalid}");
        assert!(g.rule(&script, 0).is_err(), "{invalid}");
        assert!(g.queue.is_empty() && g.mood == before && !g.folded());
    }
    edit(&mut g, "for(let i=1;i<=7;i++)inSeconds(i,'w.dark=true')");
    assert!(
        g.rule("w.dark=true;onFold('w.snow=1');onLap(1,'w.snow=0')", 0)
            .is_err()
    );
    assert!(!g.mood.dark);
    assert_eq!(g.queue.ids(), [1, 2, 3, 4, 5, 6, 7]);
}

#[test]
fn sequences_use_the_setup_for_validation_and_the_live_world_on_release() {
    let mut g = scene(613998);
    let line = g
        .rule(
            r#"landmark('clock',0,-49,7,[hoop('gold',[0,0,0],1.2,.042,[90,0,0])]);
           afterSeconds(1,"adjustLandmark('clock',{spin:5})");
           inSeconds(1,"w.gravity=w.timeScale")"#,
            0,
        )
        .unwrap();
    assert!(
        line.contains("Queued #1") && line.contains("Queued #2"),
        "{line}"
    );
    assert_eq!(g.queue.ids(), [1, 2]);
    edit(&mut g, "timeScale(.5);adjustLandmark('clock',{lift:7})");
    g.advance(1.99);
    assert_eq!(g.mood.gravity, 1.);
    g.advance(0.01);
    let p = &g.mood.environment.landscape.landmarks[0].placements[0];
    assert_eq!((p.spin, p.lift, g.mood.gravity), (5., 7., 0.5));
    assert!(g.queue.is_empty());
}

#[test]
fn sequences_preserve_other_orders_when_a_live_branch_fails() {
    let mut g = scene(613998);
    edit(
        &mut g,
        r#"afterSeconds(1,"if(w.dark)onFold('hem(true)');else w.snow=1");
        inSeconds(2,'w.gravity=.5');afterSeconds(2,'w.gravity*=.5')"#,
    );
    assert!(!g.mood.dark && g.mood.snow == 0.);
    edit(&mut g, "w.dark=true");
    advance(&mut g, 1.);
    let message = g.dialogue.context(Channel::Architect);
    assert!(
        message.contains("Skipped #1") && message.contains("cannot schedule"),
        "{message}"
    );
    assert_eq!(g.queue.ids(), [2, 3]);
    advance(&mut g, 1.);
    assert!(g.queue.is_empty() && g.mood.gravity == 0.25 && g.mood.snow == 0.);
}

#[test]
fn sequences_share_one_observed_cue_after_a_fold_is_interrupted() {
    let mut g = scene(613998);
    edit(
        &mut g,
        "fold({seconds:2});onFold('unfold()');onFold('w.dark=true')",
    );
    advance(&mut g, 1.);
    edit(&mut g, "unfold()");
    advance(&mut g, 2.);
    assert_eq!(g.queue.ids(), [1, 2]);
    assert!(!g.mood.dark);
    edit(&mut g, "fold({seconds:1})");
    advance(&mut g, 0.9);
    assert!(!g.mood.dark);
    advance(&mut g, 0.2);
    assert!(g.queue.is_empty() && g.mood.dark && g.mood.environment.fold.is_none());
}

#[test]
fn sequences_wait_for_a_complete_lap_and_allow_individual_cancellation() {
    let mut g = scene(613998);
    edit(
        &mut g,
        "stairs();onLap(1,'returnInside()');onLap(1,'w.dark=true');onArrival('Tram','w.snow=1')",
    );
    let labels = g.queue.labels(g.step_no).collect::<Vec<_>>();
    assert!(labels[0].contains("lap 1") && labels[2].contains("Tram"));
    g.queue_request("cancel 3", true).unwrap().unwrap();
    let rise = g.mood.environment.stairs.unwrap().lap_rise();
    g.excursion.as_mut().unwrap().climb = rise - 0.05;
    g.run_queue();
    assert_eq!(g.queue.ids(), [1, 2]);
    g.excursion.as_mut().unwrap().climb = rise;
    g.run_queue();
    assert!(g.queue.is_empty() && g.mood.dark && g.excursion.is_none());
    assert_eq!(g.mood.snow, 0.);
}

#[test]
fn validate_orders_before_mutating_the_world() {
    let mut g = scene(613998);
    for invalid in [
        "inSeconds(0,'w.dark=true')",
        "inSeconds(720,'w.dark=true')",
        "after('curtain','hem(true)')",
        "after('portrait','broken(')",
        "w.dark=true; after('portrait','broken(')",
        r#"after('portrait',"inSeconds(2,'hem(true)')")"#,
    ] {
        assert!(g.rule(invalid, 0).is_err(), "{invalid}");
        assert!(g.queue.is_empty() && !g.mood.dark);
    }
    for i in 1..=8 {
        edit(&mut g, &format!("inSeconds({i},'w.dark=true')"));
    }
    assert!(g.rule("inSeconds(9,'w.dark=true')", 0).is_err());
    g.queue_request("cancel 1", true).unwrap().unwrap();
    advance(&mut g, 1.5);
    assert!(!g.mood.dark);
    g.queue_request("clear the queue", true).unwrap().unwrap();
    advance(&mut g, 8.);
    assert!(!g.mood.dark && g.queue.is_empty());
    assert!(g.queue_request("cancel last", true).unwrap().is_err());
}

#[test]
fn timed_cue_cannot_restart_a_photo_or_acquire_its_own_trigger() {
    let mut g = scene(613998);
    at_cue(&mut g, "portrait", -30.);
    g.queue_request("start the photo in 30 seconds", true)
        .unwrap()
        .unwrap();
    edit(
        &mut g,
        r#"after("portrait","if(w.gravity<1)stage('portrait');else hem(true)")"#,
    );
    edit(&mut g, "w.gravity=.2");
    advance(&mut g, 31.);
    assert_eq!(g.queue.ids(), vec![2]);
    advance(&mut g, 23.);
    assert!(
        g.director.current.is_none(),
        "The original photo was repeated"
    );
    assert!(g.queue.is_empty() && g.people[0].hem_since.is_none());
}

#[test]
fn interrupted_photo_only_starts_once() {
    let mut g = scene(613998);
    at_cue(&mut g, "portrait", 2.);
    assert!(g.director.live());
    edit(&mut g, "w.dark=true");
    advance(&mut g, 1.);
    assert_eq!(phase(&g), Phase::Waiting);
    assert!(
        g.queue_request("when the photo starts, make it snow", true)
            .unwrap()
            .is_err()
    );
    assert!(g.queue.is_empty());
}

#[test]
fn a_busy_floor_does_not_own_an_independent_timer() {
    let mut g = scene(613998);
    at_cue(&mut g, "toast", 2.);
    g.queue_request("in 1 second start the first dance", true)
        .unwrap()
        .unwrap();
    g.queue_request("after the toast make it snow", true)
        .unwrap()
        .unwrap();
    advance(&mut g, 2.);
    assert_eq!(g.queue.ids(), vec![1, 2]);
    edit(&mut g, "cancel('toast')");
    assert_eq!(g.queue.ids(), vec![1]);
    g.tick();
    assert_eq!(g.director.current.as_ref().unwrap().cue.id, "dance");
    assert!(g.queue.is_empty());
}

#[test]
fn a_train_duration_in_a_compound_request_is_not_an_action_delay() {
    let mut g = scene(SEED);
    g.enable_frame();
    descend(&mut g, 0);
    edit(&mut g, "holdTrain()");
    let s = "turn off the lights and release the train in 30 seconds";
    assert!(g.queue_request(s, true).is_none());
    g.quick_effect(s).unwrap().unwrap();
    assert_eq!(g.contract().unwrap().platform_seconds(), Some(30));
    assert!(g.mood.dark && g.queue.is_empty());
}

#[test]
fn platform_orders_wait_for_the_real_exposure() {
    let mut g = scene(SEED);
    g.enable_frame();
    descend(&mut g, 0);
    edit(&mut g, "holdTrain()");
    g.queue_request("after the photo, lights out", true)
        .unwrap()
        .unwrap();
    g.queue_request("when the photo starts, set gravity to 20%", true)
        .unwrap()
        .unwrap();
    assert!(
        g.queue_request("after the dance, make it snow", true)
            .unwrap()
            .is_err()
    );
    g.request_picture(dream_layers::Method::Timer).unwrap();
    assert!(g.set.exposure.is_none() && !g.mood.dark);
    for _ in 0..24 * 60 {
        g.tick();
        if g.set.exposure.is_some() {
            break;
        }
        assert!(!g.mood.dark);
    }
    assert!(g.set.exposure.is_some() && g.mood.dark && g.queue.is_empty());
    assert!(!g.set.exposure.as_ref().unwrap().image.dark);
    let original = g.mood.environment.clone();
    edit(&mut g, "sky({daylight:1});alter('bench',{hidden:true})");
    let print = &g.set.exposure.as_ref().unwrap().image;
    assert_eq!(print.environment.as_ref(), &original);
    assert!(!print.venue.fixtures.get("bench.1").unwrap().hidden());
    assert!((g.mood.gravity - 0.2).abs() < 0.001);
}

#[test]
fn an_invited_dance_gets_time_to_finish_before_the_next_automatic_call() {
    let mut g = scene(613998);
    g.queue_request("after the toast start the first dance", true)
        .unwrap()
        .unwrap();
    g.queue_request("after the dance set gravity to 20%", true)
        .unwrap()
        .unwrap();
    at_cue(&mut g, "portrait", 10.);
    assert!((g.mood.gravity - 0.2).abs() < 0.001, "{}", g.speech);
    assert_eq!(g.director.current.as_ref().unwrap().cue.id, "portrait");
}

#[test]
fn queued_performances_take_priority_over_a_late_automatic_photo() {
    let mut g = scene(613998);
    for order in [
        "after the toast start the first dance",
        "after the toast call the cars",
    ] {
        g.queue_request(order, true).unwrap().unwrap();
    }
    // Bring the automatic call forward to coincide with the queued events.
    g.director.pending[1].at = g.dream.program().at("toast") + 60.;
    at_cue(&mut g, "toast", 70.);
    assert!(g.queue.is_empty());
    assert_eq!(g.director.current.as_ref().unwrap().cue.id, "departure");
    assert_eq!(g.director.pending.first().unwrap().id, "portrait");
    advance(&mut g, 60.);
    assert_eq!(g.director.current.as_ref().unwrap().cue.id, "portrait");
}

mod body;
mod consequences;
mod gait;
mod history;
mod landmarks;
mod outside;
mod regard;
mod shelter;
mod space;
mod timeflow;

mod dials;
mod motions;
mod spoken;
mod topology;
mod vessels;
