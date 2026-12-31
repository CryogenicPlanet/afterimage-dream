//! Procedural physical world audio: thunder, shelter-aware rain & wind gusts,
//! edge drips, snow acoustic hush, carpet fire crackle/roar/steam, spatial
//! fountain & river water, living ballroom details (voice murmur, table glass
//! & cutlery, chandelier crystals, passing gowns), and the liquid figure.
//!
//! All synthesis runs zero-allocation on the audio thread, obeys `time_scale`,
//! pause, layer transitions, and `AcousticsBus` room reverb, and emits exact
//! zero for `WorldMix::default()`.
use super::{Game, Mode, acoustics::RoomAcoustics, from, spatial};
use crate::{
    data::{heading, xz},
    geometry::hash,
    hotel::TABLES,
    liquid::{Form, GATHERED, SOAKS},
    memory::Hall,
    precipitation::storm::gust_vector,
    wardrobe::{CAST, model_id},
};
use dream_layers::{Depth, SceneStyle};
use glam::{Vec2, Vec3, Vec3Swizzles, vec2};
use std::f32::consts::{PI, TAU};

/// Continuous and event-latched world sound state passed from `Listener::hear()`
/// to `Mixer::update()`. `Default` is completely silent so isolated unit tests
/// using `Mix::default()` stay bit-exact zero.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct WorldMix {
    // 1. Thunder (triggered once per arrival from WeatherState::thunder_cue())
    pub thunder_serial: u32,
    pub thunder_intensity: f32,
    pub thunder_pan: f32,
    pub indoor_muffle: f32,

    // 2. Rain, wind, edge drips, and snow hush
    pub rain_rate: f32,
    pub rain_open: f32,
    pub rain_roof: f32,
    pub rain_glass: f32,
    pub drip_rate: f32,
    pub drip_gain: Vec2,
    pub wind_speed: f32,
    pub wind_pan: f32,
    pub wind_indoor: f32,
    pub snow_hush: f32,

    // 3. Carpet fire (placed at fire's centre in src/fire.rs)
    pub fire_gain: Vec2,
    pub fire_area: f32,
    pub fire_hiss: f32,

    // 4. Fountain & river (placed at source, zero when frozen)
    pub fountain_gain: Vec2,
    pub fountain_flow: f32,
    pub river_gain: Vec2,
    pub river_flow: f32,

    // 5. The room (murmur, table clinks, chandelier crystals, passing gown)
    pub murmur_gain: Vec2,
    pub murmur_density: f32,
    pub table_gain: Vec2,
    pub table_activity: f32,
    pub chandelier_gain: Vec2,
    pub chandelier_sway: f32,
    pub gown_gain: Vec2,
    pub gown_speed: f32,
    pub gown_phase: f32,

    // 6. The water figure (waterFigure('Mira'), src/liquid.rs)
    pub figure_gain: Vec2,
    pub figure_rise: f32,
    pub figure_rising: f32,
    pub figure_stand: f32,
    pub figure_motion: f32,
    pub figure_collapse: f32,
    pub figure_collapsing: f32,

    // Shared mix context
    pub chat_duck: f32,
}

/// Simulation-thread sensor tracking edge-triggered world events (thunder
/// arrivals, blasts exciting chandeliers, fire dousing steam, guest gown motion).
#[derive(Clone, Copy)]
pub(super) struct WorldTracker {
    last_time: f32,
    last_eye: Option<Vec2>,
    prev_thunder_age: Option<f32>,
    thunder_serial: u32,
    thunder_intensity: f32,
    thunder_dir: Vec2,
    last_blast: u64,
    chandelier_impulse: f32,
    prev_fire_hot: usize,
    last_fire_pos: Vec3,
    douse_hiss: f32,
    guest_pos: [Vec2; CAST],
    guest_valid: bool,
}

impl Default for WorldTracker {
    fn default() -> Self {
        Self {
            last_time: 0.0,
            last_eye: None,
            prev_thunder_age: None,
            thunder_serial: 0,
            thunder_intensity: 0.0,
            thunder_dir: vec2(0.0, -1.0),
            last_blast: 0,
            chandelier_impulse: 0.0,
            prev_fire_hot: 0,
            last_fire_pos: Vec3::ZERO,
            douse_hiss: 0.0,
            guest_pos: [Vec2::ZERO; CAST],
            guest_valid: false,
        }
    }
}

fn wears_gown(actor_index: usize) -> bool {
    let m = model_id(actor_index);
    m == 0 || (m >= 4 && m.is_multiple_of(2))
}

/// Nearest point on the perimeter of an axis-aligned 2D box `[x0, z0, x1, z1]`.
fn nearest_rect_edge(p: Vec2, x0: f32, z0: f32, x1: f32, z1: f32) -> Vec2 {
    let clamped = vec2(p.x.clamp(x0, x1), p.y.clamp(z0, z1));
    let inside = p.x > x0 && p.x < x1 && p.y > z0 && p.y < z1;
    if !inside {
        return clamped;
    }
    let dl = p.x - x0;
    let dr = x1 - p.x;
    let dt = p.y - z0;
    let db = z1 - p.y;
    let m = dl.min(dr).min(dt).min(db);
    if m == dl {
        vec2(x0, p.y)
    } else if m == dr {
        vec2(x1, p.y)
    } else if m == dt {
        vec2(p.x, z0)
    } else {
        vec2(p.x, z1)
    }
}

impl WorldTracker {
    pub(super) fn reset(&mut self) {
        *self = Self::default();
    }

