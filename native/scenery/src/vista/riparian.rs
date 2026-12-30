//! Pockets of trailing foliage on the wet face below the paved walk.
use super::{settlement::Lot, *};
use std::f32::consts::TAU;

// Above the grove, verge and planter grids. Each root has a stable address,
// independent of its neighbours and of which bank is painted out.
const FIRST: u32 = 12_000;
const POCKETS: u32 = 24;

fn foliage(leaves: u32, sun: f32) -> u32 {
    let channel = |shift: u32, gain: f32| {
        let c = ((leaves >> shift) & 255) as f32;
        ((c * (0.8 + sun * gain)).min(255.) as u32) << shift
    };
    channel(16, 4.8) | channel(8, 1.62) | channel(0, 0.49)
}

// A rotating plant sweeps a larger circle about its root than about the
// bounding box centre. Keep the whole circle clear of the rail and deck.
fn spin_root(site: Site, parcel: &Parcel, mut q: Vec2) -> Vec2 {
    let center = vec2(parcel.center.x, parcel.center.z);
    let half = vec2(parcel.half.x, parcel.half.z);
    let radius = (half + (center - q).abs()).length() + 0.2;
    if let Some([x, width, _]) = site.corridor {
        let gap = q.x - x;
        if gap.abs() < width + radius {
            q.x = x + gap.signum() * (width + radius);
        }
    }
    let d = q - site.center;
    let margin = site.half + Vec2::splat(radius);
    let inset = margin - d.abs();
    if inset.min_element() > 0. {
        let side = vec2(site.center.x + d.x.signum() * margin.x, q.y);
        if inset.x < inset.y && site.distance(side) >= radius - 0.001 {
            q = side;
        } else {
            q.y = site.center.y + d.y.signum() * margin.y;
        }
    }
    q
}

// A trailing crown hangs well beyond the shore. The generic parcel pivot is
// the centre of its box, often over deep water. After a district edit, seat
// the actual root on its new triangle and preserve any authored lift.
fn rooted(
    f: &Field,
    g: &mut Grid,
    out: &mut Vec<Instance>,
    mark: district::Begin,
    kind: &'static str,
    key: u32,
    base: Vec3,
) {
    let p = vec2(base.x, base.z);
    let id = g.parcels.len();
    g.group(mark, f, out, kind, key, p);
    if f.spec.districts.is_empty() || id == g.parcels.len() {
        return;
    }
    let range = g.parcels[id].range.clone();
    let Some(first) = out[range.clone()].first() else {
        return;
    };
    let root = first.transform.w_axis;
    let spinning = first.motion[2] != 0.;
    let mut q = vec2(root.x, root.z);
    if spinning {
        q = spin_root(f.site, &g.parcels[id], q);
        if q.length() > 123. && q.distance_squared(p) > 0.001 {
            g.invalid = Some(
                "The spinning plant would leave the landscape. Move it closer or reduce its size.",
            );
            return;
        }
    }
    let lift = f
        .spec
        .districts
        .iter()
        .rev()
        .filter(|d| d.matches(kind, key, p))
        .find_map(|d| d.samples.get(&key).unwrap_or(&d.patch).lift)
        .unwrap_or_default();
    let dy = (g.sample(q) - g.sample(p)) + (base.y - root.y) + lift;
    let offset = vec3(q.x - root.x, dy, q.y - root.z);
    g.parcels[id].center += offset;
    // Each spray or tree emitted one contact shadow immediately before grouping.
    if kind != "rock"
        && let Some((point, ..)) = g.lighting.last_mut()
    {
        *point = q;
    }
    for part in &mut out[range] {
        part.transform.w_axis += offset.extend(0.);
        if spinning {
            part.motion[0] = q.x;
            part.motion[1] = q.y;
        }
    }
}

