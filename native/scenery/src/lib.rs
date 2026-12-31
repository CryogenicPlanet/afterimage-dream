//! Assets are local to the centre of their base, metres, +Y up and +Z forward.
//! Materials carry sRGB base colors. All index lists are CCW triangles.
mod blood;
mod cache;
mod candles;
mod coach;
mod crawler;
pub mod cutout;
pub mod design;
mod dream_props;
mod fixtures;
mod flora;
mod fountain;
mod furniture;
mod garden;
mod household;
pub mod ironwork;
mod joinery;
mod keepsakes;
pub mod line;
mod model;
pub mod mount;
pub mod piano;
mod pottery;
mod ribbon;
mod studio_props;
mod tabletop;
mod textiles;
mod travel;
mod vault;
pub mod vista;
mod water;
pub use blood::{Form, KINDS, fall, form, wick};
pub use cache::{Detail, Library};
pub use flora::Flora;
pub use furniture::{TableItem, TablePart, table_items};
pub use household::PIERS;
pub use ribbon::BOW;
use model::{Model, V};

#[derive(Clone, Debug, Default)]
pub struct Asset {
    pub parts: Vec<Part>,
    pub boxes: Vec<[f32; 6]>,
}
impl Asset {
    /// Every vertex but those of the light and shade a piece casts on the cloth,
    /// which nothing can bump into or rest on.
    pub fn solid_points(&self) -> impl Iterator<Item = [f32; 3]> + '_ {
        let solid = self.parts.iter().filter(|p| p.material != "caustic");
        solid.flat_map(|p| &p.vertices).map(|v| v.position)
    }

    /// Conservative world AABBs for the exact transforms used to instance a
    /// model. Colliders and rendered geometry can share the same placement.
    pub fn placed_boxes(
        &self,
        origin: [f32; 3],
        yaw_radians: f32,
        scale: [f32; 3],
    ) -> impl Iterator<Item = [f32; 6]> + '_ {
        let (s, c) = yaw_radians.sin_cos();
        let [x, y, z] = origin;
        let [u, v, w] = scale;
        self.boxes.iter().map(move |&[a, b, d, sx, sy, sz]| {
            [
                x + c * a * u + s * d * w,
                y + b * v,
                z - s * a * u + c * d * w,
                (c * u * sx).abs() + (s * w * sz).abs(),
                (v * sy).abs(),
                (s * u * sx).abs() + (c * w * sz).abs(),
            ]
        })
    }
}
#[derive(Clone, Debug)]
pub struct Part {
    pub material: String,
    pub color: [f32; 4],
    pub roughness: f32,
    pub metal: f32,
    pub emission: f32,
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
}
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
}
pub fn generate(kind: &str, seed: u32) -> Option<Asset> {
    with_gravity(kind, seed, 1.)
}
pub fn with_gravity(kind: &str, seed: u32, gravity: f32) -> Option<Asset> {
    build(kind, seed, gravity, Detail::Near)
}
pub fn build(kind: &str, seed: u32, gravity: f32, detail: Detail) -> Option<Asset> {
    if !gravity.is_finite() || !(0.0..=4.).contains(&gravity) {
        return None;
    }
    let mut m = Model::default();
    m.distant = detail == Detail::Far;
    if household::dress(&mut m, kind, seed) || dream_props::dress(&mut m, kind, seed) {
        return Some(m.finish());
    }
    let f = form(
        match kind {
            "stand" => "candelabra",
            "concourse_end" => "concourse",
            "greenhouse_end" | "fanlight" => "greenhouse",
            "jamb" | "leaf" => "door",
            _ => kind,
        },
        seed,
    )?;
    match kind {
        "microphone" => travel::microphone(&mut m, seed, f),
        "rangefinder" => travel::rangefinder(&mut m, seed, f),
        "piano" => piano::grand(&mut m, seed, f),
        "chair" => furniture::chair(&mut m, seed, f),
        "tree" => garden::tree(&mut m, seed, f),
        "car" => coach::vehicle(&mut m, seed, f),
        "tank" => crawler::tank(&mut m, seed, f),
        "planter" => pottery::planter(&mut m, seed, f),
        "tulle" => keepsakes::veil(&mut m, seed),
        "envelope" => keepsakes::envelope(&mut m, seed),
        "railing" => ironwork::railing(&mut m),
        "lantern" => ironwork::lantern(&mut m),
        "pergola" => ironwork::pergola(&mut m),
        "waterfall" => water::cascade(&mut m, seed, f, gravity),
        "fountain" => fountain::fountain(&mut m, seed, f, gravity),
        "rug" | "runner" => textiles::carpet(&mut m, f, seed, kind == "runner"),
        "door" => {
            joinery::jamb(&mut m, f);
            joinery::leaf(&mut m, seed);
        }
        "jamb" => joinery::jamb(&mut m, f),
        "leaf" => joinery::leaf(&mut m, seed),
        "table" => furniture::table(&mut m, seed, f),
        "candelabra" | "stand" => candles::stand(&mut m, seed, f, kind == "candelabra"),
        "candle" => candles::taper(&mut m, V::ZERO, f.width / 2., f.height, seed, true),
        "bell" => studio_props::bell(&mut m, seed, f),
        "prints" => studio_props::prints(&mut m, seed, f),
        "enlarger" => studio_props::enlarger(&mut m, seed, f),
        "mirror" => studio_props::mirror(&mut m, seed, f),
        "cabinet" => studio_props::cabinet(&mut m, seed, f),
        "safelight" => studio_props::safelight(&mut m, seed, f),
        "concourse" | "concourse_end" => vault::concourse(&mut m, seed, f, kind == "concourse_end"),
        "greenhouse" | "greenhouse_end" => {
            vault::greenhouse(&mut m, seed, f, kind == "greenhouse_end")
        }
        "fanlight" => vault::fanlight(&mut m, f),
        "train" => line::train(&mut m, seed, f),
        "bench" => line::bench(&mut m, seed, f),
        "chandelier" => fixtures::chandelier(&mut m, seed, f),
        "sconce" => fixtures::sconce(&mut m, seed, f),
        "clock" => fixtures::clock(&mut m, seed, f),
        "suitcase" => travel::suitcase(&mut m, seed, f),
        "camera" => travel::camera(&mut m, seed, f),
        _ => return None,
    }
    Some(m.finish())
}
pub const MATERIALS: &str = include_str!("material.wgsl");
pub const FIRE: &str = include_str!("fire.wgsl");
/// Load in an isolated game script with an existing world state named w.
pub const CRAFT_JS: &str = include_str!("craft.js");
pub const CRAFT_INSTRUCTIONS: &str = include_str!("craft.txt");
pub fn material_id(name: &str) -> u32 {
    match name {
        "walnut" | "oak" | "rosewood" => 1,
        "velvet" | "silk" => 2,
        "linen" | "canvas" => 3,
        "wax" => 4,
        "crystal" | "auto glass" => 5,
        "gilt" | "steel" | "aged bronze" => 6,
        "rug" => 7,
        "runner" => 8,
        "enamel" => 9,
        "tyre" => 10,
        "stone" => 11,
        "bark" => 12,
        "leaf" => 13,
        "petal" => 14,
        "flow" => 15,
        "pool" => 16,
        "foam" => 17,
        "flame" => 18,
        "headlamp" => 19,
        "bead" => 20,
        "leather" => 21,
        "prism" => 22,
        "mirror" => 23,
        "negative" => 24,
        "silverprint" => 25,
        "blown glass" => 26,
        "fire opal" => 27,
        "polished brass" => 28,
        "light fibre" => 29,
        "diffraction glass" => 30,
        "sand" => 31,
        "coach lacquer" => 40,
        "coach metal" => 41,
        "coach glass" => 42,
        "fresnel lens" => 43,
        "brocade" => 44,
        "oil painting" => 45,
        "weathered" => 46,
        "earth" => 47,
        "blade" => 48,
        "wrought" => 49,
        "claret" => 50,
        "tulle" => 51,
        "paper" => 52,
        "wet ground" => 53,
        "cut glass" => 54,
        "table linen" => 55,
        "caustic" => 56,
        "handwriting" => 57,
        "car shadow" => 58,
        "ribbon" => 59,
        "bread" => 60,
        "studio" => 99,
        "burn sample" => 98,
        _ => 0,
    }
}
