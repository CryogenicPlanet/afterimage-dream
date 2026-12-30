//! Surveys and the committed rule must agree about openings, occupied floor,
//! bindings and the view the player was actually using when they asked.
use super::*;
use glam::Vec3;

fn hall() -> Game {
    let mut g = scene(613998);
    g.automatic = false;
    g.set.present.fill(false);
    g
}

#[test]
fn a_fork_has_two_walkable_lanes_and_a_solid_divider() {
    let mut g = hall();
    edit(
        &mut g,
        r##"const denim="denim#355493", seam="brass#e3af71";
buildHere("Pavilion",[
vault(denim,[[0,3.45,3.94,2.66],[0,2.91,3.94,2.76],[0,1.15,4.28,2.73],[0,0,4.05,2.58]],{trim:seam,seams:true,wall:.033}),
...[-1,1].map(i=>vault(denim,[[i*1.02,0,1.94,2.58],[i*1.06,-1.75,1.78,2.39],[i*1.2,-3,1.63,2.28],[i*1.2,-3.38,1.69,2.26]],{trim:seam,seams:true,wall:.03}))])"##,
    );
    let p = g.mood.props.last().unwrap();
    let anchor = p.at();
    let entry = anchor + vec2(0., 4.);
    assert!(entry.y < g.camera.p.y);
    assert!(g.nav.clear(entry));
    assert!(!g.nav.player(anchor, 0.));
    let hit = g
        .raycast(xz(entry + vec2(0.1, 0.), 1.4), Vec3::NEG_Z, 6., false)
        .unwrap();
    assert_eq!(hit.prop(&g).unwrap().name(), "Pavilion");
    for side in [-1., 1.] {
        g.camera.p = entry;
        for local in [
            vec2(0., 2.7),
            vec2(side * 1.12, 1.5),
            vec2(side * 1.12, -3.93),
        ] {
            let end = anchor + local;
            g.walk(end - g.camera.p);
            assert!(
                g.camera.p.distance(end) < 0.01,
                "at {:?} expected {end:?}, pivot {anchor:?}",
                g.camera.p
            );
            assert!(g.nav.clear(end), "No guest route through {end}");
        }
    }
    g.replay_edit(false, true).unwrap();
    assert!(g.nav.player(anchor, 0.));
    g.replay_edit(true, true).unwrap();
    assert_eq!(anchor, g.mood.props.last().unwrap().at());
    assert!(!g.nav.player(anchor, 0.));
}

#[test]
fn resolved_sites_remain_separate_and_drive_their_mounts() {
    let mut g = hall();
    let n = g.mood.props.len();
    g.camera.p = vec2(-2., 4.);
    g.camera.yaw = -std::f32::consts::FRAC_PI_2;
    edit(
        &mut g,
        r#"
        const make=name=>buildHere(name,box('wood',[0,.5,0],[.42,1,.68]));
        const p=make("East"); make("West");
        animate('Lever',[box('brass',[0,1.2,0],[.6,.33,.22])],[p.x,0,p.z],{solid:false,mount:p});
        interact(p,{label:"Turn the lever",onUse:"self.state+=1"});
        w.news=JSON.stringify([p.x,p.z]);
    "#,
    );
    let props = &g.mood.props[n..];
    assert_eq!(props.len(), 2);
    let p = &props[0];
    assert!(p.at().distance(props[1].at()) > 0.41);
    assert_eq!(p.finish.yaw, Some(-90.));
    for p in props {
        assert!(p.x > g.camera.p.x + 0.6);
        assert!(!g.nav.player(p.at(), 0.));
    }
    let xy: [f32; 2] = serde_json::from_str(&g.mood.news).unwrap();
    assert_eq!(xy, p.at().to_array());
    assert!(p.mechanism.is_some());
    let m = serde_json::to_value(g.mood.environment.motion.last().unwrap()).unwrap();
    assert_eq!(m["mount"], n);
    assert_eq!(m["yaw"].as_f64(), Some(-90.));
    let route: [f32; 3] = serde_json::from_value(m["route"][0].clone()).unwrap();
    assert_eq!(route, [p.x, 0., p.z]);
}

