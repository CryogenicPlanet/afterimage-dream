//! The revetment is a thin facing on the existing walkable triangles.
//! Keep the lamp falloff on the stone and a clear path down to the water.
use super::house::cover;
use super::*;

pub(super) fn facing(
    f: &Field,
    g: &mut Grid,
    out: &mut Vec<Instance>,
    reserved: &[Lot],
    bridges: &[Lot],
) {
    for side in [-1., 1.] {
        let edge = |x| {
            let (z, w) = f.river(x);
            vec2(x, z + side * w)
        };
        let inland = Vec2::Y * side;
        for i in -102i32..102 {
            let ends = [edge(i as f32), edge((i + 1) as f32)];
            let p = (ends[0] + ends[1]) * 0.5;
            if f.town(p) < 0.13
                || f.site.distance(p) < 2.
                || p.y.abs() > RANGE - 2.
                || reserved.iter().any(|l| l.contains(p, 1.45))
            {
                continue;
            }
            // Check both ends and the middle. A brush can flood or cut
            // through either the toe or the upper walk independently.
            let height = |q| g.sample(q) - f.sea;
            if [ends[0], p, ends[1]].into_iter().any(|q| {
                height(q).abs() > 0.27
                    || !(0.95..1.38).contains(&height(q + inland * 1.18))
                    || !(0.27..0.97).contains(&height(q + inland * 0.46))
            }) {
                continue;
            }
            let key = f.seed ^ ((i + 102) as u32 * 373) ^ if side > 0. { 741 } else { 0 };
            let bay = Bay {
                ends,
                p,
                inland,
                key,
            };
            bay.stone(f, g, out);
            if bridges.iter().any(|l| l.contains(p, 0.37)) {
                continue;
            }

            // Leave the opening to each landing clear of lights and beds.
            let station = (i + side as i32 * 3).rem_euclid(12);
            bay.border(f, g, out, reserved, station % 3 == 0);
            let forest = f.forest(p);
            if station < 8 && forest > 0. && value(p * 0.077, f.seed ^ 775) < 0.5 + forest * 0.34 {
                // Permanent keys beyond the ground-cover and planter grids.
                let id = 20_000 + (i + 102) as u32 + if side > 0. { 500 } else { 0 };
                bay.garden(f, g, out, id);
            } else if station == 10 {
                drain(out, g, p, ends[1] - ends[0], side);
            }
            if matches!(station, 1 | 6 | 10) {
                let root = p + inland * 0.81;
                let light = vec3(root.x, g.sample(root) + 0.036, root.y);
                let yaw = bay.yaw();
                place(
                    out,
                    Piece::Iron,
                    light - Vec3::Y * 0.076,
                    vec3(0.414, 0.219, 0.138),
                    yaw,
                    0x544031,
                    0.64,
                );
                place(
                    out,
                    Piece::Light,
                    light - Vec3::Z * side * 0.061,
                    vec3(0.238, 0.043, 0.054),
                    yaw,
                    f.spec.lights,
                    0.31,
                );
                g.light(root, 1.86, 1.12);
            }
        }
    }
}

// One metre in X. Adjacent sections share the same two end samples at
// their joint, even as the river curves around the bend.
struct Bay {
    ends: [Vec2; 2],
    p: Vec2,
    inland: Vec2,
    key: u32,
}

impl Bay {
    fn yaw(&self) -> f32 {
        (self.ends[0].y - self.ends[1].y).atan()
    }

    fn grade(&self, g: &Grid, d: f32, h: f32) -> [f32; 2] {
        self.ends.map(|q| g.sample(q + self.inland * d) + h)
    }

    // Shear the block in plan and elevation. Heights refer to the
    // inland edge of its top face. Its outer edge sits one rise lower.
    fn bed(
        &self,
        [lo, hi]: [f32; 2],
        top: [f32; 2],
        rise: f32,
        piece: Piece,
        color: u32,
    ) -> Instance {
        let center = self.p + self.inland * ((hi + lo) * 0.5);
        let y = (top[0] + top[1] - rise) * 0.5;
        let mut transform = Mat4::from_translation(vec3(center.x, y - 0.124, center.y));
        transform.x_axis.y = top[1] - top[0];
        transform.x_axis.z = self.ends[1].y - self.ends[0].y;
        transform.y_axis.y = 0.248;
        transform.z_axis.z = hi - lo;
        transform.z_axis.y = self.inland.y * rise;
        Instance {
            piece,
            transform,
            color,
            course: [0.; 2],
            seed: 0.41,
            motion: [0.; 4],
        }
    }

