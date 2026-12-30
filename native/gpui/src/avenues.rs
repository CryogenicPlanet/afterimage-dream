//! Choose an exterior route once, when the edit is applied. Each point is a
//! vehicle pivot. Its Y is lift above the current walking surface, in metres.
use dream_scenery::vista::{Vista, WALK_LIMIT};
use glam::{Vec2, Vec3Swizzles, vec2};

type Route = Result<Vec<[f32; 3]>, String>;
const STEP: f32 = 0.34; // Overlap the walk map's 46 cm probes.
const N: usize = (2. * WALK_LIMIT / STEP) as usize + 1;
const HEADROOM: f32 = 4.3;

fn check(width: f32, length: f32, time: f32) -> Result<(), String> {
    if !time.is_finite()
        || [width, length]
            .iter()
            .any(|&d| !(d > 0. && d < 2. * WALK_LIMIT))
    {
        return Err("Use positive vehicle dimensions within the walkable landscape.".into());
    }
    Ok(())
}

fn line(a: Vec2, b: Vec2) -> Vec<[f32; 3]> {
    let mut ends = [[a.x, 0., a.y], [b.x, 0., b.y]];
    if b.y < a.y {
        ends.reverse()
    }
    ends.into()
}

fn paint(field: &mut [f32], center: Vec2, half: Vec2, value: f32) {
    let cell = |n: f32| ((n + WALK_LIMIT) / STEP).round().clamp(0., (N - 1) as f32) as usize;
    let lo = center - half;
    let hi = center + half;
    for z in cell(lo.y)..=cell(hi.y) {
        field[z * N + cell(lo.x)..=z * N + cell(hi.x)].fill(value);
    }
}

fn survey(view: &Vista, time: f32) -> (Vec<f32>, Vec<f32>) {
    let mut floor = vec![0.; N * N];
    let mut interest = vec![0.; N * N];
    for p in &view.parcels {
        if p.range.is_empty() || p.kind == "grass" {
            continue;
        }
        let mut half = p.half.xz();
        if view.instances[p.range.start].motion[2] != 0. {
            half = Vec2::splat(half.length());
        } else if p.kind == "tree" {
            // The walk map tests trunks and stone planters, excluding foliage.
            continue;
        }
        paint(&mut floor, p.center.xz(), half + 0.2, f32::NAN);
        if matches!(p.kind, "building" | "bridge" | "lamp" | "bench") {
            paint(&mut interest, p.center.xz(), half + 7., 0.4);
        }
    }
    // Keep clear of the entire sweep of a custom landmark. Avoid repeatedly
    // intersecting its triangles for every cell under its footprint.
    for model in &view.assemblies {
        let radius = model
            .model
            .parts
            .iter()
            .flat_map(|p| &p.vertices)
            .map(|v| v.position[0].hypot(v.position[2]))
            .fold(0., f32::max);
        for a in &model.anchors {
            let r = radius * a.transform.x_axis.length();
            paint(
                &mut floor,
                a.transform.w_axis.truncate().xz(),
                Vec2::splat(r + 0.25),
                f32::NAN,
            );
        }
    }
    // The land shader uses this same bank distance for the paved quays.
    for v in view.land.parts.iter().flat_map(|p| &p.vertices) {
        if (1.0..6.4).contains(&v.uv[0]) {
            let [x, _, z] = v.position;
            paint(&mut interest, vec2(x, z), Vec2::splat(0.5), 1.);
        }
    }
    for (i, h) in floor.iter_mut().enumerate() {
        if h.is_finite() {
            let p = vec2((i % N) as f32, (i / N) as f32) * STEP - WALK_LIMIT;
            *h = view
                .ground(p, time, false)
                .filter(|g| !g.water && g.bridge.is_none() && g.ceiling - g.floor > HEADROOM)
                .map_or(f32::NAN, |g| g.floor);
        }
    }
    (floor, interest)
}

