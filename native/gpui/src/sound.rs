//! Diegetic spatial sound cues triggered from model-written JavaScript.
//! Emits bounded simulation events for spatial foley audio and lets nearby
//! hearing guests turn and notice from their own positions without panic,
//! forced movement, or unrelated alarms.
use crate::{
    data::{Edit, NAMES, xz},
    game::Game,
    navigation::Solid,
    perception::Changes,
    wardrobe::CAST,
};
use anyhow::{Result, ensure};
use glam::{Vec2, Vec3, Vec3Swizzles};
use serde::Deserialize;
use std::{
    ops::Range,
    sync::{Arc, Weak},
};

pub const MAX_SOUNDS_PER_RULE: usize = 4;
pub const MIN_RANGE: f32 = 0.5;
pub const MAX_RANGE: f32 = 24.0;
pub const MIN_VOLUME: f32 = 0.05;
pub const MAX_VOLUME: f32 = 1.0;
pub const MIN_PITCH: f32 = 0.5;
pub const MAX_PITCH: f32 = 2.0;
pub const MAX_COORD: f32 = 512.0;

const SOUND_LOG_CAP: usize = 16;
pub(crate) const WALL_TRANSMISSION: f32 = 0.22;
const WALL_MIN_TOP_Y: f32 = 1.35;
const WALL_TOUCH_TOL: f32 = 0.01;
// Tolerate contact rounding without stepping through a pane of glass.
const CONTACT_SLOP: f32 = 0.001;

