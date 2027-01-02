//! Architectural bays share their dimensions with the walkable bounds.
//! The fitted props use the same recipes as the live Architect.
use super::*;
use crate::journey::Set;
use dream_layers::{Fixture, Room, SceneStyle};

const IRON: Paint = Paint::new(0x203c48, 0.39, 0.6, 0., 0.);
const SILL: Paint = Paint::new(0x56414a, 0.36, 0.16, 0., 2.);
const LIGHT: Paint = Paint::new(0xffdb92, 0.29, 0.08, 2.8, 4.);

fn fitting(room: &Room, stage: &Set, fixture: &Fixture) -> (&'static str, u32) {
    let key = dream_scenery::KINDS
        .iter()
        .copied()
        .find(|&k| k == fixture.kind)
        .expect("checked scenery recipe");
    let open = key == "cabinet"
        && stage.drawer
        && (fixture.at[0] - room.places["cabinet"].at[0]).abs() < 0.01;
    (key, if open { 1 } else { fixture.seed })
}

impl Hotel {
    pub fn stage(d: &Dream, mood: &Mood, stage: &Set) -> Self {
        // Only prepare a fresh arrival. Edits and previews already have warm
        // geometry and may remove, replace or move individual fixtures.
        if let Some(room) = stage.room() {
            prepare_recipes(
                room.props.iter().map(|f| fitting(room, stage, f)),
                mood.gravity,
            );
        } else {
            let props = mood.props.iter().filter_map(|p| {
                if p.design.is_some() || p.loose.is_some() {
                    return None;
                }
                ["tree", "fountain", "piano"]
                    .into_iter()
                    .find(|&kind| p.asset == kind)
                    .map(|kind| (kind, Self::prop_seed(p, d.seed)))
            });
            let cars = (0..2 * CARS_PER_SIDE).map(|i| ("car", i));
            let tables = (0..TABLES.len() as u32).map(|i| ("table", i));
            let terrace = terrace::RECIPES.into_iter();
            prepare_recipes(props.chain(cars).chain(tables).chain(terrace), mood.gravity);
        }
        Self::stage_with(d, mood, stage, CraftCache::default())
    }

    pub(crate) fn restage(&self, d: &Dream, mood: &Mood, stage: &Set) -> Self {
        Self::stage_with(d, mood, stage, self.crafts.clone())
    }

    fn stage_with(d: &Dream, mood: &Mood, stage: &Set, crafts: CraftCache) -> Self {
        let mut h = Self::furnish(d, mood, stage, crafts);
        h.portals = mood.environment.portals.clone();
        // Portal edits already rebuild the room. Keep their castings there
        // so only the live views and light in the glass change each frame.
        for pair in &h.portals {
            pair.draw(&mut h.room);
        }
        for door in h.portals.iter().flat_map(crate::portal::Pair::doors) {
            h.solids.extend(door.posts());
        }
        h
    }

