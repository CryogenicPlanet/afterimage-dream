//! Demand-driven kinematic Jolt proxies for real character feet and bodies.
//! Only characters present and near active dynamic bodies enter Jolt, on an
//! isolated NPC layer that collides solely with loose props (never walls,
//! floors, the player, or other NPCs).
use super::Dynamics;
use crate::{
    data::{Gesture, heading, xz},
    game::Person,
    native::CharacterProxy,
    wardrobe::{CAST, footing, model_id},
};
use glam::{Mat3, Quat, Vec2, Vec3, Vec3Swizzles, vec3};

/// Exact bind heights (m) of the 16 wardrobe actors from index.json.
const ACTOR_HEIGHTS: [f32; 16] = [
    1.70, 1.83, 1.66, 1.79, 1.73, 1.87, 1.69, 1.77,
    1.64, 1.88, 1.77, 1.82, 1.73, 1.75, 1.67, 1.81,
];

/// Hysteresis radii (m) around dynamic bodies so proxies spawn well before a
/// fast prop can arrive and never thrash at the boundary.
const ACTIVATE_RADIUS: f32 = 3.0;
const DEACTIVATE_RADIUS: f32 = 3.8;

pub(crate) struct CharacterProxies {
    active: [bool; CAST],
    was_fallen: [bool; CAST],
    was_duet: [bool; CAST],
    any_active: bool,
    last_crossings: u32,
    initialized: bool,
}

impl Default for CharacterProxies {
    fn default() -> Self {
        Self {
            active: [false; CAST],
            was_fallen: [false; CAST],
            was_duet: [false; CAST],
            any_active: false,
            last_crossings: 0,
            initialized: false,
        }
    }
}

