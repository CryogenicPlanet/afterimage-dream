use super::super::{Assembly, Detail, Fleet, Game, Run, Travel};
use super::*;
use crate::geometry::{Batch, Shape};
use glam::{Vec2, Vec3Swizzles, vec2, vec3};

const FOLDING: &str = include_str!("folding.js");

fn hall() -> Game {
    let mut g = Game::new(613998).unwrap();
    g.start();
    g.automatic = false;
    g.camera.p = vec2(0., 5.2);
    for (i, p) in g.people.iter_mut().enumerate() {
        p.pos = vec2(7. + 0.022 * i as f32, -2.2);
        p.route.clear();
        p.directed = 120.;
        p.next = 120.;
    }
    let d = vec3(0., 1.2, 3.3) - crate::data::xz(g.camera.p, g.camera.eye);
    g.camera.yaw = crate::data::bearing(vec2(-d.x, -d.z));
    g.camera.pitch = (d.y / d.length()).asin();
    g.cut_camera();
    g
}

fn edit(g: &mut Game, code: &str) {
    g.rule(code, 0).unwrap_or_else(|e| panic!("{code}: {e}"));
}

fn run<'a>(g: &'a Game, name: &str) -> &'a Run {
    g.fleet.find(name).unwrap()
}

/// World pose of every joint on the first copy.
fn poses(r: &Run) -> Vec<Mat4> {
    r.frames()
        .filter(|(m, _)| m.joint.is_some())
        .map(|(_, f)| f.to)
        .take(r.spec.joints.len())
        .collect()
}

fn pivot(r: &Run, i: usize) -> Vec3 {
    r.spec.joints[i].pivot.into()
}

/// Every child hinge is one point, whether its parent or the child places it.
fn connected(r: &Run) {
    let poses = poses(r);
    for (i, j) in r.spec.joints.iter().enumerate() {
        if let Some(p) = j.parent {
            let a = poses[p].transform_point3(pivot(r, i));
            let b = poses[i].transform_point3(pivot(r, i));
            assert!(a.distance(b) < 1e-4, "hinge {i} opened {}", a.distance(b));
        }
    }
}

fn same(a: &[Mat4], b: &[Mat4]) {
    assert_eq!(a.len(), b.len());
    for (a, b) in a.iter().zip(b) {
        assert!(a.abs_diff_eq(*b, 1e-4), "{a} vs {b}");
    }
}

#[test]
fn a_folding_run_stays_joined_and_on_its_track_through_repeated_use() {
    let mut g = hall();
    edit(&mut g, FOLDING);
    let track = Vec3::new(2.6, 1.1, 1.4);
    let end = Vec3::new(1.2, 1.1, 0.);
    let tip = |g: &Game| poses(run(g, "Partition"))[3].transform_point3(end);
    let flat = poses(run(&g, "Partition"));
    assert!((tip(&g).x - track.x - 1.2).abs() < 1e-4);
    let mut folded = Vec::new();
    // The last pair of presses reverses each stroke part of the way.
    for (cycle, ticks) in [60, 60, 60, 60, 21, 70].into_iter().enumerate() {
        assert!(g.use_fixture(), "{}", g.speech);
        let mut last = tip(&g).x;
        for _ in 0..ticks {
            g.tick();
            let r = run(&g, "Partition");
            connected(r);
            let at = poses(r);
            let middle = at[2].transform_point3(pivot(r, 2));
            for p in [middle, tip(&g)] {
                assert!((p.z - track.z).abs() < 1e-4 && (p.y - track.y).abs() < 1e-4);
            }
            let x = tip(&g).x;
            let step = if cycle % 2 == 0 { last - x } else { x - last };
            assert!(step > -1e-4, "cycle {cycle} went back {step}");
            assert!(step < 0.12, "cycle {cycle} jumped {step}");
            last = x;
        }
        let now = poses(run(&g, "Partition"));
        match cycle {
            0 => {
                assert!(tip(&g).x < track.x - 1.2 + 4. * 0.6 * 0.2);
                folded = now;
            }
            2 => same(&now, &folded),
            1 | 3 | 5 => same(&now, &flat),
            _ => {}
        }
    }
}

