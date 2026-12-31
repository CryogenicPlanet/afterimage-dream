use super::*;
use crate::geometry::Shape;
use glam::{Mat4, Vec3};

const FRAME: &str = "const p=craft('Rack',0,2,[drum('wood',[[.24,0],[.24,.04]]),
    rod('brass',[[-.2,.04,0],[-.2,1.4,0]],.012),rod('brass',[[.2,.04,0],[.2,1.4,0]],.012)]);";

/// Contents are the moving meshes that no design claims.
fn pools(g: &Game) -> Vec<(u64, Mat4, Vec<Vec3>)> {
    let batch = g.view().foreground.clone();
    batch
        .opaque
        .iter()
        .filter(|(k, _)| !batch.designs.contains(k))
        .filter_map(|(k, v)| match k {
            Shape::Moving(id, ..) => Some((*id, v[0].transform, batch.source(*k)?)),
            _ => None,
        })
        .map(|(id, m, asset)| {
            let points = asset.parts.iter().flat_map(|p| &p.vertices);
            let world = points.map(|v| m.transform_point3(v.position.into()));
            (id, m, world.collect())
        })
        .collect()
}
fn top(points: &[Vec3]) -> f32 {
    points.iter().map(|p| p.y).fold(f32::MIN, f32::max)
}

#[test]
fn contents_run_to_the_low_end_of_a_real_servo_and_then_cost_nothing() {
    let mut g = scene(SEED);
    edit(
        &mut g,
        &format!(
            "{FRAME}animate('Vial',[socket([0,1,0],filled('glass','amber',[[.05,-.2],[.05,.2]],
                {{level:.4,smooth:false}}),{{axis:[0,0,1],swing:180}})],[p.x,0,p.z],
                {{mount:p,pose:0,solid:false}})"
        ),
    );
    advance(&mut g, 0.1);
    let first = pools(&g);
    assert_eq!(first.len(), 1);
    let pivot = first[0].1.transform_point3(Vec3::Y).y;
    let level = top(&first[0].2) - pivot;
    assert!((-0.06..-0.02).contains(&level), "{level}");
    edit(&mut g, "servo('Vial',1,.6)");
    advance(&mut g, 0.4);
    let moving = pools(&g);
    assert_ne!(first[0].0, moving[0].0);
    advance(&mut g, 4.);
    let over = pools(&g);
    // The vessel is upside down, and the horizon is back where it was.
    assert!(over[0].1.y_axis.y < -0.99);
    assert!((top(&over[0].2) - pivot - level).abs() < 0.003);
    advance(&mut g, 1.);
    assert_eq!(pools(&g)[0].0, over[0].0, "A still vessel was cut again");
    // An unrelated edit keeps the same contents and buffers.
    edit(
        &mut g,
        "craft('Block',4,2,[box('wood',[0,.2,0],[.4,.4,.4])])",
    );
    assert_eq!(pools(&g)[0].0, over[0].0);
}

#[test]
fn a_waist_passes_grains_after_each_turn_and_bad_vessels_change_nothing() {
    let mut g = scene(SEED);
    let glass = "filled('glass','canvas#D9A760',[[.12,-.3],[.12,-.12],[.012,0],[.12,.12],[.12,.3]],
        {level:.3,drain:4,repose:32})";
    edit(
        &mut g,
        &format!(
            "{FRAME}animate('Timer',[socket([0,1,0],{glass},{{axis:[0,0,1],swing:180}})],
                [p.x,0,p.z],{{mount:p,pose:0,solid:false}});servo('Timer',1,1)"
        ),
    );
    let share = |g: &Game| {
        let (_, m, points) = pools(g).remove(0);
        let pivot = m.transform_point3(Vec3::Y).y;
        (
            top(&points) - pivot,
            points.iter().any(|p| p.y < pivot - 0.2),
        )
    };
    advance(&mut g, 2.);
    let (high, landed) = share(&g);
    assert!(
        high > 0.05 && landed,
        "Half the load should still be above: {high}"
    );
    advance(&mut g, 5.);
    assert!(share(&g).0 < 0.02);
    let before = g.mood.clone();
    for (bad, motion, why) in [
        (
            "filled('glass','amber',[[.1,0],[.1,.2]],{level:1.5})",
            "spin:20",
            "Malformed",
        ),
        (
            "filled('glass','amber',[[.1,.2],[.1,0]])",
            "spin:20",
            "y rising",
        ),
        (
            "filled(null,'amber',[[.1,0],[.1,.2]])",
            "spin:20",
            "same joint",
        ),
        (
            "filled('glass','amber',[[.1,0],[.1,.2]])",
            "flex:.2",
            "rigid joint",
        ),
    ] {
        let rule = format!("animate('Bad',[joint({bad},{{{motion}}})],[2,1,3])");
        let error = format!("{:#}", g.rule(&rule, 0).unwrap_err());
        assert!(error.contains(why), "{bad}: {error}");
        assert!(g.mood == before);
    }
    // The same parts still stand in a room or sit in a hand, at rest.
    edit(
        &mut g,
        "craft('Bottle',4,1.2,filled('glass','amber',[[.1,0],[.1,.3],[.03,.4],[.03,.5]]));
         wield('Phial',filled('glass','amber',[[.02,0],[.02,.14]]),'timeScale(1)')",
    );
}

