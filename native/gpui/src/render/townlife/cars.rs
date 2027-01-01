//! Period town cars. Each body is sculpted as a few blended volumes (bonnet and
//! doors, wings, cabin) and a fine-stepped grid is shrunk onto it, so every panel
//! has true curvature and exact normals at a low triangle count. Shut lines,
//! window openings and wheel arches are cut per pixel in `townlife.wgsl` from the
//! measurements that the body carries in its vertices.
//!
//! `part_id`: 0 = painted body, 1 = bright and dark trim, 2 = front wheels,
//! 3 = rear wheels, 4 = number plate, 5 = headlamp lens, 6 = tail lens, 7 = cabin.
use super::MeshData;
use glam::{Quat, Vec2, Vec3, vec2, vec3};
use std::f32::consts::{FRAC_PI_2, PI, TAU};

/// What the town plan has to know about a body: half width, half length between
/// the lamps, axle distance from the middle and rolling radius.
pub const HALF_WIDTH: f32 = 0.79;
pub const HALF_LENGTH: f32 = 1.99;
const AXLE: f32 = 1.27;
const TYRE: f32 = 0.315;

// These are repeated in townlife.wgsl. `shader_measures_match` compares them.
const ARCH: f32 = 0.372;
/// Windscreen at the scuttle and at the roof, and how far its corners wrap back.
const SCREEN: [f32; 3] = [0.70, 0.27, 0.13];
/// Half width of the cabin at the scuttle and at the roof.
const CABIN: [f32; 2] = [0.625, 0.515];
/// Half width, half height and middle of the grille.
const GRILLE: [f32; 3] = [0.335, 0.125, 0.575];
/// Lamp centres as a share of the half width, and height.
const HEADLAMP: Vec2 = vec2(0.745, 0.68);
const TAIL_LAMP: Vec2 = vec2(0.80, 0.655);

/// Where the rims of the headlamps sit on the wings.
const LAMP_FACE: f32 = 1.983;
const SCUTTLE: f32 = 0.93;
const CHROME: Coat = Coat(0xdfe4ea, 0.07, 0.95);
const STEEL: Coat = Coat(0x8f959d, 0.28, 0.85);
const SHADOW: Coat = Coat(0x050506, 0.92, 0.0);
/// Roughness above 1 marks a part that takes the colour of the car.
const PAINT: Coat = Coat(0xffffff, 1.2, 0.0);
const RUBBER: Coat = Coat(0x131316, 0.80, 0.0);

/// Colour, roughness and metal.
#[derive(Clone, Copy)]
struct Coat(u32, f32, f32);

struct Body {
    roof: f32,
    /// Rear window at the deck and at the roof, and the bow of the line between.
    back: [f32; 3],
    /// How far the cabin narrows towards the tail.
    taper: f32,
    /// Rear edges of the front and the back door.
    doors: [f32; 2],
    /// Front edge of the boot lid.
    lid: f32,
    /// Height of the rear deck at z = -1.45, -1.8 and -2.
    deck: [f32; 3],
    /// How broadly the rear window or tailgate flows into the deck.
    fillet: f32,
    rack: bool,
}

const BODIES: [Body; 3] = [
    // Four-door saloon with a rounded boot.
    Body {
        roof: 1.46,
        back: [-1.24, -0.74, 1.25],
        taper: 0.11,
        doors: [-0.24, -0.93],
        lid: -1.37,
        deck: [0.90, 0.80, 0.63],
        fillet: 0.12,
        rack: false,
    },
    // Two-door fastback.
    Body {
        roof: 1.385,
        back: [-1.64, -0.46, 1.6],
        taper: 0.15,
        doors: [-0.46, -0.46],
        lid: -1.84,
        deck: [0.91, 0.82, 0.63],
        fillet: 0.20,
        rack: false,
    },
    // Estate with luggage on the roof.
    Body {
        roof: 1.475,
        back: [-1.90, -1.66, 1.0],
        taper: 0.03,
        doors: [-0.24, -0.97],
        lid: -3.0,
        deck: [0.93, 0.90, 0.70],
        fillet: 0.16,
        rack: true,
    },
];
pub const VARIANTS: usize = BODIES.len();

pub fn car_meshes() -> [MeshData; VARIANTS] {
    BODIES.each_ref().map(Body::mesh)
}

fn smooth_max(a: f32, b: f32, k: f32) -> f32 {
    let h = (k - (a - b).abs()).max(0.) / k;
    a.max(b) + h * h * k * 0.25
}

fn smooth_min(a: f32, b: f32, k: f32) -> f32 {
    -smooth_max(-a, -b, k)
}

/// Catmull-Rom through rows of `[position, values...]`.
fn spline<const N: usize>(rows: &[[f32; N]], x: f32) -> [f32; N] {
    let last = rows.len() - 1;
    let i = rows[1..last].partition_point(|r| r[0] <= x);
    let (a, b) = (&rows[i], &rows[i + 1]);
    let run = b[0] - a[0];
    let t = ((x - a[0]) / run).clamp(0., 1.);
    std::array::from_fn(|c| {
        let slope = |j: usize| {
            let (p, q) = (&rows[j.saturating_sub(1)], &rows[(j + 1).min(last)]);
            (q[c] - p[c]) / (q[0] - p[0]) * run
        };
        let (m0, m1) = (slope(i), slope(i + 1));
        let d = a[c] - b[c];
        a[c] + t * (m0 + t * (-3. * d - 2. * m0 - m1 + t * (2. * d + m0 + m1)))
    })
}

