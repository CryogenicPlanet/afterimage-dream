//! Render the catchment at multiple scales. The inner rectangle is the actual
//! triangle grid used by navigation, collision and the ray picker. Extend its
//! axis smoothly at both ends so even a high view has continuous parallax.
//! Do this only when uploading a scene, never during AI edit preflight.
use super::{AXIS, Asset, Field, Grid, Landscape, N, RANGE, Vec3, Vista, vec2};

const RINGS: usize = 96;
const SIDE: usize = N + 2 * RINGS;

fn axis(i: usize) -> f32 {
    let j = i.clamp(RINGS, RINGS + N - 1);
    if i == j {
        return AXIS[i - RINGS];
    }
    let t = i.abs_diff(j) as f32;
    let h = AXIS[N - 1] - AXIS[N - 2];
    (RANGE + t * (h + t * 0.0238)) * if i < j { -1. } else { 1. }
}

impl Vista {
    /// Extend a generated landscape using its original seed and recipe.
    /// World edits at the edge, including cuts through a bank, flow straight
    /// into the outer mesh. No camera-dependent remeshing or edge skirts.
    pub fn panorama(&self, seed: u32, recipe: &Landscape) -> (Asset, Asset) {
        let (Some(site), Some(inner)) = (self.site, self.land.parts.first()) else {
            return (self.land.clone(), self.water.clone());
        };
        if inner.vertices.len() != N * N {
            return (self.land.clone(), self.water.clone());
        }
        let field = Field::new(site, recipe, seed);
        let axis: [f32; SIDE] = std::array::from_fn(axis);
        let course = axis.map(|x| field.river(x));
        let middle = RINGS..RINGS + N;
        let mut part = Grid::watershed::<SIDE>(|i, j| {
            if middle.contains(&i) && middle.contains(&j) {
                inner.vertices[(j - RINGS) * N + i - RINGS]
            } else {
                let p = vec2(axis[i], axis[j]);
                let bank = Field::setback(p.y, course[i]);
                field.vertex(p, field.height(p, bank), bank)
            }
        });
        // Join normals through the old rim. Keep every interior sample,
        // including the original light bake and triangulation.
        let inside = RINGS + 1..RINGS + N - 1;
        for j in 0..SIDE {
            for i in 0..SIDE {
                if inside.contains(&i) && inside.contains(&j) {
                    continue;
                }
                let at = |x: usize, z: usize| Vec3::from(part.vertices[z * SIDE + x].position);
                let dx = at((i + 1).min(SIDE - 1), j) - at(i.saturating_sub(1), j);
                let dz = at(i, (j + 1).min(SIDE - 1)) - at(i, j.saturating_sub(1));
                part.vertices[j * SIDE + i].normal = dz.cross(dx).normalize().into();
            }
        }
        let (mut land, water) = Grid {
            part,
            lighting: Vec::new(),
            parcels: Vec::new(),
            invalid: None,
        }
        .finish(field.sea);
        // From the hotel outwards, so that a ridge is drawn before whatever
        // it hides, whichever way the camera looks.
        let mut rings = vec![Vec::new(); SIDE / 2 + 1];
        let off = |i: usize| i.abs_diff(SIDE / 2);
        for t in land.parts[0].indices.chunks_exact(3) {
            let id = t[0] as usize;
            rings[off(id % SIDE).max(off(id / SIDE))].extend_from_slice(t);
        }
        land.parts[0].indices = rings.concat();
        (land, water)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vista::{Site, generate};
    #[test]
    fn panorama_has_no_separate_shore_or_seam() {
        let spec = Landscape {
            relief: 1.8,
            town: 0.,
            ..Default::default()
        };
        let site = Site::new(vec2(1., 3.), vec2(15., 9.), 11.85);
        let v = generate(613998, site, &spec).unwrap();
        let (land, water) = v.panorama(613998, &spec);
        let p = &land.parts[0];
        assert!(axis(0) < -600. && axis(SIDE - 1) > 600.);
        for j in 0..N {
            for i in 0..N {
                let a = &v.land.parts[0].vertices[j * N + i];
                let b = &p.vertices[(j + RINGS) * SIDE + i + RINGS];
                assert_eq!(a.position, b.position);
                assert_eq!(a.uv, b.uv);
            }
        }
        for i in 1..SIDE {
            assert!(axis(i) > axis(i - 1));
            assert!(
                water.parts[0]
                    .vertices
                    .iter()
                    .any(|v| v.position[0] == axis(i))
            );
        }
        assert!(p.vertices.iter().all(|v| v.normal[1] > 0.));
    }
}