    pub(super) fn sense(
        &mut self,
        g: &Game,
        acoustics: &RoomAcoustics,
        entering: bool,
        shocked: bool,
    ) -> WorldMix {
        let now = g.time();
        let eye = g.viewpoint();
        let eye_pos = xz(eye.p, eye.eye);
        let fwd = heading(eye.yaw).normalize_or_zero();
        let fwd = if fwd.length_squared() < 0.5 {
            vec2(0.0, 1.0)
        } else {
            fwd
        };
        let right = (-fwd).perp();

        let dt = if entering || self.last_eye.is_none() {
            0.0
        } else {
            (now - self.last_time).clamp(0.0, 0.1)
        };
        let player_speed = if dt > 1e-4
            && let Some(prev) = self.last_eye
        {
            let d = eye.p.distance(prev);
            if d < 1.5 { d / dt } else { 0.0 }
        } else {
            0.0
        };
        self.last_time = now;
        self.last_eye = Some(eye.p);

        if entering {
            self.last_blast = g.world.flight.serial;
            self.chandelier_impulse = 0.0;
            self.douse_hiss = 0.0;
            self.prev_fire_hot = g.world.fire.hot.len();
            self.guest_valid = false;
        }

        let weather = g.mood.weather();
        let storm = &g.world.snow.state;
        let shelter = g.world.snow.shelter();
        let in_excursion = g.excursion.is_some();
        let in_orchard = g
            .set
            .memory
            .is_some_and(|w| matches!(w.hall, Hall::Orchard));
        let in_conservatory = g.set.depth == Depth::Archive
            || g.set
                .room()
                .is_some_and(|r| r.style == SceneStyle::Conservatory);
        let in_hotel_main = g.set.room().is_none() && !in_excursion;

        let exposed = in_excursion
            || in_orchard
            || shelter.is_some_and(|s| s.exposed(eye_pos, Vec3::NEG_Y))
            || (shelter.is_none()
                && g.hotel.uncovered.is_some_and(|[x0, z0, x1, z1]| {
                    eye.p.x >= x0 && eye.p.x <= x1 && eye.p.y >= z0 && eye.p.y <= z1
                }));
        let under_canopy = !in_excursion
            && shelter
                .and_then(|s| s.canopy)
                .is_some_and(|[cx0, cz0, cx1, cz1, cy]| {
                    eye.p.x >= cx0
                        && eye.p.x <= cx1
                        && eye.p.y >= cz0
                        && eye.p.y <= cz1
                        && eye.eye < cy
                });
        let near_arch =
            in_hotel_main && !exposed && eye.p.x.abs() < 4.2 && (-8.5..=-4.2).contains(&eye.p.y);
        let ballroom_open = shelter.is_some_and(|s| s.ballroom_open);

        // Acoustic muffle through hotel walls/roof (0 outdoors -> ~0.88 deep wing).
        let indoor_muffle = if exposed {
            0.0
        } else if under_canopy {
            0.28
        } else if near_arch {
            0.34
        } else if in_conservatory {
            0.52
        } else if in_hotel_main && eye.p.x.abs() < 10.0 && eye.p.y > -8.05 && eye.p.y < 9.0 {
            0.66
        } else {
            (0.84 - acoustics.openness * 0.45).clamp(0.42, 0.90)
        };

        // 1. Thunder from WeatherState::thunder_cue().
        let cue = storm.thunder_cue();
        if entering {
            self.prev_thunder_age = cue.map(|(age, _)| age);
        } else if let Some((age, strength)) = cue {
            let is_new = match self.prev_thunder_age {
                None => true,
                Some(prev) => age + 0.02 < prev,
            };
            if is_new && strength > 0.01 {
                self.thunder_serial = self.thunder_serial.wrapping_add(1).max(1);
                self.thunder_intensity = strength.clamp(0.18, 1.6);
                let u = hash(
                    (self.thunder_serial as usize)
                        .wrapping_mul(37)
                        .wrapping_add(11),
                );
                let az = (u - 0.5) * 1.48;
                self.thunder_dir = vec2(az.sin(), -az.cos());
            }
            self.prev_thunder_age = Some(age);
        } else {
            self.prev_thunder_age = None;
        }
        let thunder_pan = (self.thunder_dir.dot(right) * 0.65).clamp(-0.65, 0.65);

        // 2. Rain (stone terrace / under roof / behind glass), wind gusts, edge drips, snow hush.
        let rain_moving = weather.speed.abs() > 1e-4 && g.mood.gravity > 0.02;
        let rain_rate = if rain_moving {
            storm.rain_rate.max(weather.rain() * 0.25).clamp(0.0, 2.0)
        } else {
            0.0
        };
        let (rain_open, rain_roof, rain_glass) = if rain_rate <= 0.005 {
            (0.0, 0.0, 0.0)
        } else if exposed {
            (1.0, 0.0, 0.0)
        } else if under_canopy {
            (0.32, 0.92, 0.0)
        } else if in_conservatory {
            (0.06, 0.22, 0.96)
        } else if near_arch {
            (0.42, 0.68, 0.26)
        } else if in_hotel_main {
            // Distance to the tall north ballroom French windows along z = -7.93.
            let win_l = vec2(-3.18, -7.93).distance(eye.p);
            let win_r = vec2(3.18, -7.93).distance(eye.p);
            let win_wall = if eye.p.x.abs() < 10.2 {
                (eye.p.y - (-7.93)).abs()
            } else {
                20.0
            };
            let glass_dist = win_l.min(win_r).min(win_wall + 0.6);
            let glass = (1.0 - glass_dist / 6.2).clamp(0.0, 1.0);
            let roof = if eye.p.y >= 9.0 { 0.42 } else { 0.56 };
            let open_spill = (1.0 - eye.p.distance(vec2(0.0, -8.05)) / 11.0).clamp(0.0, 1.0) * 0.24;
            (open_spill, roof * (1.0 - 0.35 * glass), glass * 0.92)
        } else {
            (0.0, 0.48, 0.18)
        };

        // Single audible drips from nearby eaves, canopy perimeter, or wet terrace ledges.
        let wet_drip = (rain_rate * 0.72 + storm.wetness * 0.65).clamp(0.0, 1.25);
        let (drip_rate, drip_gain) = if wet_drip > 0.08 && g.mood.gravity > 0.05 && !in_excursion {
            let mut best_d2 = 6.8 * 6.8;
            let mut best_pos = None;
            if let Some([x0, _z0, x1, z1]) = g.hotel.uncovered {
                // Roof eaves line along the terrace facade (z = -8.05).
                let eave = vec2(eye.p.x.clamp(x0, x1), z1);
                let d2 = eave.distance_squared(eye.p);
                if d2 < best_d2 {
                    best_d2 = d2;
                    best_pos = Some(xz(eave, 1.1));
                }
            }
            if let Some([cx0, cz0, cx1, cz1, _cy]) = shelter.and_then(|s| s.canopy) {
                let edge = nearest_rect_edge(eye.p, cx0, cz0, cx1, cz1);
                let d2 = edge.distance_squared(eye.p);
                if d2 < best_d2 {
                    best_d2 = d2;
                    best_pos = Some(xz(edge, 1.2));
                }
            }
            if let Some(s) = shelter {
                for &[lx0, lz0, lx1, lz1, top] in &s.ledges {
                    let q = vec2(eye.p.x.clamp(lx0, lx1), eye.p.y.clamp(lz0, lz1));
                    let d2 = q.distance_squared(eye.p);
                    if d2 < best_d2 {
                        best_d2 = d2;
                        best_pos = Some(xz(q, top));
                    }
                }
            }
            if let Some(p) = best_pos {
                let prox = (1.0 - best_d2.sqrt() / 6.8).clamp(0.0, 1.0);
                let muffle = if exposed || under_canopy || near_arch {
                    1.0
                } else {
                    0.35
                };
                (
                    (wet_drip * prox).clamp(0.0, 1.0),
                    spatial(g, p, muffle, 4.6),
                )
            } else {
                (0.0, Vec2::ZERO)
            }
        } else {
            (0.0, Vec2::ZERO)
        };

        // Wind gusts following `gust_vector()`.
        let gust = gust_vector(&weather, storm.clock);
        let gust_mag = gust.length();
        let wind_raw = (gust_mag / 8.5).clamp(0.0, 1.25);
        let wind_pan = if gust_mag > 0.05 {
            (gust.normalize().dot(right) * 0.78).clamp(-0.78, 0.78)
        } else {
            0.0
        };
        let wind_exposure = if exposed {
            1.0
        } else if under_canopy || near_arch {
            0.68
        } else if in_conservatory {
            0.34
        } else {
            0.22
        };
        let wind_speed = (wind_raw * wind_exposure).clamp(0.0, 1.0);
        let wind_indoor = indoor_muffle;

        // Snow acoustic absorption: settled snow and snowfall quiet the world.
        let snow_presence =
            (g.world.snow.cover * 0.82 + storm.snow_rate.min(1.5) * 0.35 + weather.snow() * 0.25)
                .clamp(0.0, 1.0);
        let snow_hush = if exposed || under_canopy {
            snow_presence
        } else {
            snow_presence * 0.35
        };

        // 3. Carpet fire (placed at fire's centre in src/fire.rs).
        let hot = &g.world.fire.hot;
        let cur_hot = hot.len();
        let fire_center = if !hot.is_empty() {
            let sum = hot.iter().copied().fold(Vec3::ZERO, |a, b| a + b);
            Some(sum / cur_hot as f32)
        } else {
            g.flame_origin()
        };
        if let Some(c) = fire_center {
            self.last_fire_pos = c;
        }
        // Detect sudden water dousing (`soak()` / `douse()` / `extinguish()`) while burning.
        if !entering && self.prev_fire_hot > 0 {
            let dropped = self.prev_fire_hot.saturating_sub(cur_hot);
            if dropped >= 3 || (cur_hot == 0 && g.world.fire.damaged() > 0.0) {
                let burst = ((dropped as f32) / 10.0).clamp(0.45, 1.0);
                self.douse_hiss = self.douse_hiss.max(burst);
            }
        }
        self.prev_fire_hot = cur_hot;
        if dt > 0.0 && self.douse_hiss > 0.0 {
            self.douse_hiss *= (-dt / 1.35).exp();
            if self.douse_hiss < 0.005 {
                self.douse_hiss = 0.0;
            }
        }

        let (fire_gain, fire_area, fire_hiss) = if let Some(center) = fire_center {
            let area_m2 = if cur_hot > 0 {
                cur_hot as f32 * (0.125 * 0.125)
            } else {
                0.25
            };
            let area = (area_m2 / 2.2).clamp(0.08, 1.0);
            let rain_on_fire = if rain_rate > 0.02 {
                let fire_exposed = in_excursion
                    || shelter.is_some_and(|s| s.exposed(center + Vec3::Y * 0.25, Vec3::NEG_Y));
                if fire_exposed {
                    (rain_rate * 0.85).clamp(0.0, 1.0)
                } else {
                    0.0
                }
            } else {
                0.0
            };
            let liquid_on_fire = g
                .liquid
                .as_ref()
                .and_then(|l| {
                    let b = l.beats.back()?;
                    let d = b.motion.pos.distance(center.xz());
                    (d < 4.5 && (b.form == Form::Loose || b.since < SOAKS))
                        .then_some((1.0 - d / 4.5).clamp(0.0, 1.0) * 0.9)
                })
                .unwrap_or(0.0);
            let hiss = rain_on_fire
                .max(liquid_on_fire)
                .max(self.douse_hiss)
                .clamp(0.0, 1.0);
            (spatial(g, center + Vec3::Y * 0.35, 1.0, 9.5), area, hiss)
        } else if self.douse_hiss > 0.01 {
            // Lingering steam hiss right after water extinguishes the carpet.
            (
                spatial(g, self.last_fire_pos + Vec3::Y * 0.25, 0.9, 8.5),
                0.0,
                self.douse_hiss,
            )
        } else {
            (Vec2::ZERO, 0.0, 0.0)
        };

        // 4. Fountain & river (placed at source, frozen when dream freezes water).
        let time_frozen = g.mood.time_scale <= 0.01;
        let gravity_frozen = g.mood.gravity <= 0.02;
        let frost_reaches = |p: Vec2| {
            g.world
                .snow
                .contacts()
                .any(|c| c.origin.xz().distance(p) < (1.6 + c.age * 3.8).min(9.5))
        };

        let (fountain_gain, fountain_flow) = if !in_excursion && !gravity_frozen && !time_frozen {
            let hotel_f = g.hotel.fountains.iter().copied();
            let prop_f = g
                .mood
                .props
                .iter()
                .filter(|p| matches!(p.asset.as_str(), "fountain" | "waterfall"))
                .map(|p| p.at());
            let room_f = g
                .set
                .room()
                .into_iter()
                .flat_map(|r| &r.props)
                .filter(|p| matches!(p.kind.as_str(), "waterfall" | "fountain"))
                .map(|p| vec2(p.at[0], p.at[2]));
            if let Some(wet) = hotel_f.chain(prop_f).chain(room_f).min_by(|a, b| {
                a.distance_squared(eye.p)
                    .total_cmp(&b.distance_squared(eye.p))
            }) && wet.distance_squared(eye.p) < 22.0 * 22.0
                && !frost_reaches(wet)
            {
                let flow = g.mood.gravity.sqrt().clamp(0.18, 1.45);
                (spatial(g, xz(wet, 0.95), 1.0, 5.0), flow)
            } else {
                (Vec2::ZERO, 0.0)
            }
        } else {
            (Vec2::ZERO, 0.0)
        };

        let landscape = &g.mood.environment.landscape;
        let (river_gain, river_flow) = if gravity_frozen || time_frozen {
            (Vec2::ZERO, 0.0)
        } else if let Some(e) = &g.excursion {
            if e.aqueduct() {
                let flow = g
                    .mood
                    .environment
                    .cascade
                    .map_or(0.0, |c| c.flow.abs().clamp(0.0, 1.5));
                if flow > 0.01 && !frost_reaches(eye.p) {
                    (Vec2::splat(0.55), flow)
                } else {
                    (Vec2::ZERO, 0.0)
                }
            } else if !e.detached() {
                let still_ice =
                    landscape.waves <= 0.01 && landscape.current.abs() <= 0.01 && !e.wet();
                if still_ice || frost_reaches(eye.p) {
                    (Vec2::ZERO, 0.0)
                } else {
                    let mut w_sum = 0.0_f32;
                    let mut pan_sum = 0.0_f32;
                    let mut closest_prox = 0.0_f32;
                    let water_at = |q: Vec2| {
                        e.surface
                            .terrain(q)
                            .and_then(|(y, sea)| sea.filter(|level| *level > y + 0.015))
                    };
                    if let Some(sea) = water_at(eye.p) {
                        let vert = (1.0 - (eye.eye - sea).abs() / 11.0).max(0.0);
                        w_sum += vert * 1.4;
                        closest_prox = closest_prox.max(vert);
                    }
                    for &(r, ring_w) in &[(2.0_f32, 0.85), (5.5, 0.52), (11.0, 0.24), (18.0, 0.14)]
                    {
                        for k in 0..8 {
                            let a = k as f32 * std::f32::consts::FRAC_PI_4;
                            let dir = vec2(a.sin(), a.cos());
                            let q = eye.p + dir * r;
                            if let Some(sea) = water_at(q) {
                                let vert = (1.0 - (eye.eye - sea).abs() / 12.0).max(0.0);
                                let w = ring_w * vert;
                                if w > 0.0 {
                                    w_sum += w;
                                    pan_sum += dir.dot(right) * w;
                                    closest_prox = closest_prox.max(w);
                                }
                            }
                        }
                    }
                    if w_sum > 0.01 {
                        let pan = (pan_sum / w_sum).clamp(-0.82, 0.82);
                        let prox = (closest_prox.max((w_sum * 0.16).min(0.85))).clamp(0.0, 1.0);
                        let flow = ((0.42
                            + 0.36 * landscape.current.abs().min(2.2)
                            + 0.24 * landscape.waves.min(2.2))
                            * g.mood.gravity.sqrt())
                        .clamp(0.12, 1.4);
                        (vec2((1.0 - pan).sqrt(), (1.0 + pan).sqrt()) * prox, flow)
                    } else {
                        (Vec2::ZERO, 0.0)
                    }
                }
            } else {
                (Vec2::ZERO, 0.0)
            }
        } else if in_hotel_main
            && exposed
            && eye.p.y < -9.5
            && (landscape.river > 0.5 || landscape.water > 1.5)
            && (landscape.waves > 0.01 || landscape.current.abs() > 0.01 || landscape.water > 1.5)
            && !frost_reaches(eye.p)
        {
            // Soft distant alpine river or risen floodwater across the valley (-Z) from the terrace.
            let flood = ((landscape.water - 1.5) / 18.0).clamp(0.0, 1.0);
            let edge_prox = ((-eye.p.y - 9.5) / 7.2).clamp(0.0, 1.0);
            let pan = (vec2(0.0, -1.0).dot(right) * 0.72).clamp(-0.72, 0.72);
            let flow = ((0.35 + 0.25 * landscape.current.abs().min(2.0) + 0.35 * flood)
                * g.mood.gravity.sqrt())
            .clamp(0.15, 1.2);
            let gain = (0.24 * edge_prox + 0.32 * flood * (0.4 + 0.6 * edge_prox)).min(0.62);
            (vec2((1.0 - pan).sqrt(), (1.0 + pan).sqrt()) * gain, flow)
        } else {
            (Vec2::ZERO, 0.0)
        };

        // 5a. Room murmur of voices (scales with nearby calm guests, quiet when shocked/fire).
        let calm_room = !shocked && !g.mood.fire && !g.hunted() && !in_excursion;
        let dancing = g.director.live() && g.director.current.as_ref().is_some_and(|r| r.duet());
        let (murmur_gain, murmur_density) = if calm_room {
            let mut count = 0_u32;
            let mut w_sum = 0.0_f32;
            let mut pos_sum = Vec2::ZERO;
            for (i, a) in g.people.iter().enumerate() {
                if !g.alive(i) || a.frozen() || a.burning() {
                    continue;
                }
                let d2 = a.pos.distance_squared(eye.p);
                if d2 < 13.5 * 13.5 {
                    let w = 1.0 / (1.0 + d2 * 0.08);
                    count += 1;
                    w_sum += w;
                    pos_sum += a.pos * w;
                }
            }
            if count >= 2 && w_sum > 0.0 {
                let density = ((count - 1) as f32 / 9.0).clamp(0.15, 1.0);
                let dance_trim = if dancing { 0.55 } else { 1.0 };
                (from(g, pos_sum / w_sum, dance_trim, 9.5), density)
            } else {
                (Vec2::ZERO, 0.0)
            }
        } else {
            (Vec2::ZERO, 0.0)
        };

        // 5b. Small glass clinks & cutlery at the tables.
        let (table_gain, table_activity) = if calm_room && in_hotel_main {
            let mut best_score = 0.0_f32;
            let mut best_table = None;
            let mut best_act = 0.0_f32;
            for &tpos in &TABLES {
                let d2 = tpos.distance_squared(eye.p);
                if d2 > 13.0 * 13.0 {
                    continue;
                }
                let mut seated_near = 0_u32;
                for (i, a) in g.people.iter().enumerate() {
                    if g.alive(i) && !a.frozen() && a.pos.distance_squared(tpos) < 3.8 * 3.8 {
                        seated_near += 1;
                    }
                }
                if seated_near == 0 {
                    continue;
                }
                let act = (seated_near as f32 / 3.0).clamp(0.28, 1.0);
                let score = act / (1.0 + d2 / 22.0);
                if score > best_score {
                    best_score = score;
                    best_table = Some(tpos);
                    best_act = act;
                }
            }
            if let Some(tp) = best_table {
                (spatial(g, xz(tp, 0.92), 1.0, 7.2), best_act)
            } else {
                (Vec2::ZERO, 0.0)
            }
        } else {
            (Vec2::ZERO, 0.0)
        };

        // 5c. Chandelier crystal ringing very softly when wind or a blast moves it.
        if !entering {
            for blast in &g.world.flight.bursts {
                if blast.id > self.last_blast {
                    for f in g
                        .hotel
                        .fixtures
                        .all
                        .iter()
                        .filter(|f| f.kind == "chandelier" && !f.hidden())
                    {
                        let d = f.pos.distance(blast.at);
                        let exc = (blast.radius * 0.55 / (1.0 + d * 0.12)).clamp(0.18, 1.0);
                        self.chandelier_impulse = self.chandelier_impulse.max(exc);
                    }
                }
            }
        }
        self.last_blast = g.world.flight.serial;
        if dt > 0.0 && self.chandelier_impulse > 0.0 {
            self.chandelier_impulse *= (-dt / 2.4).exp();
            if self.chandelier_impulse < 0.005 {
                self.chandelier_impulse = 0.0;
            }
        }

        let (chandelier_gain, chandelier_sway) = if !in_excursion {
            let nearest = g
                .hotel
                .fixtures
                .all
                .iter()
                .filter(|f| f.kind == "chandelier" && !f.hidden())
                .min_by(|a, b| {
                    a.pos
                        .distance_squared(eye_pos)
                        .total_cmp(&b.pos.distance_squared(eye_pos))
                });
            if let Some(ch) = nearest {
                let draft = if ballroom_open {
                    1.0
                } else if ch.pos.z < -1.0 {
                    0.52
                } else {
                    0.26
                };
                let wind_sway = ((gust_mag - 1.6) / 6.0).clamp(0.0, 1.0) * draft;
                let thunder_sway = if storm
                    .thunder_cue()
                    .is_some_and(|(age, strn)| age < 1.8 && strn > 0.55)
                {
                    0.26
                } else {
                    0.0
                };
                let sway = wind_sway
                    .max(self.chandelier_impulse)
                    .max(thunder_sway)
                    .clamp(0.0, 1.0);
                if sway > 0.01 && ch.pos.distance_squared(eye_pos) < 16.0 * 16.0 {
                    (spatial(g, ch.pos, 1.0, 10.5), sway)
                } else {
                    (Vec2::ZERO, 0.0)
                }
            } else {
                (Vec2::ZERO, 0.0)
            }
        } else {
            (Vec2::ZERO, 0.0)
        };

        // 5d. Fabric of a gown passing within 2 m.
        let mut best_gown = 0.0_f32;
        let mut gown_gain = Vec2::ZERO;
        let mut gown_speed = 0.0_f32;
        let mut gown_phase = 0.0_f32;
        for (i, a) in g.people.iter().enumerate() {
            let prev_p = if self.guest_valid {
                self.guest_pos[i]
            } else {
                a.pos
            };
            self.guest_pos[i] = a.pos;
            if in_excursion || !g.alive(i) || a.frozen() || !wears_gown(i) {
                continue;
            }
            let d = a.pos.distance(eye.p);
            if d >= 2.0 {
                continue;
            }
            let step_speed = if dt > 1e-4 {
                let dp = a.pos.distance(prev_p);
                if dp < 1.5 {
                    (dp / dt / 1.35).min(1.0)
                } else {
                    0.0
                }
            } else {
                0.0
            };
            let brush = if d < 1.35 {
                (player_speed / 2.6).min(0.65)
            } else {
                0.0
            };
            let motion = a.gait.max(step_speed).max(brush).clamp(0.0, 1.0);
            if motion <= 0.04 {
                continue;
            }
            let prox = ((2.0 - d) / 2.0).powf(1.25).clamp(0.0, 1.0);
            let score = prox * motion;
            if score > best_gown {
                best_gown = score;
                gown_gain = spatial(g, xz(a.pos, a.floor + 0.85), prox, 2.2);
                gown_speed = motion;
                gown_phase = a.travel;
            }
        }
        self.guest_valid = true;

        // 6. The water figure (`waterFigure('Mira')`, `src/liquid.rs`).
        let (
            figure_gain,
            figure_rise,
            figure_rising,
            figure_stand,
            figure_motion,
            figure_collapse,
            figure_collapsing,
        ) = if let Some(l) = &g.liquid
            && let Some(beat) = l.beats.back()
            && !time_frozen
        {
            let fig_pos = xz(beat.motion.pos, beat.motion.floor + 1.0);
            let gain = spatial(g, fig_pos, 1.0, 8.8);
            match beat.form {
                Form::Figure(_) | Form::Lifted => {
                    if beat.since < GATHERED {
                        let u = (beat.since / GATHERED).clamp(0.0, 1.0);
                        let rise_env =
                            (u * 5.0).min(1.0) * (1.0 - ((u - 0.76) / 0.24).clamp(0.0, 1.0));
                        let stand_blend = ((u - 0.68) / 0.32).clamp(0.0, 1.0);
                        (gain, u, rise_env, stand_blend, 0.0, 0.0, 0.0)
                    } else {
                        (
                            gain,
                            1.0,
                            0.0,
                            1.0,
                            beat.motion.gait.clamp(0.0, 1.0),
                            0.0,
                            0.0,
                        )
                    }
                }
                Form::Loose => {
                    if beat.since < SOAKS {
                        let c = (beat.since / SOAKS).clamp(0.0, 1.0);
                        let env = (1.0 - c).powf(0.75);
                        (gain, 0.0, 0.0, 0.0, 0.0, c, env)
                    } else {
                        (Vec2::ZERO, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0)
                    }
                }
            }
        } else {
            (Vec2::ZERO, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0)
        };

        let chat_duck = if matches!(g.mode, Mode::Chat(_)) {
            0.48
        } else {
            1.0
        };

        WorldMix {
            thunder_serial: self.thunder_serial,
            thunder_intensity: self.thunder_intensity,
            thunder_pan,
            indoor_muffle,
            rain_rate,
            rain_open,
            rain_roof,
            rain_glass,
            drip_rate,
            drip_gain,
            wind_speed,
            wind_pan,
            wind_indoor,
            snow_hush,
            fire_gain,
            fire_area,
            fire_hiss,
            fountain_gain,
            fountain_flow,
            river_gain,
            river_flow,
            murmur_gain,
            murmur_density,
            table_gain,
            table_activity,
            chandelier_gain,
            chandelier_sway,
            gown_gain,
            gown_speed,
            gown_phase,
            figure_gain,
            figure_rise,
            figure_rising,
            figure_stand,
            figure_motion,
            figure_collapse,
            figure_collapsing,
            chat_duck,
        }
    }
}

// ---------- Low-cost deterministic DSP primitives (zero heap, zero NaN) ----------

#[inline]
fn next_u32(rng: &mut u32) -> u32 {
    *rng = rng.wrapping_mul(1664525).wrapping_add(1013904223);
    *rng
}

#[inline]
fn next_unit(rng: &mut u32) -> f32 {
    (next_u32(rng) >> 8) as f32 * (1.0 / 16_777_216.0)
}

#[inline]
fn next_noise(rng: &mut u32) -> f32 {
    (next_u32(rng) as i32) as f32 * (1.0 / i32::MAX as f32)
}

#[inline]
fn flush(x: f32) -> f32 {
    if x.abs() < 1e-18 { 0.0 } else { x }
}

/// Smooth polynomial sine on `[0, TAU)` with exact zero at `0` and `PI`.
#[inline]
fn fast_sin(phase: f32) -> f32 {
    let x = if phase > PI { phase - TAU } else { phase };
    let y = 1.273_239_5 * x - 0.405_284_73 * x * x.abs();
    y * (0.775 + 0.225 * y.abs())
}

/// Cytomic Topology-Preserving Transform (TPT) SVF coefficients.
/// Unconditionally stable all the way up to `0.45 * sample_rate` (including 14 kHz at 48 kHz).
#[derive(Clone, Copy, Default)]
struct SvfCoeffs {
    a1: f32,
    a2: f32,
    a3: f32,
    k: f32,
}

impl SvfCoeffs {
    fn new(freq_hz: f32, q: f32, sample_rate: f32) -> Self {
        let fc = freq_hz.clamp(18.0, sample_rate * 0.44);
        let g = (PI * fc / sample_rate).tan();
        let k = 1.0 / q.clamp(0.35, 18.0);
        let a1 = 1.0 / (1.0 + g * (g + k));
        let a2 = g * a1;
        let a3 = g * a2;
        Self { a1, a2, a3, k }
    }
}

#[derive(Clone, Copy, Default)]
struct Svf {
    ic1: f32,
    ic2: f32,
}

impl Svf {
    #[inline]
    fn step(&mut self, x: f32, c: SvfCoeffs) -> (f32, f32, f32) {
        let v3 = x - self.ic2;
        let v1 = c.a1 * self.ic1 + c.a2 * v3;
        let v2 = self.ic2 + c.a2 * self.ic1 + c.a3 * v3;
        self.ic1 = flush(2.0 * v1 - self.ic1);
        self.ic2 = flush(2.0 * v2 - self.ic2);
        let hp = x - c.k * v1 - v2;
        (v2, v1, hp)
    }
}

/// Coupled-form damped sinusoidal modal resonator (4 multiplies/sample, click-free onset).
#[derive(Clone, Copy, Default)]
struct Modal {
    re: f32,
    im: f32,
    c: f32,
    s: f32,
    attack: f32,
    attack_inc: f32,
    pan: Vec2,
    active: bool,
}

impl Modal {
    fn trigger(&mut self, freq_hz: f32, decay_s: f32, attack_s: f32, amp: f32, pan: Vec2, sr: f32) {
        let omega = TAU * freq_hz.clamp(40.0, sr * 0.44) / sr;
        let r = (-1.0 / (decay_s.max(0.0004) * sr)).exp();
        let (sin_w, cos_w) = omega.sin_cos();
        self.re = amp;
        self.im = 0.0;
        self.c = cos_w * r;
        self.s = sin_w * r;
        self.attack = 0.0;
        self.attack_inc = 1.0 / (attack_s.max(0.0003) * sr);
        self.pan = pan;
        self.active = true;
    }

