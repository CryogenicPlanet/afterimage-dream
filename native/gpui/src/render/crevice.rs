//! Fine-scale contact shading for invented objects. Compute in each rigid
//! component's local space once, on mesh upload. Thin and luminous layers
//! cast less occlusion. Opaque surfaces receive the result through the spare
//! alpha channel in their vertex colour, without enlarging the vertex format.
//!
//! Split broad triangles and combine local surface samples by cell and normal.
//! A bounded tree traversal approximates the projected area over each vertex
//! hemisphere, with a finite radius and a bias against self-shadowing.

use dream_scenery::Asset;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::f32::consts::{FRAC_1_PI, FRAC_1_SQRT_2};

/// Maximum contact occlusion radius in metres.
const MAX_RADIUS: f32 = 0.16;
/// Contact radius as a fraction of the asset bounding diagonal before clamping.
const RADIUS_SCALE: f32 = 0.18;
/// Minimum valid asset diagonal; smaller/collapsed meshes return open exposure.
const MIN_DIAG: f32 = 1e-5;

/// Horizon bias for co-oriented surfaces (`n · m > 0`), suppressing flat-plane
/// numerical noise and gentle surface weave without attenuating perpendicular
/// joins or opposing contacts.
const HORIZON_BIAS: f32 = 0.06;

/// Relative weight for back-facing occluders (lets single-layer two-sided
/// sheets cast soft contact shade and darkens interpenetrating joins without
/// heavily double-counting the far face of thin closed solids).
const BACK_WEIGHT: f32 = 0.45;
/// Average projected cross-section factor for an omnidirectional parent node.
const ISO_WEIGHT: f32 = 0.25 * (1.0 + BACK_WEIGHT);
/// Exact analytic crease regularization `(2 + sqrt(2)) / 4`: yields exact 0.5
/// integrated occlusion at a sharp 90-deg L-join crease for `(l^2 + r^2)(l^2 + 0.5 r^2)`.
const CREASE_ALPHA: f32 = 0.853_553_4;
/// Opposing-contact elevation regularization (`n · m < 0` and `n · d > 0`) so
/// tangent curved contacts (e.g., ball/cup/foot on a plane) darken smoothly
/// at the touching pole independent of merge-cell alignment.
const CONTACT_ELEV: f32 = 0.55;

/// Exponential occlusion curve gain: maps `occ = 0` -> `1.0`, 90-deg join
/// (`occ ~ 0.45`) -> `~0.57`, 3-wall corner -> `~0.40`, deep crevice -> `~0.15`.
const OCCLUSION_GAIN: f32 = 1.25;

/// Fine surfel merge cell size as a fraction of contact radius `R` along
/// tangent axes; the normal axis uses 2.5x finer binning (`~0.168 * R`) so
/// stacked parallel surfaces (sheets, plates, keys ~2.5-5 cm apart) stay separate.
const CELL_FRAC: f32 = 0.42;
/// Maximum edge length of an unsplit triangle as a fraction of `R`.
const MAX_EDGE_FRAC: f32 = 0.55;
/// Hard cap on unique merged surfels to bound BVH build and query cost.
const MAX_SURFELS: usize = 5120;
/// Hard cap on extra sub-triangles created by subdividing oversized triangles.
const MAX_SPLIT_BUDGET: usize = 4096;
/// Maximum recursive longest-edge split depth per oversized triangle.
const MAX_SPLIT_DEPTH: u8 = 8;
/// Raw triangle stride threshold for massive meshes (conserves total area).
const RAW_TRI_SOFT_CAP: usize = 49_152;

/// Maximum surfels per BVH leaf (packed into up to 4 branchless 4-wide SIMD
/// blocks, trading cheap ~6ns NEON blocks for shallower BVH traversal).
const LEAF_SIZE: usize = 16;
/// Barnes-Hut opening ratio (node bounding radius / distance to receiver).
const THETA: f32 = 0.80;
const THETA_SQ: f32 = THETA * THETA;
/// Safety cap on per-vertex BVH node visits for dense/pathological geometry.
const MAX_VISITS: u32 = 48;
/// Tighter visit cap for ultra-dense meshes (> 40k vertices) to bound worst case
/// without collapsing nearby BVH subtrees into coarse parent blobs.
const MAX_VISITS_HUGE: u32 = 32;

/// Vertex count above which a direct-mapped spatial+normal vertex cache avoids
/// redundant queries on dense architectural/foliage meshes.
const VERTEX_CACHE_THRESHOLD: usize = 12_000;
const VERTEX_CACHE_SIZE: usize = 16_384;
const VERTEX_CACHE_MASK: usize = VERTEX_CACHE_SIZE - 1;

/// Small bounded thread-local exposure cache for repeated static revisions and
/// duplicate assets. Tiny objects bypass hashing and cache eviction overhead.
const CACHE_MIN_VERTS: usize = 256;
const CACHE_MIN_TRIS: usize = 256;
const CACHE_MAX_ENTRIES: usize = 64;
const CACHE_MAX_BYTES: usize = 4 * 1024 * 1024;

#[derive(Clone, Copy, PartialEq, Eq)]
struct CacheKey {
    h0: u64,
    h1: u64,
    parts: usize,
    opaque_verts: usize,
    total_verts: usize,
    total_indices: usize,
}

struct CacheEntry {
    key: CacheKey,
    values: Box<[f32]>,
}

impl CacheEntry {
    #[inline]
    fn bytes(&self) -> usize {
        std::mem::size_of_val(self.values.as_ref()) + std::mem::size_of::<Self>()
    }
}

struct ExposureCache {
    entries: VecDeque<CacheEntry>,
    bytes: usize,
    max_entries: usize,
    max_bytes: usize,
    #[cfg(test)]
    hits: u64,
    #[cfg(test)]
    misses: u64,
}

impl ExposureCache {
    const fn new(max_entries: usize, max_bytes: usize) -> Self {
        Self {
            entries: VecDeque::new(),
            bytes: 0,
            max_entries,
            max_bytes,
            #[cfg(test)]
            hits: 0,
            #[cfg(test)]
            misses: 0,
        }
    }

    fn get(&mut self, key: CacheKey) -> Option<&[f32]> {
        if let Some(pos) = self.entries.iter().rposition(|e| e.key == key) {
            if pos + 1 < self.entries.len()
                && let Some(entry) = self.entries.remove(pos)
            {
                self.entries.push_back(entry);
            }
            #[cfg(test)]
            {
                self.hits += 1;
            }
            return self.entries.back().map(|e| e.values.as_ref());
        }
        #[cfg(test)]
        {
            self.misses += 1;
        }
        None
    }

