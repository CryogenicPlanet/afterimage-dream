//! One haircut for each rig in the wardrobe.
use super::{Lock, Rng, smooth, toward};
use glam::{Vec3, vec3};

#[derive(Clone, Copy)]
pub(super) struct Knot {
    /// Distance from the middle of the skull, and how far the pins lift it.
    pub away: f32,
    pub lift: f32,
    pub radius: f32,
    pub rolls: usize,
}
#[derive(Clone, Copy)]
pub(super) struct Tail {
    pub locks: usize,
    pub length: f32,
}

/// How a lock behaves where it grows.
pub(super) struct Place {
    pub length: f32,
    pub step: f32,
    pub width: f32,
    /// How steeply it leaves the skin, and how slowly it turns.
    pub rise: f32,
    pub stiff: f32,
    /// Height of the hair over the scalp.
    pub loft: f32,
    pub cling: f32,
}

/// Which way hair is combed. The weights blend directions along the skull.
#[derive(Clone, Copy, Default)]
struct Comb {
    back: f32,
    down: f32,
    forward: f32,
    /// Away from a part at this offset across the head.
    aside: f32,
    /// Out from the crown.
    fall: f32,
}

pub(super) struct Style {
    pub seed: f32,
    pub locks: usize,
    pub strays: usize,
    pub tendrils: usize,
    pub recede: f32,
    pub sideburn: f32,
    /// How dark the roots leave the skin.
    pub stain: f32,
    /// Length over the crown, at the sides and at the nape, in metres.
    length: [f32; 3],
    loft: [f32; 2],
    width: f32,
    rise: f32,
    top: Comb,
    sides: Comb,
    part: f32,
    fringe: f32,
    /// Where a fringe ends, over the middle of the skull.
    pub brow: f32,
    /// Bend and wavelength of a wave.
    pub wave: (f32, f32),
    pub weight: f32,
    pub coiled: bool,
    /// Trimmed at this height over the chin.
    pub cut: Option<f32>,
    pub gather: Option<Vec3>,
    pub knot: Option<Knot>,
    pub tail: Option<Tail>,
}

impl Style {
    /// Share of a place that belongs to the crown rather than the sides. The
    /// front hairline is combed with the crown down to the temples.
    fn crown(az: f32, el: f32) -> f32 {
        let front = smooth(64., 46., az) * smooth(6., 18., el);
        smooth(22., 46., el - 0.05 * (az - 90.).abs()).max(front)
    }
    pub fn place(&self, az: f32, el: f32) -> Place {
        let top = Self::crown(az, el);
        let nape = smooth(105., 145., az) * smooth(25., -10., el);
        let side = self.length[1] + (self.length[2] - self.length[1]) * nape;
        let mut length = side + (self.length[0] - side) * top;
        let fringe = self.fringe * smooth(42., 24., az) * smooth(66., 50., el);
        if fringe > 0. {
            length += (0.074 - length) * fringe.min(1.);
        }
        // Clipped hair falls in finer locks, or it would lie like tiles.
        let cropped = if self.coiled { 0.65 } else { 0.42 };
        Place {
            length,
            // A wave needs enough bends to look round.
            step: if length < 0.05 {
                0.013
            } else {
                (self.wave.1 / 5.5).clamp(0.0125, 0.020)
            },
            width: self.width * (cropped + (1. - cropped) * top.max(smooth(0.04, 0.12, length))),
            rise: self.rise * (0.35 + 0.65 * top),
            stiff: 0.45,
            loft: self.loft[1] + (self.loft[0] - self.loft[1]) * top,
            cling: 0.9,
        }
    }
    /// Share of a place whose hair falls over the forehead.
    pub fn bangs(&self, az: f32, el: f32) -> f32 {
        (self.fringe * smooth(46., 26., az) * smooth(70., 52., el)).min(1.)
    }
    pub fn comb(&self, d: Vec3, az: f32, el: f32, r: &mut Rng) -> Vec3 {
        let stray = vec3(r.span(-1., 1.), r.span(-1., 1.), r.span(-1., 1.)) * 0.10;
        if let Some(goal) = self.gather {
            return (toward(d, goal) + stray * 0.5).normalize_or(Vec3::NEG_Y);
        }
        let top = Self::crown(az, el);
        let blend = |f: fn(&Comb) -> f32| f(&self.sides) + (f(&self.top) - f(&self.sides)) * top;
        // The part closes toward the crown, where hair is combed back over it.
        let closed = blend(|c| c.aside) * smooth(-0.10, -0.50, d.z);
        let away = if d.x > self.part { 1. } else { -1. };
        let crown = vec3(0.12 * self.part.signum(), 0.80, -0.58).normalize();
        let mut lay = toward(d, vec3(0., -0.42, -0.90)) * (blend(|c| c.back) + closed)
            + (Vec3::NEG_Y).reject_from_normalized(d) * blend(|c| c.down)
            + toward(d, vec3(0., 0.10, 1.)) * blend(|c| c.forward)
            + toward(d, vec3(away, -0.10, 0.)) * (blend(|c| c.aside) - closed)
            - toward(d, crown) * blend(|c| c.fall);
        let front = self.bangs(az, el);
        if front > 0. {
            lay = lay.lerp(toward(d, vec3(1.3 * d.x, -0.25, 1.)), front);
        }
        (lay.normalize_or(Vec3::NEG_Y) + stray).normalize_or(Vec3::NEG_Y)
    }
    /// Leave the skin showing along the part.
    pub fn thinning(&self, d: Vec3) -> f32 {
        if self.gather.is_some() || self.top.aside == 0. {
            return 1.;
        }
        smooth(0., 0.014, (d.x - self.part).abs()).max(smooth(-0.05, -0.30, d.z))
    }
    /// How near a place is to where the flow starts: the hairline of hair that
    /// is drawn back, the sides of a part or the crown.
    pub fn source(&self, d: Vec3, over: f32) -> f32 {
        let edge = smooth(16., 5., over);
        let part = self.top.aside.min(1.)
            * smooth(0.17, 0.03, (d.x - self.part).abs())
            * smooth(-0.6, -0.3, d.z);
        // Behind the end of a part, hair falls to every side.
        let open = (self.top.fall + self.top.aside).min(1.);
        let crown = open * smooth(0.72, 0.93, d.dot(vec3(0., 0.80, -0.58)));
        edge.max(part * smooth(0.3, 0.6, d.y)).max(crown)
    }
    pub fn ribbon(&self, width: f32, pick: f32) -> (Lock, f32) {
        if self.coiled {
            return (Lock::Coil, width);
        }
        match pick {
            x if x < 0.30 => (Lock::Dense, width),
            x if x < 0.66 => (Lock::Body, width),
            x if x < 0.86 => (Lock::Ends, 0.9 * width),
            _ => (Lock::Loose, 0.8 * width),
        }
    }
}