#[test]
fn a_linked_panel_draws_blocks_and_stops_a_ray_where_its_parents_carry_it() {
    let mut g = hall();
    edit(&mut g, FOLDING);
    let far = vec2(2.6 + 0.9, 1.4);
    assert!(g.fleet.blocked(far, 0.));
    edit(&mut g, "servo('Partition',1,.4)");
    for _ in 0..30 {
        g.tick();
    }
    assert!(!g.fleet.blocked(far, 0.));
    let r = run(&g, "Partition");
    let mut batch = Batch::default();
    g.fleet.draw(&mut batch);
    for (mesh, frame) in r.frames().filter(|(m, _)| m.joint.is_some()) {
        let drawn = batch
            .opaque
            .iter()
            .chain(&batch.alpha)
            .find(|(k, _)| matches!(k, Shape::Moving(id, ..) if *id == mesh.id))
            .unwrap()
            .1;
        assert_eq!(drawn[0].transform, frame.to);
        let p = frame.to.transform_point3(mesh.center);
        assert!(g.fleet.blocked(p.xz(), 0.));
        let n = frame.to.z_axis.truncate();
        assert!(g.fleet.surface_hit(p + n * 0.05, -n, 0.1).is_some());
    }
}

const ARM: &str = r#"
    const base=box("metal",[0,.1,0],[.3,.2,.3]);
    const lift=joint(box("metal",[0,.5,0],[.1,.8,.1]),{slide:[0,.5,0]});
    const upper=socket([0,.9,0],box("brass",[.3,0,0],[.6,.08,.08]),{parent:lift,axis:[0,0,1],swing:60,phase:20});
    const fore=socket([.6,.9,0],box("gold",[.25,0,0],[.5,.06,.06]),{parent:upper,axis:[0,1,0],swing:-75,frequency:.7});
    const claw=hinges([[1.1,.9,-.05],[1.1,.9,.05]],p=>box("ink",[p[0]+.08,p[1],p[2]],[.16,.03,.03]),{parent:fore,axis:[0,1,0],swing:30,stagger:180});
    const parts=[base,lift,upper,fore,claw];
"#;

#[test]
fn an_arm_inherits_slides_turns_and_copies_in_every_kind_of_motion() {
    let mut g = hall();
    // One set of joints can serve several motions without changing owner.
    edit(
        &mut g,
        &format!(
            "{ARM}
            animate('Servo',parts,[2,0,2],{{solid:false,pose:0,ground:false}});
            animate('Loop',parts,[[-3,0,2],[-3,0,-3]],{{solid:false,count:2,spacing:2.5,ground:false,travel:'shuttle'}});
            servo('Servo',1,.5);"
        ),
    );
    for name in ["Servo", "Loop"] {
        let parents: Vec<_> = run(&g, name).spec.joints.iter().map(|j| j.parent).collect();
        assert_eq!(parents, [None, Some(0), Some(1), Some(2), Some(2)]);
    }
    let rest = poses(run(&g, "Servo"));
    for _ in 0..40 {
        g.tick();
        connected(run(&g, "Servo"));
        connected(run(&g, "Loop"));
    }
    let up = poses(run(&g, "Servo"));
    let hinge = pivot(run(&g, "Servo"), 1);
    let rise = up[1].transform_point3(hinge) - rest[1].transform_point3(hinge);
    assert!(rise.distance(Vec3::Y * 0.5) < 1e-4, "{rise}");
    let r = run(&g, "Loop");
    assert_eq!(r.spec.travel, Travel::Shuttle);
    let copies: Vec<_> = r.frames().map(|(_, f)| f.to).collect();
    let (a, b) = copies.split_at(copies.len() / 2);
    let shift = b[0] * a[0].inverse();
    for (a, b) in a.iter().zip(b) {
        assert!((shift * *a).abs_diff_eq(*b, 1e-3));
    }
}