    fn insert(&mut self, key: CacheKey, values: Box<[f32]>) {
        let entry = CacheEntry { key, values };
        let entry_bytes = entry.bytes();
        if self.max_entries == 0 || entry_bytes > self.max_bytes {
            return;
        }
        if let Some(pos) = self.entries.iter().rposition(|e| e.key == key)
            && let Some(old) = self.entries.remove(pos)
        {
            self.bytes -= old.bytes();
        }
        while self.entries.len() >= self.max_entries
            || self.bytes.saturating_add(entry_bytes) > self.max_bytes
        {
            let Some(evicted) = self.entries.pop_front() else {
                break;
            };
            self.bytes -= evicted.bytes();
        }
        self.bytes += entry_bytes;
        self.entries.push_back(entry);
    }
}

thread_local! {
    static EXPOSURE_CACHE: RefCell<ExposureCache> =
        const { RefCell::new(ExposureCache::new(CACHE_MAX_ENTRIES, CACHE_MAX_BYTES)) };
}

#[derive(Clone, Copy)]
struct Surfel {
    pos: [f32; 3],
    /// Effective opacity-weighted area divided by pi (disk radius squared).
    r2: f32,
    normal: [f32; 3],
    /// Precomputed `CREASE_ALPHA * sqrt(r2)`.
    ar: f32,
}

/// 4-wide Structure-of-Arrays leaf block so LLVM auto-vectorizes leaf
/// evaluation cleanly into SIMD (ARM64 NEON / x86 SSE) with zero unsafe code.
#[repr(C, align(16))]
#[derive(Clone, Copy)]
struct Surfel4 {
    px: [f32; 4],
    py: [f32; 4],
    pz: [f32; 4],
    nx: [f32; 4],
    ny: [f32; 4],
    nz: [f32; 4],
    r2: [f32; 4],
    ar: [f32; 4],
}

#[derive(Clone, Copy)]
struct MergeAccum {
    sum_r2: f32,
    pos_sum: [f32; 3],
    norm_sum: [f32; 3],
}

struct SurfelMerger {
    /// Open-addressed keys (`0` = empty, bit 63 set = occupied).
    keys: Vec<u64>,
    /// Index into `accums` for each occupied slot in `keys`.
    indices: Vec<u16>,
    /// Dense array of occupied surfel accumulators (max `MAX_SURFELS`).
    accums: Vec<MergeAccum>,
    bmin: [f32; 3],
    inv_cell: f32,
    coarsen_steps: u8,
}

impl SurfelMerger {
    fn new(expected_entries: usize, bmin: [f32; 3], inv_cell: f32) -> Self {
        let cap = (expected_entries.min(MAX_SURFELS).saturating_mul(2))
            .next_power_of_two()
            .clamp(64, 16_384);
        Self {
            keys: vec![0u64; cap],
            indices: vec![0u16; cap],
            accums: Vec::with_capacity(expected_entries.min(MAX_SURFELS).min(1024)),
            bmin,
            inv_cell,
            coarsen_steps: 0,
        }
    }

    #[inline(always)]
    fn cell_key(&self, pos: [f32; 3], dir6: u64) -> u64 {
        // Anisotropic binning: 2.5x finer along the dominant normal axis so
        // stacked parallel surfaces (~2.5-5 cm apart) never collapse together.
        let norm_axis = (dir6 >> 1) as usize;
        let inv_n = self.inv_cell * 2.5;
        let sx = if norm_axis == 0 { inv_n } else { self.inv_cell };
        let sy = if norm_axis == 1 { inv_n } else { self.inv_cell };
        let sz = if norm_axis == 2 { inv_n } else { self.inv_cell };
        let ix = (((pos[0] - self.bmin[0]) * sx).max(0.0) as u64).min(0xF_FFFF);
        let iy = (((pos[1] - self.bmin[1]) * sy).max(0.0) as u64).min(0xF_FFFF);
        let iz = (((pos[2] - self.bmin[2]) * sz).max(0.0) as u64).min(0xF_FFFF);
        (1u64 << 63) | (ix << 43) | (iy << 23) | (iz << 3) | dir6
    }

    #[inline]
    fn try_insert_accum(&mut self, pos: [f32; 3], dir6: u64, acc: MergeAccum) -> bool {
        let key = self.cell_key(pos, dir6);
        let mask = self.keys.len() - 1;
        let mut slot = (mix64(key) as usize) & mask;
        let max_probes = self.keys.len().min(128);
        for _ in 0..max_probes {
            let k = self.keys[slot];
            if k == key {
                let dst = &mut self.accums[self.indices[slot] as usize];
                dst.sum_r2 += acc.sum_r2;
                dst.pos_sum[0] += acc.pos_sum[0];
                dst.pos_sum[1] += acc.pos_sum[1];
                dst.pos_sum[2] += acc.pos_sum[2];
                dst.norm_sum[0] += acc.norm_sum[0];
                dst.norm_sum[1] += acc.norm_sum[1];
                dst.norm_sum[2] += acc.norm_sum[2];
                return true;
            }
            if k == 0 {
                if self.accums.len() >= MAX_SURFELS || self.accums.len() * 2 >= self.keys.len() {
                    return false;
                }
                let idx = self.accums.len() as u16;
                self.keys[slot] = key;
                self.indices[slot] = idx;
                self.accums.push(acc);
                return true;
            }
            slot = (slot + 1) & mask;
        }
        false
    }

    #[cold]
    fn rebuild(&mut self, new_cap: usize, new_inv_cell: f32) {
        let old = std::mem::take(&mut self.accums);
        self.keys.clear();
        self.keys.resize(new_cap, 0);
        self.indices.clear();
        self.indices.resize(new_cap, 0);
        self.inv_cell = new_inv_cell;
        self.accums.reserve(old.len().min(MAX_SURFELS));
        for acc in old {
            if acc.sum_r2 <= 1e-14 {
                continue;
            }
            let inv = 1.0 / acc.sum_r2;
            let pos = [
                acc.pos_sum[0] * inv,
                acc.pos_sum[1] * inv,
                acc.pos_sum[2] * inv,
            ];
            let dir6 = normal_dir6(acc.norm_sum);
            let _ = self.try_insert_accum(pos, dir6, acc);
        }
    }

    #[inline]
    fn insert(&mut self, pos: [f32; 3], normal: [f32; 3], dir6: u64, r2: f32) {
        if r2 <= 1e-14 {
            return;
        }
        let acc = MergeAccum {
            sum_r2: r2,
            pos_sum: [pos[0] * r2, pos[1] * r2, pos[2] * r2],
            norm_sum: [normal[0] * r2, normal[1] * r2, normal[2] * r2],
        };
        if self.try_insert_accum(pos, dir6, acc) {
            return;
        }
        // Grow hash table up to 16384 before coarsening the merge grid.
        if self.accums.len() < MAX_SURFELS && self.keys.len() < 16_384 {
            let new_cap = (self.keys.len() * 2).min(16_384);
            self.rebuild(new_cap, self.inv_cell);
            if self.try_insert_accum(pos, dir6, acc) {
                return;
            }
        }
        // Adaptive grid coarsening keeps all parts represented instead of
        // silently dropping late parts when a large design hits MAX_SURFELS.
        while self.coarsen_steps < 8 {
            self.coarsen_steps += 1;
            let new_cap = self.keys.len().max(16_384);
            self.rebuild(new_cap, self.inv_cell * FRAC_1_SQRT_2);
            if self.try_insert_accum(pos, dir6, acc) {
                return;
            }
        }
    }