#[test]
fn an_offset_base_stays_under_its_bearing_when_the_assembly_turns() {
    let mut g = hall();
    edit(
        &mut g,
        r#"
        const p=buildHere('Crane',box('wood',[.85,.5,0],[.36,1,.42]),90);
        animate('Plate',[box('brass',[.85,1.02,0],[.36,.04,.42])],
            [p.x,0,p.z],{solid:false,mount:p});
    "#,
    );
    let p = g.mood.props.last().unwrap();
    let anchor = p.at();
    let support = anchor + vec2(0., -0.85);
    assert!(g.nav.player(anchor, 0.));
    assert!(!g.nav.player(support, 0.));
    let m = serde_json::to_value(g.mood.environment.motion.last().unwrap()).unwrap();
    assert_eq!(m["yaw"], 90.);
    assert_eq!(m["mount"], g.mood.props.len() - 1);
    let before = g.mood.clone();
    edit(&mut g, "w.dark=true");
    assert_eq!(g.mood.props, before.props);
    assert!(!g.nav.player(support, 0.));
}

#[test]
fn no_space_behind_a_wall_and_no_partial_edits() {
    let mut g = hall();
    let before = g.mood.clone();
    let mut screen = crate::navigation::Solid::base(0., g.camera.p.y - 0.35, 18., 4., 0.15);
    g.nav.solids.push(screen);
    let code = r#"w.gravity=.5;buildHere("Screen",box("wood",[0,.62,0],[.2,1.24,.2]))"#;
    let error = g.rule(code, 0).unwrap_err().to_string();
    assert!(error.contains("No clear spot"), "{error}");
    assert_eq!(before, g.mood);
    // A central obstruction can instead be skirted in this room.
    screen.size.x = 0.40;
    screen.center.z -= 1.55;
    *g.nav.solids.last_mut().unwrap() = screen;
    let change = Change::evaluate(&g.mood, code, false, Some(&g), None).unwrap();
    let new = change.w.props.last().unwrap();
    assert!(g.nav.line(xz(g.camera.p, g.camera.eye), xz(new.at(), 0.62)));
    assert!(new.x.abs() > 0.15 || new.z > screen.center.z + 0.17);
}

#[test]
fn broken_survey_or_sealed_vault_rolls_back() {
    let mut g = hall();
    let original = g.mood.clone();
    for (rule, msg) in [
        (
            "const p=buildHere('Stage',box('wood',[0,.6,0],[.4,1.2,.4]));p.z+=1",
            "anchor",
        ),
        (
            "const p=buildHere('Stage',box('wood',[0,.6,0],[.4,1.2,.4]));p.finish={yaw:p.z?45:0}",
            "fixed",
        ),
        (
            "const p=buildHere('Stage',box('wood',[0,.6,0],[.4,1.2,.4]));if(p.z)p.design.parts=[]",
            "fixed",
        ),
        (
            "buildHere('Stage',box('wood',[0,.6,0],[.4,1.2,.4]));w.props.pop()",
            "Invalid world rule",
        ),
        (
            "buildHere('Passage',vault('velvet',[[0,1,.68,2.9],[0,0,.55,2.9]]))",
            "walkable",
        ),
        (
            "buildHere('Passage',vault('velvet',[[0,1,2,2.3],[0,0,2,2.3],[0,1,2,2.3]]))",
            "Advance",
        ),
    ] {
        let error = g
            .rule(&format!("w.gravity=2;{rule}"), 0)
            .unwrap_err()
            .to_string();
        assert!(error.contains(msg), "{error} for {rule}");
        assert_eq!(g.mood, original);
    }
}