/// Swept space covers every vertex. A servo's shared stroke stays snug.
#[test]
fn swept_bounds_hold_the_whole_linkage() {
    let fold = "chain([[-1.2,1,0],[-.4,1,0],[.4,1,0],[1.2,1,0]],to=>box('glass',[to[0]/2,0,0],[.8,1.9,.04]),MOTION)";
    // Slack in metres past the furthest vertex actually reached.
    let cases = [
        ("pose:0,yaw:35", "{axis:[0,1,0],fold:80}", 0.05),
        (
            "pose:0",
            "i=>({axis:[0,1,0],swing:[80,-160,160][i],during:[i/3,(i+1)/3]})",
            0.05,
        ),
        // The unlinked root still bounds its turn and its growth separately.
        ("pose:0", "{axis:[0,0,1],swing:50,stowed:.4}", 0.4),
        (
            "yaw:20",
            "{axis:[0,1,0],swing:35,stagger:70,frequency:1.3}",
            2.,
        ),
        ("pose:0", "i=>({axis:[0,1,0],spin:i?90:0,swing:i?0:40})", 2.),
        ("", "{axis:[1,1,0],swing:20,pulse:.1,stagger:50}", 2.),
    ];
    for (options, motion, slack) in cases {
        let mut g = hall();
        edit(
            &mut g,
            &format!(
                "animate('Bound',{},[0,0,0],{{solid:false,ground:false,face:false,{options}}})",
                fold.replace("MOTION", motion)
            ),
        );
        let spec = g.fleet.find("Bound").unwrap().spec.clone();
        let model = Assembly::build(&spec, 1, Detail::Near).unwrap();
        let (lo, hi) = model.swept_bounds(&spec);
        let mut seen = [Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY)];
        let yaw = Mat4::from_rotation_y(spec.yaw.to_radians());
        for k in 0..=700 {
            let t = k as f32 / 100.;
            let pose = spec.pose.map(|_| k as f32 / 700.);
            for m in &model.meshes {
                let i = m.joint.unwrap();
                let at = yaw * matrix(&spec.joints, i, &|j| spec.joints[j].matrix(t, 0., pose));
                for v in m.model.parts.iter().flat_map(|p| &p.vertices) {
                    let p = at.transform_point3(v.position.into());
                    seen = [seen[0].min(p), seen[1].max(p)];
                    assert!(
                        p.cmpge(lo - 1e-4).all() && p.cmple(hi + 1e-4).all(),
                        "{motion} at {k}: {p} outside {lo} {hi}"
                    );
                }
            }
        }
        let extra = (seen[0] - lo).max(hi - seen[1]).max_element();
        assert!(
            extra < slack,
            "{motion}: {extra} m of slack, {seen:?} in {lo} {hi}"
        );
    }
}

#[test]
fn a_solid_linkage_reserves_its_fold_and_not_a_full_circle() {
    let mut g = hall();
    edit(&mut g, FOLDING);
    let spec = run(&g, "Partition").spec.clone();
    let blocks = g.other_mounts(std::slice::from_ref(&spec), &[]).unwrap();
    let hits = |p: Vec2| blocks.iter().any(|b| b.hits(p, 0., 0.1));
    // Pleats stand on one side of the track. Independent hinges would need
    // the full length of the run on both.
    assert!(hits(vec2(1.75, 1.4 - 0.5)));
    assert!(!hits(vec2(1.75, 1.4 - 0.85)) && !hits(vec2(1.75, 1.4 + 0.3)));
}

#[test]
fn furniture_and_a_folding_screen_respect_one_anothers_strokes_in_both_orders() {
    let obstacle = "animate('Pedestal',box('wood',[0,.55,0],[.28,1.1,.26]),[1.75,0,.9])";
    let screen = "animate('Screen',chain([[-1.2,1,0],[-.6,1,0],[0,1,0],[.6,1,0],[1.2,1,0]],to=>box('wood',[to[0]/2,0,0],[.57,2,.04]),{axis:[0,1,0],fold:80,solid:true}),[2.6,0,1.4],{solid:true,pose:0})";
    for (first, second, name) in [
        (FOLDING, obstacle, "Partition"),
        (obstacle, screen, "Screen"),
    ] {
        let mut g = hall();
        edit(&mut g, first);
        let (receipt, _) = g.execute_rule(second, 1, Some("Build a display")).unwrap();
        assert!(receipt.contains("shifted"), "{receipt}");
        let at = run(&g, "Pedestal").path.sample(0.).p.xz();
        let blocks = g
            .other_mounts(std::slice::from_ref(&run(&g, name).spec), &[])
            .unwrap();
        assert!(!blocks.iter().any(|b| b.hits(at, 0., 0.13)), "{receipt}");
    }
}

