//! World-space precipitation, shelter, wetness, gusts, and snow deposits.
//! Tile selection follows the eye, but trajectories, splashes, and roof shelter
//! stay in world metres, even in reflected or folded views.
use crate::{
    environment::{Downpour, Shower},
    geometry::{hash, rgb},
    stage::{Camera, LightPoint},
};
use dream_scenery::vista::{Site, Vista};
use glam::{Vec3, Vec3Swizzles, vec2, vec3};
use std::f32::consts::TAU;

// Snowfall rate, settled snow, wetness, gusts, lightning and a cold front are
// different things. The suspended dream owns its deposits and storm state.
pub(crate) mod reach;
pub(crate) mod storm;

#[derive(Default)]
pub(crate) struct Snowpack {
    pub cover: f32,
    strength: f32,
    pub contact: Option<Frost>,
    reach: Option<Box<reach::Reach>>,
    previous: Option<(Frost, Box<reach::Reach>)>,
    pub(crate) state: storm::WeatherState,
    shelter: Option<reach::Shelter>,
}

#[derive(Clone, Copy)]
pub(crate) struct Frost {
    pub origin: Vec3,
    pub normal: Vec3,
    pub age: f32,
    pub seed: u32,
}

impl Snowpack {
    fn deposits(&self, weather: &Shower, gravity: f32, dt: f32) -> (f32, f32) {
        let snow = weather.snow();
        let rate = if self.strength < snow { 4.4 } else { 2.8 };
        let strength = self.strength + (snow - self.strength).clamp(-rate * dt, rate * dt);
        let deposit = strength * weather.speed.max(0.) * gravity.max(0.).sqrt();
        let melt = 0.075 * (1. - snow) + weather.rain() * 0.21;
        let cover = (self.cover + (deposit * (1. - self.cover) * 0.119 - melt) * dt).clamp(0., 1.);
        (strength, cover)
    }

    #[cfg(test)]
    pub fn step(&mut self, weather: &Shower, gravity: f32, dt: f32) {
        self.step_storm(weather, 0.39, gravity, dt);
    }

    pub fn step_storm(&mut self, weather: &Shower, clouds: f32, gravity: f32, dt: f32) {
        (self.strength, self.cover) = self.deposits(weather, gravity, dt);
        self.state.step(weather, clouds, self.cover, gravity, dt);
        if let Some((c, _)) = &mut self.previous {
            c.age += dt;
            if c.age > 3.8 {
                self.previous = None;
            }
        }
        if let Some(c) = &mut self.contact {
            c.age += dt;
            if c.age > 3.8 {
                self.contact = None
            }
        }
    }

    // Sample between deposit updates without consuming a weather tick or
    // changing the lifetimes of any contact fields.
    pub fn sample(&self, mut weather: Shower, gravity: f32, fraction: f32) -> (Shower, f32) {
        let (strength, cover) = self.deposits(&weather, gravity, crate::game::DT);
        let strength = self.strength + fraction * (strength - self.strength);
        if weather.kind == Downpour::Snow {
            weather.density *= (strength * 1.22 + 0.06).min(1.);
        }
        (weather, self.cover + fraction * (cover - self.cover))
    }

    pub fn storm_frame(&self, weather: &Shower, dt: f32) -> storm::StormFrame {
        let roof_flags = self.shelter.as_ref().map_or(0.0, reach::Shelter::gpu_flags);
        self.state.frame(weather, dt, roof_flags)
    }

    pub fn shelter(&self) -> Option<&reach::Shelter> {
        self.shelter.as_ref()
    }

    pub fn wetness(&self) -> f32 {
        self.state.wetness
    }

