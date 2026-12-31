//! People notice what touches them and who comes near them.
use super::*;
use crate::{
    data::{bearing, xz},
    game::DT,
};
use glam::{Vec3, vec3};

const WHO: usize = 9;
/// The middle of a clear stretch of terrace.
const AT: Vec2 = vec2(-14., -14.6);

/// One guest on the open terrace, facing the player.
fn pair(gap: f32) -> Game {
    let mut g = scene(1737324);
    g.automatic = false;
    g.set.present.fill(false);
    g.set.present[WHO] = true;
    g.camera.p = AT + vec2(gap, 0.);
    g.camera.yaw = bearing(g.camera.p - AT);
    g.cut_camera();
    let a = &mut g.people[WHO];
    a.pos = AT;
    a.yaw = std::f32::consts::FRAC_PI_2;
    a.route.clear();
    a.next = 1e6;
    g
}
fn eyes_on(g: &Game, at: Vec3) -> bool {
    let a = &g.people[WHO];
    a.attention > 0.5 && a.look_at.distance(at) < 0.3
}
fn eye(g: &Game) -> Vec3 {
    xz(g.camera.p, g.camera.eye)
}

fn look(g: &mut Game, at: Vec3) {
    let d = at - eye(g);
    g.camera.pitch = (d.y / d.length()).asin();
}

/// Throw a ball of this mass at the guest's chest and follow the first hit.
fn throw(mass: f32) -> (Game, usize) {
    let mut g = pair(4.);
    edit(
        &mut g,
        &format!(
            "loose(craft('Bowling ball',-10.9,-14.6,[oval('glass#33cca0',[0,0.11,0],[0.22,0.22,0.22])]),
             {{mass:{mass},collider:'sphere'}})"
        ),
    );
    look(&mut g, vec3(-10.9, 0.11, -14.6));
    assert!(g.operate(), "nothing to pick up");
    let chest = xz(g.people[WHO].pos, 1.35);
    look(&mut g, chest);
    advance(&mut g, 0.8);
    g.press_trigger();
    assert!(!g.carrying());
    for tick in 0..60 {
        g.tick();
        if g.people[WHO].regard_object() {
            return (g, tick);
        }
    }
    panic!("missed");
}

#[test]
fn a_heavy_ball_staggers_whoever_it_hits_and_they_look_for_the_thrower() {
    let (mut g, _) = throw(6.);
    let from = g.people[WHO].pos;
    let tension = g.r.tension;
    let ball = g.world.bodies.last().unwrap().id;
    let (mut saw_ball, mut saw_player, mut recoil) = (false, false, 0_f32);
    for tick in 0..150 {
        g.tick();
        let at = g
            .world
            .bodies
            .iter()
            .find(|b| b.id == ball)
            .unwrap()
            .center();
        saw_ball |= tick < 70 && g.people[WHO].look_at.distance(at) < 0.3;
        saw_player |= tick > 50 && eyes_on(&g, eye(&g));
        recoil = recoil.max(g.people[WHO].reaction.map_or(0., |r| r.recoil));
    }
    let moved = g.people[WHO].pos - from;
    assert!(moved.x < -0.2, "stood there like a post: {moved}");
    assert!(recoil > 0.5 && saw_ball && saw_player, "{recoil}");
    assert!(g.latest.contains("Bowling ball hits"), "{}", g.latest);
    assert!(g.alive(WHO) && g.r.tension >= tension);
}

#[test]
fn a_light_knock_only_draws_the_eyes() {
    let (mut g, _) = throw(0.35);
    let from = g.people[WHO].pos;
    advance(&mut g, 0.6);
    assert!(g.people[WHO].attention > 0.5);
    assert!(g.people[WHO].reaction.is_none());
    assert!(g.people[WHO].pos.distance(from) < 0.01);
}