#[test]
fn broken_or_runaway_links_are_refused_without_touching_the_room() {
    let mut g = hall();
    edit(&mut g, FOLDING);
    let before = g.mood.clone();
    let at = poses(run(&g, "Partition"));
    let part = "box('metal',[0,0,0],[.2,.2,.2])";
    let raw = |a: &str, b: &str| {
        format!(
            "animate('Bad',[joint({part},{{{a}}}),joint({part},{{{b}}})],[0,1,0],{{solid:false,pose:0}})"
        )
    };
    let cases = [
        // Itself, a loop, a later joint and one that is not there.
        (raw("parent:0", ""), "earlier joint"),
        (raw("parent:1", "parent:0"), "earlier joint"),
        (raw("", "parent:1"), "earlier joint"),
        (raw("", "parent:7"), "earlier joint"),
        (raw("", "parent:-1"), ""),
        (raw("", "parent:.5"), ""),
        (
            raw("", &format!("parent:joint({part})")),
            "same parts array",
        ),
        (
            format!(
                "const a=joint({part}),b=joint({part},{{parent:a}});animate('Bad',[b,a],[0,1,0],{{pose:0}})"
            ),
            "same parts array",
        ),
        (raw("stowed:.1", "parent:0,stowed:.1"), "multiply"),
        (raw("pulse:.5", "parent:0,pulse:.5"), "multiply"),
        (raw("flex:.2,solid:false", "parent:0"), "flexing"),
        (
            format!(
                "animate('Bad',chain([0,1,2,3].map(x=>[x,1,0]),()=>{part},{{slide:[6,0,0]}}),[0,1,0],{{pose:0}})"
            ),
            "16 m",
        ),
        (
            format!(
                "animate('Bad',chain([[0,1,0],[1,1,0]],()=>{part},{{fold:120}}),[0,1,0],{{pose:0}})"
            ),
            "fold",
        ),
        (
            format!("animate('Bad',chain([[0,1,0]],()=>{part}),[0,1,0],{{pose:0}})"),
            "hinge points",
        ),
    ];
    let invalid = [
        "null",
        "[]",
        "()=>null",
        "{stagger:NaN}",
        "{phase:Infinity}",
    ]
    .map(|options| {
        (
            format!(
                "animate('Bad',chain([[0,1,0],[1,1,0]],()=>{part},{options}),[0,1,0],{{pose:0}})"
            ),
            "each link",
        )
    });
    let flexible = "animate('Flexible', [socket([0,1,0], box('wood',[0,0,0],[.2,.2,.2]), {slide:[7,0,0], pulse:.8, solid:false}),socket([4,1,0], box('wood',[.9,0,0],[.1,.1,.1]), {parent:0, flex:2, solid:false})], [0,0,2], {ground:false, solid:false})";
    for (code, reason) in cases
        .into_iter()
        .chain(invalid)
        .chain([(flexible.to_owned(), "16 m")])
    {
        let error = format!("{:#}", g.rule(&code, 0).expect_err(&code));
        assert!(error.contains(reason), "{code}: {error}");
        assert_eq!(g.mood, before);
        same(&poses(run(&g, "Partition")), &at);
    }
}

#[test]
fn links_survive_later_edits_undo_and_a_saved_world() {
    let mut g = hall();
    edit(&mut g, FOLDING);
    let parents = |g: &Game| -> Vec<_> {
        run(g, "Partition")
            .spec
            .joints
            .iter()
            .map(|j| j.parent)
            .collect()
    };
    let chain = [None, Some(0), Some(1), Some(2)];
    assert_eq!(parents(&g), chain);
    let saved = serde_json::to_value(&g.mood.environment.motion).unwrap();
    assert!(saved[0]["joints"][0].get("parent").is_none());
    assert_eq!(saved[0]["joints"][3]["parent"], 2);
    let loaded: Vec<Spec> = serde_json::from_value(saved).unwrap();
    assert_eq!(loaded, g.mood.environment.motion);
    // An unrelated edit keeps the motion on the native side of the boundary.
    edit(&mut g, "servo('Partition',1,.8);w.snow=.1");
    for _ in 0..20 {
        g.tick();
    }
    edit(&mut g, "retime('Partition',{yaw:15})");
    assert_eq!(parents(&g), chain);
    connected(run(&g, "Partition"));
    let part_way = poses(run(&g, "Partition"));
    edit(&mut g, "eraseMotion('Partition')");
    assert!(g.fleet.find("Partition").is_none());
    g.replay_edit(false, true).unwrap();
    assert_eq!(parents(&g), chain);
    same(&poses(run(&g, "Partition")), &part_way);
    for _ in 0..50 {
        g.tick();
        connected(run(&g, "Partition"));
    }
    // A rebuild from data alone reaches the same settled pose.
    let settled = poses(run(&g, "Partition"));
    let fresh = Fleet::build(&g.hotel, &g.mood.environment, g.time(), &Fleet::default()).unwrap();
    same(&poses(fresh.find("Partition").unwrap()), &settled);
}