    pub fn refresh(&mut self, h: &crate::hotel::Hotel, new_contact: Option<Frost>) {
        if self.shelter.as_ref().is_none_or(|s| s.rev != h.revision) {
            self.shelter = Some(reach::Shelter::new(h));
        }
        if let Some(c) = new_contact {
            // Keep the outgoing front alive when a different surface is
            // struck. Repeated hits in one spot refresh it without stacking.
            if let Some(old) = self.contact
                && c.origin.distance(old.origin) > 0.28
            {
                self.previous = self.reach.take().map(|field| (old, field));
            }
            self.contact = Some(c);
        }
        if let Some((old, field)) = &mut self.previous
            && field.rev != h.revision
        {
            **field = reach::Reach::new(h, *old);
        }
        if let Some(c) = self.contact {
            if new_contact.is_some() || self.reach.as_ref().is_none_or(|r| r.rev != h.revision) {
                self.reach = Some(Box::new(reach::Reach::new(h, c)));
            }
        } else {
            self.reach = None;
        }
    }

    pub fn fronts(&self, dt: f32) -> [reach::Front; 2] {
        let face = |contact: Option<Frost>, field: Option<&reach::Reach>| {
            let point = contact.map_or(-glam::Vec4::W, |c| c.origin.extend(c.age + dt));
            let normal = contact.map_or(glam::Vec4::ZERO, |c| {
                c.normal.extend((c.seed & 255) as f32 * 0.023)
            });
            reach::Front {
                point,
                normal,
                detour: field.map_or([[0; 4]; 256], |m| m.packed),
            }
        };
        let old = self.previous.as_ref();
        [
            face(self.contact, self.reach.as_deref()),
            face(old.map(|(c, _)| *c), old.map(|(_, m)| m.as_ref())),
        ]
    }

    pub fn contacts(&self) -> impl Iterator<Item = Frost> + '_ {
        self.contact
            .into_iter()
            .chain(self.previous.as_ref().map(|(c, _)| *c))
    }
}

// The integer part of pos.w selects the sprite. Below 8, its fraction holds
// three signed 7-bit components exactly. Project the trail in the shader so a
// mirror, pitched camera or rolled horizon gets its own direction and length.
pub(crate) fn trail(kind: f32, v: Vec3) -> f32 {
    let peak = v.abs().max_element();
    let v = if peak > 63. { v * (63. / peak) } else { v };
    let q = (v + 63.5).as_uvec3();
    kind + ((q.x << 14) | (q.y << 7) | q.z) as f32 / 2_097_152.
}

/// Pack two 10-bit values (0..1023) into the fractional part of `kind` (`7..=9`).
/// Exact in IEEE-754 f32 up to kind = 15 (24-bit mantissa -> 20 fractional bits).
fn pack20(kind: f32, a: u32, b: u32) -> f32 {
    let lo = a.min(1023);
    let hi = b.min(1023);
    kind + ((hi << 10) | lo) as f32 / 1_048_576.
}

