//! Spatial diegetic foley playback for scripted `sound(...)` cues.
//! Reuses only existing short PCM and baked foley clips (never music or loops),
//! bounds concurrent and per-tick voices so Mixer::playing cannot be flooded,
//! and never replays stale events across entry or pause.
use super::{
    BELL, CLATTER, Clip, Game, Mix, RATE, SCUFF, SHUTTER, STEPS, impacts, spatial_sound, tools,
};
use crate::{
    dynamics::loose::AcousticMaterial,
    sound::{MAX_PITCH, MAX_RANGE, MAX_VOLUME, MIN_PITCH, MIN_RANGE, MIN_VOLUME, SoundKind},
};
use glam::{Vec2, Vec3};

const MAX_CUES_PER_TICK: usize = 4;
const MAX_ACTIVE_CUES: usize = 6;
const MAX_LONG_SAME_KIND: usize = 2;
const MAX_SHORT_SAME_KIND: usize = 3;
const LONG_CLIP_SECONDS: f32 = 1.0;
const STAMP_SLOTS: usize = 16;
const MIN_COOLDOWN: f32 = 0.08;
const MAX_COOLDOWN: f32 = 0.25;
const SAME_SPOT_SQ: f32 = 2.25;
const MIN_AUDIBLE_GAIN: f32 = 0.008;

fn clip_and_level(kind: SoundKind, serial: u64) -> (Clip, f32) {
    let variant = serial as usize;
    match kind {
        SoundKind::Bell => (BELL, 0.42),
        SoundKind::Knock => (impacts::clip_for(AcousticMaterial::Wood, variant), 0.44),
        SoundKind::Clatter => (CLATTER, 0.46),
        SoundKind::Rattle => (tools::rattle(), 0.46),
        SoundKind::Shutter => (SHUTTER, 0.46),
        SoundKind::Click => (&SHUTTER[..SHUTTER.len().min(1610)], 0.30),
        SoundKind::Glass => (impacts::clip_for(AcousticMaterial::Glass, variant), 0.40),
        SoundKind::Metal => (impacts::clip_for(AcousticMaterial::Metal, variant), 0.42),
        SoundKind::Ceramic => (impacts::clip_for(AcousticMaterial::Ceramic, variant), 0.38),
        SoundKind::Step => (STEPS[variant % STEPS.len()], 0.32),
        SoundKind::Scuff => (SCUFF, 0.36),
        SoundKind::Strike => (tools::impact(), 0.44),
        SoundKind::Whoosh => (tools::air(), 0.42),
        SoundKind::Hiss => (tools::spray(), 0.36),
    }
}

fn clip_duration(clip: Clip, speed: f64) -> f32 {
    let samples = (clip.len() / 2) as f32;
    let rate = RATE as f32 * speed.max(MIN_PITCH as f64) as f32;
    samples / rate
}

fn repeat_cooldown(duration: f32) -> f32 {
    (duration * 0.25).clamp(MIN_COOLDOWN, MAX_COOLDOWN)
}

#[derive(Clone, Copy)]
struct Stamp {
    used: bool,
    kind: SoundKind,
    at: Vec3,
    time: f32,
}

impl Default for Stamp {
    fn default() -> Self {
        Self {
            used: false,
            kind: SoundKind::Bell,
            at: Vec3::ZERO,
            time: -1.,
        }
    }
}

#[derive(Clone, Copy)]
struct Active {
    used: bool,
    kind: SoundKind,
    started: f32,
    ends: f32,
}

impl Default for Active {
    fn default() -> Self {
        Self {
            used: false,
            kind: SoundKind::Bell,
            started: -1.,
            ends: -1.,
        }
    }
}

#[derive(Clone, Copy)]
struct Picked {
    clip: Clip,
    gain: Vec2,
    speed: f64,
    duration: f32,
    strength: f32,
    kind: SoundKind,
    at: Vec3,
}

#[derive(Clone, Copy, Default)]
pub(super) struct Cues {
    serial: u64,
    ready: bool,
    stamps: [Stamp; STAMP_SLOTS],
    next_stamp: usize,
    active: [Active; MAX_ACTIVE_CUES],
}

impl Cues {
    pub(super) fn reset(&mut self) {
        self.ready = false;
    }

    fn sync(&mut self, serial: u64) {
        self.serial = serial;
        self.ready = true;
        self.stamps = [Stamp::default(); STAMP_SLOTS];
        self.next_stamp = 0;
        self.active = [Active::default(); MAX_ACTIVE_CUES];
    }

    fn expire(&mut self, now: f32) {
        for slot in &mut self.active {
            if slot.used && (now >= slot.ends || now < slot.started) {
                slot.used = false;
            }
        }
    }

    fn active_total(&self) -> usize {
        self.active.iter().filter(|a| a.used).count()
    }

    fn active_of(&self, kind: SoundKind) -> usize {
        self.active
            .iter()
            .filter(|a| a.used && a.kind == kind)
            .count()
    }

    fn record_active(&mut self, kind: SoundKind, started: f32, ends: f32) {
        if let Some(slot) = self.active.iter_mut().find(|a| !a.used) {
            *slot = Active {
                used: true,
                kind,
                started,
                ends,
            };
        }
    }

    fn blocked(&self, kind: SoundKind, at: Vec3, now: f32, cooldown: f32) -> bool {
        self.stamps.iter().any(|s| {
            s.used
                && s.kind == kind
                && now >= s.time
                && now - s.time < cooldown
                && s.at.distance_squared(at) < SAME_SPOT_SQ
        })
    }

