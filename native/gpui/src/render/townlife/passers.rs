//! Townspeople close enough to meet. Everyone in the street is the cheap
//! figure of `meshes.rs` until the player comes near. The nearest few then
//! borrow the bodies of the wedding's unnamed guests, each with a face, a coat
//! and a hat of their own, and give them back when the player has gone. All of
//! it happens in the renderer: the simulation never learns that they exist.
use super::*;
use crate::{
    data::Gesture,
    wardrobe::{
        CAST, Motion, PALETTE, Wardrobe,
        identity::Identity,
        outfit::{Hides, PIECES, Piece},
        smooth,
        wearer::WEARER,
    },
};

/// How many townspeople may have a real body at once. In a crowd closer than
/// `CROWD` metres everyone has one, as far as the slots go.
const BODIES: usize = 12;
const CROWD: f32 = 4.5;
/// A person gets a body inside the first distance and gives it up outside the
/// second, in metres.
const NEAR: [f32; 2] = [12., 14.];
/// A newcomer takes a body from someone this much further away.
const CLOSER: f32 = 1.5;
/// Seconds in which one figure dissolves into the other.
const DISSOLVE: f32 = 0.45;
/// Seconds between two walks along a path, `TOWN_REST` in townlife.wgsl.
pub(super) const REST: f32 = 3.2;
/// What a shoulder needs beside the middle of someone else.
const ROOM: f32 = 0.72;
/// The least that is ever left between the player and somebody on foot.
const CLOSEST: f32 = 0.5;

/// Where a row of the plan is, by the rule of `town_sample_path`.
#[derive(Clone, Copy, Debug)]
struct Footing {
    pos: Vec3,
    yaw: f32,
    /// Metres walked since the clock started.
    walked: f32,
    /// 1 at a full walk, 0 standing.
    gait: f32,
    /// Traffic is below 1 where it fades in and out at the ends of a road.
    fade: f32,
}

impl Footing {
    fn ahead(&self) -> Vec2 {
        vec2(self.yaw.sin(), self.yaw.cos())
    }
    /// The side that a row's second number counts toward.
    fn aside(&self) -> Vec2 {
        vec2(self.yaw.cos(), -self.yaw.sin())
    }
    /// Metres ahead and to the side.
    fn place(&self, p: Vec2) -> (f32, f32) {
        let d = p - self.pos.xz();
        (d.dot(self.ahead()), d.dot(self.aside()))
    }
}

fn on_path(row: &Instance, paths: &[[f32; 4]], s: f32) -> (Vec3, Vec3) {
    let c0 = row.transform.x_axis;
    let path = &paths[c0.x as usize..][..c0.y as usize];
    let at = |k: usize| Vec3::from_slice(&path[k.min(path.len() - 1)]);
    let u = (s / c0.z).clamp(0., (path.len() - 1) as f32 - 0.0005);
    let (i, x) = (u as usize, u.fract());
    let t0 = (at(i + 1) - at(i.saturating_sub(1))).normalize_or(Vec3::Z);
    let t1 = (at(i + 2) - at(i)).normalize_or(Vec3::Z);
    (at(i).lerp(at(i + 1), x), t0.lerp(t1, x))
}

fn footing(row: &Instance, paths: &[[f32; 4]], time: f32) -> Footing {
    let [c0, c1, _, c3] = row.transform.to_cols_array_2d();
    if c0[1] < 2. {
        return Footing {
            pos: Vec3::from_slice(&c3),
            yaw: c3[3],
            walked: 0.,
            gait: 0.,
            fade: 1.,
        };
    }
    let total = (c0[1] - 1.) * c0[2];
    let ahead = c1[0] + c0[3] * time;
    let place = |on: Vec3, yaw: f32, walked, gait, fade| {
        let mut f = Footing {
            pos: on,
            yaw,
            walked,
            gait,
            fade,
        };
        let off = f.aside() * c1[1] + f.ahead() * c1[2];
        f.pos += vec3(off.x, 0., off.y);
        f
    };
    if row.motion[0] == KIND_CYCLIST {
        let cycle = total.max(c3[3]);
        let s = ahead.rem_euclid(cycle);
        let edge = if cycle > total + 0.5 { 14_f32 } else { 9. }.min(total * 0.16);
        let fade = smooth(0., edge, s) * smooth(0., edge, total - s);
        let (on, way) = on_path(row, paths, s);
        let way = way * c0[3].signum();
        return place(on, way.x.atan2(way.z), c0[3].abs() * time, 1., fade);
    }
    let span = total - c3[0] - c3[1];
    let rest = c0[3] * REST;
    let soft = rest * 0.25;
    let leg = (ahead / (span + rest)).floor();
    let x = ahead - leg * (span + rest) - rest * 0.5;
    let from_start = (x + soft).clamp(0., 2. * soft);
    let to_end = (span - x + soft).clamp(0., 2. * soft);
    let s = if x < soft {
        from_start * from_start / (4. * soft)
    } else if x > span - soft {
        span - to_end * to_end / (4. * soft)
    } else {
        x
    };
    let turned = smooth(
        0.,
        1.,
        if x < 0. {
            1. + (x + soft) / (2. * soft)
        } else {
            (x - span - soft) / (2. * soft)
        },
    );
    let back = leg.rem_euclid(2.) > 0.5;
    let (on, way) = on_path(row, paths, c3[0] + if back { span - s } else { s });
    let half = if back != (x < 0.) { 1. } else { 0. };
    place(
        on,
        way.x.atan2(way.z) + std::f32::consts::PI * (turned + half),
        leg * span + s,
        from_start.min(to_end) / (2. * soft),
        1.,
    )
}

