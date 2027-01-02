//! Personal rooms share a plan with navigation, props and the simulation.
use super::*;
use crate::dream_layout::{
    BACK, BOUNDS, BRIDGE, Door, DreamLayout, EDGE, Finish, GALLERY, LOFT, LOFT_EDGE, LeadSpot,
    PANEL_WIDTH, Partition, SLAB, VaultConcealment, WELL,
};
use crate::memory::{Hall, World};

const HEIGHT: f32 = GALLERY - SLAB;

const SLATE: Paint = Paint::new(0x1e2431, 0.26, 0.15, 0., 1.);
const ALABASTER: Paint = Paint::new(0xdac2ac, 0.26, 0.07, 0., 1.);
const GLOW: Paint = Paint::new(0xffdc99, 0.22, 0.3, 3.5, 4.);
impl Hotel {
    pub(super) fn keepsake(&mut self, foot: Vec3) {
        if self.bounds != Some(BOUNDS) {
            self.collider(
                Mat4::IDENTITY,
                foot + Vec3::Y * 0.48,
                vec3(0.48, 0.96, 0.48),
            );
            for (r, h, y, m) in [
                (0.32, 0.065, 0.035, SLATE),
                (0.27, 0.023, 0.077, GOLD),
                (0.18, 0.74, 0.45, SLATE),
                (0.19, 0.025, 0.81, BRONZE),
                (0.25, 0.085, 0.86, SLATE),
                (0.30, 0.05, 0.92, GOLD),
                (0.215, 0.008, 0.949, SLATE),
            ] {
                self.room.disc(foot + Vec3::Y * y, r, h, m);
            }
            for i in 0..12 {
                let (s, c) = (TAU * i as f32 / 12.).sin_cos();
                self.room
                    .disc(foot + vec3(s * 0.18, 0.45, c * 0.18), 0.012, 0.7, BRONZE);
            }
        }
        // Real local fill so the highlight travels across a polished object
        // when you circle it. A billboard here would occlude it at arm’s length.
        self.lamp(
            foot + vec3(-0.42, 1.93, 0.56),
            vec3(0.9, 0.71, 0.48),
            Vec3::ZERO,
            2.15,
            0.62,
        );
        self.lamp(
            foot + vec3(0.31, 1.14, -0.44),
            vec3(0.22, 0.45, 0.74),
            Vec3::ZERO,
            1.66,
            0.4,
        );
        self.room.shade(foot + Vec3::Y * 0.012, 1.4, 1.4);
    }
    pub(super) fn pavilion_dream(&mut self, world: &World) {
        let plan = world.layout.as_ref().expect("pavilion floor plan");
        let half = vec2(12.8, 20.);
        self.site = Some(dream_scenery::vista::Site::new(Vec2::ZERO, half, 3.5));
        // The organ and clock are complete, non-colliding perimeter shells.
        // Fit their windchests and rails to the *outside* of the new wings
        // before placing any of the metre-scale fixtures.
        match world.hall {
            Hall::Meridian => self.meridian(),
            Hall::Recital => self.recital(),
            Hall::Board => self.endgame(),
            Hall::Chapel => self.vow(),
            Hall::MotorCourt => self.garage(),
            Hall::Orchard => self.bower(),
            Hall::Tracks | Hall::Gallery => unreachable!("specialized floor"),
        }
        let shell = matches!(world.hall, Hall::Meridian | Hall::Recital);
        if shell {
            // The outer ring of the astrolabe reaches the loft edge. Raise
            // the whole clock shell together so its stays still meet the ribs.
            let rise = if world.hall == Hall::Meridian {
                1.58
            } else {
                1.32
            };
            let scale = vec3((EDGE + 0.46) / 6.4, rise, (-BACK + 0.53) / 9.4);
            let m = Mat4::from_scale(scale);
            for batch in self
                .room
                .opaque
                .values_mut()
                .chain(self.room.alpha.values_mut())
            {
                for instance in batch {
                    instance.transform = m * instance.transform;
                }
            }
            for light in &mut self.lamps {
                light.at *= scale;
            }
            for light in &mut self.bulbs {
                for (v, k) in light.pos.iter_mut().zip(scale.to_array()) {
                    *v *= k;
                }
            }
        }
        let board = world.hall == Hall::Board;
        let surface = match world.hall {
            Hall::Chapel => Paint::new(0x482335, 0.22, 0.05, 0., 1.),
            Hall::Orchard => Paint::new(0x49665c, 0.57, 0., 0., 1.),
            _ => SLATE,
        };
        self.fixture("floor", Vec3::ZERO, Access::Finish, |h| {
            h.room.block(
                vec3(0., -0.63, 0.),
                vec3(2. * half.x, 1.24, 2. * half.y),
                surface,
            );
            for x in -8..8 {
                for z in -12..=12 {
                    let p = vec3(x as f32 * 1.6 + 0.8, -0.015, z as f32 * 1.6);
                    h.room.block(
                        p,
                        vec3(1.592, 0.03, 1.592),
                        if board && (x + z) % 2 == 0 {
                            ALABASTER
                        } else {
                            surface
                        },
                    );
                }
            }
        });

        let mut velvet = Paint::new(world.accent, 0.71, 0.04, 0., 3.);
        for c in &mut velvet.0[..3] {
            *c *= 0.51;
        }
        for &(p, size) in &plan.decks {
            self.deck(p.x, p.y, p.z, size.x, size.y, size.z);
            // Stepped fascia and recessed timber soffit below each slab.
            for (drop, inset, h, paint) in [
                (0.043, -0.024, 0.06, GOLD),
                (0.16, -0.012, 0.16, SLATE),
                (0.27, -0.07, 0.055, BRONZE),
                (0.32, 0.06, 0.07, TIMBER),
            ] {
                self.room.block(
                    p - Vec3::Y * drop,
                    vec3(size.x - inset, h, size.z - inset),
                    paint,
                );
            }
        }
        for &flight in &plan.stairs {
            self.processional_stair(flight, velvet);
        }
        for (i, &[a, b]) in plan.rails.iter().enumerate() {
            self.balcony(a, b);
            // Adjoining runs share one capped post at each corner.
            for p in [a, b] {
                if !plan.rails[..i].iter().flatten().any(|&q| q == p) {
                    self.newel(p);
                }
            }
        }
        for wall in &plan.walls {
            self.gallery_wall(*wall, velvet);
        }
        for &Door {
            at: p,
            floor,
            width,
            side,
        } in &plan.doors
        {
            let along = if side { Vec3::Z } else { Vec3::X };
            let foot = xz(p, floor);
            let h = 2.34;
            let rise = if width > 4. { 1. } else { 0.81 };
            let lintel = HEIGHT - h - rise;
            for s in [-1., 1.] {
                let base = foot + along * (s * width * 0.5);
                self.block(base + Vec3::Y * (h * 0.5), vec3(0.32, h, 0.32), TIMBER);
                for y in [0.16, h - 0.11] {
                    self.room
                        .block(base + Vec3::Y * y, vec3(0.38, 0.21, 0.38), GOLD);
                }
            }
            self.gallery_arch(foot, along, width, h, rise, PLASTER);
            self.collider(
                Mat4::IDENTITY,
                foot + Vec3::Y * (HEIGHT - lintel * 0.5),
                along * width + Vec3::Y * lintel + (Vec3::X + Vec3::Z - along) * 0.32,
            );
        }
        for lead in &plan.leads {
            self.writing_table(lead, velvet);
        }
        if let Some(panel) = plan.wall_panel_pos {
            let lintel = xz(panel, plan.vault_floor + (HEIGHT + 3.05) * 0.5);
            self.block(lintel, vec3(PANEL_WIDTH, HEIGHT - 3.05, 0.32), SLATE);
            self.room.block(
                xz(panel, plan.vault_floor + HEIGHT - 0.1),
                vec3(PANEL_WIDTH, 0.2, 0.42),
                TIMBER,
            );
        }
        self.arcade(world.hall, velvet);
        self.choir_bridge(0., -BRIDGE);
        if plan.loft {
            self.choir_bridge(GALLERY, LOFT_EDGE);
        }
        for y in plan.floors() {
            let start = if y == LOFT { LOFT_EDGE } else { -BACK };
            let center = (start + BACK) * 0.5;
            let depth = start - BACK;
            let west = plan.wings[0];
            let east = plan.wings[1];
            self.gallery_windows(vec3((east + west) * 0.5, y, BACK), 0., east - west);
            if y < LOFT {
                self.gallery_windows(vec3(0., y, -BACK), PI, 2. * EDGE);
            }
            for inner in plan.wings {
                let s = inner.signum();
                let x = (inner + s * EDGE) * 0.5;
                let width = EDGE - inner.abs();
                self.gallery_windows(vec3(s * EDGE, y, center), -s * FRAC_PI_2, depth);
                if y > 0. {
                    let back = if y == GALLERY && plan.loft {
                        LOFT_EDGE
                    } else {
                        BACK
                    };
                    self.block(
                        vec3(x, y + HEIGHT + 0.09, (start + back) * 0.5),
                        vec3(width + 0.3, 0.18, start - back),
                        TIMBER,
                    );
                }
                if y < LOFT {
                    self.reading_group(vec3(s * 10.95, y, 12.85), world.owner as u32);
                    self.inlaid_runner(vec3(x, y, 3.25), 1.92, 7.7, velvet);
                    self.inlaid_runner(vec3(x, y, -6.3), 1.7, 5.9, velvet);
                    if y == GALLERY {
                        self.inlaid_runner(vec3(s * 6.46, y, 0.), 1.6, 26., velvet);
                    }
                    self.asset("bench", 0, at(vec3(s * 11.78, y, 4.6), -s * FRAC_PI_2));
                    self.asset("cabinet", 0, at(vec3(s * 11.76, y, -4.5), -s * FRAC_PI_2));
                }
                if y == plan.vault_floor && s == plan.vault_pos.x.signum() {
                    self.vault_room(plan, vec2(x, BACK), width, velvet);
                } else {
                    self.asset("cabinet", 0, at(vec3(x, y, BACK + 0.84), 0.));
                    self.asset("candelabra", 1, at(vec3(x - 1.36, y, BACK + 1.27), 0.));
                    self.asset("chair", 2, at(vec3(x + 1.35, y, BACK + 1.97), -0.65));
                }
                for z in [-17., -11.9, -5., 2.4, 10.6, 16.7] {
                    if z > start {
                        continue;
                    }
                    let root = vec3(x, y + HEIGHT, z);
                    self.room.disc(root - Vec3::Y * 0.26, 0.02, 0.52, BRONZE);
                    self.room.disc(root - Vec3::Y * 0.52, 0.24, 0.08, GOLD);
                    self.room
                        .oval(root - Vec3::Y * 0.66, vec3(0.16, 0.22, 0.16), GLOW);
                    self.lamp(
                        root - Vec3::Y * 0.82,
                        vec3(3.2, 1.9, 0.95),
                        Vec3::NEG_Y,
                        6.2,
                        0.48,
                    );
                }
            }
        }
        if plan.loft {
            self.inlaid_runner(vec3(0., LOFT, -15.3), 4.4, 6., velvet);
            for s in [-1., 1.] {
                self.asset("bench", 1, at(vec3(s * 3.7, LOFT, -16.), -s * FRAC_PI_2));
                self.asset("candelabra", 0, at(vec3(s * 3.7, LOFT, -17.8), 0.));
            }
        }
        self.inlaid_runner(
            vec3(0., 0., (plan.foyer - BACK) * 0.5),
            3.25,
            -BACK - plan.foyer - 0.3,
            velvet,
        );
    }

