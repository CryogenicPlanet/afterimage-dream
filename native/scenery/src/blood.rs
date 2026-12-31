//! Small, typed boundary to the renderer-independent Blood recipes.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Form {
    pub width: f32,
    pub height: f32,
    pub depth: f32,
    pub solid_height: f32,
    pub variation: f32,
    pub repeat: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(crate) struct Bough {
    pub azimuth: f32,
    pub base: f32,
    pub reach: f32,
    pub rise: f32,
    pub bend: f32,
}

unsafe extern "C" {
    fn scenery_form(kind: i32, seed: u32) -> Form;
    fn scenery_canopy(seed: u32, f: *const Form, out: *mut Bough, len: usize) -> u64;
    fn scenery_fall(h: f32, v: f32, gravity: f32, out: *mut f32, len: usize) -> u64;
    fn scenery_wick(i: i32, out: *mut f32, len: usize) -> bool;
}

pub const KINDS: &[&str] = &[
    "chair",
    "table",
    "rug",
    "runner",
    "door",
    "car",
    "tree",
    "candelabra",
    "waterfall",
    "fountain",
    "candle",
    "suitcase",
    "camera",
    "chandelier",
    "sconce",
    "clock",
    "train",
    "bench",
    "concourse",
    "greenhouse",
    "bell",
    "prints",
    "enlarger",
    "mirror",
    "cabinet",
    "safelight",
    "microphone",
    "piano",
    "rangefinder",
    // Rust-only forms follow the numeric Blood recipe IDs.
    "tank",
    "planter",
    "railing",
    "lantern",
    "pergola",
    "tulle",
    "envelope",
];

pub fn form(kind: &str, seed: u32) -> Option<Form> {
    if kind == "tank" {
        return Some(crate::crawler::form(seed));
    }
    if kind == "planter" {
        return Some(crate::pottery::form(seed));
    }
    if let Some(form) = crate::garden::form(kind) {
        return Some(form);
    }
    let i = KINDS.iter().position(|&s| s == kind)?;
    // SAFETY: matches the generated scenery_Form in recipes.h.
    let result = unsafe { scenery_form(i as i32, seed) };
    (result.width > 0.).then_some(result)
}
pub(crate) fn boughs(f: &Form, seed: u32) -> Vec<Bough> {
    let mut out = vec![Bough::default(); f.repeat as usize];
    // SAFETY: no overlapping pointers. Blood accepts a count of Bough values.
    let n = unsafe { scenery_canopy(seed, f, out.as_mut_ptr(), out.len()) };
    out.truncate(n as usize);
    out
}

pub fn fall(h: f32, v: f32, gravity: f32, steps: usize) -> Vec<[f32; 3]> {
    if ![h, v, gravity].into_iter().all(f32::is_finite)
        || h <= 0.
        || !(0.0..=4.0).contains(&gravity)
    {
        return vec![];
    }
    let mut out = vec![[0.; 3]; steps.clamp(2, 1024)];
    // SAFETY: the slice count is in floats. Each sample fills three.
    let n = unsafe { scenery_fall(h, v, gravity, out.as_mut_ptr().cast(), out.len() * 3) };
    out.truncate(n as usize);
    out
}

pub fn wick(i: i32) -> Option<[f32; 4]> {
    let mut out = [0.; 4];
    // SAFETY: fixed four-float output buffer, no retained references.
    unsafe { scenery_wick(i, out.as_mut_ptr(), 4) }.then_some(out)
}
