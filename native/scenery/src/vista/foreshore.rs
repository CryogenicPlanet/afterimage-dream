//! Eroded banks and rooted shoreline communities for undeveloped rivers.
use super::{settlement::Lot, *};
use std::f32::consts::TAU;

// Keys above the grove, verge and quay gardens (20_000..20_704).
// Reserve a fixed block per reach. A removed plant never renumbers its neighbours.
const FIRST: u32 = 24_000;
const REACHES: u32 = 56;

fn wild(f: &Field, p: Vec2) -> f32 {
    1. - fade(0., 0.12, f.town(p))
}

// A bend carries both shores. Bars and scalloped inlets move independently.
// Tighten the sweep on small streams and leave room below the site.
pub(super) fn channel(f: &Field, x: f32, z: f32, w: f32) -> (f32, f32) {
    if f.spec.river < 2. || (f.spec.town >= 0.12 && f.spec.fields.town.is_empty()) {
        return (z, w);
    }
    let left = wild(f, vec2(x, z - w));
    let right = wild(f, vec2(x, z + w));
    if left + right == 0. {
        return (z, w);
    }
    let sample = |pitch: f32, id| value(vec2(x * pitch, 0.), f.seed ^ id) - 0.5;
    let span = w.min(11.) * fade(2., 7., f.spec.river);
    let sweep = span * left.min(right) * (1.06 * sample(0.039, 3671) + 0.31 * sample(0.083, 7823));
    let bar = 0.53 * sample(0.052, 1091) - 0.066;
    let shape = |id| {
        span * (bar
            + 0.48 * sample(0.109, id)
            + 0.17 * sample(0.251, id + 1)
            + 0.061 * sample(0.57, id + 2))
        .clamp(-0.40, 0.34)
    };
    let a = z - w + sweep - left * shape(13241);
    let room = (f.site.center.y - f.site.half.y - 4.68 - z - w).max(0.1);
    let rise = sweep + right * shape(6181);
    let b = z + w + rise / (1. + rise.max(0.) / room);
    ((a + b) * 0.5, (b - a) * 0.5)
}

// Replace the uniform lip between the submerged apron and upland with a
// low bench alternating with steeper cuts. Sculpting and floods happen later.
pub(super) fn shelf(f: &Field, p: Vec2, bank: f32, y: f32) -> f32 {
    if f.spec.river < 2. || !(-4.5..6.4).contains(&bank) {
        return y;
    }
    let free = wild(f, p);
    if free == 0. {
        return y;
    }
    let cut = value(p * 0.103, f.seed ^ 1122);
    let detritus = 0.56 * (value(p * 0.34, f.seed ^ 3786) - 0.5)
        + 0.31 * (value(p * 0.79, f.seed ^ 8113) - 0.5);
    let slope = 0.185 * bank + fade(-0.4, 2.16, bank) * cut * cut * 0.97;
    let weight = fade(-1.84, -0.62, bank) * (1. - fade(2.2, 6.4, bank));
    let beach = blend(y, slope + detritus, weight);
    // Gravel spits use the same triangles for footfalls, depth and current.
    let bar = fade(0.47, 0.83, value(p * vec2(0.102, 0.057), f.seed ^ 1444));
    let toe = fade(-4.5, -1.48, bank) * (1. - fade(-0.5, 1.2, bank));
    let deposit = (0.19 + 0.099 * bank + detritus * 0.61).max(beach);
    blend(
        y,
        blend(beach, deposit, toe * bar * fade(4., 9., f.spec.river)),
        free,
    )
}

struct Shore<'a> {
    f: &'a Field<'a>,
    grid: &'a mut Grid,
    out: &'a mut Vec<Instance>,
    lots: &'a [Lot],
    moved: Vec<Lot>,
}