    fn reading_group(&mut self, table: Vec3, seed: u32) {
        self.asset("table", seed, at(table, 0.));
        self.room.shade(table + Vec3::Y * 0.007, 2.7, 2.7);
        for s in [-1., 1.] {
            self.asset(
                "chair",
                seed,
                at(table + Vec3::Z * s * 1.58, if s < 0. { 0. } else { PI }),
            );
        }
    }

    fn balcony(&mut self, a: Vec3, b: Vec3) {
        let span = (b - a).abs();
        let mid = (a + b) * 0.5;
        self.collider(
            Mat4::IDENTITY,
            mid + Vec3::Y * 0.5,
            span + vec3(0.14, 1., 0.14),
        );
        for (y, h, w, paint) in [
            (0.08, 0.16, 0.21, SLATE),
            (0.19, 0.044, 0.16, GOLD),
            (0.9, 0.09, 0.16, TIMBER),
            (0.971, 0.055, 0.19, GOLD),
        ] {
            self.room
                .block(mid + Vec3::Y * y, span + vec3(w, h, w), paint);
        }
        let n = (span.length() / 0.33).ceil() as usize;
        for j in 1..n {
            let base = a.lerp(b, j as f32 / n as f32);
            if j % 6 == 0 && n - j > 1 {
                self.newel(base);
            } else {
                self.room.put(
                    Shape::Baluster,
                    transform(
                        base + Vec3::Y * 0.53,
                        vec3(0.076, 0.67, 0.076),
                        Quat::IDENTITY,
                    ),
                    ALABASTER,
                );
            }
        }
    }

    fn newel(&mut self, foot: Vec3) {
        self.room
            .block(foot + Vec3::Y * 0.51, vec3(0.2, 1.02, 0.2), SLATE);
        self.room
            .block(foot + Vec3::Y * 1.024, vec3(0.25, 0.064, 0.25), GOLD);
        self.room
            .oval(foot + Vec3::Y * 1.125, Vec3::splat(0.09), BRONZE);
    }