    #[inline]
    fn sample(&mut self) -> Vec2 {
        if !self.active {
            return Vec2::ZERO;
        }
        let next_re = self.re * self.c - self.im * self.s;
        let next_im = self.re * self.s + self.im * self.c;
        self.re = next_re;
        self.im = next_im;
        self.attack = (self.attack + self.attack_inc).min(1.0);
        if self.re * self.re + self.im * self.im < 1e-11 {
            self.active = false;
            return Vec2::ZERO;
        }
        self.pan * (self.im * self.attack)
    }
}

/// Upward-chirping Minnaert air-bubble plip for realistic water drips & gurgles.
#[derive(Clone, Copy, Default)]
struct Bubble {
    phase: f32,
    omega: f32,
    d_omega: f32,
    env: f32,
    decay: f32,
    attack: f32,
    attack_inc: f32,
    pan: Vec2,
}

impl Bubble {
    fn trigger(
        &mut self,
        f0_hz: f32,
        chirp_ratio: f32,
        decay_s: f32,
        amp: f32,
        pan: Vec2,
        sr: f32,
    ) {
        let f0 = f0_hz.clamp(120.0, sr * 0.40);
        let tau = decay_s.clamp(0.003, 0.06);
        self.phase = 0.0;
        self.omega = TAU * f0 / sr;
        self.d_omega = (TAU * f0 * chirp_ratio / sr) / (tau * 2.2 * sr);
        self.env = amp;
        self.decay = (-1.0 / (tau * sr)).exp();
        self.attack = 0.0;
        self.attack_inc = 1.0 / (0.0012 * sr);
        self.pan = pan;
    }

    #[inline]
    fn sample(&mut self, ts: f32) -> Vec2 {
        if self.env <= 1e-5 {
            self.env = 0.0;
            return Vec2::ZERO;
        }
        self.phase += self.omega;
        if self.phase >= TAU {
            self.phase -= TAU;
        }
        self.omega = (self.omega + self.d_omega * ts).min(0.44 * TAU);
        self.env *= self.decay;
        self.attack = (self.attack + self.attack_inc).min(1.0);
        self.pan * (fast_sin(self.phase) * self.env * self.attack)
    }
}

/// One lobe of a multi-lobe rolling thunder discharge.
#[derive(Clone, Copy, Default)]
struct ThunderLobe {
    start: f32,
    attack: f32,
    decay: f32,
    amp: f32,
    pan_bias: f32,
}

/// Multi-lobe physical thunder voice (near crack/tear + 6..9 s valley roll).
#[derive(Clone, Copy, Default)]
struct ThunderVoice {
    active: bool,
    releasing: bool,
    release_env: f32,
    age: f32,
    duration: f32,
    intensity: f32,
    nearness: f32,
    lobes: [ThunderLobe; 6],
    lp1_l: Svf,
    lp2_l: Svf,
    lp1_r: Svf,
    lp2_r: Svf,
    hp_l: Svf,
    hp_r: Svf,
    crack_bp_l: Svf,
    crack_bp_r: Svf,
}

impl ThunderVoice {
    fn trigger(&mut self, intensity: f32, seed: u32) {
        let mut r = seed.wrapping_mul(0x9e37_79b9) ^ 0x51a7_3c11;
        let nearness = ((intensity - 0.55) / 0.72).clamp(0.0, 1.0);
        let dur = 6.2 + (1.0 - nearness) * 2.1 + next_unit(&mut r) * 0.65;
        let mut lobes = [ThunderLobe::default(); 6];
        // Lobe 0: primary arrival (sharp for near strokes, rolling swell for far strokes).
        lobes[0] = ThunderLobe {
            start: 0.0,
            attack: 0.010 + (1.0 - nearness) * 0.24,
            decay: 0.85 + (1.0 - nearness) * 0.55,
            amp: 1.0,
            pan_bias: 0.0,
        };
        // Lobes 1..5: tortuous branch arrivals & valley echoes spanning 6..9 s.
        let bases = [0.85, 1.95, 3.30, 4.75, 6.10];
        for (idx, &base) in bases.iter().enumerate() {
            let k = idx + 1;
            let scale = dur / 7.8;
            let jitter = (next_unit(&mut r) - 0.5) * 0.36;
            lobes[k] = ThunderLobe {
                start: (base * scale + jitter).max(0.35),
                attack: 0.14 + next_unit(&mut r) * 0.24,
                decay: 0.78 + next_unit(&mut r) * 0.86,
                amp: (0.98 - idx as f32 * 0.10) * (0.72 + 0.44 * next_unit(&mut r)),
                pan_bias: (next_unit(&mut r) - 0.5) * 0.52,
            };
        }
        *self = Self {
            active: true,
            releasing: false,
            release_env: 1.0,
            age: 0.0,
            duration: dur,
            intensity: intensity.clamp(0.18, 1.6),
            nearness,
            lobes,
            ..Default::default()
        };
    }

    fn sample(
        &mut self,
        dt_sim: f32,
        dt_real: f32,
        pan: f32,
        indoor_muffle: f32,
        rng: &mut u32,
        coeffs: [SvfCoeffs; 3],
    ) -> Vec2 {
        let [coeffs_lp, coeffs_hp, coeffs_crack] = coeffs;
        if !self.active {
            return Vec2::ZERO;
        }
        self.age += dt_sim;
        if self.releasing {
            self.release_env -= dt_real / 0.020;
            if self.release_env <= 0.0 {
                self.active = false;
                return Vec2::ZERO;
            }
        }
        if self.age >= self.duration + 0.35 {
            self.active = false;
            return Vec2::ZERO;
        }

        // Smooth end taper over final 0.5 s so thunder never truncates abruptly.
        let tail_fade = if self.age > self.duration - 0.5 {
            ((self.duration + 0.35 - self.age) / 0.85).clamp(0.0, 1.0)
        } else {
            1.0
        };

        let mut env_l = 0.0_f32;
        let mut env_r = 0.0_f32;
        for lobe in &self.lobes {
            let t = self.age - lobe.start;
            if t <= 0.0 || t > lobe.decay * 5.2 {
                continue;
            }
            let e = if t < lobe.attack {
                let u = t / lobe.attack;
                u * u * (3.0 - 2.0 * u)
            } else {
                let d = (t - lobe.attack) / lobe.decay;
                // Smooth rational tail approximation (avoids per-sample exp per lobe).
                1.0 / (1.0 + d + 0.5 * d * d + 0.22 * d * d * d)
            };
            let lp_pan = (pan + lobe.pan_bias).clamp(-0.85, 0.85);
            let wl = (1.0 - lp_pan).max(0.05).sqrt();
            let wr = (1.0 + lp_pan).max(0.05).sqrt();
            env_l += e * lobe.amp * wl;
            env_r += e * lobe.amp * wr;
        }

        // Decorrelated stereo rumble excitation, double low-passed (< 180 Hz) & DC-free (> 22 Hz).
        let n_l = next_noise(rng);
        let n_r = next_noise(rng);
        let (a_l, _, _) = self.lp1_l.step(n_l, coeffs_lp);
        let (b_l, _, _) = self.lp2_l.step(a_l, coeffs_lp);
        let (_, _, sub_l) = self.hp_l.step(b_l, coeffs_hp);

        let (a_r, _, _) = self.lp1_r.step(n_r, coeffs_lp);
        let (b_r, _, _) = self.lp2_r.step(a_r, coeffs_lp);
        let (_, _, sub_r) = self.hp_r.step(b_r, coeffs_hp);

        // Soft asymmetric warmth on heavy pressure rumble.
        let rumble_l = (sub_l * env_l * 2.6).tanh();
        let rumble_r = (sub_r * env_r * 2.6).tanh();
        let mut out = vec2(rumble_l, rumble_r) * (0.62 * self.intensity.min(1.3));

        // Near-strike sharp crack and jagged tearing rip (first ~0.38 s, highs damped indoors).
        if self.nearness > 0.02 && self.age < 0.42 {
            let t = self.age;
            let tear_keep = (1.0 - indoor_muffle).powi(2).max(0.06);
            // Primary N-wave crack + two jagged tearing ripples.
            let c0 = if t < 0.005 {
                t / 0.005
            } else {
                1.0 / (1.0 + ((t - 0.005) / 0.032).powi(2))
            };
            let c1 = if (0.075..0.24).contains(&t) {
                let u = (t - 0.075) / 0.045;
                0.72 * (u * 3.0).min(1.0) / (1.0 + u * u)
            } else {
                0.0
            };
            let c2 = if (0.17..0.38).contains(&t) {
                let u = (t - 0.17) / 0.065;
                0.48 * (u * 2.5).min(1.0) / (1.0 + u * u)
            } else {
                0.0
            };
            let crack_env = (c0 + c1 + c2) * self.nearness * tear_keep;
            if crack_env > 1e-4 {
                // Impulsive tearing noise with sharp micro-spikes.
                let spike_l = n_l * (0.4 + 0.6 * n_l.abs());
                let spike_r = n_r * (0.4 + 0.6 * n_r.abs());
                let (_, cr_l, _) = self.crack_bp_l.step(spike_l, coeffs_crack);
                let (_, cr_r, _) = self.crack_bp_r.step(spike_r, coeffs_crack);
                let wl = (1.0 - pan).max(0.05).sqrt();
                let wr = (1.0 + pan).max(0.05).sqrt();
                out += vec2(cr_l * wl, cr_r * wr) * (crack_env * 0.50);
            }
        }

        // Slight additional low-pass attenuation indoors on upper rumble harmonics.
        let wall_gain = 1.0 - 0.16 * indoor_muffle;
        out * (tail_fade * self.release_env * wall_gain)
    }
}

/// Dual-mode modal voice for delicate table glass clinks, cutlery, and chandelier crystals.
#[derive(Clone, Copy, Default)]
struct DualModal {
    m1: Modal,
    m2: Modal,
}

impl DualModal {
    fn active(&self) -> bool {
        self.m1.active || self.m2.active
    }

    fn trigger(
        &mut self,
        freq: [f32; 2],
        decay: [f32; 2],
        attack: f32,
        amp: [f32; 2],
        pan: Vec2,
        sr: f32,
    ) {
        self.m1.trigger(freq[0], decay[0], attack, amp[0], pan, sr);
        self.m2.trigger(freq[1], decay[1], attack, amp[1], pan, sr);
    }

    #[inline]
    fn sample(&mut self) -> Vec2 {
        self.m1.sample() + self.m2.sample()
    }
}

/// Zero-allocation audio-thread synthesizer for all procedural world voices.
pub(super) struct WorldBus {
    sr: f32,
    inv_sr: f32,
    smooth_fast: f32,
    smooth_med: f32,
    smooth_slow: f32,
    dc_r: f32,
    control_div: u8,
    last_time_scale: f64,
    cached_pitch: f32,
    last_pitch: f32,

    target: WorldMix,
    last_thunder_serial: u32,
    rng: u32,

    // Smoothed parameters
    cur_muffle: f32,
    cur_thunder_pan: f32,
    cur_rain_rate: f32,
    cur_rain_open: f32,
    cur_rain_roof: f32,
    cur_rain_glass: f32,
    cur_drip_rate: f32,
    cur_drip_gain: Vec2,
    cur_wind_speed: f32,
    cur_wind_pan: f32,
    cur_wind_indoor: f32,
    cur_snow_hush: f32,
    cur_fire_gain: Vec2,
    cur_fire_area: f32,
    cur_fire_hiss: f32,
    cur_fountain_gain: Vec2,
    cur_fountain_flow: f32,
    cur_river_gain: Vec2,
    cur_river_flow: f32,
    cur_murmur_gain: Vec2,
    cur_murmur_density: f32,
    cur_table_gain: Vec2,
    cur_table_activity: f32,
    cur_chandelier_gain: Vec2,
    cur_chandelier_sway: f32,
    cur_gown_gain: Vec2,
    cur_gown_speed: f32,
    cur_gown_swish: f32,
    cur_figure_gain: Vec2,
    cur_figure_rise: f32,
    cur_figure_rising: f32,
    cur_figure_stand: f32,
    cur_figure_motion: f32,
    cur_figure_collapse: f32,
    cur_figure_collapsing: f32,
    cur_duck: f32,

    // 1. Thunder state
    thunders: [ThunderVoice; 2],
    next_thunder: usize,
    c_th_lp: SvfCoeffs,
    c_th_hp: SvfCoeffs,
    c_th_crack: SvfCoeffs,

    // 2. Rain, wind, drips & snow state
    rain_hp_l: Svf,
    rain_hp_r: Svf,
    rain_mid_l: Svf,
    rain_mid_r: Svf,
    rain_hi_l: Svf,
    rain_hi_r: Svf,
    rain_bub_l: Svf,
    rain_bub_r: Svf,
    rain_ceil_l: Svf,
    rain_ceil_r: Svf,
    roof_lp_l: Svf,
    roof_lp_r: Svf,
    roof_m1_l: Svf,
    roof_m1_r: Svf,
    roof_m2_l: Svf,
    roof_m2_r: Svf,
    glass_lp_l: Svf,
    glass_lp_r: Svf,
    glass_m1_l: Svf,
    glass_m1_r: Svf,
    glass_m2_l: Svf,
    glass_m2_r: Svf,
    c_rain_hp: SvfCoeffs,
    c_rain_mid: SvfCoeffs,
    c_rain_hi: SvfCoeffs,
    c_rain_bub: SvfCoeffs,
    c_rain_ceil: SvfCoeffs,
    c_roof_lp: SvfCoeffs,
    c_roof_m1: SvfCoeffs,
    c_roof_m2: SvfCoeffs,
    c_glass_lp: SvfCoeffs,
    c_glass_m1: SvfCoeffs,
    c_glass_m2: SvfCoeffs,
    drips: [Bubble; 4],
    next_drip: usize,
    wind_bp_l: Svf,
    wind_bp_r: Svf,
    wind_sub_l: Svf,
    wind_sub_r: Svf,
    wind_whistle: Svf,
    c_wind_bp: SvfCoeffs,
    c_wind_sub: SvfCoeffs,
    c_wind_whistle: SvfCoeffs,
    wind_lfo: f32,

    // 3. Carpet fire state
    crackles: [Modal; 4],
    next_crackle: usize,
    fire_snap_l: f32,
    fire_snap_r: f32,
    fire_roar1: Svf,
    fire_roar2: Svf,
    fire_lap: Svf,
    fire_hp: Svf,
    fire_hiss_bp1: Svf,
    fire_hiss_bp2: Svf,
    c_fire_roar: SvfCoeffs,
    c_fire_lap: SvfCoeffs,
    c_fire_hp: SvfCoeffs,
    c_fire_hiss1: SvfCoeffs,
    c_fire_hiss2: SvfCoeffs,
    fire_mod_a: f32,
    fire_mod_b: f32,
    fire_sputter: f32,

    // 4. Fountain & river state
    fnt_lo_l: Svf,
    fnt_lo_r: Svf,
    fnt_hi_l: Svf,
    fnt_hi_r: Svf,
    fnt_basin: Svf,
    c_fnt_lo: SvfCoeffs,
    c_fnt_hi: SvfCoeffs,
    c_fnt_basin: SvfCoeffs,
    fnt_bubbles: [Bubble; 3],
    next_fnt_bubble: usize,
    fnt_mod: f32,

    riv_lo_l: Svf,
    riv_lo_r: Svf,
    riv_hi_l: Svf,
    riv_hi_r: Svf,
    c_riv_lo: SvfCoeffs,
    c_riv_hi: SvfCoeffs,
    riv_bubbles: [Bubble; 2],
    next_riv_bubble: usize,
    riv_mod_a: f32,
    riv_mod_b: f32,

    // 5. Room state (murmur, table clinks, chandelier crystals, gown)
    murmur_f1_l: Svf,
    murmur_f2_l: Svf,
    murmur_f1_r: Svf,
    murmur_f2_r: Svf,
    c_murmur_f1: SvfCoeffs,
    c_murmur_f2: SvfCoeffs,
    murmur_syl_l: f32,
    murmur_syl_r: f32,
    murmur_env_l: f32,
    murmur_env_r: f32,
    clinks: [DualModal; 2],
    next_clink: usize,
    crystals: [DualModal; 3],
    next_crystal: usize,
    gown_lo: Svf,
    gown_hi: Svf,
    c_gown_lo: SvfCoeffs,
    c_gown_hi: SvfCoeffs,

    // 6. Water figure state
    fig_bp1: Svf,
    fig_bp2: Svf,
    fig_shimmer: Svf,
    c_fig_bp1: SvfCoeffs,
    c_fig_bp2: SvfCoeffs,
    c_fig_shimmer: SvfCoeffs,
    fig_bubbles: [Bubble; 4],
    next_fig_bubble: usize,
    fig_mod: f32,

    // Snow high-frequency damping & stereo DC blocker
    snow_lp_l: f32,
    snow_lp_r: f32,
    dc_in: Vec2,
    dc_out: Vec2,
}