    fn furnish(d: &Dream, mood: &Mood, stage: &Set, crafts: CraftCache) -> Self {
        let Some(room) = stage.room() else {
            return Self::new_with(d, mood, crafts);
        };
        let mut h = Self {
            bounds: Some(room.bounds),
            seed: d.seed,
            gravity: mood.gravity,
            fixtures: Registry::new(&mood.fixes),
            crafts,
            revision: REV.fetch_add(1, Ordering::Relaxed),
            ..Default::default()
        };
        match room.style {
            SceneStyle::Rail => h.station(),
            SceneStyle::Conservatory => h.glasshouse(),
            SceneStyle::Pavilion => h.pavilion_dream(stage.memory.unwrap()),
        }
        if let Some(world) = stage.memory {
            h.keepsake(world.mark_3d());
        }
        for fixture in &room.props {
            let (key, seed) = fitting(room, stage, fixture);
            let p = Vec3::from_array(fixture.at);
            let mut yaw = fixture.yaw.to_radians();
            if key == "mirror"
                && let Some(a) = stage.mirror
            {
                yaw = a;
            }
            h.fixture(
                key,
                p,
                if matches!(
                    key,
                    "clock"
                        | "bell"
                        | "camera"
                        | "prints"
                        | "enlarger"
                        | "safelight"
                        | "cabinet"
                        | "mirror"
                ) {
                    Access::Finish
                } else {
                    Access::Movable
                },
                |h| {
                    let m = at(p, yaw);
                    let old = h.solids.len();
                    let recipe_key = if key == "clock" && room.style == SceneStyle::Rail {
                        "platform_clock"
                    } else {
                        key
                    };
                    h.asset(recipe_key, seed, m);
                    if key == "clock" && p.y > 1. {
                        let cap = p + Vec3::Y * dream_scenery::form(key, seed).unwrap().height;
                        let vault = if room.style == SceneStyle::Rail {
                            "concourse"
                        } else {
                            "greenhouse"
                        };
                        let roof = dream_scenery::form(vault, 0).unwrap();
                        let rise = if room.style == SceneStyle::Rail {
                            4.7
                        } else {
                            3.64
                        };
                        let crown = roof.height - rise
                            + rise
                                * (1. - (cap.x / (roof.width * 0.5 - 0.41)).powi(2))
                                    .max(0.)
                                    .sqrt();
                        let beam = vec3(cap.x, crown - 0.22, cap.z);
                        h.room.rod(cap, beam, 0.037, IRON);
                        for s in [-1., 1.] {
                            h.room.rod(
                                cap + Vec3::X * (s * 0.119),
                                beam + vec3(s * 0.09, 0., 0.),
                                0.013,
                                BRONZE,
                            );
                            h.room
                                .rod(beam, beam + vec3(0.45 * s, 0.11, 0.), 0.041, IRON);
                        }
                        for y in [0.06, 0.45, 0.88, 0.98] {
                            h.room.disc(cap.lerp(beam, y), 0.066, 0.048, GOLD);
                        }
                    }
                    if fixture.decorative {
                        h.solids.truncate(old);
                    }
                    if p.y < 0.01 && !matches!(key, "rug" | "clock") {
                        let form = dream_scenery::form(key, seed).unwrap();
                        h.room.shade(
                            p + Vec3::Y * 0.012,
                            (form.width * 1.55).max(1.),
                            (form.depth * 1.55).max(1.),
                        );
                    }
                    if key == "rug" {
                        let f = dream_scenery::form(key, seed).unwrap();
                        h.fabrics.push((p + Vec3::Y * 0.021, f.width, f.depth));
                    }
                },
            );
        }
        for prop in &mood.props {
            h.prop(prop);
        }
        h
    }
    // Mullions, glazing bars, bronze closures and a thick dado.
    fn windows(&mut self, start: Vec3, yaw: f32, width: f32, height: f32, count: usize) {
        let m = at(start, yaw);
        let mut trim = Vec::new();
        let mut block = |x: f32, y: f32, z: f32, w: f32, h: f32, d: f32, paint| {
            self.room.put(
                Shape::Block,
                m * transform(vec3(x, y, z), vec3(w, h, d), Quat::IDENTITY),
                paint,
            );
        };
        let glass = Paint::new(0x346671, 0.17, 0.38, 0., 0.).alpha(0.16);
        block(0., 0.33, 0., width, 0.66, 0.24, SILL);
        block(0., 0.68, 0., width, 0.086, 0.32, BRONZE);
        block(
            0.,
            (height + 0.7) * 0.5,
            0.,
            width,
            height - 0.7,
            0.028,
            glass,
        );
        let step = width / count as f32;
        for i in 0..=count {
            let x = i as f32 * step - 0.5 * width;
            block(x, height * 0.5, 0., 0.087, height, 0.18, IRON);
            block(x, height * 0.5, 0.098, 0.023, height, 0.024, GOLD);
            if i != count {
                for side in [-1., 1.] {
                    let a = vec3(x + 0.5 * step, height - 1.34, 0.09);
                    let b = a + vec3(side * 0.488 * step, 0.79, 0.);
                    let span = b - a;
                    trim.push((m.transform_point3(a), m.transform_point3(a + span)));
                }
            }
        }
        for y in [height - 1.34, height - 0.55, height] {
            block(0., y, 0., width, 0.07, 0.16, IRON);
        }
        for (a, b) in trim {
            self.room.rod(a, b, 0.013, BRONZE);
        }
    }
    fn station(&mut self) {
        let bay = dream_scenery::form("concourse", 0).unwrap();
        let pier_x = bay.width * 0.5 - 0.41;
        let end = 3.5 * bay.depth;
        // Carry the full 758 mm plinth, including the far pair of piers.
        let outer = pier_x + 0.40;
        let length = end + 0.40;
        let edge = 2.30;
        let center = 0.5 * (edge - outer);
        let width = edge + outer;
        let track = 4.30;
        let bed = -1.34;
        let mut site =
            dream_scenery::vista::Site::new(vec2(center, 0.), vec2(width * 0.5, length), 4.05);
        site.corridor = Some([track, outer + 0.07 - track, bed]);
        self.site = Some(site);
        let floor = Paint::new(0x364456, 0.21, 0.26, 0., 1.);
        self.fixture("floor", vec3(center, 0., 0.), Access::Finish, |h| {
            h.room.block(
                vec3(center, -0.535, 0.),
                vec3(width, 1.07, 2. * length),
                floor,
            );
        });
        // The outboard row stands across the rails on a separate footing.
        self.block(
            vec3(pier_x, bed * 0.5, 0.),
            vec3(0.80, -bed, 2. * length),
            SILL,
        );
        self.room
            .asset("concourse_end", 0, at(vec3(0., 0., end), 0.));
        for i in -3i32..=3 {
            let z = i as f32 * bay.depth;
            self.room
                .asset("concourse", i.unsigned_abs() % 3, at(vec3(0., 0., z), 0.));
            self.room
                .asset("sconce", 0, at(vec3(-6.94, 2.37, z - 2.), FRAC_PI_2));
            self.light(vec3(-6.79, 2.43, z - 2.), 1.72);
            self.light(vec3(0., 8.1, z - 2.), 1.65);
            // Soft cool skylight through the glass barrel vault, originating at the roof crown
            // (train window spill lights are aligned individually to lit bays in dress_station).
            self.lamp(
                vec3(-0.53, 7.85, z),
                vec3(0.68, 1.02, 1.85),
                Vec3::NEG_Y,
                10.5,
                1.6,
            );
        }
        self.windows(vec3(-7.16, 0., 0.), FRAC_PI_2, 2. * end, 4.7, 21);
        // Worn bronze expansion strips and carved coping slabs along the platform edge.
        for x in [1.58, 2.18, -4.38, -5.] {
            self.room
                .block(vec3(x, 0.004, 0.), vec3(0.025, 0.008, 2. * end), BRONZE);
        }
        for i in -27i32..=27 {
            let z = i as f32 * 0.49;
            let tint = match i.rem_euclid(3) {
                0 => 0x6f7175,
                1 => 0x64676c,
                _ => 0x777671,
            };
            self.room.block(
                vec3(1.88, 0.010, z),
                vec3(0.472, 0.016, 0.478),
                Paint::new(tint, 0.72, 0.03, 0., 1.),
            );
            for x in [1.73, 1.88, 2.03] {
                for dz in [-0.159, 0., 0.159] {
                    self.room.disc(vec3(x, 0.020, z + dz), 0.026, 0.007, BRONZE);
                }
            }
        }
        for s in [-1., 1.] {
            // Conductor's gate into the dark. Only the tracks continue past it.
            self.low_fence(vec3(-2.39, 0., s * 13.12), 9.33);
            let lamp = vec3(1.87, 0., s * 12.52);
            self.room.disc(lamp + Vec3::Y * 1.68, 0.068, 3.36, IRON);
            for y in [0.1, 0.57, 2.46, 3.31] {
                self.room.disc(lamp + Vec3::Y * y, 0.119, 0.08, BRONZE);
            }
            self.room
                .oval(lamp + Vec3::Y * 3.57, vec3(0.166, 0.25, 0.166), LIGHT);
            self.light(lamp + Vec3::Y * 3.56, 1.85);
        }
        for i in -6..=6 {
            let z = i as f32 * 5.;
            let pier = vec3(6.43, 4.55, z);
            self.room
                .rod(pier.with_y(bed), pier + Vec3::Y * 0.49, 0.078, IRON);
            self.room.rod(pier, pier - Vec3::X * 3.13, 0.051, IRON);
            self.room
                .rod(pier - Vec3::Y * 1.12, pier - Vec3::X * 0.96, 0.037, IRON);
            self.room
                .rod(pier + Vec3::Y * 0.45, pier - Vec3::X * 2.98, 0.019, BRONZE);
            for x in [4.08, 4.42] {
                self.room.disc(vec3(x, 4.5, z), 0.061, 0.105, BRONZE);
            }
            if i % 2 == 0 {
                self.room.disc(pier + Vec3::Y * 0.5, 0.128, 0.049, IRON);
                self.room
                    .oval(pier + Vec3::Y * 0.61, Vec3::splat(0.092), LIGHT);
            }
        }
        for x in [4.08, 4.42] {
            self.room
                .block(vec3(x, 4.46, 0.), vec3(0.027, 0.037, 60.), BRONZE);
        }
        self.dress_station();
    }
    fn low_fence(&mut self, p: Vec3, width: f32) {
        for y in [0.22, 1.05] {
            self.room
                .block(p + Vec3::Y * y, vec3(width, 0.073, 0.09), BRONZE);
        }
        let n = (width / 0.17) as usize;
        for i in 0..=n {
            let q = p + Vec3::X * (width * (i as f32 / n as f32 - 0.5));
            self.room.disc(
                q + Vec3::Y * 0.54,
                if i % 8 == 0 { 0.054 } else { 0.019 },
                1.07,
                IRON,
            );
            if i % 8 == 0 {
                self.room
                    .oval(q + Vec3::Y * 1.113, Vec3::splat(0.073), GOLD);
            }
        }
    }
    fn glasshouse(&mut self) {
        let bay = dream_scenery::form("greenhouse", 0).unwrap();
        let end = 2.5 * bay.depth;
        let radius = bay.width * 0.5 - 0.41;
        let half = vec2(radius + 0.40, end + 0.40);
        self.fixture("floor", Vec3::ZERO, Access::Finish, |h| {
            h.room.block(
                vec3(0., -0.15, 0.),
                vec3(2. * half.x, 0.3, 2. * half.y),
                Paint::new(0x364549, 0.28, 0.16, 0., 1.),
            );
        });
        self.room.asset("greenhouse_end", 0, at(Vec3::Z * end, 0.));
        for i in -2..=2 {
            let z = i as f32 * bay.depth;
            self.room.asset("greenhouse", 0, at(vec3(0., 0., z), 0.));
            for s in [-1., 1.] {
                let x = s * 4.92;
                self.room
                    .asset("sconce", 2, at(vec3(x, 2.14, z - 2.), -s * FRAC_PI_2));
                self.light(vec3(x, 2.21, z - 2.), 1.24);
            }
        }
        for s in [-1., 1.] {
            self.windows(vec3(s * 5.16, 0., 0.), -s * FRAC_PI_2, 2. * end, 3.56, 20);
            let gable = Vec3::Z * (s * (end - 0.08));
            self.windows(
                gable,
                if s < 0. { 0. } else { PI },
                2. * radius,
                bay.solid_height,
                11,
            );
            self.room
                .asset("fanlight", 0, at(gable, if s < 0. { PI } else { 0. }));
            self.low_fence(vec3(0., 0., s * 8.67), 9.9);
            for k in 0..10 {
                let z = -9.13 + k as f32 * 2.;
                self.room
                    .block(vec3(4.88 * s, 0.19, z), vec3(0.386, 0.38, 1.94), TIMBER);
                // Beveled bronze edge trim along the conservatory planter sill so boxes catch rim light.
                self.room.block(
                    vec3(4.68 * s, 0.375, z),
                    vec3(0.032, 0.024, 1.96),
                    BRONZE,
                );
                self.room
                    .flowers(at(vec3(4.88 * s, 0.44, z), z), 0.236, 19, 5 * k);
            }
            for x in [1.74, 1.835, 4.68] {
                self.room
                    .block(vec3(x * s, 0.006, 0.), vec3(0.027, 0.013, 18.), BRONZE);
            }
        }
        self.dress_glasshouse();
        self.site = Some(dream_scenery::vista::Site::new(Vec2::ZERO, half, 2.15));
    }
}