    fn processional_stair(&mut self, flight: StairLink, velvet: Paint) {
        let StairLink { bottom, top, width } = flight;
        self.staircase(bottom, top, width);
        let delta = top - bottom;
        let n = (delta.y / 0.2).ceil() as usize;
        let step = delta / n as f32;
        let stride = vec3(step.x, 0., step.z);
        let side = stride.normalize().cross(Vec3::Y);
        // Close the sawtooth underside with an inclined timber soffit.
        let rotation = Quat::from_rotation_y(delta.x.atan2(delta.z))
            * Quat::from_rotation_x(-delta.y.atan2(stride.length() * n as f32));
        let up = rotation * Vec3::Y;
        self.room.put(
            Shape::Block,
            transform(
                (bottom + top) * 0.5 - up * 0.155,
                vec3(width - 0.1, 0.29, delta.length()),
                rotation,
            ),
            TIMBER,
        );
        for i in 1..=n {
            let p = bottom + step * i as f32 - stride * 0.5;
            self.room.block(
                p + Vec3::Y * 0.004,
                side.abs() * (width * 0.64) + stride.abs() + Vec3::Y * 0.008,
                velvet,
            );
            for s in [-1., 1.] {
                let post = p + side * (s * (width * 0.5 - 0.085));
                self.room.disc(post + Vec3::Y * 0.438, 0.032, 0.89, BRONZE);
                self.collider(
                    Mat4::IDENTITY,
                    post + Vec3::Y * 0.42,
                    side.abs() * 0.135 + stride.abs() + Vec3::Y * 1.13,
                );
            }
        }
        for s in [-1., 1.] {
            let offset = side * (s * (width * 0.5 - 0.085));
            let a = bottom + offset;
            let b = top + offset;
            if bottom.y == 0. {
                self.newel(a);
            }
            if top.y < GALLERY {
                self.newel(b);
            }
            for (h, r, paint) in [
                (-0.12, 0.14, TIMBER),
                (0.04, 0.04, BRONZE),
                (0.93, 0.062, GOLD),
            ] {
                self.room.rod(a + Vec3::Y * h, b + Vec3::Y * h, r, paint);
            }
        }
    }

    // One material on both faces. A short run of instanced blocks forms
    // each arch, with the gold intrados covering the ends of the infill.
    fn gallery_arch(
        &mut self,
        base: Vec3,
        along: Vec3,
        width: f32,
        h: f32,
        rise: f32,
        paint: Paint,
    ) {
        let normal = along.cross(Vec3::Y);
        let point = |i: usize| {
            let (sin, cos) = (i as f32 * PI / 28.).sin_cos();
            along * (cos * width * 0.5) + Vec3::Y * (h + rise * sin)
        };
        for i in 0..28 {
            let a = point(i);
            let b = point(i + 1);
            let mid = (a + b) * 0.5;
            let d = b - a;
            let height = HEIGHT - mid.y;
            self.room.block(
                base + mid + Vec3::Y * (height * 0.5),
                along * (d.dot(along).abs() + 0.003) + Vec3::Y * height + normal.abs() * 0.31,
                paint,
            );
            let rot = Quat::from_axis_angle(normal, d.y.atan2(d.dot(along)));
            self.room.put(
                Shape::Block,
                transform(
                    base + mid,
                    along * (d.length() + 0.014) + Vec3::Y * 0.145 + normal.abs() * 0.36,
                    rot,
                ),
                GOLD,
            );
        }
    }

    fn gallery_pier(&mut self, p: Vec3, shaft: Paint) {
        self.collider(
            Mat4::IDENTITY,
            p + Vec3::Y * (HEIGHT * 0.5),
            vec3(0.55, HEIGHT, 0.55),
        );
        self.room
            .disc(p + Vec3::Y * (HEIGHT * 0.5), 0.19, HEIGHT, shaft);
        for (y, r, h, mat) in [
            (0.14, 0.35, 0.28, SLATE),
            (0.34, 0.27, 0.12, GOLD),
            (3.09, 0.24, 0.09, BRONZE),
            (3.24, 0.3, 0.19, shaft),
            (3.42, 0.36, 0.16, GOLD),
        ] {
            self.room.disc(p + Vec3::Y * y, r, h, mat);
        }
    }

    // A second order of columns carries the loft. Recessed coffers and
    // gilded cross beams give the bridges a finished underside from below.
    fn choir_bridge(&mut self, floor: f32, edge: f32) {
        let z = -BRIDGE - 1.28;
        for s in [-1., 1.] {
            self.gallery_pier(vec3(s * 4.65, floor, z), ALABASTER);
        }
        self.gallery_arch(vec3(0., floor, z), Vec3::X, 9.3, 2.32, 1.06, SLATE);
        let ceiling = floor + HEIGHT - 0.14;
        for i in -2..=2 {
            let x = i as f32 * 2.2;
            let p = vec3(x, ceiling, (edge + BACK) * 0.5);
            self.room.block(p, vec3(0.18, 0.14, edge - BACK), SLATE);
            self.room
                .block(p - Vec3::Y * 0.073, vec3(0.086, 0.02, edge - BACK), GOLD);
        }
        for i in 0..4 {
            let p = vec3(
                0.,
                ceiling,
                edge - 0.24 + (BACK - edge + 0.48) * i as f32 / 3.,
            );
            self.room.block(p, vec3(2. * WELL, 0.13, 0.18), TIMBER);
            self.room
                .block(p - Vec3::Y * 0.07, vec3(2. * WELL, 0.02, 0.086), GOLD);
        }
    }

    fn arcade(&mut self, hall: Hall, velvet: Paint) {
        for s in [-1., 1.] {
            for i in -3..=3 {
                let z = i as f32 * 4.1;
                let p = vec3(s * (WELL + 0.28), 0., z);
                let shaft = if hall == Hall::MotorCourt {
                    SLATE
                } else {
                    ALABASTER
                };
                self.fixture("column", p, Access::Finish, |h| h.gallery_pier(p, shaft));
                if i < 3 {
                    self.gallery_arch(p + Vec3::Z * 2.05, Vec3::Z, 4.1, 2.35, 0.92, shaft);
                }
                if i % 2 == 0 {
                    self.light(p + vec3(-s * 0.53, 2.65, 0.), 1.7);
                    self.light(p + vec3(s * 1.44, GALLERY + 2.03, 0.), 1.65);
                }
                if i % 2 != 0 {
                    let q = p + vec3(-s * 0.22, 2.9, 0.);
                    self.room.block(q, vec3(0.042, 1.95, 0.55), velvet);
                    self.room
                        .block(q - Vec3::Y * 0.9, vec3(0.05, 0.05, 0.55), GOLD);
                }
            }
        }
    }

