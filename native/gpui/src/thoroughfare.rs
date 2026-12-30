//! Streets follow live terrain. The right of way includes the footway, with lamps beyond it.
//! The same metre coordinates clear undergrowth and fit the individual stones.
use crate::geometry::{Batch, Paint, Shape, hash};
use crate::railpath::Path;
use bytemuck::{Pod, Zeroable};
use dream_scenery::vista::Vista;
use glam::{Mat4, Vec2, Vec3, Vec3Swizzles, vec3};

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct Street {
    center: Vec2,
    along: Vec2,
    curb: f32,
    end: f32,
    walk: f32,
    gauge: f32,
}

impl Street {
    pub fn new(path: &Path, size: Vec3, rails: f32) -> Self {
        let a = path.sample(0.).p.xz();
        let b = path.sample(path.length()).p.xz();
        Self {
            center: (a + b) * 0.5,
            along: (b - a).normalize(),
            curb: (size.x * 0.5 + 0.97).max(2.5).max(rails * 1.4 + 0.4),
            end: (a.distance(b) + size.z) * 0.5 + 0.22,
            walk: 1.64,
            gauge: rails * crate::guideway::HALF_GAUGE,
        }
    }
    pub fn embedded(self) -> bool {
        self.gauge > 0.
    }
    pub fn covers(self, p: Vec2, margin: f32) -> bool {
        let d = p - self.center;
        self.along.dot(d).abs() <= self.end + margin
            && self.along.perp_dot(d).abs() <= self.curb + self.walk + margin
    }
}

// Use the bottom of the visible chassis, including pitch, scale, lift and spin.
// Keep it separate from Street so motion never invalidates the landscape.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct Traffic {
    base: Vec3,
    slope: f32,
    along: Vec2,
    half: Vec2,
    lamp: [f32; 4],
}

impl Traffic {
    pub fn new(pose: Mat4, center: Vec3, half: Vec3, asset: &dream_scenery::Asset) -> Self {
        let forward = pose.z_axis.truncate();
        let length = forward.xz().length().max(0.001);
        let lamp = asset
            .parts
            .iter()
            .filter(|p| p.material == "headlamp")
            .max_by(|a, b| a.emission.total_cmp(&b.emission))
            .map_or([0.; 4], |p| {
                [p.color[0], p.color[1], p.color[2], p.emission]
            });
        Self {
            base: pose.transform_point3(center - Vec3::Y * half.y),
            slope: forward.y / length,
            along: forward.xz() / length,
            half: Vec2::new(pose.x_axis.length(), length) * half.xz(),
            lamp,
        }
    }
}

// Drop the curb at crossings and doorways. Seat each block on a pair of
// bearings on the underlying surface, with a buried skirt for uneven grades.
pub fn curbs(view: &Vista, streets: &[Street], time: f32, out: &mut Batch) {
    let floor = |p| {
        view.ground(p, time, false)
            .filter(|g| !g.water && g.bridge.is_none())
            .map(|g| vec3(p.x, g.floor, p.y))
    };
    for (index, &street) in streets.iter().enumerate() {
        if streets[..index].contains(&street) {
            continue;
        }
        let across = -street.along.perp();
        let n = (2. * street.end / 0.88).ceil() as usize;
        for sign in [-1., 1.] {
            let line = street.center + across * (sign * (street.curb + 0.095));
            for i in 0..n {
                let at =
                    |j: usize| line + street.along * ((2. * j as f32 / n as f32 - 1.) * street.end);
                let (Some(a), Some(b)) = (floor(at(i)), floor(at(i + 1))) else {
                    continue;
                };
                let center = (a + b) * 0.5;
                if streets
                    .iter()
                    .any(|&s| s != street && s.covers(center.xz(), 0.45))
                {
                    continue;
                }
                let Some(mid) = floor(center.xz()) else {
                    continue;
                };
                let delta = b - a;
                if delta.y.abs() > 0.26 || (mid.y - center.y).abs() > 0.047 {
                    continue;
                }
                let frame = Mat4::from_cols(
                    vec3(across.x, 0., across.y).extend(0.) * 0.19,
                    (Vec3::Y * 0.19).extend(0.),
                    (delta * 0.985).extend(0.),
                    (center - Vec3::Y * 0.016).extend(1.),
                );
                let tint = [0xc2a88f, 0xb9a18c, 0xc8b19c][(hash(i) * 2.99) as usize];
                out.put(Shape::Block, frame, Paint::new(tint, 0., 0., hash(i), 84.));
            }
        }
    }
}