/// Who a row of the plan is, near or far.
struct Soul {
    /// One of the eight bodies that no named guest wears.
    body: usize,
    face: Identity,
    worn: [bool; PIECES],
    /// The trousers or the skirt, and all that a rider wears.
    cloth: Vec3,
    /// The row before anybody made it step aside.
    home: Instance,
    /// Everyone who walks or sits together, by the first of them.
    party: usize,
    friend: Option<usize>,
    train: Train,
}

/// The quads that go along: a shadow, and a bicycle's lamps.
type Train = Vec<(Quads, usize, Instance)>;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Quads {
    Fx,
    Glow,
}

/// The palette slots whose guests have one of these bodies, as in `model_id`.
fn slots(bodies: std::ops::Range<usize>) -> impl Iterator<Item = usize> {
    (CAST..WEARER).filter(move |slot| bodies.contains(&(slot % 8)))
}

/// Somebody who has a body now.
#[derive(Debug)]
struct Near {
    row: usize,
    slot: usize,
    fade: f32,
    leaving: bool,
    /// Metres from where the plan has them, over the ground, and how fast that
    /// changes.
    shift: Vec2,
    glide: Vec2,
    /// How much they look at the player.
    look: f32,
}

pub(in crate::render) struct Passer {
    pub slot: usize,
    pub motion: Motion,
    pub worn: [bool; PIECES],
    pub face: Identity,
    /// Where a bicycle stands, if they ride one, how far its cranks are
    /// around and how far to the left its rider looks.
    pub ride: Option<(Mat4, f32, f32)>,
    /// The coat, the scarf or umbrella, and what is under the coat.
    dyes: [Vec3; 3],
    fade: f32,
}

impl Passer {
    pub(in crate::render) fn fading(&self) -> bool {
        self.fade < 1.
    }
    /// A bone moves points by its first three rows. Some of the unused fourth
    /// ones carry the colours, how much of the body the cheap figure still
    /// covers and what the clothes hide, so nothing may multiply the palette
    /// after this.
    pub(in crate::render) fn sign(&self, palette: &mut [Mat4; PALETTE], hides: &Hides) {
        for (bone, dye) in [0, 1, 5].into_iter().zip(self.dyes) {
            let bone = &mut palette[bone];
            (bone.x_axis.w, bone.y_axis.w, bone.z_axis.w) = dye.into();
        }
        palette[2].x_axis.w = 1. - self.fade;
        if self.worn[Piece::Coat as usize] {
            (palette[3].x_axis.w, palette[3].y_axis.w) = (hides.hem, hides.open);
            (palette[3].z_axis.w, palette[4].x_axis.w) = (hides.wrist, hides.neck);
        }
        if self.worn[Piece::Hat as usize] {
            palette[4].y_axis.w = hides.hair;
        }
    }
}

pub(super) struct Town {
    paths: Vec<[f32; 4]>,
    /// Everyone on foot, then everyone on a bicycle.
    pub(super) rows: Vec<Instance>,
    pub(super) walkers: usize,
    blocks: Vec<(Vec2, f32)>,
    souls: Vec<Soul>,
    near: Vec<Near>,
    /// How far each party has stopped for somebody in its way.
    halts: Vec<f32>,
    clock: Option<f32>,
    /// Rows that the next upload has to send.
    changed: Vec<usize>,
}