    // Build the last chamber around the object. A taper-lit writing cabinet,
    // a curtained reliquary and a recessed treasury need different surrounds.
    fn vault_room(&mut self, plan: &DreamLayout, back: Vec2, width: f32, velvet: Paint) {
        let v = plan.vault_pos;
        let foot = xz(v, plan.vault_floor);
        let study = plan.concealment == VaultConcealment::BackStudy;
        self.gallery_wall(
            Partition {
                floor: plan.vault_floor,
                at: back,
                length: width,
                side: false,
                finish: if study {
                    Finish::Shelves
                } else {
                    Finish::Timber
                },
            },
            velvet,
        );
        if study {
            self.block(foot + Vec3::Y * 0.46, vec3(1.6, 0.92, 0.79), TIMBER);
            self.block(foot + Vec3::Y * 0.933, vec3(1.72, 0.045, 0.87), SLATE);
            for s in [-1., 1.] {
                for i in 0..4 {
                    let q = foot + vec3(s * 0.388, 0.155 + i as f32 * 0.207, 0.399);
                    self.room.block(q, vec3(0.729, 0.175, 0.026), BRONZE);
                    self.room
                        .block(q + Vec3::Z * 0.019, vec3(0.687, 0.147, 0.025), TIMBER);
                    self.room
                        .oval(q + Vec3::Z * 0.065, vec3(0.048, 0.032, 0.045), GOLD);
                }
                let taper = foot + vec3(s * 0.615, 0.959, -0.19);
                self.room.disc(taper + Vec3::Y * 0.025, 0.091, 0.05, GOLD);
                self.room.disc(taper + Vec3::Y * 0.205, 0.036, 0.31, IVORY);
                self.room
                    .oval(taper + Vec3::Y * 0.418, vec3(0.027, 0.076, 0.027), GLOW);
            }
        } else {
            // Leave room for the safe door's full 115-degree swing.
            let depth = v.y - BACK - 0.55;
            let stone = if plan.concealment == VaultConcealment::FalseWall {
                SLATE
            } else {
                PORPHYRY
            };
            self.block(
                foot + vec3(0., HEIGHT * 0.5, -0.32 - depth * 0.5),
                vec3(1.92, HEIGHT, depth),
                stone,
            );
            self.block(foot + vec3(0., 0.45, 0.), vec3(1.47, 0.9, 0.65), stone);
            self.block(foot + Vec3::Y * 0.927, vec3(1.54, 0.054, 0.725), GOLD);
            for s in [-1., 1.] {
                let post = foot + vec3(s * 0.827, 0., -0.067);
                self.collider(
                    Mat4::IDENTITY,
                    post + Vec3::Y * (HEIGHT * 0.5),
                    vec3(0.34, HEIGHT, 0.34),
                );
                self.room
                    .disc(post + Vec3::Y * (HEIGHT / 2.), 0.16, HEIGHT, ALABASTER);
                for y in [0.15, 0.39, 2.15, 2.23, 3.21, 3.41] {
                    self.room.disc(post + Vec3::Y * y, 0.199, 0.07, GOLD);
                }
                if plan.concealment == VaultConcealment::AlcoveNiche {
                    self.curtain(post + Vec3::Z * 0.31, 0.54, velvet);
                }
            }
            self.room
                .block(foot + vec3(0., 2.26, -0.07), vec3(1.93, 0.16, 0.53), GOLD);
            for i in 0..19 {
                let a = PI * i as f32 / 18.;
                self.room.rod(
                    foot + vec3(0., 2.34, -0.27),
                    foot + vec3(a.cos() * 0.84, 2.34 + a.sin() * 0.84, -0.27),
                    0.015,
                    GOLD,
                );
            }
        }
        self.dust_pool(
            xz(v, plan.vault_floor + 1.53),
            0.83,
            1.9,
            22,
            vec3(0.92, 0.61, 0.34),
            self.seed as usize,
        );
    }

    fn inlaid_runner(&mut self, p: Vec3, w: f32, d: f32, color: Paint) {
        self.room
            .block(p + Vec3::Y * 0.006, vec3(w, 0.012, d), color);
        self.fabrics.push((p + Vec3::Y * 0.012, w, d));
        for s in [-1., 1.] {
            for t in [0.07, 0.13] {
                self.room.block(
                    p + Vec3::Y * 0.013 + Vec3::X * (w * 0.5 - t) * s,
                    vec3(0.018, 0.003, d),
                    GOLD,
                );
            }
        }
    }

    fn gallery_windows(&mut self, p: Vec3, yaw: f32, width: f32) {
        let m = at(p, yaw);
        let count = (width / 1.5).round() as usize;
        self.collider(m, vec3(0., HEIGHT * 0.5, 0.), vec3(width, HEIGHT, 0.15));
        for j in 0..=count {
            let x = width * (j as f32 / count as f32 - 0.5);
            self.room.put(
                Shape::Block,
                m * transform(
                    vec3(x, HEIGHT * 0.5, 0.),
                    vec3(0.09, HEIGHT, 0.145),
                    Quat::IDENTITY,
                ),
                BRONZE,
            );
        }
        for (y, h, mat) in [
            (0.32, 0.64, SLATE),
            (0.68, 0.08, GOLD),
            (HEIGHT - 0.3, 0.05, GOLD),
            (HEIGHT, 0.26, TIMBER),
        ] {
            self.room.put(
                Shape::Block,
                m * transform(vec3(0., y, 0.), vec3(width, h, 0.19), Quat::IDENTITY),
                mat,
            );
        }
        self.room.put(
            Shape::Block,
            m * transform(
                vec3(0., (HEIGHT + 0.68) * 0.5, 0.),
                vec3(width, HEIGHT - 0.68, 0.025),
                Quat::IDENTITY,
            ),
            GLASS.alpha(0.12),
        );
    }

    fn gallery_wall(&mut self, wall: Partition, velvet: Paint) {
        let Partition {
            floor,
            at: p,
            length: w,
            side,
            finish,
        } = wall;
        let (along, normal, yaw) = if side {
            (Vec3::Z, Vec3::X, FRAC_PI_2)
        } else {
            (Vec3::X, Vec3::Z, 0.)
        };
        let foot = xz(p, floor);
        let dims = |w, h, d| along * w + normal * d + Vec3::Y * h;
        let body = match finish {
            Finish::Stone => SLATE,
            Finish::Timber | Finish::Shelves => TIMBER,
            Finish::Plaster => PLASTER,
            Finish::Drapes => velvet,
        };
        self.block(foot + Vec3::Y * (HEIGHT * 0.5), dims(w, HEIGHT, 0.32), body);
        self.room.shade(
            foot + Vec3::Y * 0.005,
            w * along.x + normal.x * 1.25,
            w * along.z + normal.z * 1.25,
        );
        for (y, h, d, paint) in [
            (0.46, 0.92, 0.36, TIMBER),
            (0.1, 0.19, 0.41, SLATE),
            (0.92, 0.064, 0.41, GOLD),
            (HEIGHT - 0.1, 0.2, 0.42, TIMBER),
            (HEIGHT - 0.25, 0.04, 0.39, GOLD),
        ] {
            self.room.block(foot + Vec3::Y * y, dims(w, h, d), paint);
        }
        if finish == Finish::Shelves {
            self.bookcase(foot, w);
        } else if finish == Finish::Drapes {
            self.curtain(foot + Vec3::Z * 0.29, w, velvet);
        }
        let bays = (w / 2.55).ceil() as usize;
        let span = w / bays as f32;
        for j in 0..bays {
            let base = foot + along * (span * (j as f32 + 0.5) - w * 0.5);
            for s in [-1., 1.] {
                if !side && s > 0. && matches!(finish, Finish::Shelves | Finish::Drapes) {
                    continue;
                }
                let center = base + normal * s * 0.182;
                for k in [-1., 1.] {
                    self.room.block(
                        center + along * (k * span * 0.43) + Vec3::Y * 0.54,
                        dims(0.025, 0.58, 0.018),
                        BRONZE,
                    );
                    self.room.block(
                        center + Vec3::Y * (0.54 + k * 0.29),
                        dims(span * 0.86, 0.024, 0.018),
                        BRONZE,
                    );
                }
                if span < 1.15 {
                    continue;
                }
                if j % 3 == 1 {
                    let q = center - normal * s * 0.023 + Vec3::Y * 2.24;
                    self.room
                        .asset("sconce", 0, at(q, yaw + if s < 0. { PI } else { 0. }));
                    self.lamp(
                        q + normal * s * 0.35,
                        vec3(0.64, 0.37, 0.16),
                        Vec3::ZERO,
                        3.9,
                        0.37,
                    );
                } else if j % 3 == 0 && span > 1.72 {
                    let prints = [0, 1, 2, 3, 5, 7];
                    let kind =
                        prints[(self.seed as usize + j + usize::from(s > 0.)) % prints.len()];
                    let pos = base + normal * s * 0.161;
                    self.room
                        .asset("picture", kind, at(pos, yaw + if s < 0. { PI } else { 0. }));
                }
            }
        }
    }

