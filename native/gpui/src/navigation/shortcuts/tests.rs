use crate::{
    data::xz,
    navigation::{Routes, Solid},
    portal::{Pair, nearest},
};
use glam::{Vec3Swizzles, vec2};

const PAIR: Pair = Pair {
    a: [0., 0., 0.],
    b: [8., 0., 90.],
    width: 2.,
    height: 2.8,
};

fn room(pairs: &[Pair], mut solids: Vec<Solid>) -> Routes {
    solids.extend(pairs.iter().flat_map(Pair::doors).flat_map(|d| d.posts()));
    Routes::linked(solids, &[], None, pairs).unwrap()
}

#[test]
fn both_faces_and_both_ends_survive_mid_stride_replans() {
    let pair = Pair {
        a: [-3.13, 1.4, 33.],
        b: [8.85, 4.4, -161.],
        width: 1.,
        ..PAIR
    };
    let nav = room(&[pair], vec![]);
    for link in pair.links() {
        for sign in [-1., 1.] {
            let p = link.entry.p + link.entry.normal() * (sign * 0.12);
            let q = link.exit.p + link.exit.normal() * (sign * 1.8);
            let mut route = nav.approach(p, q).unwrap();
            assert_eq!(route[0], q);
            assert_eq!(nav.planned_portal(&route), Some(link.entry.p));
            let through = route.pop().unwrap();
            let (_, c) = nearest(&[pair], xz(p, 0.), xz(through, 0.), 0.31, 1.77).unwrap();
            assert!(c.end.xz().abs_diff_eq(*route.last().unwrap(), 1e-5));
            assert_eq!(nav.route(c.end.xz(), q).unwrap(), [q]);
        }
    }
}

#[test]
fn snapped_detour_start_never_walks_back_through_the_exit() {
    for yaw in [0., 15., 45., 90., 121., 177.] {
        let pair = Pair {
            a: [0., 0., yaw],
            ..PAIR
        };
        let nav = room(&[pair], vec![]);
        let d = pair.doors()[0];
        for sign in [-1., 1.] {
            let p = d.p + d.normal() * (sign * 0.00002);
            let q = d.p - d.normal() * (sign * 1.2);
            let route = nav.approach(p, q).unwrap();
            assert_eq!(route[0], q);
            let mut at = p;
            for next in route.into_iter().rev() {
                assert!(nav.straight(at, next), "{yaw} degrees, {at:?} -> {next:?}");
                at = next;
            }
        }
    }
}

#[test]
fn prefers_short_walks_and_rejects_obstructed_landings() {
    let a = vec2(0., 2.);
    let b = vec2(10., 2.);
    let nav = room(&[PAIR], vec![]);
    assert_eq!(nav.route(a, vec2(1., 2.)).unwrap(), [vec2(1., 2.)]);
    assert!(nav.route(a, b).unwrap().len() > 1);
    let blocked = room(&[PAIR], vec![Solid::base(8., 0., 1., 2., 1.)]);
    assert_eq!(blocked.route(a, b).unwrap(), [b]);
}

#[test]
fn two_crossings_connect_three_islands_without_returning() {
    let pairs = [
        Pair {
            a: [-10., 0., 0.],
            b: [-2., 0., 90.],
            ..PAIR
        },
        Pair {
            a: [2., 0., -90.],
            b: [10., 0., 0.],
            ..PAIR
        },
    ];
    let nav = room(
        &pairs,
        vec![
            Solid::base(-5., 0., 0.4, 2., 36.),
            Solid::base(5., 0., 0.4, 2., 36.),
        ],
    );
    let mut p = vec2(-10., 1.);
    let goal = vec2(10., 1.);
    let mut route = nav.approach(p, goal).unwrap();
    let mut crossed = vec![];
    while let Some(&target) = route.last() {
        let expected = nav.planned_portal(&route);
        if let Some((link, hit)) = nearest(&pairs, xz(p, 0.), xz(target, 0.), 0.31, 1.77) {
            assert_eq!(expected, Some(link.entry.p));
            crossed.push(link.entry.p);
            p = hit.end.xz();
        } else {
            assert!(expected.is_none() && nav.straight(p, target));
            p = target;
        }
        route.pop();
    }
    assert_eq!(crossed, [vec2(-10., 0.), vec2(2., 0.)]);
    assert_eq!(p, goal);
}

#[test]
fn sidestep_cannot_snap_to_the_wrong_face() {
    let pair = Pair {
        a: [-7.875, -5.75, 3.75],
        width: 1.5,
        ..PAIR
    };
    let d = pair.doors()[0];
    let nav = room(&[pair], vec![]);
    let from = d.p + d.normal() * 0.00002;
    let goal = d.p - d.normal() * 1.2;
    let route = nav
        .around(from, goal, &[(vec2(18., 12.), 0.7)])
        .or_else(|| nav.route(from, goal))
        .unwrap();
    let mut at = from;
    for p in route.into_iter().rev() {
        assert!(nav.straight(at, p));
        at = p;
    }
    assert_eq!(at, goal);
}