#[test]
fn retime_count_and_fill_bounds_and_245k_budget_are_enforced() {
    let mut g = scene(SEED);
    // 12 fills at count:1 is at the cap; retime({count:24}) must not bypass it.
    edit(
        &mut g,
        "animate('Vials', Array.from({length:12},(_,i)=>filled('glass','amber',[[.03,0],[.03,.1]],{at:[(i-6)*.08,0,0]})).flat(), [[0,0,0],[4,0,0]], {count:1,spacing:.05})",
    );
    assert_eq!(pools(&g).len(), 12);
    let before = g.mood.clone();
    let err = format!("{:#}", g.rule("retime('Vials', {count: 24})", 0).unwrap_err());
    assert!(
        err.contains("at most 12 filled vessels"),
        "expected 12-vessel cap on retime(count), got: {err}"
    );
    assert!(g.mood == before);
    assert_eq!(pools(&g).len(), 12);

    // Out-of-bounds fills in animate() (direct at, orbit:5, or socket) are rejected.
    for rule in [
        "animate('FarAt', [box('wood',[0,0,0],[.2,.2,.2]), ...filled(null,'amber',[[.05,0],[.05,.2]],{at:[6,0,0]})], [2,1,3])",
        "animate('FarOrbit', [box('wood',[0,0,0],[.2,.2,.2]), {...filled(null,'amber',[[.05,0],[.05,.2]])[0], orbit:5}], [2,1,3])",
        "animate('FarSock', [socket([6,0,0], [box('wood',[-4,0,0],[.2,.2,.2]), ...filled(null,'amber',[[.05,0],[.05,.2]])], {axis:[0,0,1],swing:30})], [2,1,3])",
    ] {
        let err = format!("{:#}", g.rule(rule, 0).unwrap_err());
        assert!(
            err.contains("Filled vessel") && err.contains("extends beyond"),
            "{rule}: {err}"
        );
        assert!(g.mood == before);
    }

    // FILL_TRIANGLES must count toward the 245k per-assembly triangle limit.
    // 7 joints of 18 large ovals = 7 * 18 * 1936 = 243,936 tris (<= 245k);
    // adding 1 fill (+5,000 = 248,936) must trip the 245k limit.
    let mut g_cap = scene(SEED);
    let make_heavy = |with_fill: bool| {
        if with_fill {
            "animate('Heavy', Array.from({length:7},(_,i)=>joint([radial(18,.2,oval('brass',[0,0,0],[.4,.4,.4])), ...(i===0?filled(null,'amber',[[.05,0],[.05,.2]]):[])],{pivot:[0,i*.5,0],spin:10})), [2,1,3])"
        } else {
            "animate('Heavy', Array.from({length:7},(_,i)=>joint([radial(18,.2,oval('brass',[0,0,0],[.4,.4,.4]))],{pivot:[0,i*.5,0],spin:10})), [2,1,3])"
        }
    };
    edit(&mut g_cap, make_heavy(false));
    let before_cap = g_cap.mood.clone();
    let err = format!("{:#}", g_cap.rule(make_heavy(true), 0).unwrap_err());
    assert!(
        err.contains("245k"),
        "expected 245k limit including FILL_TRIANGLES, got: {err}"
    );
    assert!(g_cap.mood == before_cap);
}