#[test]
fn someone_you_walk_up_to_meets_your_eyes_nods_and_looks_away_again() {
    let mut g = pair(3.4);
    advance(&mut g, 1.);
    assert!(!eyes_on(&g, eye(&g)), "stared across the terrace");
    g.input.forward = 1.;
    advance(&mut g, 0.6);
    g.input.forward = 0.;
    advance(&mut g, 0.35);
    assert!(g.camera.p.distance(g.people[WHO].pos) < 2.2);
    assert!(eyes_on(&g, eye(&g)), "looked past the player");
    let (mut nod, mut looks, mut held, mut was) = (0_f32, 1, 0., true);
    for _ in 0..(12. / DT) as usize {
        g.tick();
        let now = eyes_on(&g, eye(&g));
        nod = nod.max(g.people[WHO].nod);
        looks += usize::from(now && !was);
        held += f32::from(u8::from(now)) * DT;
        was = now;
    }
    assert!(nod > 0.1, "{nod}");
    assert!(
        (2..=4).contains(&looks) && held < 6.,
        "{looks} looks, {held} s"
    );
}

#[test]
fn a_back_is_no_greeting() {
    let mut g = pair(1.8);
    g.people[WHO].yaw = -std::f32::consts::FRAC_PI_2;
    for _ in 0..180 {
        g.tick();
        assert!(!eyes_on(&g, eye(&g)));
        assert_eq!(g.people[WHO].nod, 0.);
    }
}

#[test]
fn running_at_someone_makes_them_flinch_back() {
    let mut g = pair(6.);
    let from = g.people[WHO].pos;
    g.input.forward = 1.;
    g.input.sprint = true;
    let mut cover = 0_f32;
    for _ in 0..100 {
        g.tick();
        cover = cover.max(g.people[WHO].reaction.map_or(0., |r| r.cover));
    }
    let back = from.x - g.people[WHO].pos.x;
    assert!(cover > 0.4 && back > 0.2, "cover {cover}, back {back}");
}

#[test]
fn nose_to_nose_a_guest_makes_room_once() {
    let mut g = pair(0.8);
    let from = g.people[WHO].pos;
    advance(&mut g, 1.7);
    assert_eq!(g.people[WHO].pos, from, "moved at once");
    advance(&mut g, 0.6);
    assert_eq!(g.people[WHO].activity, "Making room");
    g.people[WHO].next = 1e6;
    advance(&mut g, 1.5);
    let room = g.people[WHO].pos.distance(g.camera.p);
    assert!(room > 1., "{room}");
    let settled = g.people[WHO].pos;
    g.camera.p = settled + vec2(0.8, 0.);
    g.cut_camera();
    advance(&mut g, 4.);
    assert!(
        g.people[WHO].pos.distance(settled) < 0.05,
        "kept retreating"
    );
}

#[test]
fn a_ball_that_rolls_to_rest_beside_a_guest_is_nothing_to_look_at() {
    let mut g = pair(6.);
    edit(
        &mut g,
        "loose(craft('Marble',-12.6,-14.6,[oval('glass#33cca0',[0,0.12,0],[0.2,0.2,0.2])]),
         {mass:0.2,collider:'sphere',velocity:[-1.2,0,0]})",
    );
    for _ in 0..180 {
        g.tick();
        assert!(g.people[WHO].reaction.is_none());
    }
    let ball = g.world.bodies.last().unwrap().center();
    assert!(ball.distance(xz(AT, 0.1)) < 0.9, "{ball}");
}

#[test]
fn dead_and_reviving_guests_do_not_nod_drink_or_carry_stale_regard() {
    let wardrobe = crate::wardrobe::Wardrobe::load(
        &crate::data::Resources::locate().unwrap().wardrobe,
    )
    .unwrap();
    // Guest 12 (id 11) carries a champagne flute when idle and settled.
    let who = 11;
    let mut g = scene(1737324);
    g.automatic = false;
    g.set.present.fill(false);
    g.set.present[who] = true;
    g.people[who].pos = AT;
    g.people[who].yaw = std::f32::consts::FRAC_PI_2;
    g.people[who].route.clear();
    g.people[who].next = 1e6;
    g.camera.p = AT + vec2(3.4, 0.);
    g.camera.yaw = bearing(g.camera.p - AT);
    g.cut_camera();
    // Settle into idle ease, then walk up until they greet and are mid-nod.
    advance(&mut g, 2.5);
    assert!(g.people[who].ease > 0.9);
    g.camera.p = AT + vec2(1.6, 0.);
    g.cut_camera();
    for _ in 0..90 {
        g.tick();
        if g.people[who].nod > 0.05 {
            break;
        }
    }
    assert!(g.people[who].nod > 0.05, "expected active nod before death");

    // Kill mid-nod: nod, ease and held flute must clear immediately and stay clear.
    edit(&mut g, "kill('Guest 12')");
    assert_eq!(g.people[who].nod, 0., "dead guest stayed mid-nod");
    assert_eq!(g.people[who].ease, 0., "dead guest kept idle ease");
    let pose = wardrobe.sample(who, &g.people[who].motion, g.time(), Default::default());
    assert!(pose.held.is_none(), "dead guest still held a flute");

    advance(&mut g, 2.0);
    assert_eq!(g.people[who].nod, 0., "corpse still nodding after collapse");

    // Revive while the player stands beside them: do not greet or nod while
    // still lying on the floor (collapse > 0).
    edit(&mut g, "revive('Guest 12')");
    assert!(g.people[who].collapse > 0.5);
    for _ in 0..30 {
        g.tick();
        assert!(g.people[who].collapse > 0.);
        assert_eq!(g.people[who].nod, 0., "reviving guest nodded on the floor");
        assert!(
            !g.people[who].regard_object() && g.people[who].attention < 0.1,
            "reviving guest looked at player while still flat on the floor"
        );
    }
}

