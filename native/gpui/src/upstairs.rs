//! The storey over the party. A gallery runs round the ballroom, a flight
//! climbs to it from either wing, and the private rooms lie above those wings.
//! Lamps are baked, and the repeated joinery is one draw for each pattern.
use super::*;
use dream_scenery::Asset;
use kit::{KIT, Kit};
use std::collections::BTreeMap;
#[path = "upstairs_kit.rs"]
mod kit;

/// Floors of the gallery and of the rooms over the wings.
pub(super) const GALLERY: f32 = 4.;
const SUITE: f32 = 5.45;
const CEILING: f32 = 8.4;
/// Top of the wall between the ballroom and the landings.
const CROWN: f32 = 7.74;
const SLAB: f32 = 0.28;
/// Head height below the gallery.
pub(super) const UNDER: f32 = GALLERY - SLAB;
/// Open edges of the gallery: along the sides, across the south end, and
/// around the two boxes that flank the garden arch.
const SIDE: f32 = 7.62;
const SOUTH: f32 = 6.9;
const BOX: Vec2 = vec2(4.95, -6.);
/// Inner faces of the ballroom walls.
const FACE: f32 = 9.84;
const ENDS: [f32; 2] = [-7.84, 8.84];
/// The stair hall, by distance from the middle of the ballroom. A passage runs
/// behind each flight, so that a hole in the wall there still leads somewhere.
const FLIGHT: f32 = 11.7;
const WELL: f32 = 13.2;
const LANDING: f32 = 2.2;
const FOOT: f32 = 7.5;
/// Where the short flight from the landing reaches the rooms.
const RISE: f32 = 15.36;
const SLOT: f32 = 1.2;
const PARTITIONS: [f32; 2] = [-2.6, 3.2];
const ROOMS: f32 = 15.;
/// Middle of the doorways through the partitions.
const DOOR: f32 = 17.;
/// Inner face of the outside wall over a wing.
const FAR: f32 = 23.84;

const NAVY: Paint = Paint::new(0x8fa9ba, 0.46, 0., 0., 14.);
const PARQUET: Paint = Paint::new(0x7c4f33, 0.34, 0., 0., 13.);
/// Pale stone with the veins of the columns (17). Raised stone in the finish of the
/// ballroom floor (1) held the reflections up by 2 ms in each frame.
const TRAVERTINE: Paint = Paint::new(0xcbbb9f, 0.30, 0., 0., 17.);
const MARBLE: Paint = Paint::new(0xe7dccb, 0.56, 0., 0., 17.);
const PANE: Paint = Paint::new(0x657897, 0.11, 0.36, 0., 0.);
const WOOL: Paint = Paint::new(0xa02a44, 0.79, 0., 0., 2.);
const OCHRE: Paint = Paint::new(0xd9a24a, 0.66, 0., 0., 2.);
/// Alabaster with its lamp on.
const LIT: Paint = Paint::new(0xffdcaa, 0.34, 0., 1.6, 4.);