    fn curtain(&mut self, p: Vec3, w: f32, color: Paint) {
        self.room.put(
            Shape::Velvet,
            transform(p, vec3(w, HEIGHT - 0.26, 1.), Quat::IDENTITY),
            color,
        );
        self.room
            .block(p + Vec3::Y * (HEIGHT - 0.25), vec3(w, 0.13, 0.19), GOLD);
        self.collider(
            Mat4::IDENTITY,
            p + Vec3::Y * ((HEIGHT - 0.26) * 0.5),
            vec3(w * 0.57, HEIGHT - 0.26, 0.18),
        );
    }

    fn bookcase(&mut self, p: Vec3, w: f32) {
        let bays = (w / 1.25).ceil() as usize;
        let span = w / bays as f32;
        self.collider(
            Mat4::IDENTITY,
            p + vec3(0., 1.74, 0.32),
            vec3(w, 3.48, 0.32),
        );
        let covers = [
            SLATE,
            TIMBER,
            PORPHYRY,
            Paint::stone(0x264d43),
            Paint::stone(0x392435),
        ];
        for i in 0..=bays {
            let x = span * i as f32 - w * 0.5;
            self.room
                .block(p + vec3(x, 1.74, 0.32), vec3(0.065, 3.48, 0.35), TIMBER);
            self.room
                .block(p + vec3(x, 1.74, 0.502), vec3(0.022, 3.48, 0.018), GOLD);
        }
        for j in 0..=7 {
            let y = 0.17 + 0.46 * j as f32;
            self.room
                .block(p + vec3(0., y, 0.335), vec3(w, 0.06, 0.36), TIMBER);
            if j == 7 {
                break;
            }
            for k in 0..bays {
                for i in 0..9 {
                    let index = (k * 9 + i) * 13 + j + self.seed as usize;
                    let width = (span - 0.12) / 9.;
                    let x = (k as f32 + 0.5) * span - w * 0.5 + (i as f32 - 4.) * width;
                    let h = 0.22 + 0.18 * hash(index);
                    self.room.block(
                        p + vec3(x, y + 0.03 + h * 0.5, 0.329),
                        vec3(width * 0.94, h, 0.24),
                        covers[index % covers.len()],
                    );
                    self.room.block(
                        p + vec3(x, y + 0.03 + h * 0.78, 0.452),
                        vec3(width * 0.82, 0.013, 0.01),
                        GOLD,
                    );
                }
            }
        }
    }

    fn writing_table(&mut self, lead: &LeadSpot, velvet: Paint) {
        let p = xz(lead.at, lead.floor) - Vec3::Z * 0.69;
        self.collider(Mat4::IDENTITY, p + Vec3::Y * 0.5, vec3(1.25, 1., 0.6));
        self.room.shade(p + Vec3::Y * 0.007, 1.8, 1.05);
        self.room
            .block(p + Vec3::Y * 0.96, vec3(1.25, 0.08, 0.6), TIMBER);
        self.room
            .block(p + Vec3::Y * 0.91, vec3(1.17, 0.025, 0.55), GOLD);
        for s in [-1., 1.] {
            self.room
                .block(p + vec3(s * 0.53, 0.45, 0.), vec3(0.08, 0.9, 0.47), TIMBER);
        }
        self.room
            .block(p + vec3(0.08, 1.016, 0.04), vec3(0.47, 0.032, 0.32), velvet);
        self.room.put(
            Shape::Block,
            at(p + vec3(0.09, 1.035, 0.042), -0.16) * Mat4::from_scale(vec3(0.372, 0.012, 0.245)),
            IVORY,
        );
        if lead.id == "tag" {
            self.room
                .disc(p + vec3(0.1, 1.055, 0.05), 0.085, 0.028, GOLD);
        }
        let lamp = p + vec3(-0.407, 1., -0.085);
        self.room.disc(lamp + Vec3::Y * 0.026, 0.113, 0.052, GOLD);
        self.room.disc(lamp + Vec3::Y * 0.18, 0.022, 0.35, BRONZE);
        self.room.disc(lamp + Vec3::Y * 0.417, 0.147, 0.204, GLOW);
        self.room.disc(lamp + Vec3::Y * 0.531, 0.152, 0.025, GOLD);
        self.lamp(
            lamp + vec3(0.1, 0.38, 0.07),
            vec3(0.56, 0.34, 0.18),
            Vec3::ZERO,
            2.4,
            0.34,
        );
    }
    // This finish belongs to the editable prop. Moving or fracturing it
    // must not leave a floating frame across the newly opened passage.
    pub(super) fn brass_seam(&mut self, p: Vec3) {
        for x in [-1.4, 1.4] {
            self.room
                .block(p + vec3(x, 1.51, 0.168), vec3(0.026, 2.97, 0.025), GOLD);
        }
        for (y, paint) in [(0.035, GLOW), (0.89, BRONZE), (2.98, GOLD)] {
            self.room
                .block(p + vec3(0., y, 0.168), vec3(2.82, 0.017, 0.024), paint);
        }
        // Tilt the arched glass around its own centre, not the floor.
        let frame = Mat4::from_rotation_translation(
            Quat::from_rotation_z(0.074),
            p + vec3(0., 1.95, 0.162),
        ) * Mat4::from_translation(-Vec3::Y * 2.05);
        self.room.asset("picture", 3, frame);
        self.lamp(
            p + vec3(0., 0.12, 0.32),
            vec3(0.35, 0.16, 0.04),
            Vec3::ZERO,
            1.45,
            0.28,
        );
    }