impl Town {
    pub(super) fn new(plan: &Plan) -> Self {
        let mut rows: Vec<_> = plan.people.iter().chain(&plan.cyclists).copied().collect();
        Self {
            paths: plan.paths.clone(),
            walkers: plan.people.len(),
            blocks: plan.blocks.clone(),
            souls: Self::introduce(plan, &mut rows),
            near: vec![],
            halts: vec![0.; rows.len()],
            clock: None,
            changed: (0..rows.len()).collect(),
            rows,
        }
    }

    fn introduce(plan: &Plan, rows: &mut [Instance]) -> Vec<Soul> {
        // They all keep walking, so look at some other moments too.
        let times = (0..16).map(|k| k as f32 * 47.);
        let spots: Vec<Vec<_>> = times
            .map(|t| rows.iter().map(|r| footing(r, &plan.paths, t)).collect())
            .collect();
        let mut souls: Vec<Soul> = vec![];
        for i in 0..rows.len() {
            let row = rows[i];
            let [c0, c1, c2, _] = row.transform.to_cols_array_2d();
            let rides = row.motion[0] == KIND_CYCLIST;
            let own = |k: u32| rnd((row.motion[2] * 1e6) as u32, k);
            // The body and the coat that are seen least around here. A skirt
            // does not go with a crossbar.
            let meets: Vec<f32> = (0..i)
                .map(|j| {
                    let gaps = spots.iter().map(|at| at[j].pos.distance(at[i].pos));
                    gaps.map(|d| (-d / 4.).exp()).sum()
                })
                .collect();
            let seen = |salt: usize, twin: &dyn Fn(usize) -> bool| {
                let twins = (0..i).filter(|&j| twin(j)).map(|j| meets[j]);
                twins.sum::<f32>() + 0.1 * own(salt as u32)
            };
            let bodies = |body: usize| {
                let have = slots(body - 8..body - 7).count();
                seen(body, &|j| souls[j].body == body) / have as f32
            };
            let body = (8..16)
                .filter(|body| !rides || body % 2 == 1)
                .min_by(|&a, &b| bodies(a).total_cmp(&bodies(b)))
                .unwrap();
            let coats = |coat: usize| seen(30 + coat, &|j| rows[j].tint == rgb(COATS[coat]));
            let coat = (0..COATS.len())
                .min_by(|&a, &b| coats(a).total_cmp(&coats(b)))
                .unwrap();
            rows[i].tint = rgb(COATS[coat]);
            let party = rows[..i].iter().enumerate().find(|(j, other)| {
                let [d0, d1, _, _] = other.transform.to_cols_array_2d();
                if c0[1] >= 2. {
                    !rides && d0 == c0 && d1[0] == c1[0]
                } else {
                    let to = spots[0][*j].pos.xz() - spots[0][i].pos.xz();
                    let near = 0.8 * to.length();
                    d0[1] < 2.
                        && to.length() < 1.4
                        && to.dot(spots[0][i].ahead()) > near
                        && to.dot(spots[0][*j].ahead()) < -near
                }
            });
            let friend = party.map(|(j, _)| j);
            if let Some(j) = friend {
                souls[j].friend.get_or_insert(i);
            }
            let umbrella = !rides && c2[0] > 0.5;
            let mut worn = [false; PIECES];
            worn[Piece::Coat as usize] = !rides;
            worn[Piece::Umbrella as usize] = umbrella;
            worn[Piece::Hat as usize] = rides || !umbrella && own(21) < 0.5;
            worn[Piece::Scarf as usize] = own(22) < 0.62;
            let follows = |q: &&Instance| {
                let (a, b) = (q.transform, row.transform);
                (a.x_axis, a.y_axis, a.w_axis) == (b.x_axis, b.y_axis, b.w_axis)
            };
            let shadow = (plan.fx_quads.iter().enumerate())
                .filter(|(_, q)| q.motion[0] == FX_SHADOW && follows(q))
                .map(|(k, q)| (Quads::Fx, k, *q));
            let lamps = (plan.glow_quads.iter().enumerate())
                .filter(|(_, q)| rides && follows(q))
                .map(|(k, q)| (Quads::Glow, k, *q));
            souls.push(Soul {
                body,
                face: Identity::passerby(plan.seed, i, body),
                worn,
                cloth: if rides {
                    Vec3::from_slice(&rows[i].tint)
                } else {
                    let all = CLOTHS[body % 2];
                    Vec3::from_slice(&rgb(all[(own(23) * all.len() as f32) as usize]))
                },
                home: rows[i],
                party: friend.map_or(i, |j| souls[j].party),
                friend,
                train: shadow.chain(lamps).collect(),
            });
        }
        souls
    }

