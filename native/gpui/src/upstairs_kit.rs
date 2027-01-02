//! Joinery that the upper storey repeats, and the furniture of its rooms. Walls,
//! marble and books are boxes, because the renderer has its cheapest pass for
//! those and a mesh never takes it. Meshes are left for the thin curved work, and
//! have only the faces that somebody can see.
use super::*;
use dream_scenery::{
    Part,
    design::{Design, Material},
};

/// One mesh, which takes its paint from each place it stands. A flat bar is drawn
/// in the XY plane, and Z is its depth.
struct Stock(Part);

impl Stock {
    fn new() -> Self {
        Self(Part {
            material: "canvas".into(),
            color: [1.; 4],
            roughness: 0.5,
            metal: 0.,
            emission: 0.,
            vertices: vec![],
            indices: vec![],
        })
    }
    fn done(self) -> Rc<Asset> {
        Rc::new(Asset {
            parts: vec![self.0],
            boxes: vec![],
        })
    }
    fn quad(&mut self, corners: [Vec3; 4], normals: [Vec3; 4], uv: [Vec2; 4]) {
        let part = &mut self.0;
        let base = part.vertices.len() as u32;
        for ((p, n), uv) in corners.into_iter().zip(normals).zip(uv) {
            part.vertices.push(dream_scenery::Vertex {
                position: p.to_array(),
                normal: n.to_array(),
                uv: uv.to_array(),
            });
        }
        let front = (corners[1] - corners[0])
            .cross(corners[2] - corners[0])
            .dot(normals[0])
            > 0.;
        let order = if front {
            [0, 1, 2, 0, 2, 3]
        } else {
            [0, 2, 1, 0, 3, 2]
        };
        part.indices.extend(order.map(|i| base + i));
    }
    /// The faces of a box whose outward normal passes `shown`.
    fn cuboid(&mut self, mid: Vec3, size: Vec3, shown: impl Fn(Vec3) -> bool) {
        for axis in [Vec3::X, Vec3::Y, Vec3::Z] {
            let u = if axis == Vec3::X { Vec3::Z } else { Vec3::X };
            let v = axis.cross(u).abs();
            for n in [axis, -axis].into_iter().filter(|&n| shown(n)) {
                let q = [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)]
                    .map(|(a, b)| (n + u * a + v * b) * size * 0.5);
                self.quad(
                    q.map(|q| mid + q),
                    [n; 4],
                    q.map(|q| vec2((mid + q).dot(u), (mid + q).dot(v))),
                );
            }
        }
    }
    /// A bar bent along points with their outward normals. The path is its
    /// inner edge.
    fn ribbon(&mut self, path: &[(Vec2, Vec2)], wide: f32, deep: f32) {
        let mut along = 0.;
        for pair in path.windows(2) {
            let [(a, na), (b, nb)] = [pair[0], pair[1]];
            let (c, d) = (a + na * wide, b + nb * wide);
            let uv = [vec2(along, 0.), vec2(along + a.distance(b), 0.)];
            along = uv[1].x;
            let uv = [uv[0], uv[1], uv[1] + Vec2::Y * wide, uv[0] + Vec2::Y * wide];
            for z in [-0.5, 0.5] {
                let face = [a, b, d, c].map(|p| p.extend(z * deep));
                self.quad(face, [Vec3::Z * z.signum(); 4], uv);
            }
            for (p, q, side) in [(a, b, -1.), (c, d, 1.)] {
                let (lo, hi) = (-0.5 * deep, 0.5 * deep);
                let edge = [p.extend(lo), q.extend(lo), q.extend(hi), p.extend(hi)];
                let (n, m) = ((na * side).extend(0.), (nb * side).extend(0.));
                self.quad(edge, [n, m, m, n], uv);
            }
        }
    }
    fn stick(&mut self, a: Vec2, b: Vec2, wide: f32, deep: f32) {
        let side = (b - a).normalize().perp();
        let low = side * wide * -0.5;
        self.ribbon(&[(a + low, side), (b + low, side)], wide, deep);
    }
    /// A turned piece from its foot up, as radius and height.
    fn turn(&mut self, sides: usize, profile: &[(f32, f32)]) {
        for row in profile.windows(2) {
            let [(r0, y0), (r1, y1)] = [row[0], row[1]];
            let lean = vec2(y1 - y0, r0 - r1).normalize_or(Vec2::Y);
            for i in 0..sides {
                let [a, b] = [i, i + 1].map(|i| radial(i as f32 * TAU / sides as f32));
                let n = |out: Vec3| out * lean.x + Vec3::Y * lean.y;
                let at = |out: Vec3, r: f32, y: f32| out * r + Vec3::Y * y;
                self.quad(
                    [at(a, r0, y0), at(b, r0, y0), at(b, r1, y1), at(a, r1, y1)],
                    [n(a), n(b), n(b), n(a)],
                    [Vec2::ZERO; 4],
                );
            }
        }
    }
}