/// Scan both street directions, allowing gentle angles along the river.
/// Keep each run straight so even the longest rigid carriage clears turns.
pub fn street(view: &Vista, width: f32, length: f32, time: f32) -> Route {
    check(width, length, time)?;
    let (floor, interest) = survey(view, time);
    let mut best = None;
    let mut high = f32::NEG_INFINITY;
    for ns in [true, false] {
        let index = |j: usize, i: usize| if ns { j * N + i } else { i * N + j };
        let side = if ns { Vec2::X } else { Vec2::Y };
        for lean in [0.0_f32, 0.03, -0.03, 0.08, -0.08, 0.16, -0.16, 0.27, -0.27] {
            let dir = if ns { vec2(lean, 1.) } else { vec2(1., lean) };
            let factor = dir.length();
            // Project onto a grid row. Reserve the front and rear corners of
            // an angled vehicle and one extra cell beyond each end.
            let r = (width * 0.5 + 0.10) * factor / STEP;
            let trim = length + width * lean.abs() + 2. * STEP;
            for stripe in 0..N {
                let base = side * (stripe as f32 * STEP - WALK_LIMIT);
                let mut begin = 0;
                let mut score = 0.;
                let mut prev = f32::NAN;
                for j in 0..N {
                    let mid = stripe as f32 + lean * (j as f32 - WALK_LIMIT / STEP);
                    if mid < r || mid + r > N as f32 - 1. {
                        begin = j + 1;
                        continue;
                    }
                    let k = index(j, mid.round() as usize);
                    let h = floor[k];
                    let pitch = (h - prev).abs();
                    prev = h;
                    let mut across = (mid - r).round() as usize..=(mid + r).round() as usize;
                    if !h.is_finite()
                        || pitch > 0.14
                        || across.any(|i| !(0.0..=0.24).contains(&(floor[index(j, i)] - h).abs()))
                    {
                        begin = j + 1;
                        score = 0.;
                        continue;
                    }
                    score += STEP * (1. + interest[k] - pitch.min(0.14) * 3.);
                    let distance = (j - begin) as f32 * STEP * factor - trim;
                    if distance < 3. {
                        continue;
                    }
                    let center = base + dir * ((begin + j) as f32 * 0.5 * STEP - WALK_LIMIT);
                    let rank = score - center.length() * 0.16 + distance.min(35.);
                    if rank > high {
                        high = rank;
                        let delta = dir / factor * distance.min(110.) * 0.5;
                        best = Some((center - delta, center + delta));
                    }
                }
            }
        }
    }
    best.map(|(a, b)| line(a, b)).ok_or_else(|| {
        "No clear street fits this vehicle. Try a smaller scale or clear the street first.".into()
    })
}