// One shared list powers the glass, the reflections and the moving highlights.
// Never illuminate the paving where a tree, a crossing or a bridge vetoed a post.
pub(crate) const MAX_LAMPS: usize = 16;
const HEIGHT: f32 = 3.52;

pub fn lamp_sites(view: &Vista, streets: &[Street], time: f32) -> Vec<Vec3> {
    let mut lights: Vec<Vec3> = Vec::new();
    for (index, &street) in streets.iter().enumerate() {
        if streets[..index].contains(&street) {
            continue;
        }
        let n = (2. * street.end / 10.).floor().clamp(1., 8.);
        let step = 2. * street.end / n;
        for i in 0..n as usize {
            for side in [-1., 1.] {
                if lights.len() == MAX_LAMPS {
                    return lights;
                }
                let station = (i as f32 + 0.5 + side * 0.35) * step - street.end;
                let line =
                    street.center - street.along.perp() * (side * (street.curb + street.walk));
                // Shift along the pavement, never into the lane, to clear a tree.
                for offset in [0., -0.85, 0.85, -1.73, 1.73, -2.58, 2.58] {
                    let z = station + offset;
                    if z.abs() > street.end - 0.24 {
                        continue;
                    }
                    let p = line + street.along * z;
                    if streets.iter().any(|s| *s != street && s.covers(p, 0.58)) {
                        continue;
                    }
                    let Some(g) = view.ground(p, time, false) else {
                        continue;
                    };
                    if g.water || g.bridge.is_some() || g.ceiling - g.floor < HEIGHT + 0.9 {
                        continue;
                    }
                    if ![Vec2::X, -Vec2::X, Vec2::Y, -Vec2::Y].iter().all(|axis| {
                        view.terrain(p + *axis * 0.201).is_some_and(|(y, sea)| {
                            (y - g.floor).abs() < 0.073 && y > sea.unwrap_or(f32::NEG_INFINITY)
                        })
                    }) {
                        continue;
                    }
                    if !clear(view, p, 0.46)
                        || lights.iter().any(|l| l.xz().distance_squared(p) < 25.)
                    {
                        continue;
                    }
                    lights.push(vec3(p.x, g.floor + HEIGHT, p.y));
                    break;
                }
            }
        }
    }
    lights
}

fn clear(view: &Vista, p: Vec2, margin: f32) -> bool {
    !view.parcels.iter().any(|lot| {
        if lot.range.is_empty() || lot.kind == "grass" {
            return false;
        }
        let center = lot.center.xz();
        let half = lot.half.xz();
        let [x, z, spin, _] = view.instances[lot.range.start].motion;
        if spin != 0. {
            let pivot = Vec2::new(x, z);
            return p.distance(pivot) < ((center - pivot).abs() + half).length() + margin;
        }
        ((p - center).abs() - half).max_element() < margin
    })
}

pub fn lamps(
    view: &Vista,
    streets: &[Street],
    time: f32,
    color: u32,
    out: &mut Batch,
) -> Vec<[f32; 4]> {
    lamp_sites(view, streets, time)
        .into_iter()
        .map(|p| {
            lantern(out, p - Vec3::Y * HEIGHT, color);
            p.extend(1.).to_array()
        })
        .collect()
}