/// The intrados of an arch and its outward normal, from right to left.
fn curve([half, spring, rise]: [f32; 3]) -> impl Iterator<Item = (Vec2, Vec2)> {
    (0..=20).map(move |i| {
        let (sin, cos) = (PI * i as f32 / 20.).sin_cos();
        let out = vec2(cos / half, sin / rise).normalize();
        (vec2(half * cos, spring + rise * sin), out)
    })
}
/// The line of a moulded band round an opening. It laps the reveal it covers.
fn surround([half, spring, rise]: [f32; 3], foot: f32) -> Vec<(Vec2, Vec2)> {
    let (half, rise) = (half - 0.012, rise - 0.012);
    let mut line = vec![(vec2(half, foot), Vec2::X)];
    line.extend(curve([half, spring, rise]));
    line.push((vec2(-half, foot), Vec2::NEG_X));
    line
}

/// Half width, springing and rise of each opening: between the gallery and a
/// landing, from room to room, and in the outside walls.
pub(super) const ARCH: [f32; 3] = [1.5, 1.9, 0.8];
pub(super) const DOORWAY: [f32; 3] = [1.25, 1.72, 0.72];
const WINDOW: [f32; 3] = [0.88, 2.02, 0.70];
const SILL: f32 = 0.66;
/// Middle of the board in the foot of each window.
pub(super) const LEDGE: Vec3 = vec3(0., SILL - 0.02, 0.);
pub(super) const BAY: f32 = 2.305;

/// A wall in the XY plane with an arched hole in it, and its two faces.
pub(super) struct Wall {
    pub lo: Vec2,
    pub hi: Vec2,
    pub x: f32,
    pub sill: f32,
    pub arch: [f32; 3],
    pub deep: [f32; 2],
}
/// From the gallery to a landing.
pub(super) const SCREEN: Wall = Wall {
    lo: vec2(-LANDING, 0.),
    hi: vec2(LANDING, CROWN - GALLERY),
    x: 0.,
    sill: 0.,
    arch: ARCH,
    deep: [-0.16, 0.16],
};
/// From room to room.
pub(super) const PARTITION: Wall = Wall {
    lo: vec2((ROOMS - FAR) * 0.5, 0.),
    hi: vec2((FAR - ROOMS) * 0.5, CEILING - SUITE),
    x: DOOR - (ROOMS + FAR) * 0.5,
    sill: 0.,
    arch: DOORWAY,
    deep: [-0.13, 0.13],
};
/// One skin of an outside wall, a window wide.
pub(super) const SKIN: Wall = Wall {
    lo: vec2(-BAY * 0.5, 0.),
    hi: vec2(BAY * 0.5, CEILING - SUITE + SLAB),
    x: 0.,
    sill: SILL,
    arch: WINDOW,
    deep: [0., 0.16],
};

pub(super) struct Kit {
    pub rail: Rc<Asset>,
    pub newel: Rc<Asset>,
    pub corbel: Rc<Asset>,
    pub arch_trim: Rc<Asset>,
    pub bay_trim: Rc<Asset>,
    pub partition_trim: Rc<Asset>,
    /// Each piece in the velvet of the west rooms and of the east ones.
    pub furniture: BTreeMap<String, [Rc<Asset>; 2]>,
}
thread_local! {pub(super) static KIT: Kit = Kit::new();}

impl Kit {
    fn new() -> Self {
        let band = |arch, wide, deep| {
            let mut m = Stock::new();
            m.ribbon(&surround(arch, 0.), wide, deep);
            m.done()
        };
        Self {
            rail: rail(),
            newel: newel(),
            corbel: corbel(),
            arch_trim: band(ARCH, 0.13, 0.39),
            bay_trim: window(),
            partition_trim: band(DOORWAY, 0.13, 0.34),
            furniture: furniture(),
        }
    }
}