impl WorldBus {
    pub(super) fn new(sample_rate: u32) -> Self {
        let sr = sample_rate.max(8_000) as f32;
        let inv_sr = 1.0 / sr;
        let mut bus = Self {
            sr,
            inv_sr,
            smooth_fast: (1.0 - (-inv_sr / 0.014).exp()).clamp(0.0001, 0.25),
            smooth_med: (1.0 - (-inv_sr / 0.032).exp()).clamp(0.0001, 0.20),
            smooth_slow: (1.0 - (-inv_sr / 0.075).exp()).clamp(0.0001, 0.15),
            dc_r: 1.0 - (TAU * 14.0 * inv_sr).clamp(0.0004, 0.02),
            control_div: 0,
            last_time_scale: 1.0,
            cached_pitch: 1.0,
            last_pitch: -1.0,
            target: WorldMix::default(),
            last_thunder_serial: 0,
            rng: 0x6a09_e667,

            cur_muffle: 0.0,
            cur_thunder_pan: 0.0,
            cur_rain_rate: 0.0,
            cur_rain_open: 0.0,
            cur_rain_roof: 0.0,
            cur_rain_glass: 0.0,
            cur_drip_rate: 0.0,
            cur_drip_gain: Vec2::ZERO,
            cur_wind_speed: 0.0,
            cur_wind_pan: 0.0,
            cur_wind_indoor: 0.0,
            cur_snow_hush: 0.0,
            cur_fire_gain: Vec2::ZERO,
            cur_fire_area: 0.0,
            cur_fire_hiss: 0.0,
            cur_fountain_gain: Vec2::ZERO,
            cur_fountain_flow: 0.0,
            cur_river_gain: Vec2::ZERO,
            cur_river_flow: 0.0,
            cur_murmur_gain: Vec2::ZERO,
            cur_murmur_density: 0.0,
            cur_table_gain: Vec2::ZERO,
            cur_table_activity: 0.0,
            cur_chandelier_gain: Vec2::ZERO,
            cur_chandelier_sway: 0.0,
            cur_gown_gain: Vec2::ZERO,
            cur_gown_speed: 0.0,
            cur_gown_swish: 0.35,
            cur_figure_gain: Vec2::ZERO,
            cur_figure_rise: 0.0,
            cur_figure_rising: 0.0,
            cur_figure_stand: 0.0,
            cur_figure_motion: 0.0,
            cur_figure_collapse: 0.0,
            cur_figure_collapsing: 0.0,
            cur_duck: 1.0,

            thunders: [ThunderVoice::default(); 2],
            next_thunder: 0,
            c_th_lp: SvfCoeffs::default(),
            c_th_hp: SvfCoeffs::default(),
            c_th_crack: SvfCoeffs::default(),

            rain_hp_l: Svf::default(),
            rain_hp_r: Svf::default(),
            rain_mid_l: Svf::default(),
            rain_mid_r: Svf::default(),
            rain_hi_l: Svf::default(),
            rain_hi_r: Svf::default(),
            rain_bub_l: Svf::default(),
            rain_bub_r: Svf::default(),
            rain_ceil_l: Svf::default(),
            rain_ceil_r: Svf::default(),
            roof_lp_l: Svf::default(),
            roof_lp_r: Svf::default(),
            roof_m1_l: Svf::default(),
            roof_m1_r: Svf::default(),
            roof_m2_l: Svf::default(),
            roof_m2_r: Svf::default(),
            glass_lp_l: Svf::default(),
            glass_lp_r: Svf::default(),
            glass_m1_l: Svf::default(),
            glass_m1_r: Svf::default(),
            glass_m2_l: Svf::default(),
            glass_m2_r: Svf::default(),
            c_rain_hp: SvfCoeffs::default(),
            c_rain_mid: SvfCoeffs::default(),
            c_rain_hi: SvfCoeffs::default(),
            c_rain_bub: SvfCoeffs::default(),
            c_rain_ceil: SvfCoeffs::default(),
            c_roof_lp: SvfCoeffs::default(),
            c_roof_m1: SvfCoeffs::default(),
            c_roof_m2: SvfCoeffs::default(),
            c_glass_lp: SvfCoeffs::default(),
            c_glass_m1: SvfCoeffs::default(),
            c_glass_m2: SvfCoeffs::default(),
            drips: [Bubble::default(); 4],
            next_drip: 0,
            wind_bp_l: Svf::default(),
            wind_bp_r: Svf::default(),
            wind_sub_l: Svf::default(),
            wind_sub_r: Svf::default(),
            wind_whistle: Svf::default(),
            c_wind_bp: SvfCoeffs::default(),
            c_wind_sub: SvfCoeffs::default(),
            c_wind_whistle: SvfCoeffs::default(),
            wind_lfo: 0.0,

            crackles: [Modal::default(); 4],
            next_crackle: 0,
            fire_snap_l: 0.0,
            fire_snap_r: 0.0,
            fire_roar1: Svf::default(),
            fire_roar2: Svf::default(),
            fire_lap: Svf::default(),
            fire_hp: Svf::default(),
            fire_hiss_bp1: Svf::default(),
            fire_hiss_bp2: Svf::default(),
            c_fire_roar: SvfCoeffs::default(),
            c_fire_lap: SvfCoeffs::default(),
            c_fire_hp: SvfCoeffs::default(),
            c_fire_hiss1: SvfCoeffs::default(),
            c_fire_hiss2: SvfCoeffs::default(),
            fire_mod_a: 0.0,
            fire_mod_b: 0.0,
            fire_sputter: 0.0,

            fnt_lo_l: Svf::default(),
            fnt_lo_r: Svf::default(),
            fnt_hi_l: Svf::default(),
            fnt_hi_r: Svf::default(),
            fnt_basin: Svf::default(),
            c_fnt_lo: SvfCoeffs::default(),
            c_fnt_hi: SvfCoeffs::default(),
            c_fnt_basin: SvfCoeffs::default(),
            fnt_bubbles: [Bubble::default(); 3],
            next_fnt_bubble: 0,
            fnt_mod: 0.0,

            riv_lo_l: Svf::default(),
            riv_lo_r: Svf::default(),
            riv_hi_l: Svf::default(),
            riv_hi_r: Svf::default(),
            c_riv_lo: SvfCoeffs::default(),
            c_riv_hi: SvfCoeffs::default(),
            riv_bubbles: [Bubble::default(); 2],
            next_riv_bubble: 0,
            riv_mod_a: 0.0,
            riv_mod_b: 0.0,

            murmur_f1_l: Svf::default(),
            murmur_f2_l: Svf::default(),
            murmur_f1_r: Svf::default(),
            murmur_f2_r: Svf::default(),
            c_murmur_f1: SvfCoeffs::default(),
            c_murmur_f2: SvfCoeffs::default(),
            murmur_syl_l: 0.0,
            murmur_syl_r: 2.1,
            murmur_env_l: 0.0,
            murmur_env_r: 0.0,
            clinks: [DualModal::default(); 2],
            next_clink: 0,
            crystals: [DualModal::default(); 3],
            next_crystal: 0,
            gown_lo: Svf::default(),
            gown_hi: Svf::default(),
            c_gown_lo: SvfCoeffs::default(),
            c_gown_hi: SvfCoeffs::default(),

            fig_bp1: Svf::default(),
            fig_bp2: Svf::default(),
            fig_shimmer: Svf::default(),
            c_fig_bp1: SvfCoeffs::default(),
            c_fig_bp2: SvfCoeffs::default(),
            c_fig_shimmer: SvfCoeffs::default(),
            fig_bubbles: [Bubble::default(); 4],
            next_fig_bubble: 0,
            fig_mod: 0.0,

            snow_lp_l: 0.0,
            snow_lp_r: 0.0,
            dc_in: Vec2::ZERO,
            dc_out: Vec2::ZERO,
        };
        bus.rebuild_pitch_coeffs(1.0);
        bus.update_control_coeffs(1.0);
        bus
    }

    pub(super) fn update(&mut self, mix: WorldMix) {
        if mix.thunder_serial != 0 && mix.thunder_serial != self.last_thunder_serial {
            self.last_thunder_serial = mix.thunder_serial;
            let slot = self.next_thunder;
            self.next_thunder = (slot + 1) % self.thunders.len();
            self.thunders[slot].trigger(mix.thunder_intensity, mix.thunder_serial);
        }
        self.target = mix;
    }

    /// Smoothly release transient voices on dream layer cuts without introducing
    /// abrupt sample discontinuities.
    pub(super) fn on_layer_change(&mut self) {
        for th in &mut self.thunders {
            if th.active {
                th.releasing = true;
            }
        }
        for d in &mut self.drips {
            d.decay = d.decay.min(0.992);
        }
        for b in &mut self.fnt_bubbles {
            b.decay = b.decay.min(0.992);
        }
        for b in &mut self.riv_bubbles {
            b.decay = b.decay.min(0.992);
        }
        for b in &mut self.fig_bubbles {
            b.decay = b.decay.min(0.992);
        }
    }

    /// Full silence reset (only invoked once mixer master gain reaches zero).
    pub(super) fn reset(&mut self) {
        let sr = self.sr as u32;
        *self = Self::new(sr);
    }

    fn rebuild_pitch_coeffs(&mut self, pitch: f32) {
        self.last_pitch = pitch;
        let sr = self.sr;
        // Thunder base HPF
        self.c_th_hp = SvfCoeffs::new(22.0, 0.72, sr);
        // Rain: stone terrace (1..15 kHz slope + 14 kHz bubble peak), roof, glass
        self.c_rain_hp = SvfCoeffs::new(680.0 * pitch, 0.72, sr);
        self.c_rain_mid = SvfCoeffs::new(1650.0 * pitch, 0.65, sr);
        self.c_rain_hi = SvfCoeffs::new(5200.0 * pitch, 0.78, sr);
        self.c_rain_bub = SvfCoeffs::new((13_900.0 * pitch).min(sr * 0.41), 2.8, sr);
        self.c_rain_ceil = SvfCoeffs::new((16_800.0 * pitch).min(sr * 0.43), 0.74, sr);
        self.c_roof_lp = SvfCoeffs::new(2300.0 * pitch, 0.75, sr);
        self.c_roof_m1 = SvfCoeffs::new(350.0 * pitch, 2.1, sr);
        self.c_roof_m2 = SvfCoeffs::new(980.0 * pitch, 2.0, sr);
        self.c_glass_lp = SvfCoeffs::new(3800.0 * pitch, 0.75, sr);
        self.c_glass_m1 = SvfCoeffs::new(1480.0 * pitch, 2.0, sr);
        self.c_glass_m2 = SvfCoeffs::new(2780.0 * pitch, 2.4, sr);
        // Wind low rumble
        self.c_wind_sub = SvfCoeffs::new(95.0 * pitch, 0.9, sr);
        // Fire roar, lap, HP, steam hiss
        self.c_fire_hp = SvfCoeffs::new(30.0, 0.72, sr);
        self.c_fire_lap = SvfCoeffs::new(310.0 * pitch, 1.2, sr);
        self.c_fire_hiss1 = SvfCoeffs::new(3600.0 * pitch, 0.85, sr);
        self.c_fire_hiss2 = SvfCoeffs::new((6400.0 * pitch).min(sr * 0.42), 1.3, sr);
        // Fountain & river bands
        self.c_fnt_lo = SvfCoeffs::new(1250.0 * pitch, 0.85, sr);
        self.c_fnt_hi = SvfCoeffs::new(4400.0 * pitch, 1.05, sr);
        self.c_fnt_basin = SvfCoeffs::new(230.0 * pitch, 1.8, sr);
        self.c_riv_lo = SvfCoeffs::new(340.0 * pitch, 0.80, sr);
        self.c_riv_hi = SvfCoeffs::new(1650.0 * pitch, 0.90, sr);
        // Gown silk swish bands
        self.c_gown_lo = SvfCoeffs::new(720.0 * pitch, 1.1, sr);
        self.c_gown_hi = SvfCoeffs::new(2950.0 * pitch, 1.05, sr);
        // Water figure standing shimmer
        self.c_fig_shimmer = SvfCoeffs::new(780.0 * pitch, 1.6, sr);
    }

    /// Control-rate update (every 16 samples = 3 kHz at 48 kHz) for slowly swept filters.
    fn update_control_coeffs(&mut self, pitch: f32) {
        let sr = self.sr;
        // Thunder low-pass drops with age & indoor muffle so most energy stays < 200 Hz.
        let th_age = self
            .thunders
            .iter()
            .filter(|t| t.active)
            .map(|t| t.age / t.duration.max(1.0))
            .fold(1.0_f32, f32::min);
        let th_base = (152.0 - 82.0 * th_age.clamp(0.0, 1.0)) * (1.0 - 0.34 * self.cur_muffle);
        self.c_th_lp = SvfCoeffs::new(th_base * pitch, 0.78, sr);
        let crack_hz = (1550.0 * (1.0 - 0.84 * self.cur_muffle)).max(190.0) * pitch;
        self.c_th_crack = SvfCoeffs::new(crack_hz, 0.85, sr);

        // Wind whoosh & indoor jamb whistle track live gust speed.
        let w_hz = (145.0 + 390.0 * self.cur_wind_speed) * pitch;
        self.c_wind_bp = SvfCoeffs::new(w_hz, 1.9 + 0.7 * self.cur_wind_speed, sr);
        let whistle_hz = (540.0 + 320.0 * self.cur_wind_speed) * pitch;
        self.c_wind_whistle = SvfCoeffs::new(whistle_hz, 8.5, sr);

        // Fire roar deepens as burning carpet area grows.
        let roar_hz = (210.0 - 70.0 * self.cur_fire_area) * pitch;
        self.c_fire_roar = SvfCoeffs::new(roar_hz, 0.85, sr);

        // Murmur vocal formants drift organically between vowel regions.
        let f1 = (430.0 + 115.0 * fast_sin(self.murmur_syl_l * 0.45)) * pitch;
        let f2 = (1280.0 + 280.0 * fast_sin(self.murmur_syl_r * 0.37)) * pitch;
        self.c_murmur_f1 = SvfCoeffs::new(f1, 2.8, sr);
        self.c_murmur_f2 = SvfCoeffs::new(f2, 3.2, sr);

        // Water figure upward rise sweep / downward collapse sweep.
        if self.cur_figure_rising > 1e-4 {
            let u = self.cur_figure_rise.clamp(0.0, 1.0);
            let f1 = (240.0 + 1120.0 * u * u) * pitch;
            let f2 = (580.0 + 2250.0 * u) * pitch;
            self.c_fig_bp1 = SvfCoeffs::new(f1, 2.0, sr);
            self.c_fig_bp2 = SvfCoeffs::new(f2, 1.7, sr);
        } else if self.cur_figure_collapsing > 1e-4 {
            let c = self.cur_figure_collapse.clamp(0.0, 1.0);
            let drop = (1.0 - c * 2.2).clamp(0.0, 1.0);
            let f1 = (180.0 + 760.0 * drop) * pitch;
            let f2 = (480.0 + 1320.0 * drop) * pitch;
            self.c_fig_bp1 = SvfCoeffs::new(f1, 1.15, sr);
            self.c_fig_bp2 = SvfCoeffs::new(f2, 0.95, sr);
        }
    }