    /// Give the cheap figures the height, the step and the colours of the
    /// people they turn into.
    fn measure(&mut self, rack: &Wardrobe) {
        for (soul, row) in self.souls.iter_mut().zip(&mut self.rows) {
            let (skin, hair) = soul.face.colouring();
            let actor = &rack.actors()[soul.body];
            let worn = |p: Piece| soul.worn[p as usize];
            // Parts 7, 8 and 9 of the mesh: umbrella, hat and long hair. Then
            // whether that is a skirt, and its colour in six bits a channel.
            let long = matches!(soul.body, 8 | 12 | 14);
            let [r, g, b] = (soul.cloth * 63.).round().as_uvec3().to_array();
            let looks = u32::from(worn(Piece::Umbrella))
                | u32::from(worn(Piece::Hat)) << 1
                | u32::from(long) << 2
                | u32::from(soul.body % 2 == 0) << 3
                | (r | g << 6 | b << 12) << 4;
            row.transform.z_axis.x = looks as f32;
            row.transform.y_axis.w = actor.height / MESH_HEIGHT;
            if row.motion[0] == KIND_PERSON {
                row.transform.z_axis.y = TAU / rack.stride(soul.body);
            } else {
                row.transform.y_axis.w = 1.;
            }
            row.tint[3] = swatch(skin);
            row.params[3] = swatch(hair);
            soul.home = *row;
        }
    }

    /// Rows that changed since the last call, each with what follows it.
    pub(super) fn updates(&mut self) -> Vec<(usize, Train)> {
        let mut changed = std::mem::take(&mut self.changed);
        changed.sort_unstable();
        changed.dedup();
        let with = |i: usize| {
            let row = self.rows[i].transform;
            let quads = self.souls[i].train.iter().map(|&(kind, at, mut q)| {
                (q.transform.y_axis, q.transform.w_axis) = (row.y_axis, row.w_axis);
                (kind, at, q)
            });
            (i, quads.collect())
        };
        changed.into_iter().map(with).collect()
    }

    /// Everyone with a body at this moment.
    pub(super) fn meet(&mut self, rack: &Wardrobe, player: Vec3, time: f32) -> Vec<Passer> {
        if self.clock.is_none() {
            self.measure(rack);
        }
        // Nothing has to be hidden from someone who was not looking.
        let dt = self.clock.replace(time).map(|t| time - t);
        let fresh = dt.is_none_or(|dt| !(0. ..0.5).contains(&dt));
        let dt = dt.filter(|_| !fresh).map_or(0., |dt| dt.min(0.1));
        if fresh {
            for n in self.near.drain(..) {
                self.rows[n.row] = self.souls[n.row].home;
                self.changed.push(n.row);
            }
            self.halts.fill(0.);
        }
        let spots = self.spots(time);
        self.choose(&spots, player, fresh);
        self.give_way(&spots, player, dt);
        let spots = self.spots(time);
        let rate = dt / DISSOLVE;
        for n in &mut self.near {
            n.fade = (n.fade + if n.leaving { -rate } else { rate }).clamp(0., 1.);
            let soul = &self.souls[n.row];
            let row = &mut self.rows[n.row];
            *row = soul.home;
            row.motion[3] = 1. - n.fade;
            if soul.home.transform.x_axis.y < 2. {
                row.transform.w_axis += n.shift.extend(0.).xzy().extend(0.);
            } else {
                row.transform.y_axis.y += n.shift.dot(spots[n.row].aside());
                row.transform.y_axis.z += n.shift.dot(spots[n.row].ahead());
            }
            self.changed.push(n.row);
        }
        self.near.retain(|n| !n.leaving || n.fade > 0.);
        (self.near.iter())
            .map(|n| self.pose(rack, n, &spots, player, time))
            .collect()
    }

    /// Where the plan has everyone, give or take a wait.
    fn spots(&self, time: f32) -> Vec<Footing> {
        let home = self.souls.iter().map(|soul| &soul.home);
        home.map(|row| footing(row, &self.paths, time)).collect()
    }