#[test]
fn each_concourse_foot_rests_on_a_slab_including_both_terminal_pairs() {
    let mut h = Hotel::default();
    h.station();
    let site = h.footprint_site();
    let [x, width, _] = site.corridor.unwrap();
    let slabs: Vec<_> = h.room.opaque[&Shape::Block]
        .iter()
        .map(|i| i.transform)
        .filter(|m| m.y_axis.y > 1. && (m.w_axis.y + 0.5 * m.y_axis.y).abs() < 0.001)
        .map(|m| m.inverse())
        .collect();
    let mut feet = 0;
    for (&shape, draws) in &h.room.opaque {
        let Shape::Recipe(kind @ ("concourse" | "concourse_end"), seed, gravity, false) = shape
        else {
            continue;
        };
        let model = recipe(kind, seed, gravity).unwrap();
        for draw in draws {
            feet += model.boxes.len();
            for v in model
                .parts
                .iter()
                .flat_map(|p| &p.vertices)
                .filter(|v| v.position[1] < 0.09)
            {
                let p = draw
                    .transform
                    .transform_point3(Vec3::from_array(v.position));
                let here = vec2(p.x, p.z);
                assert!(
                    (here - site.center).abs().cmple(site.half).all() || (p.x - x).abs() <= width
                );
                assert!(
                    slabs.iter().any(|inv| {
                        let q = inv.transform_point3(p.with_y(0.));
                        q.x.abs() <= 0.5 && q.z.abs() <= 0.5
                    }),
                    "unsupported pier at {p:?}"
                );
            }
        }
    }
    assert_eq!(feet, 16);
}

#[test]
fn both_archive_gables_fit_the_vault_without_a_gap_at_the_crown() {
    let mut h = Hotel::default();
    h.glasshouse();
    let bay = dream_scenery::form("greenhouse", 0).unwrap();
    let end = 2.5 * bay.depth;
    let lights = &h.room.alpha[&Shape::Recipe("fanlight", 0, 1f32.to_bits(), true)];
    let fanlight = recipe("fanlight", 0, 1f32.to_bits()).unwrap();
    for s in [-1., 1.] {
        let piece = lights
            .iter()
            .find(|i| i.transform.w_axis.z * s > 0.)
            .unwrap();
        assert!((end - piece.transform.w_axis.z.abs() - 0.08).abs() < 0.0001);
        let mut crown: f32 = 0.;
        for part in fanlight.parts.iter().filter(|p| p.color[3] < 1.) {
            for v in &part.vertices {
                let [x, y, _] = v.position;
                let u = x / (bay.width * 0.5 - 0.41);
                let t = (y - bay.solid_height) / (bay.height - bay.solid_height);
                assert!(u * u + t * t <= 1.0001);
                crown = crown.max(y);
            }
        }
        assert!((crown - bay.height).abs() < 0.001);
    }
}