    fn stone(&self, f: &Field, g: &mut Grid, out: &mut Vec<Instance>) {
        // Extend the pavement down the bank below the 1m street survey
        // threshold. Fade into darker wet stone at the waterline.
        let [left, right, top, bottom] = g.rectangle(self.p, vec2(0.51, 1.32));
        for j in top..=bottom {
            for v in &mut g.part.vertices[j * N + left..=j * N + right] {
                let y = v.position[1] - f.sea;
                if (-1.8..1.3).contains(&y) && v.uv[0] < 0.98 {
                    v.uv[0] = (0.635 + 0.34 * y).clamp(0., 0.98);
                }
            }
        }
        let pick = |n, palette: [u32; 4]| palette[(noise(self.key ^ n) * 3.999) as usize];
        let wet = pick(11, [0x435356, 0x4e5d64, 0x525a53, 0x5b645c]);
        let dry = pick(53, [0xffe7ba, 0xf1d0ad, 0xffd2a1, 0xe8cea7]);
        let toe = self.grade(g, 0.115, 0.055);
        let crest = self.grade(g, 1.265, 0.084);
        out.push(self.bed([-0.12, 0.115], toe, 0.385, Piece::Stone, wet));
        out.push(self.bed(
            [0.876, 0.971],
            crest.map(|h| h - 0.061),
            0.036,
            Piece::Stone,
            0xa3866c,
        ));
        out.push(self.bed([0.93, 1.284], crest, 0.034, Piece::Stone, dry));
    }

    // An inset boundary between the towpath and the shopfronts.
    fn border(
        &self,
        f: &Field,
        g: &mut Grid,
        out: &mut Vec<Instance>,
        reserved: &[Lot],
        lit: bool,
    ) {
        let p = self.p + self.inland * 3.78;
        if p.y.abs() > RANGE - 1.
            || f.site.distance(p) <= 1.
            || reserved.iter().any(|l| l.contains(p, 0.85))
        {
            return;
        }
        let curb = self.grade(g, 3.78, 0.);
        if curb
            .into_iter()
            .any(|y| (y + f.site.drop - 1.18).abs() >= 0.036)
            || (g.sample(p) + f.site.drop - 1.18).abs() >= 0.018
        {
            return;
        }
        out.push(self.bed(
            [3.674, 3.886],
            curb.map(|h| h + 0.029),
            0.,
            Piece::Stone,
            0x786660,
        ));
        if lit {
            let center = vec3(p.x, (curb[0] + curb[1]) * 0.5 + 0.032, p.y);
            place(
                out,
                Piece::Iron,
                center,
                vec3(0.341, 0.02, 0.197),
                self.yaw(),
                0x927047,
                0.63,
            );
            place(
                out,
                Piece::Light,
                center + Vec3::Y * 0.008,
                vec3(0.197, 0.016, 0.074),
                self.yaw(),
                f.spec.lights,
                0.68,
            );
            g.light(p, 2.34, 0.895);
        }
    }

    fn garden(&self, f: &Field, g: &mut Grid, out: &mut Vec<Instance>, id: u32) {
        let course = self.grade(g, 0.35, 0.084);
        out.push(self.bed([0.236, 0.35], course, 0.08, Piece::Stone, 0xad8866));
        out.push(self.bed(
            [0.341, 0.568],
            course.map(|h| h + 0.234),
            0.258,
            Piece::Cornice,
            0x483726,
        ));
        let mark = g.mark(out);
        let [a, b] = self.ends;
        for j in 0..4u32 {
            let r = |k: u32| noise(self.key ^ (j * 73 + k));
            let u = (j as f32 + 0.5) * 0.25;
            let foot = a + (b - a) * u + self.inland * (0.363 + 0.038 * r(9));
            // Root the flowers in the sloped soil behind the lip.
            let y = blend(course[0], course[1], u) - 0.035;
            let spread = 0.37 + r(17) * 0.22;
            let variety = if r(4) < 0.43 {
                2
            } else if r(4) < 0.91 {
                1
            } else {
                0
            };
            place(
                out,
                Piece::Reed(variety),
                vec3(foot.x, y, foot.y),
                vec3(spread, 0.284 + r(7) * 0.265, spread),
                r(31) * std::f32::consts::TAU,
                f.spec.leaves,
                r(5),
            );
        }
        g.light(self.p + self.inland * 0.46, 1.15, -0.53);
        g.group(mark, f, out, "grass", id, self.p + self.inland * 0.382);
    }
}