// Cast-iron gas lantern with a stepped plinth, copper collars and a vented cap.
fn lantern(out: &mut Batch, base: Vec3, color: u32) {
    let iron = Paint::new(0x293133, 0., -1., 0.36, 33.);
    let brass = Paint::new(0xb07c43, 0., -1., 0.72, 33.);
    let at = |y| base + Vec3::Y * y;
    for (y, r, h, finish) in [
        (0.035, 0.202, 0.22, iron),
        (0.157, 0.184, 0.046, brass),
        (0.39, 0.133, 0.43, iron),
        (0.628, 0.148, 0.056, brass),
        (0.738, 0.092, 0.18, iron),
        (0.84, 0.092, 0.043, brass),
        (1.87, 0.056, 2.04, iron),
        (2.89, 0.096, 0.063, brass),
        (3.016, 0.084, 0.219, iron),
        (3.12, 0.19, 0.073, brass),
        (3.18, 0.248, 0.062, iron),
        (3.83, 0.317, 0.055, brass),
        (3.888, 0.343, 0.073, iron),
        (4.086, 0.112, 0.087, brass),
        (4.18, 0.079, 0.146, iron),
    ] {
        out.disc(at(y), r, h, finish);
    }
    let glass = Paint::new(color, 1., 0., 0., 39.);
    out.block(at(HEIGHT), vec3(0.362, 0.619, 0.362), glass);
    for s in [-1., 1.] {
        for t in [-1., 1.] {
            out.rod(
                at(3.19) + vec3(0.152 * s, 0., 0.152 * t),
                at(3.83) + vec3(0.207 * s, 0., 0.207 * t),
                0.018,
                iron,
            );
        }
    }
    out.block(at(3.708), vec3(0.389, 0.019, 0.389), iron);
    out.block(at(3.256), vec3(0.37, 0.023, 0.37), brass);
    out.put(
        Shape::Cone,
        Mat4::from_translation(at(4.01)) * Mat4::from_scale(vec3(0.36, 0.195, 0.36)),
        iron,
    );
    out.oval(at(4.27), vec3(0.058, 0.101, 0.058), brass);
}