/// What stands in the rooms, as if each were east of the ballroom: kind,
/// floor, place and the way it faces in degrees.
type Setting = (&'static str, f32, [f32; 2], f32);
/// On either side, a pair of seats in the box by the garden arch and another
/// by the windows over the terrace.
const SHARED: [Setting; 6] = [
    ("armchair", GALLERY, [5.85, -7.2], 14.),
    ("armchair", GALLERY, [6.95, -7.25], -6.),
    ("telescope", SUITE, [13.3, -6.7], 164.),
    ("armchair", SUITE, [11.2, -6.9], 150.),
    ("armchair", SUITE, [14.9, -6.3], 205.),
    ("lamp", SUITE, [10.6, -7.5], 0.),
];
/// The library: shelves, a reading circle, and a guest room at the south end.
const WEST: [Setting; 24] = [
    ("shelves", SUITE, [19.7, -2.47], 0.),
    ("shelves", SUITE, [21.95, -2.47], 0.),
    ("shelves", SUITE, [19.7, 3.07], 180.),
    ("shelves", SUITE, [21.95, 3.07], 180.),
    ("shelves", SUITE, [19.7, -2.73], 180.),
    ("shelves", SUITE, [21.95, -2.73], 180.),
    ("sofa", SUITE, [22.9, 0.3], -90.),
    ("low table", SUITE, [21.2, 0.3], 20.),
    ("armchair", SUITE, [19.7, -0.6], 68.),
    ("armchair", SUITE, [19.7, 1.2], 112.),
    ("globe", SUITE, [23.1, -1.6], 0.),
    ("lamp", SUITE, [23.3, 1.75], 0.),
    ("sofa", SUITE, [20.8, -7.1], 0.),
    ("low table", SUITE, [20.8, -5.8], 65.),
    ("armchair", SUITE, [19.0, -5.5], 80.),
    ("armchair", SUITE, [22.6, -5.5], -80.),
    ("lamp", SUITE, [22.3, -7.3], 0.),
    ("bed", SUITE, [22.5, 6.1], -90.),
    ("lamp", SUITE, [23.4, 4.45], 0.),
    ("lamp", SUITE, [23.4, 7.75], 0.),
    ("desk", SUITE, [18.5, 7.3], 180.),
    ("armchair", SUITE, [18.5, 6.2], 0.),
    ("armchair", SUITE, [13.9, 8.2], 190.),
    ("shelves", SUITE, [19.0, 3.33], 0.),
];
/// The royal suite: a bedroom, a drawing room and a study.
const EAST: [Setting; 20] = [
    ("sofa", SUITE, [20.9, -1.8], 0.),
    ("sofa", SUITE, [20.9, 2.4], 180.),
    ("low table", SUITE, [20.9, 0.3], 20.),
    ("armchair", SUITE, [22.9, 0.3], -90.),
    ("lamp", SUITE, [19.45, -2.1], 0.),
    ("lamp", SUITE, [22.35, 2.7], 0.),
    ("bed", SUITE, [22.5, -5.3], -90.),
    ("lamp", SUITE, [23.4, -6.95], 0.),
    ("lamp", SUITE, [23.4, -3.65], 0.),
    ("armchair", SUITE, [18.3, -7.0], 40.),
    ("low table", SUITE, [19.5, -6.5], 10.),
    ("desk", SUITE, [21.2, 5.9], 0.),
    ("armchair", SUITE, [21.2, 7.1], 180.),
    ("shelves", SUITE, [19.7, 3.33], 0.),
    ("shelves", SUITE, [21.95, 3.33], 0.),
    ("globe", SUITE, [23.1, 7.9], 0.),
    ("lamp", SUITE, [18.9, 8.2], 0.),
    ("sofa", SUITE, [16.6, 8.1], 180.),
    ("armchair", SUITE, [18.4, 5.6], 75.),
    ("armchair", SUITE, [13.9, 8.2], 190.),
];
/// Room that a piece takes up on the floor, and its height.
fn bulk(kind: &str) -> Vec3 {
    match kind {
        "sofa" => vec3(2.14, 0.86, 0.88),
        "armchair" => vec3(0.88, 0.89, 0.84),
        "low table" => vec3(1.1, 0.44, 1.1),
        "desk" => vec3(1.76, 0.78, 0.82),
        "bed" => vec3(2.1, 2.4, 2.3),
        "lamp" => vec3(0.3, 1.62, 0.3),
        "telescope" => vec3(0.7, 1.5, 0.7),
        "globe" => vec3(0.66, 1.2, 0.66),
        "shelves" => vec3(2.2, 2.46, 0.4),
        _ => unreachable!("furniture without a size: {kind}"),
    }
}

/// Where a beam under the rooms begins, clear of the stairwell.
pub(super) fn beam(z: f32) -> f32 {
    if z.abs() < SLOT {
        RISE
    } else if (-LANDING..FOOT + 0.1).contains(&z) {
        WELL
    } else {
        10.15
    }
}
/// Width of the flight in the service wing, which ends at the serving
/// counters, and of the one that the guests use.
fn flight(s: f32) -> f32 {
    if s < 0. { 1.1 } else { 1.3 }
}

/// What the builder has placed so far. Repeated pieces wait for the end, so
/// that each pattern uploads a single mesh.
#[derive(Default)]
struct Plan {
    rails: Vec<Mat4>,
    newels: Vec<Mat4>,
    corbels: Vec<Mat4>,
    windows: Vec<Mat4>,
    doors: Vec<Mat4>,
}

impl Plan {
    fn post(&mut self, h: &mut Hotel, foot: Vec3) {
        self.newels.push(at(foot, 0.));
        for (up, wide, tall) in [(0.53, 0.20, 1.06), (0.07, 0.25, 0.14), (1.08, 0.26, 0.05)] {
            h.room
                .block(foot + Vec3::Y * up, vec3(wide, tall, wide), MARBLE);
        }
    }
    /// Balustrades between the points, with a post at each of them.
    fn rail(&mut self, h: &mut Hotel, points: &[Vec3], posts: bool) {
        for (i, &p) in points.iter().enumerate() {
            if posts {
                self.post(h, p);
            }
            let Some(&q) = points.get(i + 1) else { break };
            let d = q - p;
            let flat = d.with_y(0.);
            let n = flat.length().round().max(1.);
            let across = Vec3::Y.cross(flat.normalize());
            for (up, tall, deep) in [(0.055, 0.11, 0.17), (0.985, 0.07, 0.15)] {
                let bar = Mat4::from_cols(
                    d.extend(0.),
                    (Vec3::Y * tall).extend(0.),
                    (across * -deep).extend(0.),
                    ((p + q) * 0.5 + Vec3::Y * up).extend(1.),
                );
                h.room.put(Shape::Block, bar, MARBLE);
            }
            let mut stop = |mid: Vec3, d: Vec3| {
                let size = d.with_y(0.).abs() + across.abs() * 0.16;
                let tall = Vec3::Y * (d.y.abs() + 1.02);
                h.collider(Mat4::IDENTITY, mid + Vec3::Y * 0.51, size + tall);
            };
            // One box stops a body along a level run. A flight takes steps.
            if d.y == 0. {
                stop((p + q) * 0.5, d);
            }
            for k in 0..n as usize {
                let mid = p + d * ((k as f32 + 0.5) / n);
                // On a flight the bay is sheared, and its bars stay upright.
                self.rails.push(Mat4::from_cols(
                    (d / n).extend(0.),
                    Vec3::Y.extend(0.),
                    (-across).extend(0.),
                    mid.extend(1.),
                ));
                if d.y != 0. {
                    stop(mid, d / n);
                }
            }
        }
    }
}

impl Hotel {
    fn stick(&mut self, part: Moulding, [a, b]: [Vec3; 2], up: Vec3, out: Vec3, paint: Paint) {
        self.room.put(
            Shape::Joinery(part),
            Mat4::from_cols(
                (b - a).extend(0.),
                up.extend(0.),
                out.extend(0.),
                ((a + b) * 0.5).extend(1.),
            ),
            paint,
        );
    }
    /// One mesh, drawn wherever it stands.
    fn copies(&mut self, mesh: &Rc<Asset>, places: &[Mat4], paint: Paint) {
        let key = self.room.register_opaque(Rc::unwrap_or_clone(mesh.clone()));
        for &m in places {
            self.room.put(key, m, paint);
        }
    }
    /// A wall with an arched hole. Sheared boxes fill the corners over the arch.
    fn pierced(&mut self, m: Mat4, wall: kit::Wall, paint: Paint) {
        let [back, front] = wall.deep;
        let (lo, hi, x) = (wall.lo, wall.hi, wall.x);
        let mut slab = |a: Vec2, b: Vec2, rise: f32| {
            let (mid, size) = ((a + b) * 0.5, b - a);
            let fit = Mat4::from_cols(
                vec3(size.x, rise, 0.).extend(0.),
                (Vec3::Y * size.y).extend(0.),
                (Vec3::Z * (front - back)).extend(0.),
                vec3(mid.x, mid.y + rise * 0.5, (front + back) * 0.5).extend(1.),
            );
            self.room.put(Shape::Course([1; 3]), m * fit, paint);
        };
        // The moulding covers the edge, so a coarse arch will do, cut a little large.
        let [half, spring, rise] = wall.arch;
        let (half, rise) = (half * 1.045, rise + half * 0.045);
        let crown = spring + rise;
        slab(lo, vec2(x - half, hi.y), 0.);
        slab(vec2(x + half, lo.y), hi, 0.);
        slab(vec2(x - half, crown), vec2(x + half, hi.y), 0.);
        if wall.sill > lo.y {
            slab(vec2(x - half, lo.y), vec2(x + half, wall.sill), 0.);
        }
        for i in 0..6 {
            let [a, b] = [i, i + 1].map(|i| {
                let (sin, cos) = (PI * i as f32 / 6.).sin_cos();
                vec2(x - half * cos, spring + rise * sin)
            });
            slab(a, vec2(b.x, a.y + crown - a.y.min(b.y)), b.y - a.y);
        }
    }
    /// A bookcase 2.1 m wide with its back to the wall behind it.
    fn shelves(&mut self, root: Mat4) {
        let mut cuboid = |paint: Paint, lo: Vec3, hi: Vec3| {
            let fit = transform((lo + hi) * 0.5, hi - lo, Quat::IDENTITY);
            self.room.put(Shape::Course([1; 3]), root * fit, paint);
        };
        const TALL: f32 = 2.46;
        cuboid(TIMBER, vec3(-1.05, 0., 0.), vec3(1.05, TALL, 0.03));
        cuboid(TIMBER, vec3(-1.08, 0., 0.), vec3(1.08, 0.12, 0.38));
        cuboid(TIMBER, vec3(-1.10, TALL - 0.07, 0.), vec3(1.10, TALL, 0.40));
        cuboid(
            GOLD,
            vec3(-1.09, TALL - 0.095, 0.),
            vec3(1.09, TALL - 0.07, 0.39),
        );
        for x in [-1.05, -0.02, 1.01] {
            cuboid(TIMBER, vec3(x, 0.1, 0.), vec3(x + 0.04, TALL - 0.08, 0.36));
        }
        let hides = [0x6d2a22, 0x23402f, 0x26344d, 0xa88a58, 0x4b2c1d, 0x8d7f68];
        for row in 0..6 {
            let y = 0.12 + row as f32 * 0.375;
            cuboid(TIMBER, vec3(-1.05, y, 0.), vec3(1.05, y + 0.028, 0.345));
            for side in 0..2 {
                let mut x = [-1.0, 0.03][side];
                let end = x + 0.97;
                for i in 0..40 {
                    let n = row * 97 + side * 41 + i;
                    let wide = 0.024 + 0.032 * hash(n * 3);
                    if x + wide > end {
                        break;
                    }
                    // A gap now and then, where somebody took one to bed.
                    if hash(n * 3 + 1) > 0.07 {
                        let tall = 0.20 + 0.10 * hash(n * 3 + 2);
                        let deep = 0.27 + 0.05 * hash(n * 5 + 2);
                        let lo = vec3(x, y + 0.028, 0.03);
                        let set = (hash(n / 5 + 7) * 6.) as usize % 6;
                        let hide = Paint::new(hides[set], 0.48, 0.03, 0., 2.);
                        cuboid(hide, lo, vec3(x + wide - 0.002, lo.y + tall, deep));
                        if set % 2 == 0 {
                            let band = vec3(x, lo.y + tall * 0.8, deep);
                            cuboid(GOLD, band, band + vec3(wide - 0.002, 0.008, 0.002));
                        }
                    }
                    x += wide;
                }
            }
        }
    }
    /// A floor from corner to corner, with its own finish and underside.
    fn storey(&mut self, lo: Vec2, hi: Vec2, y: f32, top: Paint, under: Paint) {
        let (mid, size) = ((lo + hi) * 0.5, hi - lo);
        let slab = Solid::new(xz(mid, y - SLAB * 0.5), vec3(size.x, SLAB, size.y)).as_deck();
        self.solids.push(slab);
        self.room
            .block(xz(mid, y - 0.02), vec3(size.x, 0.04, size.y), top);
        self.room.block(
            slab.center - Vec3::Y * 0.02,
            slab.size - Vec3::Y * 0.04,
            under,
        );
    }

    pub(super) fn upstairs(&mut self) {
        KIT.with(|kit| {
            let mut plan = Plan::default();
            self.gallery(&mut plan);
            for s in [-1., 1.] {
                self.grand_stair(&mut plan, s);
                self.rooms(kit, &mut plan, s);
            }
            let arches = [(-1., JADE), (1., PLUM)]
                .map(|(s, wing)| (at(vec3(10. * s, GALLERY, 0.), FRAC_PI_2), wing));
            for (m, wing) in arches {
                self.pierced(m, kit::SCREEN, wing);
            }
            for (mesh, places, paint) in [
                (&kit.arch_trim, &arches.map(|(m, _)| m)[..], GOLD),
                (&kit.rail, &plan.rails, GOLD),
                (&kit.newel, &plan.newels, GOLD),
                (&kit.corbel, &plan.corbels, CREAM),
                (&kit.bay_trim, &plan.windows, GOLD),
                (&kit.partition_trim, &plan.doors, TIMBER),
            ] {
                self.copies(mesh, places, paint);
            }
            // The cap and the back of each console, and the sill of each window.
            for (places, mid, size, paint) in [
                (
                    &plan.corbels,
                    vec3(0.34, -0.025, 0.),
                    vec3(0.72, 0.05, 0.25),
                    GOLD,
                ),
                (
                    &plan.corbels,
                    vec3(0.03, -0.33, 0.),
                    vec3(0.04, 0.62, 0.23),
                    GOLD,
                ),
                (&plan.windows, kit::LEDGE, vec3(2.02, 0.06, 0.46), TIMBER),
            ] {
                let fit = transform(mid, size, Quat::IDENTITY);
                for &m in places {
                    self.room.put(Shape::Block, m * fit, paint);
                }
            }
        });
    }
}

impl Hotel {
    /// The moulded edge of a floor, from `a` to `b` along its top.
    fn edging(&mut self, a: Vec3, b: Vec3, out: Vec3, deep: f32) {
        let mid = (a + b) * 0.5;
        let long = (b - a).abs();
        let slab = |up: f32, high: f32, depth: f32| {
            (
                mid + out * depth * 0.5 - Vec3::Y * up,
                long + out.abs() * depth + Vec3::Y * high,
            )
        };
        let (p, size) = slab(deep * 0.5, deep, 0.06);
        self.room.block(p, size, CREAM);
        let (p, size) = slab(deep - 0.012, 0.024, 0.085);
        self.room.block(p, size, GOLD);
        let run = |up: f32| [a, b].map(|p| p + out * 0.06 - Vec3::Y * up);
        self.stick(
            Moulding::Cornice,
            run(0.08),
            Vec3::Y * 0.16,
            out * 0.12,
            CREAM,
        );
        self.stick(
            Moulding::Frame,
            run(0.235),
            Vec3::Y * 0.04,
            out * 0.026,
            GOLD,
        );
        // Twelve dentils to a stick, so cut the row into bays.
        let n = (a.distance(b) / 1.54).round().max(1.);
        let row = run(0.188);
        for i in 0..n as usize {
            let cut = [i as f32 / n, (i + 1) as f32 / n].map(|t| row[0].lerp(row[1], t));
            self.stick(Moulding::Dentils, cut, Vec3::Y * 0.052, out * 0.034, CREAM);
        }
    }
    /// An alabaster bowl against the ceiling above it, and the light it gives.
    fn dome(&mut self, p: Vec3, power: f32) {
        self.room.disc(p - Vec3::Y * 0.02, 0.25, 0.04, GOLD);
        self.room
            .oval(p - Vec3::Y * 0.05, vec3(0.21, 0.10, 0.21), ALABASTER);
        self.lamp(p - Vec3::Y * 0.34, WARM * power, -Vec3::Y * 0.5, 6.2, 0.62);
    }
    fn bracket(&mut self, p: Vec3, yaw: f32) {
        let out = radial(yaw);
        self.room.asset("sconce", 1, at(p, yaw));
        self.wash(p + Vec3::Y * 0.33 + out * 0.34, 1.35, out * 0.42);
    }
    /// A light on a newel post.
    fn globe(&mut self, foot: Vec3) {
        let p = foot + Vec3::Y * 1.27;
        self.room.put(
            Shape::Sphere,
            transform(p, Vec3::splat(0.09), Quat::IDENTITY),
            LIT,
        );
        self.lamp(p + Vec3::Y * 0.2, WARM * 0.95, Vec3::ZERO, 4.6, 0.8);
        self.bulbs
            .push(LightPoint::new(p, 0.3 * WARM.powf(1.7), 0.34));
    }

    fn gallery(&mut self, plan: &mut Plan) {
        let [north, south] = ENDS;
        let y = GALLERY;
        for s in [-1., 1.] {
            let mut floor = |a: f32, b: f32, z: [f32; 2]| {
                let (x0, x1) = ((a * s).min(b * s), (a * s).max(b * s));
                self.storey(vec2(x0, z[0]), vec2(x1, z[1]), y, TRAVERTINE, CREAM);
            };
            floor(SIDE, FACE, [north, south]);
            floor(BOX.x, SIDE, [north, BOX.y]);
            floor(0., SIDE, [SOUTH, south]);
            let p = |x: f32, z: f32| vec3(x * s, y, z);
            for (a, b, out) in [
                (p(BOX.x, north), p(BOX.x, BOX.y), Vec3::NEG_X * s),
                (p(BOX.x, BOX.y), p(SIDE, BOX.y), Vec3::Z),
                (p(SIDE, BOX.y), p(SIDE, SOUTH), Vec3::NEG_X * s),
                (p(SIDE, SOUTH), p(0., SOUTH), Vec3::NEG_Z),
            ] {
                self.edging(a, b, out, 0.40);
            }
            let line = [
                p(BOX.x + 0.1, north + 0.1),
                p(BOX.x + 0.1, BOX.y - 0.1),
                p(SIDE + 0.1, BOX.y - 0.1),
                p(SIDE + 0.1, -1.73),
                p(SIDE + 0.1, 2.63),
                p(SIDE + 0.1, SOUTH + 0.1),
                p(3.86, SOUTH + 0.1),
            ];
            plan.rail(self, &line, true);
            let half = [p(0., SOUTH + 0.1), line[6]];
            plan.rail(self, &half, false);
            if s > 0. {
                plan.post(self, half[0]);
                self.globe(half[0]);
            }
            for i in [1, 3, 4, 5, 6] {
                self.globe(line[i]);
            }
            self.runner(p(8.82, 0.), vec2(0.62, 7.));
            // Gilded fields under the walk, each with a bowl of light.
            for i in 0..4 {
                let z = north + (south - north) * (i as f32 + 0.5) / 4.;
                self.soffit(vec3(s * (SIDE + FACE) * 0.5, UNDER, z), vec2(0.98, 1.93));
            }
            self.soffit(vec3(s * 6.3, UNDER, -6.92), vec2(1.2, 0.78));
            self.soffit(vec3(s * 5.6, UNDER, 7.87), vec2(1.88, 0.83));
            for z in [-7.5, -3.3, 3.3, 5.3, 7.2] {
                plan.corbels
                    .push(at(vec3(s * FACE, UNDER, z), if s > 0. { PI } else { 0. }));
            }
            for x in [1.9, 5.2, 7.6] {
                plan.corbels.push(at(vec3(s * x, UNDER, south), FRAC_PI_2));
            }
            plan.corbels
                .push(at(vec3(s * 5.9, UNDER, north), -FRAC_PI_2));
            self.sign(
                if s < 0. { 1 } else { 2 },
                vec3((SIDE - 0.12) * s, y - 0.28, 0.),
                -s * FRAC_PI_2,
                1.2,
            );
            // Two piers and an arch carry the wall on from the gallery up.
            for z in [-1.85, 1.85] {
                self.collider(
                    Mat4::IDENTITY,
                    vec3(10. * s, (y + CROWN) * 0.5, z),
                    vec3(0.32, CROWN - y, 0.7),
                );
                self.bracket(vec3(9.83 * s, y + 1.45, z), -s * FRAC_PI_2);
                self.bracket(vec3(10.17 * s, y + 1.45, z), s * FRAC_PI_2);
            }
            let crown = y + kit::ARCH[1] + kit::ARCH[2];
            self.collider(
                Mat4::IDENTITY,
                vec3(10. * s, (crown + CROWN) * 0.5, 0.),
                vec3(0.32, CROWN - crown, 3.),
            );
            // Glass stops a body as well as a wall does.
            for (z, long) in [(-5.1, 5.8), (5.6, 6.8)] {
                self.collider(Mat4::IDENTITY, vec3(10. * s, 6.5, z), vec3(0.3, 2.5, long));
            }
            self.collider(
                Mat4::IDENTITY,
                vec3(6.93 * s, 6.1, -8.),
                vec3(6.14, 3.3, 0.3),
            );
        }
        self.soffit(vec3(0., UNDER, 7.87), vec2(3.3, 0.83));
        self.runner(vec3(0., y, 7.97), vec2(7.6, 0.56));
        self.collider(Mat4::IDENTITY, vec3(0., 6.5, 9.), vec3(20., 2.5, 0.3));
        self.collider(Mat4::IDENTITY, vec3(0., 6.8, -8.), vec3(7.8, 2., 0.3));
        // Roofs bear weight, and stop a leap in light gravity from inside.
        for (p, size) in [
            (vec3(0., 7.61, 0.5), vec3(20.7, 0.72, 17.5)),
            (vec3(0., 5.32, 13.1), vec3(48., 0.23, 7.9)),
        ] {
            self.solids.push(Solid::new(p, size).as_deck());
        }
    }
    /// A gilded frame on a wall or a ceiling, its corners in order.
    fn frame(&mut self, corners: [Vec3; 4], out: Vec3) {
        let mid = corners.iter().sum::<Vec3>() * 0.25;
        for i in 0..4 {
            let (a, b) = (corners[i], corners[(i + 1) & 3]);
            let up = out.cross(b - a).normalize();
            // The moulding runs so that its rounded edge faces outwards.
            let ends = if up.dot(a - mid) > 0. { [a, b] } else { [b, a] };
            let up = up * up.dot(a - mid).signum();
            self.stick(Moulding::Frame, ends, up * 0.085, out * 0.05, GOLD);
        }
    }
    fn field(&mut self, c: Vec3, half: Vec2) {
        let corners = [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)]
            .map(|(x, z)| c + vec3(x * half.x, 0., z * half.y));
        self.frame(corners, Vec3::NEG_Y);
    }
    /// A crimson runner with gilt borders, on a floor.
    fn runner(&mut self, c: Vec3, half: Vec2) {
        for (inset, up, paint) in [
            (0., 0.006, OCHRE),
            (0.05, 0.008, WOOL),
            (0.11, 0.010, OCHRE),
            (0.13, 0.012, WOOL),
        ] {
            let size = (half - inset) * 2.;
            self.room
                .block(c + Vec3::Y * up * 0.5, vec3(size.x, up, size.y), paint);
        }
    }
    fn soffit(&mut self, c: Vec3, half: Vec2) {
        self.field(c, half);
        self.dome(c, 1.5);
    }

    fn grand_stair(&mut self, plan: &mut Plan, s: f32) {
        let wing = if s < 0. { JADE } else { PLUM };
        let w = flight(s);
        let edge = FLIGHT + w;
        let p = |x: f32, y: f32, z: f32| vec3(x * s, y, z);
        let foot = p(FLIGHT + w * 0.5, 0., FOOT);
        let head = p(FLIGHT + w * 0.5, GALLERY, LANDING);
        self.staircase(foot, head, w);
        self.carpet(foot, head, w - 0.36);
        // The flight is solid underneath.
        for k in 1..5 {
            let run = (FOOT - LANDING) / 5.;
            let tall = k as f32 * 0.8;
            self.solid(foot.x, FOOT - (k as f32 + 0.5) * run, w, tall, run);
        }
        let slope = head - foot;
        let tread = |z: f32| GALLERY * (FOOT - z) / (FOOT - LANDING);
        for (x, out) in [(FLIGHT, Vec3::NEG_X * s), (edge, Vec3::X * s)] {
            let q = |far: f32, y: f32, z: f32| p(x, y, z) + out * far;
            // The steps in the top of this wall are behind the string.
            const STEPS: usize = 15;
            let run = (FOOT - LANDING) / STEPS as f32;
            for k in 1..STEPS {
                let (z, tall) = (FOOT - (k as f32 + 0.5) * run, tread(FOOT - k as f32 * run));
                self.room
                    .block(q(0.03, tall * 0.5, z), vec3(0.04, tall, run), wing);
            }
            self.room.put(
                Shape::Block,
                Mat4::from_cols(
                    (Vec3::X * 0.09).extend(0.),
                    (Vec3::Y * 0.36).extend(0.),
                    slope.extend(0.),
                    (q(0.03, -0.13, FOOT) + slope * 0.5).extend(1.),
                ),
                CREAM,
            );
            for (up, flip) in [(-0.27, -1.), (0.0, 1.)] {
                let base = q(0.075, up, FOOT);
                self.stick(
                    Moulding::Frame,
                    [base, base + slope],
                    Vec3::Y * 0.05 * flip,
                    out * 0.03,
                    GOLD,
                );
            }
            // Gilt panels follow the flight down.
            for [a, b] in [[2.5, 3.6], [3.75, 4.85], [5., 6.1]] {
                let q = |y: f32, z: f32| q(0.052, y, z);
                let top = |z: f32| tread(z) - 0.48;
                self.frame([q(0.25, a), q(0.25, b), q(top(b), b), q(top(a), a)], out);
            }
            // The balustrade stands on the string.
            let ends = [q(0.06, 0., FOOT - 0.06), q(0.06, GALLERY, LANDING + 0.06)];
            plan.rail(self, &ends, false);
            let post = q(0.06, 0., FOOT + 0.06);
            plan.post(self, post);
            self.globe(post);
        }
        let end = vec3(w + 0.06, UNDER, 0.1);
        self.block(p(FLIGHT + w * 0.5, UNDER * 0.5, LANDING + 0.05), end, wing);
        let q = |x: f32, y: f32| p(FLIGHT + x, y, LANDING);
        self.frame(
            [
                q(0.18, 0.25),
                q(w - 0.18, 0.25),
                q(w - 0.18, 3.3),
                q(0.18, 3.3),
            ],
            Vec3::NEG_Z,
        );
        self.bracket(q(w * 0.5, 1.65), PI);

        // The landing, over the way into the wing.
        let (lo, hi) = (p(FACE, 0., 0.).x, p(WELL, 0., 0.).x);
        self.storey(
            vec2(lo.min(hi), -LANDING),
            vec2(lo.max(hi), LANDING),
            GALLERY,
            TRAVERTINE,
            CREAM,
        );
        let corner = [p(WELL, GALLERY, LANDING), p(WELL, GALLERY, -LANDING)];
        self.edging(corner[0], corner[1], Vec3::X * s, 0.36);
        self.edging(corner[1], p(10.16, GALLERY, -LANDING), Vec3::NEG_Z, 0.36);
        self.edging(corner[0], p(edge, GALLERY, LANDING), Vec3::Z, 0.36);
        self.edging(
            p(FLIGHT, GALLERY, LANDING),
            p(10.16, GALLERY, LANDING),
            Vec3::Z,
            0.36,
        );
        self.soffit(p(11.68, UNDER, 0.), vec2(1.2, 1.9));
        self.sign(4, p(WELL + 0.02, 3.53, 0.), s * FRAC_PI_2, 1.2);
        let (rim, gate) = (WELL - 0.1, SLOT + 0.09);
        let south = [p(rim, GALLERY, LANDING - 0.1), p(rim, GALLERY, gate)];
        plan.rail(self, &south, true);
        let back = [
            p(10.3, GALLERY, LANDING - 0.1),
            p(FLIGHT - 0.1, GALLERY, LANDING - 0.1),
        ];
        plan.rail(self, &back, true);
        let north = [
            p(rim, GALLERY, -gate),
            p(rim, GALLERY, 0.1 - LANDING),
            p(10.3, GALLERY, 0.1 - LANDING),
        ];
        plan.rail(self, &north, true);
        self.globe(north[1]);
        self.globe(south[0]);

        // A short flight passes through the ceiling of the wing.
        let (foot, head) = (p(WELL, GALLERY, 0.), p(RISE, SUITE, 0.));
        self.staircase(foot, head, 2. * SLOT - 0.06);
        self.carpet(foot, head, 1.5);
        let slope = head - foot;
        self.room.put(
            Shape::Block,
            Mat4::from_cols(
                slope.extend(0.),
                (Vec3::Y * 0.05).extend(0.),
                (Vec3::Z * 2.5).extend(0.),
                (foot + slope * 0.5 - Vec3::Y * 0.36).extend(1.),
            ),
            PLASTER,
        );
        for side in [-1., 1.] {
            let z = side * (SLOT + 0.03);
            self.collider(
                Mat4::IDENTITY,
                p((WELL + RISE) * 0.5, SUITE - 0.9, z),
                vec3(RISE - WELL, 1.8, 0.1),
            );
            let q = |x: f32, y: f32| p(WELL + x, GALLERY + y, z + side * 0.04);
            self.frame(
                [
                    q(0.16, 0.),
                    q(0.16, 1.2),
                    q(RISE - WELL - 0.16, 1.2),
                    q(RISE - WELL - 0.16, 1.1),
                ],
                Vec3::Z * side,
            );
            // The side of the flight, and the wall from there up to the rooms.
            let thick = Vec3::Z * 0.08;
            self.room.put(
                Shape::Block,
                Mat4::from_cols(
                    slope.extend(0.),
                    (Vec3::Y * 0.34).extend(0.),
                    thick.extend(0.),
                    (p(WELL, GALLERY - 0.17, z) + slope * 0.5).extend(1.),
                ),
                CREAM,
            );
            for k in 0..5 {
                let low = foot.lerp(head, k as f32 / 5.);
                let size = vec3((RISE - WELL) / 5., SUITE - low.y, 0.) + thick;
                let mid = low.with_z(z) + vec3(size.x * s, size.y, 0.) * 0.5;
                self.room.block(mid, size, CREAM);
            }
        }
    }
    /// A strip of carpet down the middle of a flight, tread and riser.
    fn carpet(&mut self, from: Vec3, to: Vec3, width: f32) {
        let steps = ((to.y - from.y) / 0.20).ceil();
        let stride = (to - from) / steps;
        let run = stride.with_y(0.);
        let across = run.normalize().cross(Vec3::Y).abs() * width;
        for i in 0..steps as usize {
            let nose = from + stride * i as f32;
            self.room.block(
                nose + run * 0.5 + Vec3::Y * (stride.y + 0.005),
                across + run.abs() + Vec3::Y * 0.01,
                WOOL,
            );
            self.room.block(
                nose + Vec3::Y * (stride.y * 0.5) - run.normalize() * 0.005,
                across + run.normalize().abs() * 0.01 + Vec3::Y * (stride.y - 0.05),
                WOOL,
            );
            // A gilt rod holds it in the corner of each tread.
            self.room.block(
                nose + Vec3::Y * 0.016 - run.normalize() * 0.016,
                across * 1.06 + run.normalize().abs() * 0.016 + Vec3::Y * 0.016,
                GOLD,
            );
        }
    }

    fn rooms(&mut self, kit: &Kit, plan: &mut Plan, s: f32) {
        let wing = if s < 0. { JADE } else { PLUM };
        let silk = damask(if s < 0. { JADE } else { NAVY });
        let p = |x: f32, y: f32, z: f32| vec3(x * s, y, z);
        let [north, south] = [-8., 9.];
        // The roof of each wing is the floor of its rooms, open at the stairs.
        for (x, z) in [
            ([10., WELL], [north, -LANDING]),
            ([10., WELL], [FOOT + 0.1, south]),
            ([WELL, RISE], [north, -SLOT]),
            ([WELL, RISE], [SLOT, south]),
            ([RISE, 24.], [north, south]),
        ] {
            let (a, b) = (x[0] * s, x[1] * s);
            self.storey(
                vec2(a.min(b), z[0]),
                vec2(a.max(b), z[1]),
                SUITE,
                PARQUET,
                PLASTER,
            );
        }
        let well = FOOT + 0.1;
        for (a, b, out) in [
            (p(WELL, SUITE, well), p(WELL, SUITE, SLOT), Vec3::NEG_X * s),
            (
                p(WELL, SUITE, -SLOT),
                p(WELL, SUITE, -LANDING),
                Vec3::NEG_X * s,
            ),
            (p(WELL, SUITE, -LANDING), p(10.16, SUITE, -LANDING), Vec3::Z),
            (p(10.16, SUITE, well), p(WELL, SUITE, well), Vec3::NEG_Z),
        ] {
            self.edging(a, b, out, SLAB);
        }
        let (rim, gate) = (WELL + 0.1, SLOT + 0.1);
        let end = RISE - 0.05;
        plan.rail(
            self,
            &[
                p(end, SUITE, gate),
                p(rim, SUITE, gate),
                p(rim, SUITE, 4.5),
                p(rim, SUITE, well + 0.1),
                p(10.3, SUITE, well + 0.1),
            ],
            true,
        );
        plan.rail(
            self,
            &[
                p(end, SUITE, -gate),
                p(rim, SUITE, -gate),
                p(rim, SUITE, -LANDING - 0.1),
                p(10.3, SUITE, -LANDING - 0.1),
            ],
            true,
        );
        for q in [
            p(end, SUITE, gate),
            p(end, SUITE, -gate),
            p(rim, SUITE, 4.5),
        ] {
            self.globe(q);
        }

        // Outside walls, one skin of stone and one for the rooms.
        let base = SUITE - SLAB;
        let bays = ((24. - 10.17) / kit::BAY).round() as usize;
        for (z, out) in [(north, PI), (south, 0.)] {
            for i in 0..bays {
                let x = 10.17 + (i as f32 + 0.5) * kit::BAY;
                let root = |yaw| at(p(x, base, z), yaw);
                self.pierced(root(out), kit::SKIN, LIMESTONE);
                self.pierced(root(out + PI), kit::SKIN, wing);
                plan.windows.push(root(0.));
            }
            self.glazed(p(17.085, 0., z), vec3(13.83, 0., 0.03));
        }
        let (long, n) = (south - north, 7.);
        for i in 0..n as usize {
            let z = north + (i as f32 + 0.5) * long / n;
            let fit = Mat4::from_scale(vec3(long / n / kit::BAY, 1., 1.));
            let root = |side: f32| at(p(24., base, z), FRAC_PI_2 * s * side) * fit;
            self.pierced(root(1.), kit::SKIN, LIMESTONE);
            self.pierced(root(-1.), kit::SKIN, wing);
            plan.windows.push(root(1.));
        }
        self.glazed(p(24., 0., 0.5), vec3(0.03, 0., long));
        // Over the glass that the rooms share with the ballroom.
        self.room
            .block(p(10.1, 8.05, 0.5), vec3(0.2, 0.72, 17.), wing);
        self.solids
            .push(Solid::new(p(17.1, CEILING + 0.1, 0.5), vec3(14.2, 0.2, 17.4)).as_deck());
        self.room.block(
            p(17.1, CEILING + 0.1, 0.5),
            vec3(14.2, 0.2, 17.4),
            DISTEMPER,
        );
        for (size, mid) in [
            (vec3(14.3, 0.7, 0.3), p(17.15, 8.7, north - 0.1)),
            (vec3(14.3, 0.7, 0.3), p(17.15, 8.7, south + 0.1)),
            (vec3(0.3, 0.7, 17.4), p(24.1, 8.7, 0.5)),
        ] {
            self.room.block(mid, size, LIMESTONE);
        }
        self.stick(
            Moulding::Cornice,
            [p(10., 8.45, north - 0.25), p(24.25, 8.45, north - 0.25)],
            Vec3::Y * 0.3,
            Vec3::NEG_Z * 0.28,
            LIMESTONE,
        );
        // Each room wears a cornice, and boards along the foot of its walls.
        let edges = [north + 0.16, PARTITIONS[0], PARTITIONS[1], south - 0.16];
        for (i, pair) in edges.windows(2).enumerate() {
            let (a, b) = (
                pair[0] + if i == 0 { 0. } else { 0.13 },
                pair[1] - if i == 2 { 0. } else { 0.13 },
            );
            for (q, r, out) in [
                (p(ROOMS, 0., a), p(FAR, 0., a), Vec3::Z),
                (p(ROOMS, 0., b), p(FAR, 0., b), Vec3::NEG_Z),
                (p(FAR, 0., a), p(FAR, 0., b), Vec3::NEG_X * s),
            ] {
                let at = |y: f32| [q.with_y(y), r.with_y(y)];
                let cove = at(CEILING - 0.11);
                self.stick(Moulding::Cornice, cove, Vec3::Y * 0.22, out * 0.17, CREAM);
                let bead = at(CEILING - 0.27);
                self.stick(Moulding::Frame, bead, Vec3::Y * 0.045, out * 0.03, GOLD);
                // The boards stop at a doorway.
                let door = (DOOR - kit::DOORWAY[0] - 0.13, DOOR + kit::DOORWAY[0] + 0.13);
                let inside = out.z != 0. && (r.z - north - 0.16).abs() > 0.1;
                let runs = if inside && (r.z - south + 0.16).abs() > 0.1 {
                    vec![(q.x, door.0 * s), (door.1 * s, r.x)]
                } else {
                    vec![(q.x, r.x)]
                };
                for (x0, x1) in runs {
                    let run = |y: f32| [q.with_x(x0), r.with_x(x1)].map(|v| v.with_y(SUITE + y));
                    self.stick(
                        Moulding::Skirting,
                        run(0.11),
                        Vec3::Y * 0.22,
                        out * 0.05,
                        TIMBER,
                    );
                }
            }
        }
        let turn = if s > 0. { 0. } else { PI };
        let walls = |x: f32| PARTITIONS.map(|z| at(p(x, SUITE, z), turn));
        for m in walls((ROOMS + FAR) * 0.5) {
            self.pierced(m, kit::PARTITION, silk);
        }
        plan.doors.extend(walls(DOOR));
        for z in PARTITIONS {
            let tall = CEILING - SUITE;
            self.block(
                p(ROOMS - 0.05, SUITE + tall * 0.5, z),
                vec3(0.16, tall, 0.34),
                TIMBER,
            );
            let (a, b) = (DOOR - kit::DOORWAY[0], DOOR + kit::DOORWAY[0]);
            let lintel = kit::DOORWAY[1] + kit::DOORWAY[2];
            for (x0, x1, low) in [(ROOMS, a, 0.), (b, FAR, 0.), (a, b, lintel)] {
                self.collider(
                    Mat4::IDENTITY,
                    p((x0 + x1) * 0.5, SUITE + (low + tall) * 0.5, z),
                    vec3(x1 - x0, tall - low, 0.26),
                );
            }
        }
        self.settle(kit, s);
    }
    /// The glass of one outside wall, and the wall itself to a body.
    fn glazed(&mut self, mid: Vec3, span: Vec3) {
        let base = SUITE - SLAB;
        let mid = mid.with_y((base + CEILING) * 0.5);
        let tall = Vec3::Y * (CEILING - base);
        self.room.block(mid, span + tall * 0.94, PANE.alpha(0.13));
        let thick = span.max(Vec3::new(0.32, 0., 0.32));
        self.collider(Mat4::IDENTITY, mid, thick + tall);
    }

    fn settle(&mut self, kit: &Kit, s: f32) {
        let p = |x: f32, y: f32, z: f32| vec3(x * s, y, z);
        let own: &[Setting] = if s < 0. { &WEST } else { &EAST };
        let mut sets: BTreeMap<&str, Vec<Mat4>> = BTreeMap::new();
        for &(kind, floor, [x, z], yaw) in SHARED.iter().chain(own) {
            let root = at(p(x, floor, z), yaw.to_radians() * s);
            let size = bulk(kind);
            let back = if kind == "shelves" { size.z * 0.5 } else { 0. };
            self.collider(root, vec3(0., size.y * 0.5, back), size);
            if kind == "shelves" {
                self.shelves(root);
                continue;
            }
            if kind == "lamp" {
                let bulb = p(x, floor + 1.46, z);
                self.lamp(bulb, WARM * 1.5, Vec3::ZERO, 5.4, 0.5);
                self.bulbs
                    .push(LightPoint::new(bulb, 0.3 * WARM.powf(1.7), 0.4));
            }
            sets.entry(kind).or_default().push(root);
        }
        for (kind, places) in sets {
            self.copies(&kit.furniture[kind][(s > 0.) as usize], &places, WHITE);
        }
        for (x, z, yaw, size) in [
            (21., 0.3, FRAC_PI_2, 1.3),
            (20.6, -5.3, FRAC_PI_2, 1.25),
            (20.4, 6.1, FRAC_PI_2, 1.25),
            (13.6, 6.2, 0., 0.9),
            (13., -5.6, 0., 1.),
        ] {
            let fit = Mat4::from_scale(vec3(size, 1., size));
            self.room.asset("rug", 1, at(p(x, SUITE, z), yaw) * fit);
        }
        for (x, z) in [(19.42, -5.3), (19.42, 0.3), (19.42, 6.1)] {
            self.field(p(x, CEILING, z), vec2(3.7, 2.05));
        }
        // Lamps and pictures between the doorway and the outside wall.
        for (i, (z, face)) in [(-2.6, -1.), (-2.6, 1.), (3.2, -1.), (3.2, 1.)]
            .into_iter()
            .enumerate()
        {
            let z: f32 = z + face * 0.135;
            let yaw = if face > 0. { 0. } else { PI };
            if own
                .iter()
                .any(|k| k.0 == "shelves" && (k.2[1] - z).abs() < 0.1)
            {
                continue;
            }
            for x in [18.95, 22.9] {
                self.bracket(p(x, SUITE + 1.45, z), yaw);
            }
            self.room
                .asset("picture", [2, 0, 4, 6][i], at(p(20.9, SUITE, z), yaw));
        }
        for (x, z, power) in [
            (19.4, -5.3, 2.6),
            (20.9, 0.3, 2.9),
            (19.4, 6.1, 2.6),
            (13.6, -5.2, 2.2),
            (13.7, 6.3, 2.2),
        ] {
            self.alabaster(p(x, CEILING, z), 0.95, power);
        }
        // A smaller sister of the ballroom's chandeliers over the landing.
        let hung = p(11.6, 6.72, 0.);
        self.room.asset(
            "chandelier",
            0,
            at(hung, 0.) * Mat4::from_scale(Vec3::splat(0.6)),
        );
        self.lamp(hung + Vec3::Y * 0.1, WARM * 4.2, -Vec3::Y * 0.4, 8., 0.9);
        self.bulbs.push(LightPoint::new(
            hung + Vec3::Y * 0.5,
            0.4 * WARM.powf(1.7),
            1.1,
        ));
    }
}

#[cfg(test)]
#[path = "upstairs_test.rs"]
mod tests;