pub(super) fn plant(f: &Field, g: &mut Grid, out: &mut Vec<Instance>, lots: &[Lot]) {
    if f.spec.river < 2. || (f.spec.forest == 0. && f.spec.fields.forest.is_empty()) {
        return;
    }
    for side in [-1., 1.] {
        let inland = Vec2::Y * side;
        for i in 0..POCKETS {
            let slot = i + if side > 0. { POCKETS } else { 0 };
            let seed = f.seed ^ (slot * 7817 + 35803);
            let r = |j| noise(seed ^ j);
            let x = (i as f32 - 11.5 + 0.79 * (r(0) - 0.5)) * 7.4;
            let vigor = 0.77 + 0.49 * r(1);
            let extent = 0.45 + 0.43 * r(2);
            // One draw for the whole pocket. Each side shoot samples the
            // masks again, so a cleared strip can cut through the clump.
            let chance = r(3);
            for j in 0u32..7 {
                let k = |n| r(71 + j * 53 + n);
                let offset = if j == 0 {
                    0.
                } else {
                    let dir = if j % 2 == 0 { 1. } else { -1. };
                    dir * (j.div_ceil(2) as f32 + 0.78 * (k(0) - 0.5)) * extent
                };
                let u = x + offset;
                let (z, w) = f.river(u);
                let edge = vec2(u, z + side * w);
                let p = edge + inland * (0.16 + 0.21 * k(1));
                let density = f.town(p) * f.forest(p);
                if chance >= density
                    || f.site.distance(p) < 2.5
                    || p.y.abs() > RANGE - 3.
                    || lots.iter().any(|l| l.contains(p, 0.46))
                {
                    continue;
                }
                // Cut, flooded or stranded banks lose the entire root. Use
                // the actual terrain triangle, including sculpted slopes.
                let y = g.sample(p);
                if !(0.04..1.02).contains(&(y - f.sea))
                    || g.sample(edge - inland * 0.43) >= f.sea
                    || g.sample(edge + inland * 1.03) < f.sea + 0.49
                {
                    continue;
                }
                let key = FIRST + 8 * slot + j;
                let base = vec3(p.x, y - 0.043, p.y);
                let size = vigor
                    * (1. - 0.097 * offset.abs())
                    * (0.76 + 0.46 * k(2))
                    * (0.66 + 0.34 * fade(2., 6., w));
                let sun = 0.07 + 0.66 * r(4) + 0.49 * k(3);
                // At the waterline, exposed stone breaks up the flat edge.
                let shore = edge + inland * 0.075;
                let h = g.sample(shore);
                if k(19) < 0.78 * f.spec.rocks
                    && (h - f.sea).abs() < 0.25
                    && f.forest(shore) > 0.
                    && f.town(shore) > 0.
                {
                    let mark = g.mark(out);
                    let edge_z = |x| {
                        let (z, w) = f.river(x);
                        z + side * w
                    };
                    let slope = edge_z(u + 0.5) - edge_z(u - 0.5);
                    let stone = vec3(u, h - 0.072, shore.y);
                    place(
                        out,
                        Piece::Rock((k(20) * 2.999) as u8),
                        stone,
                        vec3(
                            0.49 + 0.44 * k(21),
                            0.19 + 0.14 * k(22) + 0.045 * f.spec.relief,
                            0.19 + 0.12 * k(23),
                        ),
                        -slope.atan(),
                        0x6b6968,
                        k(24),
                    );
                    rooted(f, g, out, mark, "rock", key, stone);
                }
                let mark = g.mark(out);
                // Tilt each spread of fronds toward the water after
                // varying the angles of the blades around their root.
                let mut spray = |species, angle, scale, light, seed| {
                    let tilt = Quat::from_rotation_x(-side * angle);
                    let shape = Mat4::from_scale_rotation_translation(scale * size, tilt, base);
                    out.push(Instance {
                        piece: Piece::Reed(species),
                        transform: shape * Mat4::from_rotation_y(TAU * seed),
                        color: foliage(f.spec.leaves, light),
                        seed,
                        course: [0.; 2],
                        motion: [0.; 4],
                    });
                };
                spray(
                    1,
                    1.13 + 0.79 * k(4),
                    vec3(0.74, 1.67, 0.54),
                    sun * 0.79,
                    k(5),
                );
                spray(
                    1,
                    0.32 + 0.83 * k(6),
                    vec3(0.77, 1.26, 0.67),
                    sun * 0.54,
                    k(7),
                );
                if k(8) < 0.78 {
                    let species = if k(9) < 0.58 { 2 } else { 0 };
                    spray(
                        species,
                        0.10 + 0.64 * k(10),
                        vec3(0.51, 1.28, 0.49),
                        sun * 1.27,
                        k(11),
                    );
                }
                g.light(p, 1.23 * size, -0.35);
                rooted(f, g, out, mark, "grass", key, base);
                let willow = j == 0;
                let (draw, rate, clear) = if willow {
                    (r(5), 0.66, 0.84)
                } else {
                    (k(12), 0.37, 0.56)
                };
                if w > 4.5
                    && draw < rate * f.spec.canopy
                    && f.site.distance(p) > f.spec.clearing.max(3.5)
                    && !lots.iter().any(|l| l.contains(p, clear))
                {
                    let mark = g.mark(out);
                    let (species, dims, lean, light) = if willow {
                        (
                            1,
                            vec3(1.46 + 1.13 * r(7), 3.13 + 2.62 * r(6), 1.44 + 0.47 * r(8)),
                            0.56 + 0.36 * r(8),
                            sun * 0.58,
                        )
                    } else {
                        (
                            if k(13) < 0.5 { 0 } else { 2 },
                            vec3(1.30, 0.45 + 0.85 * k(14), 0.84) * size,
                            0.48 + 0.24 * k(15),
                            sun * (0.51 + 0.84 * k(16)),
                        )
                    };
                    // Spread the crown along the walk, keeping solid trunks
                    // on the narrow slope between the two routes.
                    let mut transform =
                        Mat4::from_scale_rotation_translation(dims, Quat::IDENTITY, base)
                            * Mat4::from_rotation_y(TAU * k(17));
                    transform.y_axis.z = -side * lean;
                    out.push(Instance {
                        piece: Piece::Broadleaf(species),
                        transform,
                        color: foliage(f.spec.leaves, light),
                        seed: k(18),
                        course: [0.; 2],
                        motion: [0.; 4],
                    });
                    g.light(p, dims.x + 0.3, -0.49);
                    rooted(f, g, out, mark, "tree", key, base);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn site() -> Site {
        Site::new(Vec2::ZERO, vec2(24., 17.), 11.85)
    }

    fn garden(p: &Parcel) -> bool {
        (FIRST..FIRST + 2 * POCKETS * 8).contains(&p.key)
            && matches!(p.kind, "tree" | "grass" | "rock")
    }

    fn beds(v: &Vista) -> impl Iterator<Item = &Parcel> {
        v.parcels.iter().filter(|p| garden(p))
    }

    #[test]
    fn roots_use_the_edited_shore_only() {
        let mut land = Landscape {
            town: 1.,
            forest: 1.,
            canopy: 1.,
            relief: 0.22,
            river: 10.,
            ..Default::default()
        };
        let v = generate(613998, site(), &land).unwrap();
        for kind in ["tree", "grass", "rock"] {
            assert!(beds(&v).any(|p| p.kind == kind), "missing {kind}");
        }
        let bank = beds(&v).next().unwrap().base;
        land.brushes.push(Brush {
            x: bank.x,
            z: bank.y,
            radius: 8.,
            rise: 17.,
        });
        let edited = generate(613998, site(), &land).unwrap();
        assert!(beds(&edited).any(|p| p.base.distance(bank) > 8.));
        assert!(!beds(&edited).any(|p| p.base == bank));
        let f = Field::new(site(), &land, 613998);
        for p in beds(&edited) {
            let (y, sea) = edited.terrain(p.base).unwrap();
            let low = if p.kind == "rock" { -0.25 } else { 0.04 };
            assert!((low..1.02).contains(&(y - sea.unwrap())));
            assert!(f.bank(p.base) < 0.65);
            let root = edited.instances[p.range.start].transform.w_axis;
            assert_eq!(vec2(root.x, root.z), p.base);
            assert!((root.y - y).abs() < 0.14);
        }
        for level in [-36., 36.] {
            land.brushes.clear();
            land.water = level;
            assert_eq!(beds(&generate(613998, site(), &land).unwrap()).count(), 0);
        }
    }

    #[test]
    fn masks_and_deletion_cover_whole_plants() {
        let mut land = Landscape {
            town: 0.,
            forest: 0.,
            ..Default::default()
        };
        let mask = |left: usize, right: usize| {
            (0..SIDE * SIDE)
                .map(|k| {
                    if (left..right).contains(&(k % SIDE)) {
                        1000
                    } else {
                        0
                    }
                })
                .collect()
        };
        land.fields.town = mask(0, SIDE / 2);
        land.fields.forest = mask(SIDE / 4, SIDE);
        let v = generate(613998, site(), &land).unwrap();
        let f = Field::new(site(), &land, 613998);
        assert!(beds(&v).all(|p| f.town(p.base) > 0. && f.forest(p.base) > 0.));
        let plant = beds(&v).find(|p| p.range.len() > 1).unwrap();
        land.districts.push(District {
            target: plant.id(),
            area: None,
            samples: Default::default(),
            patch: Adjustment {
                hidden: Some(true),
                ..Default::default()
            },
        });
        let changed = generate(613998, site(), &land).unwrap();
        let hidden = beds(&changed).find(|p| p.id() == plant.id()).unwrap();
        assert!(hidden.range.is_empty());
        assert_eq!(
            v.instances.len() - changed.instances.len(),
            plant.range.len()
        );
    }

    #[test]
    fn moved_roots_keep_soil_contact_without_erasing_deliberate_lift() {
        let mut land = Landscape::default();
        let v = generate(613998, site(), &land).unwrap();
        let start = beds(&v)
            .find(|p| p.kind == "grass" && p.base.x.abs() < 25.)
            .unwrap();
        let id = start.id();
        land.districts.push(District {
            target: id.clone(),
            area: None,
            samples: Default::default(),
            patch: Adjustment {
                dx: Some(1.31),
                dz: Some(1.66),
                scale: Some(1.45),
                yaw: Some(68.),
                lift: Some(0.18),
                spin: Some(45.),
                ..Default::default()
            },
        });
        let edited = generate(613998, site(), &land).unwrap();
        let next = beds(&edited).find(|p| p.id() == id).unwrap();
        assert_eq!(start.range.len(), next.range.len());
        for i in &edited.instances[next.range.clone()] {
            let root = i.transform.w_axis;
            let h = edited.terrain(vec2(root.x, root.z)).unwrap().0;
            assert_eq!([i.motion[0], i.motion[1]], [root.x, root.z]);
            assert!(
                (root.y - h - 0.18).abs() < 0.12,
                "{} drifted {:.2}m",
                id,
                root.y - h - 0.18
            );
        }
    }

    #[test]
    fn boulders_and_trunks_leave_the_river_and_towpath_open() {
        let land = Landscape {
            forest: 1.,
            town: 1.,
            canopy: 1.,
            rocks: 1.,
            river: 10.,
            water: 0.08,
            ..Default::default()
        };
        let seed = 5975;
        let mut control = generate(seed, site(), &land).unwrap();
        let test = generate(seed, site(), &land).unwrap();
        control.parcels.retain(|p| !garden(p));
        assert!(control.parcels.len() < test.parcels.len());
        for i in -650..=650 {
            let x = i as f32 * 0.1;
            let (z, w) = land.river_at(seed, site(), x);
            for side in [-1., 1.] {
                for edge in [-1., 1.] {
                    let p = vec2(x, z + side * (w + edge));
                    if control.ground(p, 0., edge < 0.).is_some() {
                        assert!(test.ground(p, 0., edge < 0.).is_some(), "blocked {p:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn spinning_sprays_stay_anchored_along_the_track() {
        let mut site = site();
        site.corridor = Some([7., 1.5, -3.]);
        let mut land = Landscape {
            town: 1.,
            forest: 1.,
            canopy: 1.,
            river: 10.,
            ..Default::default()
        };
        for kind in ["tree", "grass", "rock"] {
            land.districts.push(District {
                target: kind.into(),
                area: Some([0., -38., 21.]),
                samples: Default::default(),
                patch: Adjustment {
                    spin: Some(35.),
                    scale: Some(1.45),
                    ..Default::default()
                },
            });
        }
        for seed in [613998, 5975, 4728] {
            let v = generate(seed, site, &land).unwrap();
            let mut total = 0;
            for p in beds(&v) {
                let i = v.instances[p.range.start];
                if i.motion[2] == 0. {
                    continue;
                }
                let root = i.transform.w_axis;
                let q = vec2(root.x, root.z);
                let r = vec2(i.motion[0], i.motion[1]);
                assert!(q.distance(r) < 1e-4);
                let sweep = vec2(p.half.x, p.half.z) + (vec2(p.center.x, p.center.z) - q).abs();
                assert!(site.distance(q) >= sweep.length() + 0.19);
                let h = v.terrain(q).unwrap().0;
                assert!((root.y - h).abs() < 0.1);
                total += 1;
            }
            assert!(total > 25);
        }
    }
}