    /// Synthesize one stereo frame `(dry, wet_reverb_send)`.
    pub(super) fn sample(&mut self, fade: f32, time_scale: f64) -> (Vec2, Vec2) {
        let sf = self.smooth_fast;
        let sm = self.smooth_med;
        let ss = self.smooth_slow;

        // Smooth all targets per sample (eliminates tick-rate zippering).
        self.cur_muffle += (self.target.indoor_muffle - self.cur_muffle) * sm;
        self.cur_thunder_pan += (self.target.thunder_pan - self.cur_thunder_pan) * sm;
        self.cur_rain_rate += (self.target.rain_rate - self.cur_rain_rate) * sm;
        self.cur_rain_open += (self.target.rain_open - self.cur_rain_open) * sm;
        self.cur_rain_roof += (self.target.rain_roof - self.cur_rain_roof) * sm;
        self.cur_rain_glass += (self.target.rain_glass - self.cur_rain_glass) * sm;
        self.cur_drip_rate += (self.target.drip_rate - self.cur_drip_rate) * sm;
        self.cur_drip_gain += (self.target.drip_gain - self.cur_drip_gain) * sm;
        self.cur_wind_speed += (self.target.wind_speed - self.cur_wind_speed) * ss;
        self.cur_wind_pan += (self.target.wind_pan - self.cur_wind_pan) * sm;
        self.cur_wind_indoor += (self.target.wind_indoor - self.cur_wind_indoor) * sm;
        self.cur_snow_hush += (self.target.snow_hush - self.cur_snow_hush) * ss;
        self.cur_fire_gain += (self.target.fire_gain - self.cur_fire_gain) * sm;
        self.cur_fire_area += (self.target.fire_area - self.cur_fire_area) * ss;
        self.cur_fire_hiss += (self.target.fire_hiss - self.cur_fire_hiss) * sm;
        self.cur_fountain_gain += (self.target.fountain_gain - self.cur_fountain_gain) * sm;
        self.cur_fountain_flow += (self.target.fountain_flow - self.cur_fountain_flow) * sm;
        self.cur_river_gain += (self.target.river_gain - self.cur_river_gain) * sm;
        self.cur_river_flow += (self.target.river_flow - self.cur_river_flow) * sm;
        self.cur_murmur_gain += (self.target.murmur_gain - self.cur_murmur_gain) * sf;
        self.cur_murmur_density += (self.target.murmur_density - self.cur_murmur_density) * sf;
        self.cur_table_gain += (self.target.table_gain - self.cur_table_gain) * sm;
        self.cur_table_activity += (self.target.table_activity - self.cur_table_activity) * sm;
        self.cur_chandelier_gain += (self.target.chandelier_gain - self.cur_chandelier_gain) * sm;
        self.cur_chandelier_sway += (self.target.chandelier_sway - self.cur_chandelier_sway) * sm;
        self.cur_gown_gain += (self.target.gown_gain - self.cur_gown_gain) * sf;
        self.cur_gown_speed += (self.target.gown_speed - self.cur_gown_speed) * sf;
        let target_swish = 0.35 + 0.65 * (self.target.gown_phase * 2.5).sin().abs();
        self.cur_gown_swish += (target_swish - self.cur_gown_swish) * sf;
        self.cur_figure_gain += (self.target.figure_gain - self.cur_figure_gain) * sm;
        self.cur_figure_rise += (self.target.figure_rise - self.cur_figure_rise) * sm;
        self.cur_figure_rising += (self.target.figure_rising - self.cur_figure_rising) * sm;
        self.cur_figure_stand += (self.target.figure_stand - self.cur_figure_stand) * sm;
        self.cur_figure_motion += (self.target.figure_motion - self.cur_figure_motion) * sm;
        self.cur_figure_collapse += (self.target.figure_collapse - self.cur_figure_collapse) * sm;
        self.cur_figure_collapsing +=
            (self.target.figure_collapsing - self.cur_figure_collapsing) * sm;
        let target_duck = if self.target.chat_duck > 0.0 {
            self.target.chat_duck
        } else {
            1.0
        };
        self.cur_duck += (target_duck - self.cur_duck) * sm;

        let any_thunder = self.thunders[0].active || self.thunders[1].active;
        let any_rain = self.cur_rain_rate > 1e-5
            && (self.cur_rain_open + self.cur_rain_roof + self.cur_rain_glass) > 1e-5;
        let any_drips = self.cur_drip_rate > 1e-5 || self.drips.iter().any(|b| b.env > 1e-5);
        let any_wind = self.cur_wind_speed > 1e-5;
        let any_fire = (self.cur_fire_gain.length_squared() > 1e-8
            && (self.cur_fire_area > 1e-5 || self.cur_fire_hiss > 1e-5))
            || self.crackles.iter().any(|m| m.active);
        let any_fountain = (self.cur_fountain_gain.length_squared() > 1e-8
            && self.cur_fountain_flow > 1e-5)
            || self.fnt_bubbles.iter().any(|b| b.env > 1e-5);
        let any_river = (self.cur_river_gain.length_squared() > 1e-8 && self.cur_river_flow > 1e-5)
            || self.riv_bubbles.iter().any(|b| b.env > 1e-5);
        let any_murmur =
            self.cur_murmur_gain.length_squared() > 1e-8 && self.cur_murmur_density > 1e-5;
        let any_table = (self.cur_table_gain.length_squared() > 1e-8
            && self.cur_table_activity > 1e-5)
            || self.clinks.iter().any(DualModal::active);
        let any_chandelier = (self.cur_chandelier_gain.length_squared() > 1e-8
            && self.cur_chandelier_sway > 1e-5)
            || self.crystals.iter().any(DualModal::active);
        let any_gown = self.cur_gown_gain.length_squared() > 1e-8 && self.cur_gown_speed > 1e-5;
        let any_figure = (self.cur_figure_gain.length_squared() > 1e-8
            && (self.cur_figure_rising + self.cur_figure_stand + self.cur_figure_collapsing)
                > 1e-5)
            || self.fig_bubbles.iter().any(|b| b.env > 1e-5);

        // Fast-path exact zero when everything is silent and DC blocker has settled.
        if !any_thunder
            && !any_rain
            && !any_drips
            && !any_wind
            && !any_fire
            && !any_fountain
            && !any_river
            && !any_murmur
            && !any_table
            && !any_chandelier
            && !any_gown
            && !any_figure
            && self.dc_out.length_squared() <= 1e-12
        {
            self.dc_in = Vec2::ZERO;
            self.dc_out = Vec2::ZERO;
            return (Vec2::ZERO, Vec2::ZERO);
        }

        let dt_real = (fade / 24_000.0).clamp(1e-6, 0.05);
        let ts = time_scale.clamp(0.0, 2.0) as f32;
        let dt_sim = dt_real * ts;
        if (time_scale - self.last_time_scale).abs() > 1e-4 {
            self.last_time_scale = time_scale;
            self.cached_pitch = if ts <= 0.01 {
                0.22
            } else {
                ts.powf(0.62).clamp(0.24, 1.55)
            };
        }
        let pitch = self.cached_pitch;

        if (pitch - self.last_pitch).abs() > 1e-3 {
            self.rebuild_pitch_coeffs(pitch);
        }
        if self.control_div == 0 {
            self.update_control_coeffs(pitch);
        }
        self.control_div = (self.control_div + 1) & 15;

        let mut dry = Vec2::ZERO;
        let mut wet_send = Vec2::ZERO;
        let sr = self.sr;
        let inv_sr = self.inv_sr;
        let snow_quiet = 1.0 - 0.52 * self.cur_snow_hush;

        // ---------- 1. Thunder ----------
        if any_thunder {
            let mut th_out = Vec2::ZERO;
            let coeffs = [self.c_th_lp, self.c_th_hp, self.c_th_crack];
            for th in &mut self.thunders {
                if th.active {
                    th_out += th.sample(
                        dt_sim,
                        dt_real,
                        self.cur_thunder_pan,
                        self.cur_muffle,
                        &mut self.rng,
                        coeffs,
                    );
                }
            }
            dry += th_out;
            wet_send += th_out * (0.28 + 0.32 * self.cur_muffle);
        }

        // ---------- 2a. Rain (granular bed: stone terrace / roof / glass) ----------
        if any_rain {
            let rate = self.cur_rain_rate.min(2.0);
            // Sparse Poisson droplet impulses (heavy-tailed) + faint far-sheet shimmer.
            let drop_p = ((0.022 + 0.052 * rate) * ts).clamp(0.0, 0.28);
            let mut imp_l = 0.0_f32;
            let mut imp_r = 0.0_f32;
            let u_l = next_unit(&mut self.rng);
            if u_l < drop_p {
                let s = next_unit(&mut self.rng);
                let sign = if (self.rng & 1) == 0 { 1.0 } else { -1.0 };
                imp_l = sign * (0.18 + 0.82 * s * s);
            }
            let u_r = next_unit(&mut self.rng);
            if u_r < drop_p {
                let s = next_unit(&mut self.rng);
                let sign = if (self.rng & 1) == 0 { 1.0 } else { -1.0 };
                imp_r = sign * (0.18 + 0.82 * s * s);
            }
            // Subtle distant drop-sheet cushion scales with heavy downpour density.
            let sheet_scale = (0.045 + 0.085 * rate.min(1.5)) * ts.min(1.0);
            let ex_l = imp_l.clamp(-0.60, 0.60) + next_noise(&mut self.rng) * sheet_scale;
            let ex_r = imp_r.clamp(-0.60, 0.60) + next_noise(&mut self.rng) * sheet_scale;
            let gain = (0.14 + 0.24 * rate.sqrt()).min(0.42) * snow_quiet;

            let mut rain_out = Vec2::ZERO;

            // Stone terrace / open sky: gentle 1..15 kHz downward slope + 14 kHz Minnaert bubble peak.
            if self.cur_rain_open > 1e-4 {
                let (_, _, hp_l) = self.rain_hp_l.step(ex_l, self.c_rain_hp);
                let (_, _, hp_r) = self.rain_hp_r.step(ex_r, self.c_rain_hp);
                let (_, mid_l, _) = self.rain_mid_l.step(hp_l, self.c_rain_mid);
                let (_, mid_r, _) = self.rain_mid_r.step(hp_r, self.c_rain_mid);
                let (_, hi_l, _) = self.rain_hi_l.step(hp_l, self.c_rain_hi);
                let (_, hi_r, _) = self.rain_hi_r.step(hp_r, self.c_rain_hi);
                // 14 kHz micro-bubble resonance excited by softly bounded droplet impacts.
                let (_, bub_l, _) = self.rain_bub_l.step(
                    imp_l.clamp(-0.48, 0.48) * 0.82 + ex_l * 0.10,
                    self.c_rain_bub,
                );
                let (_, bub_r, _) = self.rain_bub_r.step(
                    imp_r.clamp(-0.48, 0.48) * 0.82 + ex_r * 0.10,
                    self.c_rain_bub,
                );
                let (s_l, _, _) = self
                    .rain_ceil_l
                    .step(mid_l * 0.84 + hi_l * 0.34 + bub_l * 0.15, self.c_rain_ceil);
                let (s_r, _, _) = self
                    .rain_ceil_r
                    .step(mid_r * 0.84 + hi_r * 0.34 + bub_r * 0.15, self.c_rain_ceil);
                rain_out += vec2(s_l, s_r) * (self.cur_rain_open * gain * 0.68);
            }

            // Under a roof / silk pavilion canopy: hollow drum modes (350 & 980 Hz), highs cut.
            if self.cur_rain_roof > 1e-4 {
                let (lp_l, _, _) = self.roof_lp_l.step(ex_l, self.c_roof_lp);
                let (lp_r, _, _) = self.roof_lp_r.step(ex_r, self.c_roof_lp);
                let (_, m1_l, _) = self.roof_m1_l.step(lp_l, self.c_roof_m1);
                let (_, m1_r, _) = self.roof_m1_r.step(lp_r, self.c_roof_m1);
                let (_, m2_l, _) = self.roof_m2_l.step(lp_l, self.c_roof_m2);
                let (_, m2_r, _) = self.roof_m2_r.step(lp_r, self.c_roof_m2);
                rain_out += vec2(
                    lp_l * 0.30 + m1_l * 0.46 + m2_l * 0.32,
                    lp_r * 0.30 + m1_r * 0.46 + m2_r * 0.32,
                ) * (self.cur_rain_roof * gain * 0.60);
            }

            // Behind glass panes: granular raindrop taps on glass (1.48 & 2.78 kHz), air hiss cut.
            if self.cur_rain_glass > 1e-4 {
                let tap_l = if imp_l.abs() > 0.65 { imp_l } else { 0.0 };
                let tap_r = if imp_r.abs() > 0.65 { imp_r } else { 0.0 };
                let (lp_l, _, _) = self
                    .glass_lp_l
                    .step(ex_l * 0.42 + tap_l * 0.75, self.c_glass_lp);
                let (lp_r, _, _) = self
                    .glass_lp_r
                    .step(ex_r * 0.42 + tap_r * 0.75, self.c_glass_lp);
                let (_, g1_l, _) = self.glass_m1_l.step(tap_l + ex_l * 0.08, self.c_glass_m1);
                let (_, g1_r, _) = self.glass_m1_r.step(tap_r + ex_r * 0.08, self.c_glass_m1);
                let (_, g2_l, _) = self.glass_m2_l.step(tap_l + ex_l * 0.05, self.c_glass_m2);
                let (_, g2_r, _) = self.glass_m2_r.step(tap_r + ex_r * 0.05, self.c_glass_m2);
                rain_out += vec2(
                    lp_l * 0.34 + g1_l * 0.34 + g2_l * 0.22,
                    lp_r * 0.34 + g1_r * 0.34 + g2_r * 0.22,
                ) * (self.cur_rain_glass * gain * 0.56);
            }

            dry += rain_out;
            // Roof & glass rain subtly excite indoor room reverb; open sky rain stays crisp & dry.
            wet_send += rain_out * (0.06 + 0.22 * self.cur_muffle);
        }

        // ---------- 2b. Single audible drips from nearby eaves/ledges ----------
        if any_drips {
            if self.cur_drip_rate > 0.02 && ts > 0.01 {
                let rate_hz = (1.6 + 6.5 * self.cur_drip_rate) * ts;
                if next_unit(&mut self.rng) < rate_hz * inv_sr {
                    let f0 = (1150.0 + 2350.0 * next_unit(&mut self.rng)) * pitch;
                    let chirp = 0.28 + 0.22 * next_unit(&mut self.rng);
                    let tau = (0.005 + 0.009 * next_unit(&mut self.rng)) / ts.clamp(0.25, 1.5);
                    let amp = (0.028 + 0.044 * next_unit(&mut self.rng)) * snow_quiet;
                    let jitter = (next_unit(&mut self.rng) - 0.5) * 0.28;
                    let pan = vec2(
                        self.cur_drip_gain.x * (1.0 - jitter),
                        self.cur_drip_gain.y * (1.0 + jitter),
                    );
                    let slot = self.next_drip;
                    self.next_drip = (slot + 1) % self.drips.len();
                    self.drips[slot].trigger(f0, chirp, tau, amp, pan, sr);
                }
            }
            let mut drip_out = Vec2::ZERO;
            for d in &mut self.drips {
                drip_out += d.sample(ts);
            }
            dry += drip_out;
            wet_send += drip_out * 0.45;
        }

        // ---------- 2c. Wind gusts following gust_vector() ----------
        if any_wind {
            self.wind_lfo += (0.45 + 0.9 * self.cur_wind_speed) * TAU * dt_sim;
            if self.wind_lfo >= TAU {
                self.wind_lfo -= TAU;
            }
            let swell = 0.72 + 0.28 * fast_sin(self.wind_lfo);
            let n_l = next_noise(&mut self.rng);
            let n_r = next_noise(&mut self.rng);
            let (_, bp_l, _) = self.wind_bp_l.step(n_l, self.c_wind_bp);
            let (_, bp_r, _) = self.wind_bp_r.step(n_r, self.c_wind_bp);
            let (sub_l, _, _) = self.wind_sub_l.step(n_l, self.c_wind_sub);
            let (sub_r, _, _) = self.wind_sub_r.step(n_r, self.c_wind_sub);

            let wl = (1.0 - self.cur_wind_pan).max(0.1).sqrt();
            let wr = (1.0 + self.cur_wind_pan).max(0.1).sqrt();
            let w_amp = self.cur_wind_speed * self.cur_wind_speed.sqrt() * swell * snow_quiet;
            let mut wind_out = vec2(
                (bp_l * 0.55 + sub_l * 0.45) * wl,
                (bp_r * 0.55 + sub_r * 0.45) * wr,
            ) * (0.14 * w_amp);

            // Soft indoor jamb/eave whistle during strong storm gusts.
            if self.cur_wind_indoor > 0.25 && self.cur_wind_speed > 0.32 {
                let (_, wh, _) = self.wind_whistle.step(n_l + n_r, self.c_wind_whistle);
                let wh_env = ((self.cur_wind_speed - 0.32) / 0.68) * self.cur_wind_indoor;
                wind_out += vec2(wl, wr) * (wh * wh_env * 0.022 * swell);
            }
            dry += wind_out;
        }

        // ---------- 3. Carpet fire (crackle resonances, area-scaled roar, wet steam hiss) ----------
        if any_fire {
            let mut fire_out = Vec2::ZERO;
            let fg = self.cur_fire_gain;

            // 3a. Impulsive crackle (sparse Poisson heavy-tailed pops -> high kurtosis).
            if self.cur_fire_area > 0.01 && fg.length_squared() > 1e-8 && ts > 0.01 {
                let crackle_rate = (16.0 + 36.0 * self.cur_fire_area.sqrt()) * ts;
                if next_unit(&mut self.rng) < crackle_rate * inv_sr {
                    let u = next_unit(&mut self.rng);
                    let freq = (1650.0 + 4650.0 * next_unit(&mut self.rng)) * pitch;
                    let decay = (0.00075 + 0.0018 * next_unit(&mut self.rng)) / ts.clamp(0.3, 1.5);
                    // Power-law amplitude: many tiny ticks + occasional bright wool/ember snaps.
                    let amp = (0.045 + 0.26 * u * u * u) * (0.68 + 0.45 * self.cur_fire_area);
                    let spread = (next_unit(&mut self.rng) - 0.5) * 0.24;
                    let pan = vec2(fg.x * (1.0 - spread), fg.y * (1.0 + spread));
                    let slot = self.next_crackle;
                    self.next_crackle = (slot + 1) % self.crackles.len();
                    self.crackles[slot].trigger(freq, decay, 0.00035, amp, pan, sr);
                    // Crisp 0.25 ms micro-snap transient paired with the resonant crackle.
                    let snap = if (self.rng & 1) == 0 { 1.0 } else { -1.0 } * amp * 0.16;
                    self.fire_snap_l += snap * pan.x;
                    self.fire_snap_r += snap * pan.y;
                }
            }
            for m in &mut self.crackles {
                fire_out += m.sample();
            }
            self.fire_snap_l = flush(self.fire_snap_l * 0.72);
            self.fire_snap_r = flush(self.fire_snap_r * 0.72);
            fire_out += vec2(self.fire_snap_l, self.fire_snap_r);

            // 3b. Low turbulent roar growing with burning carpet area.
            if self.cur_fire_area > 0.01 && fg.length_squared() > 1e-8 {
                self.fire_mod_a += 3.1 * TAU * dt_sim;
                self.fire_mod_b += 7.3 * TAU * dt_sim;
                if self.fire_mod_a >= TAU {
                    self.fire_mod_a -= TAU;
                }
                if self.fire_mod_b >= TAU {
                    self.fire_mod_b -= TAU;
                }
                let draft =
                    0.68 + 0.22 * fast_sin(self.fire_mod_a) + 0.14 * fast_sin(self.fire_mod_b);
                let n = next_noise(&mut self.rng);
                let (r1, _, _) = self.fire_roar1.step(n, self.c_fire_roar);
                let (r2, _, _) = self.fire_roar2.step(r1, self.c_fire_roar);
                let (_, _, r_hp) = self.fire_hp.step(r2, self.c_fire_hp);
                let (_, lap, _) = self.fire_lap.step(n, self.c_fire_lap);
                let a = self.cur_fire_area;
                let area_gain = a * (0.28 + 0.72 * a.sqrt());
                let body = (r_hp * 0.84 + lap * 0.28) * (0.045 + 0.28 * area_gain) * draft;
                fire_out += fg * body;
            }

            // 3c. Steam hiss when rain or water wets the burning carpet.
            if self.cur_fire_hiss > 1e-4 && fg.length_squared() > 1e-8 {
                self.fire_sputter += 31.0 * TAU * dt_sim;
                if self.fire_sputter >= TAU {
                    self.fire_sputter -= TAU;
                }
                let boil = 0.72 + 0.28 * fast_sin(self.fire_sputter);
                let n = next_noise(&mut self.rng);
                let (_, h1, _) = self.fire_hiss_bp1.step(n, self.c_fire_hiss1);
                let (_, h2, _) = self.fire_hiss_bp2.step(n, self.c_fire_hiss2);
                let sizzle = (h1 * 0.74 + h2 * 0.34) * (0.145 * self.cur_fire_hiss * boil);
                fire_out += fg * sizzle;
            }

            dry += fire_out;
            wet_send += fire_out * 0.52;
        }

        // ---------- 4a. Spatial tiered fountain (splash + gurgle, frozen -> 0) ----------
        if any_fountain {
            let mut fnt_out = Vec2::ZERO;
            let flow = self.cur_fountain_flow;
            if flow > 1e-4 && self.cur_fountain_gain.length_squared() > 1e-8 {
                self.fnt_mod += 2.3 * TAU * dt_sim;
                if self.fnt_mod >= TAU {
                    self.fnt_mod -= TAU;
                }
                let surge = 0.84 + 0.16 * fast_sin(self.fnt_mod);
                let n_l = next_noise(&mut self.rng);
                let n_r = next_noise(&mut self.rng);
                let (_, lo_l, _) = self.fnt_lo_l.step(n_l, self.c_fnt_lo);
                let (_, lo_r, _) = self.fnt_lo_r.step(n_r, self.c_fnt_lo);
                let (_, hi_l, _) = self.fnt_hi_l.step(n_l, self.c_fnt_hi);
                let (_, hi_r, _) = self.fnt_hi_r.step(n_r, self.c_fnt_hi);
                let (_, basin, _) = self.fnt_basin.step(0.5 * (n_l + n_r), self.c_fnt_basin);
                let fg = self.cur_fountain_gain;
                let splash = vec2(
                    (lo_l * 0.48 + hi_l * 0.30 + basin * 0.28) * fg.x,
                    (lo_r * 0.48 + hi_r * 0.30 + basin * 0.28) * fg.y,
                ) * (0.13 * flow * surge * snow_quiet);
                fnt_out += splash;

                if ts > 0.01 {
                    let bub_rate = (14.0 + 16.0 * flow) * ts;
                    if next_unit(&mut self.rng) < bub_rate * inv_sr {
                        let f0 = (460.0 + 1450.0 * next_unit(&mut self.rng)) * pitch;
                        let chirp = 0.22 + 0.26 * next_unit(&mut self.rng);
                        let tau = (0.008 + 0.016 * next_unit(&mut self.rng)) / ts.clamp(0.25, 1.5);
                        let amp = (0.028 + 0.040 * next_unit(&mut self.rng)) * flow * snow_quiet;
                        let jit = (next_unit(&mut self.rng) - 0.5) * 0.34;
                        let pan = vec2(fg.x * (1.0 - jit), fg.y * (1.0 + jit));
                        let slot = self.next_fnt_bubble;
                        self.next_fnt_bubble = (slot + 1) % self.fnt_bubbles.len();
                        self.fnt_bubbles[slot].trigger(f0, chirp, tau, amp, pan, sr);
                    }
                }
            }
            for b in &mut self.fnt_bubbles {
                fnt_out += b.sample(ts);
            }
            dry += fnt_out;
            wet_send += fnt_out * 0.40;
        }

        // ---------- 4b. Spatial river (current rush + bank gurgle, frozen -> 0) ----------
        if any_river {
            let mut riv_out = Vec2::ZERO;
            let flow = self.cur_river_flow;
            if flow > 1e-4 && self.cur_river_gain.length_squared() > 1e-8 {
                self.riv_mod_a += 0.48 * TAU * dt_sim;
                self.riv_mod_b += 1.13 * TAU * dt_sim;
                if self.riv_mod_a >= TAU {
                    self.riv_mod_a -= TAU;
                }
                if self.riv_mod_b >= TAU {
                    self.riv_mod_b -= TAU;
                }
                let swell =
                    0.78 + 0.14 * fast_sin(self.riv_mod_a) + 0.08 * fast_sin(self.riv_mod_b);
                let n_l = next_noise(&mut self.rng);
                let n_r = next_noise(&mut self.rng);
                let (_, lo_l, _) = self.riv_lo_l.step(n_l, self.c_riv_lo);
                let (_, lo_r, _) = self.riv_lo_r.step(n_r, self.c_riv_lo);
                let (_, hi_l, _) = self.riv_hi_l.step(n_l, self.c_riv_hi);
                let (_, hi_r, _) = self.riv_hi_r.step(n_r, self.c_riv_hi);
                let rg = self.cur_river_gain;
                riv_out += vec2(
                    (lo_l * 0.62 + hi_l * 0.42) * rg.x,
                    (lo_r * 0.62 + hi_r * 0.42) * rg.y,
                ) * (0.165 * flow * swell * snow_quiet);

                if ts > 0.01 {
                    let bub_rate = (7.0 + 10.0 * flow) * ts;
                    if next_unit(&mut self.rng) < bub_rate * inv_sr {
                        let f0 = (310.0 + 860.0 * next_unit(&mut self.rng)) * pitch;
                        let chirp = 0.18 + 0.22 * next_unit(&mut self.rng);
                        let tau = (0.012 + 0.022 * next_unit(&mut self.rng)) / ts.clamp(0.25, 1.5);
                        let amp = (0.024 + 0.030 * next_unit(&mut self.rng)) * flow * snow_quiet;
                        let slot = self.next_riv_bubble;
                        self.next_riv_bubble = (slot + 1) % self.riv_bubbles.len();
                        self.riv_bubbles[slot].trigger(f0, chirp, tau, amp, rg, sr);
                    }
                }
            }
            for b in &mut self.riv_bubbles {
                riv_out += b.sample(ts);
            }
            dry += riv_out;
            wet_send += riv_out * 0.18;
        }

        // ---------- 5a. Room murmur of voices ----------
        if any_murmur {
            self.murmur_syl_l += (3.2 + 1.4 * self.cur_murmur_density) * TAU * dt_sim;
            self.murmur_syl_r += (3.9 + 1.3 * self.cur_murmur_density) * TAU * dt_sim;
            if self.murmur_syl_l >= TAU {
                self.murmur_syl_l -= TAU;
            }
            if self.murmur_syl_r >= TAU {
                self.murmur_syl_r -= TAU;
            }
            let target_el = (0.45 + 0.55 * fast_sin(self.murmur_syl_l).max(0.0))
                * (0.7 + 0.3 * fast_sin(self.murmur_syl_r * 0.35));
            let target_er = (0.45 + 0.55 * fast_sin(self.murmur_syl_r).max(0.0))
                * (0.7 + 0.3 * fast_sin(self.murmur_syl_l * 0.41));
            self.murmur_env_l += (target_el - self.murmur_env_l) * sf;
            self.murmur_env_r += (target_er - self.murmur_env_r) * sf;

            let n_l = next_noise(&mut self.rng);
            let n_r = next_noise(&mut self.rng);
            let (_, v1_l, _) = self.murmur_f1_l.step(n_l, self.c_murmur_f1);
            let (_, v2_l, _) = self.murmur_f2_l.step(n_l, self.c_murmur_f2);
            let (_, v1_r, _) = self.murmur_f1_r.step(n_r, self.c_murmur_f1);
            let (_, v2_r, _) = self.murmur_f2_r.step(n_r, self.c_murmur_f2);

            let mg = self.cur_murmur_gain;
            let level = 0.042 * self.cur_murmur_density * self.cur_duck * snow_quiet;
            let murmur_out = vec2(
                (v1_l * 0.72 + v2_l * 0.32) * self.murmur_env_l * mg.x,
                (v1_r * 0.72 + v2_r * 0.32) * self.murmur_env_r * mg.y,
            ) * level;
            dry += murmur_out;
            wet_send += murmur_out * 0.55;
        }

        // ---------- 5b. Small glass clinks & cutlery at tables ----------
        if any_table {
            if self.cur_table_activity > 0.02
                && self.cur_table_gain.length_squared() > 1e-8
                && ts > 0.01
            {
                let rate_hz = (0.32 + 0.65 * self.cur_table_activity) * ts;
                if next_unit(&mut self.rng) < rate_hz * inv_sr {
                    let tg = self.cur_table_gain * self.cur_duck;
                    let is_glass = next_unit(&mut self.rng) < 0.58;
                    let slot = self.next_clink;
                    self.next_clink = (slot + 1) % self.clinks.len();
                    if is_glass {
                        let f1 = (2750.0 + 750.0 * next_unit(&mut self.rng)) * pitch;
                        let f2 = f1 * (1.48 + 0.22 * next_unit(&mut self.rng));
                        let d1 = (0.11 + 0.14 * next_unit(&mut self.rng)) / ts.clamp(0.3, 1.5);
                        let amp = 0.015 + 0.014 * next_unit(&mut self.rng);
                        self.clinks[slot].trigger(
                            [f1, f2],
                            [d1, d1 * 0.62],
                            0.0008,
                            [amp, amp * 0.55],
                            tg,
                            sr,
                        );
                    } else {
                        let f1 = (3400.0 + 1150.0 * next_unit(&mut self.rng)) * pitch;
                        let f2 = f1 * (1.68 + 0.28 * next_unit(&mut self.rng));
                        let d1 = (0.022 + 0.032 * next_unit(&mut self.rng)) / ts.clamp(0.3, 1.5);
                        let amp = 0.012 + 0.012 * next_unit(&mut self.rng);
                        self.clinks[slot].trigger(
                            [f1, f2],
                            [d1, d1 * 0.55],
                            0.0005,
                            [amp, amp * 0.48],
                            tg,
                            sr,
                        );
                    }
                }
            }
            let mut tbl_out = Vec2::ZERO;
            for c in &mut self.clinks {
                tbl_out += c.sample();
            }
            dry += tbl_out;
            wet_send += tbl_out * 0.68;
        }

        // ---------- 5c. Chandelier crystal ringing softly on wind or blast ----------
        if any_chandelier {
            if self.cur_chandelier_sway > 0.02
                && self.cur_chandelier_gain.length_squared() > 1e-8
                && ts > 0.01
            {
                let rate_hz = (0.7 + 4.2 * self.cur_chandelier_sway) * ts;
                if next_unit(&mut self.rng) < rate_hz * inv_sr {
                    let cg = self.cur_chandelier_gain;
                    let f1 = (5100.0 + 2800.0 * next_unit(&mut self.rng)) * pitch;
                    let f2 = (f1 * (1.36 + 0.26 * next_unit(&mut self.rng))).min(sr * 0.42);
                    let d1 = (0.18 + 0.24 * next_unit(&mut self.rng)) / ts.clamp(0.3, 1.5);
                    let amp = (0.004 + 0.008 * next_unit(&mut self.rng)) * self.cur_chandelier_sway;
                    let jit = (next_unit(&mut self.rng) - 0.5) * 0.35;
                    let pan = vec2(cg.x * (1.0 - jit), cg.y * (1.0 + jit));
                    let slot = self.next_crystal;
                    self.next_crystal = (slot + 1) % self.crystals.len();
                    self.crystals[slot].trigger(
                        [f1, f2],
                        [d1, d1 * 0.72],
                        0.0014,
                        [amp, amp * 0.60],
                        pan,
                        sr,
                    );
                }
            }
            let mut cry_out = Vec2::ZERO;
            for c in &mut self.crystals {
                cry_out += c.sample();
            }
            dry += cry_out;
            wet_send += cry_out * 0.85;
        }

        // ---------- 5d. Fabric of a gown passing within 2 m ----------
        if any_gown {
            let n = next_noise(&mut self.rng);
            let (_, lo, _) = self.gown_lo.step(n, self.c_gown_lo);
            let (_, hi, _) = self.gown_hi.step(n, self.c_gown_hi);
            let silk = (lo * 0.42 + hi * 0.62)
                * (0.044 * self.cur_gown_speed * self.cur_gown_swish * self.cur_duck);
            let gown_out = self.cur_gown_gain * silk;
            dry += gown_out;
            wet_send += gown_out * 0.32;
        }

        // ---------- 6. The water figure (`waterFigure('Mira')`) ----------
        if any_figure {
            let mut fig_out = Vec2::ZERO;
            let fg = self.cur_figure_gain;
            let n = next_noise(&mut self.rng);

            // 6a. Water running up as she rises (upward-sweeping liquid rush + rising bubbles).
            if self.cur_figure_rising > 1e-4 && fg.length_squared() > 1e-8 {
                self.fig_mod += (3.6 + 5.4 * self.cur_figure_rise) * TAU * dt_sim;
                if self.fig_mod >= TAU {
                    self.fig_mod -= TAU;
                }
                let swirl = 0.74 + 0.26 * fast_sin(self.fig_mod);
                let (_, b1, _) = self.fig_bp1.step(n, self.c_fig_bp1);
                let (_, b2, _) = self.fig_bp2.step(n, self.c_fig_bp2);
                let rush = (b1 * 0.68 + b2 * 0.42) * (0.145 * self.cur_figure_rising * swirl);
                fig_out += fg * rush;

                if ts > 0.01 {
                    let up_rate = (9.0 + 14.0 * self.cur_figure_rise) * ts;
                    if next_unit(&mut self.rng) < up_rate * inv_sr {
                        let f0 = (520.0
                            + 1450.0 * self.cur_figure_rise
                            + 500.0 * next_unit(&mut self.rng))
                            * pitch;
                        let tau = (0.008 + 0.014 * next_unit(&mut self.rng)) / ts.clamp(0.25, 1.5);
                        let amp = 0.030 * self.cur_figure_rising;
                        let slot = self.next_fig_bubble;
                        self.next_fig_bubble = (slot + 1) % self.fig_bubbles.len();
                        self.fig_bubbles[slot].trigger(f0, 0.55, tau, amp, fg, sr);
                    }
                }
            }

            // 6b. Drips while she stands / walks / dances + soft liquid-column shimmer.
            if self.cur_figure_stand > 1e-4 && fg.length_squared() > 1e-8 {
                let (_, shim, _) = self.fig_shimmer.step(n, self.c_fig_shimmer);
                let hum_level = (0.018 + 0.022 * self.cur_figure_motion) * self.cur_figure_stand;
                fig_out += fg * (shim * hum_level);

                if ts > 0.01 {
                    let drip_rate =
                        (4.5 + 7.5 * self.cur_figure_motion) * self.cur_figure_stand * ts;
                    if next_unit(&mut self.rng) < drip_rate * inv_sr {
                        let f0 = (1100.0 + 2750.0 * next_unit(&mut self.rng)) * pitch;
                        let chirp = 0.26 + 0.24 * next_unit(&mut self.rng);
                        let tau = (0.006 + 0.011 * next_unit(&mut self.rng)) / ts.clamp(0.25, 1.5);
                        let amp =
                            (0.030 + 0.036 * next_unit(&mut self.rng)) * self.cur_figure_stand;
                        let jit = (next_unit(&mut self.rng) - 0.5) * 0.22;
                        let pan = vec2(fg.x * (1.0 - jit), fg.y * (1.0 + jit));
                        let slot = self.next_fig_bubble;
                        self.next_fig_bubble = (slot + 1) % self.fig_bubbles.len();
                        self.fig_bubbles[slot].trigger(f0, chirp, tau, amp, pan, sr);
                    }
                }
            }

            // 6c. Soft collapse at the end (downward cascade, soft splash, spreading drips).
            if self.cur_figure_collapsing > 1e-4 && fg.length_squared() > 1e-8 {
                let c = self.cur_figure_collapse.clamp(0.0, 1.0);
                // Gentle splash swell easing in around c ~ 0.12 then fading softly into swash.
                let splash_env = (c * 8.0).min(1.0) * (1.0 - c).powi(2);
                let (_, b1, _) = self.fig_bp1.step(n, self.c_fig_bp1);
                let (_, b2, _) = self.fig_bp2.step(n, self.c_fig_bp2);
                let splash =
                    (b1 * 0.72 + b2 * 0.44) * (0.095 * splash_env * self.cur_figure_collapsing);
                fig_out += fg * splash;

                if ts > 0.01 && (0.08..0.88).contains(&c) {
                    let settle_rate = (10.0 * (1.0 - c)) * ts;
                    if next_unit(&mut self.rng) < settle_rate * inv_sr {
                        let f0 = (900.0 + 2100.0 * next_unit(&mut self.rng)) * pitch;
                        let tau = (0.007 + 0.012 * next_unit(&mut self.rng)) / ts.clamp(0.25, 1.5);
                        let amp = 0.032 * (1.0 - c);
                        let slot = self.next_fig_bubble;
                        self.next_fig_bubble = (slot + 1) % self.fig_bubbles.len();
                        self.fig_bubbles[slot].trigger(f0, 0.30, tau, amp, fg, sr);
                    }
                }
            }

            for b in &mut self.fig_bubbles {
                fig_out += b.sample(ts);
            }
            dry += fig_out;
            wet_send += fig_out * 0.52;
        }

        // Gentle snow acoustic high-frequency absorption when outdoors in snow.
        if self.cur_snow_hush > 0.02 {
            let cut = 9500.0 - 6500.0 * self.cur_snow_hush;
            let a = (TAU * cut * inv_sr).clamp(0.05, 0.92);
            self.snow_lp_l = flush(self.snow_lp_l + (dry.x - self.snow_lp_l) * a);
            self.snow_lp_r = flush(self.snow_lp_r + (dry.y - self.snow_lp_r) * a);
            let damp = self.cur_snow_hush * 0.65;
            dry = dry.lerp(vec2(self.snow_lp_l, self.snow_lp_r), damp);
        }

        // Dedicated 14 Hz stereo DC blocker prevents any low-frequency drift.
        let dc = dry - self.dc_in + self.dc_out * self.dc_r;
        self.dc_in = dry;
        self.dc_out = vec2(flush(dc.x), flush(dc.y));

        // Linked bus safety soft-knee so stacked disasters never clip downstream headroom.
        let out = if self.dc_out.is_finite() {
            let peak = self.dc_out.abs().max_element();
            if peak > 0.52 {
                let over = peak - 0.52;
                self.dc_out * ((0.52 + 0.16 * over / (0.16 + over)) / peak)
            } else {
                self.dc_out
            }
        } else {
            self.reset();
            return (Vec2::ZERO, Vec2::ZERO);
        };

        let send = if wet_send.is_finite() {
            wet_send.clamp(Vec2::splat(-0.55), Vec2::splat(0.55))
        } else {
            Vec2::ZERO
        };

        (out, send)
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Listener, Mixer, wav};
    use super::*;
    use std::time::Instant;