/// Signed measure of a superellipsoid: `cross` rounds its section, `along` its ends.
fn pod(p: Vec3, half: Vec3, cross: f32, along: f32) -> f32 {
    let q = (p / half).abs();
    let section = (q.x.powf(cross) + q.y.powf(cross)).powf(along / cross);
    ((section + q.z.powf(along)).powf(1. / along) - 1.) * half.x.min(half.y)
}

fn gradient(field: impl Fn(Vec3) -> f32, p: Vec3) -> Vec3 {
    let e = 0.002;
    let d = |v: Vec3| field(p + v * e) - field(p - v * e);
    vec3(d(Vec3::X), d(Vec3::Y), d(Vec3::Z)).normalize_or(Vec3::Y)
}

/// The surface on a ray from a point inside the body.
fn cast(field: impl Fn(Vec3) -> f32, from: Vec3, ray: Vec3) -> Vec3 {
    let (mut lo, mut hi) = (0., 3.);
    for _ in 0..20 {
        let mid = 0.5 * (lo + hi);
        if field(from + ray * mid) < 0. {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    from + ray * lo
}

impl Body {
    /// Bonnet, doors and boot with the wings blended in.
    fn shell(&self, p: Vec3) -> f32 {
        let q = vec3(p.x.abs(), p.y, p.z);
        // z, half width, top, underside, squareness of the section
        let [_, wide, top, low, square] = spline(
            &[
                [-2.00, 0.50, self.deck[2], 0.36, 3.0],
                [-1.80, 0.60, self.deck[1], 0.28, 3.2],
                [-1.45, 0.67, self.deck[0], 0.24, 3.6],
                [-1.00, 0.71, 0.935, 0.225, 4.6],
                [-0.30, 0.735, 0.945, 0.22, 5.0],
                [0.40, 0.730, 0.945, 0.22, 5.0],
                [0.80, 0.64, 0.940, 0.22, 4.0],
                [1.20, 0.52, 0.920, 0.24, 3.0],
                [1.60, 0.43, 0.885, 0.26, 2.7],
                [1.95, 0.385, 0.825, 0.29, 2.6],
            ],
            q.z,
        );
        let hull = pod(
            q - vec3(0., 0.5 * (top + low), 0.),
            vec3(wide, 0.5 * (top - low), 1.97),
            square,
            if q.z > 0. { 7. } else { 5.5 },
        );
        // An apron closes the body under the grille.
        let apron = pod(q - vec3(0., 0.38, 1.0), vec3(0.64, 0.15, 0.80), 3., 4.);
        let hull = smooth_min(hull, apron, 0.10);
        // The front wing stands up to the lamp and sinks into the door behind it.
        let fall = ((0.95 - q.z) / 0.95).clamp(0., 1.);
        let front = pod(
            q - vec3(0.595 - 0.02 * fall, 0.545 - 0.10 * fall * fall, 0.99),
            vec3(0.195, 0.285, 0.92),
            2.3,
            3.2,
        );
        let lamp = vec3(HEADLAMP.x * HALF_WIDTH, HEADLAMP.y, LAMP_FACE - 0.42);
        let front = smooth_min(front, pod(q - lamp, vec3(0.126, 0.126, 0.37), 2., 7.), 0.07);
        let fall = ((-1.35 - q.z) / 0.65).clamp(0., 1.);
        let rear = pod(
            q - vec3(0.600 - 0.015 * fall, 0.545 + 0.02 * fall, -1.27),
            vec3(0.190, 0.285, 0.735),
            2.3,
            2.9,
        );
        let valley = 0.10 - 0.04 * ((q.z - 1.5) / 0.35).clamp(0., 1.);
        smooth_min(hull, smooth_min(front, rear, 0.05), valley)
    }

    fn rear_line(&self, y: f32) -> f32 {
        let t = ((y - SCUTTLE) / (self.roof - SCUTTLE)).clamp(-0.15, 1.);
        let bow = t.signum() * t.abs().powf(self.back[2]);
        self.back[0] + (self.back[1] - self.back[0]) * bow
    }

    /// Roof, pillars and glass.
    fn cabin(&self, p: Vec3) -> f32 {
        let x = p.x.abs();
        let t = (p.y - SCUTTLE) / (self.roof - SCUTTLE);
        let narrow = self.taper * (-p.z - 0.3).max(0.).powi(2);
        let side = x - (CABIN[0] + (CABIN[1] - CABIN[0]) * t - narrow + 0.035 * t * (1. - t));
        let wrap = (x / 0.6).powi(2);
        let front = (p.z - (SCREEN[0] + (SCREEN[1] - SCREEN[0]) * t - SCREEN[2] * wrap)) * 0.78;
        let rear = (self.rear_line(p.y) + 0.10 * wrap - p.z) * 0.78;
        let crown = self.roof
            - 0.045 * (x / 0.5).powi(2)
            - 0.045 * ((p.z + 0.25) / 0.75).powi(2) * if self.rack { 0.35 } else { 1. };
        let walls = smooth_max(side, smooth_max(front, rear, 0.05), 0.11);
        smooth_max(walls, p.y - crown, 0.19)
    }

    fn surface(&self, p: Vec3) -> f32 {
        // Behind, it runs on just under the shell, which is drawn by itself. Ahead of
        // that the cabin stands straight on the doors and the bonnet.
        let broad = ((-0.5 - p.z) / 0.6).clamp(0., 1.);
        let broad = broad * broad * (3. - 2. * broad);
        let (cabin, shell) = (self.cabin(p), self.shell(p));
        let fillet = 0.035 + (self.fillet - 0.035) * broad;
        let sink = 0.10 - 0.097 * broad + 0.3 * (cabin - shell - fillet).max(0.);
        smooth_min(cabin, shell + sink, fillet)
    }

    /// The flank of the body, looked for from inside the wing.
    fn beside(&self, side: f32, y: f32, z: f32) -> Vec3 {
        cast(|p| self.shell(p), vec3(side * 0.56, y, z), Vec3::X * side)
    }

    fn mesh(&self) -> MeshData {
        let mut m = MeshData::new();
        self.panels(&mut m);
        for side in [-1., 1.] {
            self.arches(&mut m, side);
            self.brightwork(&mut m, side);
            for (axle, part) in [(AXLE, 2.), (-AXLE, 3.)] {
                wheel(&mut m, vec3(side * 0.655, TYRE, axle), side, part);
            }
            self.headlamp(&mut m, side);
            self.tail_lamp(&mut m, side);
        }
        self.grille(&mut m);
        bumper(&mut m, 1.);
        bumper(&mut m, -1.);
        self.plates(&mut m);
        if self.rack {
            self.luggage(&mut m);
        }
        m
    }

    fn panels(&self, m: &mut MeshData) {
        // Steps close up over the crown of the wing and the valley beside the bonnet.
        let half = [
            -90., -60., -38., -22., -12., -6., 0., 7., 14., 20., 25., 29., 32.5, 35.5, 38., 40.5,
            43., 46., 50., 56., 64., 74.,
        ];
        let around: Vec<f32> = half
            .iter()
            .copied()
            .chain([90.])
            .chain(half[1..].iter().rev().map(|a| 180. - a))
            .collect();
        let rows = stations(
            -1.42,
            1.42,
            24,
            &[
                8., 16., 23., 29., 33.5, 37.5, 41.5, 46., 52., 60., 70., 80., 90.,
            ],
        );
        shrink(
            m,
            |p| self.shell(p),
            0.32,
            &rows,
            &around,
            |_, z, _| z,
            |m, p, n| {
                m.push_vert(
                    p,
                    n,
                    Vec2::from(self.doors),
                    0xffffff,
                    [self.lid, 0., 0., 0.],
                );
            },
        );
        let around: Vec<f32> = [-14., 0., 9., 18., 26., 33., 39., 44., 50., 58., 68., 79.]
            .into_iter()
            .chain([
                90., 101., 112., 122., 130., 136., 141., 147., 154., 162., 171., 180., 194.,
            ])
            .collect();
        // The rings lean with the windscreen and the rear window, so that a pillar
        // keeps to the same few of them from the scuttle to the roof.
        let [deck, top, bow] = self.back;
        let (tail, nose) = (deck + 0.35, 0.35);
        let slide = |sine: f32, z: f32, lean: f32| {
            let t = (sine / 0.7).clamp(0., 1.);
            let (rear, front) = ((top - deck) * t.powf(bow), (SCREEN[1] - SCREEN[0]) * t);
            z + (rear + (front - rear) * (z - tail) / (nose - tail)) * lean.cos()
        };
        let fan = [
            5., 10., 14., 17., 20., 23., 26., 30., 35., 42., 52., 65., 78., 90.,
        ];
        let rows = stations(tail, nose, 6, &fan);
        // The cabin starts under the scuttle, out of sight inside the body.
        shrink(
            m,
            |p| self.surface(p),
            0.86,
            &rows,
            &around,
            slide,
            |m, p, n| {
                let from = vec2(p.z - self.rear_line(p.y), self.roof - p.y);
                m.push_vert(p, n, from, 0xffffff, [self.doors[0], self.doors[1], 7., 0.]);
            },
        );
    }

    /// A lip around the wheel opening and the dark well behind it.
    fn arches(&self, m: &mut MeshData, side: f32) {
        for axle in [AXLE, -AXLE] {
            let at = |a: f32, r: f32| {
                let (s, c) = a.sin_cos();
                (TYRE + s * r, axle + c * r)
            };
            let low = ((0.255 - TYRE) / ARCH).asin();
            let steps = 22;
            let rim: Vec<(Vec3, Vec3)> = (0..=steps)
                .map(|i| {
                    let a = low + (PI - 2. * low) * i as f32 / steps as f32;
                    let (y, z) = at(a, ARCH - 0.002);
                    let p = self.beside(side, y, z);
                    (p, Vec3::X * side)
                })
                .collect();
            sweep(m, &rim, &oval(0.013, 0.011, 6), true, PAINT, 1.);
            let mut ring = |r0: f32, x0: Option<f32>, r1: f32, x1: Option<f32>| {
                let base = m.vertices.len() as u32;
                for i in 0..=steps {
                    let a = low + (PI - 2. * low) * i as f32 / steps as f32;
                    for (r, x) in [(r0, x0), (r1, x1)] {
                        let (y, z) = at(a, r);
                        let x = x.unwrap_or_else(|| self.beside(side, y, z).x.abs());
                        let n = vec3(0., TYRE - y, axle - z);
                        trim(m, vec3(side * x, y, z), n, SHADOW, 1.);
                    }
                    if i < steps {
                        let j = base + 2 * i as u32;
                        m.indices
                            .extend_from_slice(&[j, j + 1, j + 3, j, j + 3, j + 2]);
                    }
                }
            };
            ring(ARCH, None, ARCH, Some(0.45));
            ring(ARCH, Some(0.45), 0.01, Some(0.45));
        }
    }

    /// Side spear, sill, door handles and mirror.
    fn brightwork(&self, m: &mut MeshData, side: f32) {
        let drape = |y: f32, z: f32, out: f32| {
            let p = self.beside(side, y, z);
            let n = gradient(|p| self.shell(p), p);
            (p + n * out, n)
        };
        let run = |from: f32, to: f32, n: usize, y: &dyn Fn(f32) -> f32| -> Vec<(Vec3, Vec3)> {
            (0..=n)
                .map(|i| {
                    let z = from + (to - from) * i as f32 / n as f32;
                    drape(y(z), z, 0.001)
                })
                .collect()
        };
        // The spear dips gently from the lamp to the door and lifts over the back wheel.
        let spear = run(1.70, -1.76, 30, &|z| 0.725 - 0.022 * (z * 0.9).cos());
        sweep(m, &spear, &oval(0.011, 0.008, 6), true, CHROME, 1.);
        let sill = run(0.86, -0.86, 12, &|_| 0.285);
        sweep(m, &sill, &oval(0.017, 0.009, 6), true, CHROME, 1.);
        let mut doors = self.doors.to_vec();
        doors.dedup();
        for rear in doors {
            let grip: Vec<_> = [0., 0.1, 0.5, 0.9, 1.]
                .into_iter()
                .map(|t: f32| {
                    let lift = if (0.05..0.95).contains(&t) {
                        0.030
                    } else {
                        0.002
                    };
                    drape(0.815, rear + 0.045 + 0.15 * t, lift)
                })
                .collect();
            sweep(m, &grip, &oval(0.011, 0.008, 6), false, CHROME, 1.);
        }
        // A round mirror on a stalk, ahead of the door.
        let (foot, _) = drape(0.885, 0.52, 0.);
        let head = vec3(side * 0.785, 0.985, 0.50);
        let paint = [CHROME.1, CHROME.2, 1., 0.];
        m.tube(foot, head, 0.010, 0.007, 6, CHROME.0, 0., paint, paint);
        lathe(
            m,
            head,
            Quat::from_rotation_y(PI + side * 0.10),
            Vec2::ONE,
            14,
            &[
                (-0.034, 0.002, CHROME),
                (-0.028, 0.028, CHROME),
                (-0.010, 0.052, CHROME),
                (0.006, 0.059, CHROME),
                (0.012, 0.055, CHROME),
                (0.010, 0.050, Coat(0xaab2bc, 0.04, 0.9)),
                (0.010, 0.0, Coat(0xaab2bc, 0.04, 0.9)),
            ],
            1.,
        );
    }

    /// A deep chrome rim and a domed lens on the blunt end of the wing.
    fn headlamp(&self, m: &mut MeshData, side: f32) {
        let at = vec3(side * HEADLAMP.x * HALF_WIDTH, HEADLAMP.y, LAMP_FACE);
        let lens = Coat(0xffe2ae, 0.08, 0.);
        lathe(
            m,
            at,
            Quat::IDENTITY,
            Vec2::ONE,
            22,
            &[
                (-0.085, 0.118, CHROME),
                (-0.060, 0.130, CHROME),
                (-0.020, 0.133, CHROME),
                (0.012, 0.126, CHROME),
                (0.022, 0.116, CHROME),
                (0.014, 0.106, CHROME),
                (-0.006, 0.103, CHROME),
            ],
            1.,
        );
        lathe(
            m,
            at,
            Quat::IDENTITY,
            Vec2::ONE,
            22,
            &[
                (-0.006, 0.104, lens),
                (0.014, 0.086, lens),
                (0.028, 0.046, lens),
                (0.033, 0.0, lens),
            ],
            5.,
        );
        // Parking lamp below, in its own small rim.
        let low = cast(|p| self.shell(p), vec3(side * 0.57, 0.515, 1.5), Vec3::Z);
        lathe(
            m,
            low,
            Quat::IDENTITY,
            Vec2::ONE,
            12,
            &[
                (-0.02, 0.036, CHROME),
                (0.008, 0.036, CHROME),
                (0.010, 0.029, CHROME),
                (0.014, 0.024, Coat(0xc98a3c, 0.10, 0.)),
                (0.022, 0.0, Coat(0xc98a3c, 0.10, 0.)),
            ],
            1.,
        );
    }

    fn tail_lamp(&self, m: &mut MeshData, side: f32) {
        let at = vec3(side * TAIL_LAMP.x * HALF_WIDTH, TAIL_LAMP.y, -HALF_LENGTH);
        let back = Quat::from_rotation_y(PI);
        let tall = vec2(0.74, 1.12);
        lathe(
            m,
            at,
            back,
            tall,
            20,
            &[
                (-0.36, 0.020, PAINT),
                (-0.24, 0.066, PAINT),
                (-0.10, 0.083, PAINT),
                (-0.030, 0.085, PAINT),
            ],
            1.,
        );
        lathe(
            m,
            at,
            back,
            tall,
            20,
            &[
                (-0.032, 0.086, CHROME),
                (-0.022, 0.092, CHROME),
                (0.010, 0.092, CHROME),
                (0.020, 0.085, CHROME),
                (0.018, 0.076, CHROME),
                (0.004, 0.071, CHROME),
            ],
            1.,
        );
        let lens = Coat(0xff2218, 0.08, 0.);
        lathe(
            m,
            at,
            back,
            tall,
            20,
            &[
                (0.004, 0.072, lens),
                (0.022, 0.062, lens),
                (0.036, 0.040, lens),
                (0.042, 0.0, lens),
            ],
            6.,
        );
    }

    /// Chrome mouth with upright bars, bonnet strip and mascot.
    fn grille(&self, m: &mut MeshData) {
        let face = |x: f32, y: f32, out: f32| {
            let p = cast(|p| self.shell(p), vec3(x, y, 1.3), Vec3::Z);
            (p + Vec3::Z * out, Vec3::Z)
        };
        let [wide, tall, mid] = GRILLE;
        let edge = |a: f32| {
            let (s, c) = a.sin_cos();
            let q = |v: f32| v.signum() * v.abs().powf(0.72);
            // The lower lip is flatter than the brow.
            vec2(
                q(c) * wide,
                mid + q(s) * tall * if s < 0. { 0.86 } else { 1. },
            )
        };
        let n = 32;
        let mut rim: Vec<_> = (0..n)
            .map(|i| {
                let e = edge(i as f32 * TAU / n as f32);
                face(e.x, e.y, 0.008)
            })
            .collect();
        rim.push(rim[0]);
        sweep(m, &rim, &oval(0.019, 0.020, 8), false, CHROME, 1.);
        for i in -7i32..=7 {
            let x = i as f32 * 0.0415;
            let reach = (1. - (x / wide).abs().powf(2.78)).powf(0.36) * tall;
            let bar: Vec<_> = (0..=4)
                .map(|k| {
                    let t = k as f32 / 4.;
                    face(x, mid - 0.86 * reach + 1.86 * reach * t, 0.010)
                })
                .collect();
            sweep(m, &bar, &oval(0.0075, 0.014, 6), false, CHROME, 1.);
        }
        let brow: Vec<_> = (0..=8)
            .map(|k| face((k as f32 / 4. - 1.) * wide * 0.96, mid + 0.012, 0.016))
            .collect();
        sweep(m, &brow, &oval(0.010, 0.016, 6), false, CHROME, 1.);

        let over = |z: f32, out: f32| {
            let p = cast(|p| self.shell(p), vec3(0., 0.5, z), Vec3::Y);
            let n = gradient(|p| self.shell(p), p);
            (p + n * out, n)
        };
        let strip: Vec<_> = (0..=12)
            .map(|k| over(0.92 + k as f32 * 0.073, 0.001))
            .collect();
        sweep(m, &strip, &oval(0.009, 0.010, 6), true, CHROME, 1.);
        let (nose, lean) = over(1.60, 0.022);
        lathe(
            m,
            nose,
            Quat::from_rotation_arc(Vec3::Y, lean),
            vec2(0.55, 0.9),
            10,
            &[
                (-0.17, 0.003, CHROME),
                (-0.09, 0.018, CHROME),
                (0.0, 0.028, CHROME),
                (0.05, 0.022, CHROME),
                (0.085, 0.002, CHROME),
            ],
            1.,
        );
        // Wipers lie on the foot of the windscreen.
        for x in [-0.30, 0.10] {
            let on = |x: f32, y: f32| {
                let p = cast(|p| self.cabin(p), vec3(x, y, -0.2), Vec3::Z);
                (p + vec3(0., 0.006, 0.010), vec3(0., 0.5, 0.85))
            };
            let blade: Vec<_> = (0..=4)
                .map(|k| {
                    let t = k as f32 / 4.;
                    on(x + 0.27 * t, 0.968 + 0.05 * t)
                })
                .collect();
            sweep(m, &blade, &oval(0.0045, 0.006, 4), false, STEEL, 1.);
        }
    }

    fn plates(&self, m: &mut MeshData) {
        // Behind, the plate sits under a chrome lamp on the lid. In front it hangs on
        // the bumper.
        let p = cast(|p| self.shell(p), vec3(0., 0.56, -1.0), Vec3::NEG_Z);
        let lean = Quat::from_rotation_x(0.10);
        for (at, turn) in [
            (p + vec3(0., 0., -0.022), lean * Quat::from_rotation_y(PI)),
            (vec3(0., 0.335, HALF_LENGTH + 0.125), Quat::IDENTITY),
        ] {
            let white = [0.35, 0.0, 4., 0.];
            m.box_part(at, vec3(0.215, 0.056, 0.007), turn, 0xe9e2cf, 0., white);
            let half = vec2(0.208, 0.050);
            let corner = |x: f32, y: f32| at + turn * vec3(x * half.x, y * half.y, 0.0085);
            m.quad(
                [
                    corner(-1., -1.),
                    corner(1., -1.),
                    corner(1., 1.),
                    corner(-1., 1.),
                ],
                turn * Vec3::Z,
                [vec2(0., 0.), vec2(1., 0.), vec2(1., 1.), vec2(0., 1.)],
                0xe9e2cf,
                [0.30, 1., 4., 0.],
            );
        }
        let lamp: Vec<_> = (0..=6)
            .map(|k| {
                let x = (k as f32 / 3. - 1.) * 0.13;
                let p = cast(|p| self.shell(p), vec3(x, 0.645, -1.0), Vec3::NEG_Z);
                (p, vec3(0., 0.3, -0.95))
            })
            .collect();
        sweep(m, &lamp, &oval(0.017, 0.030, 8), true, CHROME, 1.);
        // Exhaust.
        let pipe = [STEEL.1, STEEL.2, 1., 0.];
        m.tube(
            vec3(-0.43, 0.205, -1.6),
            vec3(-0.43, 0.195, -2.06),
            0.021,
            0.021,
            8,
            STEEL.0,
            0.,
            pipe,
            pipe,
        );
    }

    fn luggage(&self, m: &mut MeshData) {
        let y = self.roof + 0.055;
        for x in [-0.37, 0.37] {
            let rail: Vec<_> = (0..=6)
                .map(|k| (vec3(x, y, -1.38 + k as f32 * 0.215), Vec3::Y))
                .collect();
            sweep(m, &rail, &oval(0.010, 0.010, 6), false, CHROME, 1.);
        }
        for k in 0..6 {
            let z = -1.36 + k as f32 * 0.25;
            let bar = vec3(0.38, 0.008, 0.016);
            let wood = [0.5, 0., 1., 0.];
            m.box_part(
                vec3(0., y - 0.012, z),
                bar,
                Quat::IDENTITY,
                0x6a4526,
                0.,
                wood,
            );
            for x in [-0.37, 0.37] {
                let foot = vec3(x, y - 0.035, z);
                m.box_part(
                    foot,
                    vec3(0.008, 0.04, 0.008),
                    Quat::IDENTITY,
                    0x8f959d,
                    0.,
                    wood,
                );
            }
        }
        for (at, half, turn, colour) in [
            (
                vec3(-0.12, 0.10, -0.95),
                vec3(0.22, 0.095, 0.33),
                0.05,
                0x6b3a20,
            ),
            (
                vec3(0.02, 0.085, -0.34),
                vec3(0.28, 0.080, 0.20),
                -0.07,
                0x2f4238,
            ),
        ] {
            let q = Quat::from_rotation_y(turn);
            let at = at + Vec3::Y * y;
            let case = |p: Vec3| pod(q.inverse() * (p - at), half, 9., 9.);
            let ends = [14., 27., 36., 45., 56., 72., 90.];
            // Rays gather at the four rounded corners.
            let around: Vec<f32> = (0..16)
                .map(|i| {
                    let t = (i / 4) as f32 * FRAC_PI_2 + [0.40, 0.68, 0.89, 1.17][i % 4];
                    (half.y * t.sin())
                        .atan2(at.x + half.x * t.cos())
                        .to_degrees()
                })
                .collect();
            let rows = stations(at.z - 0.5 * half.z, at.z + 0.5 * half.z, 1, &ends);
            shrink(
                m,
                case,
                at.y,
                &rows,
                &around,
                |_, z, _| z,
                |m, p, n| {
                    trim(m, p, n, Coat(colour, 0.42, 0.), 1.);
                },
            );
            for z in [-0.5, 0.5] {
                let from = vec3(0., at.y, at.z + z * half.z);
                let strap: Vec<_> = (0..=16)
                    .map(|i| {
                        let (s, c) = around[i % 16].to_radians().sin_cos();
                        let p = cast(case, from, vec3(c, s, 0.));
                        (p, gradient(case, p))
                    })
                    .collect();
                sweep(
                    m,
                    &strap,
                    &oval(0.014, 0.005, 4),
                    false,
                    Coat(0x24160d, 0.5, 0.),
                    1.,
                );
            }
        }
    }
}

fn trim(m: &mut MeshData, p: Vec3, n: Vec3, coat: Coat, part: f32) -> u32 {
    m.push_vert(p, n, Vec2::ZERO, coat.0, [coat.1, coat.2, part, 0.])
}

/// Rows of a capsule grid: where each ring of rays starts and how far it leans.
fn stations(tail: f32, nose: f32, steps: usize, fan: &[f32]) -> Vec<(f32, f32)> {
    fan.iter()
        .rev()
        .map(|&a| (tail, -a.to_radians()))
        .chain((0..=steps).map(|i| (tail + (nose - tail) * i as f32 / steps as f32, 0.)))
        .chain(fan.iter().map(|&a| (nose, a.to_radians())))
        .collect()
}

/// Shrink a capsule grid around the axis at height `y` onto a field. `slide` moves
/// the start of a ray along the axis, given its sine, its ring and how far that leans.
fn shrink(
    m: &mut MeshData,
    field: impl Fn(Vec3) -> f32,
    y: f32,
    rows: &[(f32, f32)],
    around: &[f32],
    slide: impl Fn(f32, f32, f32) -> f32,
    vertex: impl Fn(&mut MeshData, Vec3, Vec3),
) {
    let base = m.vertices.len() as u32;
    let n = around.len() as u32;
    let closed = around[around.len() - 1] - around[0] > 300.;
    let cells = if closed { n } else { n - 1 };
    for &(z, lean) in rows {
        for a in around {
            let (s, c) = a.to_radians().sin_cos();
            let ray = vec3(c * lean.cos(), s * lean.cos(), lean.sin());
            let p = cast(&field, vec3(0., y, slide(s, z, lean)), ray);
            vertex(m, p, gradient(&field, p));
        }
    }
    for r in 0..rows.len() as u32 - 1 {
        for i in 0..cells {
            let (a, b) = (base + r * n + i, base + r * n + (i + 1) % n);
            // At the two poles one side of each cell has no length.
            if r > 0 {
                m.indices.extend_from_slice(&[a, a + n, b]);
            }
            if r + 2 < rows.len() as u32 {
                m.indices.extend_from_slice(&[b, a + n, b + n]);
            }
        }
    }
}

/// Section of a moulding: half width along the surface and height above it.
fn oval(wide: f32, high: f32, sides: usize) -> Vec<Vec2> {
    (0..sides)
        .map(|i| {
            let (s, c) = (i as f32 * TAU / sides as f32).sin_cos();
            vec2(c * wide, s * high)
        })
        .collect()
}

/// Run a closed section along a path of points and outward directions. Mouldings
/// run out to a point.
fn sweep(
    m: &mut MeshData,
    path: &[(Vec3, Vec3)],
    section: &[Vec2],
    pointed: bool,
    coat: Coat,
    part: f32,
) {
    let base = m.vertices.len() as u32;
    let (n, last) = (section.len(), path.len() - 1);
    let ring = path[0].0.distance(path[last].0) < 1e-4;
    for (i, &(p, out)) in path.iter().enumerate() {
        let (a, b) = match i {
            _ if ring && (i == 0 || i == last) => (last - 1, 1),
            _ => (i.saturating_sub(1), (i + 1).min(last)),
        };
        let along = (path[b].0 - path[a].0).normalize_or(Vec3::Z);
        let out = (out - along * out.dot(along)).normalize_or(Vec3::Y);
        let across = along.cross(out);
        for (k, q) in section.iter().enumerate() {
            let d = section[(k + 1) % n] - section[(k + n - 1) % n];
            let normal = across * d.y - out * d.x;
            let q = *q
                * if pointed && (i == 0 || i == last) {
                    0.15
                } else {
                    1.
                };
            trim(m, p + across * q.x + out * q.y, normal, coat, part);
        }
    }
    let n = n as u32;
    for i in 0..last as u32 {
        for k in 0..n {
            let (a, b) = (base + i * n + k, base + i * n + (k + 1) % n);
            m.indices.extend_from_slice(&[a, b, b + n, a, b + n, a + n]);
        }
    }
    if !ring {
        for i in [0, last as u32] {
            for k in 1..n - 1 {
                let a = base + i * n;
                m.indices.extend_from_slice(&[a, a + k, a + k + 1]);
            }
        }
    }
}

/// Turn a profile of `(along, radius)` around +Z, then place it with `turn`.
fn lathe(
    m: &mut MeshData,
    at: Vec3,
    turn: Quat,
    squash: Vec2,
    sides: u32,
    profile: &[(f32, f32, Coat)],
    part: f32,
) {
    let base = m.vertices.len() as u32;
    let last = profile.len() - 1;
    for (i, &(z, r, coat)) in profile.iter().enumerate() {
        let (a, b) = (&profile[i.saturating_sub(1)], &profile[(i + 1).min(last)]);
        let slope = vec2(b.0 - a.0, b.1 - a.1).normalize_or(Vec2::X);
        for k in 0..sides {
            let (s, c) = (k as f32 * TAU / sides as f32).sin_cos();
            let n = vec3(c * slope.x / squash.x, s * slope.x / squash.y, -slope.y);
            let p = vec3(c * r * squash.x, s * r * squash.y, z);
            trim(m, at + turn * p, turn * n, coat, part);
        }
    }
    for i in 0..last as u32 {
        for k in 0..sides {
            let (a, b) = (base + i * sides + k, base + i * sides + (k + 1) % sides);
            m.indices.extend_from_slice(&[a, b, a + sides]);
            if profile[i as usize + 1].1 > 0. {
                m.indices.extend_from_slice(&[b, b + sides, a + sides]);
            }
        }
    }
}

/// A cross-ply tyre on a painted steel wheel with a chrome hub cap.
fn wheel(m: &mut MeshData, at: Vec3, side: f32, part: f32) {
    lathe(
        m,
        at,
        Quat::from_rotation_y(side * FRAC_PI_2),
        Vec2::ONE,
        26,
        &[
            (-0.072, 0.20, RUBBER),
            (-0.076, 0.270, RUBBER),
            (-0.060, 0.305, RUBBER),
            (-0.030, TYRE, RUBBER),
            (0.030, TYRE, RUBBER),
            (0.058, 0.306, RUBBER),
            (0.076, 0.275, RUBBER),
            (0.078, 0.245, RUBBER),
            (0.066, 0.214, RUBBER),
            (0.070, 0.212, CHROME),
            (0.064, 0.202, CHROME),
            (0.050, 0.198, PAINT),
            (0.030, 0.178, PAINT),
            (0.034, 0.140, PAINT),
            (0.044, 0.120, PAINT),
            (0.048, 0.118, CHROME),
            (0.066, 0.108, CHROME),
            (0.082, 0.070, CHROME),
            (0.086, 0.032, CHROME),
            (0.094, 0.026, CHROME),
            (0.098, 0.0, CHROME),
        ],
        part,
    );
}

/// A bowed chrome blade that wraps the corners, with two overriders.
fn bumper(m: &mut MeshData, end: f32) {
    let n = 22;
    let blade: Vec<_> = (0..=n)
        .map(|i| {
            let a = (i as f32 / n as f32 - 0.5) * PI * 1.02;
            let (s, c) = a.sin_cos();
            let x = s.signum() * s.abs().powf(0.62) * 0.80;
            let z = c.max(0.).powf(0.38) * 0.30;
            (
                vec3(x, 0.405, end * (HALF_LENGTH - 0.215 + z)),
                vec3(s.powi(5) * 1.2, 0., end * c.max(0.02)),
            )
        })
        .collect();
    // Two rolls with a crease between them.
    let section = [
        vec2(0.062, -0.012),
        vec2(0.062, 0.010),
        vec2(0.048, 0.030),
        vec2(0.022, 0.036),
        vec2(0.000, 0.026),
        vec2(-0.022, 0.036),
        vec2(-0.048, 0.030),
        vec2(-0.062, 0.010),
        vec2(-0.062, -0.012),
    ];
    sweep(m, &blade, &section, false, CHROME, 1.);
    for x in [-0.37, 0.37] {
        lathe(
            m,
            vec3(x, 0.415, end * (HALF_LENGTH + 0.095)),
            Quat::from_rotation_x(-FRAC_PI_2),
            vec2(0.85, 1.),
            12,
            &[
                (-0.085, 0.004, CHROME),
                (-0.072, 0.030, CHROME),
                (-0.030, 0.043, CHROME),
                (0.030, 0.041, CHROME),
                (0.078, 0.030, CHROME),
                (0.098, 0.014, CHROME),
                (0.102, 0.0, CHROME),
            ],
            1.,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shader_measures_match() {
        let source = include_str!("../townlife.wgsl");
        for line in [
            format!("const CAR_WIDE = {HALF_WIDTH};"),
            format!("const CAR_AXLE = {AXLE};"),
            format!("const CAR_ARCH = vec2f({TYRE}, {ARCH});"),
            format!("const CAR_SCUTTLE = {SCUTTLE};"),
            format!(
                "const CAR_SCREEN = vec3f({}, {}, {});",
                SCREEN[0], SCREEN[1], SCREEN[2]
            ),
            format!("const CAR_CABIN = vec2f({}, {});", CABIN[0], CABIN[1]),
            format!(
                "const CAR_GRILLE = vec3f({}, {}, {});",
                GRILLE[0], GRILLE[1], GRILLE[2]
            ),
            format!(
                "const CAR_HEADLAMP = vec2f({}, {});",
                HEADLAMP.x, HEADLAMP.y
            ),
            format!(
                "const CAR_TAIL_LAMP = vec2f({}, {});",
                TAIL_LAMP.x, TAIL_LAMP.y
            ),
        ] {
            assert!(source.contains(&line), "townlife.wgsl needs `{line}`");
        }
    }

    #[test]
    fn bodies_are_sound_and_affordable() {
        for (i, m) in car_meshes().iter().enumerate() {
            let triangles = m.indices.len() / 3;
            assert!(triangles < 20_000, "body {i} has {triangles} triangles");
            let (mut lo, mut hi) = (Vec3::MAX, Vec3::MIN);
            for v in &m.vertices {
                let p = Vec3::from(v.position);
                let n = Vec3::from(v.normal);
                assert!(
                    p.is_finite() && (n.length() - 1.).abs() < 1e-3,
                    "body {i}: {p} {n}"
                );
                lo = lo.min(p);
                hi = hi.max(p);
            }
            assert!(lo.y.abs() < 0.004, "body {i} stands at {}", lo.y);
            // The lanes of the plan leave 0.84 m, and the mirrors clear a walker.
            assert!(hi.x < 0.90 && lo.x > -0.90, "body {i} is {lo} to {hi}");
            assert!(hi.z < 2.2 && lo.z > -2.2, "body {i} is {lo} to {hi}");
        }
    }
}