impl Shore<'_> {
    fn clear(&self, p: Vec2, r: f32) -> bool {
        p.length() + r < 112.
            && self.f.site.distance(p) > r + 0.33
            && self.f.town(p) < 0.12
            && !self
                .lots
                .iter()
                .chain(&self.moved)
                .any(|l| l.contains(p, r))
    }

    // Intersect the current water plane with the *emitted* triangles. A
    // brush may cut a different shoreline, strand the bar or drown it.
    fn edge(&self, x: f32, side: f32) -> Option<(Vec2, Vec2)> {
        let bank = |x| {
            let (z, w) = self.f.river(x);
            vec2(x, z + side * w)
        };
        let (mid, half) = self.f.river(x);
        let p = vec2(x, mid + side * half);
        if !self.clear(p, 0.42) {
            return None;
        }
        let mut wet = p - Vec2::Y * side * (half * 0.78).min(3.79);
        let mut dry = p + Vec2::Y * side * 2.75;
        let level = self.f.sea;
        if self.grid.sample(wet) >= level - 0.04 || self.grid.sample(dry) <= level + 0.08 {
            return None;
        }
        for _ in 0..6 {
            let q = wet.midpoint(dry);
            if self.grid.sample(q) < level {
                wet = q;
            } else {
                dry = q;
            }
        }
        Some((
            wet.midpoint(dry),
            (bank(x + 1.18) - bank(x - 1.18)).normalize(),
        ))
    }

    // A single root per address. Grouping applies edits to the box, whose
    // bottom is often below the soil. Restore the root after scaling or moving.
    fn root(&mut self, key: u32, piece: Piece, transform: Mat4, color: u32, seed: f32) {
        let base = transform.w_axis;
        let p = vec2(base.x, base.z);
        let (origin, half) = piece.size();
        let extent = district::span(transform, half) + transform.transform_vector3(origin).abs();
        if !self.clear(p, extent.x.max(extent.z)) {
            return;
        }
        let w = transform.x_axis.length();
        let (kind, radius, shade) = match piece {
            Piece::Rock(_) => (
                "rock",
                w * 1.24 + 0.42,
                if w < 0.26 { -0.39 } else { -0.83 },
            ),
            Piece::Broadleaf(_) => ("tree", w + 0.35, -0.58),
            _ => ("grass", w + 0.35, -0.21),
        };
        let mark = self.grid.mark(self.out);
        self.out.push(Instance {
            piece,
            transform,
            color,
            seed,
            course: [0.; 2],
            motion: [0.; 4],
        });
        self.grid.light(p, radius, shade);
        self.grid.group(mark, self.f, self.out, kind, key, p);
        if self.f.spec.districts.is_empty() || self.grid.invalid.is_some() {
            return;
        }
        let lot = self.grid.parcels.last_mut().unwrap();
        let Some(i) = self.out[lot.range.clone()].first_mut() else {
            return;
        };
        let root = i.transform.w_axis;
        let mut q = vec2(root.x, root.z);
        if i.motion[2] != 0. {
            // The leaning canopy rotates about its stem. Allow for the extra
            // swept radius if an edit also brings it near a track or deck.
            let site = self.f.site;
            let center = vec2(lot.center.x, lot.center.z);
            let half = vec2(lot.half.x, lot.half.z);
            let radius = (half + (center - q).abs()).length() + 0.2;
            if let Some([x, width, _]) = site.corridor
                && (q.x - x).abs() < width + radius
            {
                q.x = x + (q.x - x).signum() * (width + radius);
            }
            let gap = q - site.center;
            let extent = site.half + radius;
            if gap.abs().cmplt(extent).all() {
                q.y = site.center.y + gap.y.signum() * extent.y;
            }
            if q.length() > 123. {
                self.grid.invalid = Some("Spinning the plant here would leave the landscape.");
                return;
            }
            i.motion[0] = q.x;
            i.motion[1] = q.y;
        }
        let lift = self
            .f
            .spec
            .districts
            .iter()
            .rev()
            .filter(|d| d.matches(kind, key, p))
            .find_map(|d| d.samples.get(&key).unwrap_or(&d.patch).lift)
            .unwrap_or(0.);
        let y = |p| sample_height(&self.grid.part.vertices, p);
        let offset = (y(q) - y(p)) + (base.y - root.y) + lift;
        lot.center += vec3(q.x - root.x, offset, q.y - root.z);
        i.transform.w_axis = vec3(q.x, root.y + offset, q.y).extend(1.);
        self.grid.lighting.last_mut().unwrap().0 = q;
    }

    fn reach(&mut self, slot: u32, x: f32, side: f32, seed: u32) {
        let Some((edge, along)) = self.edge(x, side) else {
            return;
        };
        let inland = side * along.perp();
        let f = self.f;
        let r = |j| noise(seed ^ j);
        let key = FIRST + 64 * slot;
        let rock = f.spec.rocks * wild(f, edge);
        let scale = (f.spec.river * 0.11).min(1.);
        let outcrop = r(0) < 0.29 * rock;
        let bright = r(1);
        let angle = -along.y.atan2(along.x);
        // A broken ledge and its apron of smaller, flatter stones, with
        // occasional isolated cobbles on the submerged part of the bar.
        if outcrop || r(2) < rock * 0.71 {
            let radius = if outcrop {
                1.55 + 1.16 * r(3)
            } else {
                0.51 + 0.68 * r(3)
            } * scale;
            let drift = if r(4) < 0.5 { 1. } else { -1. };
            for j in 0..15 {
                let v = |n| r(73 + j * 23 + n);
                let t = j as f32 * 0.125;
                let gravel = j >= 9;
                let q = if gravel {
                    edge + along * (3.97 * v(0) - 1.97) + inland * (1.07 * v(1) - 0.48)
                } else if j == 0 {
                    edge + inland * (0.31 - r(5) * 2.84)
                } else {
                    edge + along * (drift * radius * t * 1.35 + 2.4 * (v(0) - 0.5))
                        + inland * ((1.74 * v(1) - 0.66 - 1.95 * t) * scale)
                };
                let y = self.grid.sample(q);
                let width = if gravel {
                    0.068 + 0.19 * v(2)
                } else if j == 0 {
                    radius
                } else {
                    (0.19 + (0.28 + radius * 0.49) * v(2)) * (1. - 0.57 * t)
                };
                let height = width * (0.35 + 0.54 * v(3));
                let (z, _) = f.river(q.x);
                if !(-0.72..1.18).contains(&(y - f.sea))
                    || y + height < f.sea - 0.27
                    || (q.y - z).abs() < 1.95 * width + 0.68
                {
                    continue;
                }
                let size = vec3(width, height, width * (0.46 + 0.45 * v(4)));
                let tint =
                    [0x63635f, 0x757570, 0x908b7d, 0x96968d][((v(5) + bright) * 1.99) as usize];
                let transform = Mat4::from_scale_rotation_translation(
                    size,
                    Quat::from_rotation_y(angle + v(7) * 0.96 - 0.48),
                    vec3(q.x, y - height * 0.18, q.y),
                );
                self.root(
                    key + j,
                    Piece::Rock((v(6) * 2.999) as u8),
                    transform,
                    tint,
                    v(8),
                );
            }
        }
        let growth = f.forest(edge) * wild(f, edge);
        if growth == 0. {
            return;
        }
        if !outcrop && r(6) < 0.19 * growth {
            self.snag(key + 15, edge, along, inland, seed);
        }
        // Colonies share a bloom colour and sun exposure, with a wet fringe
        // of sedges, larger ferns and a few low woody crowns above them.
        let mass = value(edge * 0.133, f.seed ^ 98257);
        let hue = if r(7) < 0.72 { 0.98 } else { 0.49 };
        let flowers = r(8) < 0.42;
        let seed_heads = r(9) < 0.44;
        let near = 1. - fade(58., 101., edge.length());
        for j in 0..32 {
            let v = |n| r(400 + j * 21 + n);
            let group = j % 4;
            let centre = along * ((r(61 + group) - 0.5) * 4.6)
                + inland
                    * if group == 3 {
                        0.01
                    } else {
                        3.26 * r(66 + group).powi(2) + 0.28
                    };
            let q = edge + centre + along * (v(0) - 0.5) * 2.35 + inland * (v(1) - 0.5) * 1.58;
            let y = self.grid.sample(q);
            let h = y - f.sea;
            let (mid, half) = f.river(q.x);
            let cross = (q.y - mid).abs();
            let density = f.forest(q) * wild(f, q) * (0.52 + 0.48 * near);
            if v(2) >= density * (0.32 + mass * 1.33)
                || !(-0.245..1.65).contains(&h)
                || (cross - half).abs() > 5.3
            {
                continue;
            }
            // The last addresses fill the gaps with first-year growth.
            let seedling = j >= 26;
            let scrub = j < 3
                && cross > 1.65
                && h > 0.059
                && v(3) < f.spec.canopy * 1.38
                && f.site.distance(q) > f.spec.clearing + 1.1;
            // Height follows spread. A few old crowns stand among many young
            // ones, and low shrubs keep their leaves close to the ground.
            let (piece, width, tall, tint) = if scrub {
                let width = 0.81 + 0.93 * v(5) * v(4);
                (
                    Piece::Broadleaf(2),
                    width,
                    width * (0.66 + 0.31 * v(6)),
                    v(7),
                )
            } else if seedling {
                let width = 0.22 + 0.23 * v(5);
                (
                    Piece::Reed(if v(3) < 0.72 { 0 } else { 1 }),
                    width,
                    width * (0.61 + 0.47 * v(6)) - h.min(0.),
                    v(7),
                )
            } else if h < -0.078 || (seed_heads && v(3) < 0.39) {
                (
                    Piece::Reed(0),
                    0.45 + 0.64 * v(5),
                    0.16 + 0.33 * v(6) - h.min(0.),
                    v(7),
                )
            } else if flowers && h >= 0. && (group == 0 || (group == 1 && r(10) < 0.57)) {
                (Piece::Reed(2), 0.21 + 0.17 * v(5), 0.40 + 0.42 * v(6), hue)
            } else {
                let width = 0.43 + 0.83 * v(5).powf(1.6);
                (Piece::Reed(1), width, width * (0.53 + 0.36 * v(6)), v(7))
            };
            let light = 0.16 + 0.41 * bright + 0.33 * v(8);
            let channel = |shift: u32, gain: f32| {
                let c = ((f.spec.leaves >> shift) & 255) as f32;
                ((c * (0.54 + gain * light)).min(255.) as u32) << shift
            };
            // Fronds stay cool near the water. A few exposed, mature
            // colonies dry together, including their outer seed heads.
            let straw = fade(0.50, 0.91, r(75 + group) * 0.68 + v(14) * 0.32)
                * fade(-0.09, 0.45, h);
            let color = channel(16, 0.84 + 1.65 * straw)
                | channel(8, 1.20 - 0.23 * straw)
                | channel(0, 0.61 - 0.18 * straw);
            let size = vec3(width, tall, width * (0.64 + 0.36 * v(9)));
            let lean = (along * (v(11) - 0.5) - inland * v(12)) * tall * 0.51;
            let mut transform = Mat4::from_scale_rotation_translation(
                size,
                Quat::from_rotation_y(TAU * v(10)),
                vec3(q.x, y - 0.033, q.y),
            );
            transform.y_axis.x = lean.x;
            transform.y_axis.z = lean.y;
            self.root(key + 16 + j, piece, transform, color, tint);
        }
    }

    // Two contact points set the pitch of the weathered trunk. The broken
    // branches, exposed heartwood and contact shadows all move as one tree.
    fn snag(&mut self, key: u32, edge: Vec2, along: Vec2, inland: Vec2, seed: u32) {
        let r = |i: u32| noise(seed ^ (931 + i));
        let dir = along * if r(0) < 0.5 { -1. } else { 1. };
        let len = 2.26 + 1.87 * r(1);
        let a = edge - dir * (len * 0.5) + inland * (0.21 + 0.93 * r(2));
        let b = edge + dir * (len * 0.5) - inland * (0.18 + 0.93 * r(3));
        let radius = 0.104 + 0.094 * r(4);
        let start = self.grid.sample(a) + radius * 0.49;
        let end = self.grid.sample(b) + radius * 0.39;
        if !(-0.02..0.95).contains(&(start - self.f.sea))
            || !(-0.31..0.3).contains(&(end - self.f.sea))
        {
            return;
        }
        let samples = [0., 0.25, 0.5, 0.75, 1.];
        for t in samples {
            let p = a.lerp(b, t);
            if !self.clear(p, 0.89)
                || self.f.site.distance(p) < self.f.spec.clearing
                || self.f.forest(p) <= 0.
                || (self.f.river(p.x).0 - p.y).abs() < 1.48
                || (self.grid.sample(p) - blend(start, end, t)).abs() > radius + 0.22
            {
                return;
            }
        }
        let mark = self.grid.mark(self.out);
        let butt = vec3(a.x, start, a.y);
        let tip = vec3(b.x, end, b.y);
        let axis = (tip - butt).normalize();
        let mut limb = |p: Vec3, q: Vec3, diameter: f32, color, tapered: bool| {
            let d = q - p;
            let (piece, width) = if tapered {
                (Piece::Spire, diameter * 0.5)
            } else {
                (Piece::Post, diameter)
            };
            self.out.push(Instance {
                piece,
                transform: Mat4::from_scale_rotation_translation(
                    vec3(width, d.length(), width),
                    Quat::from_rotation_arc(Vec3::Y, d.normalize()),
                    p.lerp(q, 0.5),
                ),
                color,
                seed: 0.,
                course: [0.; 2],
                motion: [0.; 4],
            });
        };
        let lateral = axis.cross(Vec3::Y).normalize();
        let joint = butt.lerp(tip, 0.54) + (Vec3::Y * 0.72 + lateral * 0.46) * radius;
        limb(butt, joint + axis * 0.053, radius * 2., 0x48311f, false);
        limb(joint, tip, radius * 1.62, 0x48342a, false);
        limb(
            butt - axis * 0.014,
            butt + axis * 0.023,
            radius * 1.56,
            0xb28660,
            false,
        );
        limb(
            tip - axis * 0.03,
            tip + axis * 0.008,
            radius * 1.27,
            0x936a44,
            false,
        );
        // Raised broken flutes, staggered around the bark.
        for i in 0..6 {
            let (u, v) = (i as f32 * 2.40 + 0.16).sin_cos();
            let radial = (lateral * u + Vec3::Y * v.abs()) * radius;
            let (p, q, s) = if i % 2 == 0 {
                (butt, joint, 1.)
            } else {
                (joint, tip, 0.81)
            };
            let bark = [0x362518, 0x704a33, 0x523424][(i / 2) as usize];
            limb(
                p.lerp(q, 0.15 * r(71 + i)) + radial * s * 0.91,
                p.lerp(q, 1. - 0.27 * r(81 + i)) + radial * s,
                radius * (0.35 + 0.29 * r(91 + i)),
                bark,
                true,
            );
        }
        for i in 0..4 {
            let (a, b) = if i < 2 { (butt, joint) } else { (joint, tip) };
            let p = a.lerp(b, 0.13 + (i % 2) as f32 * 0.36 + 0.24 * r(6 + i));
            let v = Vec3::Y * (0.15 + r(16 + i) * 0.36)
                + axis * (0.18 + 0.3 * r(26 + i))
                + lateral * (r(36 + i) - 0.5);
            limb(p, p + v, radius * (0.57 + 0.42 * r(46 + i)), 0x493124, true);
        }
        for t in samples {
            self.grid.light(a.lerp(b, t), 0.93, -0.39);
        }
        self.grid
            .group(mark, self.f, self.out, "tree", key, a.midpoint(b));
    }
}