#[allow(clippy::too_many_arguments)]
pub fn precipitation(
    points: &mut Vec<LightPoint>,
    shower: &Shower,
    camera: Camera,
    time: f32,
    clock: f32,
    site: Site,
    terrain: Option<&Vista>,
    town: Option<&Vista>,
    open: Option<[f32; 4]>,
    shelter: Option<&reach::Shelter>,
    wetness: f32,
) {
    use Downpour::*;
    if shower.density <= 0. {
        return;
    }
    // Relative population, vertical speed range (m/s), eddy radius and
    // typical diameter. Rain drops are thin filaments (~2.6 mm) that refract
    // lamp light rather than blunt white sticks.
    let (population, slow, fast, eddy, diameter) = match shower.kind {
        Snow => (0.94, -0.44, -1.38, 0.36, 0.024),
        Rain => (1.0, -7.8, -12.6, 0.0, 0.0029),
        Petals => (0.27, -0.46, -1.04, 0.47, 0.069),
        Embers => (0.39, 0.51, 1.82, 0.33, 0.087),
        Ash => (0.51, -0.23, -0.74, 0.29, 0.052),
        Stars => (1.0, -6.2, -16.5, 0.0, 0.265),
    };
    let (low, high) = match shower.kind {
        Snow => (vec3(0.56, 0.68, 0.90), vec3(0.96, 0.95, 0.98)),
        Rain => (vec3(0.24, 0.35, 0.52), vec3(0.54, 0.66, 0.84)),
        Petals => (vec3(1., 0.048, 0.18), vec3(1., 0.69, 0.62)),
        Embers => (vec3(1., 0.046, 0.004), vec3(1., 0.57, 0.08)),
        Ash => (vec3(0.21, 0.18, 0.17), vec3(0.74, 0.71, 0.68)),
        Stars => (vec3(0.42, 0.74, 1.), vec3(1., 0.73, 0.43)),
    };
    let tint = shower.color.map(|c| Vec3::from_slice(&rgb(c)).powf(2.2));
    let gust2 = storm::gust_vector(shower, time);
    let wind = vec3(gust2.x, 0., gust2.y);
    let t = time * shower.speed;
    let fall = clock * shower.speed;
    let eye = vec3(camera.p.x, camera.eye, camera.p.y);
    let stars = matches!(shower.kind, Stars);
    let rain = matches!(shower.kind, Rain);
    let snow = matches!(shower.kind, Snow);
    let wind_dir = gust2.normalize_or(vec2(0.85, -0.52));

    // The small outdoor terrace needs its own layer to read through the
    // windows from across the ballroom. Enclosed sites have no such layer.
    let [x0, z0, x1, z1] = open.unwrap_or_default();
    let deck = vec3((x0 + x1) * 0.5, 4.8, (z0 + z1) * 0.5);
    let deck_range = ((58. - eye.distance(deck)) / 18.).clamp(0., 1.);
    let layers = [
        (
            eye + Vec3::Y * 1.8,
            vec3(8.5, 6.2, 8.5),
            if rain { 3300. } else { 3600. },
        ),
        (
            eye + Vec3::Y * 4.2,
            vec3(32., 14., 32.),
            if rain { 4500. } else { 5200. },
        ),
        (
            deck,
            vec3((x1 - x0) * 0.5, 6.8, (z1 - z0) * 0.5),
            if rain { 3400. } else { 3600. },
        ),
        (eye + Vec3::Y * 34., vec3(106., 29., 106.), 50.),
    ];

    let is_exposed = |p: Vec3, vel: Vec3| -> bool {
        if let Some(s) = shelter {
            return s.exposed(p, vel);
        }
        let xz = vec2(p.x, p.z);
        let inside = ((xz - site.center).abs() - site.half).max_element() <= 0.;
        let on_deck = p.x > x0 && p.x < x1 && p.z > z0 && p.z < z1;
        !inside || on_deck
    };

    for (layer, (center, half, count)) in layers.into_iter().enumerate() {
        if stars != (layer == 3) || (layer == 2 && (deck_range == 0. || half.min_element() <= 0.)) {
            continue;
        }
        let lo = vec2(center.x - half.x, center.z - half.z);
        let hi = vec2(center.x + half.x, center.z + half.z);
        let ballroom_open = shelter.is_some_and(|s| s.ballroom_open);
        if !ballroom_open
            && lo.cmpge(site.center - site.half).all()
            && hi.cmple(site.center + site.half).all()
            && (open.is_none() || hi.x <= x0 || lo.x >= x1 || hi.y <= z0 || lo.y >= z1)
        {
            continue;
        }
        let period = half * 2.;
        let inv = period.recip();
        let count = (count * population * shower.density) as usize;
        for i in 0..count {
            // Independent, stable prefixes: changing density doesn't shuffle
            // the starts, velocities or colours of existing particles.
            let k = (i * 4 + layer) * 11;
            let size = hash(k + 3);
            let u = hash(k + 4);
            let phase = hash(k + 5);
            let mut velocity = wind + Vec3::Y * (slow + (fast - slow) * u);
            let mut drift = Vec3::ZERO;
            let mut light = 0.37 + 0.63 * hash(k + 6);
            if stars {
                velocity += vec3(22. + size * 24., 0., (phase - 0.5) * 31.);
                let life = (hash(k + 7) + t * (0.22 + u * 0.14)).rem_euclid(1.);
                light *= ((0.29 - (life - 0.5).abs()) * 11.).clamp(0., 1.);
                if light <= 0. {
                    continue;
                }
            } else if eddy != 0. {
                // Multi-frequency turbulent eddies give snowflakes organic
                // swirling drift rather than uniform downward lines.
                let s = (TAU * phase + t * (0.68 + 0.78 * u)).sin()
                    + 0.42 * (TAU * hash(k + 9) + t * (1.72 + 0.9 * size)).cos();
                let c = (TAU * hash(k + 7) + t * (0.43 + 0.68 * size)).cos()
                    + 0.38 * (TAU * phase - t * (1.35 + 0.6 * u)).sin();
                let scale = if snow { 0.65 + 0.75 * (1. - size) } else { 1. };
                drift = vec3(s, c * (0.12 + 0.18 * u), c * 0.74) * (eddy * scale);
            }
            let start = vec3(hash(k), hash(k + 1), hash(k + 2)) * period;
            let track = start + velocity * vec3(t, fall, t) + drift;
            let mut p = track - ((track - center) * inv).round() * period;

            // Spatial gust wave rolls across rain and snow so wind moves in sheets.
            if rain || snow {
                let along = vec2(p.x, p.z).dot(wind_dir);
                let wave = (along * 0.09 - time * 1.65 + phase * 0.7).sin();
                let local_gust = 1.0 + 0.28 * wave;
                velocity.x *= local_gust;
                velocity.z *= local_gust;
                if snow {
                    p.x += wind.x * 0.08 * wave;
                    p.z += wind.z * 0.08 * wave;
                }
            }

            let edge = ((p - center).abs() * inv).max_element();
            light *= ((0.5 - edge) * 10.).clamp(0., 1.);
            if layer == 2 {
                light *= deck_range;
            }
            if !is_exposed(p, velocity) {
                continue;
            }
            let xz = vec2(p.x, p.z);
            let inside = ((xz - site.center).abs() - site.half).max_element() <= 0.;
            let on_deck = p.x > x0 && p.x < x1 && p.z > z0 && p.z < z1;
            let floor = if on_deck
                || shelter
                    .is_some_and(|s| s.ballroom_open && p.x.abs() < 10. && p.z < 9. && p.z > -8.05)
            {
                shelter.map_or(0.0, |s| s.support_height(xz))
            } else if let Some((land, sea)) = terrain.and_then(|v| v.terrain(xz)) {
                land.max(sea.unwrap_or(land))
            } else if !inside {
                -site.drop
            } else {
                0.
            };
            let clearance = p.y - floor;
            if clearance <= 0. {
                continue;
            }
            light *= (clearance * 8.).min(1.);

            let width = if rain {
                // Mid-layer drops stay delicately readable at town distance,
                // while near drops stay razor-thin optical filaments.
                let layer_scale = if layer == 1 { 1.48 } else { 1.0 };
                diameter * layer_scale * shower.scale * (0.62 + size * 0.78)
            } else if snow {
                // Three flake populations: fine windblown powder, medium
                // tumbling crystals, and occasional soft foreground puffs.
                let class = if size < 0.36 {
                    0.34 + size * 0.55
                } else if size < 0.85 {
                    0.66 + (size - 0.36) * 1.15
                } else {
                    1.28 + (size - 0.85) * 4.4
                };
                diameter * shower.scale * class
            } else {
                diameter * shower.scale * (0.56 + size * 0.84)
            };

            let color = tint.unwrap_or_else(|| low.lerp(high, hash(k + 8)));
            let tag = match shower.kind {
                Snow => {
                    // Pack spin (10 bits) and tumble+shape (10 bits):
                    // lo10 = spin angle, hi10 = (shape_id: 4 bits) | (tumble: 6 bits << 4)
                    let spin = ((phase + t * (0.24 + 0.44 * u)).rem_euclid(1.) * 1024.) as u32;
                    let tumble =
                        ((hash(k + 10) + t * (0.31 + 0.52 * size)).rem_euclid(1.) * 64.) as u32;
                    let shape_id = (hash(k + 8) * 16.) as u32;
                    pack20(9., spin, (tumble << 4) | (shape_id & 15))
                }
                Rain => {
                    // Keep rain streaks crisp without excessive smear at high wind.
                    let streak_vel =
                        velocity * (shower.speed.signum() * shower.speed.abs().min(1.6) * 1.85);
                    trail(2., streak_vel)
                }
                Stars => {
                    light *= ((p.distance(eye) - 19.) / 20.).clamp(0., 1.);
                    let mut head = LightPoint::new(p, color * (light * 6.), (width * 9.).min(6.));
                    head.pos[3] = -1.;
                    points.push(head);
                    light *= 2.6;
                    trail(3., velocity * (shower.speed * 0.7))
                }
                Petals | Ash => {
                    // Two 10-bit angles orient the actual plane of a tumbling
                    // petal or cinder, including its thin edge seen side on.
                    let turn = |a: f32| ((a - a.floor()) * 1024.).floor();
                    let pitch = turn(phase + t * (0.28 + 0.41 * u));
                    let yaw = turn(hash(k + 9) + t * (0.07 + 0.16 * size));
                    let petal = matches!(shower.kind, Petals);
                    light *= if petal { 1.12 } else { 0.84 };
                    (if petal { 4. } else { 5. }) + (pitch + yaw * 1024.) / 1_048_576.
                }
                Embers => {
                    light *= 2.5 + 1.4 * (TAU * phase + t * (6. + u * 7.)).sin();
                    6.
                }
            };
            let mut dot = LightPoint::new(p, color * light, width);
            dot.pos[3] = tag;
            points.push(dot);
        }
    }

    if rain {
        emit_rain_veils(points, shower, eye, wind, time, site, open, tint);
        if let Some(town) = town {
            emit_lantern_rain(points, shower, eye, wind, t, fall, town);
        }
        emit_rain_splashes(
            points, shower, eye, time, site, terrain, open, shelter, tint,
        );
        if wetness > 0.22 {
            emit_edge_runoff(points, shower, eye, time, open, shelter, wetness, tint);
        }
    }
}

