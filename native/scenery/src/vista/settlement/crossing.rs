//! Arched timber footbridge. The deck follows a continuous crown
//! through the bank samples. A row of sheared boxes gives the renderer,
//! picking, trains and the pedestrian solver the very same ramp.
use super::*;

pub(super) struct Span {
    center: Vec2,
    radius: f32,
    length: f32,
    level: f32,
    ends: [f32; 2],
    foot: f32,
}
impl Span {
    pub(super) fn new(f: &Field, center: Vec2, ends: [f32; 2], r: f32, min: f32) -> Self {
        Self {
            center,
            radius: r,
            length: r + 2.85,
            level: f.sea,
            ends,
            foot: min - 0.18,
        }
    }

    fn at(&self, x: f32, y: f32, z: f32) -> Vec3 {
        vec3(self.center.x + x, y, self.center.y + z)
    }
    fn floor(&self, z: f32, height: f32) -> f32 {
        let t = z / self.length;
        blend(self.ends[0], self.ends[1], 0.5 + t * 0.5) + 0.044 + (1. - t * t) * height
    }
    /// Retain the local ordinate above the water and the station along
    /// the bridge. Wood fibres cross each joint.
    fn add(
        &self,
        out: &mut Vec<Instance>,
        piece: Piece,
        p: Vec3,
        size: Vec3,
        rise: f32,
        tint: u32,
    ) {
        course(
            out,
            piece,
            self.at(p.x, p.y, p.z),
            size,
            rise,
            tint,
            [size.z, p.y - self.level, p.z],
        );
    }

    pub(super) fn build(&self, f: &Field, g: &mut Grid, out: &mut Vec<Instance>) {
        let cedar = Piece::Cedar { tread: false };
        let walnut = 0x52272c;
        let red = 0x893943;
        let brass = 0xc7945b;
        let height = (self.radius * 0.18).clamp(0.48, 1.72);
        let at = |z| self.floor(z, height);
        // A plank, one between each pair of joints. The bearing surface
        // reaches the two seams even where an inset gives the plank shade.
        let n = (2. * self.length / 0.208).ceil() as usize;
        let dz = 2. * self.length / n as f32;
        for i in 0..n {
            let z0 = dz * i as f32 - self.length;
            let (ya, yb) = (at(z0), at(z0 + dz));
            let y = (ya + yb) * 0.5;
            let z = z0 + 0.5 * dz;
            let tints = [0x996957, 0x98624f, 0xa46955, 0xb87757, 0x925d45];
            let shade = tints[(noise(f.seed.wrapping_add(86 + i as u32)) * 4.999) as usize];
            self.add(
                out,
                Piece::Cedar { tread: true },
                vec3(0., y - 0.053, z),
                vec3(2.04, 0.106, dz),
                yb - ya,
                shade,
            );
        }
        // Long laminated bows carry the boards. Posts land exactly on a
        // deck joint to avoid hovering when the length changes.
        let panels = (self.length / 1.12).round().max(4.) as usize;
        for side in [-1., 1.] {
            let x = side * 0.938;
            let pos = |i| (n * i / panels) as f32 * dz - self.length;
            for i in 0..=panels {
                let z = pos(i);
                let y = at(z);
                let end = i == 0 || i == panels;
                if i < panels {
                    let next = pos(i + 1);
                    for k in 0..3 {
                        let a = blend(z, next, k as f32 / 3.);
                        let b = blend(z, next, (k + 1) as f32 / 3.);
                        let t = (a + b) * 0.5;
                        let mid = (at(a) + at(b)) * 0.5;
                        for (offset, w, h, col) in [
                            (-0.206, 0.21, 0.235, walnut),
                            (0.491, 0.055, 0.066, red),
                            (0.927, 0.123, 0.10, red),
                        ] {
                            self.add(
                                out,
                                cedar,
                                vec3(x, mid + offset, t),
                                vec3(w, h, b - a),
                                at(b) - at(a),
                                col,
                            );
                        }
                        // The luminous inlay is below the grasping edge.
                        let color = if f.spec.lights == 0xffb25e {
                            0xff96d5
                        } else {
                            f.spec.lights
                        };
                        for h in [0.939, 0.486] {
                            self.add(
                                out,
                                Piece::Light,
                                vec3(x, mid + h, t),
                                vec3(if h > 0.7 { 0.13 } else { 0.06 }, 0.019, b - a),
                                at(b) - at(a),
                                color,
                            );
                        }
                    }
                }
                let w = if end { 0.171 } else { 0.115 };
                let top = if end { 1.21 } else { 1.09 };
                self.add(
                    out,
                    cedar,
                    vec3(x, y + (top - 0.35) * 0.5, z),
                    vec3(w, top + 0.35, w),
                    0.,
                    walnut,
                );
                // A copper ferrule and two dowels visibly tie the rails to
                // each newel. Warm lamps are kept low and out of the view.
                for h in [0.07, top - 0.045] {
                    self.add(
                        out,
                        Piece::Iron,
                        vec3(x, y + h, z),
                        vec3(w + 0.02, 0.048, w + 0.02),
                        0.,
                        brass,
                    );
                }
                for h in [0.93, 0.49] {
                    self.add(
                        out,
                        Piece::Iron,
                        vec3(x, y + h, z),
                        vec3(w + 0.04, 0.033, 0.034),
                        0.,
                        brass,
                    );
                }
                if end || i == panels / 2 {
                    let p = self.at(x, y + top + 0.046, z);
                    place(out, Piece::Lantern, p, vec3(w, 0.12, w), 0., 0xffb9d7, 0.27);
                    place(
                        out,
                        Piece::Iron,
                        p + Vec3::Y * 0.068,
                        vec3(w + 0.047, 0.035, w + 0.047),
                        0.,
                        brass,
                        0.48,
                    );
                    g.light(vec2(p.x, p.z), 2.9, 0.94);
                } else {
                    self.add(
                        out,
                        Piece::Light,
                        vec3(x, y + top - 0.005, z),
                        vec3(w + 0.017, 0.031, w + 0.017),
                        0.,
                        0xffb4dd,
                    );
                }
            }
            // Piles continue down to the bed on long spans.
            if self.radius > 5. {
                for end in [-1., 1.] {
                    let z = self.radius * end * 0.77;
                    let h = at(z) - 0.18 - self.foot;
                    self.add(
                        out,
                        cedar,
                        vec3(x, self.foot + h * 0.5, z),
                        vec3(0.232, h, 0.232),
                        0.,
                        walnut,
                    );
                }
            }
        }
    }
}