/// One bay of a balustrade: a sunburst of three ribs, for the marble rails.
fn rail() -> Rc<Asset> {
    let mut m = Stock::new();
    // The next bay hides the ends.
    let open = |n: Vec3| n.x == 0.;
    m.cuboid(vec3(0., 0.938, 0.), vec3(1., 0.024, 0.06), |n| {
        open(n) && n.y <= 0.
    });
    m.cuboid(vec3(0., 0.122, 0.), vec3(1., 0.024, 0.05), |n| {
        open(n) && n.y >= 0.
    });
    m.cuboid(vec3(-0.5, 0.53, 0.), vec3(0.028, 0.8, 0.028), |n| n.y == 0.);
    let hub = vec2(0., 0.134);
    for (r, n) in [(0.452, 14), (0.312, 10), (0.152, 6)] {
        let rib: Vec<_> = (0..=n)
            .map(|i| Vec2::from_angle(PI * i as f32 / n as f32))
            .map(|out| (hub + out * r, out))
            .collect();
        m.ribbon(&rib, 0.018, 0.026);
    }
    for i in 1..8 {
        // Each ray runs on to the handrail or the next upright.
        let out = Vec2::from_angle(PI * i as f32 / 8.);
        let tip = (0.79 / out.y).min(0.49 / out.x.abs());
        m.stick(hub + out * 0.16, hub + out * tip, 0.012, 0.012);
    }
    m.done()
}

/// The inlay of a marble post, and the turned ball on it.
fn newel() -> Rc<Asset> {
    let mut m = Stock::new();
    for (wide, axis) in [
        (vec3(0.212, 0.66, 0.09), Vec3::X),
        (vec3(0.09, 0.66, 0.212), Vec3::Z),
    ] {
        m.cuboid(Vec3::Y * 0.54, wide, |n| n.dot(axis) != 0.);
    }
    let mut profile = vec![(0.075, 1.105), (0.03, 1.145)];
    // The ball sits down on its neck.
    profile.extend(
        (0..=8)
            .map(|i| (PI * (0.12 + 0.88 * i as f32 / 8.)).sin_cos())
            .map(|(sin, cos)| (0.062 * sin, 1.235 - 0.062 * cos)),
    );
    m.turn(10, &profile);
    m.done()
}
/// A console with two scrolls. It stands out along +X and hangs below y=0.
fn corbel() -> Rc<Asset> {
    let mut m = Stock::new();
    let line = [
        (0.05, -0.62),
        (0.14, -0.605),
        (0.165, -0.55),
        (0.14, -0.49),
        (0.10, -0.455),
        (0.112, -0.36),
        (0.16, -0.28),
        (0.24, -0.215),
        (0.36, -0.17),
        (0.50, -0.15),
        (0.60, -0.14),
        (0.655, -0.10),
        (0.67, -0.05),
        (0.67, 0.),
    ]
    .map(|(x, y)| vec2(x, y));
    for pair in line.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        for z in [-0.095, 0.095] {
            let face = [a.with_x(0.), a, b, b.with_x(0.)];
            let n = Vec3::Z * f32::signum(z);
            m.quad(face.map(|p| p.extend(z)), [n; 4], face);
        }
        let n = -(b - a).perp().normalize().extend(0.);
        let strip = [
            a.extend(-0.095),
            b.extend(-0.095),
            b.extend(0.095),
            a.extend(0.095),
        ];
        m.quad(strip, [n; 4], strip.map(|p| vec2(p.z, p.y)));
    }
    m.done()
}

/// The frame and glazing bars of a window.
fn window() -> Rc<Asset> {
    let mut m = Stock::new();
    let [half, spring, rise] = WINDOW;
    m.ribbon(&surround(WINDOW, SILL), 0.08, 0.36);
    let mid = (SILL + spring) * 0.5;
    for (y, tall, deep) in [(spring, 0.05, 0.09), (mid, 0.025, 0.05)] {
        m.cuboid(Vec3::Y * y, vec3(2. * half, tall, deep), |n| n.x == 0.);
    }
    for x in [-half * 0.52, half * 0.52] {
        let size = vec3(0.03, spring - SILL, 0.06);
        m.cuboid(vec3(x, mid, 0.), size, |n| n.y == 0.);
    }
    for i in 1..5 {
        let out = Vec2::from_angle(PI * i as f32 / 5.);
        let hub = vec2(0., spring);
        m.stick(hub, hub + out * vec2(half, rise), 0.022, 0.05);
    }
    m.done()
}

fn furniture() -> BTreeMap<String, [Rc<Asset>; 2]> {
    let designs: BTreeMap<String, Design> =
        serde_json::from_str(include_str!("upstairs.json")).expect("upstairs furniture");
    designs
        .into_iter()
        .map(|(name, design)| {
            let dyed = ["#173f45", "#7c2038"].map(|hex| {
                let mut design = design.clone();
                for p in &mut design.parts {
                    if p.finish == Material::Velvet {
                        p.color = Some(hex.into());
                    }
                }
                Rc::new(design.articulated().expect("upstairs furniture"))
            });
            (name, dyed)
        })
        .collect()
}