    fn finish(self) -> Vec<Surfel> {
        let mut surfels = Vec::with_capacity(self.accums.len());
        for acc in self.accums {
            if acc.sum_r2 <= 1e-14 {
                continue;
            }
            let inv = 1.0 / acc.sum_r2;
            let pos = [
                acc.pos_sum[0] * inv,
                acc.pos_sum[1] * inv,
                acc.pos_sum[2] * inv,
            ];
            let mut n = [
                acc.norm_sum[0] * inv,
                acc.norm_sum[1] * inv,
                acc.norm_sum[2] * inv,
            ];
            let nl2 = len_sq(n);
            if nl2 > 1e-12 {
                let inv_nl = 1.0 / nl2.sqrt();
                n = [n[0] * inv_nl, n[1] * inv_nl, n[2] * inv_nl];
            } else {
                continue;
            }
            surfels.push(Surfel {
                pos,
                r2: acc.sum_r2,
                normal: n,
                ar: CREASE_ALPHA * acc.sum_r2.sqrt(),
            });
        }
        surfels
    }
}

#[repr(C, align(64))]
#[derive(Clone, Copy)]
struct Node {
    min: [f32; 3],
    /// Aggregated effective area divided by pi.
    r2: f32,
    max: [f32; 3],
    /// Squared bounding radius from `center` to the farthest corner of `[min, max]`.
    extent2: f32,
    /// Area-weighted centroid of surfels in this subtree.
    center: [f32; 3],
    /// Precomputed `CREASE_ALPHA * sqrt(r2)` (avoids `sqrt` during traversal).
    ar: f32,
    /// Area-weighted mean normal (magnitude in `[0, 1]` measures coherence).
    avg_n: [f32; 3],
    /// Packed `(first << 8) | count`.
    /// - `count == 0`: internal node (left child = `self_idx + 1`, right = `first`).
    /// - `count in 1..=254`: leaf with `count` `Surfel4` blocks starting at `first`.
    /// - `count == 255`: degenerate coincident leaf evaluated via aggregated node.
    first_count: u32,
}

/// Compute per-vertex ambient/contact exposure in `[0.0, 1.0]` (`1.0` = open)
/// in `asset.parts.iter().flat_map(|p| &p.vertices)` order.
#[cfg_attr(not(test), allow(dead_code))]
pub(super) fn exposure(asset: &Asset) -> Vec<f32> {
    compute_exposure(asset, false)
}

