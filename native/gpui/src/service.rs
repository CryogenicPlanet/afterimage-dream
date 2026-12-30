//! A table remains one instanced recipe until the first exposed setting
//! moves. Store the impulse in table coordinates, never a draw index or a
//! world-space copy. Rebuilds, layer changes and undo use the same clock.
use super::*;
use crate::{
    game::{DT, Game},
    scenery_edit::Alteration,
};
use dream_scenery::{TableItem, TablePart as Part, table_items};
use glam::Vec3Swizzles;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, sync::Arc};

#[path = "service/contact.rs"]
mod contact;
pub(crate) use contact::{ImpulseMap, SweepLeg};

// A full service has 72 pieces. Bound both the retained motion records and
// the extra draws across a room full of user-placed tables. No Jolt slots.
const LIMIT: usize = 384;
const SHARDS: usize = 5;
// Socket n owns the stem or intact setting at n * STRIDE, followed by its shards.
const STRIDE: usize = 1 + SHARDS;
const TABLE_CANDLES: u8 = 4;

fn shard(velocity: Vec3, i: usize) -> (f32, Vec3) {
    let angle = i as f32 * TAU / SHARDS as f32;
    (
        angle,
        velocity * (0.66 + hash(i) * 0.43) + radial(angle) * 0.87,
    )
}

fn kicked_part(part: Part, broken: bool) -> Part {
    match part {
        Part::Candle(ci, _) => Part::Candle(ci, false),
        Part::Glass(_) => if broken { Part::Stem } else { Part::Glass(false) },
        other => other,
    }
}

fn wine_pose(frame: Mat4, index: usize, item: TableItem, wine: Vec2) -> Mat4 {
    let pos = item.at + Vec3::Y * 0.002 + xz(wine.normalize_or_zero(), 0.) * 0.075;
    frame
        * at(pos, crate::data::bearing(wine))
        * Mat4::from_scale(vec3(0.86 + hash(index) * 0.4, 1., 0.67 + wine.length() * 0.12))
}