// A recessed outfall with a brass head, a cast frame and five vanes.
// Set its lower end into the wet course, with the bars parallel to the slope.
fn drain(out: &mut Vec<Instance>, g: &Grid, p: Vec2, along: Vec2, side: f32) {
    let inland = Vec2::Y * side;
    let foot = p + inland * 0.23;
    let head = p + inland * 0.53;
    let center = (foot + head) * 0.5;
    let rise = g.sample(head) - g.sample(foot);
    let dy = g.sample(center + along * 0.5) - g.sample(center - along * 0.5);
    let mut frame = Mat4::from_translation(vec3(center.x, g.sample(center) + 0.054, center.y));
    frame.x_axis.y = dy;
    frame.x_axis.z = along.y;
    frame.z_axis.y = side * rise / 0.3;
    let mut add = |piece, x, y: f32, w, d, color| {
        let transform = frame
            * Mat4::from_scale_rotation_translation(
                vec3(w, 0.122, d),
                Quat::IDENTITY,
                vec3(x, y - 0.061, 0.),
            );
        out.push(Instance {
            piece,
            transform,
            color,
            course: [0.; 2],
            seed: 0.58,
            motion: [0.; 4],
        });
    };
    add(Piece::Iron, 0., 0., 0.48, 0.30, 0x946044);
    add(Piece::Cornice, 0., 0.009, 0.414, 0.255, 0x191619);
    for i in -2..=2 {
        add(Piece::Iron, i as f32 * 0.071, 0.026, 0.027, 0.27, 0x59463a);
    }
}

/// A string of bulbs that sags from one lamp to the next, over people's heads.
pub(super) fn festoon(out: &mut Vec<Instance>, from: Vec3, to: Vec3, r: f32) {
    let sag = |t: f32| from.lerp(to, t) - Vec3::Y * (0.3 + 0.14 * r) * 4. * t * (1. - t);
    let run = to - from;
    for i in 0..5 {
        let [a, b] = [sag(i as f32 * 0.2), sag((i + 1) as f32 * 0.2)];
        let mut transform = Mat4::from_translation((a + b) * 0.5);
        transform.x_axis = (b - a).extend(0.);
        transform.y_axis *= 0.014;
        transform.z_axis *= 0.014;
        out.push(Instance {
            piece: Piece::Iron,
            transform,
            color: 0x1c1b20,
            course: [0.; 2],
            seed: r,
            motion: [0.; 4],
        });
    }
    let bulbs = (run.length() / 0.62) as u32;
    for i in 1..bulbs {
        let p = sag(i as f32 / bulbs as f32) - Vec3::Y * 0.055;
        let glass = [0xffc983, 0xff9a55, 0xffe2b0, 0xff6a4a][(i % 4) as usize];
        place(
            out,
            Piece::Light,
            p,
            vec3(0.062, 0.085, 0.062),
            0.,
            glass,
            r,
        );
    }
}

/// An advertising column: a drum of bills under a lit crown and a zinc dome.
pub(super) fn column(g: &Grid, out: &mut Vec<Instance>, p: Vec2, lights: u32, r: f32) {
    let base = vec3(p.x, g.sample(p) - 0.03, p.y);
    let green = 0x23392f;
    let mut add = |piece, cover, y, w, h, color| {
        place(out, piece, base + Vec3::Y * y, vec3(w, h, w), 0., color, r);
        out.last_mut().unwrap().course[0] = cover;
    };
    for (y, w, h) in [
        (0.12, 1.24, 0.24),
        (0.34, 1.12, 0.22),
        (2.86, 1.14, 0.09),
        (3.1, 1.3, 0.1),
        (3.7, 0.16, 0.16),
    ] {
        add(Piece::Post, 0., y, w, h, green);
    }
    add(Piece::Post, cover::BILLS, 1.63, 1.02, 2.38, 0x8a8272);
    add(Piece::Lantern, 0., 2.98, 0.74, 0.15, lights);
    add(Piece::Spire, cover::SLATE_SPIRE, 3.42, 0.62, 0.56, 0x6c7480);
    add(Piece::Spire, 0., 3.92, 0.05, 0.36, green);
}