    /// Who has a body. Whoever is in range keeps theirs until they are well
    /// out of it, or until somebody clearly closer needs one.
    fn choose(&mut self, spots: &[Footing], player: Vec3, fresh: bool) {
        let far = |i: usize| spots[i].pos.distance(player);
        for n in &mut self.near {
            n.leaving |= far(n.row) > NEAR[1] || spots[n.row].fade <= 0.;
        }
        let mut waiting: Vec<_> = (0..spots.len())
            .filter(|&i| far(i) < NEAR[0] && spots[i].fade > 0.)
            .filter(|&i| self.near.iter().all(|n| n.row != i || n.leaving))
            .collect();
        waiting.sort_by(|&a, &b| far(a).total_cmp(&far(b)));
        // A face takes a moment to fit. Spread a crowd over some frames.
        let mut welcome = if fresh { slots(0..8).count() } else { 1 };
        for i in waiting {
            let like = |n: &Near| n.slot % 8 == self.souls[i].body % 8;
            let back = self.near.iter().position(|n| n.row == i);
            let body = self.souls[i].body % 8;
            let free = slots(body..body + 1).find(|slot| self.near.iter().all(|n| n.slot != *slot));
            let fits = back.is_some() || free.is_some();
            if !fits && self.near.iter().any(|n| n.leaving && like(n)) {
                continue;
            }
            // When all bodies of their kind are taken, or too many of any kind,
            // whoever is clearly further away has to give one up.
            let bodies = self.near.iter().filter(|n| !n.leaving).count();
            if !fits || bodies >= BODIES && far(i) > CROWD {
                let last = (self.near.iter_mut())
                    .filter(|n| !n.leaving && (fits || like(n)))
                    .max_by(|a, b| far(a.row).total_cmp(&far(b.row)));
                match last {
                    Some(last) if far(last.row) > far(i) + CLOSER => last.leaving = true,
                    _ => continue,
                }
            }
            if let Some(back) = back {
                self.near[back].leaving = false;
            } else if let Some(slot) = free {
                self.near.push(Near {
                    row: i,
                    slot,
                    // Whoever is only just appearing does so as themselves.
                    fade: if fresh || spots[i].fade < 0.1 { 1. } else { 0. },
                    leaving: false,
                    shift: Vec2::ZERO,
                    glide: Vec2::ZERO,
                    look: if fresh {
                        self.notice(i, spots, player)
                    } else {
                        0.
                    },
                });
                welcome -= 1;
                if welcome == 0 {
                    break;
                }
            }
        }
    }

    /// How much someone minds the player, who is in front of them or is not.
    fn notice(&self, i: usize, spots: &[Footing], player: Vec3) -> f32 {
        let (ahead, aside) = spots[i].place(player.xz());
        let d = ahead.hypot(aside);
        smooth(3.6, 2.6, if i < self.walkers { d } else { 0.45 * d })
            * smooth(0.05, 0.35, ahead / d.max(0.1))
    }

