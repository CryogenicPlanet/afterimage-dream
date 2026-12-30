//! Stage an ordinary walk looking into the curl. Leave the controller and
//! local gravity in charge from the first frame, even while the city rises.
use super::*;
use crate::{data::xz, transit::Fleet};

impl Excursion {
    pub(super) fn hinge(
        map: Rc<Vista>,
        site: Site,
        seed: u32,
        time: f32,
        mood: &Mood,
        fleet: &Fleet,
    ) -> Result<Self> {
        let env = &mood.environment;
        let fold = env
            .fold
            .filter(|f| f.angle != 0.)
            .ok_or_else(|| anyhow::anyhow!("Start a fold before visiting the hinge."))?;
        let bend = fold.bend(site, 1.);
        let [x, z, _, _] = bend.bend;
        let axis = vec2(x, z);
        let start = bend.hinge[0];
        // The river is below the deck. Its radius grows by the drop. Bring
        // the turn closer in thick air, and approach a falling edge on foot.
        let haze = (env.sky.haze - 1.).max(0.) + mood.weather().density;
        let water = map
            .terrain(site.center)
            .and_then(|(_, sea)| sea)
            .unwrap_or(-site.drop);
        let distance = if fold.angle < 0. {
            3.
        } else {
            (((fold.radius - water) * 0.84).max(16. + env.landscape.river) - 2. * haze)
                .clamp(14., 36.)
        };
        let mut lanes = Vec::new();
        if x.abs() > 0.92 && env.landscape.river > 0. {
            // Intersect the meandering centreline with parallel cuts across
            // the fold. Aim at the projected river about a third of the way
            // around the arc, where the banks start climbing into the sky.
            let river = |station| {
                let mut p = Vec2::ZERO;
                for _ in 0..3 {
                    p.x = (station - p.y * z) / x;
                    p.y = env.landscape.river_at(seed, site, p.x).0;
                }
                p
            };
            let target = river(start + (1.1 * fold.radius).min(bend.hinge[1]));
            let focus = bend.point(xz(target, water)).xz();
            for shift in [0., 4., -4., 8., -8., 14., 20., 28.] {
                let p = river(start - distance - shift);
                let forward = (focus - p).normalize_or(axis);
                if forward.dot(axis) > 0.9 {
                    lanes.push((p, forward));
                }
            }
        }
        // Across the river a bridge is a better leading line. Ignore spans
        // that face away from the bend, have been removed, or are rotating.
        for lot in &map.parcels {
            if lot.kind != "bridge"
                || lot.range.is_empty()
                || map.instances[lot.range.start].motion[2] != 0.
            {
                continue;
            }
            if let Some(span) = map.span(lot.key, time) {
                let along = span.axis.dot(axis);
                let forward = span.axis * along.signum();
                let p = span.center - forward * (span.length * 0.5 - 1.);
                if along.abs() > 0.92 && (p.dot(axis) - start).abs() < 0.8 * fold.radius {
                    lanes.push((p, forward));
                }
            }
        }
        // Search parallel lanes as well for other bearings, dry landscapes
        // and maps where a sculpt or a landmark has closed the waterway.
        for depth in [distance, 6., -2., 18.] {
            let anchor = axis * (start - depth).clamp(-WALK_LIMIT + 24., WALK_LIMIT - 36.);
            for i in std::iter::once(0).chain((1..=36).flat_map(|i| [i, -i])) {
                lanes.push((anchor + axis.perp() * (i as f32 * 2.2), axis));
            }
        }
        let mut landing = None;
        for (p, forward) in lanes {
            let Some(g) = map.ground(p, time, true) else {
                continue;
            };
            if ((p - site.center).abs() - site.half).max_element() < 3. || fleet.blocked(p, g.floor)
            {
                continue;
            }
            // Probe both shoulders over six seconds of forward motion. Overlap
            // the 46 cm foot probes so a corner cannot slip between samples.
            let clear = |side| {
                let mut prev = g;
                (0..=56).all(|i| {
                    let d = i as f32 * 0.3;
                    let q = p + forward * d + forward.perp() * side;
                    let Some(next) =
                        map.support_below(q, time + d / WALK_SPEED, true, prev.floor + STEP_UP)
                    else {
                        return false;
                    };
                    let clear = (next.floor - prev.floor).abs() <= STEP_UP
                        && next.ceiling >= prev.floor + 1.78
                        && !fleet.blocked(q, next.floor);
                    prev = next;
                    clear
                })
            };
            if !clear(-0.14) || !clear(0.14) {
                continue;
            }
            // Look a little above the horizon, retaining the near ground
            // through the 59-degree lens. Reject a roof or crown in the way.
            let pitch = fold.angle.to_radians().clamp(-1., 1.) * 0.29;
            let camera = Camera {
                p,
                eye: g.floor + 1.63,
                yaw: bearing(-forward),
                pitch,
                roll: 0.,
            };
            let eye = xz(p, camera.eye);
            let ray = xz(forward, pitch.tan()).normalize();
            let range = (start - p.dot(axis)).clamp(26., 36.);
            landing.get_or_insert((camera, g));
            // A cross-river bridge immediately beyond the walk can mask
            // the whole view with its rails as the fold finishes.
            if g.water
                && (17..=30).any(|d| {
                    !map.ground(p + forward * d as f32, time, true)
                        .is_some_and(|g| g.water)
                })
            {
                continue;
            }
            if map.target(eye, ray, time, range).is_none()
                && map.surface_hit(eye, ray, range).is_none()
                && map.foundation_hit(eye, ray).is_none_or(|d| d >= range)
            {
                landing = Some((camera, g));
                break;
            }
        }
        let (camera, ground) = landing.ok_or_else(|| {
            anyhow::anyhow!("No clear walk toward the fold. Try a different azimuth.")
        })?;
        Ok(Self::arrive(map, time, camera, ground, true, Floor::Land))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EAST: &str = "fold({angle:180,azimuth:90,radius:17,seconds:6});roam('hinge')";

    #[test]
    fn walk_into_the_rising_bridge_and_return() {
        for seed in [613998, 1737324, 1737326] {
            let mut game = Game::new(seed).unwrap();
            game.start();
            let inside = game.camera;
            let landscape = game.mood.environment.landscape.clone();
            game.rule(EAST, 0).unwrap();
            let trip = game.excursion.as_ref().unwrap();
            let start = trip.camera;
            assert!(trip.ground.water && !trip.wet());
            assert_eq!(start.eye, trip.ground.floor + 1.63);
            assert_eq!(game.mood.environment.landscape, landscape);
            let bridge = trip
                .surface
                .parcels
                .iter()
                .find(|p| p.kind == "bridge" && p.center.x > 30.)
                .unwrap()
                .center;
            assert!(start.frames(bridge));
            game.input.forward = 1.;
            for _ in 0..360 {
                game.tick();
            }
            let end = game.viewpoint();
            let raised = game.bend().point(bridge);
            assert!(
                raised.y > bridge.y + 10. && end.frames(raised),
                "seed {seed}"
            );
            assert!(end.p.x - start.p.x > 16., "seed {seed}");
            assert!(game.return_inside());
            assert_eq!(game.viewpoint().p, inside.p);
            assert_eq!(game.input.forward, 0.);
        }
    }

    #[test]
    fn hinge_uses_the_new_map_and_bearing() {
        let mut game = Game::new(613998).unwrap();
        game.start();
        assert!(game.rule("roam('hinge')", 0).is_err());
        assert!(game.excursion.is_none());
        game.rule("landscape({river:0});fold({azimuth:-90});roam('hinge')", 0)
            .unwrap();
        let start = game.viewpoint();
        assert!(heading(start.yaw).x > 0.99);
        assert!(
            game.excursion
                .as_ref()
                .unwrap()
                .surface
                .parcels
                .iter()
                .all(|p| p.kind != "bridge")
        );
        game.input.forward = 1.;
        for _ in 0..360 {
            game.tick();
        }
        assert!(start.p.x - game.viewpoint().p.x > 16.);
    }

    #[test]
    fn a_landmark_in_the_same_edit_can_close_the_lane() {
        let mut game = Game::new(613998).unwrap();
        game.start();
        game.rule(EAST, 0).unwrap();
        let start = game.viewpoint();
        let p = start.p - heading(start.yaw) * 6.;
        game.rule(
            &format!(
                "landmark('Pier',{},{},1,[box('stone',[0,1,0],[3,2,3])]);roam('hinge')",
                p.x, p.y
            ),
            0,
        )
        .unwrap();
        let trip = game.excursion.as_ref().unwrap();
        assert!(trip.surface.ground(p, game.time(), true).is_none());
        assert!(start.p.distance(trip.camera.p) > 3.);
    }
}