#[test]
fn the_brief_gives_the_architect_working_examples() {
    let mut g = hall();
    let brief = g.persona(crate::game::Channel::Architect);
    let between = |from: &str, to: &str| {
        let at = brief.find(from).unwrap();
        let end = at + brief[at..].find(to).unwrap() + to.len();
        brief[at..end].to_owned()
    };
    let screen = between("chain([[-1.2", "solid:true})");
    let sequence = between("i=>({axis:[0,1,0],swing:[80", "]})");
    let arm = between("const arm=socket(", "],[2,0,2],{pose:0})");
    let parts =
        "const base=box('metal',[0,.5,0],[.2,1,.2]),parts=box('brass',[.3,0,0],[.6,.1,.1]);";
    let staged = screen.replace("{axis:[0,1,0],fold:80,solid:true}", &sequence);
    assert_ne!(staged, screen);
    edit(
        &mut g,
        &format!(
            "{parts}{arm};
            animate('Together',{screen},[1.5,0,-2],{{pose:0,ground:false}});
            animate('Staged',{staged},[-1.5,0,-2],{{pose:0,ground:false,solid:false}});
            for(const n of ['Arm','Together','Staged'])servo(n,1,.5)"
        ),
    );
    let width = |g: &Game, name: &str| {
        let r = run(g, name);
        let tip = poses(r)[2].transform_point3(vec3(1.2, 1., 0.));
        tip.xz()
            .distance(poses(r)[0].transform_point3(pivot(r, 0)).xz())
    };
    for _ in 0..40 {
        g.tick();
        for name in ["Arm", "Together", "Staged"] {
            connected(run(&g, name));
        }
    }
    assert!(width(&g, "Together") < 1. && width(&g, "Staged") < 1.);
}