/// At night rain shows only where a lamp lights it, and the wide layers are too
/// thin to put more than a drop or two there. Each lantern near the eye keeps
/// its own small box of rain, lit by its own colour.
fn emit_lantern_rain(
    points: &mut Vec<LightPoint>,
    shower: &Shower,
    eye: Vec3,
    wind: Vec3,
    t: f32,
    fall: f32,
    town: &Vista,
) {
    const REACH: f32 = 46.;
    /// However many lanterns stand in reach, they share this many drops.
    const MOST: f32 = 11_000.;
    let half = vec3(2.9, 2.35, 2.9);
    let near = |lamp: Vec3| (1. - lamp.distance(eye) / REACH).max(0.);
    let sum: f32 = town.lanterns().iter().map(|l| near(l.0)).sum();
    let each = (340. * shower.density).min(MOST / sum.max(1.));
    for (id, &(lamp, color)) in town.lanterns().iter().enumerate() {
        let away = lamp.distance(eye);
        if away > REACH {
            continue;
        }
        // Fewer and wider strands further off, where one is under a pixel.
        let count = each * near(lamp);
        let glow = Vec3::from_slice(&rgb(color)).powf(2.2);
        let centre = lamp - Vec3::Y * 0.1;
        for i in 0..count as usize {
            let k = (id * 4096 + i) * 7 + 700_001;
            let velocity = wind - Vec3::Y * (7.8 + 4.8 * hash(k + 3));
            let start = vec3(hash(k), hash(k + 1), hash(k + 2)) * half * 2.;
            let track = start + velocity * vec3(t, fall, t);
            let p = track - ((track - centre) / (half * 2.)).round() * half * 2.;
            let edge = ((p - centre).abs() / half).max_element();
            let light = 1.9 / (0.22 + p.distance_squared(lamp))
                * ((1. - edge) * 6.).clamp(0., 1.)
                * (count - i as f32).min(1.);
            let width = 0.0027 * shower.scale * (0.7 + 0.6 * hash(k + 4)) * (1. + away * 0.07);
            // A negative width tells the shader that the drop is already lit.
            let mut dot = LightPoint::new(p, glow * light, -width);
            dot.pos[3] = trail(2., velocity * 1.85 * shower.speed.signum());
            points.push(dot);
        }
    }
}

