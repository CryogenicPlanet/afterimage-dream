//! A stage light can follow a person, live at a point, or travel with a
//! design. Beam geometry is never scenery: it cannot block sight or use.
use crate::{
    data::{Mood, NAMES, Prop, xz},
    equipment::Beam,
    game::Game,
    wardrobe::CAST,
};
use anyhow::{Result, ensure};
use glam::{Mat4, Vec3};
use serde::{Deserialize, Serialize};

/// Both offsets are measured from the target. A follow spot stays upright
/// above a rolling object. A lamp fitted to that object turns with its shell.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Rig {
    from: [f32; 3],
    to: [f32; 3],
    mounted: bool,
    #[serde(default)]
    off: bool,
    beam: Beam,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum Mark {
    Point([f32; 3]),
    Guest(String),
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Cue {
    mark: Mark,
    rig: Rig,
}

fn performer(name: &str) -> Option<usize> {
    NAMES.iter().position(|n| *n == name).or_else(|| {
        let i = name
            .strip_prefix("Guest ")?
            .parse::<usize>()
            .ok()?
            .checked_sub(1)?;
        (NAMES.len()..CAST).contains(&i).then_some(i)
    })
}

impl Rig {
    fn check(&self) -> Result<()> {
        self.beam.check()?;
        let from = Vec3::from_array(self.from);
        let to = Vec3::from_array(self.to);
        ensure!(
            from.length() <= 45. && to.length() <= 45. && from.distance(to) >= 0.08,
            "Aim the light from a separate point at least 8 cm away. Use offsets within 45 m."
        );
        Ok(())
    }
    fn resolve(self, pose: Mat4) -> (Vec3, Vec3, Beam) {
        let from = pose.transform_point3(self.from.into());
        let to = pose.transform_point3(self.to.into());
        (from, to, self.beam)
    }
}

pub(crate) fn changed(before: &Mood, after: &Mood) -> bool {
    let fixture = |p: &Prop| {
        p.spotlight
            .map(|rig| (std::sync::Arc::as_ptr(&p.instance), rig))
    };
    before.spots != after.spots
        || before
            .props
            .iter()
            .filter_map(fixture)
            .ne(after.props.iter().filter_map(fixture))
}

pub(crate) fn validate(w: &Mood) -> Result<()> {
    let attached = w
        .props
        .iter()
        .filter(|p| p.spotlight.is_some_and(|s| !s.off))
        .count();
    ensure!(
        w.spots.len() + attached <= 2,
        "Two stage lights can shine at once. Turn one off with spotlight(target,false) first."
    );
    for rig in w.props.iter().chain(&w.removed).filter_map(|p| p.spotlight) {
        rig.check()?;
    }
    for (i, cue) in w.spots.iter().enumerate() {
        cue.rig.check()?;
        ensure!(
            !cue.rig.off,
            "Only a lamp on an object can stay switched off."
        );
        ensure!(!cue.rig.mounted, "Only a prop can carry a mounted lamp.");
        ensure!(
            !w.spots[..i].iter().any(|c| c.mark == cue.mark),
            "Change the existing light on that target."
        );
        match &cue.mark {
            Mark::Point(at) => {
                ensure!(at.iter().all(|x| x.abs() <= 2048.), "Aim within the dream.")
            }
            Mark::Guest(name) => {
                ensure!(performer(name).is_some(), "Choose a guest in this dream.")
            }
        }
    }
    Ok(())
}

impl Game {
    pub(crate) fn check_spot_cast(&self, w: &Mood) -> Result<()> {
        for cue in &w.spots {
            if let Mark::Guest(name) = &cue.mark {
                ensure!(
                    performer(name).is_some_and(|i| self.set.present[i]),
                    "{name} is not in this dream."
                );
            }
        }
        Ok(())
    }

    fn light_pose(&self, p: &Prop, rig: Rig) -> Mat4 {
        if let Some(body) = self
            .world
            .bodies
            .iter()
            .find(|b| !b.persistent && std::sync::Arc::ptr_eq(&b.prop.instance, &p.instance))
        {
            if rig.mounted {
                return body
                    .custom
                    .as_ref()
                    .map_or(body.pose, |shape| shape.render_transform(body.pose));
            }
            return Mat4::from_translation(body.center());
        }
        if let Some(stand) = self
            .world
            .stands
            .iter()
            .find(|stand| std::sync::Arc::ptr_eq(&stand.prop.instance, &p.instance))
        {
            return if rig.mounted {
                stand.pose
            } else {
                Mat4::from_translation(stand.pose.w_axis.truncate())
            };
        }
        let base = xz(p.at(), 0.);
        let pose = p.finish.matrix(base) * Mat4::from_translation(base);
        if rig.mounted {
            pose
        } else {
            Mat4::from_translation(pose.w_axis.truncate())
        }
    }

    pub(crate) fn scene_lights(&self) -> [Option<(Vec3, Vec3, Beam)>; 2] {
        let fixed = self.mood.spots.iter().filter_map(|cue| {
            let anchor = match &cue.mark {
                Mark::Point(at) => Vec3::from_array(*at),
                Mark::Guest(name) => {
                    let i = performer(name)?;
                    if !self.set.present[i] {
                        return None;
                    }
                    let person = &self.people[i];
                    xz(person.pos, person.floor)
                }
            };
            Some(cue.rig.resolve(Mat4::from_translation(anchor)))
        });
        let carried = self.mood.props.iter().filter_map(|p| {
            let rig = p.spotlight.filter(|rig| !rig.off)?;
            Some(rig.resolve(self.light_pose(p, rig)))
        });
        let mut active = fixed.chain(carried);
        std::array::from_fn(|_| active.next())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game() -> Game {
        let mut g = Game::new(613998).unwrap();
        g.start();
        g
    }

    #[test]
    fn a_light_is_not_a_collider_or_an_edit_to_the_furniture() {
        let mut g = game();
        let original = g.mood.clone();
        let old_solids = g.nav.solids.len();
        g.rule(
            "spotlight([2,0,-3],{color:'#ff8800',from:[1,4,0]});spotlight('the bride')",
            0,
        )
        .unwrap();
        assert_eq!(g.nav.solids.len(), old_solids);
        assert_eq!(original.props, g.mood.props);
        assert!(!g.restage(&original));
        let [Some((a, b, beam)), Some((c, _, _))] = g.scene_lights() else {
            panic!()
        };
        assert_eq!(a, Vec3::new(3., 4., -3.));
        assert_eq!(b, Vec3::new(2., 0., -3.));
        assert_eq!(beam.color, 0xff8800);
        g.people[0].pos.x += 1.25;
        assert!((g.scene_lights()[1].unwrap().0.x - c.x - 1.25).abs() < 0.0001);
        let lit = g.mood.clone();
        g.quick_effect("undo").unwrap().unwrap();
        assert_eq!(g.mood, original);
        g.quick_effect("redo").unwrap().unwrap();
        assert_eq!(g.mood, lit);
        g.rule(
            "spotlight(guest('Mira'),false);spotlight([2,0,-3],false)",
            0,
        )
        .unwrap();
        assert!(g.scene_lights().iter().all(Option::is_none));
    }

    #[test]
    fn a_lamp_survives_move_remove_restore_and_rotation_of_the_correct_object() {
        let mut g = game();
        g.rule("const p=craft('Beacon',0,4,[box('brass',[0,.08,0],[.2,.16,.2])]);spotlight(p,{from:[0,1,0],to:[0,1,-3],mounted:true})",0).unwrap();
        let (from, to, _) = g.scene_lights()[0].unwrap();
        assert_eq!(from, Vec3::new(0., 1., 4.));
        assert_eq!(to, Vec3::new(0., 1., 1.));
        g.rule("styleProp('Beacon',0,4,{yaw:90,lift:.25})", 0)
            .unwrap();
        let (a, b, _) = g.scene_lights()[0].unwrap();
        assert!(a.abs_diff_eq(Vec3::new(0., 1.25, 4.), 1e-5));
        assert!(b.abs_diff_eq(Vec3::new(-3., 1.25, 4.), 1e-5), "{b:?}");
        g.rule("removeProp('Beacon',0,4)", 0).unwrap();
        assert!(g.scene_lights()[0].is_none());
        g.rule("undoRemoval()", 0).unwrap();
        assert_eq!(g.scene_lights()[0].unwrap().0, a);
    }

    #[test]
    fn switching_a_follow_spot_does_not_restart_a_rolling_body() {
        let mut g = game();
        g.rule("const p=craft('Lime',0,4,[oval('glass',[0,.09,0],[.18,.18,.18])]);loose(p,{velocity:[1,0,0],collider:'sphere'});spotlight(p)",0).unwrap();
        let body = |g: &Game| {
            g.world
                .bodies
                .iter()
                .find(|b| b.prop.name() == "Lime")
                .unwrap()
                .id
        };
        let id = body(&g);
        let start = g.scene_lights()[0].unwrap().1;
        for _ in 0..18 {
            g.tick()
        }
        let moved = g.scene_lights()[0].unwrap().1;
        assert!(moved.x - start.x > 0.10);
        g.rule("spotlight(nearestProp('Lime',0,4),{power:3})", 0)
            .unwrap();
        assert_eq!(body(&g), id);
        assert_eq!(g.scene_lights()[0].unwrap().1, moved);
        g.rule("spotlight(nearestProp('Lime',0,4),false)", 0)
            .unwrap();
        assert_eq!(body(&g), id);
        assert!(g.scene_lights()[0].is_none());
    }

    #[test]
    fn precise_point_edits_preserve_optics_and_survive_photographs() {
        let mut g = game();
        g.rule(
            "spotlight([1/3,.1+.2,-1/7],{color:'#ff6688',angle:22,from:[1,3,2]})",
            0,
        )
        .unwrap();
        let initial = g.scene_lights()[0].unwrap();
        g.rule("spotlight([1/3,.1+.2,-1/7],{power:1.6})", 0)
            .unwrap();
        assert_eq!(g.mood.spots.len(), 1);
        let capture = g.view().freeze();
        let (from, to, lens) = capture.shafts[0].unwrap();
        assert_eq!((from, to), (initial.0, initial.1));
        assert_eq!(
            lens,
            Beam {
                power: 1.6,
                ..initial.2
            }
        );
        g.rule("spotlight([1/3,.1+.2,-1/7],false)", 0).unwrap();
        assert!(g.scene_lights()[0].is_none());
        assert!(capture.shafts[0].is_some());
    }

    #[test]
    fn mounted_light_turns_with_a_box_or_a_falling_stand() {
        let mut g = game();
        g.rule("create('gift',0,4);create('candelabra',2,4);for(const p of w.props.slice(-2))spotlight(p,{mounted:true,from:[0,1,0],to:[0,1,3]})",0).unwrap();
        let turn = Mat4::from_rotation_y(std::f32::consts::FRAC_PI_2);
        let body = g
            .world
            .bodies
            .iter_mut()
            .find(|b| !b.persistent && b.prop.asset == "gift")
            .unwrap();
        body.pose = Mat4::from_translation(Vec3::new(1., 1., 4.)) * turn;
        let stand = g
            .world
            .stands
            .iter_mut()
            .find(|s| (s.prop.x - 2.).abs() < 0.01)
            .unwrap();
        stand.pose = Mat4::from_translation(Vec3::new(2., 0., 4.)) * turn;
        let lights = g.scene_lights();
        for (light, base) in lights
            .into_iter()
            .zip([Vec3::new(1., 1., 4.), Vec3::new(2., 0., 4.)])
        {
            let (origin, target, _) = light.unwrap();
            assert!(origin.distance(base + Vec3::Y) < 0.01);
            assert!(target.distance(origin + Vec3::X * 3.) < 0.01);
        }
    }

    #[test]
    fn invalid_or_excess_lighting_does_not_replace_the_active_pair() {
        let mut g = game();
        g.rule("spotlight('Mira');spotlight([0,0,1])", 0).unwrap();
        let old = g.mood.clone();
        for s in [
            "spotlight([1,0,1])",
            "spotlight('Mira',{color:0})",
            "spotlight('Mira',{range:90})",
            "spotlight('Mira',{from:[0,0,0],to:[0,0,0]})",
            "spotlight('Mira',{mounted:true})",
            "spotlight('Mira',{foo:1})",
            "w.spots[0].rig.beam.angle=-1",
            "spotlight('Mira',{to:[0,NaN,0]})",
        ] {
            assert!(g.rule(s, 0).is_err(), "{s}");
            assert_eq!(g.mood, old);
        }
    }
}
