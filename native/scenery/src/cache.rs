use crate::{Asset, build};
use std::{collections::VecDeque, sync::Arc};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Detail {
    Near,
    Far,
}

/// Small LRU for templates. Instancing renderers can key GPU entries by the
/// same tuple. Eviction never invalidates a live object or forces a clone.
type Entry = (String, u32, u32, Detail, Arc<Asset>);
pub struct Library {
    capacity: usize,
    used: usize,
    cache: VecDeque<Entry>,
}
impl Asset {
    pub fn bytes(&self) -> usize {
        self.parts
            .iter()
            .map(|p| {
                p.vertices.capacity() * size_of::<crate::Vertex>()
                    + p.indices.capacity() * 4
                    + p.material.capacity()
                    + size_of::<crate::Part>()
            })
            .sum::<usize>()
            + self.boxes.capacity() * size_of::<[f32; 6]>()
    }
    pub fn triangles(&self) -> usize {
        self.parts.iter().map(|p| p.indices.len() / 3).sum()
    }
}
impl Library {
    pub fn new(bytes: usize) -> Self {
        Self {
            capacity: bytes,
            used: 0,
            cache: VecDeque::new(),
        }
    }
    pub fn cached_bytes(&self) -> usize {
        self.used
    }
    pub fn get(
        &mut self,
        kind: &str,
        seed: u32,
        gravity: f32,
        detail: Detail,
    ) -> Option<Arc<Asset>> {
        let g = match kind {
            "waterfall" | "fountain" => gravity,
            _ => 1.,
        };
        let key = g.to_bits();
        if let Some(i) = self
            .cache
            .iter()
            .position(|e| e.0 == kind && e.1 == seed && e.2 == key && e.3 == detail)
        {
            let entry = self.cache.remove(i).unwrap();
            let asset = Arc::clone(&entry.4);
            self.cache.push_front(entry);
            return Some(asset);
        }
        let asset = Arc::new(build(kind, seed, g, detail)?);
        let size = asset.bytes();
        if size <= self.capacity {
            while self.used > self.capacity - size {
                self.used -= self.cache.pop_back().unwrap().4.bytes();
            }
            self.used += size;
            self.cache
                .push_front((kind.to_owned(), seed, key, detail, asset.clone()));
        }
        Some(asset)
    }
}