#[test]
fn regard_ignores_player_across_walls_and_floors_and_drops_removed_targets() {
    // Wall between player and guest within crowding range: guest must not back away or look.
    let mut g = scene(1737324);
    g.automatic = false;
    g.set.present.fill(false);
    g.set.present[0] = true;
    // Solid garage partition spans z = 8.8..9.2 (x in -3..3).
    // Bride clearance is 0.95 (crowded threshold 1.19), 1.05 m across the partition.
    let guest = vec2(0., 8.40);
    g.people[0].pos = guest;
    g.people[0].yaw = 0.;
    g.people[0].route.clear();
    g.people[0].next = 1e6;
    g.camera.p = vec2(0., 9.45);
    g.camera.yaw = 0.;
    g.cut_camera();
    assert!(g.nav.clear(guest) && g.nav.player(g.camera.p, g.feet));
    assert!(g.camera.p.distance(guest) < crate::game::clearance(0) + 0.24);
    assert!(!g.sight_of_player(0));
    advance(&mut g, 2.5);
    assert_eq!(g.people[0].pos, guest, "made room through a solid wall");
    assert!(g.people[0].attention < 0.1, "stared through a solid wall");

    // Floating three metres overhead in zero-g must not count as nose-to-nose crowding.
    let mut g = pair(0.75);
    edit(&mut g, "w.gravity=0");
    g.r.tension = 0;
    let from = g.people[WHO].pos;
    g.feet = 3.0;
    g.camera.eye = 4.63;
    g.cut_camera();
    advance(&mut g, 2.5);
    assert_eq!(g.people[WHO].pos, from, "crowded by player 3m overhead");

    // Removing a thrown object drops stale regard and Dynamics::thrown.
    let (mut g, _) = throw(0.35);
    assert!(g.people[WHO].regard_object() && g.world.thrown.is_some());
    edit(&mut g, "clearProps()");
    g.tick();
    assert!(g.world.thrown.is_none(), "thrown handle survived removal");
    assert!(!g.people[WHO].regard_object(), "stared at deleted object");

    // Expired throw clears Dynamics::thrown after BLAME seconds.
    let (mut g, _) = throw(0.35);
    assert!(g.world.thrown.is_some());
    advance(&mut g, 4.2);
    assert!(g.world.thrown.is_none(), "thrown stayed set forever");

    // Undoing a dragon releases guests' dread instead of reacting to empty air.
    let mut g = scene(1737324);
    g.automatic = false;
    edit(&mut g, "create('dragon',0,1.5)");
    advance(&mut g, 0.5);
    let dreaded: Vec<usize> = (0..crate::wardrobe::CAST)
        .filter(|&i| g.people[i].reaction.is_some() && g.people[i].notice.shock.is_some())
        .collect();
    assert!(!dreaded.is_empty());
    g.replay_edit(false, false).unwrap();
    advance(&mut g, 1.0);
    for i in dreaded {
        assert!(
            g.people[i].notice.shock.is_none(),
            "guest {i} stayed shocked by removed dragon"
        );
        assert!(
            g.people[i].reaction.is_none(),
            "guest {i} kept reacting to removed dragon"
        );
    }
}