// Slatted oak inside the existing seat and back. Seat the two feet
// individually so the bench meets edited terrain at both ends.
pub(super) fn bench(g: &Grid, out: &mut Vec<Instance>, p: Vec2, side: f32, r: f32) {
    let y = g.sample(p);
    let base = vec3(p.x, y, p.y);
    let mut add =
        |piece, offset: Vec3, size, color| place(out, piece, base + offset, size, 0., color, r);
    // A continuous bearer sets the seat footprint. Keep slat edges
    // inset so rounding on a distant bank cannot grow the parcel.
    add(
        Piece::Cornice,
        vec3(0., 0.445, 0.),
        vec3(1.74, 0.035, 0.6),
        0x452e2b,
    );
    for k in -2..=2 {
        let wood = if k % 2 == 0 { 0xad6746 } else { 0x915238 };
        add(
            Piece::Cornice,
            vec3(0., 0.5, k as f32 * 0.121),
            vec3(1.74, 0.105, 0.108),
            wood,
        );
    }
    for h in [0.706, 0.831, 0.956] {
        add(
            Piece::Cornice,
            vec3(0., h, side * 0.25),
            vec3(1.74, 0.10, 0.116),
            0xb27454,
        );
    }
    for dx in [-0.622, 0.622] {
        let drop = (y - g.sample(p + Vec2::X * dx)).max(0.);
        add(
            Piece::Stone,
            vec3(dx, 0.22 - drop * 0.5, 0.),
            vec3(0.237, 0.601 + drop, 0.514),
            0x81665c,
        );
        add(
            Piece::Iron,
            vec3(dx, 0.574, side * 0.25),
            vec3(0.055, 0.91, 0.088),
            0x473941,
        );
        add(
            Piece::Iron,
            vec3(dx, 0.723, 0.),
            vec3(0.059, 0.044, 0.536),
            0x89604a,
        );
        add(
            Piece::Iron,
            vec3(dx, 0.614, -side * 0.24),
            vec3(0.05, 0.222, 0.052),
            0x433e41,
        );
    }
}

#[test]
fn quay_follows_the_survey_and_yields_to_terrain_edits() {
    let site = Site::new(Vec2::ZERO, vec2(24., 17.), 11.85);
    let mut land = Landscape {
        town: 1.,
        river: 2.5,
        ..Default::default()
    };
    let (z, w) = land.river_at(613998, site, 12.);
    let p = vec2(12., z + w);
    let covered = |spec: &Landscape| {
        let f = Field::new(site, spec, 613998);
        let mut g = Grid::build(&f);
        let before = g.part.vertices.clone();
        banks(&f, &mut g, &mut Vec::new(), &mut Vec::new());
        let mut clad = false;
        for (v, raw) in g.part.vertices.iter().zip(&before) {
            assert_eq!(v.position, raw.position);
            assert_eq!(v.normal, raw.normal);
            if v.uv[0] != raw.uv[0] {
                assert!(v.uv[0] < 1. && raw.uv[0] < 1.);
                clad |= vec2(v.position[0], v.position[2]).distance(p) < 1.;
            }
        }
        clad
    };
    assert!(covered(&land));
    for rise in [-4., 4.] {
        land.brushes = vec![Brush {
            x: p.x,
            z: p.y,
            radius: 8.,
            rise,
        }];
        assert!(!covered(&land));
    }
}

#[test]
fn lowered_narrow_river_keeps_water_clear_beside_the_piers() {
    let site = Site::new(Vec2::ZERO, vec2(24., 17.), 11.85);
    let land = Landscape {
        town: 0.86,
        river: 2.71,
        water: -1.25,
        ..Default::default()
    };
    let v = generate(194591, site, &land).unwrap();
    let span = v.span(1, 0.).unwrap();
    for x in [-1.75, 1.75] {
        for z in [-1.28, 1.28] {
            let p = span.center + vec2(x, z);
            assert!(
                v.ground(p, 0., true).is_some_and(|g| g.water),
                "Blocked channel at {p:?}"
            );
        }
    }
}