    /// Let people walk around the player and each other, or wait.
    fn give_way(&mut self, spots: &[Footing], player: Vec3, dt: f32) {
        let open = |p: Vec2| self.blocks.iter().all(|&(q, r)| p.distance(q) > r);
        let mut waits = vec![0_f32; self.halts.len()];
        let seen: Vec<_> = (self.near.iter())
            .map(|n| self.notice(n.row, spots, player))
            .collect();
        let wants: Vec<_> = (self.near.iter())
            .map(|n| {
                let (at, soul) = (&spots[n.row], &self.souls[n.row]);
                let seated = soul.home.motion[1] == ACT_SEATED;
                let rides = n.row >= self.walkers;
                if at.gait < 0.5 {
                    let off = at.pos.xz() - player.xz();
                    let give = (ROOM - off.length()).max(0.);
                    return if seated {
                        Vec2::ZERO
                    } else {
                        off.normalize_or_zero() * give
                    };
                }
                let shift = n.shift.dot(at.aside());
                let (reach, room) = if rides { (8., 1.) } else { (2.6, ROOM) };
                let (ahead, aside) = at.place(player.xz());
                if (-0.3..reach).contains(&ahead) && aside.abs() < room {
                    // To the nearer side that has room and is open until they
                    // are past, but never across whoever stands right there.
                    let past = (ahead + 0.3) * at.ahead();
                    let free = |x: &f32| {
                        let here = at.pos.xz() + at.aside() * *x;
                        (x - aside).abs() > 0.5
                            && (ahead > 0.9 || (x - aside) * (shift - aside) > 0.)
                            && [0., 0.5, 1.].iter().all(|&k| open(here + past * k))
                    };
                    let sides = [aside - room, aside + room].map(|x| x.clamp(-0.55, 0.55));
                    let want = (sides.into_iter().filter(free))
                        .min_by(|a, b| (a - shift).abs().total_cmp(&(b - shift).abs()))
                        .unwrap_or(shift);
                    if !rides && ahead > 0. && ahead < 1.1 && (aside - shift).abs() < 0.5 {
                        waits[soul.party] = 1.;
                    }
                    return at.aside() * want;
                }
                let mut want = 0.;
                for m in &self.near {
                    let other = &self.souls[m.row];
                    if other.party == soul.party || rides || m.row >= self.walkers {
                        continue;
                    }
                    let (ahead, aside) = at.place(spots[m.row].pos.xz());
                    if (-0.3..2.6).contains(&ahead) && aside.abs() < ROOM {
                        // Both keep to the same hand when they meet head on.
                        let share = if spots[m.row].gait > 0. { 0.5 } else { 1. };
                        let give = (ROOM - aside.abs()) * if aside > 0.08 { -share } else { share };
                        if give.abs() > f32::abs(want) {
                            want = give;
                        }
                    }
                }
                let to = at.aside() * want;
                if open(at.pos.xz() + to) {
                    to
                } else {
                    Vec2::ZERO
                }
            })
            .collect();
        for (n, want) in self.near.iter_mut().zip(wants) {
            let quick = if n.row < self.walkers { 0.9 } else { 1.6 };
            let before = n.shift;
            n.shift += ((want - n.shift) * 4.).clamp_length_max(quick) * dt;
            // Whatever they wanted, nobody ends up inside the player, who may
            // also turn up right where they are.
            let quick = if dt > 0. { 2. * dt } else { CLOSEST };
            let off = spots[n.row].pos.xz() + n.shift - player.xz();
            if n.row < self.walkers && self.souls[n.row].home.motion[1] != ACT_SEATED {
                let push = (CLOSEST - off.length()).clamp(0., quick);
                n.shift += off.normalize_or(spots[n.row].aside()) * push;
            }
            n.glide = if dt > 0. {
                (n.shift - before) / dt
            } else {
                Vec2::ZERO
            };
        }
        // A party waits together, and is late from then on.
        for (halt, wait) in self.halts.iter_mut().zip(&waits) {
            *halt += (wait - *halt) * (1. - (-5. * dt).exp());
        }
        for (i, soul) in self.souls.iter_mut().enumerate() {
            let halt = self.halts[soul.party];
            if halt > 0.001 && i < self.walkers && soul.home.transform.x_axis.y >= 2. {
                let late = soul.home.transform.x_axis.w * halt * dt;
                soul.home.transform.y_axis.x -= late;
                self.rows[i].transform.y_axis.x -= late;
                self.changed.push(i);
            }
        }
        for (n, seen) in self.near.iter_mut().zip(seen) {
            n.look += (seen - n.look) * (1. - (-3.5 * dt).exp());
        }
    }

    fn pose(
        &self,
        rack: &Wardrobe,
        n: &Near,
        spots: &[Footing],
        player: Vec3,
        time: f32,
    ) -> Passer {
        let (soul, at) = (&self.souls[n.row], spots[n.row]);
        let act = soul.home.motion[1];
        let still = soul.home.transform.x_axis.y < 2.;
        let rides = n.row >= self.walkers;
        let pos = at.pos.xz() + n.shift;
        let pace = if still {
            0.
        } else {
            soul.home.transform.x_axis.w.abs()
        };
        let gait = at.gait * (1. - self.halts[soul.party]);
        let step = n.glide.length() / 0.9;
        // Friends take turns to talk, and look at each other now and then.
        let turn = (time * 0.47 + soul.party as f32 * 1.7).sin();
        let own = if soul.friend.is_some_and(|j| j < n.row) {
            -turn
        } else {
            turn
        };
        let talks = soul.friend.map_or(0., |_| smooth(-0.15, 0.3, own));
        let heed = match soul.friend {
            Some(_) if still => 0.8,
            Some(_) => 0.55 * smooth(0.1, 0.6, (time * 0.31 + n.row as f32 * 2.1).sin()),
            None => 0.,
        };
        let friend = soul
            .friend
            .map_or(player, |j| spots[j].pos + Vec3::Y * 1.56);
        let stride = rack.stride(soul.body);
        Passer {
            slot: n.slot,
            worn: soul.worn,
            face: soul.face,
            ride: rides.then(|| {
                let crank = at.walked / PEDALS;
                let place = Mat4::from_translation(pos.extend(at.pos.y).xzy())
                    * Mat4::from_rotation_y(at.yaw)
                    * Mat4::from_rotation_z(0.032 * crank.sin());
                let (ahead, aside) = at.place(player.xz());
                (place, crank, aside.atan2(ahead).clamp(-0.7, 0.7) * n.look)
            }),
            dyes: [
                Vec3::from_slice(&soul.home.tint),
                Vec3::from_slice(&soul.home.params),
                soul.cloth,
            ],
            fade: n.fade * at.fade,
            motion: Motion {
                pos,
                floor: at.pos.y,
                yaw: at.yaw
                    + if still {
                        0.
                    } else {
                        0.5 * n.glide.dot(at.aside()) / pace.max(0.8)
                    },
                // In step with the cheap figure, whoever had the body before.
                travel: at.walked + (STEP[soul.body % 2] - n.slot as f32 * 0.618034) * stride,
                speed: pace * gait,
                gait: gait.max(0.55 * step.min(1.)),
                ease: 1. - gait,
                social: talks * (1. - 0.6 * n.look),
                seated: if act == ACT_SEATED { 1. } else { 0. },
                gesture: if act == ACT_SEATED {
                    Gesture::Sit
                } else {
                    Gesture::Idle
                },
                umbrella: soul.worn[Piece::Umbrella as usize],
                attention: heed.max(0.85 * n.look),
                look_at: friend.lerp(player, n.look / (n.look + heed * (1. - n.look)).max(0.01)),
                ..Default::default()
            },
        }
    }
}