    fn rms(samples: &[f32]) -> f32 {
        if samples.is_empty() {
            return 0.0;
        }
        let sum: f64 = samples.iter().map(|&x| (x as f64) * (x as f64)).sum();
        (sum / samples.len() as f64).sqrt() as f32
    }

    fn kurtosis(samples: &[f32]) -> f64 {
        let n = samples.len() as f64;
        if n < 8.0 {
            return 0.0;
        }
        let mean: f64 = samples.iter().map(|&x| x as f64).sum::<f64>() / n;
        let m2: f64 = samples
            .iter()
            .map(|&x| {
                let d = x as f64 - mean;
                d * d
            })
            .sum::<f64>()
            / n;
        if m2 <= 1e-18 {
            return 0.0;
        }
        let m4: f64 = samples
            .iter()
            .map(|&x| {
                let d = x as f64 - mean;
                let d2 = d * d;
                d2 * d2
            })
            .sum::<f64>()
            / n;
        m4 / (m2 * m2)
    }

    /// Goertzel narrow-band average power at `freq_hz` for spectral verification.
    fn band_power(mono: &[f32], sr: f32, freq_hz: f32) -> f64 {
        let w = TAU as f64 * freq_hz as f64 / sr as f64;
        let coeff = 2.0 * w.cos();
        let mut s1 = 0.0_f64;
        let mut s2 = 0.0_f64;
        for &x in mono {
            let s0 = x as f64 + coeff * s1 - s2;
            s2 = s1;
            s1 = s0;
        }
        let p = s1 * s1 + s2 * s2 - coeff * s1 * s2;
        p / (mono.len().max(1) as f64).powi(2)
    }