/// Core exposure evaluation. When `opaque_only` is true, translucent parts still
/// cast attenuated occlusion into the BVH, while only non-translucent receiver
/// vertices (matching `Mesh::make` opaque order) are queried and returned.
fn compute_exposure(asset: &Asset, opaque_only: bool) -> Vec<f32> {
    let receiver_verts: usize = asset
        .parts
        .iter()
        .filter(|p| !opaque_only || !crate::geometry::translucent(p))
        .map(|p| p.vertices.len())
        .sum();
    if receiver_verts == 0 {
        return Vec::new();
    }

    // 1. Scan finite vertex bounds across all parts and detect malformed/zero
    //    normals on receiver parts.
    let mut bmin = [f32::INFINITY; 3];
    let mut bmax = [f32::NEG_INFINITY; 3];
    let mut any_finite = false;
    let mut needs_fallback_normal = false;
    let mut raw_index_tris: usize = 0;
    let mut casting_parts_left: usize = 0;

    for part in &asset.parts {
        raw_index_tris += part.indices.len() / 3;
        if part_caster_weight(part) >= 0.05 {
            casting_parts_left += 1;
        }
        let check_normal = !opaque_only || !crate::geometry::translucent(part);
        for v in &part.vertices {
            if finite3(v.position) {
                any_finite = true;
                for k in 0..3 {
                    bmin[k] = bmin[k].min(v.position[k]);
                    bmax[k] = bmax[k].max(v.position[k]);
                }
            }
            if check_normal && (!finite3(v.normal) || len_sq(v.normal) < 1e-8) {
                needs_fallback_normal = true;
            }
        }
    }

    if !any_finite || raw_index_tris == 0 || casting_parts_left == 0 {
        return vec![1.0; receiver_verts];
    }

    let ext = [bmax[0] - bmin[0], bmax[1] - bmin[1], bmax[2] - bmin[2]];
    let diag = (ext[0] * ext[0] + ext[1] * ext[1] + ext[2] * ext[2]).sqrt();
    if !diag.is_finite() || diag < MIN_DIAG {
        return vec![1.0; receiver_verts];
    }

    // Scale-respecting contact range (cm to 0.16 m).
    let radius = (diag * RADIUS_SCALE).min(MAX_RADIUS);
    let radius2 = radius * radius;
    let inv_radius2 = 1.0 / radius2;
    let max_edge = radius * MAX_EDGE_FRAC;

    // Adapt initial cell size for multi-metre assets; if a complex multi-part
    // asset still exceeds MAX_SURFELS, SurfelMerger coarsens adaptively rather
    // than dropping late parts.
    let aabb_area = 2.0 * (ext[0] * ext[1] + ext[1] * ext[2] + ext[2] * ext[0]);
    let min_cell_for_budget = (aabb_area / (MAX_SURFELS as f32 * 0.45)).sqrt();
    let cell_size = (radius * CELL_FRAC)
        .max(min_cell_for_budget.min(radius * 0.65))
        .max(1e-5);
    let inv_cell = 1.0 / cell_size;

    let mut fallback_normals = if needs_fallback_normal {
        vec![[0.0f32; 3]; receiver_verts]
    } else {
        Vec::new()
    };

    // 2. Single-pass triangle extraction, fair per-part oversized-triangle
    //    subdivision, and area-conserving anisotropic surfel merging.
    let mut merger = SurfelMerger::new(raw_index_tris, bmin, inv_cell);
    let mut split_remaining: usize = MAX_SPLIT_BUDGET;
    let reserve_per_part = if casting_parts_left > 1 {
        (MAX_SPLIT_BUDGET / 2 / casting_parts_left).min(64)
    } else {
        0
    };
    let mut recv_base: usize = 0;

    let tri_stride_budget = raw_index_tris.min(RAW_TRI_SOFT_CAP);
    let tri_area_scale = if raw_index_tris > RAW_TRI_SOFT_CAP {
        raw_index_tris as f32 / RAW_TRI_SOFT_CAP as f32
    } else {
        1.0
    };
    let mut tri_seen: usize = 0;

    for part in &asset.parts {
        let v_len = part.vertices.len();
        let is_receiver = !opaque_only || !crate::geometry::translucent(part);
        let caster_w = part_caster_weight(part);
        let cast = caster_w >= 0.05;
        let collect_fb = needs_fallback_normal && is_receiver;
        if !cast && !collect_fb {
            tri_seen += part.indices.len() / 3;
            if is_receiver {
                recv_base += v_len;
            }
            continue;
        }

        let mut part_splits = 0usize;
        let mut part_splits_start = 0usize;
        if cast {
            casting_parts_left -= 1;
            let reserved_for_rest = casting_parts_left.saturating_mul(reserve_per_part);
            let available = split_remaining.saturating_sub(reserved_for_rest);
            part_splits = if casting_parts_left == 0 {
                split_remaining
            } else {
                let share = (available / (casting_parts_left + 1).min(4)).max(reserve_per_part);
                share
                    .min(available)
                    .max(reserve_per_part.min(split_remaining))
            };
            part_splits_start = part_splits;
        }

        for tri in part.indices.as_chunks::<3>().0 {
            let take = stride_take(tri_seen, raw_index_tris, tri_stride_budget);
            tri_seen += 1;
            if !take && !collect_fb {
                continue;
            }
            let (i0, i1, i2) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
            if i0 >= v_len || i1 >= v_len || i2 >= v_len {
                continue;
            }
            let p0 = part.vertices[i0].position;
            let p1 = part.vertices[i1].position;
            let p2 = part.vertices[i2].position;
            if !(finite3(p0) && finite3(p1) && finite3(p2)) {
                continue;
            }
            let e1 = sub(p1, p0);
            let e2 = sub(p2, p0);
            let cr = cross(e1, e2);
            let cr_sq = len_sq(cr);
            if !cr_sq.is_finite() || cr_sq <= 1e-22 {
                continue;
            }
            if collect_fb {
                for &idx in &[i0, i1, i2] {
                    let dst = &mut fallback_normals[recv_base + idx];
                    dst[0] += cr[0];
                    dst[1] += cr[1];
                    dst[2] += cr[2];
                }
            }
            if !cast || !take {
                continue;
            }
            let cr_len = cr_sq.sqrt();
            let inv_len = 1.0 / cr_len;
            let normal = [cr[0] * inv_len, cr[1] * inv_len, cr[2] * inv_len];
            let dir6 = normal_dir6(normal);
            let scale_w = caster_w * tri_area_scale;

            // Keep split target aligned with the current merge cell size so
            // coarsened huge designs don't waste splits below cell resolution.
            let eff_max_edge = max_edge.max(1.25 / merger.inv_cell);
            let eff_max_edge2 = eff_max_edge * eff_max_edge;
            let e3 = sub(p2, p1);
            let longest2 = len_sq(e1).max(len_sq(e2)).max(len_sq(e3));
            if longest2 > eff_max_edge2 && part_splits > 0 {
                let ratio = (longest2 / eff_max_edge2).sqrt();
                let needed = (2.0 * ratio.log2()).ceil().max(1.0) as u8;
                let depth_cap = if part_splits < 16 {
                    2
                } else if part_splits < 64 {
                    4
                } else {
                    MAX_SPLIT_DEPTH
                };
                let max_depth = needed.min(depth_cap);
                emit_subdivided_merged(
                    p0,
                    p1,
                    p2,
                    normal,
                    dir6,
                    scale_w,
                    eff_max_edge2,
                    max_depth,
                    &mut part_splits,
                    &mut merger,
                );
            } else {
                let r2 = 0.5 * cr_len * scale_w * FRAC_1_PI;
                let c = tri_centroid(p0, p1, p2);
                merger.insert(c, normal, dir6, r2);
            }
        }
        if cast {
            split_remaining = split_remaining.saturating_sub(part_splits_start - part_splits);
        }
        if is_receiver {
            recv_base += v_len;
        }
    }

    let mut surfels = merger.finish();
    if surfels.is_empty() {
        return vec![1.0; receiver_verts];
    }

    // 3. Build flat cache-aligned Barnes-Hut BVH with 4-wide SoA leaf blocks.
    let n_surfels = surfels.len();
    let est_nodes = (n_surfels / (LEAF_SIZE / 2).max(1)).saturating_mul(2) + 4;
    let mut nodes = Vec::with_capacity(est_nodes);
    let mut leaves4 = Vec::with_capacity(n_surfels.div_ceil(4) + est_nodes / 2);
    build_bvh(&mut surfels, 0, n_surfels, &mut nodes, &mut leaves4);

    // 4. Evaluate per-vertex exposure in exact receiver order.
    let mut out = Vec::with_capacity(receiver_verts);
    let max_visits = if receiver_verts > 40_000 {
        MAX_VISITS_HUGE
    } else {
        MAX_VISITS
    };
    let use_spatial_cache = receiver_verts > VERTEX_CACHE_THRESHOLD;
    let mut vcache = if use_spatial_cache {
        vec![(0u64, 1.0f32); VERTEX_CACHE_SIZE]
    } else {
        Vec::new()
    };
    // Fine ~4 mm step at R=0.16 m prevents blocky voxel banding on creases and
    // curved bevels while still deduplicating coincident seam/dense vertices.
    let cache_step = (radius * 0.025).max(1e-4);
    let inv_qpos = 1.0 / cache_step;
    let eval_v = |p: [f32; 3], n: [f32; 3]| {
        let occ = query_bvh(p, n, radius2, inv_radius2, max_visits, &nodes, &leaves4);
        (-OCCLUSION_GAIN * occ).exp().clamp(0.0, 1.0)
    };
    let mut v_idx: usize = 0;

    for part in &asset.parts {
        if opaque_only && crate::geometry::translucent(part) {
            continue;
        }
        for v in &part.vertices {
            let vis = if !finite3(v.position) {
                1.0
            } else if let Some(n) = resolve_normal(v.normal, &fallback_normals, v_idx) {
                let key = if use_spatial_cache {
                    vertex_cache_key(v.position, n, bmin, inv_qpos)
                } else {
                    0
                };
                if key != 0 {
                    let slot = (mix64(key) as usize) & VERTEX_CACHE_MASK;
                    let entry = vcache[slot];
                    if entry.0 == key {
                        entry.1
                    } else {
                        let res = eval_v(v.position, n);
                        vcache[slot] = (key, res);
                        res
                    }
                } else {
                    eval_v(v.position, n)
                }
            } else {
                1.0
            };
            out.push(vis);
            v_idx += 1;
        }
    }

    out
}

#[inline(always)]
fn normal_dir6(n: [f32; 3]) -> u64 {
    let ax = n[0].abs();
    let ay = n[1].abs();
    let az = n[2].abs();
    if ax >= ay && ax >= az {
        if n[0] >= 0.0 { 0 } else { 1 }
    } else if ay >= az {
        if n[1] >= 0.0 { 2 } else { 3 }
    } else if n[2] >= 0.0 {
        4
    } else {
        5
    }
}