pub(super) fn scatter(f: &Field, grid: &mut Grid, lots: &[Lot], out: &mut Vec<Instance>) {
    if f.spec.river < 2.
        || (f.spec.town >= 0.12 && f.spec.fields.town.is_empty())
        || (f.spec.forest == 0. && f.spec.fields.forest.is_empty() && f.spec.rocks == 0.)
    {
        return;
    }
    // Reserved lots stay reserved after a move. Also avoid the new footprint
    // and the full sweep of a spinning bridge or relocated building.
    let mut moved = Vec::new();
    if !f.spec.districts.is_empty() {
        for lot in &grid.parcels {
            if lot.range.is_empty()
                || !matches!(lot.kind, "building" | "bridge" | "lamp" | "bench")
                || !f
                    .spec
                    .districts
                    .iter()
                    .any(|d| d.matches(lot.kind, lot.key, lot.base))
            {
                continue;
            }
            let center = vec2(lot.center.x, lot.center.z);
            let half = vec2(lot.half.x, lot.half.z);
            let [x, z, spin, _] = out[lot.range.start].motion;
            if spin == 0. {
                moved.push(Lot { center, half });
            } else {
                let pivot = vec2(x, z);
                moved.push(Lot {
                    center: pivot,
                    half: Vec2::splat(((center - pivot).abs() + half).length()),
                });
            }
        }
    }
    let mut shore = Shore {
        f,
        grid,
        out,
        lots,
        moved,
    };
    for slot in 0..2 * REACHES {
        let seed = f.seed ^ (slot * 109931 + 981327);
        let x =
            ((slot % REACHES) as f32 - 0.5 * REACHES as f32 + 0.16 + 0.68 * noise(seed ^ 99)) * 3.7;
        let side = if slot < REACHES { -1. } else { 1. };
        shore.reach(slot, x, side, seed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn site() -> Site {
        Site::new(Vec2::ZERO, vec2(24., 17.), 11.85)
    }

    fn river() -> Landscape {
        Landscape {
            seed: Some(613998),
            town: 0.,
            forest: 0.91,
            canopy: 0.37,
            rocks: 0.87,
            relief: 0.28,
            river: 10.,
            ..Default::default()
        }
    }

    fn bank(v: &Vista) -> impl Iterator<Item = &Parcel> {
        v.parcels
            .iter()
            .filter(|p| (FIRST..FIRST + 128 * REACHES).contains(&p.key))
    }

    #[test]
    fn banks_diverge_and_the_channel_stays_open() {
        let l = river();
        let town = Landscape {
            town: 1.,
            ..l.clone()
        };
        let v = generate(1, site(), &l).unwrap();
        let mut lo = f32::MAX;
        let mut hi = 0.0f32;
        for x in -95..=95 {
            let x = x as f32;
            let (z, w) = l.river_at(1, site(), x);
            assert!((5.0..=15.5).contains(&w), "width {w} at {x}");
            assert!(site().distance(vec2(x, z + w)) > 3.);
            let (bed, sea) = v.terrain(vec2(x, z)).unwrap();
            assert!(bed < sea.unwrap() - 0.7);
            let (_, straight) = town.river_at(1, site(), x);
            assert!((8.80..11.2).contains(&straight));
            lo = lo.min(w);
            hi = hi.max(w);
        }
        assert!(hi - lo > 4.5, "constant watercourse {lo}..{hi}");
    }

    #[test]
    fn bounded_repeatable_parcels_have_real_roots() {
        let l = river();
        let v = generate(1, site(), &l).unwrap();
        let copy = generate(u32::MAX, site(), &l).unwrap();
        assert_eq!(v.parcels.len(), copy.parcels.len());
        assert_eq!(v.instances.len(), copy.instances.len());
        let mut kinds = [0; 5];
        let mut ids = std::collections::BTreeSet::new();
        for p in bank(&v) {
            assert!(ids.insert(p.id()));
            let ground = v.terrain(p.base).unwrap().0;
            for k in p.range.clone() {
                let i = &v.instances[k];
                assert_eq!(i.transform, copy.instances[k].transform);
                assert_eq!(i.piece, copy.instances[k].piece);
                assert_eq!(i.color, copy.instances[k].color);
                assert!(i.transform.is_finite() && i.transform.determinant() > 0.);
                let q = i.transform.w_axis;
                match i.piece {
                    Piece::Rock(_) => kinds[0] += 1,
                    Piece::Post | Piece::Spire => kinds[1] += 1,
                    Piece::Broadleaf(_) | Piece::Reed(_) => {
                        assert_eq!(p.base, vec2(q.x, q.z));
                        assert!((q.y - ground).abs() < 0.07);
                        if i.piece == Piece::Reed(2) {
                            kinds[2] += 1;
                        } else if matches!(i.piece, Piece::Broadleaf(_)) {
                            kinds[3] += 1;
                        } else if ground < -site().drop {
                            kinds[4] += 1;
                        }
                    }
                    _ => panic!("unexpected shore piece"),
                }
            }
        }
        assert!(kinds.into_iter().all(|n| n > 0), "{kinds:?}");
        assert!(bank(&v).map(|p| p.range.len()).sum::<usize>() <= 2 * REACHES as usize * 55);
    }
    #[test]
    fn water_masks_and_brush_cuts_control_the_habitat() {
        let mut l = river();
        for level in [-36., 36.] {
            l.water = level;
            assert_eq!(bank(&generate(1, site(), &l).unwrap()).count(), 0);
        }
        l.water = 0.;
        l.forest = 0.;
        let bare = generate(1, site(), &l).unwrap();
        assert!(bank(&bare).count() > 0 && bank(&bare).all(|p| p.kind == "rock"));
        l.rocks = 0.;
        assert_eq!(bank(&generate(1, site(), &l).unwrap()).count(), 0);
        // Paint one forested strip and overlap it with a town on the east.
        let strip = |start| {
            (0..SIDE * SIDE)
                .map(|i| if i % SIDE > start { 1000 } else { 0 })
                .collect()
        };
        l.fields.forest = strip(13);
        l.fields.town = strip(42);
        let f = Field::new(site(), &l, 1);
        let painted = generate(1, site(), &l).unwrap();
        let q = bank(&painted).next().unwrap().base;
        assert!(
            bank(&painted)
                .all(|p| p.kind != "rock" && f.forest(p.base) > 0. && f.town(p.base) < 0.12)
        );
        l.brushes.push(Brush {
            x: q.x,
            z: q.y,
            radius: 10.,
            rise: -12.,
        });
        let cut = generate(1, site(), &l).unwrap();
        assert!(bank(&cut).any(|p| p.base.distance(q) > 10.));
        assert!(!bank(&cut).any(|p| p.base.distance(q) < 3.));
    }

    #[test]
    fn wild_and_paved_banks_share_a_map_without_reusing_an_address() {
        let mut l = river();
        // East gets paved quay gardens and west gets natural bars.
        l.fields.town = (0..SIDE * SIDE)
            .map(|i| if i % SIDE >= SIDE / 2 { 1000 } else { 0 })
            .collect();
        let v = generate(1, site(), &l).unwrap();
        let mut ids = std::collections::BTreeSet::new();
        assert!(bank(&v).any(|p| p.kind == "grass"));
        assert!(v.parcels.iter().any(|p| p.kind == "lamp" && p.base.x > 0.));
        // Reserve the whole quay garden range even on maps that omit them.
        assert!(bank(&v).all(|p| !(20_000..20_704).contains(&p.key)));
        for p in &v.parcels {
            assert!(ids.insert(p.id()), "reused {}", p.id());
        }
    }

    #[test]
    fn moving_a_plant_keeps_contact_and_hiding_a_log_removes_its_whole_shadow() {
        let mut l = river();
        let v = generate(1, site(), &l).unwrap();
        let log = bank(&v).find(|p| p.range.len() > 1).unwrap();
        l.districts.push(District {
            target: log.id(),
            area: None,
            samples: Default::default(),
            patch: Adjustment {
                hidden: Some(true),
                ..Default::default()
            },
        });
        let hidden = generate(1, site(), &l).unwrap();
        assert_eq!(v.instances.len() - hidden.instances.len(), log.range.len());
        assert!(
            bank(&hidden)
                .find(|p| p.id() == log.id())
                .unwrap()
                .range
                .is_empty()
        );
        let mut lighter = false;
        for (a, b) in v.land.parts[0]
            .vertices
            .iter()
            .zip(&hidden.land.parts[0].vertices)
        {
            if a.uv[1] != b.uv[1] {
                lighter = true;
                assert!(
                    b.uv[1] > a.uv[1] && vec2(a.position[0], a.position[2]).distance(log.base) < 4.
                );
            }
        }
        assert!(lighter);
        let grass = bank(&v)
            .find(|p| p.kind == "grass" && p.base.x.abs() < 23.)
            .unwrap();
        l.districts.push(District {
            target: grass.id(),
            area: None,
            samples: Default::default(),
            patch: Adjustment {
                dx: Some(2.2),
                dz: Some(-1.3),
                lift: Some(0.24),
                yaw: Some(70.),
                scale: Some(1.5),
                spin: Some(40.),
                ..Default::default()
            },
        });
        let edited = generate(1, site(), &l).unwrap();
        let p = bank(&edited).find(|p| p.id() == grass.id()).unwrap();
        let i = edited.instances[p.range.start];
        let root = i.transform.w_axis;
        let q = vec2(root.x, root.z);
        assert!((root.y - edited.terrain(q).unwrap().0 - 0.24).abs() < 0.05);
        assert_eq!([root.x, root.z], [i.motion[0], i.motion[1]]);
    }

    #[test]
    fn shoreline_solids_leave_the_open_channel_clear() {
        for (seed, width) in [(2, 2.), (9917, 5.), (613998, 10.)] {
            let l = Landscape {
                seed: None,
                canopy: 1.,
                forest: 1.,
                rocks: 1.,
                river: width,
                ..river()
            };
            let map = generate(seed, site(), &l).unwrap();
            let mut without = generate(seed, site(), &l).unwrap();
            without.parcels.retain(|p| p.key < FIRST);
            assert!(bank(&map).next().is_some());
            for k in -330..=330 {
                let x = k as f32 * 0.2;
                let q = vec2(x, l.river_at(seed, site(), x).0);
                if without.ground(q, 0., true).is_some() {
                    assert!(
                        map.ground(q, 0., true).is_some(),
                        "blocked centre {seed} {q:?}"
                    );
                }
            }
        }
    }
}