#[test]
fn deferred_placement_measures_the_room_when_the_cue_fires() {
    use crate::navigation::Solid;
    let mut g = hall();
    let n = g.mood.props.len();
    let rule = "buildHere('Lectern',box('wood',[0,.7,0],[.66,1.4,.7]))";
    // A temporary wall fills the entire field of view at queue time.
    g.nav
        .solids
        .push(Solid::base(0., g.camera.p.y - 0.35, 18., 4., 0.15));
    assert!(
        g.rule(rule, 0)
            .unwrap_err()
            .to_string()
            .contains("No clear spot")
    );
    edit(&mut g, &format!("inSeconds(1,\"{rule}\")"));
    assert_eq!(g.mood.props.len(), n);
    g.nav.solids.pop();
    advance(&mut g, 1.3);
    assert_eq!(g.mood.props.len(), n + 1, "{}", g.speech);
    let p = g.mood.props.last().unwrap();
    assert_eq!(p.name(), "Lectern");
    assert!(g.camera.p.y - p.z > 1.);
    assert!(!g.nav.player(p.at(), 0.));
}

#[test]
fn future_sites_do_not_block_a_door_when_queued_near_it() {
    let mut g = hall();
    edit(&mut g, "portal([0,2,0],[0,7.8,180])");
    g.camera.p = vec2(0., 2.5);
    let n = g.mood.props.len();
    let auto = "buildHere('Lectern',box('wood',[0,.7,0],[.66,1.4,.7]))";
    let fixed = "craft('Wall',0,2,[box('wood',[0,1.15,0],[1.3,2.3,.2])])";
    let error = g
        .rule(&format!("inSeconds(1,\"{auto};{fixed}\")"), 0)
        .unwrap_err()
        .to_string();
    assert!(error.contains("opens into"), "{error}");
    edit(&mut g, &format!("inSeconds(1,\"{auto}\")"));
    assert_eq!(g.mood.props.len(), n);
    // Take a step away from the door so the room, rather than a portal
    // surface, fills the view when the placement resolves.
    g.camera.p = vec2(0., 5.75);
    advance(&mut g, 1.3);
    assert_eq!(
        g.mood.props.len(),
        n + 1,
        "{} / {:?}",
        g.dialogue.context(crate::game::Channel::Architect),
        g.camera.p
    );
    crate::portal::approaches(&g.mood.environment.portals, &g.nav).unwrap();
}

#[test]
fn carpet_does_not_push_a_thin_mat_to_the_side() {
    let mut g = hall();
    edit(
        &mut g,
        "buildHere('Mat',box('velvet',[0,.01,0],[1.6,.02,1.6]))",
    );
    let mat = g.mood.props.last().unwrap().at();
    assert!(mat.x.abs() < 0.05, "{mat}");
    assert!(g.nav.clear(mat));
    assert!(g.nav.player(mat, 0.));
}

fn low_lintel(g: &mut Game) {
    // Two posts keep the supporting footprint centred on the doorway.
    edit(
        g,
        "craft('Low lintel',0,3,[box('wood',[0,1.94,0],[2.,.2,.6]),
        ...[-.96,.96].map(x=>box('wood',[x,.92,0],[.08,1.84,.5]))])",
    );
}

#[test]
fn a_long_stride_can_descend_before_ducking_under_a_lintel() {
    let mut g = hall();
    low_lintel(&mut g);
    edit(
        &mut g,
        "craft('Riser',0,4.15,[box('wood',[0,.06,0],[1.2,.12,.5])])",
    );
    g.camera.p = vec2(0., 4.15);
    g.feet = 0.12;
    assert!((g.nav.step_floor(g.camera.p, 0.22) - 0.12).abs() < 0.001);
    assert!(g.walk(vec2(0., -1.15)) > 1.14, "{:?}", g.camera.p);
}