#[inline(always)]
fn mix64(mut x: u64) -> u64 {
    x ^= x >> 33;
    x = x.wrapping_mul(0xff51_afd7_ed55_8ccd);
    x ^= x >> 33;
    x = x.wrapping_mul(0xc4ce_b9fe_1a85_ec53);
    x ^ (x >> 33)
}

#[inline(always)]
fn encode_oct14(n: [f32; 3]) -> u64 {
    let inv_l1 = 1.0 / (n[0].abs() + n[1].abs() + n[2].abs()).max(1e-20);
    let mut ox = n[0] * inv_l1;
    let mut oy = n[1] * inv_l1;
    if n[2] < 0.0 {
        let x = ox;
        let y = oy;
        ox = (1.0 - y.abs()).copysign(x);
        oy = (1.0 - x.abs()).copysign(y);
    }
    let qx = (((ox * 0.5 + 0.5) * 127.0 + 0.5) as u64).min(127);
    let qy = (((oy * 0.5 + 0.5) * 127.0 + 0.5) as u64).min(127);
    (qx << 7) | qy
}

#[inline]
fn vertex_cache_key(p: [f32; 3], n: [f32; 3], bmin: [f32; 3], inv_qpos: f32) -> u64 {
    let fx = (p[0] - bmin[0]) * inv_qpos + 0.5;
    let fy = (p[1] - bmin[1]) * inv_qpos + 0.5;
    let fz = (p[2] - bmin[2]) * inv_qpos + 0.5;
    if !(0.0..65_536.0).contains(&fx)
        || !(0.0..65_536.0).contains(&fy)
        || !(0.0..65_536.0).contains(&fz)
    {
        return 0;
    }
    let ix = fx as u64;
    let iy = fy as u64;
    let iz = fz as u64;
    let nbin = encode_oct14(n);
    (1u64 << 63) | (ix << 46) | (iy << 30) | (iz << 14) | nbin
}

#[inline]
fn part_caster_weight(part: &dream_scenery::Part) -> f32 {
    let alpha = if part.color[3].is_finite() {
        part.color[3].clamp(0.0, 1.0)
    } else {
        1.0
    };
    let emit = if part.emission.is_finite() && part.emission > 0.0 {
        part.emission
    } else {
        0.0
    };
    let mat_scale = match part.material.as_str() {
        "flame" | "foam" => 0.0,
        "light fibre" => 0.12,
        "blown glass" | "diffraction glass" | "prism" | "crystal" | "auto glass"
        | "coach glass" | "fresnel lens" | "glass" => 0.25,
        "fire opal" | "opal" => 0.35,
        "flow" => 0.20,
        _ => 1.0,
    };
    alpha * mat_scale / (1.0 + emit * 2.0)
}

#[inline(always)]
fn canon_f32(x: f32) -> u32 {
    if x == 0.0 {
        0
    } else if x.is_nan() {
        0x7fc0_0000
    } else {
        x.to_bits()
    }
}

#[derive(Clone, Copy)]
struct Hasher128 {
    h0: u64,
    h1: u64,
}

impl Hasher128 {
    const K0: u64 = 0xff51_afd7_ed55_8ccd;
    const K1: u64 = 0xc4ce_b9fe_1a85_ec53;

    #[inline(always)]
    fn new() -> Self {
        Self {
            h0: 0x9e37_79b9_7f4a_7c15,
            h1: 0xc2b2_ae3d_27d4_eb4f,
        }
    }

    #[inline(always)]
    fn write_u64(&mut self, x: u64) {
        self.h0 = (self.h0 ^ x).wrapping_mul(Self::K0);
        self.h1 = (self.h1 ^ x.rotate_left(29)).wrapping_mul(Self::K1);
    }

    #[inline(always)]
    fn write_pair(&mut self, a: u64, b: u64) {
        self.h0 = (self.h0 ^ a).wrapping_mul(Self::K0);
        self.h1 = (self.h1 ^ b).wrapping_mul(Self::K1);
    }

    #[inline(always)]
    fn finish(self) -> (u64, u64) {
        let a = mix64(self.h0 ^ self.h1.rotate_left(17));
        let b = mix64(self.h1 ^ self.h0.rotate_left(37));
        (a, b)
    }
}

fn asset_cache_key(
    asset: &Asset,
    opaque_verts: usize,
    total_verts: usize,
    total_indices: usize,
) -> CacheKey {
    let mut h = Hasher128::new();
    h.write_u64(asset.parts.len() as u64);
    for part in &asset.parts {
        let is_translucent = crate::geometry::translucent(part) as u64;
        let caster_bits = canon_f32(part_caster_weight(part)) as u64;
        h.write_u64((caster_bits << 1) | is_translucent);
        h.write_pair(part.vertices.len() as u64, part.indices.len() as u64);

        for v in &part.vertices {
            let p0 = canon_f32(v.position[0]) as u64;
            let p1 = canon_f32(v.position[1]) as u64;
            let p2 = canon_f32(v.position[2]) as u64;
            let n0 = canon_f32(v.normal[0]) as u64;
            let n1 = canon_f32(v.normal[1]) as u64;
            let n2 = canon_f32(v.normal[2]) as u64;
            h.write_pair(p0 | (p1 << 32), p2 | (n0 << 32));
            h.write_u64(n1 | (n2 << 32));
        }

        let (quads, rem) = part.indices.as_chunks::<4>();
        for &[a, b, c, d] in quads {
            h.write_pair(
                (a as u64) | ((b as u64) << 32),
                (c as u64) | ((d as u64) << 32),
            );
        }
        for &idx in rem {
            h.write_u64((idx as u64) | (1u64 << 63));
        }
    }
    let (h0, h1) = h.finish();
    CacheKey {
        h0,
        h1,
        parts: asset.parts.len(),
        opaque_verts,
        total_verts,
        total_indices,
    }
}

#[inline]
fn stride_take(idx: usize, total: usize, budget: usize) -> bool {
    if budget >= total {
        return true;
    }
    if budget == 0 {
        return false;
    }
    let a = ((idx as u128 + 1) * budget as u128) / total as u128;
    let b = (idx as u128 * budget as u128) / total as u128;
    a > b
}