/// Tailored wool: charcoal, navy, burgundy, tweed brown, loden, camel, rust and
/// plum.
const COATS: [u32; 8] = [
    0x343844, 0x2c3b54, 0x622b36, 0x524034, 0x35463b, 0x7c6248, 0x7e4526, 0x42323e,
];
/// Skirts in jewel colours, and trousers.
const CLOTHS: [[u32; 5]; 2] = [
    [0x38969e, 0x9457b0, 0xbf8a40, 0x426ec7, 0xcc3d4a],
    [0x3b3b3e, 0x272d40, 0x565658, 0x483b30, 0x7f7668],
];
/// Metres a bicycle rolls for one radian of its cranks, as in townlife.wgsl.
const PEDALS: f32 = 0.58;
/// The height that `person_mesh` is modelled at.
const MESH_HEIGHT: f32 = 1.715;
/// Where in the walk clips of women and men the legs of `person_mesh` pass
/// each other, the one at +x going forward.
const STEP: [f32; 2] = [0., 0.45];

/// A linear colour as one number, for `town_swatch` in townlife.wgsl.
fn swatch(c: Vec3) -> f32 {
    let [r, g, b] = c
        .to_array()
        .map(|x| (x.powf(1. / 2.2).clamp(0., 1.) * 255.) as u32);
    (r | g << 8 | b << 16) as f32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::Resources;

    const SEED: u32 = 1737324;
    const FRAME: f32 = 1. / 30.;

    fn rack() -> Wardrobe {
        Wardrobe::load(&Resources::locate().unwrap().wardrobe).unwrap()
    }
    fn plan(seed: u32) -> Plan {
        let spec = Landscape::default();
        let (site, vista, land) = super::super::tests::hotel_vista(seed, &spec);
        survey(&vista, &land, &spec, site, seed)
    }

    #[test]
    fn walkers_turn_around_without_a_jump() {
        let shader = include_str!("../townlife.wgsl");
        assert!(shader.contains(&format!("const TOWN_REST: f32 = {REST:?};")));
        let plan = plan(SEED);
        for row in &plan.people {
            let mut last = footing(row, &plan.paths, 0.);
            let mut turned = false;
            for k in 1..6000 {
                let now = footing(row, &plan.paths, k as f32 * 0.04);
                let moved = now.pos.distance(last.pos);
                assert!(moved < 0.16, "{moved} m in a frame at {}", now.pos);
                assert!(now.walked >= last.walked - 1e-3);
                turned |= now.ahead().dot(last.ahead()) < 0.999;
                last = now;
            }
            assert!(turned || row.transform.x_axis.y < 2.);
        }
    }

    #[test]
    fn nobody_cycles_through_a_car() {
        let plan = plan(SEED);
        for bicycle in &plan.cyclists {
            for car in &plan.cars {
                // Cars keep the same timetable.
                let mut car = *car;
                car.motion[0] = KIND_CYCLIST;
                for k in 0..4000 {
                    let [a, b] = [bicycle, &car].map(|r| footing(r, &plan.paths, k as f32 * 0.1));
                    let gap = a.pos.distance(b.pos);
                    assert!(
                        gap > 3. || a.fade.min(b.fade) < 0.02,
                        "{gap} m at {}",
                        a.pos
                    );
                }
            }
        }
    }

    #[test]
    fn neighbours_look_nothing_alike() {
        let town = Town::new(&plan(SEED));
        for (i, a) in town.souls.iter().enumerate() {
            assert!((8..16).contains(&a.body), "a named guest in the street");
            for b in &town.souls[..i] {
                assert_ne!(a.face, b.face);
                if a.party == b.party {
                    assert_ne!(a.body, b.body);
                    assert_ne!(a.home.tint, b.home.tint);
                }
            }
        }
    }

    #[test]
    fn a_walk_through_town_meets_people_gently() {
        let (plan, rack) = (plan(SEED), rack());
        let mut town = Town::new(&plan);
        let street = plan.people[0].transform.x_axis;
        let street = &plan.paths[street.x as usize..][..street.y as usize];
        let mut last: Vec<(usize, f32, Vec2)> = vec![];
        let mut most = 0;
        for k in 0..1800 {
            let s = (k as f32 * FRAME * 1.6 / 1.35).min(street.len() as f32 - 1.);
            let player = Vec3::from_slice(&street[s as usize]) + Vec3::Y * 1.6;
            let met = town.meet(&rack, player, k as f32 * FRAME);
            let near: Vec<_> = (town.near.iter().zip(&met))
                .map(|(n, p)| (n.row, n.fade, p.motion.pos))
                .collect();
            most = most.max(near.len());
            for (i, p) in met.iter().enumerate() {
                assert!((CAST..WEARER).contains(&p.slot));
                assert!(met[..i].iter().all(|q| q.slot != p.slot));
            }
            for &(row, fade, pos) in near.iter().filter(|_| k > 0) {
                let before = last.iter().find(|l| l.0 == row);
                assert!((fade - before.map_or(0., |l| l.1)).abs() <= FRAME / DISSOLVE + 1e-3);
                // And the cheap figure covers the rest, in the same place.
                let row = &town.rows[row];
                assert!((row.motion[3] + fade - 1.).abs() < 1e-5);
                assert!(
                    footing(row, &plan.paths, k as f32 * FRAME)
                        .pos
                        .xz()
                        .distance(pos)
                        < 0.01
                );
            }
            for l in last.iter().filter(|l| l.1 > 0.1) {
                assert!(near.iter().any(|n| n.0 == l.0), "somebody vanished");
            }
            last = near;
        }
        assert!(most > 4, "an empty street");
    }

    #[test]
    fn nobody_close_is_a_stand_in() {
        let rack = rack();
        for seed in [SEED, 613998, 42, 90210] {
            let plan = plan(seed);
            for (place, lane) in plan.people.iter().enumerate().step_by(3) {
                let player = footing(lane, &plan.paths, 30.).pos + Vec3::Y * 1.6;
                let mut town = Town::new(&plan);
                for time in (0..900).map(|k| 30. + k as f32 * FRAME) {
                    town.meet(&rack, player, time);
                    for (i, f) in town.spots(time).iter().enumerate() {
                        let gap = f.pos.distance(player);
                        if gap > CROWD - 0.5 || f.fade <= 0. {
                            continue;
                        }
                        // Whoever has just come this close may still dissolve.
                        let body = town.near.iter().find(|n| n.row == i && !n.leaving);
                        assert!(
                            body.is_some_and(|n| n.fade >= 1. || gap > 2.5),
                            "town {seed}: {i} is a stand-in {gap} m from {place} at {time}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn nobody_flickers_at_the_edge() {
        let (plan, rack) = (plan(SEED), rack());
        let mut town = Town::new(&plan);
        let still = (town.rows.iter())
            .position(|r| r.transform.x_axis.y < 2.)
            .unwrap();
        let at = footing(&town.rows[still], &plan.paths, 0.).pos;
        let mut changes = 0;
        let mut had = false;
        for k in 0..600 {
            let sway = NEAR[0] + 0.4 * (k as f32 * 0.4).sin();
            town.meet(&rack, at + Vec3::X * sway, k as f32 * FRAME);
            let has = town.near.iter().any(|n| n.row == still && !n.leaving);
            changes += usize::from(has != had);
            had = has;
        }
        assert!(changes <= 1, "changed {changes} times");
    }

    #[test]
    fn people_walk_around_whoever_stands_in_their_way() {
        let (plan, rack) = (plan(SEED), rack());
        for row in (0..plan.people.len()).filter(|&i| plan.people[i].transform.x_axis.y >= 2.) {
            let mut town = Town::new(&plan);
            let start = footing(&plan.people[row], &plan.paths, 40.);
            let walk = start.ahead() * 3.;
            let player = start.pos + vec3(walk.x, 1.6, walk.y);
            for k in 0..240 {
                for p in town.meet(&rack, player, 40. + k as f32 * FRAME) {
                    let gap = p.motion.pos.distance(player.xz());
                    let fine = gap > 0.45 || p.ride.is_some();
                    assert!(fine, "{gap} m from row {row} at {k}");
                }
            }
        }
    }
}
