//! A dream can object to an intrusion without immediately hurting the player.
use super::*;
use crate::vigilance::{CHALLENGE, HUNT, WATCH};

fn aisle() -> Game {
    let mut g = scene(613998);
    for p in &mut g.people[NAMES.len()..] {
        p.directed = 30.;
        p.next = 30.;
    }
    let p = &mut g.people[8];
    p.pos = g.camera.p - Vec2::Y * 1.24;
    p.yaw = std::f32::consts::PI;
    p.directed = 0.;
    p.route.clear();
    g
}
fn challenge() -> Game {
    let mut g = aisle();
    g.blood(CHALLENGE);
    advance(&mut g, 2.);
    assert_eq!((g.r.tension, g.hits), (CHALLENGE, 0));
    assert!(!g.hunted());
    let p = &g.people[8];
    assert!(
        p.warning > 0.9 && p.hunter.is_none(),
        "{} {:?} {}",
        p.activity,
        p.pos,
        p.warning
    );
    assert!(heading(p.yaw).dot((g.camera.p - p.pos).normalize()) > 0.95);
    g
}
#[test]
fn a_guest_stops_what_they_were_doing_but_a_wall_hides_the_intruder() {
    let mut g = aisle();
    let far = vec2(0., 10.3);
    assert!(!g.visible(far));
    g.people[9].pos = far;
    g.people[9].directed = 0.;
    g.people[8].notice.unusual = Some(g.time());
    g.blood(WATCH);
    g.tick();
    assert!(!g.unrest.looks(8, g.time()));
    advance(&mut g, 0.93);
    assert!(g.unrest.looks(8, g.time()));
    assert!(g.people[8].attention > 0.8);
    assert!(g.people[8].social < 0.05);
    assert!(!g.unrest.looks(9, g.time()));
    assert!(!g.hunted() && g.people[8].warning == 0.);
    advance(&mut g, 7.);
    assert!(!g.unrest.looks(8, g.time()) && g.pressure_sound().0 < 0.1);
}
#[test]
fn the_first_shove_can_be_heeded() {
    let mut g = challenge();
    g.input.forward = 1.;
    for _ in 0..84 {
        g.tick();
        if g.pressure_sound().1.is_some() {
            break;
        }
    }
    assert!(matches!(g.pressure_sound().1, Some((_, _, false))));
    let at = g.camera.p;
    g.input.forward = 0.;
    g.tick();
    let view = g.player_camera();
    assert_ne!(g.camera.pitch, view.pitch);
    advance(&mut g, 0.4);
    assert!(g.camera.p.y - at.y > 0.54);
    assert!(g.nav.player(g.camera.p, g.feet));
    g.input.forward = -1.;
    advance(&mut g, 0.52);
    assert!(!g.unrest.intercepted(8));
    assert_eq!((g.r.tension, g.hits), (CHALLENGE, 0));
    assert!(!g.hunted());
}
#[test]
fn pressing_back_through_a_warning_makes_the_dream_turn() {
    let mut g = challenge();
    g.input.forward = 1.;
    advance(&mut g, 1.1);
    assert!(!g.hunted());
    advance(&mut g, 1.1);
    assert!(g.hunted());
    assert_eq!(g.r.tension, HUNT);
    assert_eq!(g.hits, 0);
    advance(&mut g, 3.);
    assert!(g.hits > 0);
}
#[test]
fn a_new_command_takes_precedence_over_the_old_warning() {
    let mut g = challenge();
    g.people[8].direct(vec![vec2(1., 5.)], "Looking for a friend", 20.);
    g.tick();
    assert!(!g.unrest.intercepted(8));
    assert_eq!(g.people[8].activity, "Looking for a friend");
    assert!(g.people[8].warning > 0.95);
    advance(&mut g, 0.22);
    assert!((0.35..0.80).contains(&g.people[8].warning));
    advance(&mut g, 0.18);
    assert_eq!(g.people[8].warning, 0.);
    assert_eq!(g.hits, 0);
}
#[test]
fn strike_commits_to_one_direction_and_is_dodgeable() {
    let mut g = aisle();
    g.people[8].pos = g.camera.p - Vec2::Y * 0.84;
    g.people[8].yaw = 0.;
    g.blood(HUNT);
    for (i, p) in g.people.iter_mut().enumerate().skip(9) {
        if p.hunter.is_some() {
            // Leave space on the player's right to dodge.
            p.pos = vec2(-2.5 + (i - 9) as f32 * 0.4, 1.5);
        }
    }
    for _ in 0..104 {
        g.tick();
        if g.people[8].swing < 0. {
            break;
        }
    }
    assert!(g.people[8].swing < 0.);
    let yaw = g.people[8].yaw;
    g.input.right = 1.;
    g.input.sprint = true;
    advance(&mut g, 0.48);
    assert_eq!(
        g.hits, 0,
        "player {:?} at strike {:?}, yaw {}",
        g.camera.p, g.people[8].pos, yaw
    );
    assert!((g.people[8].yaw - yaw).abs() < 0.3);
    assert!(g.people[8].swing > 0.8);
}

#[test]
fn all_witnesses_lost_does_not_renew_the_search_clock() {
    let mut g = scene(SEED);
    g.blood(80);
    g.camera.p = g.nav.nearest(vec2(-19., 10.));
    advance(&mut g, 2.);
    assert_eq!(g.status(), "Searching");
    let hunters: Vec<_> = g
        .people
        .iter()
        .enumerate()
        .filter(|(_, p)| p.hunter.is_some())
        .map(|(i, _)| i)
        .collect();
    for i in hunters {
        g.people[i].hunter = None;
    }
    g.tick();
    assert_eq!(g.status(), "Searching");
    advance(&mut g, 3.6);
    assert!(!g.hunted());
    assert_eq!(g.r.tension, 48);
}

#[test]
fn an_empty_archive_can_finish_a_search() {
    let mut g = scene(SEED);
    g.enable_frame();
    g.automatic = false;
    descend(&mut g, 0);
    descend(&mut g, 2);
    g.blood(HUNT);
    edit(&mut g, "kill('Guest 9');kill('Guest 10')");
    assert!(g.hunted());
    assert!(g.people.iter().all(|p| p.hunter.is_none()));
    advance(&mut g, 5.3);
    assert!(!g.hunted());
    assert_eq!(g.r.tension, 48);
}

#[test]
fn a_refund_releases_surplus_hunters_and_fire_cancels_a_swing() {
    let mut g = scene(SEED);
    edit(&mut g, "kill('Julian')");
    edit(&mut g, "create('dragon',0,1.5)");
    let count = |g: &Game| g.people.iter().filter(|p| p.hunter.is_some()).count();
    assert_eq!(count(&g), 7);
    g.replay_edit(false, true).unwrap();
    assert_eq!(g.r.tension, 80);
    assert_eq!(count(&g), 3);
    let i = g.people.iter().position(|p| p.hunter.is_some()).unwrap();
    edit(
        &mut g,
        &format!("igniteGuest('{}')", crate::life::actor_name(i)),
    );
    g.tick();
    assert!(g.people[i].burning());
    assert!(g.people[i].hunter.is_none() && g.people[i].swing == 0.);
}