/// Deterministically split an oversized triangle along its longest edge using
/// a small fixed stack and merge leaves directly into `merger`.
#[allow(clippy::too_many_arguments)]
fn emit_subdivided_merged(
    a: [f32; 3],
    b: [f32; 3],
    c: [f32; 3],
    normal: [f32; 3],
    dir6: u64,
    scale_w: f32,
    max_edge2: f32,
    max_depth: u8,
    split_remaining: &mut usize,
    merger: &mut SurfelMerger,
) {
    let mut stack = [([0.0f32; 3], [0.0f32; 3], [0.0f32; 3], 0u8); 20];
    let mut sp = 1usize;
    stack[0] = (a, b, c, 0);

    while sp > 0 {
        sp -= 1;
        let (p0, p1, p2, depth) = stack[sp];
        let d01 = dist_sq(p0, p1);
        let d12 = dist_sq(p1, p2);
        let d20 = dist_sq(p2, p0);
        let longest = d01.max(d12).max(d20);

        if depth >= max_depth
            || longest <= max_edge2
            || *split_remaining == 0
            || sp + 2 > stack.len()
        {
            let area = 0.5 * len_sq(cross(sub(p1, p0), sub(p2, p0))).sqrt() * scale_w;
            if area > 1e-12 {
                merger.insert(tri_centroid(p0, p1, p2), normal, dir6, area * FRAC_1_PI);
            }
            continue;
        }

        *split_remaining -= 1;
        let next_d = depth + 1;
        if d01 >= d12 && d01 >= d20 {
            let m = midpoint(p0, p1);
            stack[sp] = (p0, m, p2, next_d);
            stack[sp + 1] = (m, p1, p2, next_d);
        } else if d12 >= d20 {
            let m = midpoint(p1, p2);
            stack[sp] = (p0, p1, m, next_d);
            stack[sp + 1] = (p0, m, p2, next_d);
        } else {
            let m = midpoint(p2, p0);
            stack[sp] = (p0, p1, m, next_d);
            stack[sp + 1] = (m, p1, p2, next_d);
        }
        sp += 2;
    }
}

fn build_bvh(
    surfels: &mut [Surfel],
    start: usize,
    end: usize,
    nodes: &mut Vec<Node>,
    leaves4: &mut Vec<Surfel4>,
) -> usize {
    let node_idx = nodes.len();
    let count = end - start;

    let mut bmin = [f32::INFINITY; 3];
    let mut bmax = [f32::NEG_INFINITY; 3];
    let mut pmin = [f32::INFINITY; 3];
    let mut pmax = [f32::NEG_INFINITY; 3];
    for s in &surfels[start..end] {
        let r = s.r2.sqrt();
        for k in 0..3 {
            pmin[k] = pmin[k].min(s.pos[k]);
            pmax[k] = pmax[k].max(s.pos[k]);
            let span = r * (1.0 - s.normal[k] * s.normal[k]).max(0.0).sqrt();
            bmin[k] = bmin[k].min(s.pos[k] - span);
            bmax[k] = bmax[k].max(s.pos[k] + span);
        }
    }

    if count <= LEAF_SIZE {
        let node = pack_leaf(bmin, bmax, &surfels[start..end], leaves4);
        nodes.push(node);
        return node_idx;
    }

    let ext = [pmax[0] - pmin[0], pmax[1] - pmin[1], pmax[2] - pmin[2]];
    let axis = if ext[0] >= ext[1] && ext[0] >= ext[2] {
        0
    } else if ext[1] >= ext[2] {
        1
    } else {
        2
    };

    if ext[axis] <= 1e-9 {
        let node = pack_leaf(bmin, bmax, &surfels[start..end], leaves4);
        nodes.push(node);
        return node_idx;
    }

    let split_val = 0.5 * (pmin[axis] + pmax[axis]);
    let mut mid = partition_in_place(&mut surfels[start..end], axis, split_val) + start;

    if mid == start || mid == end {
        let half = count / 2;
        surfels[start..end]
            .select_nth_unstable_by(half, |a, b| a.pos[axis].total_cmp(&b.pos[axis]));
        mid = start + half;
    }

    nodes.push(Node {
        min: bmin,
        r2: 0.0,
        max: bmax,
        extent2: 0.0,
        center: [0.0; 3],
        ar: 0.0,
        avg_n: [0.0; 3],
        first_count: 0,
    });

    let left_idx = build_bvh(surfels, start, mid, nodes, leaves4);
    debug_assert_eq!(left_idx, node_idx + 1);
    let right_idx = build_bvh(surfels, mid, end, nodes, leaves4);

    let left = nodes[left_idx];
    let right = nodes[right_idx];

    let total_r2 = left.r2 + right.r2;
    let inv_r2 = if total_r2 > 1e-20 {
        1.0 / total_r2
    } else {
        0.0
    };
    let center = [
        (left.center[0] * left.r2 + right.center[0] * right.r2) * inv_r2,
        (left.center[1] * left.r2 + right.center[1] * right.r2) * inv_r2,
        (left.center[2] * left.r2 + right.center[2] * right.r2) * inv_r2,
    ];
    let avg_n = [
        (left.avg_n[0] * left.r2 + right.avg_n[0] * right.r2) * inv_r2,
        (left.avg_n[1] * left.r2 + right.avg_n[1] * right.r2) * inv_r2,
        (left.avg_n[2] * left.r2 + right.avg_n[2] * right.r2) * inv_r2,
    ];
    let extent2 = aabb_max_dist_sq(center, bmin, bmax);

    nodes[node_idx] = Node {
        min: bmin,
        r2: total_r2,
        max: bmax,
        extent2,
        center,
        ar: CREASE_ALPHA * total_r2.sqrt(),
        avg_n,
        first_count: (right_idx as u32) << 8,
    };
    node_idx
}

fn pack_leaf(bmin: [f32; 3], bmax: [f32; 3], slice: &[Surfel], leaves4: &mut Vec<Surfel4>) -> Node {
    let mut sum_r2 = 0.0f32;
    let mut cx = 0.0f32;
    let mut cy = 0.0f32;
    let mut cz = 0.0f32;
    let mut nx = 0.0f32;
    let mut ny = 0.0f32;
    let mut nz = 0.0f32;
    for s in slice {
        sum_r2 += s.r2;
        cx += s.pos[0] * s.r2;
        cy += s.pos[1] * s.r2;
        cz += s.pos[2] * s.r2;
        nx += s.normal[0] * s.r2;
        ny += s.normal[1] * s.r2;
        nz += s.normal[2] * s.r2;
    }
    let inv = if sum_r2 > 1e-20 { 1.0 / sum_r2 } else { 0.0 };
    let center = [cx * inv, cy * inv, cz * inv];
    let avg_n = [nx * inv, ny * inv, nz * inv];
    let extent2 = aabb_max_dist_sq(center, bmin, bmax);

    if slice.len() > LEAF_SIZE {
        return Node {
            min: bmin,
            r2: sum_r2,
            max: bmax,
            extent2,
            center,
            ar: CREASE_ALPHA * sum_r2.sqrt(),
            avg_n,
            first_count: 255,
        };
    }

    let first_block = leaves4.len() as u32;
    for chunk in slice.chunks(4) {
        let mut blk = Surfel4 {
            px: [1e9; 4],
            py: [1e9; 4],
            pz: [1e9; 4],
            nx: [0.0; 4],
            ny: [0.0; 4],
            nz: [0.0; 4],
            r2: [0.0; 4],
            ar: [0.0; 4],
        };
        for (k, s) in chunk.iter().enumerate() {
            blk.px[k] = s.pos[0];
            blk.py[k] = s.pos[1];
            blk.pz[k] = s.pos[2];
            blk.nx[k] = s.normal[0];
            blk.ny[k] = s.normal[1];
            blk.nz[k] = s.normal[2];
            blk.r2[k] = s.r2;
            blk.ar[k] = s.ar;
        }
        leaves4.push(blk);
    }
    let block_count = (leaves4.len() as u32 - first_block).min(254);

    Node {
        min: bmin,
        r2: sum_r2,
        max: bmax,
        extent2,
        center,
        ar: CREASE_ALPHA * sum_r2.sqrt(),
        avg_n,
        first_count: (first_block << 8) | block_count,
    }
}