#[test]
fn sixteen_joint_stroke_bounds_stay_conservative_and_snug() {
    let cases = [
        (
            "uniform16",
            r#"
                const n=16, span=.25;
                const pts=Array.from({length:n+1},(_,i)=>[(i-n/2)*span,1.0,0]);
                animate('Deep',[
                    box('metal',[0,2.1,0],[n*span+.2,.08,.12]),
                    chain(pts,to=>box('wood',[to[0]/2,0,0],[span-.02,1.8,.04]),{axis:[0,1,0],fold:80,solid:true})
                ],[0,0,1.5],{ground:false,face:false,solid:true,pose:0,yaw:25});
            "#,
            0.15,
        ),
        (
            "staged16",
            r#"
                const n=16, span=.25;
                const pts=Array.from({length:n+1},(_,i)=>[(i-n/2)*span,1.0,0]);
                animate('Deep',
                    chain(pts,to=>box('wood',[to[0]/2,0,0],[span-.02,1.8,.04]),i=>({
                        axis:[0,1,0],swing:i===0?80:(i%2?-160:160),during:[i/n,(i+1)/n],solid:true
                    })),
                [0,0,1.5],{ground:false,face:false,solid:true,pose:0});
            "#,
            0.15,
        ),
        (
            "reversed_and_stowed",
            r#"
                const n=16, span=.15;
                const pts=Array.from({length:n+1},(_,i)=>[(i-n/2)*span,1.0,0]);
                animate('Deep',
                    chain(pts,to=>box('wood',[to[0]/2,0,0],[span-.02,1.6,.04]),i=>({
                        axis:[0,1,0],swing:i===0?60:(i%2?-120:120),
                        slide:[0.05,0,0.03],
                        during:i%2?[(i+5)/(n+4),i/(n+4)]:[i/(n+4),(i+5)/(n+4)],
                        stowed:i===15?0.25:undefined,
                        pulse:i===0?0.1:0,
                        flex:i===15?0.2:0,
                        solid:i<15
                    })),
                [0,0,1.5],{ground:false,face:false,solid:true,pose:0,yaw:35});
            "#,
            0.35,
        ),
        (
            "star16_narrow_windows",
            r#"
                const root = joint(box('metal', [0, 1, 0], [.2, .2, .2]), {
                    pivot: [0, 1, 0], axis: [0, 1, 0], swing: 1
                });
                const arms = Array.from({length: 15}, (_, i) => {
                    const start = i / 16;
                    return joint(box('brass', [2, 1, 0], [4, .08, .08]), {
                        parent: root, pivot: [0, 1, 0], axis: [0, 1, 0],
                        swing: 360, during: [start, start + 0.0101]
                    });
                });
                animate('Deep', [root, ...arms], [0, 0, 1.5], {
                    ground: false, face: false, solid: false, pose: 0, yaw: 15
                });
            "#,
            0.15,
        ),
    ];
    for (label, js, slack) in cases {
        let mut g = hall();
        edit(&mut g, js);
        let spec = run(&g, "Deep").spec.clone();
        let model = Assembly::build(&spec, 1, Detail::Near).unwrap();
        let (all_lo, all_hi) = model.swept_bounds(&spec);
        let per_mesh: Vec<_> = model
            .meshes
            .iter()
            .map(|m| model.swept_meshes(&spec, std::slice::from_ref(m)))
            .collect();
        let mut union_lo = Vec3::splat(f32::INFINITY);
        let mut union_hi = Vec3::splat(f32::NEG_INFINITY);
        for &(a, b) in &per_mesh {
            union_lo = union_lo.min(a);
            union_hi = union_hi.max(b);
        }
        assert!(
            all_lo.abs_diff_eq(union_lo, 1e-5) && all_hi.abs_diff_eq(union_hi, 1e-5),
            "{label}: swept_bounds ({all_lo}, {all_hi}) != union ({union_lo}, {union_hi})"
        );
        let yaw_q = Quat::from_rotation_y(spec.yaw.to_radians());
        for (mi, m) in model.meshes.iter().enumerate() {
            let Some(i) = m.joint else { continue };
            let half = m.half + Vec3::new(0.8, 0., 0.6) * spec.joints[i].flex;
            if let Some((s_lo, s_hi)) = stroke_bounds(&spec, i, m.center, half, yaw_q) {
                let (b_lo, b_hi) = per_mesh[mi];
                assert!(
                    b_lo.abs_diff_eq(s_lo, 1e-5) && b_hi.abs_diff_eq(s_hi, 1e-5),
                    "{label} mesh {mi}: batched ({b_lo}, {b_hi}) != single ({s_lo}, {s_hi})"
                );
            }
        }

        let mut samples: Vec<f32> = (0..=400).map(|k| k as f32 / 400.).collect();
        for j in &spec.joints {
            if let Some([a, b]) = j.during {
                for k in 0..=80 {
                    samples.push(a + (b - a) * (k as f32 / 80.));
                }
            }
        }
        let yaw = Mat4::from_rotation_y(spec.yaw.to_radians());
        let mut seen = [Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY)];
        let mut joint_poses = vec![Mat4::IDENTITY; spec.joints.len()];
        for u in samples {
            super::poses(&spec.joints, &mut joint_poses, |j| {
                spec.joints[j].matrix(0., 0., Some(u))
            });
            for (mi, m) in model.meshes.iter().enumerate() {
                let at = m.joint.map_or(yaw, |i| yaw * joint_poses[i]);
                let (m_lo, m_hi) = per_mesh[mi];
                for v in m.model.parts.iter().flat_map(|p| &p.vertices) {
                    let p = at.transform_point3(v.position.into());
                    seen = [seen[0].min(p), seen[1].max(p)];
                    assert!(
                        p.cmpge(m_lo - 1e-4).all() && p.cmple(m_hi + 1e-4).all(),
                        "{label} mesh {mi} at u={u}: {p} outside {m_lo} {m_hi}"
                    );
                    assert!(
                        p.cmpge(all_lo - 1e-4).all() && p.cmple(all_hi + 1e-4).all(),
                        "{label} all at u={u}: {p} outside {all_lo} {all_hi}"
                    );
                }
            }
        }
        let extra = (seen[0] - all_lo).max(all_hi - seen[1]).max_element();
        assert!(
            extra < slack,
            "{label}: {extra} m of slack, {seen:?} in {all_lo} {all_hi}"
        );
    }
}

