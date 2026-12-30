//! A family of four-seat cars. The cabin, glass and seals use the same
//! boundary curves. Bodywork folds into wheel wells rather than through tyres.
use crate::model::*;
const RUBBER: Finish = surface("tyre", 0x221f23, 79, 0);
const TRIM: Finish = surface("graphite", 0x1b1b20, 32, 38);
const CHROME: Finish = surface("steel", 0xdae3e9, 19, 79);
const ROTOR: Finish = surface("steel", 0x706f75, 43, 71);
const HIDE: Finish = surface("leather", 0x573c37, 54, 0);
const CLEAR: Finish = surface("auto glass", 0x304859, 12, 47).alpha(57);
const DAY: Finish = surface("headlamp", 0xc4eeff, 18, 16).lit(19);
const STOP: Finish = surface("headlamp", 0xf51417, 20, 19).lit(17);
const MARKER: Finish = surface("headlamp", 0xff7522, 22, 4).lit(6);
const ZMAX: f32 = 2.213;
const TIRE_R: f32 = 0.346;
const CUT: f32 = 0.394;

struct Car {
    coat: Finish,
    style: usize,
    axle: f32,
    sill: f32,
    roof: f32,
    tail: f32,
    back: f32,
    wind: f32,
}
impl Car {
    fn new(seed: u32, f: Form) -> Self {
        let style = (seed % 3) as usize;
        let coat = surface(
            "enamel",
            [
                0x711f31, 0x274362, 0xe7d8bf, 0x1d4a41, 0x3b3944, 0xac714a, 0x8f9ca8, 0x2e3345,
            ][seed as usize % 8],
            19,
            45,
        );
        Self {
            coat,
            style,
            axle: [1.316, 1.365, 1.393][style],
            sill: [0.904, 0.932, 0.979][style],
            roof: f.height + [-0.093, 0.011, 0.096][style],
            tail: [1.768, 1.46, 1.99][style],
            back: [0.69, 0.89, 1.56][style],
            wind: [0.258, 0.346, 0.4][style],
        }
    }
    fn width(&self, z: f32) -> f32 {
        let end = ((z.abs() - 1.66) / 0.57).max(0.);
        let flare = (-((z.abs() - self.axle) * 2.31).powi(2)).exp();
        0.903 + 0.055 * flare - 0.115 * end * end
    }
    fn deck(&self, z: f32, u: f32) -> V {
        let nose = ((z - 0.85) / 1.36).max(0.);
        let boot = ((-z - 1.69) / 0.55).max(0.);
        let peak = (-((u.abs() - 0.83) * 7.7).powi(2)).exp();
        let line = (-((u.abs() - 0.50 - 0.11 * (1. - nose)) * 31.).powi(2)).exp();
        let y = self.sill - 0.022 * z - 0.168 * nose * nose - 0.064 * boot * boot
            + 0.048 * (1. - u * u)
            - 0.044 * u.powi(12)
            + 0.026 * peak
            + line * 0.008;
        let corner = ((z.abs() - 1.75) / 0.465).max(0.);
        v(
            self.width(z) * u,
            y,
            z - z.signum() * 0.169 * u * u * corner * corner,
        )
    }
    fn arch(&self, z: f32) -> f32 {
        let d = (z.abs() - self.axle).abs();
        if d > CUT + 0.0001 {
            0.154
        } else {
            TIRE_R + (CUT * CUT - d * d).max(0.).sqrt()
        }
    }
    fn flank(&self, s: f32, z: f32, t: f32) -> V {
        let p = self.deck(z, s);
        let y = mix(self.arch(z), p.y, t);
        let near_wheel = (1. - ((z.abs() - self.axle).abs() - 0.24).max(0.) * 3.5).max(0.);
        let foot = (1. - t).powi(4);
        let line = 0.013 * (-((y - self.sill + 0.16) * 23.).powi(2)).exp();
        let fold = 0.018 * (1. - near_wheel) * ((y * 8.3 - 1.) + 0.19 * z).sin();
        v(
            p.x + s * (0.02 * (t * PI).sin() + line + fold - foot * (0.053 - 0.04 * near_wheel)),
            y,
            p.z,
        )
    }
    fn shell(&self, m: &mut Model) {
        for (lo, hi) in [(-ZMAX, -self.tail), (1.025, ZMAX)] {
            m.grid(self.coat, 48, 42, false, |u, t| {
                self.deck(mix(hi, lo, t), u * 2. - 1.)
            });
        }
        m.block(TRIM, v(0., 0.175, 0.), v(1.41, 0.048, 4.18), 0.036);
        m.block(TRIM, v(0., 0.731, 0.), v(1.52, 0.13, 2.91), 0.038);
        for s in [-1., 1.] {
            m.grid(self.coat, 8, 54, false, |u, t| {
                self.deck(mix(-self.tail, 1.025, t), s * (0.91 + u * 0.09))
            });
            let mut rows = vec![-ZMAX];
            for a in [-self.axle, self.axle] {
                let first = *rows.last().unwrap();
                for i in 1..=21 {
                    rows.push(mix(first, a - CUT - 0.002, i as f32 / 21.));
                }
                for k in 0..=42 {
                    rows.push(a - CUT * (PI * k as f32 / 42.).cos());
                }
                rows.push(a + CUT + 0.002);
                let liner = |u: f32| a - CUT * (PI * u).cos();
                m.grid(INK, 42, 3, false, |u, t| {
                    v(s * 0.58, mix(0.158, self.arch(liner(u)), t), liner(u))
                });
                m.grid(self.coat, 42, 4, false, |u, t| {
                    self.flank(s, liner(u), 0.21 * t) + V::X * s * 0.011 * (t * PI).sin()
                });
                m.tube(TRIM, 5, 44, |q| {
                    (self.flank(s, liner(q), 0.) - V::X * s * 0.006, 0.012)
                });
            }
            let first = *rows.last().unwrap();
            for i in 1..=18 {
                rows.push(mix(first, ZMAX, i as f32 / 18.));
            }
            let n = rows.len() - 1;
            let z_at = |u: f32| rows[(u * n as f32).round() as usize];
            m.grid(self.coat, n, 20, false, |u, t| {
                self.flank(s, z_at(if s > 0. { 1. - u } else { u }), t)
            });
            m.grid(TRIM, n, 2, false, |u, t| {
                let p = self.flank(s, z_at(u), 0.);
                v(p.x * (1. - 0.44 * t), p.y, p.z)
            });
            let span = self.axle - 0.412;
            for t in [0.044, 0.107, 0.817] {
                m.grid(
                    if t < 0.07 {
                        TRIM
                    } else if t < 0.11 {
                        CHROME
                    } else {
                        self.coat
                    },
                    50,
                    2,
                    false,
                    |u, a| {
                        let q = self.flank(s, (2. * u - 1.) * span, t + a * 0.018);
                        q + V::X * s * (0.004 + 0.006 * (PI * a).sin())
                    },
                );
            }
            let seams: &[f32] = if self.style == 0 {
                &[0.917, -0.571]
            } else {
                &[0.917, -0.142, -0.942]
            };
            for &z in seams {
                m.grid(INK, 2, 21, false, |u, t| {
                    let q = z + (u - 0.5) * 0.009 - 0.066 * (1. - t) * z.signum()
                        + 0.006 * (t * TAU).cos();
                    self.flank(s, q, 0.11 + 0.89 * t) + V::X * s * 0.0024
                });
                if z < 0. {
                    let t = if z < -0.8 { 0.75 } else { 0.74 };
                    let p = self.flank(s, z + 0.153, t);
                    m.oval(TRIM, p, v(0.017, 0.024, 0.108), 14);
                    m.oval(
                        CHROME,
                        p + v(s * 0.013, 0.006, 0.),
                        v(0.014, 0.012, 0.094),
                        14,
                    );
                }
            }
            self.fascia(m, s);
            self.windows(m, s);
            for z in [-self.axle, self.axle] {
                self.wheel(m, s, z);
            }
            for z in [0.205, -0.612] {
                // Keep the rear head restraint below a sloped hatch even on
                // the shortest coupe. Position the rest relative to the roof.
                let seat_top =
                    (self.roof - 0.162 - if self.style == 0 && z < 0. { 0.089 } else { 0. })
                        .min(1.272);
                let p = v(0.383 * s, seat_top - 0.459, z);
                m.apply(p, Quat::from_rotation_x(-0.18), |m| {
                    m.block(HIDE, V::ZERO, v(0.474, 0.453, 0.144), 0.059);
                    for x in [-0.069, 0.069] {
                        m.rod(STEEL, v(x, 0.21, 0.), v(x, 0.298, 0.), 0.008, 0.008, 6);
                    }
                    m.block(HIDE, V::Y * 0.351, v(0.255, 0.165, 0.145), 0.057);
                });
            }
        }
        m.block(TRIM, v(0., 0.843, 0.83), v(1.49, 0.153, 0.409), 0.038);
        m.apply(v(-0.368, 0.944, 0.486), Quat::from_rotation_x(-1.13), |m| {
            m.ring(INK, V::ZERO, 0.152, 0.017, 34);
            m.disc(TRIM, V::ZERO, 0.062, 0.046, 16);
            for i in 0..3 {
                m.rod(
                    ROTOR,
                    V::ZERO,
                    radial(i as f32 * TAU / 3.) * 0.149,
                    0.021,
                    0.012,
                    7,
                );
            }
        });
        m.grid(self.coat, 32, 34, false, |u, t| {
            let p = self.window(1., t, 1.);
            let k = 2. * u - 1.;
            v(k * p.x, p.y + 0.065 * (1. - k * k), p.z)
        });
    }
    fn end(&self, s: f32, u: f32, t: f32, offset: f32) -> V {
        let edge = self.deck(ZMAX * s, u);
        let a = self.flank(1., ZMAX * s, t);
        let w = mix(edge.x, u * a.x, u.powi(4));
        let y = mix(0.155, edge.y, t);
        let z = edge.z
            + s * ((1. - u.powi(4))
                * (0.012 - 0.063 * (1. - t).powi(6) + 0.021 * (t * PI * 1.86).sin())
                + offset);
        v(w, y, z)
    }
    fn fascia(&self, m: &mut Model, s: f32) {
        let front = s > 0.;
        m.grid(self.coat, 46, 20, false, |u, t| {
            self.end(s, (2. * u - 1.) * s, t, 0.)
        });
        let panel = |m: &mut Model, finish: Finish, x: f32, y: f32, w: f32, h: f32, d: f32| {
            m.grid(finish, 20, 5, false, |u, t| {
                self.end(s, x + w * (u - 0.5), y + h * (t - 0.5), d)
            })
        };
        if front {
            m.grid(TRIM, 32, 9, false, |u, t| {
                self.end(
                    s,
                    (2. * u - 1.) * (0.489 - 0.11 * (1. - t).powi(3)),
                    0.249 + 0.567 * t,
                    0.01,
                )
            });
            for j in -13..=13 {
                let x = j as f32 * 0.034;
                let a = 0.271 + 0.159 * (x.abs() / 0.45).powi(6);
                panel(
                    m,
                    if j % 2 == 0 { ROTOR } else { CHROME },
                    x,
                    mix(a, 0.8, 0.5),
                    0.008,
                    0.8 - a,
                    0.018,
                );
            }
            m.tube(CHROME, 7, 28, |t| {
                (self.end(s, (2. * t - 1.) * 0.49, 0.813, 0.017), 0.009)
            });
            m.oval(
                CHROME,
                self.end(s, 0., 0.762, 0.043),
                v(0.049, 0.041, 0.011),
                12,
            );
            m.oval(
                TRIM,
                self.end(s, 0., 0.761, 0.056),
                v(0.036, 0.031, 0.007),
                10,
            );
        }
        panel(m, TRIM, 0., 0.094, 1.55, 0.094, 0.013);
        let plate_y = if front { 0.345 } else { 0.408 };
        panel(m, TRIM, 0., plate_y, 0.56, 0.19, 0.021);
        panel(m, IVORY, 0., plate_y, 0.521, 0.141, 0.025);
        for i in -4..=4 {
            panel(
                m,
                INK,
                i as f32 * 0.048,
                plate_y,
                if i % 3 == 0 { 0.011 } else { 0.022 },
                0.081,
                0.029,
            );
        }
        for side in [-1., 1.] {
            if front {
                panel(m, TRIM, side * 0.739, 0.335, 0.326, 0.211, 0.012);
                for j in 0..3 {
                    panel(
                        m,
                        ROTOR,
                        side * 0.739,
                        0.27 + j as f32 * 0.061,
                        0.297,
                        0.011,
                        0.019,
                    );
                }
                m.tube(TRIM, 4, 16, |u| {
                    (
                        self.deck(2.195 - u * 1.197, side * (0.433 + u * 0.238)) + V::Y * 0.001,
                        0.0034,
                    )
                });
            } else {
                let p = self.end(s, 0.641 * side, 0.112, 0.037);
                m.oval(CHROME, p, v(0.109, 0.044, 0.024), 14);
                m.oval(TRIM, p - V::Z * 0.011, v(0.094, 0.034, 0.021), 14);
            }
            let lamp = |u: f32, t: f32, d: f32| {
                let width = if front { 0.455 } else { 0.626 };
                self.end(
                    s,
                    side * (0.967 - width * (1. - u)),
                    0.61 + 0.119 * u + t * (0.249 - 0.113 * u),
                    d,
                )
            };
            m.grid(
                if front {
                    TRIM
                } else {
                    surface("ruby", 0x6c0714, 17, 18)
                },
                20,
                6,
                false,
                |u, t| lamp(u, t, 0.014),
            );
            if front {
                for j in [0.22, 0.51] {
                    let p = lamp(j, 0.47, 0.024);
                    m.oval(ROTOR, p, v(0.052, 0.044, 0.019), 13);
                    m.oval(DAY, p + V::Z * 0.015, v(0.033, 0.031, 0.01), 12);
                }
            }
            for y in [0.07, 0.779] {
                m.grid(if front { DAY } else { STOP }, 22, 1, false, |u, t| {
                    lamp(0.05 + 0.897 * u, y + 0.1 * t, 0.042)
                });
            }
            m.grid(MARKER, 3, 2, false, |u, t| {
                lamp(0.873 + u * 0.071, 0.2 + t * 0.54, 0.028)
            });
        }
    }
    fn window(&self, s: f32, u: f32, t: f32) -> V {
        let low = self.deck(mix(1.025, -self.tail, u), s * 0.918);
        let arc = (2. * u - 1.).powi(2);
        let high = v(
            s * (0.677 - 0.026 * arc),
            self.roof - 0.065 - 0.049 * arc,
            mix(self.wind, -self.back, u),
        );
        low.lerp(high, t) + v(0.031 * s * (t * PI).sin(), 0., 0.)
    }
    fn windows(&self, m: &mut Model, s: f32) {
        m.grid(CLEAR, 42, 13, false, |u, t| self.window(s, u, t));
        let pillar = if self.style == 0 { 0.57 } else { 0.466 };
        for (u, w, finish) in [
            (0., 0.049, self.coat),
            (pillar, 0.043, TRIM),
            (0.884, 0.116, self.coat),
        ] {
            m.grid(finish, 6, 14, false, |a, t| {
                self.window(s, u + w * a, t) + V::X * s * 0.0045
            });
        }
        for t in [0., 0.966] {
            m.grid(CHROME, 48, 1, false, |u, k| {
                self.window(s, u, t + 0.034 * k) + v(s * 0.008, 0.002, 0.)
            });
        }
        let p = self.window(s, 0.073, 0.115);
        let q = p + v(0.139 * s, 0.041, -0.043);
        m.rod(TRIM, p, q, 0.034, 0.022, 8);
        m.oval(self.coat, q, v(0.11, 0.055, 0.097), 16);
        m.oval(CHROME, q - V::Z * 0.056, v(0.084, 0.042, 0.025), 14);
        m.oval(
            DAY,
            q + v(0.047 * s, -0.004, 0.076),
            v(0.051, 0.004, 0.016),
            9,
        );
        let pane = |u: f32, t: f32| {
            let p = self.window(1., if s > 0. { 0. } else { 1. }, t);
            let bottom = if s > 0. { 1.025 } else { -self.tail };
            let seat = self.deck(bottom, u * 0.918).y - self.deck(bottom, 0.918).y;
            let rise = mix(seat, 0.065 * (1. - u * u), t);
            v(
                u * p.x,
                p.y + rise,
                p.z + s * 0.078 * (t * PI).sin() * (1. - u * u),
            )
        };
        m.grid(CLEAR, 32, 15, false, |u, t| pane(u * 2. - 1., t));
        for k in [0., 0.968] {
            m.grid(TRIM, 32, 2, false, |u, t| {
                pane(2. * u - 1., k + 0.032 * t) + v(0., 0.002, s * 0.003)
            });
        }
        for edge in [-1., 1.] {
            m.tube(self.coat, 8, 20, |t| (pane(edge, t), 0.021));
        }
        if s > 0. {
            for x in [-0.86, 0.05] {
                m.tube(INK, 6, 13, |u| {
                    (pane(x + 0.686 * u, 0.065 + 0.073 * u) + V::Z * 0.014, 0.006)
                });
            }
        }
        if self.style == 2 {
            m.tube(ROTOR, 9, 19, |t| {
                (
                    self.window(s, 0.063 + 0.89 * t, 1.)
                        + v(-0.067 * s, 0.051 * (PI * t).sin(), 0.),
                    0.019,
                )
            });
        }
    }
    fn wheel(&self, m: &mut Model, side: f32, z: f32) {
        let center = v(0., TIRE_R, z);
        m.apply(center, Quat::from_rotation_z(-side * HALF_PI), |m| {
            m.turn(
                RUBBER,
                V::ZERO,
                48,
                &[
                    (0.235, 0.668),
                    (0.308, 0.676),
                    (0.335, 0.695),
                    (0.346, 0.721),
                    (0.346, 0.758),
                    (0.341, 0.761),
                    (0.346, 0.766),
                    (0.346, 0.805),
                    (0.34, 0.81),
                    (0.346, 0.816),
                    (0.346, 0.861),
                    (0.342, 0.864),
                    (0.346, 0.87),
                    (0.346, 0.89),
                    (0.331, 0.919),
                    (0.303, 0.933),
                    (0.275, 0.941),
                    (0.238, 0.929),
                ],
            );
            m.turn(
                TRIM,
                V::ZERO,
                42,
                &[(0., 0.839), (0.239, 0.839), (0.239, 0.933)],
            );
            m.turn(
                CHROME,
                V::ZERO,
                48,
                &[
                    (0.249, 0.929),
                    (0.239, 0.943),
                    (0.224, 0.944),
                    (0.218, 0.923),
                ],
            );
            m.ring(TRIM, V::Y * 0.94, 0.266, 0.0025, 43);
            m.disc(ROTOR, V::Y * 0.858, 0.189, 0.017, 36);
            m.block(
                surface("caliper", 0xb43a2c, 31, 46),
                v(0.147, 0.879, 0.),
                v(0.053, 0.023, 0.165),
                0.006,
            );
            for i in 0..if m.distant { 0 } else { 24 } {
                let q = radial(i as f32 * TAU / 24.) * 0.174 + V::Y * 0.867;
                m.disc(TRIM, q, 0.0048, 0.002, 5);
            }
            let spokes = [5, 9, 7][self.style];
            for j in 0..spokes {
                let a = j as f32 * TAU / spokes as f32;
                let hub = radial(a) * 0.037 + V::Y * 0.93;
                let mid = radial(a + 0.14) * 0.139 + V::Y * 0.911;
                m.rod(CHROME, hub, mid, 0.025, 0.017, 7);
                for delta in [-0.145, 0.185] {
                    let end = radial(a + 0.095 + delta) * 0.233 + V::Y * 0.933;
                    m.rod(CHROME, mid, end, 0.017, 0.009, 7);
                }
            }
            m.disc(CHROME, V::Y * 0.926, 0.059, 0.036, 24);
            m.disc(TRIM, V::Y * 0.947, 0.032, 0.009, 18);
            for j in 0..5 {
                m.disc(
                    INK,
                    V::Y * 0.947 + radial(j as f32 * TAU / 5.) * 0.045,
                    0.007,
                    0.007,
                    6,
                );
            }
        });
    }
}
pub(crate) fn vehicle(m: &mut Model, seed: u32, f: Form) {
    let car = Car::new(seed, f);
    m.solid(v(0., 0.506, 0.), v(f.width, 1.012, f.depth));
    m.solid(v(0., 1.047, -0.249), v(1.67, car.roof - 0.695, 2.56));
    car.shell(m)
}