#[inline]
fn partition_in_place(slice: &mut [Surfel], axis: usize, split: f32) -> usize {
    let mut i = 0usize;
    let mut j = slice.len();
    while i < j {
        if slice[i].pos[axis] < split {
            i += 1;
        } else {
            j -= 1;
            slice.swap(i, j);
        }
    }
    i
}

#[inline]
fn query_bvh(
    p: [f32; 3],
    n: [f32; 3],
    radius2: f32,
    inv_radius2: f32,
    max_visits: u32,
    nodes: &[Node],
    leaves4: &[Surfel4],
) -> f32 {
    let root = &nodes[0];
    if aabb_min_dist_sq(p, root.min, root.max) >= radius2
        || aabb_max_proj(p, n, root.min, root.max) <= 1e-6
    {
        return 0.0;
    }

    let mut stack = [0u32; 48];
    let mut sp = 1usize;
    stack[0] = 0;

    let mut occ = 0.0f32;
    let mut visits = 0u32;

    while sp > 0 {
        sp -= 1;
        let idx = stack[sp] as usize;
        let node = &nodes[idx];

        visits += 1;
        let count = node.first_count & 0xFF;
        let first = (node.first_count >> 8) as usize;

        if count > 0 {
            if count == 255 {
                occ += eval_node_surfel(p, n, node, radius2, inv_radius2);
                continue;
            }
            let end = first + count as usize;
            for blk in &leaves4[first..end] {
                occ += eval_surfel4(p, n, blk, inv_radius2);
            }
            continue;
        }

        let dx = node.center[0] - p[0];
        let dy = node.center[1] - p[1];
        let dz = node.center[2] - p[2];
        let l2 = dx * dx + dy * dy + dz * dz;
        let nd = n[0] * dx + n[1] * dy + n[2] * dz;

        // Only accept a Barnes-Hut parent approximation when its centroid lies
        // within `radius`; otherwise `eval_node_surfel_pre` would return 0 and
        // drop nearby children whose AABB still overlaps the contact sphere.
        if visits >= max_visits || (l2 < radius2 && nd > 0.0 && node.extent2 < THETA_SQ * l2) {
            occ += eval_node_surfel_pre(n, node, dx, dy, dz, l2, nd, radius2, inv_radius2);
            continue;
        }

        let left_idx = idx + 1;
        let right_idx = first;
        let left = &nodes[left_idx];
        let right = &nodes[right_idx];

        let dl = aabb_min_dist_sq(p, left.min, left.max);
        let dr = aabb_min_dist_sq(p, right.min, right.max);
        let l_ok = dl < radius2 && aabb_max_proj(p, n, left.min, left.max) > 1e-6;
        let r_ok = dr < radius2 && aabb_max_proj(p, n, right.min, right.max) > 1e-6;

        if l_ok && r_ok {
            if sp + 2 <= stack.len() {
                if dl <= dr {
                    stack[sp] = right_idx as u32;
                    stack[sp + 1] = left_idx as u32;
                } else {
                    stack[sp] = left_idx as u32;
                    stack[sp + 1] = right_idx as u32;
                }
                sp += 2;
            } else {
                occ += eval_node_surfel_pre(n, node, dx, dy, dz, l2, nd, radius2, inv_radius2);
            }
        } else if l_ok {
            stack[sp] = left_idx as u32;
            sp += 1;
        } else if r_ok {
            stack[sp] = right_idx as u32;
            sp += 1;
        }
    }

    occ
}

/// Branchless, monotonic, zero-`sqrt` approximation to `sqrt(a^2 + b^2)` for
/// `a, b >= 0` (exact at axes, within 3% everywhere, never overshoots).
#[inline(always)]
fn hypot_approx(a: f32, b: f32) -> f32 {
    a.max(b) + 0.35 * a.min(b)
}

/// Branchless, unconditionally-dividing 4-wide analytic surfel kernel. Keeping
/// all 4 lanes free of data-dependent branches lets LLVM auto-vectorize cleanly
/// into 128-bit SIMD (ARM64 NEON / x86 SSE) with zero `unsafe` code.
#[inline(always)]
fn eval_surfel4(p: [f32; 3], n: [f32; 3], s: &Surfel4, inv_radius2: f32) -> f32 {
    let mut lane = [0.0f32; 4];
    for k in 0..4 {
        let dx = s.px[k] - p[0];
        let dy = s.py[k] - p[1];
        let dz = s.pz[k] - p[2];
        let l2 = dx * dx + dy * dy + dz * dz;
        let nd = n[0] * dx + n[1] * dy + n[2] * dz;
        let nm = n[0] * s.nx[k] + n[1] * s.ny[k] + n[2] * s.nz[k];
        let bias = HORIZON_BIAS * nm.max(0.0);
        let m = if nd > 0.0 && l2 > 1e-12 && nd * nd > bias * bias * l2 {
            1.0f32
        } else {
            0.0f32
        };

        let pos_nd = nd.max(0.0);
        let opp_elev = CONTACT_ELEV * (-nm).max(0.0) * s.ar[k];
        let nd_eff = hypot_approx(pos_nd, opp_elev);

        let md = s.nx[k] * dx + s.ny[k] * dy + s.nz[k] * dz;
        let he = (-md).max(BACK_WEIGHT * md);
        let he_eff = hypot_approx(he, s.ar[k]);

        let r2 = s.r2[k];
        // Measure distance to the surfel disk edge along its tangent plane so
        // coarsened surfels on huge assets still reach nearby creases without
        // leaking past `radius` along the surfel normal.
        let t_dist = (l2 - md * md).max(0.0).sqrt();
        let dt = (t_dist - s.ar[k] * (1.0 / CREASE_ALPHA)).max(0.0);
        let l2_eff = md * md + dt * dt;
        let t = (1.0 - l2_eff * inv_radius2).max(0.0);
        let num = m * r2 * nd_eff * he_eff * (t * t);
        let den = (l2 + r2 + 1e-20) * (l2 + 0.5 * r2 + opp_elev * opp_elev + 1e-20);
        lane[k] = num / den;
    }
    (lane[0] + lane[1]) + (lane[2] + lane[3])
}

#[inline(always)]
fn eval_node_surfel(p: [f32; 3], n: [f32; 3], node: &Node, radius2: f32, inv_radius2: f32) -> f32 {
    let dx = node.center[0] - p[0];
    let dy = node.center[1] - p[1];
    let dz = node.center[2] - p[2];
    let l2 = dx * dx + dy * dy + dz * dz;
    let nd = n[0] * dx + n[1] * dy + n[2] * dz;
    eval_node_surfel_pre(n, node, dx, dy, dz, l2, nd, radius2, inv_radius2)
}