fn smooth01(x: f32) -> f32 {
    let t = x.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

fn smooth_range(a: f32, b: f32, x: f32) -> f32 {
    smooth01((x - a) / (b - a))
}

/// Analytical head-height drop (m) matching `wardrobe::flinch` when an NPC
/// ducks, braces, defends, folds in grief or kneels. Also how far down on
/// both knees they are, because kneeling carries the body forward.
fn duck_drop(id: usize, p: &Person, now: f32) -> (f32, f32) {
    let burning = p.stasis.map_or(p.burning(), |s| s.burning);
    if burning
        || !matches!(
            p.gesture,
            Gesture::Idle
                | Gesture::Watch
                | Gesture::Applause
                | Gesture::Toast
                | Gesture::Cheers
                | Gesture::Piano
        )
    {
        return (0., 0.);
    }
    let Some(r) = p.reaction.filter(|r| r.look > 0. || p.seated > 0.) else {
        return (0., 0.);
    };
    let seated = p.seated.clamp(0., 1.);
    let gait = p.gait.clamp(0., 1.);
    let kick = smooth01(r.recoil);
    let raw_brace = r.brace.clamp(0., 1.);
    let cover = r.cover.clamp(0., 1.);
    let brace = raw_brace * (1. - 0.81 * gait) * (1. - seated);
    let time = p.stasis.map_or(now, |s| s.time);
    let [lower, down] = <[f32; 2]>::from(r.kneeling(time)).map(|x| x * (1. - smooth01(seated)));
    let grief_fold = if lower > 0. {
        let t = (time - r.kneel).max(0.);
        let buckle = smooth_range(0.63, 1.08, t) - smooth_range(1.1, 1.72, t);
        let breath = (3.8 * t + 0.9 * (1.71 * t).sin()).sin();
        let sob = (0.5 - 0.5 * breath).powi(3);
        lower * (0.32 + 0.64 * buckle + (1. - buckle) * 0.41 * sob)
    } else {
        0.
    };
    let drive = if p.swing < 0. {
        -0.36 * ((-p.swing / 0.30).min(1.) * std::f32::consts::PI).sin()
    } else {
        0.7 * smooth01(p.swing) + 0.30 * p.swing.clamp(0., 1.)
    } * r.guard;
    let pelvis = (((if r.loud { 0.091 } else { 0.039 }) * kick
        + 0.025 * cover
        + 0.145 * grief_fold)
        * (1. - gait)
        * (1. - seated)
        + 0.205 * brace * (1. - 0.55 * kick)
        - 0.075 * brace * drive)
        .max(0.);
    // Forward spine curl (spine_01..03 in flinch.rs) lowers the skull beyond pelvis dip.
    let curl = (0.36 * raw_brace
        + 0.13 * r.run.clamp(0., 1.)
        + cover
            * if r.witnessed {
                0.138 - 0.086 * r.guard.clamp(0., 1.)
            } else {
                0.052
            }
        + 0.34 * grief_fold
        + if r.loud { 0.213 * kick } else { 0. })
    .max(0.);
    let spine =
        0.06 * brace + 0.04 * raw_brace + 0.07 * grief_fold + 0.04 * (curl - 0.36 * raw_brace).max(0.);
    let dip = (pelvis + spine).clamp(0., 0.36);
    // On the knees, bowed over someone. The bride holds herself more upright.
    let floor = ACTOR_HEIGHTS[model_id(id)] * if id == 0 { 0.32 } else { 0.418 };
    let sink = smooth01(down);
    (dip * (1. - 0.9 * sink) + floor * sink, down)
}

fn body_frame(up: Vec3, yaw: f32) -> Quat {
    let y = up.normalize_or(Vec3::Y);
    let ref_right = Quat::from_rotation_y(yaw) * Vec3::X;
    let ref_axis = if ref_right.dot(y).abs() < 0.7 {
        ref_right
    } else {
        Quat::from_rotation_y(yaw) * Vec3::Z
    };
    let x = (ref_axis - y * ref_axis.dot(y))
        .try_normalize()
        .unwrap_or_else(|| y.any_orthonormal_vector());
    let z = x.cross(y).normalize();
    Quat::from_mat3(&Mat3::from_cols(x, y, z)).normalize()
}

fn downed_segments(id: usize, p: &Person, has_runner: bool) -> (Vec3, Vec3, Vec3, f32, f32) {
    let support = p.floor.max(if has_runner { footing(p.pos) } else { 0. });
    if let Some(c) = p.strike_centers() {
        // Extend slightly past c[0] (lower shin) toward the shoes while staying
        // above the floor plane so floor-level dice meet the downed feet cleanly.
        let shin_dir = (c[0] - c[1]).normalize_or_zero();
        let mut a = c[0] + shin_dir * 0.14;
        a.y = a.y.max(support + 0.11);
        return (a, c[2], c[5], 0.16, 0.18);
    }
    let h = ACTOR_HEIGHTS[model_id(id)];
    let base = xz(p.pos, support - 0.44 * p.seated);
    let flat = ((p.collapse - 0.09) / 0.61).clamp(0., 1.);
    let flat = flat * flat * (3. - 2. * flat);
    let back = xz(-heading(p.yaw), 0.);
    let a = base + (Vec3::Y * 0.16).lerp(Vec3::Y * 0.14 + back * (-0.27), flat);
    let b = base + (Vec3::Y * 0.90).lerp(Vec3::Y * 0.15 + back * 0.46, flat);
    let c = base + (Vec3::Y * (h - 0.14)).lerp(Vec3::Y * 0.15 + back * 1.18, flat);
    (a, b, c, 0.17, 0.19)
}

fn anchor_xz(id: usize, p: &Person, has_runner: bool) -> Vec2 {
    if p.collapse > 0.01 || p.strike_centers().is_some() {
        let (a, _, c, _, _) = downed_segments(id, p, has_runner);
        ((a + c) * 0.5).xz()
    } else {
        p.pos
    }
}

fn build_proxy(id: usize, p: &Person, has_runner: bool, now: f32, teleport: bool) -> CharacterProxy {
    if p.collapse > 0.01 || p.strike_centers().is_some() {
        let (a, b, c, r0, r1) = downed_segments(id, p, has_runner);
        let rot = body_frame(c - a, p.yaw);
        let inv = rot.inverse();
        let a_loc = inv * (a - b);
        let c_loc = inv * (c - b);
        return CharacterProxy {
            id: id as i32,
            kind: 1,
            teleport: u8::from(teleport),
            pad: 0,
            pos: b.to_array(),
            rot: rot.to_array(),
            part0: [a_loc.x, a_loc.y, a_loc.z, r0],
            part1: [0., 0., 0., r1],
            part2: [c_loc.x, c_loc.y, c_loc.z, 0.],
        };
    }

    let model = model_id(id);
    let h = ACTOR_HEIGHTS[model];
    let support_lift = if has_runner {
        (footing(p.pos) - p.floor).max(0.)
    } else {
        0.
    };
    let seated = p.seated.clamp(0., 1.);
    let (duck, down) = duck_drop(id, p, now);
    let (part0, part1) = if id == 0 {
        // Bride: flat-bottomed lower cylinder covering both shoes and the inner
        // bridal hem down to the floor, plus a narrower torso/head cylinder.
        let split = support_lift + 0.54;
        let top = (support_lift + h - 0.44 * seated - duck).max(split + 0.25);
        (
            [0.32, 0.0, split, -0.02 + 0.2 * down],
            [0.21, split, top, -0.14 * seated + 0.45 * down],
        )
    } else {
        // Standing/walking/seated cast: flat-bottomed shoe/ankle base shifted
        // forward (+Z) to enclose both heels and toes cleanly at floor level.
        let broad = model % 2 == 1;
        let split = support_lift + 0.30;
        let top = (support_lift + h - 0.44 * seated - duck).max(split + 0.25);
        let r0 = if broad { 0.30 } else { 0.26 };
        let r1 = if broad { 0.23 } else { 0.21 };
        (
            [r0, 0.0, split, 0.08 + 0.05 * seated + 0.12 * down],
            [r1, split, top, -0.14 * seated + 0.55 * down],
        )
    };
    let rot = Quat::from_rotation_y(p.yaw);
    CharacterProxy {
        id: id as i32,
        kind: 0,
        teleport: u8::from(teleport),
        pad: 0,
        pos: [p.pos.x, p.floor, p.pos.y],
        rot: rot.to_array(),
        part0,
        part1,
        part2: [0.; 4],
    }
}

/// Conservative world AABB of a character proxy, used to prevent loose props
/// from exiting a portal directly inside an NPC.
pub(crate) fn world_aabb(id: usize, p: &Person, has_runner: bool, now: f32) -> (Vec3, Vec3) {
    if p.collapse > 0.01 || p.strike_centers().is_some() {
        let (a, b, c, r0, r1) = downed_segments(id, p, has_runner);
        let r = r0.max(r1);
        let lo = a.min(b).min(c) - Vec3::splat(r);
        let hi = a.max(b).max(c) + Vec3::splat(r);
        return (lo, hi);
    }
    let model = model_id(id);
    let h = ACTOR_HEIGHTS[model];
    let support = p.floor.max(if has_runner { footing(p.pos) } else { 0. });
    let seated = p.seated.clamp(0., 1.);
    let r = if id == 0 {
        0.34_f32.max(0.21 + 0.14 * seated)
    } else if model % 2 == 1 {
        0.38 + 0.05 * seated
    } else {
        0.34 + 0.05 * seated
    };
    let (duck, down) = duck_drop(id, p, now);
    let r = r + 0.55 * down;
    let top = (support + h - 0.44 * seated - duck).max(support + 0.55);
    (
        vec3(p.pos.x - r, p.floor, p.pos.y - r),
        vec3(p.pos.x + r, top, p.pos.y + r),
    )
}

impl Dynamics {
    /// Sync only the NPC proxies needed for nearby dynamic bodies and report
    /// whether the player crossed a portal since the previous tick.
    pub(crate) fn sync_characters(
        &mut self,
        people: &[Person; CAST],
        present: &[bool; CAST],
        has_runner: bool,
        player_crossings: u32,
        dt: f32,
        now: f32,
    ) -> bool {
        let was_initialized = self.characters.initialized;
        let player_teleport =
            was_initialized && player_crossings != self.characters.last_crossings;
        self.characters.last_crossings = player_crossings;
        self.characters.initialized = true;

        let mut teleports = [false; CAST];
        for (i, person) in people.iter().enumerate() {
            let is_duet = person.gesture == Gesture::Duet;
            if was_initialized {
                let revived = self.characters.was_fallen[i] && !person.fallen;
                let entered_duet = !self.characters.was_duet[i] && is_duet;
                teleports[i] = revived || entered_duet;
            }
            self.characters.was_fallen[i] = person.fallen;
            self.characters.was_duet[i] = is_duet;
        }

        let mut dynamic_xz = Vec::with_capacity(self.bodies.len() + 6);
        for b in &self.bodies {
            dynamic_xz.push(b.pose.w_axis.truncate().xz());
        }
        for s in &self.stands {
            if !s.upright {
                dynamic_xz.push(s.pose.w_axis.truncate().xz());
                for piece in &s.pieces {
                    dynamic_xz.push(piece.pose.w_axis.truncate().xz());
                }
            }
        }

        if dynamic_xz.is_empty() {
            if self.characters.any_active {
                self.engine.sync_characters(dt, &[]);
                self.characters.active.fill(false);
                self.characters.any_active = false;
            }
            return player_teleport;
        }

        let mut proxies = Vec::new();
        for (i, person) in people.iter().enumerate() {
            if !present[i] {
                self.characters.active[i] = false;
                continue;
            }
            let r = if self.characters.active[i] {
                DEACTIVATE_RADIUS
            } else {
                ACTIVATE_RADIUS
            };
            let r2 = r * r;
            let anchor = anchor_xz(i, person, has_runner);
            let near = dynamic_xz
                .iter()
                .any(|&d| d.distance_squared(anchor) <= r2);
            self.characters.active[i] = near;
            if near {
                proxies.push(build_proxy(i, person, has_runner, now, teleports[i]));
            }
        }

        let now_any = !proxies.is_empty();
        if now_any || self.characters.any_active {
            self.engine.sync_characters(dt, &proxies);
            self.characters.any_active = now_any;
        }
        player_teleport
    }

    #[cfg(test)]
    pub(crate) fn character_proxy_count(&self) -> usize {
        self.engine.character_count()
    }

    #[cfg(test)]
    pub(crate) fn active_character_proxy_count(&self) -> usize {
        self.engine.active_character_count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        data::Resources,
        game::Game,
        wardrobe::{Motion, Performance, Wardrobe},
    };
    use glam::vec2;

    const DIE_PARTS: &str = "[box('stone',[0,0.018,0],[0.036,0.036,0.036],0.003)]";
    const BALL_PARTS: &str = "[oval('brass',[0,0.08,0],[0.16,0.16,0.16])]";

    fn room() -> Game {
        let mut g = Game::new(1737324).unwrap();
        g.start();
        g.automatic = false;
        g.set.present.fill(false);
        g.camera.p = vec2(-8., 8.);
        g.cut_camera();
        g
    }

    fn tick(g: &mut Game, frames: usize) {
        for _ in 0..frames {
            g.tick();
        }
    }

    fn find_body<'a>(g: &'a Game, name: &str) -> &'a crate::dynamics::Loose {
        g.world
            .bodies
            .iter()
            .find(|b| b.prop.name() == name)
            .unwrap_or_else(|| panic!("missing loose body '{name}'"))
    }

    #[test]
    fn thrown_die_collides_with_brides_feet_and_does_not_roll_through() {
        let mut g = room();
        g.set.present[0] = true;
        g.people[0].pos = vec2(0., 3.3);
        g.people[0].yaw = 0.;
        g.people[0].route.clear();
        g.people[0].directed = 60.;

        // Throw two dice toward Mira's feet: one straight on center, one aimed
        // directly at her left shoe (x = +0.16).
        g.rule(
            &format!(
                "const d0=craft('CenterDie',0,4.5,{DIE_PARTS});
                 loose(d0,{{mass:0.08,velocity:[0,0,-3.2],spin:[-15,4,0],friction:0.45,restitution:0.2}});
                 const d1=craft('ShoeDie',0.16,4.5,{DIE_PARTS});
                 loose(d1,{{mass:0.08,velocity:[0,0,-3.2],spin:[-15,-3,0],friction:0.45,restitution:0.2}});"
            ),
            0,
        )
        .unwrap();

        let mut min_z0 = f32::INFINITY;
        let mut min_z1 = f32::INFINITY;
        for _ in 0..90 {
            g.tick();
            min_z0 = min_z0.min(find_body(&g, "CenterDie").pose.w_axis.z);
            min_z1 = min_z1.min(find_body(&g, "ShoeDie").pose.w_axis.z);
        }

        // Mira stands at z = 3.3 with lower skirt/feet radius 0.32 m. Neither die
        // may roll past her feet (z < 3.45).
        assert!(
            min_z0 > 3.55,
            "CenterDie rolled through bride's feet: min_z={min_z0:.3}"
        );
        assert!(
            min_z1 > 3.45,
            "ShoeDie rolled through bride's left shoe: min_z={min_z1:.3}"
        );
        // Also check the dice did not launch to absurd heights.
        assert!(find_body(&g, "CenterDie").pose.w_axis.y < 0.25);
        assert!(find_body(&g, "ShoeDie").pose.w_axis.y < 0.25);
    }

    #[test]
    fn standing_proxies_enclose_real_skinned_shoe_vertices() {
        let dir = Resources::locate().unwrap().wardrobe;
        let cast = Wardrobe::load(&dir).unwrap();
        for id in 0..16_usize {
            let actor = &cast.actors()[id];
            let (verts, elems) = actor.mesh(&dir).unwrap();
            let mut off = 0;
            let shoe_indices = actor
                .parts
                .iter()
                .find_map(|p| {
                    let start = off;
                    off += p.indices;
                    (p.kind == "shoe").then_some(&elems[start..off])
                })
                .unwrap();

            let motion = Motion {
                pos: vec2(0., 3.3),
                yaw: 0.4,
                ..Default::default()
            };
            let pose = cast.sample(id, &motion, 0.5, Performance::default());
            let mut person = Game::new(1737324).unwrap().people.into_iter().nth(id).unwrap();
            person.motion = motion;
            let proxy = build_proxy(id, &person, true, 0.5, false);
            assert_eq!(proxy.kind, 0);
            let inv = Quat::from_array(proxy.rot).inverse();
            let origin = Vec3::from_array(proxy.pos);
            let [r0, y0, y1, z0] = proxy.part0;

            let mut max_overhang = 0_f32;
            for &idx in shoe_indices.iter().step_by(17) {
                let v = &verts[idx as usize];
                let world: Vec3 = v
                    .joints
                    .iter()
                    .zip(v.weights)
                    .map(|(&j, w)| pose.bones[j as usize].transform_point3(v.pos.into()) * w)
                    .sum();
                let local = inv * (world - origin);
                assert!(
                    local.y >= y0 - 0.01 && local.y <= y1 + 0.01,
                    "actor {id} shoe vertex y={:.3} outside [{y0:.3}, {y1:.3}]",
                    local.y
                );
                let radial = vec2(local.x, local.z - z0).length();
                max_overhang = max_overhang.max(radial - r0);
            }
            assert!(
                max_overhang <= 0.025,
                "actor {id} shoe protrudes {max_overhang:.3} m past lower foot proxy"
            );
        }
    }

    #[test]
    fn die_collides_with_npc_shoes_and_walking_npc_nudges_die_calmly() {
        let mut g = room();
        // Julian (actor 1) standing off-runner at (15, 2) facing +Z.
        g.set.present[1] = true;
        g.people[1].pos = vec2(15., 2.0);
        g.people[1].yaw = 0.;
        g.people[1].route.clear();
        g.people[1].directed = 60.;

        // Roll a small die straight into Julian's right shoe (x = 14.84).
        g.rule(
            &format!(
                "const d=craft('GroomDie',14.84,3.1,{DIE_PARTS});
                 loose(d,{{mass:0.08,velocity:[0,0,-3.0],friction:0.45,restitution:0.2}});"
            ),
            0,
        )
        .unwrap();
        let mut min_z = f32::INFINITY;
        for _ in 0..80 {
            g.tick();
            min_z = min_z.min(find_body(&g, "GroomDie").pose.w_axis.z);
        }
        assert!(
            min_z > 2.15,
            "die rolled through groom's shoe: min_z={min_z:.3}"
        );

        // Now place a resting die ahead of a walking NPC and verify calm kick.
        let mut g2 = room();
        g2.set.present[1] = true;
        g2.people[1].pos = vec2(15., 1.2);
        g2.people[1].yaw = 0.;
        g2.people[1].route = vec![vec2(15., 3.2)];
        g2.people[1].directed = 60.;
        g2.rule(
            &format!(
                "const d=craft('PathDie',15,2.0,{DIE_PARTS});
                 loose(d,{{mass:0.08,friction:0.45,restitution:0.15}});"
            ),
            0,
        )
        .unwrap();
        tick(&mut g2, 50);
        let pos = find_body(&g2, "PathDie").pose.w_axis.truncate();
        assert!(
            pos.z > 2.25,
            "walking NPC should nudge die in their path: {pos:?}"
        );
        assert!(
            pos.z < 5.5 && pos.y < 0.5,
            "walking NPC should not launch die wildly: {pos:?}"
        );
    }

    #[test]
    fn player_feet_stop_low_die_and_crouch_lets_overhead_throw_pass() {
        // 1) Standing player feet block a tiny 3.6 cm floor-level die.
        let mut g = room();
        g.camera.p = vec2(15., 2.0);
        g.cut_camera();
        g.rule(
            &format!(
                "const d=craft('FootDie',15.16,3.1,{DIE_PARTS});
                 loose(d,{{mass:0.08,velocity:[0,0,-3.2],friction:0.4,restitution:0.2}});"
            ),
            0,
        )
        .unwrap();
        let mut min_z = f32::INFINITY;
        for _ in 0..80 {
            g.tick();
            min_z = min_z.min(find_body(&g, "FootDie").pose.w_axis.z);
        }
        assert!(
            min_z > 2.15,
            "tiny floor die slipped under standing player's feet: min_z={min_z:.3}"
        );

        // 2) Throw at y=1.45 m hits a standing player, but sails cleanly over
        //    a crouched player (height ≈ 1.20 m).
        let throw_overhead = |crouch: bool| -> f32 {
            let mut g = room();
            g.camera.p = vec2(15., 2.0);
            g.cut_camera();
            g.input.crouch = crouch;
            tick(&mut g, 30);
            if crouch {
                assert!(g.player_height() < 1.25, "expected crouched height");
            }
            g.rule(
                &format!(
                    "w.gravity=0;
                     const b=craft('HeadBall',15,3.2,{BALL_PARTS});
                     styleProp('HeadBall',15,3.2,{{lift:1.38}});
                     loose(b,{{collider:'sphere',mass:0.5,velocity:[0,0,-5.0],linearDamping:0}});"
                ),
                0,
            )
            .unwrap();
            tick(&mut g, 35);
            find_body(&g, "HeadBall").pose.w_axis.z
        };
        let standing_z = throw_overhead(false);
        let crouched_z = throw_overhead(true);
        assert!(
            standing_z > 2.1,
            "standing player should block ball at y=1.46 m: z={standing_z:.3}"
        );
        assert!(
            crouched_z < 1.2,
            "crouched player should let ball at y=1.46 m sail overhead: z={crouched_z:.3}"
        );

        // 3) Crouching in place next to a resting die must not impart vertical kick.
        let mut g3 = room();
        g3.camera.p = vec2(15., 2.0);
        g3.cut_camera();
        g3.rule(
            &format!(
                "const d=craft('NearFoot',15,2.31,{DIE_PARTS});
                 loose(d,{{mass:0.08,friction:0.5}});"
            ),
            0,
        )
        .unwrap();
        tick(&mut g3, 15);
        let before = find_body(&g3, "NearFoot").pose.w_axis.truncate();
        g3.input.crouch = true;
        tick(&mut g3, 30);
        let after = find_body(&g3, "NearFoot").pose.w_axis.truncate();
        assert!(
            after.distance(before) < 0.03,
            "crouching in place should not launch nearby die: before={before:?} after={after:?}"
        );
    }

    #[test]
    fn downed_npc_clears_overhead_space_and_blocks_floor_dice() {
        let mut g = room();
        g.set.present[0] = true;
        g.people[0].pos = vec2(15., 2.0);
        g.people[0].yaw = 0.; // facing +Z, so collapse lies along -Z (z ≈ 2.27 down to 0.82)
        g.people[0].route.clear();
        g.people[0].directed = 60.;

        g.rule("kill('Mira')", 0).unwrap();
        tick(&mut g, 90);
        assert!(!g.alive(0) && g.people[0].collapse >= 0.99);

        // 1) A ball thrown at y = 1.05 m sails straight over the downed bride.
        g.rule(
            &format!(
                "w.gravity=0;
                 const hi=craft('OverDowned',15,3.2,{BALL_PARTS});
                 styleProp('OverDowned',15,3.2,{{lift:0.97}});
                 loose(hi,{{collider:'sphere',mass:0.5,velocity:[0,0,-5.0],linearDamping:0}});"
            ),
            0,
        )
        .unwrap();
        tick(&mut g, 35);
        let hi_z = find_body(&g, "OverDowned").pose.w_axis.z;
        assert!(
            hi_z < 1.0,
            "overhead throw must clear downed NPC instead of hitting ghost standing pillar: z={hi_z:.3}"
        );

        // 2) A floor-level die rolled from the side into her downed torso (z = 1.4)
        //    is stopped by her lying body instead of rolling through her.
        g.rule(
            &format!(
                "w.gravity=1;
                 const lo=craft('SideDie',16.1,1.4,{DIE_PARTS});
                 loose(lo,{{mass:0.08,velocity:[-3.0,0,0],friction:0.4,restitution:0.2}});"
            ),
            0,
        )
        .unwrap();
        let mut min_x = f32::INFINITY;
        for _ in 0..80 {
            g.tick();
            min_x = min_x.min(find_body(&g, "SideDie").pose.w_axis.x);
        }
        assert!(
            min_x > 15.10,
            "floor die rolled through downed NPC's torso: min_x={min_x:.3}"
        );

        // 3) Reviving Mira restores her upright proxy without launching a nearby die.
        let calm_pos = vec2(15., 2.50);
        g.rule(
            &format!(
                "const d=craft('ReviveDie',{},{},{DIE_PARTS});
                 loose(d,{{mass:0.08,friction:0.5}});",
                calm_pos.x, calm_pos.y
            ),
            0,
        )
        .unwrap();
        tick(&mut g, 15);
        let before_revive = find_body(&g, "ReviveDie").pose.w_axis.truncate();
        g.rule("revive('Mira')", 0).unwrap();
        tick(&mut g, 90);
        assert!(g.alive(0) && g.people[0].collapse == 0.);
        let after_revive = find_body(&g, "ReviveDie").pose.w_axis.truncate();
        assert!(
            after_revive.distance(before_revive) < 0.25 && after_revive.y < 0.25,
            "reviving NPC must not launch nearby die: before={before_revive:?} after={after_revive:?}"
        );
        // Once standing again, an overhead throw at y = 1.05 m hits Mira again!
        let mira = g.people[0].pos;
        g.rule(
            &format!(
                "w.gravity=0;
                 const stood=craft('AfterRevive',{},{},{BALL_PARTS});
                 styleProp('AfterRevive',{},{},{{lift:0.97}});
                 loose(stood,{{collider:'sphere',mass:0.5,velocity:[0,0,-5.0],linearDamping:0}});",
                mira.x,
                mira.y + 1.2,
                mira.x,
                mira.y + 1.2
            ),
            0,
        )
        .unwrap();
        tick(&mut g, 35);
        assert!(
            find_body(&g, "AfterRevive").pose.w_axis.z > mira.y,
            "revived standing NPC should block overhead throw again"
        );
    }

    #[test]
    fn ballistic_strike_downed_npc_tracks_real_fall_pose() {
        let mut g = room();
        g.set.present[1] = true;
        g.people[1].pos = vec2(15., 2.0);
        g.people[1].yaw = 0.;
        g.people[1].route.clear();
        g.people[1].directed = 60.;

        g.rule("kill('Julian')", 0).unwrap();
        g.strike_person(1, vec3(0., 0., -1.), vec3(15., 1.2, 2.0), 1.2);
        tick(&mut g, 110);
        let centers = g.people[1].strike_centers().expect("ballistic strike centers");
        let torso = centers[3];

        // Roll a die from the +X side directly toward Julian's actual ballistic torso.
        g.rule(
            &format!(
                "const d=craft('StrikeDie',{},{},{DIE_PARTS});
                 loose(d,{{mass:0.08,velocity:[-3.0,0,0],friction:0.4,restitution:0.2}});",
                torso.x + 1.0,
                torso.z
            ),
            0,
        )
        .unwrap();
        let mut min_x = f32::INFINITY;
        for _ in 0..80 {
            g.tick();
            min_x = min_x.min(find_body(&g, "StrikeDie").pose.w_axis.x);
        }
        assert!(
            min_x > torso.x + 0.08,
            "floor die rolled through ballistic downed NPC torso at {torso:?}: min_x={min_x:.3}"
        );
    }

    #[test]
    fn disappearing_npc_removes_proxy_and_wakes_resting_props() {
        let mut g = room();
        g.set.present[0] = true;
        g.people[0].pos = vec2(15., 2.0);
        g.people[0].yaw = 0.;
        g.people[0].route.clear();
        g.people[0].directed = 60.;

        // Drop a die right onto the bride's head/shoulder so it rests on her proxy,
        // and let it sleep.
        g.rule(
            &format!(
                "const d=craft('TopDie',15,2.0,{DIE_PARTS});
                 styleProp('TopDie',15,2.0,{{lift:1.72}});
                 loose(d,{{mass:0.08,friction:0.9,restitution:0.02}});"
            ),
            0,
        )
        .unwrap();
        tick(&mut g, 120);
        assert_eq!(g.world.character_proxy_count(), 1);
        let resting_y = find_body(&g, "TopDie").pose.w_axis.y;
        assert!(
            resting_y > 1.5,
            "die should rest on top of present NPC before disappearance: y={resting_y:.3}"
        );

        // Make the NPC disappear: proxy is removed immediately and the sleeping
        // die wakes and drops to the floor.
        g.set.present[0] = false;
        tick(&mut g, 1);
        assert_eq!(
            g.world.character_proxy_count(),
            0,
            "disappeared NPC proxy must be cleaned up immediately"
        );
        tick(&mut g, 70);
        let fallen_y = find_body(&g, "TopDie").pose.w_axis.y;
        assert!(
            fallen_y < 0.08,
            "sleeping die must wake and drop when NPC disappears: y={fallen_y:.3}"
        );
    }

    #[test]
    fn teleports_and_sudden_yaw_cuts_never_launch_nearby_props() {
        let mut g = room();
        g.set.present[1] = true;
        g.people[1].pos = vec2(15., 2.0);
        g.people[1].yaw = 0.;
        g.people[1].route.clear();
        g.people[1].directed = 60.;

        g.rule(
            &format!(
                "const d=craft('CalmDie',15,2.38,{DIE_PARTS});
                 loose(d,{{mass:0.08,friction:0.5}});"
            ),
            0,
        )
        .unwrap();
        tick(&mut g, 20);
        let before = find_body(&g, "CalmDie").pose.w_axis.truncate();

        // Sudden 180-degree yaw cut + teleport jump across the room.
        g.people[1].yaw = std::f32::consts::PI;
        tick(&mut g, 2);
        g.people[1].pos = vec2(15., 1.2);
        tick(&mut g, 5);
        let after = find_body(&g, "CalmDie").pose.w_axis.truncate();
        assert!(
            after.distance(before) < 0.08,
            "NPC yaw cut / teleport launched resting die: before={before:?} after={after:?}"
        );

        // Player portal teleport away from a resting die must not launch it either.
        let mut g2 = room();
        g2.camera.p = vec2(15., 2.0);
        g2.cut_camera();
        g2.rule(
            &format!(
                "const d=craft('PlayerDie',15,2.32,{DIE_PARTS});
                 loose(d,{{mass:0.08,friction:0.5}});"
            ),
            0,
        )
        .unwrap();
        tick(&mut g2, 15);
        let p_before = find_body(&g2, "PlayerDie").pose.w_axis.truncate();
        g2.camera.p = vec2(15., 2.20); // even a small 20 cm teleport flagged by crossings
        g2.crossings += 1;
        tick(&mut g2, 5);
        let p_after = find_body(&g2, "PlayerDie").pose.w_axis.truncate();
        assert!(
            p_after.distance(p_before) < 0.08,
            "flagged player teleport launched resting die: before={p_before:?} after={p_after:?}"
        );
    }

    #[test]
    fn proximity_culling_sleep_cost_and_no_npc_npc_response() {
        // 1) In Archive (no default gifts, no loose props), 0 character proxies are created.
        let mut archive = Game::load(1737324, dream_layers::Depth::Archive, None).unwrap();
        archive.start();
        archive.automatic = false;
        tick(&mut archive, 5);
        assert_eq!(
            archive.world.character_proxy_count(),
            0,
            "zero NPC proxies should exist when there are no dynamic bodies"
        );

        // 2) Full 40-person Hotel with one die near Mira only activates nearby NPCs,
        //    and stationary proxies stay inactive (sleeping) in Jolt.
        let mut full = Game::new(1737324).unwrap();
        full.start();
        full.automatic = false;
        for p in &mut full.people {
            p.route.clear();
            p.directed = 60.;
        }
        full.rule(
            &format!(
                "const d=craft('SoloDie',0,3.8,{DIE_PARTS});
                 loose(d,{{mass:0.08}});"
            ),
            0,
        )
        .unwrap();
        // Let idle turning settle before checking sleep state.
        tick(&mut full, 180);
        let count = full.world.character_proxy_count();
        assert!(
            (1..12).contains(&count),
            "proximity culling should create only nearby NPC proxies, got {count} of {CAST}"
        );
        assert_eq!(
            full.world.active_character_proxy_count(),
            0,
            "stationary NPC proxies should sleep in Jolt (zero active kinematic cost)"
        );

        // 3) Overlapping NPC proxies (e.g. close duet pair) produce zero NPC-NPC response
        //    and never disturb NPC movement or raycasts.
        let mira_before = full.people[0].pos;
        let julian_before = full.people[1].pos;
        full.people[1].pos = full.people[0].pos + vec2(0.15, 0.);
        tick(&mut full, 10);
        assert_eq!(full.people[0].pos, mira_before);
        assert_eq!(full.people[1].pos, mira_before + vec2(0.15, 0.));
        let _ = julian_before;
    }

    #[test]
    fn portal_exit_respects_present_npcs_and_crouched_player() {
        let mut g = room();
        g.rule("portal([0,2,0],[15,2,0],{width:2,height:2.8})", 0)
            .unwrap();
        // Park Mira directly at portal B's exit (+Z side at (15, 2.30)).
        g.set.present[0] = true;
        g.people[0].pos = vec2(15., 2.30);
        g.people[0].yaw = 0.;
        g.people[0].route.clear();
        g.people[0].directed = 60.;

        g.rule(
            &format!(
                "const b=craft('PortalDie',0,2.45,{DIE_PARTS});
                 loose(b,{{mass:0.08,velocity:[0,0,-4.0],restitution:0.3}});"
            ),
            0,
        )
        .unwrap();
        for _ in 0..25 {
            g.tick();
            let p = find_body(&g, "PortalDie").pose.w_axis.truncate();
            assert!(
                p.x < 5. && p.z > 1.95,
                "die must not telefrag into NPC blocking portal exit: {p:?}"
            );
        }

        // Now remove Mira and crouch the player at portal B's exit: a high throw
        // at y = 1.55 m should pass cleanly through the portal above the crouched player!
        g.set.present[0] = false;
        g.camera.p = vec2(15., 2.25);
        g.cut_camera();
        g.input.crouch = true;
        tick(&mut g, 30);
        g.rule(
            &format!(
                "w.gravity=0;
                 const hi=craft('CrouchPortal',0,2.5,{BALL_PARTS});
                 styleProp('CrouchPortal',0,2.5,{{lift:1.48}});
                 loose(hi,{{collider:'sphere',mass:0.5,velocity:[0,0,-4.5],linearDamping:0}});"
            ),
            0,
        )
        .unwrap();
        tick(&mut g, 25);
        let p = find_body(&g, "CrouchPortal").pose.w_axis.truncate();
        assert!(
            p.x > 12.,
            "high portal throw should clear crouched player at exit: {p:?}"
        );
    }

    #[test]
    fn seated_npc_lowers_head_clearance_while_blocking_floor_dice() {
        let mut g = room();
        g.set.present[3] = true;
        g.people[3].pos = vec2(15., 2.0);
        g.people[3].yaw = 0.;
        g.people[3].seated = 1.0;
        g.people[3].route.clear();
        g.people[3].directed = 60.;
        // Hold seated posture during the test (freeze in stasis so move_people keeps seated=1).
        g.rule("stasis('Nico',true)", 0).unwrap();

        // Seated Nico (height 1.79 - 0.44 = 1.35 m): a throw at y = 1.60 m sails
        // cleanly over his seated head while a die at his feet still hits his shoes.
        g.rule(
            &format!(
                "w.gravity=0;
                 const hi=craft('OverSeated',15,3.2,{BALL_PARTS});
                 styleProp('OverSeated',15,3.2,{{lift:1.52}});
                 loose(hi,{{collider:'sphere',mass:0.5,velocity:[0,0,-5.0],linearDamping:0}});
                 const lo=craft('SeatedFoot',15,3.1,{DIE_PARTS});
                 loose(lo,{{mass:0.08,velocity:[0,0,-3.2],linearDamping:0}});"
            ),
            0,
        )
        .unwrap();
        let mut lo_min_z = f32::INFINITY;
        for _ in 0..40 {
            g.tick();
            lo_min_z = lo_min_z.min(find_body(&g, "SeatedFoot").pose.w_axis.z);
        }
        let hi_z = find_body(&g, "OverSeated").pose.w_axis.z;
        assert!(
            hi_z < 1.0,
            "overhead throw at y=1.60 m should clear seated NPC: z={hi_z:.3}"
        );
        assert!(
            lo_min_z > 2.20,
            "floor die should collide with seated NPC's shoes: min_z={lo_min_z:.3}"
        );
    }

    #[test]
    fn ducking_npc_tracks_skinned_head_and_clears_overhead_throw_and_portal_exit() {
        // 1) Verify analytical duck_drop closely matches actual skinned head drop
        //    across all 16 actors for bracing witnesses, braced pursuers, and
        //    grieving partners.
        let dir = Resources::locate().unwrap().wardrobe;
        let cast = Wardrobe::load(&dir).unwrap();
        let mut people = Game::new(1737324).unwrap().people;
        let make_reaction = |init: fn(&mut crate::reaction::Reaction)| {
            let mut r = crate::reaction::Reaction::default();
            init(&mut r);
            r
        };
        let witness_brace = make_reaction(|r| {
            r.loud = true;
            r.witnessed = true;
            r.brace = 0.95;
            r.cover = 0.95;
            r.look = 1.0;
            r.start = 0.0;
        });
        let pursuer_guard = make_reaction(|r| {
            r.guard = 1.0;
            r.brace = 0.36;
            r.cover = 0.91;
            r.look = 1.0;
            r.start = 0.0;
        });
        let grieving_partner = make_reaction(|r| {
            r.partner = true;
            r.witnessed = true;
            r.cover = 0.95;
            r.look = 1.0;
            r.start = 0.0;
        });
        let scenarios: [(&str, crate::reaction::Reaction, f32); 4] = [
            ("witness_brace", witness_brace, 1.5),
            ("pursuer_guard", pursuer_guard, 1.5),
            ("grieving_partner", grieving_partner, 1.0),
            ("kneeling_partner", grieving_partner, 2.5),
        ];
        for (label, reaction, now) in scenarios {
            for (id, person) in people.iter_mut().enumerate().take(16) {
                let joints = &cast.actors()[model_id(id)].joints;
                let stand_motion = Motion {
                    pos: vec2(15., 2.0),
                    yaw: 0.,
                    ..Default::default()
                };
                let duck_motion = Motion {
                    reaction: Some(reaction),
                    ..stand_motion
                };
                let stand_pose = cast.sample(id, &stand_motion, now, Performance::default());
                let duck_pose = cast.sample(id, &duck_motion, now, Performance::default());
                let actual_drop = stand_pose.bones[26].transform_point3(joints[26]).y
                    - duck_pose.bones[26].transform_point3(joints[26]).y;
                person.motion = duck_motion;
                let (model_drop, _) = duck_drop(id, person, now);
                assert!(
                    model_drop >= actual_drop - 0.055 && model_drop <= actual_drop + 0.025,
                    "{label} actor {id}: duck_drop={model_drop:.3} vs skinned head drop={actual_drop:.3}"
                );
            }
        }

        // 2) Live Jolt proxy + portal exit clearance for a startled/bracing witness.
        //    Julian (actor 1, height 1.83 m) ducks by ~0.27-0.31 m when bracing
        //    (top ~1.52-1.56 m). A ball at y = 1.71 m (radius 0.08 -> bottom 1.63 m)
        //    hits standing Julian but sails cleanly over ducking Julian.
        let throw_over_julian = |bracing: bool| -> f32 {
            let mut g = room();
            g.set.present[1] = true;
            g.people[1].pos = vec2(15., 2.0);
            g.people[1].yaw = 0.;
            g.people[1].route.clear();
            g.people[1].directed = 60.;
            if bracing {
                let mut r = witness_brace;
                r.start = g.time();
                g.people[1].reaction = Some(r);
                g.rule("stasis('Julian',true)", 0).unwrap();
            }
            g.rule(
                &format!(
                    "w.gravity=0;
                     const b=craft('DuckBall',15,3.2,{BALL_PARTS});
                     styleProp('DuckBall',15,3.2,{{lift:1.63}});
                     loose(b,{{collider:'sphere',mass:0.5,velocity:[0,0,-5.0],linearDamping:0}});"
                ),
                0,
            )
            .unwrap();
            tick(&mut g, 35);
            find_body(&g, "DuckBall").pose.w_axis.z
        };
        let stand_z = throw_over_julian(false);
        let duck_z = throw_over_julian(true);
        assert!(
            stand_z > 2.1,
            "standing Julian should block ball at y=1.71 m: z={stand_z:.3}"
        );
        assert!(
            duck_z < 1.2,
            "ducking/bracing Julian should let ball at y=1.71 m sail overhead: z={duck_z:.3}"
        );

        // 3) Portal exit AABB also drops for a ducking NPC so a high portal throw
        //    clears them when ducking but is blocked when standing.
        let portal_over_julian = |bracing: bool| -> f32 {
            let mut g = room();
            g.rule("portal([0,2,0],[15,2,0],{width:2,height:2.8})", 0)
                .unwrap();
            g.set.present[1] = true;
            g.people[1].pos = vec2(15., 2.25);
            g.people[1].yaw = 0.;
            g.people[1].route.clear();
            g.people[1].directed = 60.;
            if bracing {
                let mut r = witness_brace;
                r.start = g.time();
                g.people[1].reaction = Some(r);
                g.rule("stasis('Julian',true)", 0).unwrap();
            }
            g.rule(
                &format!(
                    "w.gravity=0;
                     const hi=craft('DuckPortal',0,2.5,{BALL_PARTS});
                     styleProp('DuckPortal',0,2.5,{{lift:1.63}});
                     loose(hi,{{collider:'sphere',mass:0.5,velocity:[0,0,-4.5],linearDamping:0}});"
                ),
                0,
            )
            .unwrap();
            tick(&mut g, 25);
            find_body(&g, "DuckPortal").pose.w_axis.x
        };
        let stand_portal_x = portal_over_julian(false);
        let duck_portal_x = portal_over_julian(true);
        assert!(
            stand_portal_x < 5.,
            "standing Julian should block high portal exit at y=1.71 m: x={stand_portal_x:.3}"
        );
        assert!(
            duck_portal_x > 12.,
            "ducking Julian should allow high portal throw at y=1.71 m: x={duck_portal_x:.3}"
        );
    }

    #[test]
    fn small_revive_duet_and_unflagged_step_teleports_never_launch_props() {
        // 1) Revive with small (< 5.5*dt) pos shift while collapse > 0.01 (kind stays 1)
        //    sets teleport=1 via was_fallen transition and keeps nearby die calm.
        let mut g = room();
        g.set.present[0] = true;
        g.people[0].pos = vec2(15., 2.0);
        g.people[0].yaw = 0.;
        g.people[0].route.clear();
        g.people[0].directed = 60.;
        g.rule("kill('Mira')", 0).unwrap();
        tick(&mut g, 90);
        assert!(g.people[0].fallen && g.people[0].collapse >= 0.99);

        // Place a resting die just inside the end of the 8 cm shift (0.8 cm graze,
        // so MoveKinematic at 4.8 m/s would launch it while teleport=1 keeps it calm).
        g.rule(
            &format!(
                "const d=craft('ReviveShiftDie',15.28,1.5,{DIE_PARTS});
                 loose(d,{{mass:0.08,friction:0.5}});"
            ),
            0,
        )
        .unwrap();
        tick(&mut g, 20);
        let before = find_body(&g, "ReviveShiftDie").pose.w_axis.truncate();
        // Simulate revive landing 8 cm sideways (under 5.5*dt = 9.17 cm) directly toward the die.
        g.people[0].pos.x += 0.08;
        g.people[0].fallen = false;
        tick(&mut g, 5);
        let after = find_body(&g, "ReviveShiftDie").pose.w_axis.truncate();
        assert!(
            after.distance(before) < 0.08 && after.y < 0.08,
            "small revive shift while collapsed launched resting die: before={before:?} after={after:?}"
        );

        // Also verify real revive('Mira') when the player occupies Mira's site so landing() offsets her.
        let mut g_obs = room();
        g_obs.set.present[0] = true;
        g_obs.people[0].pos = vec2(15., 2.0);
        g_obs.people[0].yaw = 0.;
        g_obs.people[0].route.clear();
        g_obs.people[0].directed = 60.;
        g_obs.rule("kill('Mira')", 0).unwrap();
        tick(&mut g_obs, 90);
        g_obs.camera.p = vec2(15., 2.0);
        g_obs.cut_camera();
        g_obs.rule(
            &format!(
                "const d=craft('ObsReviveDie',15.25,1.5,{DIE_PARTS});
                 loose(d,{{mass:0.08,friction:0.5}});"
            ),
            0,
        )
        .unwrap();
        tick(&mut g_obs, 20);
        let obs_before = find_body(&g_obs, "ObsReviveDie").pose.w_axis.truncate();
        let old_pos = g_obs.people[0].pos;
        g_obs.rule("revive('Mira')", 0).unwrap();
        assert!(
            g_obs.people[0].pos.distance(old_pos) > 0.05,
            "expected obstructed revive landing() to offset Mira"
        );
        tick(&mut g_obs, 20);
        let obs_after = find_body(&g_obs, "ObsReviveDie").pose.w_axis.truncate();
        assert!(
            obs_after.distance(obs_before) < 0.15 && obs_after.y < 0.15,
            "obstructed revive launched resting die: before={obs_before:?} after={obs_after:?}"
        );

        // 2) Duet entry snap (< 5.5*dt) flags teleport=1 via was_duet transition.
        //    Die at z = 2.46 is grazed by 0.8 cm when Julian's shoe front moves 2.38 -> 2.45.
        let mut g_duet = room();
        g_duet.set.present[1] = true;
        g_duet.people[1].pos = vec2(15., 2.0);
        g_duet.people[1].yaw = 0.;
        g_duet.people[1].route.clear();
        g_duet.people[1].directed = 60.;
        g_duet.rule(
            &format!(
                "const d=craft('DuetDie',15,2.46,{DIE_PARTS});
                 loose(d,{{mass:0.08,friction:0.5}});"
            ),
            0,
        )
        .unwrap();
        tick(&mut g_duet, 20);
        let duet_before = find_body(&g_duet, "DuetDie").pose.w_axis.truncate();
        // Snap Julian 7 cm toward the die as he enters Gesture::Duet (under 5.5*dt = 9.17 cm).
        g_duet.people[1].pos.y += 0.07;
        g_duet.people[1].gesture = Gesture::Duet;
        tick(&mut g_duet, 5);
        let duet_after = find_body(&g_duet, "DuetDie").pose.w_axis.truncate();
        assert!(
            duet_after.distance(duet_before) < 0.08 && duet_after.y < 0.08,
            "Duet entry snap launched resting die: before={duet_before:?} after={duet_after:?}"
        );

        // 3) Unflagged step of 12 cm/tick (7.2 m/s, between new 5.5*dt and old 8.5*dt)
        //    now snaps in JoltBridge instead of launching a resting die.
        //    Die at z = 2.51 is grazed by 0.8 cm when Julian's shoe front jumps 2.38 -> 2.50.
        let mut g_step = room();
        g_step.set.present[1] = true;
        g_step.people[1].pos = vec2(15., 2.0);
        g_step.people[1].yaw = 0.;
        g_step.people[1].route.clear();
        g_step.people[1].directed = 60.;
        g_step.rule(
            &format!(
                "const d=craft('StepDie',15,2.51,{DIE_PARTS});
                 loose(d,{{mass:0.08,friction:0.5}});"
            ),
            0,
        )
        .unwrap();
        tick(&mut g_step, 20);
        let step_before = find_body(&g_step, "StepDie").pose.w_axis.truncate();
        g_step.people[1].pos.y += 0.12;
        tick(&mut g_step, 5);
        let step_after = find_body(&g_step, "StepDie").pose.w_axis.truncate();
        assert!(
            step_after.distance(step_before) < 0.08 && step_after.y < 0.08,
            "unflagged 0.12 m/tick jump should snap under 5.5*dt instead of launching die: before={step_before:?} after={step_after:?}"
        );
    }

    #[test]
    fn sideways_ballistic_fall_avoids_body_frame_singularity() {
        // 1) Sweep sideways fall directions directly through ±ref_right for several yaws.
        for yaw in [0.0_f32, 0.7, -1.2, std::f32::consts::FRAC_PI_2] {
            let ref_right = Quat::from_rotation_y(yaw) * Vec3::X;
            let mut prev = None::<Quat>;
            let mut branch_jumps = 0_usize;
            for step in 0..=90 {
                let theta = (step as f32).to_radians();
                let up = (Vec3::Y * theta.cos() + ref_right * theta.sin()).normalize();
                let q = body_frame(up, yaw);
                assert!(q.is_finite() && (q.length() - 1.).abs() < 1e-4);
                let aligned = (q * Vec3::Y).dot(up);
                assert!(
                    aligned > 0.999,
                    "body_frame Y mismatch at yaw={yaw} step={step}: dot={aligned}"
                );
                if let Some(p) = prev {
                    let ang = 2. * p.dot(q).abs().clamp(0., 1.).acos();
                    if ang > 0.2 {
                        // Branch switch at |dot| == 0.7 is a clean ~pi/2 jump that Jolt snaps.
                        branch_jumps += 1;
                        assert!(
                            ang > 1.2,
                            "unexpected mid-range twist spike {ang:.3} rad at step={step}"
                        );
                    } else {
                        assert!(
                            ang < 0.05,
                            "excessive twist {ang:.4} rad per 1 deg step at step={step}"
                        );
                    }
                }
                prev = Some(q);
            }
            assert!(
                branch_jumps <= 1,
                "expected at most 1 clean branch switch across sideways fall, got {branch_jumps}"
            );
        }

        // 2) Live sideways ballistic strike along +ref_right does not launch a nearby die.
        let mut g = room();
        g.set.present[1] = true;
        g.people[1].pos = vec2(15., 2.0);
        g.people[1].yaw = 0.;
        g.people[1].route.clear();
        g.people[1].directed = 60.;
        g.rule(
            &format!(
                "const d=craft('SideFallDie',15.8,2.55,{DIE_PARTS});
                 loose(d,{{mass:0.08,friction:0.5}});"
            ),
            0,
        )
        .unwrap();
        tick(&mut g, 15);
        g.rule("kill('Julian')", 0).unwrap();
        g.strike_person(1, vec3(1., 0., 0.), vec3(15., 1.2, 2.0), 1.3);
        tick(&mut g, 110);
        let die = find_body(&g, "SideFallDie").pose.w_axis.truncate();
        assert!(
            die.is_finite() && die.y < 0.25 && die.distance(vec3(15.8, 0.018, 2.55)) < 0.5,
            "sideways ballistic fall disturbed nearby die: {die:?}"
        );
    }

    #[test]
    fn seated_world_aabb_encloses_full_proxy_cylinders() {
        let mut people = Game::new(1737324).unwrap().people;
        for (id, p) in people.iter_mut().enumerate().take(16) {
            for seated in [0.0_f32, 0.5, 1.0] {
                for yaw in [0.0_f32, 0.6, std::f32::consts::FRAC_PI_2, std::f32::consts::PI] {
                    p.pos = vec2(15., 2.0);
                    p.yaw = yaw;
                    p.seated = seated;

                    let proxy = build_proxy(id, p, false, 0., false);
                    let (lo, hi) = world_aabb(id, p, false, 0.);
                    let rot = Quat::from_array(proxy.rot);
                    let origin = Vec3::from_array(proxy.pos);
                    for part in [proxy.part0, proxy.part1] {
                        let [r, y0, y1, z_off] = part;
                        let center = origin + rot * vec3(0., 0., z_off);
                        assert!(
                            center.x - r >= lo.x - 1e-5 && center.x + r <= hi.x + 1e-5,
                            "actor {id} seated={seated} yaw={yaw}: X [{:.3}, {:.3}] outside AABB [{:.3}, {:.3}]",
                            center.x - r,
                            center.x + r,
                            lo.x,
                            hi.x
                        );
                        assert!(
                            center.z - r >= lo.z - 1e-5 && center.z + r <= hi.z + 1e-5,
                            "actor {id} seated={seated} yaw={yaw}: Z [{:.3}, {:.3}] outside AABB [{:.3}, {:.3}]",
                            center.z - r,
                            center.z + r,
                            lo.z,
                            hi.z
                        );
                        assert!(
                            origin.y + y0 >= lo.y - 1e-5 && origin.y + y1 <= hi.y + 1e-5,
                            "actor {id} seated={seated} yaw={yaw}: Y [{:.3}, {:.3}] outside AABB [{:.3}, {:.3}]",
                            origin.y + y0,
                            origin.y + y1,
                            lo.y,
                            hi.y
                        );
                    }
                }
            }
        }
    }
}