/// Distant swaying cool-grey rain curtains drifting over the town and valley.
#[allow(clippy::too_many_arguments)]
fn emit_rain_veils(
    points: &mut Vec<LightPoint>,
    shower: &Shower,
    eye: Vec3,
    wind: Vec3,
    time: f32,
    site: Site,
    open: Option<[f32; 4]>,
    tint: Option<Vec3>,
) {
    if shower.density <= 0.2 {
        return;
    }
    let count = (80.0 * shower.density.clamp(0.25, 1.8)) as usize;
    let base_col = tint.unwrap_or(vec3(0.24, 0.31, 0.44));
    let [x0, z0, x1, z1] = open.unwrap_or_default();
    let slant_mag = (wind.xz().length() / 10.5).clamp(0.0, 1.0);
    let slant_q = (slant_mag * 511.0) as u32;
    for i in 0..count {
        let k = i * 19 + 91003;
        let ang = hash(k) * TAU;
        let ring = 26.0 + hash(k + 1) * 96.0;
        let drift_s = time * shower.speed * 0.42;
        let raw = vec2(ang.cos(), ang.sin()) * ring;
        let p_xz = eye.xz()
            + raw
            + vec2(wind.x, wind.z) * ((drift_s * 0.16 + hash(k + 2)).fract() - 0.5) * 6.0;
        let inside = ((p_xz - site.center).abs() - site.half).max_element() <= 0.;
        let on_deck = open.is_some() && p_xz.x > x0 && p_xz.x < x1 && p_xz.y > z0 && p_xz.y < z1;
        if inside && !on_deck {
            continue;
        }
        let dist = p_xz.distance(eye.xz());
        if dist < 22.0 {
            continue;
        }
        let y = (eye.y - 3.0 + hash(k + 3) * 19.0).max(-6.0);
        let p = vec3(p_xz.x, y, p_xz.y);
        let width = (10.5 + hash(k + 4) * 12.0) * (0.85 + 0.009 * dist).min(2.1);
        let alpha = (0.017 + 0.016 * shower.density.min(1.8))
            * ((dist - 22.0) / 18.0).clamp(0.0, 1.0)
            * (1.0 - ((dist - 102.0) / 34.0).clamp(0.0, 1.0));
        if alpha <= 0.002 {
            continue;
        }
        let seed_q = (hash(k + 5) * 1023.0) as u32;
        let mut sheet = LightPoint::new(p, base_col * alpha, width);
        sheet.pos[3] = pack20(7., seed_q, slant_q);
        points.push(sheet);
    }
}