#[inline(always)]
#[allow(clippy::too_many_arguments)]
fn eval_node_surfel_pre(
    n: [f32; 3],
    node: &Node,
    dx: f32,
    dy: f32,
    dz: f32,
    l2: f32,
    nd: f32,
    radius2: f32,
    inv_radius2: f32,
) -> f32 {
    if l2 >= radius2 || l2 <= 1e-12 || nd <= 0.0 {
        return 0.0;
    }

    let nm = n[0] * node.avg_n[0] + n[1] * node.avg_n[1] + n[2] * node.avg_n[2];
    let bias = HORIZON_BIAS * nm.max(0.0);
    if nd * nd <= bias * bias * l2 {
        return 0.0;
    }

    let opp_elev = CONTACT_ELEV * (-nm).max(0.0) * node.ar;
    let nd_eff = hypot_approx(nd, opp_elev);

    let md = node.avg_n[0] * dx + node.avg_n[1] * dy + node.avg_n[2] * dz;
    let coh2 = len_sq(node.avg_n).min(1.0);
    let iso = (1.0 - coh2) / (1.0 + coh2);
    let he_coh = (-md).max(BACK_WEIGHT * md);
    let he = if iso > 0.02 {
        he_coh + iso * ISO_WEIGHT * l2.sqrt()
    } else {
        he_coh
    };
    let he_eff = hypot_approx(he, node.ar);

    let t = 1.0 - l2 * inv_radius2;
    let falloff = t * t;

    let r2 = node.r2;
    let num = r2 * nd_eff * he_eff * falloff;
    let den = (l2 + r2) * (l2 + 0.5 * r2 + opp_elev * opp_elev);
    num / den
}

#[inline]
fn resolve_normal(raw: [f32; 3], fallback: &[[f32; 3]], idx: usize) -> Option<[f32; 3]> {
    if finite3(raw) {
        let l2 = len_sq(raw);
        if l2 >= 1e-8 {
            let inv = 1.0 / l2.sqrt();
            return Some([raw[0] * inv, raw[1] * inv, raw[2] * inv]);
        }
    }
    if let Some(&fb) = fallback.get(idx) {
        let l2 = len_sq(fb);
        if l2 >= 1e-16 && l2.is_finite() {
            let inv = 1.0 / l2.sqrt();
            return Some([fb[0] * inv, fb[1] * inv, fb[2] * inv]);
        }
    }
    None
}

#[inline(always)]
fn aabb_min_dist_sq(p: [f32; 3], lo: [f32; 3], hi: [f32; 3]) -> f32 {
    let dx = (lo[0] - p[0]).max(0.0).max(p[0] - hi[0]);
    let dy = (lo[1] - p[1]).max(0.0).max(p[1] - hi[1]);
    let dz = (lo[2] - p[2]).max(0.0).max(p[2] - hi[2]);
    dx * dx + dy * dy + dz * dz
}

#[inline(always)]
fn aabb_max_dist_sq(p: [f32; 3], lo: [f32; 3], hi: [f32; 3]) -> f32 {
    let dx = (p[0] - lo[0]).abs().max((hi[0] - p[0]).abs());
    let dy = (p[1] - lo[1]).abs().max((hi[1] - p[1]).abs());
    let dz = (p[2] - lo[2]).abs().max((hi[2] - p[2]).abs());
    dx * dx + dy * dy + dz * dz
}

#[inline(always)]
fn aabb_max_proj(p: [f32; 3], n: [f32; 3], lo: [f32; 3], hi: [f32; 3]) -> f32 {
    let x = if n[0] >= 0.0 { hi[0] } else { lo[0] };
    let y = if n[1] >= 0.0 { hi[1] } else { lo[1] };
    let z = if n[2] >= 0.0 { hi[2] } else { lo[2] };
    (x - p[0]) * n[0] + (y - p[1]) * n[1] + (z - p[2]) * n[2]
}

#[inline(always)]
fn finite3(v: [f32; 3]) -> bool {
    v[0].is_finite() && v[1].is_finite() && v[2].is_finite()
}

#[inline(always)]
fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

#[inline(always)]
fn midpoint(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        0.5 * (a[0] + b[0]),
        0.5 * (a[1] + b[1]),
        0.5 * (a[2] + b[2]),
    ]
}

#[inline(always)]
fn tri_centroid(a: [f32; 3], b: [f32; 3], c: [f32; 3]) -> [f32; 3] {
    [
        (a[0] + b[0] + c[0]) * (1.0 / 3.0),
        (a[1] + b[1] + c[1]) * (1.0 / 3.0),
        (a[2] + b[2] + c[2]) * (1.0 / 3.0),
    ]
}

#[inline(always)]
fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

#[inline(always)]
fn len_sq(a: [f32; 3]) -> f32 {
    a[0] * a[0] + a[1] * a[1] + a[2] * a[2]
}

#[inline(always)]
fn dist_sq(a: [f32; 3], b: [f32; 3]) -> f32 {
    len_sq(sub(a, b))
}

#[inline]
fn write_packed(mesh: &mut crate::geometry::Mesh, values: &[f32]) {
    for (v, &light) in mesh.vertices.iter_mut().zip(values.iter()) {
        v.tint[3] = -1. - light;
    }
}

/// The source includes translucent parts which affect visibility but are
/// drawn in their own pass. Retain the same vertex order as Mesh::make.
pub(super) fn pack(asset: &Asset, mesh: &mut crate::geometry::Mesh) {
    let mut opaque_verts = 0usize;
    let mut total_verts = 0usize;
    let mut total_indices = 0usize;
    for part in &asset.parts {
        let nv = part.vertices.len();
        total_verts += nv;
        total_indices += part.indices.len();
        if !crate::geometry::translucent(part) {
            opaque_verts += nv;
        }
    }
    assert_eq!(
        mesh.vertices.len(),
        opaque_verts,
        "Opaque design has matching vertices"
    );
    if opaque_verts == 0 {
        return;
    }

    let raw_tris = total_indices / 3;
    if opaque_verts < CACHE_MIN_VERTS && raw_tris < CACHE_MIN_TRIS {
        let values = compute_exposure(asset, true);
        write_packed(mesh, &values);
        return;
    }

    let key = asset_cache_key(asset, opaque_verts, total_verts, total_indices);
    let hit = EXPOSURE_CACHE.with_borrow_mut(|cache| {
        if let Some(values) = cache.get(key) {
            write_packed(mesh, values);
            true
        } else {
            false
        }
    });
    if hit {
        return;
    }

    let values = compute_exposure(asset, true);
    write_packed(mesh, &values);
    EXPOSURE_CACHE.with_borrow_mut(|cache| {
        cache.insert(key, values.into_boxed_slice());
    });
}

#[cfg(test)]
mod tests;