#[test]
fn undo_redo_parked_mounts_and_instant_retime_preserve_vessel_state() {
    let mut g = scene(SEED);
    let glass = "filled('glass','canvas#D9A760',[[.12,-.3],[.12,-.12],[.012,0],[.12,.12],[.12,.3]],
        {level:.3,drain:4,repose:32})";
    edit(
        &mut g,
        &format!(
            "{FRAME}animate('Timer',[socket([0,1,0],{glass},{{axis:[0,0,1],swing:180}})],
                [p.x,0,p.z],{{mount:p,pose:0,solid:false}})"
        ),
    );
    advance(&mut g, 0.1);
    let initial = pools(&g);
    let pivot0 = initial[0].1.transform_point3(Vec3::Y).y;
    let initial_top = top(&initial[0].2) - pivot0;
    assert!(initial_top < -0.05, "expected sand settled at bottom: {initial_top}");

    // Flip and drain halfway.
    edit(&mut g, "servo('Timer',1,.5)");
    advance(&mut g, 2.);
    let half = pools(&g);
    let pivot1 = half[0].1.transform_point3(Vec3::Y).y;
    let half_top = top(&half[0].2) - pivot1;
    let half_low = half[0].2.iter().any(|p| p.y < pivot1 - 0.2);
    assert!(half_top > 0.05 && half_low, "expected half-drained sand: {half_top}");

    // Undo the servo flip: sand must return to its pre-flip bottom pose immediately.
    g.replay_edit(false, true).unwrap();
    let undone = pools(&g);
    let undone_pivot = undone[0].1.transform_point3(Vec3::Y).y;
    assert!(
        undone[0].1.y_axis.y > 0.99,
        "expected Timer back upright after undo"
    );
    assert!(
        (top(&undone[0].2) - undone_pivot - initial_top).abs() < 0.01,
        "undo left sand inverted/corrupted: got {} vs {initial_top}",
        top(&undone[0].2) - undone_pivot
    );

    // Redo restores the half-drained state.
    g.replay_edit(true, true).unwrap();
    let redone = pools(&g);
    let redone_pivot = redone[0].1.transform_point3(Vec3::Y).y;
    assert!(redone[0].1.y_axis.y < -0.99);
    assert!(
        (top(&redone[0].2) - redone_pivot - half_top).abs() < 0.01,
        "redo lost half-drained state: got {} vs {half_top}",
        top(&redone[0].2) - redone_pivot
    );

    // removeProp + undoRemoval must preserve parked half-drained sand (not refill it).
    edit(&mut g, "removeProp('Rack',0,2)");
    advance(&mut g, 0.5);
    assert!(pools(&g).is_empty());
    edit(&mut g, "undoRemoval()");
    let unparked = pools(&g);
    let unparked_pivot = unparked[0].1.transform_point3(Vec3::Y).y;
    assert!(
        (top(&unparked[0].2) - unparked_pivot - half_top).abs() < 0.02
            && unparked[0].2.iter().any(|p| p.y < unparked_pivot - 0.2),
        "undoRemoval silently refilled parked vessel: top={}",
        top(&unparked[0].2) - unparked_pivot
    );

    // eraseMotion + undo must preserve half-drained sand even when stroke is finished.
    edit(&mut g, "eraseMotion('Timer')");
    assert!(pools(&g).is_empty());
    g.replay_edit(false, true).unwrap();
    let unerased = pools(&g);
    let unerased_pivot = unerased[0].1.transform_point3(Vec3::Y).y;
    assert!(
        (top(&unerased[0].2) - unerased_pivot - half_top).abs() < 0.02
            && unerased[0].2.iter().any(|p| p.y < unerased_pivot - 0.2),
        "undo of eraseMotion silently refilled vessel: top={}",
        top(&unerased[0].2) - unerased_pivot
    );

    // retime({solid: true}) preserves live half-drained pools instead of refilling.
    edit(&mut g, "retime('Timer', {solid: true})");
    let after_solid = pools(&g);
    assert!(
        (top(&after_solid[0].2) - unerased_pivot - half_top).abs() < 0.02,
        "retime(solid) refilled vessel"
    );

    // Instant retime({pose: 0, poseSeconds: 0, rate: 0}) immediately recuts right-side up.
    edit(&mut g, "retime('Timer', {pose: 0, poseSeconds: 0, rate: 0})");
    let snapped = pools(&g);
    let snapped_pivot = snapped[0].1.transform_point3(Vec3::Y).y;
    assert!(snapped[0].1.y_axis.y > 0.99);
    // The upper-bulb sand sits against the waist at the bottom of the upper bulb
    // (below the top cap, not stuck upside-down against the roof).
    assert!(
        top(&snapped[0].2) - snapped_pivot < 0.24,
        "instant retime left sand upside down: {}",
        top(&snapped[0].2) - snapped_pivot
    );

    // moveProp by 0.3 m (< 0.5 m) on a settled liquid vial must resync without
    // injecting an 18 m/s shove or sloshing the liquid.
    let mut g_move = scene(SEED);
    edit(
        &mut g_move,
        &format!(
            "{FRAME}animate('Vial',[socket([0,1,0],filled('glass','amber',[[.05,-.2],[.05,.2]],
                {{level:.4,smooth:false}}),{{axis:[0,0,1],swing:180}})],[p.x,0,p.z],
                {{mount:p,pose:0,solid:false}})"
        ),
    );
    advance(&mut g_move, 0.2);
    let before_move_id = pools(&g_move)[0].0;
    edit(&mut g_move, "moveProp('Rack',0,2,.3,2)");
    advance(&mut g_move, 0.15);
    assert_eq!(
        pools(&g_move)[0].0,
        before_move_id,
        "pure translation moveProp caused spurious shove/remesh"
    );

    // retime({count: 2}) on a path motion preserves copy 0's drained state
    // while initializing copy 1 fresh.
    let mut g2 = scene(SEED);
    edit(
        &mut g2,
        &format!(
            "animate('Train',[joint({glass},{{axis:[0,0,1],swing:180,frequency:.08}})],[[0,1,0],[4,1,0]],{{count:1,spacing:.5,speed:0}})"
        ),
    );
    // Swing past horizontal so sand drains partially into the opposite bulb.
    advance(&mut g2, 3.5);
    let before_count = pools(&g2);
    let before_pivot = before_count[0].1.transform_point3(Vec3::ZERO).y;
    let before_top = top(&before_count[0].2) - before_pivot;
    assert!(
        before_top > 0.05 && before_count[0].2.iter().any(|p| p.y < before_pivot - 0.2),
        "before_top={before_top}"
    );
    edit(&mut g2, "retime('Train', {count: 2, rate: 0})");
    let after_count = pools(&g2);
    assert_eq!(after_count.len(), 2);
    let copy0_pivot = after_count[0].1.transform_point3(Vec3::ZERO).y;
    assert!(
        (top(&after_count[0].2) - copy0_pivot - before_top).abs() < 0.01,
        "retime(count:2) refilled copy 0: got {} vs {before_top}",
        top(&after_count[0].2) - copy0_pivot
    );
}