#[test]
fn swept_cache_reuses_invariant_motion_and_invalidates_on_kinematic_changes() {
    let mut g = hall();
    edit(&mut g, FOLDING);
    let base_spec = run(&g, "Partition").spec.clone();
    let model = Assembly::build(&base_spec, 1, Detail::Near).unwrap();

    let single = model.swept_meshes(&base_spec, std::slice::from_ref(&model.meshes[3]));
    let full = model.swept_bounds(&base_spec);
    assert_eq!(
        single,
        model.swept_meshes(&base_spec, std::slice::from_ref(&model.meshes[3]))
    );
    assert_eq!(full, model.swept_bounds(&base_spec));

    // Changing only pose target value preserves swept bounds (still posed).
    let mut posed_other = base_spec.clone();
    posed_other.pose = Some(1.);
    assert_eq!(full, model.swept_bounds(&posed_other));

    // Changing spec.spin applies whole-body rotation envelope on top of cached per-mesh bounds.
    let mut spun = base_spec.clone();
    spun.spin = 90.;
    let spun_fresh = Assembly::build(&spun, 1, Detail::Near)
        .unwrap()
        .swept_bounds(&spun);
    assert_eq!(model.swept_bounds(&spun), spun_fresh);
    assert_eq!(model.swept_bounds(&base_spec), full);

    // Changing yaw invalidates cache and matches fresh Assembly.
    let mut turned = base_spec.clone();
    turned.yaw = 42.;
    let turned_fresh = Assembly::build(&turned, 1, Detail::Near)
        .unwrap()
        .swept_bounds(&turned);
    let turned_cached = model.swept_bounds(&turned);
    assert!(
        turned_cached.0.abs_diff_eq(turned_fresh.0, 1e-5)
            && turned_cached.1.abs_diff_eq(turned_fresh.1, 1e-5)
    );
    assert!(!turned_cached.0.abs_diff_eq(full.0, 1e-2));

    // Switching pose Some -> None invalidates cache and matches fresh Assembly.
    let mut unposed = base_spec.clone();
    unposed.pose = None;
    let unposed_fresh = Assembly::build(&unposed, 1, Detail::Near)
        .unwrap()
        .swept_bounds(&unposed);
    assert_eq!(model.swept_bounds(&unposed), unposed_fresh);

    // Mutating joint swing on the same Assembly invalidates cache.
    let mut tighter = base_spec.clone();
    tighter.joints[1].swing = -40.;
    let tighter_fresh = Assembly::build(&tighter, 1, Detail::Near)
        .unwrap()
        .swept_bounds(&tighter);
    assert_eq!(model.swept_bounds(&tighter), tighter_fresh);
}

#[test]
fn linear_poses_match_recursive_matrix_across_copies() {
    let mut g = hall();
    edit(
        &mut g,
        r#"
            const n=16, span=.15;
            const pts=Array.from({length:n+1},(_,i)=>[(i-n/2)*span,1.0,0]);
            animate('Chain',
                chain(pts,to=>box('wood',[to[0]/2,0,0],[span-.02,1.2,.04]),{axis:[0,1,0],swing:45,stagger:25}),
                [[-3,0,2],[3,0,2]],{ground:false,face:false,solid:false,count:4,spacing:0.4,speed:1.0,travel:'shuttle'});
        "#,
    );
    for _ in 0..20 {
        g.tick();
        let r = run(&g, "Chain");
        connected(r);
        let t = r.age.max(0.) as f32;
        let mut linear = vec![Mat4::IDENTITY; r.spec.joints.len()];
        super::poses(&r.spec.joints, &mut linear, |j| {
            r.spec.joints[j].matrix(t, r.rolled, None)
        });
        for (i, &got) in linear.iter().enumerate() {
            let expected = matrix(&r.spec.joints, i, &|j| {
                r.spec.joints[j].matrix(t, r.rolled, None)
            });
            assert!(got.abs_diff_eq(expected, 1e-6), "joint {i}: {got} vs {expected}");
        }
    }
}