    fn vow(&mut self) {
        for z in [-15.4, -8., -4., 0., 4., 8., 12.] {
            for s in [-1., 1.] {
                let p = vec3(s * 7.76, 7.6, z);
                self.room.disc(p + Vec3::Y * 0.34, 0.24, 0.7, ALABASTER);
                for j in 0..18 {
                    let point = |i: i32| {
                        let t = i as f32 / 18.;
                        vec3(p.x * (1. - t * t), 7.95 + 4.1 * t, z)
                    };
                    self.room.rod(point(j), point(j + 1), 0.14, ALABASTER);
                    self.room.rod(
                        point(j) + Vec3::Z * 0.135,
                        point(j + 1) + Vec3::Z * 0.135,
                        0.026,
                        GOLD,
                    );
                }
            }
            let y = if z < -9. { 10. } else { 7.75 };
            self.room
                .rod(vec3(0., 12.05, z), vec3(0., y + 1.2, z), 0.018, GOLD);
            self.room.asset("chandelier", 0, at(vec3(0., y, z), 0.));
            self.light(vec3(0., y + 0.38, z), 1.95);
        }
    }
    fn endgame(&mut self) {
        for side in [-1., 1.] {
            let finish = if side > 0. { SLATE } else { ALABASTER };
            for (i, (kind, height)) in [
                ("rook", 2.25),
                // Keep the tall crown clear of the choir stair's first riser.
                ("king", 2.8),
                ("pawn", 1.24),
                ("queen", 2.52),
                ("pawn", 1.24),
                ("rook", 2.25),
            ]
            .into_iter()
            .enumerate()
            {
                let p = vec3(4.42 * side, 0., 3. * i as f32 - 10.5);
                self.fixture(kind, p, Access::Movable, |h| {
                    let base = if kind == "pawn" { 0.48 } else { 0.61 };
                    h.room.put(
                        Shape::Baluster,
                        transform(
                            p + Vec3::Y * (height * 0.5),
                            vec3(base, height, base),
                            Quat::IDENTITY,
                        ),
                        finish,
                    );
                    h.room.shade(p + Vec3::Y * 0.008, base * 2.6, base * 2.6);
                    h.room
                        .disc(p + Vec3::Y * (height * 0.13), base * 0.9, 0.035, GOLD);
                    let q = p + Vec3::Y * height;
                    h.room.disc(q, 0.69 * base, 0.045, GOLD);
                    let cap = match kind {
                        "rook" => {
                            h.room.disc(q + Vec3::Y * 0.19, 0.52, 0.36, finish);
                            h.room.disc(q + Vec3::Y * 0.37, 0.56, 0.066, finish);
                            for j in 0..8 {
                                let a = TAU * (j as f32) / 8.;
                                h.room.put(
                                    Shape::Block,
                                    at(q, a)
                                        * transform(
                                            vec3(0., 0.5, 0.46),
                                            vec3(0.235, 0.21, 0.19),
                                            Quat::IDENTITY,
                                        ),
                                    finish,
                                );
                            }
                            0.61
                        }
                        "king" | "queen" => {
                            h.room
                                .oval(q + Vec3::Y * 0.25, vec3(0.39, 0.34, 0.39), finish);
                            for j in 0..10 {
                                let (s, c) = (TAU * (j as f32) / 10.).sin_cos();
                                let n = vec3(s, 0., c);
                                let tip = q + Vec3::Y * 0.57 + n * 0.46;
                                h.room.rod(q + n * 0.26, tip, 0.054, finish);
                                h.room.oval(tip, Vec3::splat(0.067), GOLD);
                            }
                            if kind == "king" {
                                h.room
                                    .block(q + Vec3::Y * 0.83, vec3(0.134, 0.64, 0.134), finish);
                                h.room
                                    .block(q + Vec3::Y * 0.92, vec3(0.52, 0.136, 0.134), finish);
                                1.15
                            } else {
                                h.room.oval(q + Vec3::Y * 0.63, Vec3::splat(0.127), GOLD);
                                0.76
                            }
                        }
                        _ => {
                            h.room.oval(q + Vec3::Y * 0.26, Vec3::splat(0.39), finish);
                            0.65
                        }
                    };
                    h.solid(p.x, p.z, 2. * base, height + cap, 2. * base);
                });
                if i % 3 == 1 {
                    self.lamp(
                        p + vec3(-0.96 * side, height, 0.),
                        vec3(1.2, 0.56, 0.3),
                        Vec3::ZERO,
                        4.3,
                        0.68,
                    );
                }
            }
        }
    }
    fn garage(&mut self) {
        let strip = Paint::new(0x79ecff, 0.34, 0., 2.25, 4.);
        for z in -4..=4 {
            let z = z as f32 * 2.22;
            self.room
                .block(vec3(0., 9.94, z), vec3(16.2, 0.28, 0.24), SLATE);
            for s in [-1., 1.] {
                self.block(vec3(s * 7.88, 8.73, z), vec3(0.24, 2.32, 0.26), SLATE);
                self.room
                    .block(vec3(s * 3.6, 9.76, z), vec3(4.16, 0.08, 0.07), strip);
                self.room.block(
                    vec3(s * 1.97, 0.005, z),
                    vec3(0.058, 0.009, 1.48),
                    ALABASTER,
                );
                if z.abs() <= 2.3 {
                    self.lamp(
                        vec3(s * 3.52, 9.58, z),
                        vec3(0.68, 1.42, 1.7),
                        -Vec3::Y,
                        6.,
                        0.5,
                    );
                }
            }
        }
        self.room
            .block(vec3(0., 10.2, 0.), vec3(16.4, 0.25, 19.16), SLATE);
    }
    fn bower(&mut self) {
        const SPAN: f32 = 7.81;
        for z in [-8., 0., 8.] {
            let curve = |i: usize| {
                let u = i as f32 / 32.;
                vec3((1. - 2. * u) * SPAN, 7.53 + 3.15 * (u * PI).sin(), z)
            };
            for i in 0..=32 {
                let p = curve(i);
                if i < 32 {
                    for edge in [-0.105, 0.105] {
                        let d = Vec3::Z * edge;
                        self.room.rod(p + d, curve(i + 1) + d, 0.048, BRONZE);
                    }
                }
                self.room
                    .rod(p - Vec3::Z * 0.134, p + Vec3::Z * 0.134, 0.024, GOLD);
                self.room.flowers(at(p, i as f32 * 2.4), 0.39, 18, i);
                if i % 4 == 0 && i > 0 && i < 32 {
                    let q = p - Vec3::Y * (0.55 + (i as f32 * 0.7).sin().abs() * 0.46);
                    self.room.rod(p, q, 0.014, GOLD);
                    self.room.disc(q, 0.105, 0.08, BRONZE);
                    self.room
                        .oval(q - Vec3::Y * 0.15, vec3(0.082, 0.15, 0.082), GLOW);
                }
            }
        }
    }

    fn enamel_sign(
        &mut self,
        style: f32,
        variant: u32,
        p: Vec3,
        yaw: f32,
        width: f32,
        height: f32,
    ) {
        let root = at(p, yaw);
        self.room.put(
            Shape::Block,
            root * transform(
                vec3(0., 0., -0.016),
                vec3(width + 0.036, height + 0.036, 0.026),
                Quat::IDENTITY,
            ),
            BRONZE,
        );
        let code = match variant {
            0 => 0xffffff,
            1 => 0x808080,
            _ => 0x202020,
        };
        self.room.put(
            Shape::Plane,
            root * transform(
                Vec3::ZERO,
                vec3(width, 1., height),
                Quat::from_rotation_x(FRAC_PI_2),
            ),
            Paint::new(code, 0.30, 0.08, 0., style),
        );
    }

    fn contact_shadow(&mut self, p: Vec3, w: f32, d: f32, yaw: f32, alpha: f32) {
        self.room.put(
            Shape::Plane,
            transform(
                vec3(p.x, 0.004, p.z),
                vec3(w, 1., d),
                Quat::from_rotation_y(yaw),
            ),
            SHADOW.alpha(alpha),
        );
    }