    fn render_bus(bus: &mut WorldBus, mix: WorldMix, frames: usize, ts: f64) -> Vec<f32> {
        bus.update(mix);
        let mut out = Vec::with_capacity(frames * 2);
        for _ in 0..frames {
            let (s, w) = bus.sample(0.5, ts);
            assert!(
                s.is_finite() && w.is_finite() && s.abs().max_element() <= 1.0,
                "WorldBus output must stay finite and bounded: dry={s:?}, wet={w:?}"
            );
            out.push(s.x);
            out.push(s.y);
        }
        out
    }

    #[test]
    fn world_bus_default_is_exact_zero_and_pause_reaches_silence_without_clicks() {
        let mut bus = WorldBus::new(48_000);
        for _ in 0..4800 {
            let (d, w) = bus.sample(0.5, 1.0);
            assert_eq!(d, Vec2::ZERO);
            assert_eq!(w, Vec2::ZERO);
        }

        // Full mixer start -> active storm/fire -> pause -> exact silence, verifying max step.
        let mut g = Game::new(1737324).unwrap();
        g.start();
        g.camera.p = vec2(0.0, -12.0);
        g.rule("shower('rain',{density:1.6,wind:[7,-4],lightning:1.2})", 0)
            .unwrap();
        for _ in 0..20 {
            g.tick();
        }
        let mut ear = Listener::default();
        let mut mixer = Mixer::new(48_000);
        let mut buf = [0.0_f32; 1600];
        let mut prev = [0.0_f32; 2];
        let mut start_step = 0.0_f32;
        let mut stop_step = 0.0_f32;
        let mut peak = 0.0_f32;

        for tick in 0..30 {
            g.tick();
            mixer.update(ear.hear(&g));
            mixer.render(&mut buf, 2, true);
            for frame in buf.as_chunks::<2>().0 {
                assert!(frame[0].is_finite() && frame[1].is_finite());
                assert!(frame[0].abs() <= 1.0 && frame[1].abs() <= 1.0);
                peak = peak.max(frame[0].abs().max(frame[1].abs()));
                let step = (frame[0] - prev[0]).abs().max((frame[1] - prev[1]).abs());
                if tick == 0 {
                    start_step = start_step.max(step);
                }
                prev = [frame[0], frame[1]];
            }
        }
        assert!(
            peak > 0.04 && peak <= 0.96,
            "storm peak out of range: {peak}"
        );
        assert!(
            start_step < 0.08,
            "start click step too large: {start_step}"
        );

        for i in 0..3 {
            mixer.render(&mut buf, 2, false);
            for frame in buf.as_chunks::<2>().0 {
                assert!(frame[0].is_finite() && frame[1].is_finite());
                if i == 0 {
                    let step = (frame[0] - prev[0]).abs().max((frame[1] - prev[1]).abs());
                    stop_step = stop_step.max(step);
                }
                prev = [frame[0], frame[1]];
            }
        }
        assert!(stop_step < 0.08, "stop click step too large: {stop_step}");
        assert!(buf.iter().all(|&x| x == 0.0), "pause must reach exact zero");
    }

    #[test]
    fn world_bus_is_deterministic_for_a_seed() {
        let render_seed = |seed: u32| -> Vec<f32> {
            let mut g = Game::new(seed).unwrap();
            g.start();
            g.camera.p = vec2(0.0, -11.5);
            g.rule(
                "shower('rain',{density:1.4,wind:[6,-3],lightning:1.0});ignite(0,0.5)",
                0,
            )
            .unwrap();
            let mut ear = Listener::default();
            let mut mixer = Mixer::new(48_000);
            let mut out = Vec::new();
            let mut buf = [0.0_f32; 800];
            for _ in 0..25 {
                g.tick();
                mixer.update(ear.hear(&g));
                mixer.render(&mut buf, 2, true);
                out.extend_from_slice(&buf);
            }
            out
        };
        let a = render_seed(1737324);
        let b = render_seed(1737324);
        assert_eq!(a, b, "same seed must render bit-identical audio");
        assert!(a.iter().any(|&x| x.abs() > 0.01));
    }

    #[test]
    fn thunder_energy_sits_below_200hz_rolls_long_and_muffles_indoors() {
        let sr = 48_000.0;
        let run = |intensity: f32, muffle: f32| -> (Vec<f32>, f32, f32, f32) {
            let mut bus = WorldBus::new(48_000);
            let mix = WorldMix {
                thunder_serial: 1,
                thunder_intensity: intensity,
                thunder_pan: 0.2,
                indoor_muffle: muffle,
                ..Default::default()
            };
            // Render 8.5 s of stereo audio.
            let stereo = render_bus(&mut bus, mix, 48_000 * 8 + 24_000, 1.0);
            let mono: Vec<f32> = stereo
                .as_chunks::<2>()
                .0
                .iter()
                .map(|f| 0.5 * (f[0] + f[1]))
                .collect();
            let mut lo = 0.0_f64;
            for f in [40.0, 65.0, 95.0, 130.0, 170.0] {
                lo += band_power(&mono, sr, f);
            }
            let mut hi = 0.0_f64;
            for f in [450.0, 900.0, 1600.0, 2600.0] {
                hi += band_power(&mono, sr, f);
            }
            let early_rms = rms(&mono[..24_000]); // 0..0.5 s
            let late_rms = rms(&mono[48_000 * 5..48_000 * 6]); // 5..6 s still rolling!
            (mono, (lo / (lo + hi + 1e-18)) as f32, early_rms, late_rms)
        };

        let (_, far_lo_share, _, far_late) = run(0.45, 0.0);
        let (near_out, near_lo_share, near_early, near_late) = run(1.25, 0.0);
        let (near_in, in_lo_share, _, _) = run(1.25, 0.85);

        assert!(
            far_lo_share > 0.85,
            "far thunder should keep >85% energy below 200 Hz, got {far_lo_share:.3}"
        );
        assert!(
            near_lo_share > 0.70,
            "near thunder should keep most energy below 200 Hz, got {near_lo_share:.3}"
        );
        assert!(
            far_late > 0.005 && near_late > 0.004,
            "thunder should still roll past 5 s: far_late={far_late}, near_late={near_late}"
        );
        assert!(
            near_early > 0.04,
            "near stroke should open with a strong crack/onset: {near_early}"
        );
        // Indoors walls take the highs compared to outdoors on the same near stroke.
        let out_hi = band_power(&near_out[..24_000], sr, 1400.0);
        let in_hi = band_power(&near_in[..24_000], sr, 1400.0);
        assert!(
            in_hi < out_hi * 0.25 && in_lo_share > near_lo_share,
            "indoors should take highs: out_hi={out_hi:.3e}, in_hi={in_hi:.3e}, in_lo={in_lo_share:.3}"
        );
    }

    #[test]
    fn rain_colours_diverge_across_terrace_roof_glass_and_snow_quiets_world() {
        let sr = 48_000.0;
        let sample_env = |open: f32, roof: f32, glass: f32, snow: f32| -> Vec<f32> {
            let mut bus = WorldBus::new(48_000);
            let mix = WorldMix {
                rain_rate: 1.2,
                rain_open: open,
                rain_roof: roof,
                rain_glass: glass,
                snow_hush: snow,
                ..Default::default()
            };
            let stereo = render_bus(&mut bus, mix, 48_000 * 2, 1.0);
            stereo[4800..]
                .as_chunks::<2>()
                .0
                .iter()
                .map(|f| 0.5 * (f[0] + f[1]))
                .collect()
        };

        let terrace = sample_env(1.0, 0.0, 0.0, 0.0);
        let roof = sample_env(0.0, 1.0, 0.0, 0.0);
        let glass = sample_env(0.0, 0.0, 1.0, 0.0);
        let snowy = sample_env(1.0, 0.0, 0.0, 0.9);

        // Open terrace rain has clear 14 kHz bubble resonance energy well above roof & glass.
        let t_14k = band_power(&terrace, sr, 13_900.0);
        let r_14k = band_power(&roof, sr, 13_900.0);
        let g_14k = band_power(&glass, sr, 13_900.0);
        let t_lo = band_power(&terrace, sr, 350.0);
        let r_lo = band_power(&roof, sr, 350.0);
        let g_pane = band_power(&glass, sr, 1480.0);

        assert!(
            t_14k > r_14k * 8.0 && t_14k > g_14k * 4.0,
            "terrace rain should carry strong 14 kHz bubble energy: t={t_14k:.3e}, r={r_14k:.3e}, g={g_14k:.3e}"
        );
        assert!(
            r_lo > t_lo * 2.0,
            "under-roof rain should have fuller low roof-drum energy: r={r_lo:.3e}, t={t_lo:.3e}"
        );
        assert!(
            g_pane > 1e-10,
            "behind-glass rain should ring at pane tap band"
        );
        assert!(
            rms(&snowy) < rms(&terrace) * 0.72,
            "snow must quiet the world: snowy={} vs terrace={}",
            rms(&snowy),
            rms(&terrace)
        );
    }

    #[test]
    fn carpet_fire_is_impulsive_grows_with_area_and_hisses_when_wet() {
        let sr = 48_000.0;
        let render_fire = |area: f32, hiss: f32| -> Vec<f32> {
            let mut bus = WorldBus::new(48_000);
            let mix = WorldMix {
                fire_gain: Vec2::splat(0.85),
                fire_area: area,
                fire_hiss: hiss,
                ..Default::default()
            };
            let stereo = render_bus(&mut bus, mix, 48_000 * 3, 1.0);
            stereo[4800..]
                .as_chunks::<2>()
                .0
                .iter()
                .map(|f| 0.5 * (f[0] + f[1]))
                .collect()
        };

        let small = render_fire(0.18, 0.0);
        let large = render_fire(0.95, 0.0);
        let wet = render_fire(0.45, 0.90);

        let k_small = kurtosis(&small);
        let k_large = kurtosis(&large);
        assert!(
            k_small > 7.5 && k_large > 5.0,
            "fire crackle must have super-Gaussian kurtosis well above noise (3.0): small={k_small:.2}, large={k_large:.2}"
        );

        let sum_band = |samples: &[f32], freqs: &[f32]| -> f64 {
            freqs.iter().map(|&f| band_power(samples, sr, f)).sum()
        };
        let small_roar = sum_band(&small, &[70.0, 100.0, 130.0, 165.0]);
        let large_roar = sum_band(&large, &[70.0, 100.0, 130.0, 165.0]);
        assert!(
            large_roar > small_roar * 2.5,
            "low fire roar must grow with burning area: small={small_roar:.3e}, large={large_roar:.3e}"
        );

        let steam_freqs = [
            2800.0, 3400.0, 4000.0, 4600.0, 5200.0, 5800.0, 6400.0, 7000.0,
        ];
        let dry_hiss = sum_band(&small, &steam_freqs);
        let wet_hiss = sum_band(&wet, &steam_freqs);
        assert!(
            wet_hiss > dry_hiss * 3.0,
            "wet fire must produce prominent high-frequency steam hiss: wet={wet_hiss:.3e}, dry={dry_hiss:.3e}"
        );
    }

    #[test]
    fn fountain_and_river_pan_spatially_and_silence_when_frozen() {
        let mut g = Game::new(1737324).unwrap();
        g.start();
        let f = g.hotel.fountains[0];
        let mut ear = Listener::default();

        // Stand left/right of the fountain facing north (yaw = 0 -> right is +X).
        g.camera.yaw = 0.0;
        g.camera.p = f - Vec2::X * 2.2;
        let _ = ear.hear(&g);
        let to_right = ear.hear(&g).world;
        assert!(
            to_right.fountain_flow > 0.5 && to_right.fountain_gain.y > to_right.fountain_gain.x,
            "fountain to the right should pan right: {:?}",
            to_right.fountain_gain
        );

        g.camera.p = f + Vec2::X * 2.2;
        let to_left = ear.hear(&g).world;
        assert!(
            to_left.fountain_gain.x > to_left.fountain_gain.y,
            "walking around fountain should pan left: {:?}",
            to_left.fountain_gain
        );

        // Freezing via zero gravity silences the fountain completely.
        g.mood.gravity = 0.0;
        let frozen = ear.hear(&g).world;
        assert_eq!(frozen.fountain_flow, 0.0);
        assert_eq!(frozen.fountain_gain, Vec2::ZERO);

        // River excursion pans toward water and freezes cleanly.
        g.mood.gravity = 1.0;
        g.rule(
            "landscape({water:36,forest:0,town:0,rocks:0});roam(0,-55)",
            0,
        )
        .unwrap();
        let river_on = ear.hear(&g).world;
        assert!(river_on.river_flow > 0.1 && river_on.river_gain.length() > 0.1);
        g.mood.gravity = 0.0;
        let river_frozen = ear.hear(&g).world;
        assert_eq!(river_frozen.river_flow, 0.0);
    }

    #[test]
    fn room_murmur_clinks_chandeliers_gown_and_water_figure_behave_physically() {
        let mut g = Game::new(1737324).unwrap();
        g.automatic = false;
        g.start();
        g.camera.p = vec2(-4.8, -3.5);
        g.camera.yaw = 0.0;
        for (i, p) in g.people.iter_mut().take(6).enumerate() {
            p.pos = vec2(-6.0 + i as f32 * 0.45, -4.6);
            p.reaction = None;
        }
        // Put Mira (actor 0, bridal gown) moving right past within 1.2 m!
        g.people[0].pos = vec2(-3.8, -3.5);
        g.people[0].motion.gait = 0.85;
        let mut ear = Listener::default();
        let _ = ear.hear(&g);
        let calm = ear.hear(&g).world;
        assert!(calm.murmur_density > 0.3 && calm.murmur_gain.length() > 0.1);
        assert!(calm.table_activity > 0.2 && calm.table_gain.length() > 0.1);
        assert!(calm.gown_speed > 0.5 && calm.gown_gain.length() > 0.1);

        // Moving Mira beyond 2 m silences the passing gown immediately.
        g.people[0].pos = vec2(-1.5, -3.5);
        let far_gown = ear.hear(&g).world;
        assert_eq!(far_gown.gown_speed, 0.0);

        // Shocking the room silences the murmur & table dining.
        g.startle_at(xz(g.people[1].pos, 1.4), true);
        let shocked = ear.hear(&g).world;
        assert_eq!(shocked.murmur_density, 0.0);
        assert_eq!(shocked.table_activity, 0.0);

        // Wind gusts stir ballroom chandeliers softly.
        g.camera.p = vec2(0.0, -3.5);
        g.rule("shower('petals',{density:1.0,wind:[9,-4]})", 0)
            .unwrap();
        for _ in 0..10 {
            g.tick();
        }
        let windy_ch = ear.hear(&g).world;
        assert!(
            windy_ch.chandelier_sway > 0.1 && windy_ch.chandelier_gain.length() > 0.1,
            "wind gust should excite chandelier crystal sway: {windy_ch:?}"
        );

        // Water figure lifecycle: rising -> standing (drips) -> soft collapse.
        let mut wf = Game::new(1737324).unwrap();
        wf.start();
        wf.camera.p = vec2(0.0, 2.0);
        wf.camera.yaw = 0.0;
        wf.rule("waterFigure('Mira')", 0).unwrap();
        let mut w_ear = Listener::default();
        let _ = w_ear.hear(&wf);
        for _ in 0..90 {
            wf.tick();
        }
        let rising = w_ear.hear(&wf).world;
        assert!(
            rising.figure_rising > 0.3 && rising.figure_rise > 0.1 && rising.figure_rise < 0.8,
            "expected rising phase: {rising:?}"
        );
        for _ in 0..280 {
            wf.tick();
        }
        let standing = w_ear.hear(&wf).world;
        assert!(
            standing.figure_stand > 0.9 && standing.figure_rising == 0.0,
            "expected standing phase: {standing:?}"
        );
        wf.rule("releaseWater()", 0).unwrap();
        for _ in 0..30 {
            wf.tick();
        }
        let collapsing = w_ear.hear(&wf).world;
        assert!(
            collapsing.figure_collapsing > 0.4 && collapsing.figure_stand == 0.0,
            "expected collapse phase: {collapsing:?}"
        );
    }

