//! One replaceable face per palette slot. Indices (including all three
//! simplified meshes), ribbons and clothing remain on the original model.
use super::{
    CAST, CastPart, Model, Renderer, TV, Use, VISITORS, View, cast_slice, gpu, group, init,
    model_id, reflections::SkinKind, texture,
};
use crate::wardrobe::{Wardrobe, identity::Identity};
use glam::Vec3;
use rayon::prelude::*;

pub(super) struct Portrait {
    identity: Identity,
    pub eyes: [Vec3; 2],
    vertices: gpu::Buffer,
    skin: gpu::BindGroup,
    eye: gpu::BindGroup,
    brow: gpu::BindGroup,
    lash: gpu::BindGroup,
    hair: gpu::BindGroup,
}

pub(super) struct Studio {
    maps: texture::Maps,
    pub slots: [Option<Portrait>; CAST + VISITORS],
}

impl Studio {
    pub fn new(maps: texture::Maps) -> Self {
        Self {
            maps,
            slots: std::array::from_fn(|_| None),
        }
    }
    fn fit(
        &self,
        d: &gpu::Device,
        layout: &gpu::BindGroupLayout,
        rack: &Wardrobe,
        rig: usize,
        cast: &[Model],
        identity: Identity,
    ) -> Portrait {
        let f = identity.generate();
        let (v, eyes) = cast[rig].head.sculpt(f, &cast[f.brow].head);
        let mut hair = texture::hair_tint(f.hair);
        // Vary melanin within each swatch, keeping the highlight below
        // the bright golds of the wedding jewellery.
        let dye = if matches!(f.hair, 4 | 12) { 0.53 } else { 0.92 };
        for c in &mut hair[..3] {
            *c *= dye * (1. + 0.32 * f.tone);
        }
        let bind = |kind: &str, donor: usize| {
            let part = rack.actors()[donor]
                .parts
                .iter()
                .find(|p| p.kind == kind)
                .expect("fitted face part");
            let crate::geometry::Paint(mut tint, params) = texture::fabric(part, rig);
            let mut fabric = [[0.; 4]; 10];
            if kind == "hair" {
                tint = hair;
            }
            tint[3] = rack.actors()[rig].height;
            fabric[0] = tint;
            fabric[1] = params;
            fabric[2] = hair;
            // Head materials never burn. Use spare seam rows for the
            // complexion, brow density and lay of the locks.
            fabric[3] = [f.age, f.warmth, f.tone, 1.];
            fabric[4] = [f.sweep, f.loft, f.thickness, 0.];
            let material = init(d, "Portrait", Use::UNIFORM, cast_slice(&fabric));
            let albedo = if kind == "hair" {
                "strands"
            } else {
                &part.albedo
            };
            group(
                d,
                layout,
                &[
                    TV(&self.maps[albedo]),
                    TV(&self.maps["flat"]),
                    material.as_entire_binding(),
                ],
            )
        };
        Portrait {
            identity,
            eyes,
            vertices: init(d, "Face", Use::VERTEX, cast_slice(&v)),
            skin: bind("skin", f.skin),
            eye: bind("eye", f.iris),
            brow: bind("brow", f.brow),
            lash: bind("lash", rig),
            hair: bind("hair", rig),
        }
    }

    pub fn dress<'a>(
        &'a self,
        id: usize,
        model: &'a Model,
        part: &'a CastPart,
    ) -> (&'a gpu::Buffer, &'a gpu::BindGroup) {
        if let Some(face) = &self.slots[id] {
            let m = match part.kind {
                SkinKind::Skin => &face.skin,
                SkinKind::Eye => &face.eye,
                SkinKind::Brow => &face.brow,
                SkinKind::Lash => &face.lash,
                SkinKind::Hair => return (&model.vertices, &face.hair),
                SkinKind::Cloth => return (&model.vertices, &part.material),
            };
            (&face.vertices, m)
        } else {
            (&model.vertices, &part.material)
        }
    }
}

impl Renderer {
    pub(super) fn prepare_portraits(&mut self, v: &mut View) {
        // Work on the renderer's private copy, so the HUD, AI and saved
        // portrait still use the resident's original index. Keep the veil,
        // flowers, jewellery and other signatures with their owners.
        if v.depth == dream_layers::Depth::Memory {
            for id in 0..crate::data::NAMES.len() {
                if v.present[id]
                    && let Some(slot) = Identity::projection(v.venue.seed, v.scene_id, id)
                        .and_then(Identity::understudy)
                    && !v.present[slot]
                {
                    v.present.swap(id, slot);
                    v.cast.swap(id, slot);
                }
            }
        }
        let mut missing = Vec::new();
        for id in 0..CAST + v.visitors.len().min(VISITORS) {
            if id < CAST && !v.present[id] {
                continue;
            }
            // The mezzanine mirrors the dancing motions, never the faces.
            // The promenade can occupy these same visitor slots later.
            let slot = if id >= CAST && v.visitors[id - CAST].frame == crate::mezzanine::reflect() {
                id + CAST + VISITORS
            } else {
                id
            };
            let want = Identity::projection(v.venue.seed, v.scene_id, slot);
            let entry = &mut self.portraits.slots[id];
            if entry.as_ref().map(|p| p.identity) != want {
                *entry = None;
                if let Some(key) = want {
                    missing.push((id, key));
                }
            }
        }
        if missing.is_empty() {
            return;
        }
        let (studio, d, layout, rack, cast) = (
            &self.portraits,
            &self.device,
            &self.pipelines.cloth,
            &self.wardrobe,
            &self.cast,
        );
        let fitted: Vec<_> = missing
            .into_par_iter()
            .map(|(id, key)| {
                let rig = model_id(id);
                (id, studio.fit(d, layout, rack, rig, cast, key))
            })
            .collect();
        for (id, face) in fitted {
            self.portraits.slots[id] = Some(face);
        }
    }
}