#[test]
fn high_rate_drains_faster_and_lazy_meshing_avoids_unrendered_cuts() {
    let setup = |rate: f32| {
        let mut g = scene(SEED);
        let glass = "filled('glass','canvas#D9A760',[[.12,-.3],[.12,-.12],[.012,0],[.12,.12],[.12,.3]],
            {level:.3,drain:6,repose:0})";
        edit(
            &mut g,
            &format!(
                "{FRAME}animate('Timer',[socket([0,1,0],{glass},{{axis:[0,0,1],swing:180}})],
                    [p.x,0,p.z],{{mount:p,pose:1,rate:{rate},solid:false}})"
            ),
        );
        // Flip to pose 0 instantaneously? Already at pose:1 settled; flip to 0 immediately.
        edit(&mut g, "retime('Timer', {pose: 0, poseSeconds: 0})");
        g
    };
    let mut slow = setup(2.);
    let mut fast = setup(8.);
    let first_id = pools(&fast)[0].0;
    // Repeated draws without simulation reuse the cached mesh ID.
    assert_eq!(pools(&fast)[0].0, first_id);
    advance(&mut slow, 0.4);
    advance(&mut fast, 0.4);
    let after_id = pools(&fast)[0].0;
    assert_ne!(after_id, first_id);
    assert_eq!(pools(&fast)[0].0, after_id);
    let slow_pts = &pools(&slow)[0].2;
    let fast_pts = &pools(&fast)[0].2;
    let slow_pivot = pools(&slow)[0].1.transform_point3(Vec3::Y).y;
    let fast_pivot = pools(&fast)[0].1.transform_point3(Vec3::Y).y;
    // Faster rate (8 vs 2) drains significantly more out of the upper bulb.
    assert!(
        top(fast_pts) - fast_pivot < top(slow_pts) - slow_pivot - 0.03,
        "rate 8 did not drain faster than rate 2: fast={} slow={}",
        top(fast_pts) - fast_pivot,
        top(slow_pts) - slow_pivot
    );
}