    fn dust_pool(
        &mut self,
        center: Vec3,
        radius: f32,
        height: f32,
        count: usize,
        tint: Vec3,
        seed: usize,
    ) {
        for i in 0..count {
            let k = seed + i * 11;
            let a = hash(k) * TAU;
            let r = radius * hash(k + 1).sqrt();
            let y = center.y + (hash(k + 2) - 0.35) * height;
            let p = vec3(center.x + a.sin() * r, y.max(0.18), center.z + a.cos() * r);
            let brightness = 0.55 + 0.78 * hash(k + 3);
            let size = -(0.009 + 0.009 * hash(k + 4));
            let mut mote = LightPoint::new(p, tint * brightness, size);
            mote.pos[3] = 0.625;
            self.bulbs.push(mote);
        }
    }

    pub(super) fn dress_station(&mut self) {
        self.asset("platform_set", self.seed, Mat4::IDENTITY);
        // Readable departure timetable board inside the west concourse kiosk.
        self.enamel_sign(58., 0, vec3(-6.292, 1.48, -0.82), FRAC_PI_2, 1.28, 0.98);
        // Distinct station enamel plaques along the west bays so no two signs repeat in one view.
        for (z, style, variant) in [(-6.0, 59., 0), (-2.0, 57., 2), (2.0, 59., 1)] {
            self.enamel_sign(style, variant, vec3(-6.86, 3.42, z), FRAC_PI_2, 1.56, 0.32);
        }
        // Baggage & mail plaque beside the porter's bell desk, plus one double-sided
        // hanging concourse sign (PLATFORM 4 / ALPINE LINE).
        self.enamel_sign(57., 1, vec3(-6.88, 2.28, 4.48), FRAC_PI_2, 1.06, 0.22);
        self.enamel_sign(57., 0, vec3(-4.25, 3.58, -1.98), 0., 1.38, 0.29);
        self.enamel_sign(59., 1, vec3(-4.25, 3.58, -2.02), PI, 1.38, 0.29);
        // Grounded contact shadows beneath every station prop, bench, trolley & luggage group.
        for (x, z, w, d, yaw, a) in [
            (-5.85, 2.85, 1.28, 1.88, 0.18, 0.72),
            (-5.68, -6.82, 1.28, 1.88, -0.14, 0.72),
            (-6.34, -0.82, 1.75, 0.65, FRAC_PI_2, 0.68),
            (-6.36, -3.52, 0.78, 0.78, 0., 0.66),
            (-6.36, 3.72, 0.78, 0.78, 0., 0.66),
            (-6.06, 4.48, 1.48, 0.96, FRAC_PI_2, 0.68),
            (-6.18, -2.20, 1.98, 0.94, FRAC_PI_2, 0.70),
            (-6.18, 8.10, 1.98, 0.94, FRAC_PI_2, 0.70),
            (-5.99, -9.10, 1.98, 0.94, FRAC_PI_2, 0.70),
            (-2.00, 3.42, 1.25, 1.25, 0., 0.56),
            (-0.42, 4.65, 0.72, 0.72, 0., 0.58),
            (-4.15, -1.45, 0.68, 0.68, 0., 0.62),
            (0.99, -1.47, 1.38, 0.72, -1.29, 0.58),
            (0.65, -5.06, 0.92, 0.68, -0.49, 0.64),
            (1.34, -4.84, 0.92, 0.68, -0.84, 0.64),
            (0.36, -4.68, 0.42, 0.42, 0., 0.52),
            (-5.84, 1.51, 0.88, 0.66, 0.77, 0.64),
            (-5.67, 9.77, 0.88, 0.66, 0.94, 0.64),
            (-5.99, -4.71, 1.65, 1.65, 0., 0.62),
            (-6.11, 0.48, 1.65, 1.65, 0., 0.62),
        ] {
            self.contact_shadow(vec3(x, 0., z), w, d, yaw, a);
        }
        // Subtle under-body shadow along the rail lip beneath the heavy carriage steps.
        self.contact_shadow(vec3(2.38, 0., -3.1), 0.72, 15.8, 0., 0.42);
        // Warm pools tied directly to visible practical sources on the platform.
        // Hooded timetable lamp casting warm amber across the board and adjacent bench.
        self.lamp(
            vec3(-6.02, 1.98, -0.82),
            vec3(1.85, 0.94, 0.40),
            vec3(-0.35, -0.92, 0.),
            4.1,
            0.35,
        );
        // Banker's lamp on the porter's bell desk (aligned directly inside the green shade).
        self.lamp(
            vec3(-6.12, 1.30, 4.11),
            vec3(1.42, 0.76, 0.32),
            vec3(0.24, -0.96, 0.14).normalize(),
            3.2,
            0.30,
        );
        // Railway oil lantern beside Mira's suitcases.
        self.lamp(
            vec3(0.36, 0.24, -4.68),
            vec3(1.45, 0.68, 0.22),
            Vec3::ZERO,
            2.9,
            0.25,
        );
        // Gentle downward graze from the twin brass cowl lamps on the clock's top collar.
        self.lamp(
            vec3(-1.69, 4.46, -6.04),
            vec3(0.42, 0.28, 0.14),
            Vec3::NEG_Y,
            2.2,
            0.28,
        );
        // Warm pools spilling strictly from the 7 LIT Pullman windows & lit vestibule doors
        // (leaving the 3 dark/closed/berth compartments genuinely unlit outside).
        for (z, power) in [
            (-10.30, 0.82),
            (-7.49, 1.00),
            (-6.04, 0.95),
            (-3.16, 1.05),
            (-1.72, 0.98),
            (1.17, 1.08),
            (2.51, 0.92),
        ] {
            self.lamp(
                vec3(2.52, 1.92, z),
                vec3(2.25, 0.96, 0.30) * power,
                vec3(-0.82, -0.57, 0.).normalize(),
                4.6,
                0.52,
            );
        }
        // Photographer's brass studio modeling lamp (placed just in front of the open
        // reflector mouth so raytraced key light hits Ada & camera without blocking anyone).
        self.lamp(
            vec3(-0.59, 1.78, 4.54),
            vec3(2.85, 1.68, 0.82),
            vec3(-0.78, -0.32, -0.54).normalize(),
            5.2,
            0.42,
        );
        self.bulbs.push(LightPoint::new(
            vec3(-0.49, 1.81, 4.60),
            vec3(1.0, 0.62, 0.24),
            0.22,
        ));
        // Victorian cast-iron platform lamp standard in front-right of the bench woman.
        self.lamp(
            vec3(-4.15, 2.28, -1.45),
            vec3(2.85, 1.62, 0.74),
            Vec3::ZERO,
            5.4,
            0.46,
        );
        self.bulbs.push(LightPoint::new(
            vec3(-4.15, 2.28, -1.45),
            vec3(1.0, 0.58, 0.22),
            0.34,
        ));
        // Volumetric raymarched steam rising softly from the dark rail trench strictly
        // beneath the carriage underframe & coping lip (zero smears on the coach flank).
        for (i, z) in [2.15, -0.55, -3.25, -6.15, -9.05].into_iter().enumerate() {
            let center = vec3(2.58, 0.04, z);
            let radii = vec3(0.32, 0.22, 1.15);
            let mut m = Mat4::from_translation(vec3(2.74, -0.14, z));
            m.x_axis = radii.extend(0.);
            let seed_f = 0.19 + 0.17 * i as f32;
            self.room.moving(
                Shape::Plane,
                m,
                Paint([seed_f, 0.35, 0.82, 0.24], [0., 0., 0., 185.]),
                center.extend(-4.0).to_array(),
            );
        }
        // Subtle warm dust motes suspended in the concourse lamp & timetable pools.
        let warm = vec3(1.0, 0.72, 0.38);
        self.dust_pool(vec3(-5.8, 1.55, -0.82), 1.15, 1.25, 28, warm, 101);
        self.dust_pool(vec3(-5.7, 1.45, 4.30), 1.10, 1.15, 24, warm, 211);
        self.dust_pool(vec3(1.6, 1.55, 1.80), 1.35, 1.35, 28, warm, 307);
        self.dust_pool(vec3(1.5, 1.55, -3.20), 1.35, 1.35, 28, warm, 409);
    }

