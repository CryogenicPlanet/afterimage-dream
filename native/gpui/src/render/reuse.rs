//! Triangle order. Every pass shades most vertices again, so neighbouring
//! triangles should come while the corners they share are still in the cache.

/// A short first-in, first-out cache. What suits it suits larger ones too.
const CACHE: u32 = 16;

/// Reorder whole triangles by fanning around recently shaded vertices, after
/// "Fast Triangle Reordering for Vertex Locality" (Sander et al., 2007).
pub(super) fn order<T: Copy + Ord>(indices: &mut [T]) {
    let source: Vec<[T; 3]> = indices.as_chunks::<3>().0.to_vec();
    let mut names: Vec<T> = source.as_flattened().to_vec();
    names.sort_unstable();
    names.dedup();
    let tris: Vec<[u32; 3]> = source
        .iter()
        .map(|t| t.map(|v| names.binary_search(&v).unwrap() as u32))
        .collect();
    // The triangles around each vertex, and how many of them are still to come.
    let mut live = vec![0u32; names.len()];
    for &v in tris.as_flattened() {
        live[v as usize] += 1;
    }
    let mut first = vec![0u32; names.len() + 1];
    for (v, n) in live.iter().enumerate() {
        first[v + 1] = first[v] + n;
    }
    let mut around = vec![0u32; 3 * tris.len()];
    let mut next = first.clone();
    for (t, tri) in tris.iter().enumerate() {
        for &v in tri {
            around[next[v as usize] as usize] = t as u32;
            next[v as usize] += 1;
        }
    }
    let mut shaded = vec![0u32; names.len()];
    let mut time = CACHE + 1;
    let mut done = vec![false; tris.len()];
    let mut recent: Vec<u32> = vec![];
    let mut unseen = 0..names.len() as u32;
    let mut out = indices.as_chunks_mut::<3>().0.iter_mut();
    let mut centre = unseen.next();
    while let Some(c) = centre {
        let fan = recent.len();
        for &t in &around[first[c as usize] as usize..first[c as usize + 1] as usize] {
            if std::mem::replace(&mut done[t as usize], true) {
                continue;
            }
            *out.next().unwrap() = source[t as usize];
            for v in tris[t as usize] {
                recent.push(v);
                live[v as usize] -= 1;
                if time - shaded[v as usize] > CACHE {
                    shaded[v as usize] = time;
                    time += 1;
                }
            }
        }
        // Prefer the oldest corner that will last until its own fan is complete.
        centre = recent[fan..]
            .iter()
            .filter(|&&v| live[v as usize] > 0)
            .max_by_key(|&&v| {
                let age = time - shaded[v as usize];
                if age + 2 * live[v as usize] <= CACHE {
                    age
                } else {
                    0
                }
            })
            .copied();
        while centre.is_none()
            && let Some(v) = recent.pop()
        {
            centre = (live[v as usize] > 0).then_some(v);
        }
        centre = centre.or_else(|| unseen.find(|&v| live[v as usize] > 0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Vertices shaded for each triangle.
    fn misses(indices: &[u16]) -> f32 {
        let mut cache = std::collections::VecDeque::new();
        let mut shaded = 0;
        for v in indices {
            if !cache.contains(v) {
                shaded += 1;
                cache.push_back(*v);
                if cache.len() > CACHE as usize {
                    cache.pop_front();
                }
            }
        }
        shaded as f32 / (indices.len() / 3) as f32
    }

    #[test]
    fn a_new_order_keeps_every_triangle_and_shades_fewer_vertices() {
        const SIDE: u16 = 40;
        let mut cells: Vec<u16> = (0..SIDE * SIDE).collect();
        cells.sort_by_key(|&c| c.wrapping_mul(40503));
        let mut indices: Vec<u16> = cells
            .iter()
            .flat_map(|c| {
                let v = c / SIDE * (SIDE + 1) + c % SIDE;
                let below = v + SIDE + 1;
                [v, below, v + 1, v + 1, below, below + 1]
            })
            .collect();
        let sorted = |ids: &[u16]| {
            let mut tris = ids.as_chunks::<3>().0.to_vec();
            tris.sort_unstable();
            tris
        };
        let (before, was) = (sorted(&indices), misses(&indices));
        order(&mut indices);
        assert_eq!(sorted(&indices), before);
        assert!(was > 1.9 && misses(&indices) < 0.8);
    }
}
