//! World-space precipitation. Tile selection follows the eye, but trajectories and
//! contact with the scene are in world metres, even in a reflected view.
use crate::{
    environment::{Downpour, Shower},
    geometry::{hash, rgb},
    stage::{Camera, LightPoint},
};
use dream_scenery::vista::{Site, Vista};
use glam::{Vec3, vec2, vec3};
use std::f32::consts::TAU;

// Snowfall rate, settled snow and a cold front are different things. The
// suspended dream owns its deposits, including the partial thaw on a return.
pub(crate) mod reach;
#[derive(Default)]
pub(crate) struct Snowpack {
    pub cover: f32,
    strength: f32,
    pub contact: Option<Frost>,
    reach: Option<Box<reach::Reach>>,
    previous: Option<(Frost, Box<reach::Reach>)>,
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
    pub fn step(&mut self, weather: &Shower, gravity: f32, dt: f32) {
        (self.strength, self.cover) = self.deposits(weather, gravity, dt);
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
    pub fn refresh(&mut self, h: &crate::hotel::Hotel, new_contact: Option<Frost>) {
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

#[allow(clippy::too_many_arguments)]
pub fn precipitation(
    points: &mut Vec<LightPoint>,
    shower: &Shower,
    camera: Camera,
    time: f32,
    clock: f32,
    site: Site,
    terrain: Option<&Vista>,
    open: Option<[f32; 4]>,
) {
    use Downpour::*;
    if shower.density <= 0. {
        return;
    }
    // Relative population, vertical speed range (m/s), eddy radius and
    // typical diameter. Embers rise. The velocity clock can run backwards.
    let (population, slow, fast, eddy, diameter) = match shower.kind {
        Snow => (0.86, -0.39, -1.32, 0.27, 0.023),
        Rain => (1., -6.4, -10.6, 0., 0.012),
        Petals => (0.27, -0.46, -1.04, 0.47, 0.069),
        Embers => (0.39, 0.51, 1.82, 0.33, 0.087),
        Ash => (0.51, -0.23, -0.74, 0.29, 0.052),
        Stars => (1., -6.2, -16.5, 0., 0.265),
    };
    let (low, high) = match shower.kind {
        Snow => (vec3(0.57, 0.73, 1.), vec3(1., 0.97, 0.95)),
        Rain => (vec3(0.36, 0.54, 0.78), vec3(0.8, 0.89, 1.)),
        Petals => (vec3(1., 0.048, 0.18), vec3(1., 0.69, 0.62)),
        Embers => (vec3(1., 0.046, 0.004), vec3(1., 0.57, 0.08)),
        Ash => (vec3(0.21, 0.18, 0.17), vec3(0.74, 0.71, 0.68)),
        Stars => (vec3(0.42, 0.74, 1.), vec3(1., 0.73, 0.43)),
    };
    let tint = shower.color.map(|c| Vec3::from_slice(&rgb(c)).powf(2.2));
    let wind = vec3(shower.wind[0], 0., shower.wind[1]);
    let t = time * shower.speed;
    let fall = clock * shower.speed;
    let eye = vec3(camera.p.x, camera.eye, camera.p.y);
    let stars = matches!(shower.kind, Stars);

    // The small outdoor terrace needs its own layer to read through the
    // windows from across the ballroom. Enclosed sites have no such layer.
    let [x0, z0, x1, z1] = open.unwrap_or_default();
    let deck = vec3((x0 + x1) * 0.5, 4.8, (z0 + z1) * 0.5);
    let deck_range = ((58. - eye.distance(deck)) / 18.).clamp(0., 1.);
    let layers = [
        (eye + Vec3::Y * 1.8, vec3(9., 7., 9.), 3800.),
        (eye + Vec3::Y * 4., vec3(34., 14., 34.), 5400.),
        (deck, vec3((x1 - x0) * 0.5, 7., (z1 - z0) * 0.5), 3950.),
        (eye + Vec3::Y * 34., vec3(106., 29., 106.), 50.),
    ];
    for (layer, (center, half, count)) in layers.into_iter().enumerate() {
        if stars != (layer == 3) || (layer == 2 && (deck_range == 0. || half.min_element() <= 0.)) {
            continue;
        }
        // A room can contain the entire near field. Skip it unless it
        // crosses an opening, even when the player looks through a mirror.
        let lo = vec2(center.x - half.x, center.z - half.z);
        let hi = vec2(center.x + half.x, center.z + half.z);
        if lo.cmpge(site.center - site.half).all()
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
                let s = (TAU * phase + t * (0.68 + 0.72 * u)).sin();
                let c = (TAU * hash(k + 7) + t * (0.43 + 0.65 * size)).cos();
                drift = vec3(s, c * (0.11 + 0.18 * u), c * 0.7) * eddy;
            }
            let start = vec3(hash(k), hash(k + 1), hash(k + 2)) * period;
            let track = start + velocity * vec3(t, fall, t) + drift;
            let p = track - ((track - center) * inv).round() * period;
            // Fade out before crossing any tile boundary.
            let edge = ((p - center).abs() * inv).max_element();
            light *= ((0.5 - edge) * 10.).clamp(0., 1.);
            if layer == 2 {
                light *= deck_range;
            }
            let xz = vec2(p.x, p.z);
            let inside = ((xz - site.center).abs() - site.half).max_element() <= 0.;
            let on_deck = p.x > x0 && p.x < x1 && p.z > z0 && p.z < z1;
            if inside && !on_deck {
                continue;
            }
            let floor = if on_deck || terrain.is_none() {
                0.
            } else if let Some((land, sea)) = terrain.and_then(|v| v.terrain(xz)) {
                land.max(sea.unwrap_or(land))
            } else {
                -site.drop
            };
            let clearance = p.y - floor;
            if clearance <= 0. {
                continue;
            }
            light *= (clearance * 8.).min(1.);
            let width = diameter * shower.scale * (0.56 + size * 0.84);
            let color = tint.unwrap_or_else(|| low.lerp(high, hash(k + 8)));
            let tag = match shower.kind {
                Snow => 1.,
                Rain => trail(2., velocity * (shower.speed * 2.5)),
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
}