    fn stamp(&mut self, kind: SoundKind, at: Vec3, now: f32) {
        if let Some(slot) = self
            .stamps
            .iter_mut()
            .find(|s| s.used && s.kind == kind && s.at.distance_squared(at) < SAME_SPOT_SQ)
        {
            slot.at = at;
            slot.time = now;
            return;
        }
        self.stamps[self.next_stamp] = Stamp {
            used: true,
            kind,
            at,
            time: now,
        };
        self.next_stamp = (self.next_stamp + 1) % STAMP_SLOTS;
    }

    pub(super) fn hear(&mut self, g: &Game, mix: &mut Mix, entering: bool) {
        let current = g.sound_serial();
        if entering || !self.ready {
            self.sync(current);
            return;
        }
        let now = g.time();
        if !now.is_finite() {
            return;
        }
        self.expire(now);
        if current == self.serial {
            return;
        }
        if current.wrapping_sub(self.serial) > u64::MAX / 2 {
            self.sync(current);
            return;
        }
        let cursor = self.serial;
        self.serial = current;

        let budget = MAX_ACTIVE_CUES
            .saturating_sub(self.active_total())
            .min(MAX_CUES_PER_TICK);
        if budget == 0 {
            return;
        }

        let listener_detached = g.excursion.as_ref().is_some_and(|e| e.detached());
        let mut picked: [Option<Picked>; MAX_CUES_PER_TICK] = [None; MAX_CUES_PER_TICK];
        let mut count = 0_usize;

        for event in g.sounds_since(cursor) {
            if event.detached != listener_detached
                || !event.time.is_finite()
                || !event.at.is_finite()
                || !event.range.is_finite()
                || !(MIN_RANGE..=MAX_RANGE).contains(&event.range)
                || !event.volume.is_finite()
                || !(MIN_VOLUME..=MAX_VOLUME).contains(&event.volume)
                || !event.pitch.is_finite()
                || !(MIN_PITCH..=MAX_PITCH).contains(&event.pitch)
            {
                continue;
            }
            let (clip, base_level) = clip_and_level(event.kind, event.serial);
            let speed = (event.pitch as f64).clamp(MIN_PITCH as f64, MAX_PITCH as f64);
            let duration = clip_duration(clip, speed);
            if !duration.is_finite() || duration <= 0. {
                continue;
            }
            if self.blocked(event.kind, event.at, now, repeat_cooldown(duration)) {
                continue;
            }
            let kind_limit = if duration >= LONG_CLIP_SECONDS {
                MAX_LONG_SAME_KIND
            } else {
                MAX_SHORT_SAME_KIND
            };
            let remaining_kind = kind_limit.saturating_sub(self.active_of(event.kind));
            if remaining_kind == 0 {
                continue;
            }
            let level = (base_level * event.volume).clamp(0., 0.55);
            let gain = spatial_sound(g, event, level);
            let strength = gain.length_squared();
            if !gain.is_finite() || gain.max_element() < MIN_AUDIBLE_GAIN || !strength.is_finite() {
                continue;
            }
            let cand = Picked {
                clip,
                gain,
                speed,
                duration,
                strength,
                kind: event.kind,
                at: event.at,
            };

            if let Some(existing) = picked[..count].iter_mut().find(|slot| {
                slot.is_some_and(|p| {
                    p.kind == cand.kind && p.at.distance_squared(cand.at) < SAME_SPOT_SQ
                })
            }) {
                if cand.strength > existing.unwrap().strength {
                    *existing = Some(cand);
                }
                continue;
            }

            let picked_same_kind = picked[..count]
                .iter()
                .flatten()
                .filter(|p| p.kind == cand.kind)
                .count();
            if picked_same_kind >= remaining_kind {
                if let Some(weakest) = picked[..count]
                    .iter_mut()
                    .filter(|slot| slot.is_some_and(|p| p.kind == cand.kind))
                    .min_by(|a, b| a.unwrap().strength.total_cmp(&b.unwrap().strength))
                    && cand.strength > weakest.unwrap().strength
                {
                    *weakest = Some(cand);
                }
                continue;
            }

            if count < budget {
                picked[count] = Some(cand);
                count += 1;
            } else if let Some(slot) = picked[..count]
                .iter_mut()
                .min_by(|a, b| a.unwrap().strength.total_cmp(&b.unwrap().strength))
                && cand.strength > slot.unwrap().strength
            {
                *slot = Some(cand);
            }
        }

        for entry in picked[..count].iter().flatten() {
            self.stamp(entry.kind, entry.at, now);
            self.record_active(entry.kind, now, now + entry.duration);
            mix.emit(entry.clip, entry.gain, entry.speed);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{
        BELL, CLATTER, Game, Listener, Mixer, SCUFF, SHUTTER, impacts, spatial, tools,
    };
    use crate::{
        data::xz, dynamics::loose::AcousticMaterial, navigation::Solid, sound::WALL_TRANSMISSION,
    };
    use glam::{Vec2, Vec3, vec2, vec3};

    #[test]
    fn bell_cue_pans_occludes_pitches_and_renders_audible_samples() {
        let mut g = Game::new(613998).unwrap();
        g.start();
        g.camera.p = Vec2::ZERO;
        g.camera.yaw = 0.;
        g.nav.solids.clear();
        let mut ear = Listener::default();
        assert!(ear.hear(&g).effects.iter().all(|v| v.clip.is_empty()));

        // Right of listener, pitched up.
        g.rule(
            "sound('bell',{at:[2.5,1.5,-2],range:8,volume:.8,pitch:1.25})",
            0,
        )
        .unwrap();
        let mix = ear.hear(&g);
        let bell = mix
            .effects
            .iter()
            .find(|v| v.clip == BELL)
            .expect("bell clip emitted");
        assert!(bell.gain.y > bell.gain.x, "right pan: {:?}", bell.gain);
        assert!((bell.speed - 1.25).abs() < 1e-6);
        assert!(
            ear.hear(&g).effects.iter().all(|v| v.clip != BELL),
            "must emit once"
        );

        // Render 200 ms through mixer (bell.pcm attacks after a ~25 ms lead-in).
        let mut mixer = Mixer::new(48000);
        mixer.master = 1.;
        mixer.update(mix);
        let mut out = vec![0_f32; 2 * 9600];
        mixer.render(&mut out, 2, true);
        let peak = out.iter().map(|s| s.abs()).fold(0_f32, f32::max);
        assert!(peak > 0.1, "bell audio should render audibly, peak={peak}");

        // Place a wall between player and sound source -> strong attenuation.
        g.nav.solids.push(Solid::base(0., -1.5, 6., 3., 0.3));
        g.rule("sound('bell',{at:[0,1.5,-3],range:8,volume:.8})", 0)
            .unwrap();
        let occluded = ear
            .hear(&g)
            .effects
            .into_iter()
            .find(|v| v.clip == BELL)
            .expect("occluded bell still emitted at reduced gain");
        // Same-spot / nearby rapid repeat within cooldown & 1.5 m dedup is throttled.
        g.rule("sound('bell',{at:[0.8,1.5,-3],range:8,volume:.8})", 0)
            .unwrap();
        assert!(
            ear.hear(&g).effects.iter().all(|v| v.clip != BELL),
            "nearby spam within cooldown should be throttled"
        );
        // Once prior bell finishes, clear bell rings at full gain.
        g.advance(2.6);
        g.nav.solids.clear();
        g.rule("sound('bell',{at:[0,1.5,-3],range:8,volume:.8})", 0)
            .unwrap();
        let clear = ear
            .hear(&g)
            .effects
            .into_iter()
            .find(|v| v.clip == BELL)
            .expect("clear bell emitted");
        assert!(
            occluded.gain.length() < clear.gain.length() * 0.35,
            "wall should muffle audio: occluded={:?} clear={:?}",
            occluded.gain,
            clear.gain
        );
    }

    #[test]
    fn handbell_and_swing_sound_suppress_generic_fallback_audio() {
        let mut g = Game::new(613998).unwrap();
        g.start();
        g.rule(
            r#"wield("Silver bell",[rod("metal",[[0,0,0],[0,.14,0]],.016)],"sound('bell')")"#,
            0,
        )
        .unwrap();
        let mut ear = Listener::default();
        ear.hear(&g);
        g.use_equipment();
        let mix = ear.hear(&g);
        assert!(mix.effects.iter().any(|v| v.clip == BELL));
        assert!(
            !mix.effects
                .iter()
                .any(|v| v.clip == &SHUTTER[..SHUTTER.len().min(1610)]),
            "custom bell sound should suppress fallback shutter click"
        );
        // Fresh listener (re-entry) must not replay the prior ring.
        let fresh = Listener::default().hear(&g);
        assert!(fresh.effects.iter().all(|v| v.clip != BELL));

        // swing() with sound() must NOT stack generic hammer impact on top.
        g.camera.p = Vec2::ZERO;
        g.camera.yaw = 0.;
        g.camera.pitch = 0.;
        g.cut_camera();
        g.rule(
            r#"wield('Chime mallet',[
                spindle([0,0,0.1],[0,0,-0.69],[['wood',0,1,0.021]]),
                spindle([-0.12,0,-0.69],[0.12,0,-0.69],[['brass',0,1,0.045]])
            ],swing('chop',"if(hit.contact)sound('glass',{at:hit})"),{length:0.96,grip:[0,0,0.04],muzzle:[0,0,-0.69]})"#,
            0,
        )
        .unwrap();
        g.nav.solids.push(Solid::base(0., -0.9, 2., 3., 0.2));
        ear.hear(&g);
        g.use_equipment();
        let mut heard_glass = false;
        let mut heard_hammer = false;
        let glass0 = impacts::clip_for(AcousticMaterial::Glass, 0);
        let glass1 = impacts::clip_for(AcousticMaterial::Glass, 1);
        for _ in 0..12 {
            g.cycle_equipment();
            let m = ear.hear(&g);
            if m.effects
                .iter()
                .any(|v| v.clip == glass0 || v.clip == glass1)
            {
                heard_glass = true;
            }
            if m.effects.iter().any(|v| v.clip == tools::impact()) {
                heard_hammer = true;
            }
        }
        assert!(g.equipment.struck, "swing should still record contact");
        assert!(heard_glass, "swing sound('glass') must play");
        assert!(
            !heard_hammer,
            "swing() script emitting sound() must not play generic hammer impact on top"
        );

        // swing() without sound() keeps the normal hammer impact.
        g.rule(
            r#"wield('Plain mallet',[
                spindle([0,0,0.1],[0,0,-0.69],[['wood',0,1,0.021]]),
                spindle([-0.12,0,-0.69],[0.12,0,-0.69],[['brass',0,1,0.045]])
            ],swing('chop',"if(hit.contact)w.dark=!w.dark"),{length:0.96,grip:[0,0,0.04],muzzle:[0,0,-0.69]})"#,
            0,
        )
        .unwrap();
        ear.hear(&g);
        g.use_equipment();
        let mut plain_hammer = false;
        for _ in 0..12 {
            g.cycle_equipment();
            if ear
                .hear(&g)
                .effects
                .iter()
                .any(|v| v.clip == tools::impact())
            {
                plain_hammer = true;
            }
        }
        assert!(
            plain_hammer,
            "swing() without sound() should still emit generic impact"
        );
    }

    #[test]
    fn emitting_tall_mechanism_and_furniture_exclude_own_solids_in_audio() {
        let mut g = Game::new(613998).unwrap();
        g.start();
        g.camera.p = glam::vec2(0., 2.2);
        g.camera.yaw = 0.;
        g.camera.pitch = 0.;
        g.cut_camera();

        let mut ear = Listener::default();
        ear.hear(&g);

        // Tall multi-solid mechanism and a furniture chair in the clear central aisle.
        g.rule(
            r#"const t = craft("Tall bell", -0.7, 0, [
                box("wood", [0, 1.0, 0], [0.8, 2.0, 0.8]),
                oval("metal", [0, 2.05, 0], [0.18, 0.12, 0.18])
            ]);
            const c = create("chair", 0.7, 0);
            sound('bell', {at: t, range: 8, volume: 0.8});
            sound('knock', {at: c, range: 8, volume: 0.8})"#,
            0,
        )
        .unwrap();
        let events: Vec<_> = g.sounds_since(0).collect();
        assert_eq!(events.len(), 2);
        assert!(
            events[0].at.y > 0.9,
            "tall mechanism should emit from bounds center, got y={}",
            events[0].at.y
        );
        assert!(
            events[1].at.y > 0.3,
            "chair furniture should emit from bounds center, got y={}",
            events[1].at.y
        );
        assert!(events[0].emitter.is_some() && events[1].emitter.is_some());

        let mix = ear.hear(&g);
        let bell = mix
            .effects
            .iter()
            .find(|v| v.clip == BELL)
            .expect("tall bell heard");
        let knock = mix
            .effects
            .iter()
            .find(|v| {
                v.clip == impacts::clip_for(AcousticMaterial::Wood, 0)
                    || v.clip == impacts::clip_for(AcousticMaterial::Wood, 1)
            })
            .expect("chair knock heard");

        // Compare against unoccluded reference gains at those exact centers.
        let mut clear = Game::new(613998).unwrap();
        clear.start();
        clear.camera.p = g.camera.p;
        clear.camera.yaw = g.camera.yaw;
        clear.nav.solids.clear();
        let mut clear_ear = Listener::default();
        clear_ear.hear(&clear);
        clear
            .rule(
                &format!(
                    "sound('bell',{{at:[{},{},{}],range:8,volume:.8}});sound('knock',{{at:[{},{},{}],range:8,volume:.8}})",
                    events[0].at.x,
                    events[0].at.y,
                    events[0].at.z,
                    events[1].at.x,
                    events[1].at.y,
                    events[1].at.z
                ),
                0,
            )
            .unwrap();
        let ref_mix = clear_ear.hear(&clear);
        let ref_bell = ref_mix.effects.iter().find(|v| v.clip == BELL).unwrap();
        let ref_knock = ref_mix
            .effects
            .iter()
            .find(|v| {
                v.clip == impacts::clip_for(AcousticMaterial::Wood, 0)
                    || v.clip == impacts::clip_for(AcousticMaterial::Wood, 1)
            })
            .unwrap();
        assert!(
            (bell.gain.length() - ref_bell.gain.length()).abs() < 1e-4,
            "tall mechanism must not self-occlude: got {:?} vs clear {:?}",
            bell.gain,
            ref_bell.gain
        );
        assert!(
            (knock.gain.length() - ref_knock.gain.length()).abs() < 1e-4,
            "furniture chair must not self-occlude: got {:?} vs clear {:?}",
            knock.gain,
            ref_knock.gain
        );

        // A real wall placed between listener and tall mechanism still occludes it.
        g.nav.solids.push(Solid::base(0., 1.1, 4., 3., 0.3));
        let mut wall_ear = Listener::default();
        wall_ear.hear(&g);
        g.rule(
            r#"sound('bell', {at: nearestProp("Tall bell", -0.7, 0), range: 8, volume: 0.8})"#,
            0,
        )
        .unwrap();
        let muffled = wall_ear
            .hear(&g)
            .effects
            .into_iter()
            .find(|v| v.clip == BELL)
            .expect("muffled bell still emitted");
        assert!(
            muffled.gain.length() < ref_bell.gain.length() * 0.35,
            "separate wall should still muffle tall mechanism: {:?} vs {:?}",
            muffled.gain,
            ref_bell.gain
        );
    }

    #[test]
    fn long_sound_flood_and_silence_never_overload_mixer_or_replay_stale() {
        let mut g = Game::new(613998).unwrap();
        g.start();
        g.nav.solids.clear();
        g.camera.p = Vec2::ZERO;
        let mut ear = Listener::default();
        let mut mixer = Mixer::new(48000);
        mixer.master = 1.;
        ear.hear(&g);

        // Two rules in the same tick emit 8 distinct sounds; cap keeps at most 4.
        g.rule(
            "sound('bell',{at:[1,1.5,0]});sound('knock',{at:[-1,1.5,0]});sound('clatter',{at:[0,1.5,-1]});sound('shutter',{at:[0,1.5,1]})",
            0,
        )
        .unwrap();
        g.rule(
            "sound('glass',{at:[2,1.5,0]});sound('metal',{at:[-2,1.5,0]});sound('ceramic',{at:[0,1.5,-2]});sound('hiss',{at:[0,1.5,2]})",
            0,
        )
        .unwrap();
        let mix = ear.hear(&g);
        let emitted = mix.effects.iter().filter(|v| !v.clip.is_empty()).count();
        assert_eq!(emitted, 4, "bounded to 4 cues per tick");

        // Flood slow-pitched long sounds across 16 spaced ticks (~0.8 s): active cap
        // must prevent overflowing Mixer::playing (24 slots).
        let mut ear_flood = Listener::default();
        ear_flood.hear(&g);
        for step in 0..16 {
            let x = (step % 4) as f32 * 3.0 - 4.5;
            let z = (step / 4) as f32 * 3.0 - 4.5;
            g.rule(
                &format!(
                    "sound('bell',{{at:[{x},1.5,{z}],range:20,pitch:.5}});\
                     sound('clatter',{{at:[{},1.5,{z}],range:20,pitch:.5}});\
                     sound('scuff',{{at:[{x},1.5,{}],range:20,pitch:.5}});\
                     sound('shutter',{{at:[{},1.5,{}],range:20,pitch:.5}})",
                    x + 2.0,
                    z + 2.0,
                    x - 2.0,
                    z - 2.0
                ),
                0,
            )
            .unwrap();
            let m = ear_flood.hear(&g);
            mixer.update(m);
            g.advance(0.05);
        }
        let cue_voices = mixer
            .playing
            .iter()
            .filter(|v| v.clip == BELL || v.clip == CLATTER || v.clip == SCUFF || v.clip == SHUTTER)
            .count();
        let bells = mixer.playing.iter().filter(|v| v.clip == BELL).count();
        assert!(
            (4..=super::MAX_ACTIVE_CUES).contains(&cue_voices),
            "long-sound flood must stay within active cue budget ({}), cue_voices={cue_voices}",
            super::MAX_ACTIVE_CUES
        );
        assert!(
            bells <= super::MAX_LONG_SAME_KIND,
            "concurrent long bells capped at {}, got {bells}",
            super::MAX_LONG_SAME_KIND
        );

        // Silence / pause reset must drop queued cues on resume.
        g.rule("sound('clatter')", 0).unwrap();
        ear.cues.reset();
        let resumed = ear.hear(&g);
        assert!(resumed.effects.iter().all(|v| v.clip != CLATTER));

        // Layer switch and re-entry must never replay prior cues from either layer.
        let mut layered = Game::new(1737324).unwrap();
        layered.enable_frame();
        layered.start();
        let mut ear2 = Listener::default();
        ear2.hear(&layered);
        layered.rule("sound('clatter')", 0).unwrap();
        layered.camera.p = layered.people[0].pos + glam::vec2(0., 1.7);
        layered.camera.yaw = 0.;
        layered.enter_dream().unwrap();
        let entered = ear2.hear(&layered);
        assert!(entered.effects.iter().all(|v| v.clip != CLATTER));
        layered.rule("sound('shutter')", 0).unwrap();
        layered.wake().unwrap();
        let returned = ear2.hear(&layered);
        assert!(
            returned
                .effects
                .iter()
                .all(|v| v.clip != CLATTER && v.clip != SHUTTER),
            "re-entering hotel must not replay queued cues from either layer"
        );
    }

    #[test]
    fn fifth_lift_at_player_plays_audibly_and_does_not_leak_across_detached_space() {
        let mut g = Game::new(613998).unwrap();
        g.start();
        let mut ear = Listener::default();
        ear.hear(&g);

        g.rule("fifthLift()", 0).unwrap();
        ear.hear(&g);
        g.rule("sound('bell', {at: player, range: 12})", 0).unwrap();
        let in_lift = ear.hear(&g);
        assert!(
            in_lift
                .effects
                .iter()
                .any(|v| v.clip == BELL && v.gain.length() > 0.2),
            "bell at:player in fifthLift should play audibly without indoor occlusion"
        );

        // Returning inside before Listener hears a detached cue must not leak it across spaces.
        g.rule(
            "sound('clatter', {at: player, range: 12}); returnInside()",
            0,
        )
        .unwrap();
        let back_inside = ear.hear(&g);
        assert!(
            back_inside.effects.iter().all(|v| v.clip != CLATTER),
            "detached excursion sound must not play after returning inside"
        );
    }

    #[test]
    fn listener_shares_acoustic_transmission_low_chair_far_face_multiwall_portal_and_moving_mount()
    {
        let clear_bell = |pos: Vec3, cam: Vec2, yaw: f32| -> Vec2 {
            let mut c = Game::new(613998).unwrap();
            c.start();
            c.camera.p = cam;
            c.camera.yaw = yaw;
            c.camera.pitch = 0.;
            c.cut_camera();
            c.nav.solids.clear();
            let mut ear = Listener::default();
            ear.hear(&c);
            c.rule(
                &format!(
                    "sound('bell',{{at:[{},{},{}],range:8,volume:.8}})",
                    pos.x, pos.y, pos.z
                ),
                0,
            )
            .unwrap();
            ear.hear(&c)
                .effects
                .into_iter()
                .find(|v| v.clip == BELL)
                .expect("reference clear bell")
                .gain
        };

        // 1. Low chair between listener and low sound is ignored by sound(),
        //    while existing non-sound() spatial() preserves its original occlusion.
        let mut g = Game::new(613998).unwrap();
        g.start();
        g.set.present.fill(false);
        g.camera.p = vec2(0., 0.5);
        g.camera.yaw = 0.;
        g.camera.pitch = 0.;
        g.cut_camera();
        g.rule("create('chair', 0, -1.9)", 0).unwrap();
        let eye = g.viewpoint();
        let ear_pos = xz(eye.p, eye.eye);
        let low_origin = vec3(0., 0.20, -2.5);
        assert!(
            g.nav.solids.iter().any(|s| s.top() <= 1.35
                && s.crosses(ear_pos, low_origin)
                && !s.crosses(low_origin, low_origin)),
            "ray should actually cross the low chair solid"
        );
        let mut ear = Listener::default();
        ear.hear(&g);
        g.rule("sound('bell',{at:[0,0.20,-2.5],range:8,volume:.8})", 0)
            .unwrap();
        let bell_over_chair = ear
            .hear(&g)
            .effects
            .into_iter()
            .find(|v| v.clip == BELL)
            .expect("bell over low chair emitted");
        let ref_low = clear_bell(low_origin, g.camera.p, g.camera.yaw);
        assert!(
            (g.sound_transmission(ear_pos, low_origin, None, false) - 1.).abs() < 1e-6,
            "low chair must not reduce sound transmission"
        );
        assert!(
            (bell_over_chair.gain.length() - ref_low.length()).abs() < 1e-4,
            "low chair must not muffle sound(): got {:?} vs clear {:?}",
            bell_over_chair.gain,
            ref_low
        );
        // Existing non-sound() spatial() still occludes on that chair solid.
        let non_sound_occluded = spatial(&g, low_origin, 0.4, 8.);
        let mut g_clear = Game::new(613998).unwrap();
        g_clear.start();
        g_clear.camera.p = g.camera.p;
        g_clear.camera.yaw = g.camera.yaw;
        g_clear.cut_camera();
        g_clear.nav.solids.clear();
        let non_sound_clear = spatial(&g_clear, low_origin, 0.4, 8.);
        assert!(
            non_sound_occluded.length() < non_sound_clear.length() * 0.35,
            "non-sound spatial() must keep existing occlusion: {:?} vs {:?}",
            non_sound_occluded,
            non_sound_clear
        );

        // 2. Near wall face stays clear, far wall face muffles, 2 walls cut off completely.
        let mut gw = Game::new(613998).unwrap();
        gw.start();
        gw.camera.p = Vec2::ZERO;
        gw.camera.yaw = 0.;
        gw.camera.pitch = 0.;
        gw.cut_camera();
        gw.nav.solids.clear();
        gw.nav.solids.push(Solid::base(0., -2.0, 6., 3., 0.4));
        let eye_w = gw.viewpoint();
        let ear_w = xz(eye_w.p, eye_w.eye);
        let near_face = vec3(0., 1.5, -1.8);
        let far_face = vec3(0., 1.5, -2.2);
        assert!((gw.sound_transmission(ear_w, near_face, None, false) - 1.).abs() < 1e-6);
        assert!(
            (gw.sound_transmission(ear_w, far_face, None, false) - WALL_TRANSMISSION).abs() < 1e-6
        );
        let mut ear_w_l = Listener::default();
        ear_w_l.hear(&gw);
        gw.rule("sound('bell',{at:[0,1.5,-1.8],range:8,volume:.8})", 0)
            .unwrap();
        let near_gain = ear_w_l
            .hear(&gw)
            .effects
            .into_iter()
            .find(|v| v.clip == BELL)
            .expect("near face bell")
            .gain;
        let ref_near = clear_bell(near_face, Vec2::ZERO, 0.);
        assert!(
            (near_gain.length() - ref_near.length()).abs() < 1e-4,
            "near face should be unoccluded: {near_gain:?} vs {ref_near:?}"
        );
        gw.advance(2.6);
        gw.rule("sound('bell',{at:[0,1.5,-2.2],range:8,volume:.8})", 0)
            .unwrap();
        let far_gain = ear_w_l
            .hear(&gw)
            .effects
            .into_iter()
            .find(|v| v.clip == BELL)
            .expect("far face bell")
            .gain;
        let ref_far = clear_bell(far_face, Vec2::ZERO, 0.);
        assert!(
            far_gain.length() < ref_far.length() * 0.35,
            "far wall face must muffle listener audio: {far_gain:?} vs {ref_far:?}"
        );
        // Second wall cuts off audio completely (multiwall cutoff).
        gw.nav.solids.push(Solid::base(0., -3.0, 6., 3., 0.4));
        gw.advance(2.6);
        assert_eq!(
            gw.sound_transmission(ear_w, vec3(0., 1.5, -4.0), None, false),
            0.
        );
        gw.rule("sound('bell',{at:[0,1.5,-4.0],range:20,volume:1})", 0)
            .unwrap();
        assert!(
            ear_w_l.hear(&gw).effects.iter().all(|v| v.clip != BELL),
            "2 walls must cut off listener sound()"
        );

        // 3. Nav portal muffles listener audio, and portal + wall cuts it off.
        let mut gp = Game::new(613998).unwrap();
        gp.start();
        gp.set.present.fill(false);
        gp.camera.p = vec2(0., 0.5);
        gp.camera.yaw = std::f32::consts::PI;
        gp.camera.pitch = 0.;
        gp.cut_camera();
        gp.rule("portal([0,2,0],[0,7.8,180])", 0).unwrap();
        let eye_p = gp.viewpoint();
        let ear_p = xz(eye_p.p, eye_p.eye);
        let beyond_portal = vec3(0., 1.5, 3.5);
        assert!(!gp.nav.direct(ear_p, beyond_portal));
        assert!(
            (gp.sound_transmission(ear_p, beyond_portal, None, false) - WALL_TRANSMISSION).abs()
                < 1e-6
        );
        let mut ear_p_l = Listener::default();
        ear_p_l.hear(&gp);
        gp.rule("sound('bell',{at:[0,1.5,3.5],range:8,volume:.8})", 0)
            .unwrap();
        let portal_gain = ear_p_l
            .hear(&gp)
            .effects
            .into_iter()
            .find(|v| v.clip == BELL)
            .expect("portal-muffled bell")
            .gain;
        let ref_portal = clear_bell(beyond_portal, gp.camera.p, gp.camera.yaw);
        assert!(
            portal_gain.length() < ref_portal.length() * 0.35,
            "nav portal must muffle listener audio: {portal_gain:?} vs {ref_portal:?}"
        );
        gp.nav.solids.push(Solid::base(0., 2.8, 6., 3., 0.3));
        assert_eq!(gp.sound_transmission(ear_p, beyond_portal, None, false), 0.);

        // 4. Emitting prop with mounted moving Fleet solid avoids self-occlusion,
        //    while an unrelated sound behind that moving solid is still muffled.
        let mut gm = Game::new(613998).unwrap();
        gm.start();
        gm.set.present.fill(false);
        gm.camera.p = vec2(0., 1.5);
        gm.camera.yaw = 0.;
        gm.camera.pitch = 0.;
        gm.cut_camera();
        gm.rule(
            r#"const p = craft("BellCabinet", 0, -2, [box("wood", [0, 1.0, 0], [0.5, 2.0, 0.5])]);
            animate("BellDoor", [
                joint([box("brass", [0, 1.0, 0.42], [0.9, 1.8, 0.12])], {pivot: [0, 1.0, 0.42], slide: [0, 0.1, 0], solid: true})
            ], [p.x, 0, p.z], {mount: p, pose: 0, solid: true})"#,
            0,
        )
        .unwrap();
        let eye_m = gm.viewpoint();
        let ear_m = xz(eye_m.p, eye_m.eye);
        let mut ear_m_l = Listener::default();
        ear_m_l.hear(&gm);
        let before_m = gm.sound_serial();
        gm.rule(
            r#"sound('bell', {at: nearestProp("BellCabinet", 0, -2), range: 8, volume: 0.8})"#,
            0,
        )
        .unwrap();
        let ev_m = gm.sounds_since(before_m).next().unwrap().clone();
        assert!(
            !gm.fleet.clear_ray(ear_m, ev_m.at, None),
            "mounted moving door should lie directly between listener and cabinet center"
        );
        assert!(
            (gm.sound_transmission(ear_m, ev_m.at, ev_m.emitter.as_ref(), ev_m.detached) - 1.)
                .abs()
                < 1e-6,
            "emitting prop must ignore its own mounted moving solid"
        );
        let own_gain = ear_m_l
            .hear(&gm)
            .effects
            .into_iter()
            .find(|v| v.clip == BELL)
            .expect("mounted cabinet bell heard")
            .gain;
        let ref_own = clear_bell(ev_m.at, gm.camera.p, gm.camera.yaw);
        assert!(
            (own_gain.length() - ref_own.length()).abs() < 1e-4,
            "mounted moving door must not self-occlude emitting prop: {own_gain:?} vs {ref_own:?}"
        );
        // Unrelated source behind the outer edge of BellDoor (clear of BellCabinet's box) IS occluded.
        let behind_door = vec3(0.38, 1.0, -2.5);
        assert!(
            (gm.sound_transmission(ear_m, behind_door, None, false) - WALL_TRANSMISSION).abs()
                < 1e-6,
            "separate sound behind moving door must still be muffled"
        );
    }

    #[test]
    fn emitter_skip_survives_instances_changed_settlement_and_stand_tip() {
        let clear_gain = |kind: &str, pos: Vec3, cam: Vec2, yaw: f32| -> Vec2 {
            let mut c = Game::new(613998).unwrap();
            c.start();
            c.camera.p = cam;
            c.camera.yaw = yaw;
            c.camera.pitch = 0.;
            c.cut_camera();
            c.nav.solids.clear();
            let mut ear = Listener::default();
            ear.hear(&c);
            c.rule(
                &format!(
                    "sound('{kind}',{{at:[{},{},{}],range:8,volume:.8}})",
                    pos.x, pos.y, pos.z
                ),
                0,
            )
            .unwrap();
            ear.hear(&c)
                .effects
                .into_iter()
                .find(|v| !v.clip.is_empty())
                .expect("reference clear cue")
                .gain
        };

        // 1. Tall prop stays unoccluded across Hotel::instances_changed AND after settlement.
        let mut g = Game::new(1737324).unwrap();
        g.start();
        g.set.present.fill(false);
        g.camera.p = vec2(0., 2.2);
        g.camera.yaw = 0.;
        g.camera.pitch = 0.;
        g.cut_camera();
        g.rule(
            r#"craft("Tall bell", -0.7, 0, [
                box("wood", [0, 1.0, 0], [0.8, 2.0, 0.8]),
                oval("metal", [0, 2.05, 0], [0.18, 0.12, 0.18])
            ])"#,
            0,
        )
        .unwrap();
        // Tip distant chair.19 so Hotel::instances_changed runs every tick until settlement.
        g.rule("blast({x:7.68,y:1.06,z:-4.85},2.2,1)", 0).unwrap();
        g.tick();
        assert!(
            g.hotel.layout.is_some(),
            "chair motion should activate hotel.layout"
        );
        let mut ear = Listener::default();
        ear.hear(&g);

        let rev_before = g.hotel.revision;
        let serial_mid = g.sound_serial();
        g.rule(
            r#"sound('bell', {at: nearestProp("Tall bell", -0.7, 0), range: 8, volume: 0.8})"#,
            0,
        )
        .unwrap();
        let ev_mid = g.sounds_since(serial_mid).next().unwrap().clone();
        // Advance through instances_changed BEFORE Listener hears.
        g.tick();
        g.tick();
        assert_ne!(g.hotel.revision, rev_before);
        assert!(g.hotel.layout.is_some());
        let bell_mid = ear
            .hear(&g)
            .effects
            .into_iter()
            .find(|v| v.clip == BELL)
            .expect("bell heard during instances_changed");
        let ref_mid = clear_gain("bell", ev_mid.at, g.camera.p, g.camera.yaw);
        assert!(
            (bell_mid.gain.length() - ref_mid.length()).abs() < 1e-4,
            "tall prop must not self-occlude during instances_changed: {:?} vs {:?}",
            bell_mid.gain,
            ref_mid
        );

        // Emit again, then tick until chair settles (layout resets to None and revision advances).
        let serial_settle = g.sound_serial();
        g.rule(
            r#"sound('knock', {at: nearestProp("Tall bell", -0.7, 0), range: 8, volume: 0.8})"#,
            0,
        )
        .unwrap();
        let ev_settle = g.sounds_since(serial_settle).next().unwrap().clone();
        for _ in 0..120 {
            if g.hotel.layout.is_none() {
                break;
            }
            g.tick();
        }
        assert!(g.hotel.layout.is_none(), "chair should have settled");
        let knock_settled = ear
            .hear(&g)
            .effects
            .into_iter()
            .find(|v| {
                v.clip == impacts::clip_for(AcousticMaterial::Wood, 0)
                    || v.clip == impacts::clip_for(AcousticMaterial::Wood, 1)
            })
            .expect("knock heard after settlement");
        let ref_settle = clear_gain("knock", ev_settle.at, g.camera.p, g.camera.yaw);
        assert!(
            (knock_settled.gain.length() - ref_settle.length()).abs() < 1e-4,
            "tall prop must not self-occlude after settlement: {:?} vs {:?}",
            knock_settled.gain,
            ref_settle
        );

        // 2. Stand Tip:
        //    (a) Tipping stand s1 shifts stand s2's nav.solids index, yet s2 still ignores its own solid.
        //    (b) Tipping emitting stand s1 shifts unrelated stand s2 into s1's old index,
        //        and s1's event must NOT ignore unrelated stand s2.
        let mut gs = Game::new(613998).unwrap();
        gs.start();
        gs.set.present.fill(false);
        for p in &mut gs.people {
            p.pos = vec2(18., 0.);
        }
        gs.camera.p = vec2(0., -5.5);
        gs.camera.yaw = std::f32::consts::PI;
        gs.camera.pitch = 0.;
        gs.cut_camera();
        gs.rule(
            "create('candelabra', 0, -1.5); create('candelabra', 0, -3.5)",
            0,
        )
        .unwrap();
        let eye_s = gs.viewpoint();
        let ear_s = xz(eye_s.p, eye_s.eye);
        let mut ear_s_l = Listener::default();
        ear_s_l.hear(&gs);

        // (a) s2 emits, then s1 tips (shifting s2 to a lower nav.solids index) before Listener hears.
        let before_a = gs.sound_serial();
        gs.rule(
            "sound('bell', {at: nearestProp('candelabra', 0, -3.5), range: 8, volume: 0.8}); fallCandle(0, -1.5)",
            0,
        )
        .unwrap();
        let ev_a = gs.sounds_since(before_a).next().unwrap().clone();
        assert!(
            (gs.sound_transmission(ear_s, ev_a.at, ev_a.emitter.as_ref(), ev_a.detached) - 1.)
                .abs()
                < 1e-6,
            "upright stand s2 must still ignore its own shifted solid after s1 tips"
        );
        let gain_a = ear_s_l
            .hear(&gs)
            .effects
            .into_iter()
            .find(|v| v.clip == BELL)
            .expect("shifted upright stand bell")
            .gain;
        let ref_a = clear_gain("bell", ev_a.at, gs.camera.p, gs.camera.yaw);
        assert!(
            (gain_a.length() - ref_a.length()).abs() < 1e-4,
            "shifted upright stand must not self-occlude: {gain_a:?} vs {ref_a:?}"
        );

        // (b) Restore both stands so s2 at (0,-3.5) sits directly between listener at (0,-5.5) and s1 at (0,-1.5).
        //     Emit from s1 then tip s1 BEFORE Listener hears -> s2 shifts into s1's old index,
        //     and s1's event must NOT ignore s2.
        gs.rule("restoreCandles()", 0).unwrap();
        gs.advance(2.6);
        ear_s_l.hear(&gs);
        let before_b = gs.sound_serial();
        gs.rule(
            "sound('bell', {at: nearestProp('candelabra', 0, -1.5), range: 8, volume: 0.8}); fallCandle(0, -1.5)",
            0,
        )
        .unwrap();
        let ev_b = gs.sounds_since(before_b).next().unwrap().clone();
        assert!(
            (gs.sound_transmission(ear_s, ev_b.at, ev_b.emitter.as_ref(), ev_b.detached)
                - WALL_TRANSMISSION)
                .abs()
                < 1e-6,
            "tipped emitting stand s1 must NOT skip unrelated upright stand s2 at its old index"
        );
        let gain_b = ear_s_l
            .hear(&gs)
            .effects
            .into_iter()
            .find(|v| v.clip == BELL)
            .expect("occluded bell behind s2")
            .gain;
        let ref_b = clear_gain("bell", ev_b.at, gs.camera.p, gs.camera.yaw);
        assert!(
            gain_b.length() < ref_b.length() * 0.35,
            "unrelated upright stand s2 must still muffle s1 after s1 tips: {gain_b:?} vs {ref_b:?}"
        );
    }
}