/// Delicate ballistic splash crowns dancing on exposed stone, railing bars,
/// planters, tables, circular fountain basins/rims, street pavement, and river.
#[allow(clippy::too_many_arguments)]
fn emit_rain_splashes(
    points: &mut Vec<LightPoint>,
    shower: &Shower,
    eye: Vec3,
    time: f32,
    site: Site,
    terrain: Option<&Vista>,
    open: Option<[f32; 4]>,
    shelter: Option<&reach::Shelter>,
    tint: Option<Vec3>,
) {
    if shower.density <= 0.05 || shower.speed == 0. {
        return;
    }
    let col = tint.unwrap_or(vec3(0.54, 0.66, 0.84));
    let rate = shower.speed.abs().clamp(0.2, 2.5);
    let [x0, z0, x1, z1] = open.unwrap_or_default();
    let count = (360.0 * shower.density.min(2.0)) as usize;

    for i in 0..count {
        let k = i * 17 + 142007;
        let period = 0.19 + 0.13 * hash(k);
        let cycle = (time * rate / period + hash(k + 1)).floor() as usize;
        let life = (time * rate / period + hash(k + 1)).fract();
        let h0 = hash(k + cycle * 31 + 2);
        let h1 = hash(k + cycle * 31 + 3);
        let h2 = hash(k + cycle * 31 + 4);

        let p = if i < count / 8 && shelter.is_some_and(|s| !s.fountains.is_empty()) {
            // Circular fountain basin water, stone coping rim, and upper tier.
            let fs = &shelter.unwrap().fountains;
            let f = fs[(i + cycle * 3) % fs.len()];
            let ang = h0 * TAU;
            let (rad, y) = if h2 < 0.55 {
                (h1.sqrt() * 1.04, 0.28)
            } else if h2 < 0.82 {
                (1.13 + h1 * 0.15, 0.36)
            } else {
                (h1.sqrt() * 0.68, 1.06)
            };
            vec3(f.x + ang.cos() * rad, y, f.y + ang.sin() * rad)
        } else if i < count * 3 / 8 && shelter.is_some_and(|s| !s.ledges.is_empty()) {
            // Railing top bars, planter rims, and outdoor tables.
            let ledges = &shelter.unwrap().ledges;
            let idx = (i + cycle * 7) % ledges.len();
            let [lx0, lz0, lx1, lz1, top] = ledges[idx];
            vec3(lx0 + (lx1 - lx0) * h0, top + 0.014, lz0 + (lz1 - lz0) * h1)
        } else {
            // Ground, terrace stone, street cobbles and river surface around eye.
            let radius = 1.0 + h0.sqrt() * 20.0;
            let ang = h1 * TAU;
            let xz = eye.xz() + vec2(ang.cos(), ang.sin()) * radius;
            let inside = ((xz - site.center).abs() - site.half).max_element() <= 0.;
            let on_deck = open.is_some() && xz.x > x0 && xz.x < x1 && xz.y > z0 && xz.y < z1;
            let y = if on_deck {
                0.014
            } else if let Some((land, sea)) = terrain.and_then(|v| v.terrain(xz)) {
                land.max(sea.unwrap_or(land)) + 0.018
            } else if !inside && eye.y < -2.0 {
                // Street/river view without a live excursion surface: land splashes on
                // the waterline/quay elevation instead of culling them above the terrace.
                -site.drop + 0.04
            } else if !inside {
                continue;
            } else {
                0.014
            };
            vec3(xz.x, y, xz.y)
        };

        let dist = p.distance(eye);
        if !(0.7..=20.0).contains(&dist) {
            continue;
        }
        if let Some(s) = shelter
            && !s.exposed(p + Vec3::Y * 0.12, Vec3::NEG_Y)
        {
            continue;
        }
        let fade = (1.0 - ((dist - 12.0) / 8.0).clamp(0.0, 1.0)) * (0.55 + 0.45 * h2);
        let size = (0.028 + 0.026 * h2) * shower.scale.clamp(0.6, 1.5);
        let life_q = (life * 1023.0) as u32;
        let seed_q = (h2 * 1023.0) as u32;
        let mut crown = LightPoint::new(p, col * fade, size);
        crown.pos[3] = pack20(8., life_q, seed_q);
        points.push(crown);
    }
}