// Shallow foundation bays carry cloth awnings below a projecting gallery.
// Their pitch, sill and outward face come from the actual built window wall.
pub fn galleries(view: &Vista, streets: &[Street], center: Vec2, time: f32, out: &mut Batch) {
    use dream_scenery::vista::Piece;
    if streets.is_empty() {
        return;
    }
    let bronze = Paint::new(0xba8752, 0., -1., 0.53, 33.);
    let iron = Paint::new(0x302d35, 0., -1., 0.21, 33.);
    for i in &view.instances {
        let Piece::Wall { floors, .. } = i.piece else {
            continue;
        };
        let m = i.transform;
        let dx = m.x_axis.length();
        let dz = m.z_axis.length();
        if dx.max(dz) < 1.38
            || dx.min(dz) > 0.21
            || floors < 2
            || i.motion[2] != 0.
            || i.motion[3] != 0.
        {
            continue;
        }
        let p = m.w_axis.truncate();
        let axis = if dx < dz { Vec3::X } else { Vec3::Z };
        let normal = axis * axis.xz().dot(p.xz() - center).signum();
        if !streets
            .iter()
            .any(|s| s.covers(p.xz(), 4.6) && (s.center - p.xz()).dot(normal.xz()) > s.curb + 1.65)
        {
            continue;
        }
        let slab = p + normal * (dx.min(dz) * 0.5)
            - Vec3::Y * (m.y_axis.length() * (0.5 - 1. / floors as f32));
        let width = dx.max(dz) - 0.14;
        let side = Vec3::Y.cross(normal);
        let at = |x: f32, y: f32, z: f32| slab + side * x + Vec3::Y * y + normal * z;
        if ![-0.46, 0., 0.46].into_iter().all(|x| {
            let q = at(width * x, 0., 0.88).xz();
            view.ground(q, time, false).is_some_and(|g| {
                !g.water
                    && g.bridge.is_none()
                    && slab.y - g.floor > 3.12
                    && g.ceiling > slab.y + 0.95
            }) && clear(view, q, 0.55)
                && !streets.iter().any(|s| s.covers(q, 0.52))
        }) {
            continue;
        }
        let frame = Mat4::from_cols(
            side.extend(0.),
            Vec3::Y.extend(0.),
            normal.extend(0.),
            slab.extend(1.),
        );
        let mut block = |x, y, z, w, h, d, p| {
            out.put(
                Shape::Block,
                frame * Mat4::from_translation(vec3(x, y, z)) * Mat4::from_scale(vec3(w, h, d)),
                p,
            )
        };
        block(
            0.,
            0.08,
            0.29,
            width + 0.14,
            0.116,
            0.65,
            Paint::new(0xcead94, 0., 0., 0., 38.),
        );
        for (y, h, finish) in [
            (0.21, 0.04, iron),
            (0.72, 0.023, iron),
            (0.86, 0.044, bronze),
        ] {
            block(0., y, 0.586, width, h, 0.045, finish);
        }
        let bars = (width / 0.19).round();
        for j in 0..=bars as usize {
            block(
                width * (j as f32 / bars - 0.5),
                0.49,
                0.586,
                0.022,
                0.721,
                0.026,
                iron,
            );
        }
        for s in [-1., 1.] {
            block(width * s * 0.5, 0.86, 0.29, 0.037, 0.044, 0.588, bronze);
        }
        if (13. * i.seed).fract() < 0.42 {
            continue;
        }
        let tint = if i.seed > 0.84 { 0x1d514d } else { 0x9f3931 };
        let mut canopy = frame
            * Mat4::from_translation(vec3(0., -0.237, 0.497))
            * Mat4::from_scale(vec3(width, 0.045, 1.015));
        canopy.z_axis.y = -0.426;
        out.put(Shape::Block, canopy, Paint::new(tint, 0., 0., i.seed, 85.));
        let hem = frame
            * Mat4::from_translation(vec3(0., -0.548, 0.993))
            * Mat4::from_scale(vec3(width, 0.231, 0.045));
        out.put(Shape::Block, hem, Paint::new(tint, 1., 0., i.seed, 85.));
        for s in [-1., 1.] {
            let x = s * width * 0.454;
            out.rod(at(x, -0.97, 0.), at(x, -0.45, 0.97), 0.021, bronze);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::railpath::Travel;
    use dream_scenery::vista::{self, Landscape, Site};
    use glam::vec2;

    #[test]
    fn matches_angled_route_and_full_carriage_at_both_stops() {
        let path = Path::new(&[[1., 0., 2.], [4., 0., 6.]], Travel::Once, true).unwrap();
        let s = Street::new(&path, vec3(3., 3., 12.), 0.72);
        assert_eq!(size_of::<Street>(), 32);
        for d in [-6., 11.] {
            let mark = path.sample(d).p.xz();
            for side in [-1., 1.] {
                assert!(s.covers(mark + s.along.perp() * side * 1.5, 0.));
                assert!(!s.covers(mark + s.along.perp() * side * 4.2, 0.));
            }
        }
        assert!(!s.covers(path.sample(11.3).p.xz(), 0.));
    }

    #[test]
    fn curbs_follow_the_live_landscape_and_leave_the_lane_clear() {
        let site = Site::new(Vec2::ZERO, vec2(24., 17.), 11.85);
        let v = vista::generate(613998, site, &Landscape::default()).unwrap();
        let line = crate::avenues::street(&v, 2.448, 13.04, 0.).unwrap();
        let path = Path::new(&line, Travel::Once, true).unwrap();
        let s = Street::new(&path, vec3(2.448, 3., 13.04), 0.72);
        let mut batch = Batch::default();
        curbs(&v, &[s, s], 0., &mut batch);
        let blocks = &batch.opaque[&Shape::Block];
        assert!((16..=2 * (2. * s.end / 0.88).ceil() as usize).contains(&blocks.len()));
        for block in blocks {
            let m = block.transform;
            assert!(m.is_finite() && m.determinant() > 0.);
            for t in [-0.5, 0., 0.5] {
                let p = m.transform_point3(vec3(0., 0.5, t));
                assert!(s.along.perp_dot(p.xz() - s.center).abs() > s.curb);
                let h = v.terrain(p.xz()).unwrap().0;
                assert!((0.02..0.14).contains(&(p.y - h)));
            }
        }
    }

    #[test]
    fn gaslights_are_grounded_beyond_clear_footways_and_skip_crossings() {
        let site = Site::new(Vec2::ZERO, vec2(24., 17.), 11.85);
        let v = vista::generate(613998, site, &Landscape::default()).unwrap();
        let line = crate::avenues::street(&v, 2.448, 13.04, 0.).unwrap();
        let path = Path::new(&line, Travel::Once, true).unwrap();
        let s = Street::new(&path, vec3(2.448, 3., 13.04), 0.72);
        let sites = lamp_sites(&v, &[s], 0.);
        assert!((2..=MAX_LAMPS).contains(&sites.len()));
        assert_eq!(sites, lamp_sites(&v, &[s, s], 0.));
        let crossing = Street {
            center: sites[0].xz(),
            along: s.along.perp(),
            ..s
        };
        assert!(!lamp_sites(&v, &[s, crossing], 0.).contains(&sites[0]));
        let mut batch = Batch::default();
        assert!(lamps(&v, &[], 0., 0, &mut batch).is_empty());
        galleries(&v, &[], site.center, 0., &mut batch);
        assert!(batch.opaque.is_empty());
        let bulbs = lamps(&v, &[s], 0., 0xffbe77, &mut batch);
        let glass: Vec<_> = batch.opaque[&Shape::Block]
            .iter()
            .filter(|i| i.params[3] == 39.)
            .map(|i| i.transform.w_axis.to_array())
            .collect();
        assert_eq!(glass, bulbs);
        for post in sites {
            let g = v.ground(post.xz(), 0., false).unwrap();
            assert!(!g.water && g.bridge.is_none() && (post.y - g.floor - HEIGHT).abs() < 0.001);
            assert!((s.along.perp_dot(post.xz() - s.center).abs() - s.curb - s.walk).abs() < 0.001);
            assert!(clear(&v, post.xz(), 0.45));
        }
    }

    #[test]
    fn embedded_rail_heads_match_the_flange_on_a_banked_street() {
        let path = Path::new(&[[0.; 3], [0., 0., 31.]], Travel::Once, true).unwrap();
        let ground = |p: Vec2| p.x * 0.1 + p.y * 0.032;
        for scale in [0.32, 0.72, 1.4] {
            let mut track = Batch::default();
            track
                .streets
                .push(Street::new(&path, vec3(3., 4., 17.) * scale, scale));
            crate::guideway::draw(&path, scale, ground, &mut track);
            let mut sides = [false; 2];
            for piece in &track.opaque[&Shape::Block] {
                assert_ne!(piece.params[3], 5., "exposed sleeper");
                if piece.params[3] != 83. {
                    continue;
                }
                let p = piece.transform.transform_point3(Vec3::Y * 0.5);
                let offset = p.x.abs() / scale;
                if (offset - crate::guideway::HALF_GAUGE).abs() < 0.0001 {
                    assert!((p.y - ground(p.xz()) - 0.025 * scale).abs() < 0.0001);
                    sides[usize::from(p.x > 0.)] = true;
                } else {
                    assert!(
                        offset < crate::guideway::HALF_GAUGE && p.y - ground(p.xz()) < 0.02 * scale
                    );
                }
            }
            assert!(sides.into_iter().all(|s| s));
        }
    }

    #[test]
    fn follows_edits_and_undo_with_the_live_guide() {
        let mut game = crate::game::Game::new(613998).unwrap();
        game.start();
        let streets = |g: &crate::game::Game| g.view().foreground.streets;
        let edit = |g: &mut crate::game::Game, rule: &str| {
            g.rule(rule, 0).unwrap();
        };
        assert!(streets(&game).is_empty());
        edit(
            &mut game,
            "animate('Midnight','train','street',{watch:false})",
        );
        let train = streets(&game);
        assert_eq!(train.len(), 1);
        assert!(train[0].gauge > 0.);
        let before = game.view().foreground.traffic;
        assert_eq!(before.len(), 1);
        assert!(before[0].lamp[3] > 0.);
        for _ in 0..30 {
            game.tick();
        }
        let after = game.view().foreground.traffic;
        assert_eq!(streets(&game), train);
        assert!(after[0].base.distance(before[0].base) > 1.);
        edit(&mut game, "retime('Midnight',{route:'bridge'})");
        assert!(streets(&game).is_empty());
        assert!(game.view().foreground.traffic.is_empty());
        game.quick_effect("undo").unwrap().unwrap();
        assert_eq!(streets(&game), train);
        edit(
            &mut game,
            "retime('Midnight',{parts:'tank',scale:1,rails:false})",
        );
        let tank = streets(&game);
        assert_eq!(tank.len(), 1);
        assert_eq!(tank[0].gauge, 0.);
        edit(
            &mut game,
            "landscape({relief:0,river:0,town:0,forest:0,rocks:0,water:-10})",
        );
        assert_ne!(streets(&game), tank);
        game.quick_effect("undo").unwrap().unwrap();
        assert_eq!(streets(&game), tank);
        edit(&mut game, "clearMotion()");
        assert!(streets(&game).is_empty());
        game.quick_effect("undo").unwrap().unwrap();
        assert_eq!(streets(&game), tank);
        edit(&mut game, "eraseMotion('Midnight')");
        assert!(streets(&game).is_empty());
    }
}