    #[test]
    fn slow_time_lowers_pitch_and_rate_and_cpu_stays_under_3_percent() {
        // Verify slow-time lowers modal/spectral centroid.
        let render_ts = |ts: f64| -> f64 {
            let mut bus = WorldBus::new(48_000);
            let mix = WorldMix {
                rain_rate: 1.4,
                rain_open: 1.0,
                fire_gain: Vec2::splat(0.8),
                fire_area: 0.6,
                ..Default::default()
            };
            let stereo = render_bus(&mut bus, mix, 48_000, ts);
            let mono: Vec<f32> = stereo[4800..]
                .as_chunks::<2>()
                .0
                .iter()
                .map(|f| 0.5 * (f[0] + f[1]))
                .collect();
            band_power(&mono, 48_000.0, 13_900.0)
        };
        let normal_14k = render_ts(1.0);
        let slow_14k = render_ts(0.30);
        assert!(
            slow_14k < normal_14k * 0.25,
            "slow time should shift high frequencies downward: normal={normal_14k:.3e}, slow={slow_14k:.3e}"
        );

        // Measure worst-case CPU cost at 48 kHz with ALL 6 systems active simultaneously!
        let mut bus = WorldBus::new(48_000);
        let heavy = WorldMix {
            thunder_serial: 1,
            thunder_intensity: 1.2,
            thunder_pan: 0.25,
            indoor_muffle: 0.3,
            rain_rate: 1.5,
            rain_open: 0.6,
            rain_roof: 0.4,
            rain_glass: 0.4,
            drip_rate: 0.8,
            drip_gain: vec2(0.5, 0.7),
            wind_speed: 0.85,
            wind_pan: -0.35,
            wind_indoor: 0.45,
            snow_hush: 0.1,
            fire_gain: vec2(0.7, 0.5),
            fire_area: 0.85,
            fire_hiss: 0.6,
            fountain_gain: vec2(0.4, 0.6),
            fountain_flow: 1.0,
            river_gain: vec2(0.5, 0.3),
            river_flow: 0.9,
            murmur_gain: vec2(0.6, 0.6),
            murmur_density: 0.8,
            table_gain: vec2(0.5, 0.4),
            table_activity: 0.8,
            chandelier_gain: vec2(0.5, 0.5),
            chandelier_sway: 0.75,
            gown_gain: vec2(0.6, 0.3),
            gown_speed: 0.8,
            gown_phase: 1.4,
            figure_gain: vec2(0.7, 0.7),
            figure_rise: 0.5,
            figure_rising: 0.6,
            figure_stand: 0.7,
            figure_motion: 0.5,
            figure_collapse: 0.2,
            figure_collapsing: 0.4,
            chat_duck: 1.0,
        };
        bus.update(heavy);
        // Warmup 100 ms.
        for _ in 0..4_800 {
            let _ = bus.sample(0.5, 1.0);
        }
        // Measure per-thread CPU time (avoids OS scheduler wait distortion on busy hosts).
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        fn thread_cpu_secs() -> f64 {
            #[repr(C)]
            struct Timespec {
                tv_sec: i64,
                tv_nsec: i64,
            }
            #[cfg(target_os = "macos")]
            const CLOCK_THREAD_CPUTIME_ID: i32 = 16;
            #[cfg(target_os = "linux")]
            const CLOCK_THREAD_CPUTIME_ID: i32 = 3;
            unsafe extern "C" {
                fn clock_gettime(clk_id: i32, tp: *mut Timespec) -> i32;
            }
            let mut ts = Timespec {
                tv_sec: 0,
                tv_nsec: 0,
            };
            // SAFETY: `ts` is a valid, aligned out-pointer for POSIX `clock_gettime`.
            let rc = unsafe { clock_gettime(CLOCK_THREAD_CPUTIME_ID, &mut ts) };
            assert_eq!(rc, 0, "clock_gettime(CLOCK_THREAD_CPUTIME_ID) failed");
            ts.tv_sec as f64 + ts.tv_nsec as f64 * 1e-9
        }
        #[cfg(not(any(target_os = "macos", target_os = "linux")))]
        fn thread_cpu_secs() -> f64 {
            0.0
        }

        // Time 10.0 seconds (480,000 stereo frames) at 48 kHz.
        let seconds = 10.0_f64;
        let frames = (48_000.0 * seconds) as usize;
        let mut sink = Vec2::ZERO;
        let cpu_start = thread_cpu_secs();
        let wall_start = Instant::now();
        for i in 0..frames {
            if i == 240_000 {
                let mut re = heavy;
                re.thunder_serial = 2;
                bus.update(re);
            }
            let (d, w) = bus.sample(0.5, 1.0);
            sink += d + w;
        }
        let wall_elapsed = wall_start.elapsed().as_secs_f64();
        let cpu_elapsed = if cfg!(any(target_os = "macos", target_os = "linux")) {
            (thread_cpu_secs() - cpu_start).max(0.0)
        } else {
            wall_elapsed
        };
        let cpu_pct = (cpu_elapsed / seconds) * 100.0;
        let wall_pct = (wall_elapsed / seconds) * 100.0;
        eprintln!(
            "WorldBus 48kHz all-voices CPU: {:.3}% thread-CPU ({:.2} ms), {:.3}% wall ({:.2} ms) for {:.0} s, sink={:.4}",
            cpu_pct,
            cpu_elapsed * 1000.0,
            wall_pct,
            wall_elapsed * 1000.0,
            seconds,
            sink.length()
        );
        assert!(sink.is_finite());
        assert!(
            cpu_pct < 3.0,
            "WorldBus CPU exceeded 3% budget: {cpu_pct:.3}%"
        );
    }

    /// Offline 15-second WAV recorder for every scene using `src/audio/wav.rs`.
    /// Run explicitly via `VOWS_WORLD_AUDIT_DIR=<dir> cargo test --release --locked --bins audio::world::tests::audit_record_scenes -- --ignored --nocapture`.
    #[test]
    #[ignore = "records 15 s WAV scenes for spectral/loudness audit"]
    fn audit_record_scenes() -> anyhow::Result<()> {
        let dir = std::path::PathBuf::from(
            std::env::var("VOWS_WORLD_AUDIT_DIR").unwrap_or_else(|_| ".scratch/audio-audit".into()),
        );
        std::fs::create_dir_all(&dir)?;

        let record_15s = |name: &str,
                          setup: &dyn Fn(&mut Game) -> anyhow::Result<()>,
                          step_hook: &dyn Fn(&mut Game, usize) -> anyhow::Result<()>|
         -> anyhow::Result<()> {
            let path = dir.join(format!("{name}.wav"));
            let _ = std::fs::remove_file(&path);
            let mut g = Game::new(1737324)?;
            g.start();
            setup(&mut g)?;
            wav::write(&mut g, &path, |g, sample| {
                // 900 fixed 60 Hz ticks = 15.0 seconds of real game time.
                for frame in 0..900_usize {
                    g.tick();
                    step_hook(g, frame)?;
                    sample(g)?;
                }
                Ok(())
            })?;
            eprintln!("Recorded {}", path.display());
            Ok(())
        };

        // 1. Storm & thunder on open stone terrace (rain + wind + thunder + edge drips).
        record_15s(
            "01_storm_terrace",
            &|g| {
                g.camera.p = vec2(12.0, -11.5);
                g.camera.yaw = 0.0;
                g.rule("shower('rain',{density:1.6,wind:[8,-5],lightning:1.5})", 0)?;
                Ok(())
            },
            &|_, _| Ok(()),
        )?;

        // 2. Storm indoors behind French windows (glass tapping + muffled thunder + chandelier wind).
        record_15s(
            "02_storm_behind_glass",
            &|g| {
                g.camera.p = vec2(3.18, -6.5);
                g.camera.yaw = 0.0;
                g.rule("shower('rain',{density:1.5,wind:[8,-5],lightning:1.4})", 0)?;
                Ok(())
            },
            &|_, _| Ok(()),
        )?;

        // 3. Rain under terrace pavilion silk roof.
        record_15s(
            "03_rain_under_roof",
            &|g| {
                g.rule("w.balcony=true;shower('rain',{density:1.3,wind:[4,-3]})", 0)?;
                g.camera.p = vec2(8.0, -12.0);
                g.camera.yaw = 0.0;
                Ok(())
            },
            &|_, _| Ok(()),
        )?;

        // 4. Snow on terrace (hushed world).
        record_15s(
            "04_snow_quiet",
            &|g| {
                g.camera.p = vec2(12.0, -12.0);
                g.rule("shower('snow',{density:1.4,wind:[3,-2]});w.snow=1", 0)?;
                for _ in 0..90 {
                    g.tick();
                }
                Ok(())
            },
            &|_, _| Ok(()),
        )?;

        // 5. Carpet fire (growing burn + crackle + roar, then wet soak hiss at t=10 s).
        record_15s(
            "05_carpet_fire",
            &|g| {
                g.camera.p = vec2(1.8, 0.5);
                g.camera.yaw = std::f32::consts::FRAC_PI_2;
                g.rule("ignite(0,0.5)", 0)?;
                for _ in 0..45 {
                    g.tick();
                }
                Ok(())
            },
            &|g, frame| {
                if frame == 600 {
                    g.rule("soak(0,0.5,2.5)", 0)?;
                }
                Ok(())
            },
        )?;

        // 6. Fountain walk-around (orbits fountain then freezes at t=11 s).
        record_15s(
            "06_fountain_orbit",
            &|g| {
                g.camera.yaw = 0.0;
                Ok(())
            },
            &|g, frame| {
                let f = g.hotel.fountains[0];
                let a = (frame as f32 / 900.0) * TAU * 1.25;
                g.camera.p = f + vec2(a.cos(), a.sin()) * 2.1;
                if frame == 660 {
                    g.mood.gravity = 0.0;
                }
                Ok(())
            },
        )?;

        // 7. River bank walk & turn (stands on real shoreline so 360° turn shifts L/R pan, then freezes at t=11 s).
        record_15s(
            "07_river_bank",
            &|g| {
                g.rule("landscape({current:1.8,waves:1.4});roam('shore')", 0)?;
                Ok(())
            },
            &|g, frame| {
                if let Some(e) = &mut g.excursion {
                    e.camera.yaw = (frame as f32 / 900.0) * TAU;
                }
                if frame == 660 {
                    g.mood.gravity = 0.0;
                }
                Ok(())
            },
        )?;

        // 8. Living ballroom (murmur, table clinks, passing gown, blast -> chandelier crystal, shock hush).
        record_15s(
            "08_room_life",
            &|g| {
                g.automatic = false;
                g.camera.p = vec2(-4.5, -3.4);
                g.camera.yaw = 0.0;
                for (i, p) in g.people.iter_mut().take(8).enumerate() {
                    p.pos = vec2(-6.4 + (i % 4) as f32 * 0.7, -4.8 + (i / 4) as f32 * 0.9);
                    p.reaction = None;
                }
                Ok(())
            },
            &|g, frame| {
                // Sweep Mira's bridal gown past within 1.1 m during t=3..6 s.
                if (180..360).contains(&frame) {
                    let u = (frame - 180) as f32 / 180.0;
                    g.people[0].pos = vec2(-4.5 + (u - 0.5) * 4.2, -2.5);
                    g.people[0].motion.gait = 0.9;
                    g.people[0].motion.travel += 0.05;
                } else {
                    g.people[0].pos = vec2(-8.0, -5.0);
                    g.people[0].motion.gait = 0.0;
                }
                // Shock the room at t=10 s so murmur drops quiet.
                if frame == 600 {
                    g.startle_at(xz(g.people[1].pos, 1.4), true);
                }
                Ok(())
            },
        )?;

        // 8b. Chandelier crystal shimmer stirred softly by wind draft (no rain).
        record_15s(
            "08b_chandelier_wind",
            &|g| {
                g.automatic = false;
                g.camera.p = vec2(0.0, -3.6);
                g.camera.yaw = 0.0;
                for p in &mut g.people {
                    p.pos = vec2(18.0, 0.0);
                }
                g.rule("shower('petals',{density:1.0,wind:[9,-5]})", 0)?;
                for _ in 0..10 {
                    g.tick();
                }
                Ok(())
            },
            &|_, _| Ok(()),
        )?;

        // 9. Water figure (`waterFigure('Mira')`: rises 0..5.4 s, stands & drips 5.4..10 s, collapses 10..15 s).
        record_15s(
            "09_water_figure",
            &|g| {
                g.camera.p = vec2(0.0, 2.0);
                g.camera.yaw = 0.0;
                g.rule("waterFigure('Mira')", 0)?;
                Ok(())
            },
            &|g, frame| {
                if frame == 600 {
                    g.rule("releaseWater()", 0)?;
                }
                Ok(())
            },
        )?;

        // 10. Slow-time dream storm (time_scale = 0.30).
        record_15s(
            "10_slow_time",
            &|g| {
                g.camera.p = vec2(12.0, -11.5);
                g.rule(
                    "timeScale(0.30);shower('rain',{density:1.5,wind:[7,-4],lightning:1.2})",
                    0,
                )?;
                Ok(())
            },
            &|_, _| Ok(()),
        )?;

        // 11. Pure rain on stone terrace (no lightning) for exact rain slope + 14 kHz bubble audit.
        record_15s(
            "11_rain_terrace_pure",
            &|g| {
                g.camera.p = vec2(12.0, -12.0);
                g.rule(
                    "shower('rain',{density:1.0,wind:[0.4,-0.2],lightning:0})",
                    0,
                )?;
                for _ in 0..30 {
                    g.tick();
                }
                Ok(())
            },
            &|_, _| Ok(()),
        )?;

        // 12. Pure isolated thunder (far & near strokes) for <200 Hz energy & 6-9 s roll audit.
        {
            let path = dir.join("12_thunder_isolated.wav");
            let _ = std::fs::remove_file(&path);
            let mut bus = WorldBus::new(48_000);
            let mut raw = Vec::<i16>::with_capacity(48_000 * 15 * 2);
            // Far roll at t=0.5 s (intensity 0.45), near crack+roll at t=8.5 s (intensity 1.25).
            for frame in 0..(48_000 * 15) {
                if frame == 24_000 {
                    bus.update(WorldMix {
                        thunder_serial: 1,
                        thunder_intensity: 0.45,
                        thunder_pan: -0.35,
                        indoor_muffle: 0.0,
                        ..Default::default()
                    });
                } else if frame == 48_000 * 8 + 24_000 {
                    bus.update(WorldMix {
                        thunder_serial: 2,
                        thunder_intensity: 1.25,
                        thunder_pan: 0.30,
                        indoor_muffle: 0.0,
                        ..Default::default()
                    });
                }
                let (s, _) = bus.sample(0.5, 1.0);
                raw.push((s.x.clamp(-1.0, 1.0) * 32767.0) as i16);
                raw.push((s.y.clamp(-1.0, 1.0) * 32767.0) as i16);
            }
            let bytes = (raw.len() * 2) as u32;
            let mut out = Vec::with_capacity(44 + bytes as usize);
            out.extend_from_slice(b"RIFF");
            out.extend_from_slice(&(36 + bytes).to_le_bytes());
            out.extend_from_slice(b"WAVEfmt \x10\0\0\0\x01\0\x02\0");
            out.extend_from_slice(&48_000_u32.to_le_bytes());
            out.extend_from_slice(&(4 * 48_000_u32).to_le_bytes());
            out.extend_from_slice(b"\x04\0\x10\0data");
            out.extend_from_slice(&bytes.to_le_bytes());
            for v in raw {
                out.extend_from_slice(&v.to_le_bytes());
            }
            std::fs::write(&path, out)?;
            eprintln!("Recorded {}", path.display());
        }

        // 13. Flooded valley water (exterior flood water turning 360°, then freezes at t=11 s).
        record_15s(
            "13_flood_water",
            &|g| {
                g.rule(
                    "landscape({water:28,forest:0,town:0,rocks:0,current:1.4,waves:1.6});roam(0,-55)",
                    0,
                )?;
                Ok(())
            },
            &|g, frame| {
                if let Some(e) = &mut g.excursion {
                    e.camera.yaw = (frame as f32 / 900.0) * TAU;
                }
                if frame == 660 {
                    g.mood.gravity = 0.0;
                }
                Ok(())
            },
        )?;

        Ok(())
    }
}