    pub(super) fn dress_glasshouse(&mut self) {
        self.asset("archive_set", self.seed, Mat4::IDENTITY);
        // Grounded contact shadows beneath every archive desk, cabinet, crate, bench & planter.
        for (x, z, w, d, yaw, a) in [
            (0.0, -1.66, 2.05, 1.32, 0., 0.72),
            (0.46, -1.70, 0.62, 0.54, -0.22, 0.72),
            (-0.52, -1.82, 0.48, 0.48, 0., 0.68),
            (3.91, 1.14, 1.52, 0.96, -FRAC_PI_2, 0.70),
            (-4.09, 4.23, 1.52, 0.96, FRAC_PI_2, 0.70),
            (-4.26, -6.35, 1.72, 0.92, FRAC_PI_2, 0.74),
            (2.96, -6.59, 1.56, 0.96, 0., 0.74),
            (1.64, -6.59, 1.56, 0.96, 0., 0.74),
            (-3.96, -2.20, 0.72, 0.72, 0., 0.64),
            (-2.52, 3.92, 1.25, 1.25, 0., 0.56),
            (3.99, 3.91, 1.98, 0.94, -FRAC_PI_2, 0.70),
            (-4.06, 0.79, 1.98, 0.94, FRAC_PI_2, 0.70),
            (-0.85, -7.85, 3.35, 1.48, 0., 0.62),
            (1.06, -5.82, 0.64, 0.64, 0., 0.62),
            (-3.79, -4.55, 1.65, 1.65, 0., 0.64),
            (3.86, -2.75, 1.65, 1.65, 0., 0.64),
            (3.81, 6.79, 1.65, 1.65, 0., 0.64),
            (-3.76, 6.69, 1.65, 1.65, 0., 0.64),
        ] {
            self.contact_shadow(vec3(x, 0., z), w, d, yaw, a);
        }
        // Every archive lamp originates strictly from a visible glowing fixture.
        // Green-shaded brass banker's lamp on the enlarger table.
        self.lamp(
            vec3(-0.60, 1.34, -1.94),
            vec3(1.42, 0.74, 0.30),
            vec3(0.45, -0.88, 0.22).normalize(),
            3.5,
            0.32,
        );
        // Subtle ruby optical beam directly under the enlarger lens onto the glass negative.
        self.lamp(
            vec3(0.0, 1.24, -1.62),
            vec3(1.05, 0.14, 0.05),
            Vec3::NEG_Y,
            1.45,
            0.18,
        );
        // Warm brass task lamps clamped to both prints desks.
        self.lamp(
            vec3(3.75, 1.28, 1.55),
            vec3(1.28, 0.66, 0.26),
            vec3(0.18, -0.94, -0.28).normalize(),
            3.3,
            0.32,
        );
        self.lamp(
            vec3(-3.92, 1.28, 3.78),
            vec3(1.22, 0.64, 0.26),
            vec3(-0.18, -0.94, 0.28).normalize(),
            3.3,
            0.32,
        );
        // Banker's lamp on top of the archive cabinets illuminating the open drawers.
        self.lamp(
            vec3(2.30, 1.99, -6.27),
            vec3(2.05, 1.02, 0.40),
            vec3(0., -0.78, 0.62).normalize(),
            3.9,
            0.35,
        );
        // Standing brass conservatory floor lamp beside the archive cabinet lighting the
        // man at the water curtain and casting warm sidelight into the falling mist.
        self.lamp(
            vec3(1.06, 1.56, -5.82),
            vec3(2.75, 1.52, 0.68),
            Vec3::ZERO,
            5.0,
            0.44,
        );
        self.bulbs.push(LightPoint::new(
            vec3(1.06, 1.58, -5.82),
            vec3(1.0, 0.62, 0.24),
            0.30,
        ));
        // Clamped brass gooseneck work lamp mounted to the west darkroom wash bench
        // (positioned below the enamel shade rim so light reaches trays and Ada at sink).
        self.lamp(
            vec3(-4.24, 1.34, -6.41),
            vec3(1.85, 0.98, 0.42),
            vec3(0.45, -0.82, 0.35).normalize(),
            4.1,
            0.34,
        );
        // Bronze cornice weir light rail & twin submerged basin uplights on the water curtain.
        self.lamp(
            vec3(-0.85, 2.60, -7.72),
            vec3(0.68, 0.80, 0.94),
            Vec3::NEG_Y,
            3.8,
            0.40,
        );
        for sx in [-1.45, -0.25] {
            self.lamp(
                vec3(sx, 0.28, -7.42),
                vec3(0.32, 0.46, 0.56),
                vec3(0., 0.92, -0.39).normalize(),
                2.6,
                0.35,
            );
        }
        // Subtle warm pools from the glowing wall sconces illuminating the hanging drying lines.
        for (x, z) in [(4.72, -2.0), (4.72, 2.0), (-4.72, 2.0)] {
            self.lamp(
                vec3(x, 2.15, z),
                vec3(0.75, 0.44, 0.18),
                vec3(-x.signum() * 0.55, -0.83, 0.).normalize(),
                3.6,
                0.42,
            );
        }
        // Drifting golden dust motes suspended in the warm lamplight pools.
        let warm = vec3(1.0, 0.74, 0.40);
        let cool = vec3(0.62, 0.80, 1.0);
        self.dust_pool(vec3(0.0, 1.45, -1.66), 1.45, 1.40, 56, warm, 503);
        self.dust_pool(vec3(3.75, 1.48, 1.14), 1.25, 1.35, 42, warm, 617);
        self.dust_pool(vec3(-3.95, 1.48, 4.10), 1.25, 1.35, 38, warm, 727);
        self.dust_pool(vec3(2.30, 1.65, -6.10), 1.35, 1.45, 42, warm, 839);
        self.dust_pool(vec3(-0.85, 1.40, -7.20), 1.65, 1.65, 36, cool, 947);
        self.dust_pool(vec3(0.0, 1.75, 2.40), 2.35, 1.60, 36, warm, 1061);
    }
}