/// Require a stationary, continuous deck with dry approaches on both banks.
pub fn bridge(view: &Vista, width: f32, length: f32, time: f32) -> Route {
    check(width, length, time)?;
    let mut best = None;
    let mut high = f32::NEG_INFINITY;
    for lot in &view.parcels {
        if lot.kind != "bridge" || lot.range.is_empty() {
            continue;
        }
        let Some(span) = view.span(lot.key, time) else {
            continue;
        };
        let [_, _, spin, bob] = view.instances[lot.range.start].motion;
        // The lamps at ±1.56 m on a 3.32 m deck leave 2.71 m between caps.
        if width > span.width * 0.80 || spin != 0. || bob != 0. {
            continue;
        }
        let half = span.length * 0.5;
        let along = |s| span.center + span.axis * s;
        let section = |s: f32| -> Option<f32> {
            let p = along(s);
            let deck = (s.abs() <= half).then_some(lot.key);
            let floor = |p| {
                view.ground(p, time, false)
                    .filter(|g| !g.water && g.bridge == deck && g.ceiling - g.floor > HEADROOM)
                    .map(|g| g.floor)
            };
            let y = floor(p)?;
            // The centre probe covers the middle of a regular deck. Search
            // the full width on land too, where posts may stand in the lane.
            let reach = if s.abs() < half + STEP {
                (width * 0.5 - 0.19).max(0.)
            } else {
                width * 0.5
            };
            let n = if deck.is_some() {
                1
            } else {
                (reach / STEP).ceil() as usize
            };
            for i in 1..=n {
                let offset = span.axis.perp() * (reach * i as f32 / n as f32);
                if (floor(p - offset)? - y).abs() > 0.2 || (floor(p + offset)? - y).abs() > 0.2 {
                    return None;
                }
            }
            Some(y)
        };
        let Some(center) = section(0.) else { continue };
        let [a, b] = [-1., 1.].map(|sign| {
            let mut end = 0.;
            let mut prev = center;
            for j in 1..=((half + 20.) / STEP) as usize {
                let s = j as f32 * STEP;
                let Some(h) = section(sign * s) else { break };
                if (h - prev).abs() > 0.16 {
                    break;
                }
                prev = h;
                end = s;
            }
            end
        });
        let reserve = length * 0.5 + STEP;
        if a.min(b) < half + 2. * STEP || a.min(b) < reserve + 1. {
            continue;
        }
        let score = a + b - span.center.length() * 0.4;
        if score > high {
            high = score;
            best = Some(line(along(reserve - a), along(b - reserve)));
        }
    }
    best.ok_or_else(|| {
        "No stable bridge has enough clearance. Try a smaller vehicle or widen a bridge.".into()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use dream_scenery::vista::{self, Landscape, Site};

    fn hotel(spec: Landscape) -> Vista {
        let site = Site::new(Vec2::ZERO, vec2(24., 17.), 11.85);
        vista::generate(1737324, site, &spec).unwrap()
    }

    #[test]
    fn street_clears_the_sleeper_including_both_ends() {
        let view = hotel(Landscape::default());
        let path = street(&view, 3.4, 18.11, 0.).unwrap();
        let [a, b] = [path[0], path[1]].map(|[x, y, z]| {
            assert_eq!(y, 0.);
            vec2(x, z)
        });
        assert!(a.distance(b) > 20.);
        let scaled = street(&view, 2.448, 13.04, 0.).unwrap();
        assert!(glam::Vec3::from(scaled[0]).distance(scaled[1].into()) > 35.);
        let axis = (b - a).normalize();
        for i in 0..=300 {
            let c = (a - axis * 9.055).lerp(b + axis * 9.055, i as f32 / 300.);
            for j in -5..=5 {
                let p = c + axis.perp() * (j as f32 * 0.3);
                let g = view.ground(p, 0., false).unwrap();
                assert!(!g.water && g.bridge.is_none() && g.ceiling - g.floor > HEADROOM);
            }
        }
        assert!(street(&view, f32::NAN, 18., 0.).is_err());
        assert!(street(&view, 3.4, 180., 0.).is_err());
    }

    #[test]
    fn bridge_clears_lamps_and_meets_both_banks() {
        let view = hotel(Landscape::default());
        assert!(bridge(&view, 3.4, 18.11, 0.).is_err());
        let path = bridge(&view, 2.448, 13.04, 0.).unwrap();
        let [a, b] = [path[0], path[1]].map(|[x, _, z]| vec2(x, z));
        let axis = (b - a).normalize();
        let floor = |p| view.ground(p, 0., false).unwrap();
        assert!(floor((a + b) * 0.5).bridge.is_some());
        for p in [a - axis * 6.52, b + axis * 6.52] {
            let g = floor(p);
            assert!(!g.water && g.bridge.is_none());
        }
        for patch in [
            serde_json::json!({"hidden":true}),
            serde_json::json!({"spin":5}),
            serde_json::json!({"lift":1.}),
        ] {
            let spec = serde_json::from_value(
                serde_json::json!({"districts":[{"target":"bridge","patch":patch}]}),
            )
            .unwrap();
            assert!(bridge(&hotel(spec), 2., 5., 0.).is_err());
        }
    }
}
