//! Like the walking camera, physical roots interpolate between completed
//! steps. Never predict a collision, a cue, or a guest crossing a doorway.
use super::{CAST, DT, Motion, Person};
use crate::wardrobe::Performance;

#[derive(Default)]
pub(super) struct Poses {
    cast: Vec<Motion>,
    show: Performance,
}

impl Poses {
    pub(super) fn remember(&mut self, people: &[Person; CAST], show: Performance) {
        self.cast.clear();
        self.cast.extend(people.iter().map(|p| p.motion));
        self.show = show;
    }

    pub(super) fn sample(&self, cast: &mut [Motion; CAST], show: &mut Performance, fraction: f32) {
        let mix = |a: f32, b: f32| a + (b - a) * fraction;
        let turn = |a: f32, b: f32| {
            let d = b - a;
            a + d.sin().atan2(d.cos()) * fraction
        };
        for (a, b) in self.cast.iter().zip(cast) {
            // A running step is ~6 cm. Cuts, new gestures and impacts are
            // discrete and take effect immediately at the authoritative pose.
            if a.frozen()
                || b.frozen()
                || a.gesture != b.gesture
                || a.pos.distance_squared(b.pos) > 0.12 * 0.12
                || (a.floor - b.floor).abs() > 0.28
                || a.strike.is_some() != b.strike.is_some()
                || (a.collapse - b.collapse).abs() > 0.1
            {
                continue;
            }
            b.pos = a.pos + (b.pos - a.pos) * fraction;
            b.yaw = turn(a.yaw, b.yaw);
            b.floor = mix(a.floor, b.floor);
            b.travel = mix(a.travel, b.travel);
            b.gait = mix(a.gait, b.gait);
            b.speed = mix(a.speed, b.speed);
            b.push = mix(a.push, b.push);
            b.pump = mix(a.pump, b.pump);
            b.pivot.mix(&a.pivot, fraction);
            b.seated = mix(a.seated, b.seated);
            b.social = mix(a.social, b.social);
            b.laugh = mix(a.laugh, b.laugh);
            b.partner_blend = mix(a.partner_blend, b.partner_blend);
            if a.partner_back.distance_squared(b.partner_back) < 0.04 {
                b.partner_back = a.partner_back + (b.partner_back - a.partner_back) * fraction;
            }
            b.attention = mix(a.attention, b.attention);
            b.lean = mix(a.lean, b.lean);
            b.nod = mix(a.nod, b.nod);
            if a.clasp.distance_squared(b.clasp) < 0.01 {
                b.clasp = a.clasp + (b.clasp - a.clasp) * fraction;
            }
            if a.look_at.distance_squared(b.look_at) < 0.04 {
                b.look_at = a.look_at + (b.look_at - a.look_at) * fraction;
            }
            b.applause = mix(a.applause, b.applause);
            b.dance = mix(a.dance, b.dance);
            b.swing = mix(a.swing, b.swing);
            b.warning = mix(a.warning, b.warning);
            b.shove = mix(a.shove, b.shove);
            b.collapse = mix(a.collapse, b.collapse);
        }
        // The shared IK target must move with the partners, including when
        // the performance is held. Never blend two different performances.
        let a = self.show;
        let b = show;
        if !self.cast.is_empty()
            && (0.0..=DT + 0.0001).contains(&(b.clock - a.clock))
            && a.center.distance_squared(b.center) < 0.01
        {
            b.clock = mix(a.clock, b.clock);
            b.beat = mix(a.beat, b.beat);
            b.camera_down = mix(a.camera_down, b.camera_down);
            b.center = a.center + (b.center - a.center) * fraction;
            b.yaw = turn(a.yaw, b.yaw);
        }
    }
}