#[test]
fn a_riser_cannot_push_someone_into_an_existing_lintel() {
    for guest in [true, false] {
        let mut g = hall();
        low_lintel(&mut g);
        let p = vec2(0., 3.);
        assert!(g.nav.player(p, 0.));
        assert!(!g.nav.player(p, 0.12));
        if guest {
            g.set.present[1] = true;
            g.people[1].pos = p;
        } else {
            g.camera.p = p;
        }
        let n = g.mood.props.len();
        let failure = g.rule(
            "craft('Riser',0,3,[box('wood',[0,.06,0],[1.2,.12,1.2])])",
            0,
        );
        assert!(failure.is_err(), "guest={guest}");
        assert_eq!(g.mood.props.len(), n);
    }
}

#[test]
fn guest_shoulder_size_is_part_of_the_placement_search() {
    let mut g = hall();
    low_lintel(&mut g);
    let q = vec2(0., 3.58);
    g.set.present[1] = true;
    g.people[1].pos = q;
    g.people[1].directed = 120.;
    assert!(g.nav.player(q, 0.12));
    assert!(!g.nav.body_clear(q, 0.12, 0.33));
    g.execute_rule(
        "craft('Riser',0,3.6,[box('wood',[0,.06,0],[1.2,.12,1.2])])",
        1,
        Some("Add a small platform"),
    )
    .unwrap();
    assert_eq!(g.mood.props.last().unwrap().name(), "Riser");
    assert_eq!(g.nav.step_floor(q, crate::navigation::FOOT_RADIUS), 0.);
}

#[test]
fn cloth_and_low_vaults_obey_native_meshing_limits() {
    let w = Mood::new(&Dream::new(SEED));
    for rule in [
        "craft('Gown',0,0,drape('velvet',[[1.5,.2,.15],[1.1,.18,.14],[0,.6,.5]],{depth:.08}))",
        "craft('Lined',0,0,drape('velvet',[[1.5,.2,.15],[1.1,.18,.14],[0,.6,.5]],{lining:'ink',depth:.05,thickness:.02}))",
        "craft('Curtain',0,0,drape('velvet',[[2.4,1.2,0],[0,1.2,0]],{depth:.07}))",
        "craft('Hall',0,0,vault('denim',[[0,3,9.8,3],[0,0,9.8,3],[0,-3,9.8,3]],{wall:.055}))",
        "craft('Tent',0,0,vault('denim',[[0,1.5,8,2.05],[0,-1.5,8,2.05]],{wall:.135}))",
        "craft('Vault',0,0,vault('stone',[[0,1,2,2.05],[0,0,2,4.5],[0,-1,2,2.05]],{wall:.10}))",
        "craft('Sash',0,0,drape('velvet',[[2,.05,0,0],[1,.05,0,.5],[0,.05,0,0]],{folds:0,panels:1}))",
        "craft('Veil',0,0,drape('velvet',[[2,.5,0],[.01,.5,0]],{thickness:.002}))",
        "craft('Arch',0,0,vault('stone',[[0,1,4,2.05],[0,-1,4,2.05]],{wall:.08}))",
        "craft('Arch',0,0,vault('stone',[[0,1,1,2.05],[0,-1,1,2.05]],{wall:.10}))",
        "craft('Arch',0,0,vault('stone',[[0,1,6,2.05],[0,-1,6,2.05]],{wall:.06}))",
    ] {
        Change::parse(&w, rule).unwrap_or_else(|e| panic!("{rule}: {e}"));
    }
}

#[test]
fn an_open_canopy_has_side_access_and_real_posts() {
    let mut g = hall();
    edit(
        &mut g,
        "craft('Canopy',0,3,vault('canvas',[[0,1,3,2.45],[0,-1,3,2.45]],{open:true}))",
    );
    g.camera.p = vec2(-2., 3.);
    let travel = g.walk(vec2(4., 0.));
    assert!((travel - 4.).abs() < 0.01);
    assert!(!g.nav.player(vec2(1.5, 4.), 0.));
    assert!(
        g.raycast(xz(vec2(0., 3.), 1.3), Vec3::Y, 1.5, false)
            .unwrap()
            .prop(&g)
            .is_some()
    );
}