fn default_range() -> f32 {
    8.0
}
fn default_volume() -> f32 {
    0.8
}
fn default_pitch() -> f32 {
    1.0
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SoundKind {
    Bell,
    Knock,
    Clatter,
    Rattle,
    Shutter,
    Click,
    Glass,
    Metal,
    Ceramic,
    Step,
    Scuff,
    Strike,
    Whoosh,
    Hiss,
}

impl SoundKind {
    pub(crate) fn receipt(self) -> &'static str {
        match self {
            Self::Bell => "A bell rings.",
            Self::Knock => "A knock echoes.",
            Self::Clatter => "A clatter rings out.",
            Self::Rattle => "Something rattles.",
            Self::Shutter => "A shutter clicks.",
            Self::Click => "A sharp click sounds.",
            Self::Glass => "Glass chimes.",
            Self::Metal => "Metal rings.",
            Self::Ceramic => "Ceramic clinks.",
            Self::Step => "A footstep sounds.",
            Self::Scuff => "A scuff scrapes the floor.",
            Self::Strike => "A sharp strike sounds.",
            Self::Whoosh => "A rush of air sounds.",
            Self::Hiss => "A hiss sounds.",
        }
    }

    pub(crate) fn observation(self) -> &'static str {
        match self {
            Self::Bell => "Heard a bell nearby.",
            Self::Knock => "Heard a knock nearby.",
            Self::Clatter => "Heard a clatter nearby.",
            Self::Rattle => "Heard a rattle nearby.",
            Self::Shutter => "Heard a shutter click nearby.",
            Self::Click => "Heard a sharp click nearby.",
            Self::Glass => "Heard glass chime nearby.",
            Self::Metal => "Heard metal ring nearby.",
            Self::Ceramic => "Heard ceramic clink nearby.",
            Self::Step => "Heard footsteps nearby.",
            Self::Scuff => "Heard a scuff nearby.",
            Self::Strike => "Heard a sharp strike nearby.",
            Self::Whoosh => "Heard a rush of air nearby.",
            Self::Hiss => "Heard a hiss nearby.",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SoundCue {
    pub kind: SoundKind,
    #[serde(default)]
    pub at: Option<[f32; 3]>,
    #[serde(default)]
    pub slot: Option<usize>,
    #[serde(default = "default_range")]
    pub range: f32,
    #[serde(default = "default_volume")]
    pub volume: f32,
    #[serde(default = "default_pitch")]
    pub pitch: f32,
}

impl SoundCue {
    pub fn check(&self, props_len: usize) -> Result<()> {
        ensure!(
            self.at
                .is_none_or(|p| p.iter().all(|c| c.is_finite() && c.abs() <= MAX_COORD)),
            "Keep sound coordinates finite and within ±512 m."
        );
        ensure!(
            self.slot.is_none_or(|s| s < props_len),
            "Invalid sound prop target."
        );
        ensure!(
            self.range.is_finite() && (MIN_RANGE..=MAX_RANGE).contains(&self.range),
            "Use a finite sound range from 0.5 to 24 metres."
        );
        ensure!(
            self.volume.is_finite() && (MIN_VOLUME..=MAX_VOLUME).contains(&self.volume),
            "Use a finite sound volume from 0.05 to 1."
        );
        ensure!(
            self.pitch.is_finite() && (MIN_PITCH..=MAX_PITCH).contains(&self.pitch),
            "Use a finite sound pitch from 0.5 to 2."
        );
        Ok(())
    }

    pub(crate) fn valid_params(self) -> bool {
        self.range.is_finite()
            && (MIN_RANGE..=MAX_RANGE).contains(&self.range)
            && self.volume.is_finite()
            && (MIN_VOLUME..=MAX_VOLUME).contains(&self.volume)
            && self.pitch.is_finite()
            && (MIN_PITCH..=MAX_PITCH).contains(&self.pitch)
    }

    pub(crate) fn effective_range(self) -> f32 {
        // At default volume 0.8, 0.4 + 0.75 * 0.8 = 1.0 so range matches metres directly.
        (self.range * (0.4 + 0.75 * self.volume).min(1.15)).clamp(MIN_RANGE, MAX_RANGE)
    }
}

pub(crate) fn validate_edits(edits: &[Edit]) -> Result<()> {
    let count = edits
        .iter()
        .filter(|e| matches!(e, Edit::Sound { .. }))
        .count();
    ensure!(
        count <= MAX_SOUNDS_PER_RULE,
        "Emit at most {MAX_SOUNDS_PER_RULE} sounds per edit."
    );
    Ok(())
}

#[derive(Clone, Debug)]
pub(crate) struct SoundEvent {
    pub(crate) serial: u64,
    pub(crate) time: f32,
    pub(crate) kind: SoundKind,
    pub(crate) at: Vec3,
    pub(crate) range: f32,
    pub(crate) volume: f32,
    pub(crate) pitch: f32,
    pub(crate) emitter: Option<Weak<()>>,
    pub(crate) detached: bool,
}

pub(crate) struct SoundLog {
    ring: [Option<SoundEvent>; SOUND_LOG_CAP],
    write: usize,
    len: usize,
    serial: u64,
}

impl Default for SoundLog {
    fn default() -> Self {
        Self {
            ring: [const { None }; SOUND_LOG_CAP],
            write: 0,
            len: 0,
            serial: 0,
        }
    }
}

impl SoundLog {
    pub(crate) fn push(
        &mut self,
        time: f32,
        cue: SoundCue,
        at: Vec3,
        emitter: Option<Weak<()>>,
        detached: bool,
    ) -> Option<&SoundEvent> {
        if !time.is_finite() || !at.is_finite() || !cue.valid_params() {
            return None;
        }
        self.serial = self.serial.wrapping_add(1);
        let idx = self.write;
        self.ring[idx] = Some(SoundEvent {
            serial: self.serial,
            time,
            kind: cue.kind,
            at,
            range: cue.range,
            volume: cue.volume,
            pitch: cue.pitch,
            emitter,
            detached,
        });
        self.write = (self.write + 1) % SOUND_LOG_CAP;
        self.len = (self.len + 1).min(SOUND_LOG_CAP);
        self.ring[idx].as_ref()
    }

    pub(crate) fn serial(&self) -> u64 {
        self.serial
    }

    pub(crate) fn since(&self, cursor: u64) -> impl Iterator<Item = &SoundEvent> {
        let unread = self.serial.wrapping_sub(cursor);
        let count = if unread == 0 || unread > u64::MAX / 2 || self.len == 0 {
            0
        } else {
            unread.min(self.len as u64) as usize
        };
        let start = (self.write + SOUND_LOG_CAP - count) % SOUND_LOG_CAP;
        (0..count).filter_map(move |i| self.ring[(start + i) % SOUND_LOG_CAP].as_ref())
    }
}

#[derive(Clone, Debug)]
enum SkipSolids {
    None,
    HotelRange(Range<usize>),
    Stand(Solid),
}

#[derive(Clone, Copy)]
struct BarrierHit {
    lo: f32,
    hi: f32,
    owner: Option<usize>,
}

impl BarrierHit {
    fn touches(self, other: Self) -> bool {
        self.lo <= other.hi + WALL_TOUCH_TOL && other.lo <= self.hi + WALL_TOUCH_TOL
    }

    fn connected(self, other: Self) -> bool {
        self.touches(other) || (self.owner.is_some() && self.owner == other.owner)
    }
}

/// Two barriers silence a cue. Flood from one hit through touching pieces or
/// parts of the same prop. The front of the slice is the work queue, so this
/// needs no extra allocation and also handles unsorted wall sections.
fn barrier_count(hits: &mut [BarrierHit]) -> usize {
    if hits.is_empty() {
        return 0;
    }
    let mut end = 1;
    let mut i = 0;
    while i < end && end < hits.len() {
        let frontier = end;
        for j in frontier..hits.len() {
            if hits[i].connected(hits[j]) {
                hits.swap(end, j);
                end += 1;
            }
        }
        i += 1;
    }
    if end == hits.len() { 1 } else { 2 }
}

impl Game {
    pub(crate) fn sound_serial(&self) -> u64 {
        self.sounds.serial()
    }

    pub(crate) fn sounds_since(&self, cursor: u64) -> impl Iterator<Item = &SoundEvent> {
        self.sounds.since(cursor)
    }

    fn resolve_emitter(&self, emitter: Option<&Weak<()>>) -> (Option<usize>, SkipSolids) {
        let Some(target) = emitter.and_then(Weak::upgrade) else {
            return (None, SkipSolids::None);
        };
        let Some(slot) = self
            .mood
            .props
            .iter()
            .position(|p| Arc::ptr_eq(&p.instance, &target))
        else {
            return (None, SkipSolids::None);
        };
        if self.hotel.prop_solids.len() == self.mood.props.len()
            && let Some(range) = self.hotel.prop_solids.get(slot).filter(|r| {
                !r.is_empty() && r.end <= self.hotel.solids.len() && r.end <= self.nav.solids.len()
            })
        {
            return (Some(slot), SkipSolids::HotelRange(range.clone()));
        }
        if let Some(stand) = self
            .world
            .stands
            .iter()
            .find(|s| s.upright && Arc::ptr_eq(&s.prop.instance, &target))
        {
            return (
                Some(slot),
                SkipSolids::Stand(crate::dynamics::Stand::solid(stand.prop.at())),
            );
        }
        (Some(slot), SkipSolids::None)
    }

    fn skip_emitter_solid(&self, skip: &SkipSolids, idx: usize, solid: Solid) -> bool {
        match skip {
            SkipSolids::None => false,
            SkipSolids::HotelRange(range) => {
                range.contains(&idx)
                    && self
                        .hotel
                        .solids
                        .get(idx)
                        .is_some_and(|hs| solid.same_bits(*hs))
            }
            SkipSolids::Stand(expected) => {
                idx >= self.hotel.solids.len() && solid.same_bits(*expected)
            }
        }
    }

    fn solid_prop_owner(&self, idx: usize, solid: Solid) -> Option<usize> {
        if self.hotel.prop_solids.len() != self.mood.props.len() {
            return None;
        }
        let first = self.hotel.prop_solids.first()?.start;
        if idx < first {
            return None;
        }
        let hs = self.hotel.solids.get(idx)?;
        if !solid.same_bits(*hs) {
            return None;
        }
        let slot = self.hotel.prop_solids.partition_point(|r| r.end <= idx);
        self.hotel
            .prop_solids
            .get(slot)
            .is_some_and(|r| r.contains(&idx))
            .then_some(slot)
    }

    fn prop_sound_origin(&self, slot: usize) -> Option<Vec3> {
        let prop = self.mood.props.get(slot)?;
        if self.hotel.prop_solids.len() == self.mood.props.len()
            && let Some(range) = self.hotel.prop_solids.get(slot).filter(|r| !r.is_empty())
            && let Some(solids) = self.hotel.solids.get(range.clone())
        {
            let mut lo = Vec3::splat(f32::INFINITY);
            let mut hi = Vec3::splat(f32::NEG_INFINITY);
            for s in solids {
                let half = s.size * 0.5;
                lo = lo.min(s.center - half);
                hi = hi.max(s.center + half);
            }
            let center = (lo + hi) * 0.5;
            if center.is_finite() {
                return Some(center);
            }
        }
        if let Some(center) = self.world.location(prop)
            && center.is_finite()
        {
            return Some(center);
        }
        if let Some(stand) = self
            .world
            .stands
            .iter()
            .find(|s| Arc::ptr_eq(&s.prop.instance, &prop.instance))
        {
            let center = if stand.upright {
                crate::dynamics::Stand::solid(stand.prop.at()).center
            } else {
                let half_h = crate::dynamics::Stand::solid(Vec2::ZERO).center.y;
                stand.pose.transform_point3(Vec3::Y * half_h)
            };
            if center.is_finite() {
                return Some(center);
            }
        }
        let fallback = xz(prop.at(), prop.finish.lift.unwrap_or(0.));
        fallback.is_finite().then_some(fallback)
    }

    pub(crate) fn emit_sound(&mut self, cue: SoundCue, facts: &mut Changes) {
        if !self.time().is_finite() || !cue.valid_params() {
            return;
        }
        let (origin, emitter) = if let Some(slot) = cue.slot {
            let Some(origin) = self.prop_sound_origin(slot) else {
                return;
            };
            let emitter = self
                .mood
                .props
                .get(slot)
                .map(|p| Arc::downgrade(&p.instance));
            (origin, emitter)
        } else {
            let origin = cue.at.map_or_else(
                || {
                    let eye = self.viewpoint();
                    xz(eye.p, eye.eye)
                },
                Vec3::from_array,
            );
            (origin, None)
        };
        if !origin.is_finite() {
            return;
        }
        let detached = self.excursion.as_ref().is_some_and(|e| e.detached());
        self.sounds
            .push(self.time(), cue, origin, emitter.clone(), detached);
        // Keep the receipt private and Impact::Ordinary so visual sees()
        // neither overrides acoustic range nor raises an unrelated alarm.
        facts.private(cue.kind.receipt().to_owned());
        if self.flame_origin().is_none() && !detached {
            self.hear_sound(origin, cue, emitter.as_ref());
        }
    }

    /// Shared acoustic transmission for scripted `sound(...)` cues to both
    /// the listener and guests: ignores floor covers/rugs/low furniture,
    /// checks nav portals and far-face wall entry, de-duplicates touching
    /// solids and same-prop solids into single barriers, cuts off past 2 walls,
    /// avoids self-occlusion on emitting props (including mounted moving parts),
    /// and defers `fleet` raycasting until fewer than 2 walls already block.
    pub(crate) fn sound_transmission(
        &self,
        ear: Vec3,
        origin: Vec3,
        emitter: Option<&Weak<()>>,
        detached: bool,
    ) -> f32 {
        if detached || self.excursion.as_ref().is_some_and(|e| e.detached()) {
            return 1.;
        }
        let dist = ear.distance(origin);
        if !dist.is_finite() || dist <= 1e-4 {
            return 1.;
        }
        let (emitter_slot, skip) = self.resolve_emitter(emitter);
        let probe = origin + (ear - origin) * (CONTACT_SLOP / dist).min(0.5);
        let mut walls = usize::from(!self.nav.direct(ear, probe));
        let lo = ear.min(origin) - Vec3::splat(1e-4);
        let hi = ear.max(origin) + Vec3::splat(1e-4);
        let mut hits = Vec::new();
        for (idx, s) in self.nav.solids.iter().enumerate() {
            if self.skip_emitter_solid(&skip, idx, *s) {
                continue;
            }
            let half = s.size * 0.5;
            if s.center.y + half.y <= WALL_MIN_TOP_Y || s.size.y <= Solid::FLOOR_COVER {
                continue;
            }
            if !(lo.cmple(s.center + half).all() && hi.cmpge(s.center - half).all()) {
                continue;
            }
            if s.crosses(ear, ear) {
                continue;
            }
            let Some((t_lo, t_hi)) = s.hit_interval(ear, origin) else {
                continue;
            };
            // A contact point on the near face can round just outside the
            // box. Test entry depth with the same segment as the raycast.
            let entry_depth = dist * (1. - t_lo);
            let inside = (origin - s.center)
                .abs()
                .cmple(half + Vec3::splat(1e-4))
                .all();
            if inside && entry_depth <= CONTACT_SLOP {
                continue;
            }
            if walls >= 1 {
                return 0.;
            }
            hits.push(BarrierHit {
                lo: t_lo * dist,
                hi: t_hi * dist,
                owner: self.solid_prop_owner(idx, *s),
            });
        }
        walls += barrier_count(&mut hits);
        if walls >= 2 {
            return 0.;
        }
        if !self
            .fleet
            .clear_acoustic_ray(ear, probe, emitter_slot, WALL_MIN_TOP_Y)
        {
            walls += 1;
        }
        match walls {
            0 => 1.,
            1 => WALL_TRANSMISSION,
            _ => 0.,
        }
    }

    fn hear_sound(&mut self, origin: Vec3, cue: SoundCue, emitter: Option<&Weak<()>>) {
        let now = self.time();
        let clear_range = cue.effective_range();
        let target_xz = origin.xz();
        for i in 0..CAST {
            let p = &self.people[i];
            if !self.alive(i)
                || p.frozen()
                || p.burning()
                || p.collapse > 0.
                || self.director.owns(i)
                || self.set.working(i)
                || p.hunter.is_some()
                || self.at_chat(i)
                || p.notice.startled(now).is_some()
                || p.reaction
                    .is_some_and(|r| r.loud || r.witnessed || r.fleeing || r.guard > 0.)
            {
                continue;
            }
            let ear = p.sight_point(1.56);
            let distance = ear.distance(origin);
            if distance > clear_range {
                continue;
            }
            let transmission = self.sound_transmission(ear, origin, emitter, false);
            if transmission <= 0. || distance > clear_range * transmission {
                continue;
            }
            let hold = 2.6 + crate::geometry::hash(i + self.step_no as usize) * 1.1;
            let until = now + hold;
            let a = &mut self.people[i];
            if target_xz.distance_squared(a.pos) > 0.04 {
                a.notice.glance = Some(target_xz);
                a.notice.glance_until = a.notice.glance_until.max(until);
                if a.route.is_empty()
                    && a.follow.is_none()
                    && a.errand.is_none()
                    && now >= a.directed
                    && a.next < a.notice.glance_until
                {
                    a.next = a.notice.glance_until;
                }
            }
            if i < NAMES.len() {
                a.observation = Some(cue.kind.observation().to_owned());
                a.notice.observed_at = now;
            }
        }
    }
}