pub(super) fn style(id: usize) -> Style {
    let base = Style {
        seed: id as f32 * 1.7,
        locks: 2200,
        strays: 230,
        tendrils: 0,
        recede: 0.,
        sideburn: -14.,
        stain: 0.85,
        length: [0.065, 0.026, 0.020],
        loft: [0.013, 0.005],
        width: 0.0072,
        rise: 0.7,
        top: Comb::default(),
        sides: Comb {
            back: 0.6,
            down: 0.8,
            ..Default::default()
        },
        part: 0.,
        fringe: 0.,
        brow: 0.,
        wave: (0., 1.),
        weight: 0.2,
        coiled: false,
        cut: None,
        gather: None,
        knot: None,
        tail: None,
    };
    let woman = Style {
        sideburn: -3.,
        recede: -2.5,
        stain: 0.75,
        width: 0.012,
        locks: 760,
        strays: 330,
        ..base
    };
    match id {
        // Mira. Swept back into rolled curls high on the crown, tendrils loose.
        0 => Style {
            gather: Some(vec3(0., 0.66, -0.75).normalize()),
            length: [0.24, 0.24, 0.24],
            loft: [0.011, 0.008],
            width: 0.014,
            rise: 0.35,
            wave: (0.0018, 0.05),
            knot: Some(Knot {
                away: 0.118,
                lift: 0.,
                radius: 0.044,
                rolls: 11,
            }),
            recede: -7.,
            tendrils: 6,
            locks: 620,
            ..woman
        },
        // Julian. A side part with some height at the front.
        1 => Style {
            length: [0.092, 0.024, 0.019],
            loft: [0.019, 0.005],
            top: Comb {
                back: 1.,
                aside: 0.6,
                ..Default::default()
            },
            part: 0.36,
            rise: 0.9,
            wave: (0.0016, 0.045),
            ..base
        },
        // Ada. A full, soft halo of coils.
        2 => Style {
            coiled: true,
            length: [0.052, 0.046, 0.040],
            loft: [0.05, 0.045],
            top: Comb {
                back: 0.2,
                ..Default::default()
            },
            sides: Comb::default(),
            locks: 2700,
            strays: 320,
            stain: 1.,
            ..woman
        },
        // Nico. Combed straight back, longer at the collar.
        3 => Style {
            length: [0.115, 0.060, 0.042],
            loft: [0.011, 0.006],
            top: Comb {
                back: 1.,
                ..Default::default()
            },
            sides: Comb {
                back: 1.,
                down: 0.25,
                ..Default::default()
            },
            recede: 1.5,
            locks: 1900,
            rise: 0.6,
            wave: (0.0012, 0.05),
            ..base
        },
        // Tess. Long waves from a part left of centre.
        4 => Style {
            length: [0.44, 0.40, 0.36],
            loft: [0.017, 0.019],
            width: 0.013,
            top: Comb {
                back: 0.35,
                aside: 1.,
                down: 0.2,
                ..Default::default()
            },
            sides: Comb {
                back: 0.35,
                down: 1.,
                ..Default::default()
            },
            part: 0.16,
            wave: (0.0080, 0.118),
            weight: 0.55,
            cut: Some(-0.15),
            locks: 640,
            ..woman
        },
        // Leon, and a guest his age. Short coils with a close fade.
        5 | 13 => Style {
            coiled: true,
            length: if id == 5 {
                [0.015, 0.010, 0.007]
            } else {
                [0.011, 0.009, 0.007]
            },
            loft: [0.007, 0.004],
            top: Comb {
                fall: 0.4,
                forward: 0.3,
                ..Default::default()
            },
            recede: if id == 5 { 0. } else { 6. },
            locks: 4600,
            strays: 160,
            width: 0.0075,
            rise: 0.6,
            stain: 1.,
            ..base
        },
        // Inez. A sleek bob with a heavy fringe.
        6 => Style {
            length: [0.24, 0.17, 0.15],
            loft: [0.013, 0.013],
            width: 0.012,
            top: Comb {
                fall: 1.,
                down: 0.3,
                ..Default::default()
            },
            sides: Comb {
                down: 1.,
                back: 0.10,
                ..Default::default()
            },
            fringe: 1.,
            brow: 0.006,
            part: 0.05,
            weight: 0.6,
            cut: Some(0.012),
            wave: (0.0008, 0.08),
            locks: 900,
            ..woman
        },
        // Omar. Greying, receding at the temples.
        7 => Style {
            length: [0.058, 0.022, 0.018],
            loft: [0.008, 0.005],
            top: Comb {
                back: 0.9,
                aside: 0.5,
                ..Default::default()
            },
            part: -0.34,
            recede: 7.,
            wave: (0.001, 0.04),
            ..base
        },
        // A low ponytail.
        8 => Style {
            gather: Some(vec3(0., -0.05, -1.).normalize()),
            length: [0.26, 0.24, 0.20],
            loft: [0.009, 0.006],
            width: 0.013,
            rise: 0.3,
            wave: (0.0030, 0.09),
            tail: Some(Tail {
                locks: 90,
                length: 0.27,
            }),
            tendrils: 2,
            locks: 600,
            ..woman
        },
        // A loose crop pushed forward.
        9 => Style {
            length: [0.042, 0.022, 0.018],
            loft: [0.014, 0.006],
            top: Comb {
                forward: 0.35,
                aside: 0.6,
                fall: 0.3,
                ..Default::default()
            },
            part: 0.3,
            recede: 4.,
            rise: 1.2,
            wave: (0.0022, 0.034),
            ..base
        },
        // Grown out and pushed over to one side.
        15 => Style {
            length: [0.082, 0.030, 0.026],
            loft: [0.018, 0.006],
            top: Comb {
                back: 0.45,
                aside: 0.9,
                ..Default::default()
            },
            part: -0.3,
            rise: 1.2,
            wave: (0.0026, 0.040),
            ..base
        },
        // Twists drawn into a low knot.
        10 => Style {
            coiled: true,
            gather: Some(vec3(0., 0.10, -1.).normalize()),
            length: [0.26, 0.24, 0.20],
            loft: [0.010, 0.007],
            width: 0.010,
            rise: 0.3,
            wave: (0.0022, 0.018),
            knot: Some(Knot {
                away: 0.116,
                lift: 0.,
                radius: 0.042,
                rolls: 10,
            }),
            locks: 620,
            ..woman
        },
        // Straight, short and textured.
        11 => Style {
            length: [0.056, 0.024, 0.020],
            loft: [0.015, 0.006],
            top: Comb {
                forward: 0.5,
                aside: 0.7,
                ..Default::default()
            },
            part: 0.28,
            rise: 1.2,
            ..base
        },
        // A wavy bob with a deep part.
        12 => Style {
            length: [0.25, 0.20, 0.17],
            loft: [0.017, 0.015],
            width: 0.012,
            top: Comb {
                aside: 1.,
                back: 0.25,
                ..Default::default()
            },
            sides: Comb {
                down: 1.,
                back: 0.2,
                ..Default::default()
            },
            part: -0.22,
            weight: 0.5,
            wave: (0.0052, 0.084),
            cut: Some(-0.018),
            locks: 640,
            ..woman
        },
        // A low chignon.
        14 => Style {
            gather: Some(vec3(0., -0.02, -1.).normalize()),
            length: [0.26, 0.24, 0.20],
            loft: [0.011, 0.008],
            width: 0.014,
            rise: 0.35,
            wave: (0.0016, 0.06),
            knot: Some(Knot {
                away: 0.112,
                lift: -0.004,
                radius: 0.044,
                rolls: 8,
            }),
            tendrils: 2,
            locks: 620,
            ..woman
        },
        _ => base,
    }
}