/// Water runoff beads dripping off the terrace parapet edge, railing bar,
/// and pergola eaves once surfaces are wet.
#[allow(clippy::too_many_arguments)]
fn emit_edge_runoff(
    points: &mut Vec<LightPoint>,
    shower: &Shower,
    eye: Vec3,
    time: f32,
    open: Option<[f32; 4]>,
    shelter: Option<&reach::Shelter>,
    wetness: f32,
    tint: Option<Vec3>,
) {
    let Some([x0, z0, x1, _]) = open else {
        return;
    };
    if shower.speed == 0. {
        return;
    }
    let col = tint.unwrap_or(vec3(0.45, 0.58, 0.78));
    let count = (110.0 * wetness).clamp(16.0, 120.0) as usize;
    let speed = shower.speed.abs().clamp(0.25, 2.0);
    for i in 0..count {
        let k = i * 23 + 219011;
        let (x, z, top_y, span) = if i % 3 == 0 {
            // Pergola roof beams at (8 ± 3, y = 4.0, z = -14.6..-9.4).
            let side = if i % 2 == 0 { -3.0 } else { 3.0 };
            (8.0 + side, -14.6 + hash(k) * 5.2, 3.96, 3.85)
        } else {
            // Terrace railing & stone coping edge (z = -16.92).
            let span_x = (x1 - x0).max(1.0);
            (x0 + hash(k) * span_x, z0 - 0.10, 1.07, 1.05)
        };
        let period = 0.65 + 0.95 * hash(k + 1);
        let phase = (time * speed / period + hash(k + 2)).fract();
        // Bead hangs briefly at the rim, then accelerates downward under gravity.
        let fall_t = ((phase - 0.18) / 0.82).clamp(0.0, 1.0);
        let drop_y = top_y - 0.5 * 9.8 * fall_t * fall_t * 0.42;
        if drop_y < top_y - span || drop_y < 0.04 {
            continue;
        }
        let p = vec3(x, drop_y, z);
        let dist = p.distance(eye);
        if !(0.6..=20.0).contains(&dist) {
            continue;
        }
        if let Some(s) = shelter
            && i % 3 != 0
            && !s.exposed(vec3(x, top_y + 0.1, z), Vec3::NEG_Y)
        {
            continue;
        }
        let vy = -(0.6 + 6.8 * fall_t);
        let fade = (1.0 - ((dist - 13.0) / 7.0).clamp(0.0, 1.0)) * wetness;
        let mut drip = LightPoint::new(p, col * (fade * 0.85), 0.0032);
        drip.pos[3] = trail(2., vec3(0.0, vy, 0.0));
        points.push(drip);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dream_scenery::vista::{Landscape, generate};
    use glam::Vec2;

    #[test]
    fn rain_keeps_falling_round_the_lanterns_in_view() {
        let site = Site::new(Vec2::ZERO, vec2(24., 17.), 11.85);
        let town = generate(1737324, site, &Landscape::default()).unwrap();
        let lamp = town.lanterns().first().expect("a lit quay").0;
        let shower = Shower {
            kind: Downpour::Rain,
            density: 1.6,
            ..Default::default()
        };
        let drops = |eye: Vec3, t: f32| {
            let mut points = Vec::new();
            emit_lantern_rain(&mut points, &shower, eye, vec3(7., 0., -4.), t, t, &town);
            points
        };
        let near = drops(lamp + Vec3::X * 6., 3.);
        assert!((200..12_000).contains(&near.len()), "{}", near.len());
        let round = |p: &LightPoint| {
            let p = Vec3::from_slice(&p.pos);
            town.lanterns().iter().any(|l| l.0.distance(p) < 4.8)
        };
        assert!(near.iter().all(|p| round(p) && p.rgba[3] < 0.));
        // One frame later the first drop is lower, or back at the top.
        let next = drops(lamp + Vec3::X * 6., 3. + 1. / 60.);
        let fell = near[0].pos[1] - next[0].pos[1];
        assert!((0.12..0.22).contains(&fell) || fell < -4., "{fell}");
        assert!(drops(lamp + Vec3::Y * 90., 3.).is_empty());
    }
}