#[derive(Clone, Copy)]
pub(crate) enum ContactTarget<'a> {
    Fixture(&'a str),
    Prop(&'a Arc<()>),
}

pub(crate) fn record_kicks(patch: &mut Alteration, seed: u32, added: &[Kick]) {
    let spill = patch.spill.get_or_insert_with(|| {
        Box::new(Spill {
            seed,
            kicks: Vec::new(),
            flights: BTreeMap::new(),
        })
    });
    for &k in added {
        if let Some(old) = spill.kicks.iter_mut().find(|old| old.index == k.index) {
            // Only intact pieces can receive another impulse.
            spill.flights.remove(&(k.index as usize * STRIDE));
            *old = k;
        } else {
            spill.kicks.push(k);
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Spill {
    pub(crate) seed: u32,
    kicks: Vec<Kick>,
    // One current flight per socket and fragment, never a log of edits.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    flights: BTreeMap<usize, Flight>,
}

impl Spill {
    pub(crate) fn same_kicks(&self, other: &Self) -> bool {
        self.seed == other.seed && self.kicks == other.kicks
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Flight {
    tick: u32,
    elapsed: f32,
    phase: f32,
    y: f32,
    vy: f32,
    gravity: f32,
}

fn acceleration(gravity: f32, scale: f32) -> f32 {
    if gravity < 0.0001 { 0. } else { 9.81 * gravity / scale }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Kick {
    index: u8,
    tick: u32,
    velocity: Vec3,
    gravity: f32,
    travel: f32,
    spin: f32,
    broken: bool,
    // A later pulse starts at the actual resting pose. Any wine was
    // already spilled at the original socket, in the original direction.
    #[serde(skip_serializing_if = "Option::is_none")]
    start: Option<(Vec3, Quat)>,
    #[serde(skip_serializing_if = "Option::is_none")]
    wine: Option<Vec2>,
}

#[derive(Default)]
pub(crate) struct Response {
    pub changed: bool,
    pub clatter: bool,
    pub clatter_at: Option<Vec3>,
    pub clatter_body: Option<i32>,
    pub glass: Option<Vec3>,
    pub glass_body: Option<i32>,
}

#[derive(Default, Clone)]
pub(crate) struct Service {
    pub(crate) tables: Vec<Table>,
    moving: Vec<Motion>,
}

// The same key is used by flight rebasing and retained here after landing.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Socket(usize);

impl Socket {
    pub(crate) fn item(index: usize) -> Self {
        Self(index * STRIDE)
    }

    pub(crate) fn index(self) -> Option<usize> {
        self.0.is_multiple_of(STRIDE).then_some(self.0 / STRIDE)
    }
}

impl Service {
    pub(super) fn still(&self) -> bool {
        self.moving.is_empty()
    }

    // Draw slots change when another table is scattered or removed. The
    // socket within its own table and the side of the mirror do not.
    pub(crate) fn socket(
        &self,
        (shape, slot): (Shape, usize),
    ) -> Option<(SurfaceOwner, Socket, bool)> {
        self.tables.iter().find_map(|t| {
            let rows = t.rows.iter().enumerate().map(|(i, r)| (Socket::item(i), r));
            rows.chain(t.shards.iter().map(|(key, r)| (*key, r)))
                .find_map(|(key, row)| {
                    if row.shape != shape {
                        return None;
                    }
                    let upper = row.upper.is_some_and(|(j, _)| j == slot);
                    (upper || row.slot == slot).then_some((t.owner, key, upper))
                })
        })
    }

    pub(crate) fn setting_draw(
        &self,
        owner: SurfaceOwner,
        key: Socket,
        upper: bool,
    ) -> Option<(Shape, usize)> {
        let t = self.tables.iter().find(|t| t.owner == owner)?;
        let row = if let Some(i) = key.index() {
            t.rows.get(if t.rows.len() == 1 { 0 } else { i })?
        } else {
            &t.shards.iter().find(|(k, _)| *k == key)?.1
        };
        Some((row.shape, if upper { row.upper?.0 } else { row.slot }))
    }
}

#[derive(Clone)]
pub(crate) struct Table {
    owner: SurfaceOwner,
    pub(crate) seed: u32,
    pub(crate) frame: Mat4,
    inv_frame: Mat4,
    items: Arc<[TableItem]>,
    bounds: [Vec3; 2],
    // One combined receiver before impact, one per socket afterwards.
    rows: Vec<Row>,
    shards: Vec<(Socket, Row)>,
    lamps: std::ops::Range<usize>,
    lit_candles: u8,
}

impl Table {
    pub(crate) fn owner(&self) -> SurfaceOwner {
        self.owner
    }

    pub(crate) fn inv_frame(&self) -> Mat4 {
        self.inv_frame
    }

    pub(crate) fn items(&self) -> &[TableItem] {
        &self.items
    }

    pub(crate) fn bounds(&self) -> [Vec3; 2] {
        self.bounds
    }

    pub(crate) fn mirrored(&self) -> bool {
        self.rows.first().is_some_and(|r| r.upper.is_some())
    }
}

#[derive(Clone, Copy)]
struct Row {
    shape: Shape,
    slot: usize,
    alpha: Option<usize>,
    upper: Option<(usize, Option<usize>)>,
}

fn place_setting(b: &mut Batch, part: Part, pose: Mat4, style: Option<&Alteration>) {
    b.setting(part, pose);
    if let Some(patch) = style {
        for (map, alpha) in [(&mut b.opaque, false), (&mut b.alpha, true)] {
            if let Some(inst) = map.get_mut(&Shape::Setting(part, alpha)).and_then(|v| v.last_mut()) {
                patch.apply_surface(inst);
            }
        }
    }
}

impl Row {
    fn alpha_shape(self) -> Shape {
        match self.shape {
            Shape::Setting(p, _) => Shape::Setting(p, true),
            Shape::Recipe(k, s, g, _) => Shape::Recipe(k, s, g, true),
            _ => unreachable!(),
        }
    }

    fn place(b: &mut Batch, part: Part, pose: Mat4, style: Option<&Alteration>) -> Self {
        let shape = Shape::Setting(part, false);
        place_setting(b, part, pose, style);
        Self {
            shape,
            slot: b.opaque[&shape].len() - 1,
            alpha: b.alpha.get(&Shape::Setting(part, true)).map(|v| v.len() - 1),
            upper: None,
        }
    }

    fn mirror(&mut self, b: &Batch) {
        let upper = self.slot + b.opaque[&self.shape].len();
        let alpha = self.alpha.map(|i| i + b.alpha[&self.alpha_shape()].len());
        self.upper = Some((upper, alpha));
    }

    fn places(self) -> impl Iterator<Item = (usize, Option<usize>, Mat4)> {
        std::iter::once((self.slot, self.alpha, Mat4::IDENTITY))
            .chain(self.upper.map(|(i, a)| (i, a, crate::mezzanine::reflect())))
    }

    fn set(self, b: &mut Batch, pose: Mat4) {
        for (i, a, m) in self.places() {
            b.opaque.get_mut(&self.shape).unwrap()[i].transform = m * pose;
            if let Some(slot) = a {
                b.alpha.get_mut(&self.alpha_shape()).unwrap()[slot].transform = m * pose;
            }
        }
    }

    fn hide(self, b: &mut Batch) {
        self.set(b, Mat4::ZERO);
    }
}

#[derive(Clone, Copy)]
struct Motion {
    owner: SurfaceOwner,
    piece: usize,
    row: Row,
    frame: Mat4,
    path: Path,
}

#[derive(Clone, Copy)]
struct PlaceCtx<'a> {
    draw_base: Mat4,
    frame: Mat4,
    owner: SurfaceOwner,
    style: Option<&'a Alteration>,
    now: Option<u32>,
}

impl Hotel {
    // Called inside transformed(), before binding surfaces and applying
    // finish. Built-in, authored and player-placed tables share this path.
    pub(crate) fn set_table(
        &mut self,
        owner: SurfaceOwner,
        patch: &Alteration,
        edit: Mat4,
        starts: &BTreeMap<Shape, usize>,
        first_lamp: usize,
    ) {
        let first = Shape::Recipe("table", 0, 0, false);
        let last = Shape::Recipe("table", u32::MAX, u32::MAX, true);
        let Some((&shape, draws)) = self
            .room
            .opaque
            .range(first..=last)
            .find(|(k, v)| v.len() > starts.get(k).copied().unwrap_or(0))
        else {
            return;
        };
        let Shape::Recipe(_, seed, g, _) = shape else {
            unreachable!()
        };
        let base = draws.last().unwrap().transform;
        let frame = edit * base;
        let items: Arc<[TableItem]> = Arc::from(table_items(seed));
        let mut table = Table {
            owner,
            seed,
            frame,
            inv_frame: frame.inverse(),
            bounds: contact::intact_table_bounds(&items),
            items: items.clone(),
            rows: Vec::new(),
            shards: Vec::new(),
            lamps: first_lamp..self.lamps.len(),
            lit_candles: TABLE_CANDLES,
        };
        let Some(spill) = &patch.spill else {
            let alpha_key = Shape::Recipe("table", seed, g, true);
            table.rows.push(Row {
                shape,
                slot: draws.len() - 1,
                alpha: self.room.alpha.get(&alpha_key).map(|v| v.len() - 1),
                upper: None,
            });
            self.service.tables.push(table);
            return;
        };
        for (map, alpha) in [(&mut self.room.opaque, false), (&mut self.room.alpha, true)] {
            let key = Shape::Recipe("table", seed, g, alpha);
            let rows = map.get_mut(&key).unwrap();
            rows.pop();
            if rows.is_empty() {
                map.remove(&key);
            }
        }
        let ctx = PlaceCtx { draw_base: base, frame, owner, style: None, now: None };
        let (rows, shards, candles, lit) = self.split_table(ctx, seed, &items, spill);
        table.rows = rows;
        table.shards = shards;
        table.lit_candles = lit;
        if candles > 0 {
            for lamp in &mut self.lamps[first_lamp..] {
                lamp.intensity *= lit as f32 / candles as f32;
            }
        }
        let table_idx = self.service.tables.len();
        self.service.tables.push(table);
        let base_inv = base.inverse();
        let mut refit = Vec::new();
        self.mark_on_plate(table_idx, base, base_inv, None, None, &mut refit);
        self.refresh_table_bounds(table_idx, base_inv);
    }

    fn split_table(
        &mut self,
        ctx: PlaceCtx<'_>,
        seed: u32,
        items: &[TableItem],
        spill: &Spill,
    ) -> (Vec<Row>, Vec<(Socket, Row)>, u8, u8) {
        place_setting(&mut self.room, Part::Base(seed), ctx.draw_base, ctx.style);
        let mut rows = Vec::with_capacity(items.len());
        let mut shards = Vec::new();
        let (mut candles, mut lit) = (0u8, 0u8);
        for (i, &item) in items.iter().enumerate() {
            let kick = spill.kicks.iter().find(|k| k.index as usize == i);
            if matches!(item.part, Part::Candle(..)) {
                candles += 1;
                lit += u8::from(kick.is_none());
            }
            if let Some(&k) = kick {
                let row = self.launch_kicked(ctx, item, k, spill, true, &mut shards);
                rows.push(row);
            } else {
                let pose = transform(item.at, Vec3::splat(item.scale), item.rotation);
                rows.push(Row::place(&mut self.room, item.part, ctx.draw_base * pose, ctx.style));
            }
        }
        (rows, shards, candles, lit)
    }

    fn launch_kicked(
        &mut self,
        ctx: PlaceCtx<'_>,
        item: TableItem,
        k: Kick,
        spill: &Spill,
        emit_wine: bool,
        shards_out: &mut Vec<(Socket, Row)>,
    ) -> Row {
        let i = k.index as usize;
        if emit_wine
            && matches!(item.part, Part::Glass(_))
            && let Some(wine) = k.wine
        {
            place_setting(&mut self.room, Part::Wine, wine_pose(ctx.draw_base, i, item, wine), ctx.style);
        }
        let (at, rotation) = k.start.unwrap_or((item.at, item.rotation));
        let placed = TableItem { part: kicked_part(item.part, k.broken), at, rotation, ..item };
        let piece = i * STRIDE;
        let row = self.toss(ctx, placed, k, spill, piece);
        if k.broken {
            for j in 0..SHARDS {
                let (angle, velocity) = shard(k.velocity, j);
                let sh = TableItem {
                    part: Part::Shard,
                    at: at + rotation * Vec3::Y * 0.098,
                    rotation: rotation * Quat::from_rotation_y(angle),
                    scale: 1.,
                };
                let key = Socket(piece + 1 + j);
                let srow = self.toss(ctx, sh, Kick { velocity, spin: k.spin + angle, ..k }, spill, key.0);
                shards_out.push((key, srow));
            }
        }
        row
    }

    fn toss(&mut self, ctx: PlaceCtx<'_>, item: TableItem, k: Kick, spill: &Spill, piece: usize) -> Row {
        let row = Row::place(&mut self.room, item.part, ctx.draw_base, ctx.style);
        let mesh = self.room.source(row.shape).unwrap();
        let path = Path::new(item, k, ctx.frame, &mesh, spill.flights.get(&piece).copied());
        let t = ctx.now.map_or(path.end, |tick| path.age(tick).min(path.end));
        row.set(&mut self.room, ctx.draw_base * path.pose(t));
        self.service.moving.push(Motion {
            owner: ctx.owner,
            piece,
            row,
            frame: ctx.frame,
            path,
        });
        row
    }

    // A fork or napkin that lands on a plate rests on the porcelain.
    // Re-evaluate moving and settled kicked pieces so later plate kicks match rebuild().
    fn mark_on_plate(
        &mut self,
        table_idx: usize,
        draw_base: Mat4,
        draw_base_inv: Mat4,
        now: Option<u32>,
        spill: Option<&Spill>,
        refit: &mut Vec<(Shape, usize)>,
    ) {
        let owner = self.service.tables[table_idx].owner;
        let plates: Vec<Vec3> = self.service.tables[table_idx]
            .rows
            .iter()
            .enumerate()
            .filter(|(_, r)| r.shape == Shape::Setting(Part::Plate, false))
            .map(|(idx, r)| {
                self.service
                    .moving
                    .iter()
                    .find(|m| m.owner == owner && m.piece == idx * STRIDE)
                    .map_or_else(
                        || (draw_base_inv * self.room.opaque[&r.shape][r.slot].transform).w_axis.truncate(),
                        |m| m.path.pose(m.path.end).w_axis.truncate(),
                    )
            })
            .collect();
        let sits_on = |p: Vec3| {
            plates
                .iter()
                .any(|q| (q.y - p.y).abs() < 0.13 && q.xz().distance(p.xz()) < 0.165)
        };
        for m in &mut self.service.moving {
            if m.owner != owner || m.path.item.part == Part::Plate || m.path.flight.gravity == 0. {
                continue;
            }
            let p = m.path.pose(m.path.end).w_axis.truncate();
            let on = sits_on(p);
            if m.path.on_plate != on {
                m.path.on_plate = on;
                let t = now.map_or(m.path.end, |tick| m.path.age(tick).min(m.path.end));
                m.row.set(&mut self.room, draw_base * m.path.pose(t));
                for (slot, _, _) in m.row.places() {
                    refit.push((m.row.shape, slot));
                }
            }
        }
        let Some(spill) = spill else {
            return;
        };
        let table = &self.service.tables[table_idx];
        if table.rows.len() <= 1 {
            return;
        }
        let frame = table.frame;
        let items = table.items.clone();
        let rows = table.rows.clone();
        let shards = table.shards.clone();
        let mut sync_settled = |piece: usize, row: Row, placed: TableItem, kick: Kick| {
            if self.service.moving.iter().any(|m| m.owner == owner && m.piece == piece) {
                return;
            }
            let Some(mesh) = self.room.source(row.shape) else {
                return;
            };
            let mut path = Path::new(placed, kick, frame, &mesh, spill.flights.get(&piece).copied());
            if path.flight.gravity == 0. {
                return;
            }
            let p = path.pose(path.end).w_axis.truncate();
            path.on_plate = sits_on(p);
            let target = draw_base * path.pose(path.end);
            let current = self.room.opaque[&row.shape][row.slot].transform;
            if (current.w_axis - target.w_axis).length_squared() > 1e-10 {
                row.set(&mut self.room, target);
                for (slot, _, _) in row.places() {
                    refit.push((row.shape, slot));
                }
            }
        };
        for &k in &spill.kicks {
            let i = k.index as usize;
            let Some(&item) = items.get(i) else {
                continue;
            };
            if item.part == Part::Plate {
                continue;
            }
            let (at, rotation) = k.start.unwrap_or((item.at, item.rotation));
            let placed = TableItem { part: kicked_part(item.part, k.broken), at, rotation, ..item };
            let piece = i * STRIDE;
            sync_settled(piece, rows[i], placed, k);
            if k.broken {
                for j in 0..SHARDS {
                    let key = Socket(piece + 1 + j);
                    let Some(&(_, srow)) = shards.iter().find(|(s, _)| *s == key) else {
                        continue;
                    };
                    let (angle, velocity) = shard(k.velocity, j);
                    let sh = TableItem {
                        part: Part::Shard,
                        at: at + rotation * Vec3::Y * 0.098,
                        rotation: rotation * Quat::from_rotation_y(angle),
                        scale: 1.,
                    };
                    sync_settled(key.0, srow, sh, Kick { velocity, spin: k.spin + angle, ..k });
                }
            }
        }
    }

    fn refresh_table_bounds(&mut self, table_idx: usize, draw_base_inv: Mat4) {
        let table = &self.service.tables[table_idx];
        if table.rows.len() == 1 {
            self.service.tables[table_idx].bounds = contact::intact_table_bounds(&table.items);
            return;
        }
        let owner = table.owner;
        let (mut lo, mut hi) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
        for (i, &item) in table.items.iter().enumerate() {
            let row = table.rows[i];
            if row.shape == Shape::Setting(Part::Stem, false) {
                continue;
            }
            let local_pose = self
                .service
                .moving
                .iter()
                .find(|m| m.owner == owner && m.piece == i * STRIDE)
                .map_or_else(
                    || draw_base_inv * self.room.opaque[&row.shape][row.slot].transform,
                    |m| m.path.pose(m.path.end),
                );
            let [a, b] = contact::volume_bounds(item.part, local_pose);
            lo = lo.min(a);
            hi = hi.max(b);
        }
        self.service.tables[table_idx].bounds = [lo, hi];
    }

    fn mirror_new_draws(
        &mut self,
        table_idx: usize,
        first_motion: usize,
        starts_opaque: &BTreeMap<Shape, usize>,
        starts_alpha: &BTreeMap<Shape, usize>,
    ) {
        let reflect = crate::mezzanine::reflect();
        let mirror_map = |map: &mut BTreeMap<Shape, Vec<Instance>>,
                          starts: &BTreeMap<Shape, usize>|
         -> BTreeMap<Shape, usize> {
            map.iter_mut()
                .filter_map(|(&k, list)| {
                    let start = starts.get(&k).copied().unwrap_or(0);
                    let added = list.len().saturating_sub(start);
                    if added == 0 {
                        return None;
                    }
                    let end = list.len();
                    list.extend_from_within(start..end);
                    for inst in &mut list[end..] {
                        inst.transform = reflect * inst.transform;
                    }
                    Some((k, added))
                })
                .collect()
        };
        let opaque_added = mirror_map(&mut self.room.opaque, starts_opaque);
        let alpha_added = mirror_map(&mut self.room.alpha, starts_alpha);
        let attach = |r: &mut Row| {
            if r.upper.is_none()
                && let Some(&da) = opaque_added.get(&r.shape)
            {
                let ua = r.alpha.map(|a| a + alpha_added.get(&r.alpha_shape()).copied().unwrap_or(0));
                r.upper = Some((r.slot + da, ua));
            }
        };
        let table = &mut self.service.tables[table_idx];
        for r in table.rows.iter_mut().chain(table.shards.iter_mut().map(|(_, r)| r)) {
            attach(r);
        }
        for m in &mut self.service.moving[first_motion..] {
            attach(&mut m.row);
        }
    }

    pub(super) fn apply_service_kicks(
        &mut self,
        table_idx: usize,
        added: &[Kick],
        spill: &Spill,
        patch: &Alteration,
        now: u32,
    ) {
        let t = &self.service.tables[table_idx];
        let (owner, seed, frame, inv_frame, old_lit) = (t.owner, t.seed, t.frame, t.inv_frame, t.lit_candles);
        let items = t.items.clone();
        let lamps = t.lamps.clone();
        let mirrored = t.rows.first().is_some_and(|r| r.upper.is_some());
        let ctx = PlaceCtx { draw_base: frame, frame, owner, style: Some(patch), now: Some(now) };
        let first_motion = self.service.moving.len();
        let (mut new_draws, mut refit) = (false, Vec::new());
        let (mut starts_opaque, mut starts_alpha) = (BTreeMap::new(), BTreeMap::new());
        let mark_starts = |room: &Batch| {
            (
                room.opaque.iter().map(|(&k, v)| (k, v.len())).collect(),
                room.alpha.iter().map(|(&k, v)| (k, v.len())).collect(),
            )
        };

        let new_lit = if self.service.tables[table_idx].rows.len() == 1 {
            // Split this single table in place without rebuilding the room.
            new_draws = true;
            (starts_opaque, starts_alpha) = mark_starts(&self.room);
            self.service.tables[table_idx].rows[0].hide(&mut self.room);
            let (rows, shards, _, lit) = self.split_table(ctx, seed, &items, spill);
            self.service.tables[table_idx].rows = rows;
            self.service.tables[table_idx].shards = shards;
            lit
        } else {
            let mut extinguished = 0u8;
            if added.iter().any(|k| {
                let i = k.index as usize;
                self.service.tables[table_idx].rows[i].shape
                    != Shape::Setting(kicked_part(items[i].part, k.broken), false)
                    || k.broken
            }) {
                new_draws = true;
                (starts_opaque, starts_alpha) = mark_starts(&self.room);
            }
            for &k in added {
                let i = k.index as usize;
                let item = items[i];
                let old_row = self.service.tables[table_idx].rows[i];
                if let Part::Candle(ci, _) = item.part
                    && old_row.shape == Shape::Setting(Part::Candle(ci, true), false)
                {
                    extinguished += 1;
                }
                let part = kicked_part(item.part, k.broken);
                let (at, rotation) = k.start.unwrap_or((item.at, item.rotation));
                if old_row.shape == Shape::Setting(part, false) {
                    let placed = TableItem { part, at, rotation, ..item };
                    let mesh = self.room.source(old_row.shape).unwrap();
                    let path = Path::new(placed, k, frame, &mesh, None);
                    old_row.set(&mut self.room, frame * path.pose(path.age(now).min(path.end)));
                    self.service.moving.push(Motion { owner, piece: i * STRIDE, row: old_row, frame, path });
                    for (slot, _, _) in old_row.places() {
                        refit.push((old_row.shape, slot));
                    }
                } else {
                    let emit_wine = old_row.shape == Shape::Setting(Part::Glass(true), false);
                    old_row.hide(&mut self.room);
                    let mut new_shards = Vec::new();
                    let row = self.launch_kicked(ctx, item, k, spill, emit_wine, &mut new_shards);
                    self.service.tables[table_idx].rows[i] = row;
                    self.service.tables[table_idx].shards.extend(new_shards);
                }
            }
            old_lit.saturating_sub(extinguished)
        };

        let plate_moved = added
            .iter()
            .any(|k| items.get(k.index as usize).is_some_and(|it| it.part == Part::Plate));
        self.mark_on_plate(
            table_idx,
            frame,
            inv_frame,
            Some(now),
            plate_moved.then_some(spill),
            &mut refit,
        );
        self.refresh_table_bounds(table_idx, inv_frame);

        if old_lit > 0 && new_lit != old_lit && !lamps.is_empty() {
            for lamp in &mut self.lamps[lamps] {
                lamp.intensity *= new_lit as f32 / old_lit as f32;
            }
            self.lamps_changed();
        }
        self.service.tables[table_idx].lit_candles = new_lit;

        if new_draws {
            // Record only lower draws under `owner`, then append mirrored upper draws
            // (which belong to SurfaceOwner::Room, matching mezzanine::build).
            let sf = self.surface_frame(owner).unwrap_or(frame);
            self.record_surfaces(owner, sf, &starts_opaque);
            if mirrored {
                self.mirror_new_draws(table_idx, first_motion, &starts_opaque, &starts_alpha);
            }
        } else {
            for (shape, slot) in refit {
                self.refit_draw(shape, slot);
            }
        }
        self.instances_changed();
    }

    pub(crate) fn mirror_service(&mut self) {
        for table in &mut self.service.tables {
            for r in table
                .rows
                .iter_mut()
                .chain(table.shards.iter_mut().map(|(_, row)| row))
            {
                r.mirror(&self.room);
            }
        }
        for m in &mut self.service.moving {
            m.row.mirror(&self.room);
        }
    }

    pub(crate) fn resume_service(&mut self, now: u32) {
        self.service.moving.retain(|m| {
            let t = m.path.age(now);
            if t >= m.path.end {
                // A drift times out in mid-air. Keep its final pose available
                // to the gravity edit, without ticking it while suspended.
                return m.path.flight.gravity == 0.
                    && self.gravity >= 0.0001
                    && m.path.sample(m.path.end).0.y > m.path.rest;
            }
            m.row.set(&mut self.room, m.frame * m.path.pose(t));
            true
        });
    }

    pub(crate) fn step_service(&mut self, now: u32) {
        if self.service.still() {
            return;
        }
        let mut moved = Vec::new();
        self.service.moving.retain(|m| {
            let t = m.path.age(now);
            m.row
                .set(&mut self.room, m.frame * m.path.pose(t.min(m.path.end)));
            for (slot, _, _) in m.row.places() {
                moved.push((m.row.shape, slot));
            }
            t < m.path.end
        });
        for (shape, slot) in moved {
            self.refit_draw(shape, slot);
        }
        self.instances_changed();
    }
}

// The first flight is ballistic. Air resistance slows horizontal travel,
// then a short, lossy bounce settles each body on its actual lowest vertex.
#[derive(Clone, Copy)]
struct Path {
    kick: Kick,
    flight: Flight,
    item: TableItem,
    pivot: Vec3,
    origin: Vec3,
    turn: Quat,
    axis: Vec3,
    tilt: f32,
    // Bounds in the plane of rotation, relative to the pivot.
    bounds: [Vec2; 2],
    top: f32,
    radius: f32,
    floor: f32,
    on_plate: bool,
    hit: f32,
    rest: f32,
    end: f32,
}

impl Path {
    fn age(&self, now: u32) -> f32 {
        now.saturating_sub(self.flight.tick) as f32 * DT
    }

    fn new(
        item: TableItem,
        k: Kick,
        frame: Mat4,
        asset: &dream_scenery::Asset,
        flight: Option<Flight>,
    ) -> Self {
        use Part::*;
        let (height, tilt) = match item.part {
            Glass(_) => (0.092, FRAC_PI_2),
            Stem => (0.048, FRAC_PI_2),
            Candle(..) => (0.11, FRAC_PI_2),
            Shard => (0.043, FRAC_PI_2),
            Plate => (0.016, 0.),
            Silver(_) => (0.006, 0.),
            Linen(_) => (0.018, TAU),
            Bloom(_) => (0., PI),
            _ => unreachable!(),
        };
        let tilt = if k.start.is_some() && matches!(item.part, Glass(_) | Stem | Candle(..)) {
            0. // This piece is already lying on its side.
        } else {
            tilt
        };
        let pivot = Vec3::Y * height;
        let origin = item.at + item.rotation * pivot;
        let axis = Vec3::Y.cross(k.velocity).normalize_or(Vec3::X);
        let form = dream_scenery::form("table", 0).unwrap();
        let floor = -frame.w_axis.y / frame.y_axis.y;
        let flight = flight.unwrap_or(Flight {
            tick: k.tick,
            elapsed: 0.,
            phase: 0.,
            y: origin.y,
            vy: k.velocity.y,
            gravity: k.gravity,
        });
        let mut path = Self {
            kick: k,
            flight,
            item,
            pivot,
            origin,
            axis,
            tilt,
            bounds: [Vec2::splat(f32::INFINITY), Vec2::splat(f32::NEG_INFINITY)],
            top: form.height,
            radius: form.width * 0.5 - 0.026,
            floor,
            on_plate: false,
            turn: Quat::IDENTITY,
            hit: 0.,
            rest: 0.,
            end: 0.,
        };
        path.turn =
            Quat::from_rotation_y(k.spin) * Quat::from_axis_angle(axis, tilt) * item.rotation;
        let mut low = f32::INFINITY;
        for v in asset.parts.iter().flat_map(|p| &p.vertices) {
            let offset = Vec3::from(v.position) * item.scale - pivot;
            low = low.min((path.turn * offset).y);
            let p = item.rotation * offset;
            let extent = vec2(p.y, axis.cross(p).y);
            path.bounds[0] = path.bounds[0].min(extent);
            path.bounds[1] = path.bounds[1].max(extent);
        }
        let contact = |surface: f32| {
            let rest = surface - low + 0.001;
            let drop = (flight.y - rest).max(0.);
            let v = flight.vy;
            let g = flight.gravity;
            let hit = if g > 0. {
                let speed = (v * v + 2. * g * drop).sqrt();
                // The downward root can be arbitrarily close to contact.
                let time = if v < 0. {
                    2. * drop / (speed - v)
                } else {
                    (v + speed) / g
                };
                time.max(DT)
            } else {
                2.
            };
            (rest, hit)
        };
        let (rest, hit) = contact(form.height);
        (path.rest, path.hit) = if path.horizontal(hit).length() <= path.radius {
            (rest, hit)
        } else {
            contact(floor)
        };
        path.end = if flight.gravity > 0. {
            path.hit + (path.hit * 0.25).min(0.16)
        } else if flight.phase == 1. && flight.vy == 0. {
            0. // Undoing a release before time advances leaves it suspended.
        } else {
            path.hit
        };
        path
    }
    fn elapsed(&self, t: f32) -> f32 {
        self.flight.elapsed + if self.flight.phase < 1. { t } else { 0. }
    }
    fn horizontal(&self, t: f32) -> Vec2 {
        let t = self.elapsed(t);
        let delta = self.kick.velocity.xz() * t / (1. + 0.94 * t);
        self.origin.xz() + delta.clamp_length_max(self.kick.travel)
    }
    fn pitch(&self, phase: f32) -> f32 {
        if self.tilt != 0. {
            return self.tilt * phase;
        }
        // A weak wave skids a dish with a slight rattle. Only a strong
        // launch has the clearance for the rim to rise substantially.
        let radius = self.bounds[1].y.max(-self.bounds[0].y);
        let peak = self.kick.velocity.y.powi(2) / (2. * self.kick.gravity.max(0.01));
        (peak / radius).clamp(0.08, 0.85) * (PI * phase).sin()
    }
    fn angle(&self, phase: f32) -> Quat {
        Quat::from_rotation_y(self.kick.spin * phase)
            * Quat::from_axis_angle(self.axis, self.pitch(phase))
            * self.item.rotation
    }
    fn phase(&self, t: f32) -> f32 {
        self.flight.phase + (1. - self.flight.phase) * (t / self.hit).min(1.)
    }

    fn rebase(&self, tick: u32, gravity: f32) -> Flight {
        let t = self.age(tick).min(self.end);
        let f = self.flight;
        let vy = if t >= self.end {
            0.
        } else if f.gravity == 0. {
            f.vy / (1. + t).powi(2)
        } else if t >= self.hit {
            0.5 * f.gravity * (self.end + self.hit - 2. * t)
        } else {
            f.vy - f.gravity * t
        };
        // Keep the actual pivot height, including clearance and plate lift.
        // Drag and roll continue along the original sweep, even for shards.
        Flight {
            tick,
            elapsed: self.elapsed(t.min(self.hit)),
            phase: self.phase(t),
            y: self.sample(t).0.y,
            vy,
            gravity,
        }
    }

    fn sample(&self, t: f32) -> (Vec3, Quat) {
        let f = self.flight;
        let phase = self.phase(t);
        let rot = if phase >= 1. {
            self.turn
        } else {
            self.angle(phase)
        };
        let y = if f.gravity == 0. {
            f.y + f.vy * t / (1. + t)
        } else if t >= self.hit {
            self.rest + 0.5 * f.gravity * (t - self.hit) * (self.end - t)
        } else {
            f.y + f.vy * t - 0.5 * f.gravity * t * t
        };
        let centre = self.horizontal(t.min(self.hit));
        // For rotation about a horizontal axis, height is the signed
        // projection of the two precomputed extents. Spin leaves it alone.
        let support = if centre.length() <= self.radius {
            self.top
        } else {
            self.floor
        };
        let (s, c) = self.pitch(phase).sin_cos();
        let [a, b] = self.bounds;
        let low = (a.x * c).min(b.x * c) + (a.y * s).min(b.y * s);
        let y = if t < self.hit || f.gravity == 0. {
            y.max(support - low)
        } else {
            y
        };
        let y = if self.on_plate {
            y + 0.032 * (t / self.hit).min(1.).powi(3)
        } else {
            y
        };
        (xz(centre, y), rot)
    }

    fn pose(&self, t: f32) -> Mat4 {
        let (centre, rot) = self.sample(t);
        transform(centre - rot * self.pivot, Vec3::splat(self.item.scale), rot)
    }
}

impl Game {
    // History swaps whole prop and fixture lists. Preserve the current
    // flight when the same table and impulse survive an undo or redo.
    pub(crate) fn restore_service_flights(&self, w: &mut Mood) {
        let carry = |from: &Alteration, to: &mut Alteration| {
            if let (Some(live), Some(saved)) = (&from.spill, &mut to.spill)
                && live.seed == saved.seed
            {
                for (&piece, &flight) in &live.flights {
                    let index = piece / STRIDE;
                    if let Some(k) = live.kicks.iter().find(|k| k.index as usize == index)
                        && saved.kicks.contains(k)
                    {
                        saved.flights.insert(piece, flight);
                    }
                }
            }
        };
        for (id, patch) in &mut w.fixes {
            if let Some(current) = self.mood.fixes.get(id) {
                carry(current, patch);
            }
        }
        for p in w.props.iter_mut().chain(&mut w.removed) {
            if p.finish.spill.is_some()
                && let Some(current) = self
                    .mood
                    .props
                    .iter()
                    .chain(&self.mood.removed)
                    .find(|q| Arc::ptr_eq(&q.instance, &p.instance))
            {
                carry(&current.finish, &mut p.finish);
            }
        }
    }

    // Undo changes gravity at the current tick. It must not rewind the
    // impulse, relight candles, or emit another blast.
    pub(crate) fn rebase_service(&mut self) {
        let mut changed = false;
        for m in &self.hotel.service.moving {
            let gravity = acceleration(self.mood.gravity, m.frame.x_axis.truncate().length());
            if gravity == m.path.flight.gravity {
                continue;
            }
            let patch = match m.owner {
                SurfaceOwner::Fixture(i) => self
                    .mood
                    .fixes
                    .get_mut(&self.hotel.fixtures.all[i].id)
                    .unwrap(),
                SurfaceOwner::Prop(i) => &mut self.mood.props[i].finish,
                SurfaceOwner::Room => unreachable!(),
            };
            patch
                .spill
                .as_mut()
                .unwrap()
                .flights
                .insert(m.piece, m.path.rebase(self.step_no, gravity));
            changed = true;
        }
        if changed {
            // Re-evaluate the landing supports as a group, plates first.
            self.hotel = self.staged_hotel(&self.mood);
        }
    }

    // Pressure on light, free items decays farther than structural damage.
    // A chair back can shelter just one place. A closed wall, a portal or
    // the table itself can shelter every place, even within the cut radius.
    pub(crate) fn scatter_service(&mut self, source: Vec3, radius: f32, force: f32) -> Response {
        self.push_service(crate::flight::Push::radial(source, radius * 1.65, force))
    }

    pub(crate) fn push_service(&mut self, push: crate::flight::Push) -> Response {
        let source = push.ray_start;
        let mut response = Response::default();
        let mut used = self.service_kicks_used();
        for table in &self.hotel.service.tables {
            let patch = match table.owner {
                SurfaceOwner::Fixture(i) => {
                    let f = &self.hotel.fixtures.all[i];
                    if self.mood.fixes.len() >= crate::data::FIXTURE_LIMIT
                        && !self.mood.fixes.contains_key(&f.id)
                    {
                        continue;
                    }
                    &f.patch
                }
                SurfaceOwner::Prop(i) => &self.mood.props[i].finish,
                SurfaceOwner::Room => continue,
            };
            let scale = table.frame.x_axis.truncate().length();
            let form = dream_scenery::form("table", table.seed).unwrap();
            let centre = table.frame.transform_point3(Vec3::Y * form.height);
            if patch.spill.is_none()
                && (used >= LIMIT
                    || table.rows[0].places().all(|(_, _, m)| {
                        m.transform_point3(centre).distance(push.source)
                            > push.radius + scale * form.width * 0.5
                    }))
            {
                continue;
            }
            let mut added = Vec::new();
            for (index, &item) in table.items.iter().enumerate() {
                let row = table.rows.get(index).unwrap_or(&table.rows[0]);
                let previous = patch
                    .spill
                    .as_ref()
                    .and_then(|s| s.kicks.iter().find(|k| k.index as usize == index));
                let start = if let Some(old) = previous {
                    // Never regenerate a broken bowl, or restart an active arc.
                    if old.broken
                        || self
                            .hotel
                            .service
                            .moving
                            .iter()
                            .any(|m| m.row.shape == row.shape && m.row.slot == row.slot)
                    {
                        continue;
                    }
                    let pose = self.hotel.room.opaque[&row.shape][row.slot].transform;
                    let (_, rotation, at) =
                        (table.inv_frame * pose).to_scale_rotation_translation();
                    Some((at, rotation))
                } else if used >= LIMIT {
                    continue;
                } else {
                    None
                };
                let noise = hash(index + table.seed as usize * 97);
                // Receiver height, pressure threshold, lateral and upward response.
                use Part::*;
                let (height, threshold, slide, lift) = match item.part {
                    Plate => (0.02, 0.18, 1.65, 1.54),
                    Silver(_) => (0.01, 0.15, 2.32, 1.88),
                    Linen(_) => (0.017, 0.065, 3.34, 3.36),
                    Glass(_) => (0.13, 0.092, 2.65, 2.28),
                    Candle(..) => (0.15, 0.20, 1.39, 1.25),
                    Bloom(_) => (0.035, 0.20 + noise * 0.91, 3.78, 4.21),
                    _ => unreachable!(),
                };
                let anchor = start.map_or(item.at + Vec3::Y * height, |(at, rotation)| {
                    at + rotation * Vec3::Y * height
                });
                let mut best = None;
                for (slot, _, mirror) in row.places() {
                    let frame = mirror * table.frame;
                    let inv = table.inv_frame * mirror;
                    let at = frame.transform_point3(anchor);
                    let pressure = push.strength(at) / scale;
                    if pressure <= threshold || !push.reaches(self, at, Some((row.shape, slot))) {
                        continue;
                    }
                    let local = inv.transform_point3(source);
                    if local.y < form.height && anchor.y > form.height {
                        let t = (form.height - local.y) / (anchor.y - local.y);
                        if local.lerp(anchor, t).xz().length() < form.width * 0.5 {
                            continue;
                        }
                    }
                    if best.is_none_or(|(p, _, _, _, _)| pressure > p) {
                        best = Some((pressure, frame, inv, at, local));
                    }
                }
                let Some((pressure, frame, inv, at, local)) = best else {
                    continue;
                };
                let spread = if matches!(item.part, Bloom(_)) { 1.68 } else { 0.47 };
                let axis = push.axis.map(|u| inv.transform_vector3(u).normalize());
                let dir = if let Some(u) = axis {
                    // The direction belongs to the room, even on a rotated
                    // or inverted table. Give flat items a little lift.
                    u.xz() * 1.8
                } else {
                    let dir = (anchor - local).xz().normalize_or(Vec2::Y);
                    Vec2::from_angle((noise - 0.5) * spread).rotate(dir)
                };
                let lift = lift * axis.map_or(1., |u| (1. + u.y).max(0.28));
                let power = (pressure - threshold).min(1.65).sqrt();
                let velocity = xz(
                    dir * slide * (0.85 + 0.42 * hash(index + table.seed as usize * 113)),
                    lift * (1.20 - 0.43 * hash(index * 7 + table.seed as usize)),
                ) * power;
                // Sweep a disc wide enough for the rim at any pitch. Broad
                // glass fragments leave in a fan, so test every direction.
                let extent = match item.part {
                    Plate | Candle(..) => 0.18,
                    Glass(_) => 0.15,
                    _ => 0.13,
                };
                let dir = if axis.is_some() { dir.normalize_or_zero() } else { dir };
                let mut travel = self.service_travel(at, frame, dir, scale, extent);
                let broken =
                    push.axis.is_none() && matches!(item.part, Glass(_)) && pressure > 0.78;
                if broken {
                    for i in 0..SHARDS {
                        let v = shard(velocity, i).1.xz().normalize_or(dir);
                        travel = travel.min(self.service_travel(at, frame, v, scale, extent));
                    }
                    response.glass.get_or_insert(at);
                }
                response.clatter |= matches!(item.part, Plate | Silver(_) | Glass(_) | Candle(..));
                added.push(Kick {
                    index: index as u8,
                    tick: self.step_no,
                    velocity,
                    gravity: acceleration(self.mood.gravity, scale),
                    travel,
                    spin: (hash(index * 11 + table.seed as usize) - 0.5) * 5.1,
                    broken,
                    start,
                    wine: matches!(item.part, Glass(true))
                        .then(|| previous.and_then(|k| k.wine).unwrap_or(velocity.xz())),
                });
                used += usize::from(previous.is_none());
            }
            if added.is_empty() {
                continue;
            }
            let target = match table.owner {
                SurfaceOwner::Fixture(i) => self
                    .mood
                    .fixes
                    .entry(self.hotel.fixtures.all[i].id.clone())
                    .or_default(),
                SurfaceOwner::Prop(i) => &mut self.mood.props[i].finish,
                SurfaceOwner::Room => unreachable!(),
            };
            record_kicks(target, table.seed, &added);
            response.changed = true;
        }
        if response.changed {
            // Rebind draw slots once, at impact. Nothing here adds a solid
            // or changes a route, seed or Jolt handle.
            self.hotel = self.staged_hotel(&self.mood);
        }
        response
    }

    fn service_travel(&self, at: Vec3, frame: Mat4, dir: Vec2, scale: f32, extent: f32) -> f32 {
        let pad = vec3(extent, 0., extent) * (2. * scale);
        let end = at + frame.transform_vector3(xz(dir, 0.) * 3.);
        let nearest = self
            .nav
            .solids
            .iter()
            .filter_map(|b| Solid::new(b.center, b.size + pad).hit_fraction(at, end))
            .fold(1., f32::min);
        (3. * nearest).min(5. / scale)
    }

    fn service_kicks_used(&self) -> usize {
        self.mood
            .fixes
            .values()
            .chain(self.mood.props.iter().chain(&self.mood.removed).map(|p| &p.finish))
            .filter_map(|p| p.spill.as_deref())
            .map(|s| s.kicks.len())
            .sum()
    }
}

#[derive(Clone, Copy)]
pub(crate) struct ServiceSettingInfo {
    pub part: Part,
    pub world_pose: Mat4,
    pub start: Option<(Vec3, Quat)>,
    pub previous_wine: Option<Vec2>,
}

#[derive(Clone, Copy)]
pub(crate) struct ServiceStrikeKick {
    pub index: usize,
    pub velocity: Vec3,
    pub spin: f32,
    pub broken: bool,
    pub start: Option<(Vec3, Quat)>,
    pub wine: Option<Vec2>,
    pub extent: f32,
    pub anchor_height: f32,
}

impl Game {
    pub(crate) fn service_table_index(&self, owner: SurfaceOwner) -> Option<usize> {
        self.hotel.service.tables.iter().position(|t| t.owner == owner)
    }

    pub(crate) fn service_setting_state(
        &self,
        table_idx: usize,
        index: usize,
        upper: bool,
        item: TableItem,
    ) -> Option<ServiceSettingInfo> {
        let table = self.hotel.service.tables.get(table_idx)?;
        let patch = match table.owner {
            SurfaceOwner::Fixture(i) => {
                let f = &self.hotel.fixtures.all[i];
                if self.mood.fixes.len() >= crate::data::FIXTURE_LIMIT
                    && !self.mood.fixes.contains_key(&f.id)
                {
                    return None;
                }
                &f.patch
            }
            SurfaceOwner::Prop(i) => &self.mood.props[i].finish,
            SurfaceOwner::Room => return None,
        };
        let previous = patch
            .spill
            .as_ref()
            .and_then(|s| s.kicks.iter().find(|k| k.index as usize == index));
        if let Some(old) = previous {
            if old.broken
                || self
                    .hotel
                    .service
                    .moving
                    .iter()
                    .any(|m| m.owner == table.owner && m.piece == index * STRIDE)
            {
                return None;
            }
            let row = table.rows.get(index)?;
            let lower_pose = self.hotel.room.opaque.get(&row.shape)?.get(row.slot)?.transform;
            let world_pose = if upper {
                let (u_slot, _) = row.upper?;
                self.hotel.room.opaque.get(&row.shape)?.get(u_slot)?.transform
            } else {
                lower_pose
            };
            let (_, rot, pos) = (table.frame.inverse() * lower_pose).to_scale_rotation_translation();
            let part = if matches!(item.part, Part::Glass(true)) {
                Part::Glass(false)
            } else {
                item.part
            };
            Some(ServiceSettingInfo {
                part,
                world_pose,
                start: Some((pos, rot)),
                previous_wine: old.wine,
            })
        } else {
            if self.service_kicks_used() >= LIMIT {
                return None;
            }
            let world_pose = if table.rows.len() > 1 {
                let row = table.rows.get(index)?;
                if upper {
                    let (u_slot, _) = row.upper?;
                    self.hotel.room.opaque.get(&row.shape)?.get(u_slot)?.transform
                } else {
                    self.hotel.room.opaque.get(&row.shape)?.get(row.slot)?.transform
                }
            } else {
                if upper && table.rows.first().is_none_or(|r| r.upper.is_none()) {
                    return None;
                }
                let frame = if upper {
                    crate::mezzanine::reflect() * table.frame
                } else {
                    table.frame
                };
                frame * transform(item.at, Vec3::splat(item.scale), item.rotation)
            };
            Some(ServiceSettingInfo {
                part: item.part,
                world_pose,
                start: None,
                previous_wine: None,
            })
        }
    }

    pub(super) fn commit_service_kicks(&mut self, table_idx: usize, added: &[Kick]) -> bool {
        if added.is_empty() {
            return false;
        }
        let Some(table) = self.hotel.service.tables.get(table_idx) else {
            return false;
        };
        let owner = table.owner;
        let seed = table.seed;
        let (spill_snapshot, patch_snapshot) = match owner {
            SurfaceOwner::Fixture(i) => {
                let id = self.hotel.fixtures.all[i].id.clone();
                let previous = self.mood.fixes.get(&id).and_then(|a| a.spill.clone());
                let target = self.mood.fixes.entry(id.clone()).or_default();
                record_kicks(target, seed, added);
                let spill_copy = (**target.spill.as_ref().unwrap()).clone();
                self.hotel.fixtures.set_spill(i, spill_copy.clone());
                self.history.service_contact(
                    ContactTarget::Fixture(&id),
                    previous.as_deref(),
                    seed,
                    added,
                );
                (spill_copy, self.hotel.fixtures.all[i].patch.clone())
            }
            SurfaceOwner::Prop(i) => {
                let instance = self.mood.props[i].instance.clone();
                let previous = self.mood.props[i].finish.spill.clone();
                let target = &mut self.mood.props[i].finish;
                record_kicks(target, seed, added);
                let spill_copy = (**target.spill.as_ref().unwrap()).clone();
                let patch_copy = target.clone();
                self.history.service_contact(
                    ContactTarget::Prop(&instance),
                    previous.as_deref(),
                    seed,
                    added,
                );
                (spill_copy, patch_copy)
            }
            SurfaceOwner::Room => return false,
        };
        self.hotel.apply_service_kicks(
            table_idx,
            added,
            &spill_snapshot,
            &patch_snapshot,
            self.step_no,
        );
        true
    }

    pub(crate) fn commit_service_strike(
        &mut self,
        table_idx: usize,
        upper: bool,
        kicks: &[ServiceStrikeKick],
    ) -> bool {
        let Some(table) = self.hotel.service.tables.get(table_idx) else {
            return false;
        };
        if kicks.is_empty() {
            return false;
        }
        let owner = table.owner;
        let table_frame = table.frame;
        let items = table.items.clone();
        if let SurfaceOwner::Fixture(i) = owner {
            let id = &self.hotel.fixtures.all[i].id;
            if self.mood.fixes.len() >= crate::data::FIXTURE_LIMIT
                && !self.mood.fixes.contains_key(id)
            {
                return false;
            }
        }
        let scale = table_frame.x_axis.truncate().length();
        if scale <= 1e-5 {
            return false;
        }
        let effective_frame = if upper {
            crate::mezzanine::reflect() * table_frame
        } else {
            table_frame
        };
        let mut used = self.service_kicks_used();
        let mut added = Vec::with_capacity(kicks.len());
        let mut glass_at = None;
        for k in kicks {
            if k.start.is_none() && used >= LIMIT {
                continue;
            }
            let Some(&item) = items.get(k.index) else {
                continue;
            };
            let anchor_local = k.start.map_or(
                item.at + Vec3::Y * k.anchor_height,
                |(p, r)| p + r * Vec3::Y * k.anchor_height,
            );
            let at_world = effective_frame.transform_point3(anchor_local);
            let dir = k.velocity.xz().normalize_or(Vec2::Y);
            let mut travel = self.service_travel(at_world, effective_frame, dir, scale, k.extent);
            if k.broken {
                for j in 0..SHARDS {
                    let sv = shard(k.velocity, j).1.xz().normalize_or(dir);
                    travel = travel.min(self.service_travel(
                        at_world,
                        effective_frame,
                        sv,
                        scale,
                        k.extent,
                    ));
                }
                glass_at.get_or_insert(at_world);
            }
            added.push(Kick {
                index: k.index as u8,
                tick: self.step_no,
                velocity: k.velocity,
                gravity: acceleration(self.mood.gravity, scale),
                travel,
                spin: k.spin,
                broken: k.broken,
                start: k.start,
                wine: k.wine,
            });
            used += usize::from(k.start.is_none());
        }
        if !self.commit_service_kicks(table_idx, &added) {
            return false;
        }
        if let Some(at) = glass_at {
            self.startle_at(at, false);
        }
        true
    }
}

#[cfg(test)]
#[path = "service_test.rs"]
mod tests;
