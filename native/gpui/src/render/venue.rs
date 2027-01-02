//! Per-camera visibility for venue, foreground and costume geometry.
//! Only omit complete, consecutive index or instance ranges. Equal-depth
//! detail and translucent surfaces keep their original submission order.
use super::{DrawTier, Frame, Geometry, Instances, LightPoint, Mesh, Shape, gpu};
use crate::{
    geometry::Instance,
    wardrobe::{BONES, PALETTE, SkinVertex},
};
use dream_scenery::{Flora, vista::Bend};
use glam::{Mat4, Vec2, Vec3, Vec4, Vec4Swizzles};
use std::{collections::BTreeMap, ops::Range};

#[derive(Clone, Copy)]
pub(super) struct Bounds {
    pub(super) center: Vec3,
    pub(super) extent: Vec3,
}

impl Bounds {
    pub(super) fn new(lo: Vec3, hi: Vec3) -> Self {
        Self {
            center: (lo + hi) * 0.5,
            extent: (hi - lo) * 0.5,
        }
    }

    fn transformed(self, m: Mat4) -> Self {
        let e = self.extent;
        Self {
            center: m.transform_point3(self.center),
            // Support the shears, reflections and non-uniform scales used by
            // the galleries. Leave a small guard for GPU arithmetic.
            extent: m.x_axis.truncate().abs() * e.x
                + m.y_axis.truncate().abs() * e.y
                + m.z_axis.truncate().abs() * e.z
                + 0.012,
        }
    }

    fn enclosing(boxes: impl Iterator<Item = Self>) -> Self {
        let mut lo = Vec3::splat(f32::INFINITY);
        let mut hi = -lo;
        for b in boxes {
            lo = lo.min(b.center - b.extent);
            hi = hi.max(b.center + b.extent);
        }
        Self::new(lo, hi)
    }

    fn pad(self, margin: Vec3) -> Self {
        Self {
            center: self.center,
            extent: self.extent + margin,
        }
    }

    fn clamp_min_y(self, y: f32) -> Self {
        let lo = self.center - self.extent;
        if lo.y >= y {
            return self;
        }
        let mut hi = self.center + self.extent;
        hi.y = hi.y.max(y);
        Self::new(lo, hi)
    }

    fn intersects(self, planes: &[Vec4]) -> bool {
        !planes
            .iter()
            .any(|p| p.dot(self.center.extend(1.)) + p.truncate().abs().dot(self.extent) < -0.0001)
    }

    fn contained(self, planes: &[Vec4]) -> bool {
        planes
            .iter()
            .all(|p| p.dot(self.center.extend(1.)) - p.truncate().abs().dot(self.extent) >= 0.0001)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Zone {
    Shared = 0,
    Ballroom = 1,
    Kitchen = 2,
    Suites = 3,
    Garage = 4,
    TerraceLow = 5,
    /// The rooms over the kitchen, and those over the suites.
    Library = 6,
    Royal = 7,
}
const ZONES: usize = 8;

/// The sightlines into one zone, each bounded by the last opening it crosses.
#[derive(Clone)]
enum ZoneVis {
    Open,
    Through(Vec<[Vec4; 5]>),
}

/// Underside of the floor between a wing and the rooms over it, and its height
/// halfway through the stairwell.
const STOREY: f32 = 5.16;
const WELL: f32 = 5.31;

fn zone_of(b: Bounds) -> Zone {
    let lo = b.center - b.extent;
    let hi = b.center + b.extent;
    if lo.y < -0.5 {
        return Zone::Shared;
    }
    let indoors = lo.z >= -7.86 && hi.z <= 8.86 && lo.x >= -24.5 && hi.x <= 24.5;
    let (west, east) = (hi.x <= -10.14, lo.x >= 10.14);
    if lo.x >= -9.84 && hi.x <= 9.84 && lo.z >= -7.84 && hi.z <= 8.84 && hi.y <= 7.60 {
        Zone::Ballroom
    } else if indoors && (west || east) && hi.y <= 5.22 {
        if west { Zone::Kitchen } else { Zone::Suites }
    } else if indoors && (west || east) && lo.y >= STOREY && hi.y <= 8.45 {
        if west { Zone::Library } else { Zone::Royal }
    } else if lo.x >= -24.5 && hi.x <= 24.5 && lo.z >= 9.14 && hi.z <= 17.5 && hi.y <= 5.22 {
        Zone::Garage
    } else if lo.x >= -24.5 && hi.x <= 24.5 && lo.z >= -17.5 && hi.z <= -8.14 && hi.y <= 4.35 {
        Zone::TerraceLow
    } else {
        Zone::Shared
    }
}

fn eye_zone(eye: Vec3, reflected_floor: bool) -> Option<Zone> {
    let y = if reflected_floor { eye.y.abs() } else { eye.y };
    let across = (-7.65..=8.65).contains(&eye.z);
    let wing = across && (10.35..=23.7).contains(&eye.x.abs());
    if !(-0.2..8.2).contains(&y) {
        None
    } else if (-9.65..=9.65).contains(&eye.x) && across && y < 7.5 {
        Some(Zone::Ballroom)
    } else if wing && y < WELL {
        Some(if eye.x < 0. {
            Zone::Kitchen
        } else {
            Zone::Suites
        })
    } else if wing && !reflected_floor {
        Some(if eye.x < 0. {
            Zone::Library
        } else {
            Zone::Royal
        })
    } else if y >= 4.35 || eye.x.abs() > 24.5 {
        None
    } else if (9.35..=17.5).contains(&eye.z) {
        Some(Zone::Garage)
    } else if (-17.5..=-8.35).contains(&eye.z) {
        Some(Zone::TerraceLow)
    } else {
        None
    }
}

/// An axis-aligned opening in a wall or a floor, between the zone on its lesser
/// side and the one on its greater side.
#[derive(Clone, Copy)]
struct PortalDef {
    sides: [Zone; 2],
    lo: Vec3,
    hi: Vec3,
}

impl PortalDef {
    /// Too close to the plane of an opening to tell its sides apart.
    const NEAR: f32 = 0.15;

    fn axis(self) -> Vec3 {
        let span = self.hi - self.lo;
        Vec3::from_array([0, 1, 2].map(|i| f32::from(span[i] < 1e-4)))
    }

    /// The zone that a straight line from the eye enters here as it leaves
    /// `from`. It crosses the plane of the opening only once.
    fn beyond(self, from: Zone, eye: Vec3) -> Option<Zone> {
        let side = (eye - self.lo).dot(self.axis());
        let [less, more] = self.sides;
        if from == less && side < Self::NEAR {
            Some(more)
        } else if from == more && side > -Self::NEAR {
            Some(less)
        } else {
            None
        }
    }

    fn bounds(self) -> Bounds {
        Bounds::new(self.lo, self.hi)
    }

    /// Build 5 inward-facing planes (4 eye-edge planes + portal wall plane)
    /// for rays passing from `eye` through this portal rectangle.
    /// Returns `None` if the portal is not visible inside `parent`.
    /// Returns `Some(None)` if `eye` is too close to the portal plane to clip safely.
    fn clip_planes(self, eye: Vec3, parent: &[Vec4]) -> Option<Option<[Vec4; 5]>> {
        if !self.bounds().intersects(parent) {
            return None;
        }
        let center = (self.lo + self.hi) * 0.5;
        let axis = self.axis();
        let dist = (center - eye).dot(axis);
        if dist.abs() < Self::NEAR {
            return Some(None);
        }
        let span = self.hi - self.lo;
        let u = if axis.x > 0. { Vec3::Y } else { Vec3::X };
        let v = Vec3::ONE - axis - u;
        let corners =
            [(0., 0.), (1., 0.), (1., 1.), (0., 1.)].map(|(a, b)| self.lo + span * (u * a + v * b));
        let to_center = center - eye;
        let mut out = [Vec4::ZERO; 5];
        for i in 0..4 {
            let a = corners[i] - eye;
            let b = corners[(i + 1) & 3] - eye;
            let mut pn = a.cross(b);
            if pn.dot(to_center) < 0. {
                pn = -pn;
            }
            let len = pn.length();
            if len < 1e-6 {
                return Some(None);
            }
            let pn = pn / len;
            out[i] = pn.extend(-pn.dot(eye) + 0.01);
        }
        let normal = axis * dist.signum();
        out[4] = normal.extend(-normal.dot(center) + 0.05);
        Some(Some(out))
    }
}

/// Every way from one zone of the hotel into the next. `high` is an eye on the
/// gallery or above it, which also looks down through the upper windows.
fn hotel_portals(
    partition_closed: bool,
    reflected_floor: bool,
    start: Zone,
    high: bool,
) -> impl Iterator<Item = PortalDef> {
    use Zone::*;
    // A floor beyond shows in the polish as far below as its opening is tall.
    let low = |h: f32| if reflected_floor { -h } else { -0.15 };
    let upper = move |y: f32, h: f32| if reflected_floor && high { -h } else { y };
    let door = |sides, [x0, x1]: [f32; 2], h: f32, z: f32| PortalDef {
        sides,
        lo: Vec3::new(x0, low(h), z),
        hi: Vec3::new(x1, h, z),
    };
    // What lies low on the terrace shows from below only through the garden
    // arch and its side windows. Every other line uses the glass above as well.
    let garden = if high || start == TerraceLow {
        ([-10.2, 10.2], 7.9)
    } else {
        ([-3.95, 3.95], 5.95)
    };
    let wing = move |s: f32, below: Zone, above: Zone| {
        // The ballroom is west of the east wing, and east of the west one.
        let pair = |outer: Zone| {
            if s > 0. {
                [Ballroom, outer]
            } else {
                [outer, Ballroom]
            }
        };
        let side = |outer, [y0, y1]: [f32; 2], [z0, z1]: [f32; 2]| PortalDef {
            sides: pair(outer),
            lo: Vec3::new(10. * s, y0, z0),
            hi: Vec3::new(10. * s, y1, z1),
        };
        let span = |a: f32, b: f32| [(a * s).min(b * s), (a * s).max(b * s)];
        let far = if s > 0. {
            [above, TerraceLow]
        } else {
            [TerraceLow, above]
        };
        let [x0, x1] = span(9.9, 15.5);
        let [w0, w1] = span(10., 24.2);
        [
            side(below, [low(3.65), 3.65], [-2.35, 2.35]),
            // From the gallery to the landing, which the wing and its rooms share.
            side(below, [upper(3.9, 6.9), 6.9], [-1.65, 1.65]),
            // The head of that arch, and the glass either side of it.
            side(above, [upper(STOREY, 6.9), 6.9], [-1.65, 1.65]),
            side(above, [upper(5.1, 7.9), 7.9], [-8.2, -2.]),
            side(above, [upper(5.1, 7.9), 7.9], [2., 9.2]),
            door([TerraceLow, below], span(19., 23.), 3.45, -8.),
            door([below, Garage], span(19., 23.), 3.45, 9.),
            PortalDef {
                sides: [below, above],
                lo: Vec3::new(x0, WELL, -2.4),
                hi: Vec3::new(x1, WELL, 7.8),
            },
            PortalDef {
                sides: [TerraceLow, above],
                lo: Vec3::new(w0, upper(5.6, 8.1), -8.),
                hi: Vec3::new(w1, 8.1, -8.),
            },
            // What is low to the north shows from the end windows too.
            PortalDef {
                sides: far,
                lo: Vec3::new(24. * s, upper(5.6, 8.1), -8.2),
                hi: Vec3::new(24. * s, 8.1, 9.2),
            },
        ]
    };
    // Lacquer partition at z = +9, open only when cut.
    let partition = (!partition_closed).then(|| door([Ballroom, Garage], [-3.25, 3.25], 3.25, 9.));
    wing(-1., Kitchen, Library)
        .into_iter()
        .chain(wing(1., Suites, Royal))
        .chain([door([TerraceLow, Ballroom], garden.0, garden.1, -8.)])
        .chain(partition)
}

/// Where the ballroom's walls let light through, each with room to spare: the
/// garden arch with the silk over it, three doorways, the clerestories and the
/// two arches from the gallery.
fn ballroom_openings(
    partition_closed: bool,
    reflected_floor: bool,
    high: bool,
) -> impl Iterator<Item = (Vec3, Vec3)> {
    // A floor outside shows in the polish as far below as its opening is tall.
    let y_lo = |h: f32| if reflected_floor { -h } else { -0.15 };
    let glass = |y: f32, h: f32| if reflected_floor && high { -h } else { y };
    let (top, wing, north) = (7.9, 3.75, 4.35);
    [
        (Vec3::new(-4.1, y_lo(top), -8.), Vec3::new(4.1, top, -8.)),
        (
            Vec3::new(-10.2, glass(north, top), -8.),
            Vec3::new(-wing, top, -8.),
        ),
        (
            Vec3::new(wing, glass(north, top), -8.),
            Vec3::new(10.2, top, -8.),
        ),
        (
            Vec3::new(-10.2, glass(5.1, top), 9.),
            Vec3::new(10.2, top, 9.),
        ),
        (
            Vec3::new(-10., glass(5.1, top), -8.2),
            Vec3::new(-10., top, 9.2),
        ),
        (
            Vec3::new(10., glass(5.1, top), -8.2),
            Vec3::new(10., top, 9.2),
        ),
        (
            Vec3::new(-10., glass(3.9, 6.9), -1.65),
            Vec3::new(-10., 6.9, 1.65),
        ),
        (
            Vec3::new(10., glass(3.9, 6.9), -1.65),
            Vec3::new(10., 6.9, 1.65),
        ),
        (Vec3::new(-10., y_lo(3.8), -2.4), Vec3::new(-10., 3.8, 2.4)),
        (Vec3::new(10., y_lo(3.8), -2.4), Vec3::new(10., 3.8, 2.4)),
        (Vec3::new(-3.4, y_lo(3.4), 9.), Vec3::new(3.4, 3.4, 9.)),
    ]
    .into_iter()
    .take(if partition_closed { 10 } else { 11 })
}

/// Follow the sightlines from one zone through its openings into the next ones,
/// however many rooms lie in line.
fn look(
    vis: &mut [ZoneVis; ZONES],
    portals: &[PortalDef],
    eye: Vec3,
    camera: &[Vec4],
    from: Zone,
    through: Option<[Vec4; 5]>,
    path: u8,
) {
    let mut parent = [Vec4::W; 12];
    parent[..camera.len()].copy_from_slice(camera);
    if let Some(planes) = through {
        parent[7..].copy_from_slice(&planes);
    }
    for p in portals {
        let Some(next) = p.beyond(from, eye) else {
            continue;
        };
        if path & (1 << next as u8) != 0 {
            continue;
        }
        let Some(planes) = p.clip_planes(eye, &parent) else {
            continue;
        };
        match (&mut vis[next as usize], planes) {
            (ZoneVis::Through(ways), Some(planes)) => ways.push(planes),
            (slot, _) => *slot = ZoneVis::Open,
        }
        let path = path | (1 << next as u8);
        look(vis, portals, eye, camera, next, planes, path);
    }
}

pub(super) struct Frustum {
    pub(super) planes: [Vec4; 7],
    pub(super) bend: Bend,
    w_plane: Vec4,
    focal_pixels: f32,
    ndc_step: Vec2,
    zones: [ZoneVis; ZONES],
    /// Openings of the ballroom shell in sight of an eye inside it, if it has one.
    openings: Option<Vec<[Vec4; 5]>>,
}
impl Frustum {
    pub fn new(view: &Frame, window: Option<[u32; 4]>) -> Self {
        let [x, y, z, w] = view.vp.transpose().to_cols_array_2d().map(Vec4::from_array);
        // Leave two texels around a portal or a bilinear mirror lookup.
        let [l, r, t, b] = window.map_or([-1., 1., 1., -1.], |[a, b, c, d]| {
            let dx = 2. / view.screen[0];
            let dy = 2. / view.screen[1];
            [
                (a as f32 - 2.) * dx - 1.,
                ((a + c) as f32 + 2.) * dx - 1.,
                1. - (b as f32 - 2.) * dy,
                1. - ((b + d) as f32 + 2.) * dy,
            ]
        });
        Self {
            planes: [
                x - w * l,
                w * r - x,
                y - w * b,
                w * t - y,
                z,
                w - z,
                view.clip,
            ],
            bend: Bend {
                bend: view.bend,
                hinge: view.hinge,
            },
            w_plane: w,
            focal_pixels: view.screen[1] * view.screen[2] * 0.5,
            ndc_step: Vec2::new(1. / view.screen[0].max(1.), 1. / view.screen[1].max(1.)),
            zones: [const { ZoneVis::Open }; ZONES],
            openings: None,
        }
    }

    /// Build a frustum augmented with exact hotel doorway portal visibility.
    /// Objects straddling walls (`Zone::Shared`) or above the north clerestory
    /// remain unculled; interior rooms hidden behind solid walls are skipped.
    pub fn with_hotel_portals(
        view: &Frame,
        window: Option<[u32; 4]>,
        partition_closed: bool,
        reflected_floor: bool,
    ) -> Self {
        let mut f = Self::new(view, window);
        if f.bend.bend[2] != 0. {
            return f;
        }
        let eye = view.eye_time.truncate();
        let Some(start) = eye_zone(eye, reflected_floor) else {
            return f;
        };
        let high = eye.y.abs() >= 3.8;
        let portals: Vec<_> =
            hotel_portals(partition_closed, reflected_floor, start, high).collect();
        // Use the 6 view-frustum planes (exclude clip plane) when checking
        // doorway visibility on floor reflections so floor-bounced portals pass.
        let camera = &f.planes[..if reflected_floor { 6 } else { 7 }];
        let mut vis = [const { ZoneVis::Through(vec![]) }; ZONES];
        vis[Zone::Shared as usize] = ZoneVis::Open;
        vis[start as usize] = ZoneVis::Open;
        // The polish folds a line down the stairwell back on itself.
        if reflected_floor && high {
            vis[Zone::Library as usize] = ZoneVis::Open;
            vis[Zone::Royal as usize] = ZoneVis::Open;
        }
        look(
            &mut vis,
            &portals,
            eye,
            camera,
            start,
            None,
            1 << start as u8,
        );
        let openings = (start == Zone::Ballroom).then(|| {
            ballroom_openings(partition_closed, reflected_floor, high)
                .filter_map(|(lo, hi)| {
                    PortalDef {
                        sides: [Zone::Shared; 2],
                        lo,
                        hi,
                    }
                    .clip_planes(eye, camera)
                })
                .collect::<Option<_>>()
        });
        f.zones = vis;
        f.openings = openings.flatten();
        f
    }

    /// From inside the ballroom, whatever is wholly outside its shell shows only
    /// through an opening. Anything reaching into the shell is left alone.
    fn in_an_opening(&self, b: Bounds) -> bool {
        let Some(openings) = &self.openings else {
            return true;
        };
        let (lo, hi) = (b.center - b.extent, b.center + b.extent);
        let outside = lo.x > 10.35 || hi.x < -10.35 || lo.z > 9.35 || hi.z < -8.35 || lo.y > 8.1;
        !outside || openings.iter().any(|planes| b.intersects(planes))
    }

    pub(super) fn sees_zone(&self, zone: Zone, b: Bounds) -> bool {
        match &self.zones[zone as usize] {
            ZoneVis::Open => true,
            ZoneVis::Through(ways) => ways.iter().any(|planes| b.intersects(planes)),
        }
    }

    /// Which stand-in replaces detail of this radius (w) at this place.
    /// For mid-size props (radius <= 4.5 m), measure from the nearest point of
    /// the bounds so close props never drop detail while you stand beside them.
    fn stand_in(&self, at: Vec4, whole: Option<Bounds>) -> usize {
        let depth = match whole.filter(|b| b.extent.max_element() <= 4.5) {
            Some(mut b) => {
                if self.bend.bend[2] != 0. {
                    (b.center, b.extent) = self.bend.bounds(b.center, b.extent);
                }
                (self.w_plane.dot(b.center.extend(1.))
                    - self.w_plane.truncate().abs().dot(b.extent))
                .max(0.01)
            }
            None => self.w_plane.dot(at.truncate().extend(1.)).max(0.01),
        };
        let pixels = self.focal_pixels * at.w / depth;
        usize::from(pixels < 42.) + usize::from(pixels < 15.)
    }

    /// Positive beyond the depth at which a face-on feature spans one pixel.
    pub(super) fn detail_plane(&self, metres: f32) -> Vec4 {
        self.w_plane - Vec4::W * (metres * self.focal_pixels)
    }

    // Match from_light(p) in hotel.wgsl for the fixed overhead shadow atlas.
    pub fn key_shadow() -> Self {
        let x = Vec4::new(1. / 26., 0.41 / 26., 0., 0.);
        let y = Vec4::new(0., -0.28 / 19., 1. / 19., 0.);
        let z = Vec4::new(0., -0.1, 0., 0.93);
        let w = Vec4::W;
        Self {
            planes: [x + w, w - x, y + w, w - y, z, w - z, Vec4::W],
            bend: Bend::default(),
            w_plane: w,
            focal_pixels: f32::MAX,
            ndc_step: Vec2::ZERO,
            zones: [const { ZoneVis::Open }; ZONES],
            openings: None,
        }
    }

    pub(super) fn sees(&self, mut b: Bounds) -> bool {
        if self.bend.bend[2] != 0. {
            (b.center, b.extent) = self.bend.bounds(b.center, b.extent);
        }
        b.intersects(&self.planes) && self.in_an_opening(b)
    }

    /// Frustum + north-wall portal test for outdoor horizon tiles/chunks.
    /// Any tile strictly north of the north hotel wall and below the clerestory
    /// sill (y <= 4.35) can only be seen through the TerraceLow doorway portal.
    pub(super) fn sees_horizon(&self, b: Bounds) -> bool {
        if !self.sees(b) {
            return false;
        }
        if self.bend.bend[2] == 0.
            && b.center.z + b.extent.z <= -8.35
            && b.center.y + b.extent.y <= 4.35
            && !self.sees_zone(Zone::TerraceLow, b)
        {
            return false;
        }
        true
    }

    /// True when every point of `b` lies strictly on the kept side of `clip`,
    /// so the fragment shader never needs to evaluate `clipped(p)` / `discard`.
    pub(super) fn strictly_inside_clip(&self, mut b: Bounds) -> bool {
        if self.planes[6] == Vec4::W {
            return true;
        }
        if self.bend.bend[2] != 0. {
            (b.center, b.extent) = self.bend.bounds(b.center, b.extent);
        }
        let p = self.planes[6];
        p.dot(b.center.extend(1.)) - p.truncate().abs().dot(b.extent) >= 0.004
    }

    // The source has already followed its instance and the scenery fold.
    pub fn sees_light(&self, light: Vec4) -> bool {
        Bounds {
            center: light.truncate(),
            extent: Vec3::splat(light.w),
        }
        .intersects(&self.planes)
    }

    pub fn sees_beam(&self, bounds: Bounds) -> bool {
        bounds.intersects(&self.planes)
    }

    // person() uses the posed palette directly, without the scenery fold.
    // clothDepth and clothPixel discard all fragments with dot(f.clip, p) < .002.
    pub fn sees_skin(&self, posed: Option<Bounds>) -> bool {
        posed.is_none_or(|b| b.intersects(&self.planes) && self.sees_zone(zone_of(b), b))
    }

    pub fn contains_skin(&self, posed: Option<Bounds>) -> bool {
        posed.is_some_and(|b| b.contained(&self.planes))
    }

    // Match coatGrain() displacement, billboard expansion, clip plane and
    // clip.w cutoffs (discard < .23; additive energy vanishes by >= 18).
    pub fn sees_grain(&self, posed: Option<Bounds>, view: &Frame) -> bool {
        let Some(b) = posed else { return true };
        let memory = 0.27 * view.focus[3].max(view.scene[3]).max(0.);
        let mut world_pad = 0.03 + 0.035 * memory;
        if view.flux[0] > 0. {
            world_pad = world_pad.max(0.48 * view.flux[0].sqrt() + 0.08);
        }
        let b = b.pad(Vec3::splat(world_pad));
        if self.planes[6].dot(b.center.extend(1.)) + self.planes[6].truncate().abs().dot(b.extent)
            < 0.002
        {
            return false;
        }
        if !self.sees_zone(zone_of(b), b) {
            return false;
        }
        let w_c = self.w_plane.dot(b.center.extend(1.));
        let w_r = self.w_plane.truncate().abs().dot(b.extent);
        if w_c + w_r < 0.22 || w_c - w_r >= 18.05 {
            return false;
        }
        let pixel_pitch = (view.screen[1] / 840.).clamp(0.34, 2.5);
        let fine_max = (5.2 * pixel_pitch).max(1.55);
        let mut pad_x = fine_max * (14. + 14. * memory);
        let mut pad_y = fine_max * 9.;
        if view.flux[0] > 0. {
            pad_x = pad_x.max(158.);
            pad_y = pad_y.max(158.);
        }
        let mx = (pad_x + 2.) * self.ndc_step.x;
        let my = (pad_y + 2.) * self.ndc_step.y;
        let padded = [
            self.planes[0] + self.w_plane * mx,
            self.planes[1] + self.w_plane * mx,
            self.planes[2] + self.w_plane * my,
            self.planes[3] + self.w_plane * my,
            self.planes[4],
            self.planes[5],
        ];
        b.intersects(&padded)
    }

    // Match sprites() drift, scenery fold, clip plane, smoothstep(.18,.85,w)
    // and clamped billboard radius for static prism fields.
    pub fn sees_light_bucket(&self, mut b: Bounds, radius: f32) -> bool {
        if self.bend.bend[2] != 0. {
            (b.center, b.extent) = self.bend.bounds(b.center, b.extent);
        }
        if self.planes[6].dot(b.center.extend(1.)) + self.planes[6].truncate().abs().dot(b.extent)
            < 0.002
        {
            return false;
        }
        let w_c = self.w_plane.dot(b.center.extend(1.));
        let w_r = self.w_plane.truncate().abs().dot(b.extent);
        if w_c + w_r < 0.17 {
            return false;
        }
        let b = b.pad(Vec3::splat(radius));
        let mx = 2. * self.ndc_step.x;
        let my = 2. * self.ndc_step.y;
        let padded = [
            self.planes[0] + self.w_plane * mx,
            self.planes[1] + self.w_plane * mx,
            self.planes[2] + self.w_plane * my,
            self.planes[3] + self.w_plane * my,
            self.planes[4],
            self.planes[5],
        ];
        b.intersects(&padded)
    }
}

#[derive(Clone, Copy)]
pub(super) struct FloorFilter {
    pub(super) reflection_y: f32,
    pub(super) min_px: f32,
}

fn mid_axis(e: Vec3) -> f32 {
    let mut a = [e.x, e.y, e.z];
    if a[0] > a[1] {
        a.swap(0, 1);
    }
    if a[1] > a[2] {
        a.swap(1, 2);
    }
    if a[0] > a[1] {
        a.swap(0, 1);
    }
    a[1]
}

fn emissive_style(params: [f32; 4]) -> bool {
    params[2] > 0.
        || (params[0] >= 0.
            && matches!(
                params[3].round_ties_even() as u32,
                4 | 10 | 40..=59 | 118 | 119
            ))
}

#[derive(Default)]
pub(super) struct Pieces {
    local: Vec<Bounds>,
    silver: bool,
    other_receiver: bool,
    emissive: bool,
    animated: bool,
}
impl Pieces {
    pub(super) fn is_rigid(&self) -> bool {
        !self.local.is_empty() && !self.animated
    }

    pub(super) fn is_compact_prop(&self) -> bool {
        self.max_extent() <= 6.0
    }

    pub(super) fn max_extent(&self) -> f32 {
        if self.local.is_empty() {
            return f32::INFINITY;
        }
        let whole = Bounds::enclosing(self.local.iter().copied());
        whole.extent.max_element()
    }

    pub(super) fn stride(n: u32) -> u32 {
        // A long train may span several bays. Leave small props intact.
        if n >= 3 * 12_000 { 3 * 768 } else { n }
    }

    pub fn new(mesh: &Mesh) -> Self {
        let mut silver = false;
        let mut other_receiver = false;
        let mut emissive = false;
        let mut animated = false;
        let mut sway = Vec3::ZERO;
        for v in &mesh.vertices {
            emissive |= v.params[2] > 0.
                || matches!(
                    v.params[3].round_ties_even() as u32,
                    4 | 10 | 40..=59 | 118 | 119
                );
            match v.params[3] as u32 {
                // Conservative local displacement bounds matching scenery_motion()
                // in material.wgsl and candle_flame_motion() in fire.wgsl.
                112..=114 => sway = sway.max(Vec3::new(0.06, 0.015 * v.uv[1].abs(), 0.02)),
                115 => {
                    animated = true;
                    sway = sway.max(Vec3::new(0.01, 0.005, 0.01));
                }
                116 => {
                    animated = true;
                    sway = sway.max(Vec3::new(0.005, 0.015, 0.005));
                }
                117 => {
                    animated = true;
                    let u = v.uv[1].abs();
                    sway = sway.max(Vec3::new(0.45 * u, 1.0 * u, 0.56 * u));
                }
                118 => {
                    animated = true;
                    let u = v.uv[1].abs();
                    sway = sway.max(Vec3::new(
                        0.015 * u * u + 0.005,
                        0.01 * u + 0.005,
                        0.015 * u * u + 0.005,
                    ));
                }
                120 => {
                    animated = true;
                    sway = sway.max(Vec3::splat(0.06 * v.uv[1].abs()));
                }
                148 => sway = sway.max(Vec3::splat(0.10 * v.uv[1].abs().powi(2))),
                123 => silver = true,
                1 | 36 | 311 => other_receiver = true,
                _ => {}
            }
        }
        let mut local = Vec::new();
        let stride = Self::stride(mesh.indices.len() as u32);
        for indices in mesh.indices.chunks(stride as usize) {
            let mut lo = Vec3::splat(f32::INFINITY);
            let mut hi = -lo;
            for &i in indices {
                let p = Vec3::from_array(mesh.vertices[i as usize].position);
                lo = lo.min(p);
                hi = hi.max(p);
            }
            if lo.is_finite() {
                local.push(Bounds::new(lo - sway, hi + sway));
            }
        }
        Self {
            local,
            silver,
            other_receiver,
            emissive,
            animated,
        }
    }
}

/// Coarser versions of a whole mesh, stored after it in the index buffer.
#[derive(Clone, Default)]
pub(super) struct StandIns {
    pub feature: f32,
    pub levels: Vec<Range<u32>>,
}

#[derive(Clone)]
struct Span {
    indices: Range<u32>,
    rows: Range<u32>,
    bounds: Option<Bounds>,
    zone: Zone,
    mid_extent: f32,
    emissive: bool,
    coarse: Option<Coarse>,
}

/// Where to judge the size of the detail (w is its radius), the extent of the
/// complete row and the index ranges that may replace it.
#[derive(Clone)]
struct Coarse {
    at: Vec4,
    whole: Option<Bounds>,
    zone: Zone,
    levels: std::sync::Arc<[Range<u32>]>,
}
impl Span {
    /// The visible index range and effective bounds for this view, if any.
    /// Every stand-in covers all the pieces of a long mesh, so only the first
    /// piece draws it.
    fn seen_bounds(&self, view: &Frustum) -> Option<(Range<u32>, Option<Bounds>)> {
        let level = self
            .coarse
            .as_ref()
            .map_or(0, |c| view.stand_in(c.at, c.whole).min(c.levels.len()));
        let (indices, bounds, zone) = match &self.coarse {
            Some(c) if level > 0 => {
                if self.indices.start > 0 {
                    return None;
                }
                (&c.levels[level - 1], c.whole, c.zone)
            }
            _ => (&self.indices, self.bounds, self.zone),
        };
        bounds
            .is_none_or(|b| view.sees_zone(zone, b) && view.sees(b))
            .then(|| (indices.clone(), bounds))
    }
}

#[derive(Default)]
pub(super) struct Groups {
    spans: Vec<Span>,
    draws: Vec<Range<usize>>,
    silver: Vec<Option<Bounds>>,
    pub(super) receivers: super::reflections::Receivers,
}

impl Groups {
    pub fn clear(&mut self) {
        self.spans.clear();
        self.draws.clear();
        self.silver.clear();
        self.receivers.clear();
    }

    pub fn add(
        &mut self,
        key: Shape,
        mesh: &Geometry,
        rows: &[Instance],
        start: u32,
        opaque: bool,
    ) {
        let n = mesh.n;
        let pieces = &mesh.pieces;
        self.receivers.add(key, rows, opaque, pieces.other_receiver);
        let first = self.spans.len();
        let stride = Pieces::stride(n);
        // Keep tiny neighboring trims together. Never reorder even duplicates.
        // Rows with stand-ins pick their own, and equal picks merge again.
        let alone = !mesh.stand_ins.levels.is_empty();
        let group = if alone {
            1
        } else {
            (3 * 960 / n).clamp(1, 8) as usize
        };
        let levels: Option<std::sync::Arc<[_]>> =
            alone.then(|| mesh.stand_ins.levels.clone().into());
        let mut base = start;
        let key_emissive = matches!(
            key,
            Shape::Recipe("chandelier" | "sconce" | "candelabra", ..)
        );
        // A petal on the floor may lift to waist height. See `adrift` in flora.wgsl.
        let lifts = matches!(key, Shape::Flora(Flora::Fallen(_) | Flora::Shade));
        let room_for = |mut b: Bounds| {
            if lifts {
                b.center.y += 0.5;
                b.extent += Vec3::new(0.12, 0.5, 0.12);
            }
            b
        };
        for chunk in rows.chunks(group) {
            let end = base + chunk.len() as u32;
            let emissive =
                pieces.emissive || key_emissive || chunk.iter().any(|i| emissive_style(i.params));
            let coarse = |whole: Option<Bounds>| {
                let m = chunk[0].transform;
                let size = mesh.stand_ins.feature * m.x_axis.truncate().length();
                let zone = whole.map_or(Zone::Shared, zone_of);
                levels.clone().map(|levels| Coarse {
                    at: m.w_axis.truncate().extend(size),
                    whole,
                    zone,
                    levels,
                })
            };
            // Leave shader-driven water, articulated motion, spinning pieces,
            // comb-pinned veils, fire and swaying stands unculled.
            if pieces.local.is_empty()
                || chunk.iter().any(|i| {
                    i.motion != [0.; 4]
                        || matches!(
                            i.params[3].round_ties_even() as u32,
                            7 | 10 | 36 | 37 | 100..
                        )
                })
            {
                self.spans.push(Span {
                    indices: 0..n,
                    rows: base..end,
                    bounds: None,
                    zone: Zone::Shared,
                    mid_extent: f32::INFINITY,
                    emissive,
                    coarse: coarse(None),
                });
            } else {
                let placed = |piece: &Bounds| {
                    Bounds::enclosing(chunk.iter().map(|i| piece.transformed(i.transform)))
                };
                let whole = Bounds::enclosing(pieces.local.iter().map(placed));
                let coarse = coarse(Some(room_for(whole)));
                for (j, piece) in pieces.local.iter().enumerate() {
                    let a = j as u32 * stride;
                    let mut mid_extent = 0_f32;
                    let e = piece.extent;
                    let bounds = Bounds::enclosing(chunk.iter().map(|i| {
                        let m = i.transform;
                        let raw = m.x_axis.truncate().abs() * e.x
                            + m.y_axis.truncate().abs() * e.y
                            + m.z_axis.truncate().abs() * e.z;
                        mid_extent = mid_extent.max(mid_axis(raw));
                        piece.transformed(m)
                    }));
                    let bounds = room_for(bounds);
                    self.spans.push(Span {
                        indices: a..(a + stride).min(n),
                        rows: base..end,
                        bounds: Some(bounds),
                        zone: zone_of(bounds),
                        mid_extent,
                        emissive,
                        coarse: coarse.clone(),
                    });
                }
            }
            base = end;
        }
        if pieces.silver || rows.iter().any(|i| i.params[3].round_ties_even() == 123.) {
            self.silver
                .extend(self.spans[first..].iter().map(|s| s.bounds));
        }
        self.draws.push(first..self.spans.len());
    }

    fn span_culled(span: &Span, view: &Frustum, floor: Option<FloorFilter>, opaque: bool) -> bool {
        let Some(b) = span.bounds else {
            return false;
        };
        if !view.sees_zone(span.zone, b) || !view.sees(b) {
            return true;
        }
        let Some(f) = floor else {
            return false;
        };
        // Keep floor-level alpha contact shadows (`SHADOW` decals) so reflected
        // tables/buffets stay grounded; cull opaque flat floor slabs/runners.
        if opaque && b.center.y + b.extent.y <= f.reflection_y + 0.045 {
            return true;
        }
        if !span.emissive && f.min_px > 0. {
            let min_w = (view.w_plane.dot(b.center.extend(1.))
                - view.w_plane.truncate().abs().dot(b.extent))
            .max(0.1);
            if 2. * span.mid_extent * view.focal_pixels < f.min_px * min_w {
                return true;
            }
        }
        false
    }

    fn visible_instances_lod(
        &self,
        index: usize,
        view: &Frustum,
        floor: FloorFilter,
        mut submit: impl FnMut(Range<u32>, bool),
    ) {
        let slice = &self.spans[self.draws[index].clone()];
        let no_clip = view.planes[6] == Vec4::W;
        let mut run: Option<(Range<u32>, bool)> = None;
        let mut k = 0;
        while k < slice.len() {
            let rows = slice[k].rows.clone();
            let mut any_visible = false;
            let mut all_solid = true;
            while k < slice.len() && slice[k].rows == rows {
                let span = &slice[k];
                if !Self::span_culled(span, view, Some(floor), true) {
                    any_visible = true;
                    if !no_clip && !span.bounds.is_some_and(|b| view.strictly_inside_clip(b)) {
                        all_solid = false;
                    }
                }
                k += 1;
            }
            if !any_visible {
                continue;
            }
            if let Some((r, s)) = &mut run {
                if *s == all_solid && r.end == rows.start {
                    r.end = rows.end;
                    continue;
                }
                submit(r.clone(), *s);
            }
            run = Some((rows, all_solid));
        }
        if let Some((r, s)) = run {
            submit(r, s);
        }
    }

    fn span_visible(
        span: &Span,
        view: &Frustum,
        floor: Option<FloorFilter>,
        opaque: bool,
    ) -> Option<(Range<u32>, Option<Bounds>)> {
        let (indices, bounds) = span.seen_bounds(view)?;
        if let (Some(f), Some(b)) = (floor, bounds) {
            if opaque && b.center.y + b.extent.y <= f.reflection_y + 0.045 {
                return None;
            }
            if !span.emissive && f.min_px > 0. {
                let min_w = (view.w_plane.dot(b.center.extend(1.))
                    - view.w_plane.truncate().abs().dot(b.extent))
                .max(0.1);
                if 2. * span.mid_extent * view.focal_pixels < f.min_px * min_w {
                    return None;
                }
            }
        }
        Some((indices, bounds))
    }

    fn visible_with_clip(
        &self,
        index: usize,
        view: &Frustum,
        floor: Option<FloorFilter>,
        mut submit: impl FnMut(Range<u32>, Range<u32>, bool),
    ) {
        let mut run: Option<(Range<u32>, Range<u32>, bool)> = None;
        let no_clip = view.planes[6] == Vec4::W;
        for span in &self.spans[self.draws[index].clone()] {
            let Some((indices, bounds)) = Self::span_visible(span, view, floor, true) else {
                continue;
            };
            let solid = no_clip || bounds.is_some_and(|b| view.strictly_inside_clip(b));
            if let Some((i, rows, s)) = &mut run {
                if *s == solid && *i == indices && rows.end == span.rows.start {
                    rows.end = span.rows.end;
                    continue;
                }
                if *s == solid && *rows == span.rows && i.end == indices.start {
                    i.end = indices.end;
                    continue;
                }
                submit(i.clone(), rows.clone(), *s);
            }
            run = Some((indices, span.rows.clone(), solid));
        }
        if let Some((i, rows, s)) = run {
            submit(i, rows, s);
        }
    }

    fn visible_filtered(
        &self,
        index: usize,
        view: &Frustum,
        floor: Option<FloorFilter>,
        opaque: bool,
        mut submit: impl FnMut(Range<u32>, Range<u32>),
    ) {
        let mut run: Option<(Range<u32>, Range<u32>)> = None;
        for span in &self.spans[self.draws[index].clone()] {
            let Some((indices, _)) = Self::span_visible(span, view, floor, opaque) else {
                continue;
            };
            if let Some((i, rows)) = &mut run {
                if *i == indices && rows.end == span.rows.start {
                    rows.end = span.rows.end;
                    continue;
                }
                if *rows == span.rows && i.end == indices.start {
                    i.end = indices.end;
                    continue;
                }
                submit(i.clone(), rows.clone());
            }
            run = Some((indices, span.rows.clone()));
        }
        if let Some((i, rows)) = run {
            submit(i, rows)
        }
    }

    pub(super) fn visible(
        &self,
        index: usize,
        view: &Frustum,
        submit: impl FnMut(Range<u32>, Range<u32>),
    ) {
        self.visible_filtered(index, view, None, true, submit);
    }
}

impl Instances {
    // Discard distant venue spans once per light. Reuse the remaining
    // ordered ranges for all six faces, including the regular frustum test.
    pub(super) fn near_lamp(&self, lamp: Vec4, bend: Bend) -> Self {
        let mut filtered = Self::scene();
        let source = self.groups.as_ref().unwrap();
        let target = filtered.groups.as_mut().unwrap();
        filtered.buffer = self.buffer.clone();
        for (index, draw) in self.draws[..self.alpha_start].iter().enumerate() {
            let start = target.spans.len();
            for span in &source.spans[source.draws[index].clone()] {
                if let Some(mut b) = span.bounds {
                    if bend.bend[2] != 0. {
                        (b.center, b.extent) = bend.bounds(b.center, b.extent);
                    }
                    let closest = ((b.center - lamp.truncate()).abs() - b.extent).max(Vec3::ZERO);
                    if closest.length_squared() > (lamp.w + 0.08).powi(2) {
                        continue;
                    }
                }
                target.spans.push(span.clone());
            }
            if start < target.spans.len() {
                target.draws.push(start..target.spans.len());
                filtered.draws.push(draw.clone());
            }
        }
        filtered.alpha_start = filtered.draws.len();
        filtered
    }

    pub(super) fn colour(
        &self,
        r: &mut gpu::RenderPass,
        meshes: &BTreeMap<Shape, Geometry>,
        alpha: bool,
        view: &Frustum,
    ) {
        let Some(buffer) = &self.buffer else { return };
        let groups = self.groups.as_ref().unwrap();
        let calls = if alpha {
            self.alpha_start..self.draws.len()
        } else {
            0..self.alpha_start
        };
        r.set_vertex_buffer(1, buffer.slice(..));
        for index in calls {
            let mut bound = false;
            groups.visible(index, view, |indices, rows| {
                if !bound {
                    let m = &meshes[&self.draws[index].0];
                    m.bind(r);
                    bound = true;
                }
                r.draw_indexed(indices, 0, rows);
            });
        }
    }

    pub(super) fn depth_prepass(
        &self,
        r: &mut gpu::RenderPass,
        meshes: &BTreeMap<Shape, Geometry>,
        view: &Frustum,
        floor: Option<FloorFilter>,
        solid_pipe: &gpu::RenderPipeline,
        clipped_pipe: &gpu::RenderPipeline,
    ) {
        if !self.any_covered {
            return;
        }
        let Some(buffer) = &self.buffer else { return };
        let groups = self.groups.as_ref().unwrap();
        r.set_vertex_buffer(1, buffer.slice(..));
        let mut active: Option<bool> = None;
        // Seed depth with structural walls and floors first so Early-Z/Hi-Z
        // rejects occluded rooms and distant props during the depth prepass.
        for blocks_first in [true, false] {
            for index in 0..self.alpha_start {
                if !self.draw_covered[index] {
                    continue;
                }
                if (self.draws[index].0 == Shape::Block) != blocks_first {
                    continue;
                }
                if floor.is_some() && matches!(self.draws[index].0, Shape::Flora(_)) {
                    continue;
                }
                let m = &meshes[&self.draws[index].0];
                let mut bound = false;
                if let (Some(f), Some((lod_buf, lod_fmt, lod_n))) =
                    (floor.filter(|_| m.pieces.is_compact_prop()), &m.lod)
                {
                    groups.visible_instances_lod(index, view, f, |rows, solid| {
                        if active != Some(solid) {
                            r.set_pipeline(if solid { solid_pipe } else { clipped_pipe });
                            active = Some(solid);
                        }
                        if !bound {
                            r.set_vertex_buffer(0, m.v.slice(..));
                            r.set_index_buffer(lod_buf.slice(..), *lod_fmt);
                            bound = true;
                        }
                        r.draw_indexed(0..*lod_n, 0, rows);
                    });
                } else {
                    groups.visible_with_clip(index, view, floor, |indices, rows, solid| {
                        if active != Some(solid) {
                            r.set_pipeline(if solid { solid_pipe } else { clipped_pipe });
                            active = Some(solid);
                        }
                        if !bound {
                            m.bind(r);
                            bound = true;
                        }
                        r.draw_indexed(indices, 0, rows);
                    });
                }
            }
        }
    }

    pub(super) fn colour_opaque(
        &self,
        r: &mut gpu::RenderPass,
        meshes: &BTreeMap<Shape, Geometry>,
        view: &Frustum,
        floor: Option<FloorFilter>,
        solid_pipes: [&gpu::RenderPipeline; 6],
        clipped_pipes: [&gpu::RenderPipeline; 6],
    ) {
        let Some(buffer) = &self.buffer else { return };
        if self.alpha_start == 0 {
            return;
        }
        let groups = self.groups.as_ref().unwrap();
        r.set_vertex_buffer(1, buffer.slice(..));
        let mut active: Option<(DrawTier, bool)> = None;
        for index in 0..self.alpha_start {
            if floor.is_some() && matches!(self.draws[index].0, Shape::Flora(_)) {
                continue;
            }
            let tier = self.draw_tier[index];
            let m = &meshes[&self.draws[index].0];
            let mut bound = false;
            if let (Some(f), Some((lod_buf, lod_fmt, lod_n))) =
                (floor.filter(|_| m.pieces.is_compact_prop()), &m.lod)
            {
                groups.visible_instances_lod(index, view, f, |rows, solid| {
                    let key = (tier, solid);
                    if active != Some(key) {
                        let pipes = if solid { solid_pipes } else { clipped_pipes };
                        r.set_pipeline(pipes[tier as usize]);
                        active = Some(key);
                    }
                    if !bound {
                        r.set_vertex_buffer(0, m.v.slice(..));
                        r.set_index_buffer(lod_buf.slice(..), *lod_fmt);
                        bound = true;
                    }
                    r.draw_indexed(0..*lod_n, 0, rows);
                });
            } else {
                groups.visible_with_clip(index, view, floor, |indices, rows, solid| {
                    let key = (tier, solid);
                    if active != Some(key) {
                        let pipes = if solid { solid_pipes } else { clipped_pipes };
                        r.set_pipeline(pipes[tier as usize]);
                        active = Some(key);
                    }
                    if !bound {
                        m.bind(r);
                        bound = true;
                    }
                    r.draw_indexed(indices, 0, rows);
                });
            }
        }
    }

    pub(super) fn colour_alpha(
        &self,
        r: &mut gpu::RenderPass,
        meshes: &BTreeMap<Shape, Geometry>,
        view: &Frustum,
        floor: Option<FloorFilter>,
        pipes: [&gpu::RenderPipeline; 12],
    ) {
        let Some(buffer) = &self.buffer else { return };
        if self.alpha_start >= self.draws.len() {
            return;
        }
        let groups = self.groups.as_ref().unwrap();
        r.set_vertex_buffer(1, buffer.slice(..));
        let mut active = None;
        for index in self.alpha_start..self.draws.len() {
            let shape = self.draws[index].0;
            if floor.is_some()
                && matches!(
                    shape,
                    Shape::Setting(.., true)
                        | Shape::Recipe(
                            "table" | "sconce" | "chandelier" | "candelabra" | "soiree",
                            ..,
                            true
                        )
                )
            {
                continue;
            }
            // Keep close fountain water reflections (e.g. on the terrace), skip
            // distant occluded fountain water streams in the ballroom reflection.
            let span_floor =
                if floor.is_some() && matches!(shape, Shape::Recipe("fountain", .., true)) {
                    let close = groups.spans[groups.draws[index].clone()].iter().any(|s| {
                        s.bounds.is_none_or(|b| {
                            view.w_plane.dot(b.center.extend(1.))
                                - view.w_plane.truncate().abs().dot(b.extent)
                                < 10.
                        })
                    });
                    if !close {
                        continue;
                    }
                    floor
                } else {
                    floor
                };
            let tier = self.alpha_tier[index - self.alpha_start];
            let mut bound = false;
            groups.visible_filtered(index, view, span_floor, false, |indices, rows| {
                if active != Some(tier) {
                    r.set_pipeline(pipes[tier as usize]);
                    active = Some(tier);
                }
                if !bound {
                    let m = &meshes[&shape];
                    m.bind(r);
                    bound = true;
                }
                r.draw_indexed(indices, 0, rows);
            });
        }
    }
}

// roomPixel() samples silver at the main screen UV on material 123. Include
// every possible receiver, even a second coplanar mirror during a portrait.
// A fold, moving receiver or eye-plane crossing falls back to the full view.
pub(super) fn mirror(
    view: &Frame,
    target: [u32; 2],
    room: &Instances,
    foreground: &Instances,
) -> Option<[u32; 4]> {
    let full = Some([0, 0, target[0], target[1]]);
    if view.bend[2] != 0. {
        return full;
    }
    let size = Vec2::new(target[0] as f32, target[1] as f32);
    let mut lo = Vec2::INFINITY;
    let mut hi = Vec2::NEG_INFINITY;
    for batch in [room, foreground] {
        let Some(groups) = batch.groups.as_ref() else {
            return full;
        };
        for &bounds in &groups.silver {
            let Some(b) = bounds else {
                return full;
            };
            for i in 0..8 {
                let sign = [1, 2, 4].map(|bit| if i & bit != 0 { 1. } else { -1. });
                let clip = view.vp * (b.center + b.extent * Vec3::from_array(sign)).extend(1.);
                if clip.w < 0.05 || !clip.is_finite() {
                    return full;
                }
                let uv = (clip.xy() / clip.w * Vec2::new(0.5, -0.5) + 0.5) * size;
                lo = lo.min(uv);
                hi = hi.max(uv);
            }
        }
    }
    if !lo.max(Vec2::ZERO).cmplt(hi.min(size)).all() {
        return None;
    }
    // Scissoring must also leave the neighbours of the outermost bilinear sample.
    let min = (lo.floor() - 2.).max(Vec2::ZERO).as_uvec2();
    let max = (hi.ceil() + 2.).min(size).as_uvec2();
    Some([min.x, min.y, max.x - min.x, max.y - min.y])
}

// The normalized skinned position lies in the convex hull of the positions
// transformed by every joint with nonzero weight.
pub(super) struct Joints(Vec<(usize, Bounds)>);
impl Joints {
    pub fn new(vertices: &[SkinVertex]) -> Self {
        Self::from_iter(vertices.iter().copied())
    }

    pub fn for_part(vertices: &[SkinVertex], indices: &[u16]) -> Self {
        Self::from_iter(indices.iter().map(|&i| vertices[i as usize]))
    }

    fn from_iter(vertices: impl Iterator<Item = SkinVertex>) -> Self {
        let mut lo = [Vec3::splat(f32::INFINITY); PALETTE];
        let mut hi = [Vec3::splat(f32::NEG_INFINITY); PALETTE];
        for v in vertices {
            let p = Vec3::from_array(v.pos);
            let mut sum = 0_f32;
            for (&weight, &joint) in v.weights.iter().zip(&v.joints) {
                if weight < 0. || (joint as usize) >= PALETTE {
                    return Self(Vec::new());
                }
                sum += weight;
                if weight > 0. {
                    let j = joint as usize;
                    lo[j] = lo[j].min(p);
                    hi[j] = hi[j].max(p);
                }
            }
            if (sum - 1.).abs() > 0.001 {
                return Self(Vec::new());
            }
        }
        Self(
            (0..PALETTE)
                .filter(|&j| lo[j].is_finite())
                .map(|j| (j, Bounds::new(lo[j], hi[j])))
                .collect(),
        )
    }

    pub fn posed(&self, bones: &[Mat4; PALETTE]) -> Option<Bounds> {
        (!self.0.is_empty())
            .then(|| Bounds::enclosing(self.0.iter().map(|&(j, b)| b.transformed(bones[j]))))
    }

    /// Whether the wearer's own eyes see any of it. Their head never shows, and
    /// when they look straight ahead nor does the rest.
    pub fn in_own_view(&self, bones: &[Mat4; PALETTE], frustum: &Frustum) -> bool {
        let mut body = self
            .0
            .iter()
            .filter(|(j, _)| !matches!(j, 25 | 26) && *j < BONES);
        self.0.is_empty() || body.any(|&(j, b)| b.transformed(bones[j]).intersects(&frustum.planes))
    }

    // Account for caught_satin() rest-space displacement on joint 39 and the
    // bridal train floor clamp in person().
    pub fn posed_bride(&self, bones: &[Mat4; PALETTE], caught_satin: bool) -> Option<Bounds> {
        let mut b = self.posed(bones)?;
        if caught_satin {
            let m = bones[BONES];
            let shift = m.x_axis.truncate().abs() * 0.042
                + m.y_axis.truncate().abs() * 0.035
                + m.z_axis.truncate().abs() * 0.015;
            b = b.pad(shift);
        }
        Some(b.clamp_min_y(0.022))
    }
}

struct LightBucket {
    range: Range<u32>,
    bounds: Bounds,
    radius: f32,
}

/// Static additive points in spatial cells, so those out of view cost nothing.
/// Rare large halos have their own cells, so small glints keep tight bounds.
pub(super) struct LightField(Vec<LightBucket>);

impl LightField {
    pub fn build(points: &mut [LightPoint]) -> Self {
        let key = |p: &LightPoint| {
            let large = p.rgba[3].abs() > 0.15;
            let cell = if large { 8.0 } else { 4.0 };
            (
                large,
                (p.pos[2] / cell).floor() as i32,
                (p.pos[0] / cell).floor() as i32,
                (p.pos[1] / cell).floor() as i32,
            )
        };
        points.sort_by_key(key);
        let mut start = 0;
        let buckets = points.chunk_by(|a, b| key(a) == key(b)).map(|cell| {
            let mut lo = Vec3::splat(f32::INFINITY);
            let mut hi = -lo;
            let mut drift = Vec3::ZERO;
            let mut diameter = 0_f32;
            for point in cell {
                let p = Vec3::from_slice(&point.pos[..3]);
                lo = lo.min(p);
                hi = hi.max(p);
                if point.rgba[3] < 0. {
                    drift = Vec3::new(0.086, 0.086, 0.);
                }
                diameter = diameter.max(point.rgba[3].abs());
            }
            let range = start..start + cell.len() as u32;
            start = range.end;
            LightBucket {
                range,
                bounds: Bounds::new(lo - drift, hi + drift),
                radius: diameter * 0.5 + 0.01,
            }
        });
        Self(buckets.collect())
    }

    pub fn visible(&self, view: &Frustum, mut submit: impl FnMut(Range<u32>)) {
        let mut run: Option<Range<u32>> = None;
        for bucket in &self.0 {
            if !view.sees_light_bucket(bucket.bounds, bucket.radius) {
                continue;
            }
            if let Some(r) = &mut run {
                if r.end == bucket.range.start {
                    r.end = bucket.range.end;
                    continue;
                }
                submit(r.clone());
            }
            run = Some(bucket.range.clone());
        }
        if let Some(r) = run {
            submit(r);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bytemuck::Zeroable;
    use dream_scenery::vista::{Fold, Site};
    use glam::vec3;

    fn camera() -> Frame {
        Frame {
            vp: Mat4::perspective_rh(59_f32.to_radians(), 1.6, 0.05, 160.),
            screen: [1600., 1000., 0., 0.],
            clip: Vec4::W,
            ..Frame::zeroed()
        }
    }

    fn point(center: Vec3) -> Bounds {
        Bounds {
            center,
            extent: Vec3::splat(0.01),
        }
    }

    #[test]
    fn cut_keeps_the_correct_quadrant_and_crossing_geometry() {
        let mut frame = camera();
        let cut = Frustum::new(&frame, Some([800, 0, 800, 500]));
        assert!(cut.sees(point(vec3(1., 1., -3.))));
        assert!(cut.sees(point(vec3(-0.005, -0.005, -3.))));
        assert!(!cut.sees(point(vec3(-1., 1., -3.))));
        assert!(!cut.sees(point(vec3(1., -1., -3.))));
        assert!(!cut.sees(point(vec3(1., 1., 3.))));
        frame.clip = Vec4::X;
        let mirror = Frustum::new(&frame, None);
        assert!(!mirror.sees(point(vec3(-1., 0., -3.))));
        let mut shear = Mat4::from_translation(vec3(-2., 0., -3.));
        shear.x_axis = -Vec4::X;
        shear.y_axis = Vec4::Y + 3. * Vec4::X;
        assert!(mirror.sees(Bounds::new(-Vec3::ONE, Vec3::ONE).transformed(shear)));
    }

    #[test]
    fn fold_returns_a_distant_mesh_to_the_frame() {
        let mut frame = camera();
        let fold = Fold::default().bend(Site::new(Vec2::ZERO, Vec2::ONE, 1.), 1.);
        let p = vec3(0., 1., -70.);
        let q = fold.point(p);
        frame.vp *= Mat4::look_at_rh(q + Vec3::X, q, Vec3::Y);
        assert!(!Frustum::new(&frame, None).sees(point(p)));
        frame.bend = fold.bend;
        frame.hinge = fold.hinge;
        assert!(Frustum::new(&frame, None).sees(point(p)));
    }

    #[test]
    fn ordered_runs_keep_motion_and_do_not_bridge_rejected_indices() {
        let mut groups = Groups::default();
        let on = Some(point(-Vec3::Z));
        let off = Some(point(Vec3::Z));
        for (i, bounds) in [on, None, off, on, on].into_iter().enumerate() {
            let start = 3 * i as u32;
            groups.spans.push(Span {
                indices: start..start + 3,
                rows: 0..1,
                bounds,
                zone: Zone::Shared,
                mid_extent: 1.,
                emissive: false,
                coarse: None,
            });
        }
        groups.draws.push(0..5);
        let mut runs = Vec::new();
        groups.visible(0, &Frustum::new(&camera(), None), |i, r| runs.push((i, r)));
        assert_eq!(runs, [(0..6, 0..1), (9..15, 0..1)]);
    }

    #[test]
    fn far_rows_draw_one_whole_stand_in_instead_of_their_pieces() {
        let mut groups = Groups::default();
        for z in [-1., -30.] {
            let at = vec3(0., 0., z);
            let coarse = Coarse {
                at: at.extend(0.1),
                whole: Some(point(at)),
                zone: Zone::Shared,
                levels: vec![6..9, 9..10].into(),
            };
            for indices in [0..3, 3..6] {
                groups.spans.push(Span {
                    indices,
                    rows: 0..1,
                    bounds: Some(point(at)),
                    zone: Zone::Shared,
                    mid_extent: 1.,
                    emissive: false,
                    coarse: Some(coarse.clone()),
                });
            }
        }
        groups.draws.push(0..4);
        let mut frame = camera();
        frame.screen[2] = 1.77;
        let mut runs = Vec::new();
        groups.visible(0, &Frustum::new(&frame, None), |i, r| runs.push((i, r)));
        assert_eq!(runs, [(0..6, 0..1), (9..10, 0..1)]);
    }

    #[test]
    fn include_other_receivers_and_fall_back_at_the_eye() {
        let frame = camera();
        let mut a = Instances::scene();
        let mut b = Instances::scene();
        a.groups
            .as_mut()
            .unwrap()
            .silver
            .push(Some(point(vec3(-1., 0., -2.))));
        b.groups
            .as_mut()
            .unwrap()
            .silver
            .push(Some(point(vec3(1., 0., -2.))));
        let [x, _, width, _] = mirror(&frame, [800, 500], &a, &b).unwrap();
        assert!(x < 200 && x + width > 600);
        let [qx, _, qwidth, _] = mirror(&frame, [400, 250], &a, &b).unwrap();
        assert!(qx < 100 && qx + qwidth > 300);
        b.groups
            .as_mut()
            .unwrap()
            .silver
            .push(Some(point(Vec3::ZERO)));
        assert_eq!(mirror(&frame, [800, 500], &a, &b), Some([0, 0, 800, 500]));
        for x in [-4., 4.] {
            a.groups.as_mut().unwrap().silver = vec![Some(point(vec3(x, 0., -2.)))];
            b.groups.as_mut().unwrap().silver.clear();
            assert_eq!(mirror(&frame, [800, 500], &a, &b), None);
        }
    }

    #[test]
    fn joint_envelope_contains_interpolated_costume() {
        let mut v = SkinVertex {
            weights: [0.5, 0.5, 0., 0.],
            joints: [0, 1, 0, 0],
            ..SkinVertex::zeroed()
        };
        let mut bones = [Mat4::IDENTITY; PALETTE];
        bones[0] = Mat4::from_translation(vec3(-6., 0., -3.));
        bones[1] = Mat4::from_translation(vec3(6., 0., -3.));
        let frustum = Frustum::new(&camera(), None);
        let joints = Joints::new(&[v]);
        assert!(frustum.sees_skin(joints.posed(&bones)));
        bones[0] = bones[1];
        assert!(!frustum.sees_skin(joints.posed(&bones)));
        v.weights = [-0.1, 1.1, 0., 0.];
        assert!(frustum.sees_skin(Joints::new(&[v]).posed(&bones)));
    }

    #[test]
    fn skin_and_grain_culling_respect_clip_near_flux_and_distance() {
        let mut frame = camera();
        let frustum = Frustum::new(&frame, None);
        // Behind camera is rejected; straddling the camera plane is kept.
        assert!(!frustum.sees_grain(Some(point(vec3(0., 0., 2.))), &frame));
        let straddle = Bounds::new(vec3(-0.3, -0.3, -0.6), vec3(0.3, 0.3, 0.6));
        assert!(frustum.sees_skin(Some(straddle)));
        assert!(frustum.sees_grain(Some(straddle), &frame));
        // Additive grain energy vanishes at clip.w >= 18, survives just before.
        assert!(frustum.sees_grain(Some(point(vec3(0., 0., -17.5))), &frame));
        assert!(!frustum.sees_grain(Some(point(vec3(0., 0., -19.0))), &frame));
        // Flux strands can reach ~0.55 m + 158 px past a clipped silhouette.
        let cut = Frustum::new(&frame, Some([800, 0, 800, 1000]));
        let off_edge = point(vec3(-0.42, 0., -3.));
        assert!(!cut.sees_skin(Some(off_edge)));
        frame.flux[0] = 1.;
        assert!(cut.sees_grain(Some(off_edge), &frame));
        // Reflection / portal clip plane rejects behind-plane actors and grains.
        frame.flux[0] = 0.;
        frame.clip = Vec4::X;
        let mirror = Frustum::new(&frame, None);
        assert!(!mirror.sees_skin(Some(point(vec3(-0.5, 0., -3.)))));
        assert!(!mirror.sees_grain(Some(point(vec3(-0.5, 0., -3.))), &frame));
        assert!(mirror.sees_skin(Some(Bounds::new(vec3(-0.2, 0., -3.2), vec3(0.2, 1., -2.8)))));
        // Overhead key shadow matches from_light(p) extents.
        let key = Frustum::key_shadow();
        assert!(key.sees_skin(Some(point(vec3(0., 1., 0.)))));
        assert!(!key.sees_skin(Some(point(vec3(30., 1., 0.)))));
        assert!(!key.sees_skin(Some(point(vec3(0., 1., 24.)))));
    }

    fn view_at(eye: Vec3, target: Vec3) -> Frame {
        let proj = Mat4::perspective_rh(59_f32.to_radians(), 1.6, 0.05, 160.);
        Frame {
            vp: proj * Mat4::look_at_rh(eye, target, Vec3::Y),
            eye_time: eye.extend(0.),
            screen: [2263., 1414., 1.77, 0.],
            clip: Vec4::W,
            ..Frame::zeroed()
        }
    }
    /// Whether the portals let an eye that looks straight at a point see it.
    fn shows(eye: Vec3, to: Vec3) -> bool {
        let f = Frustum::with_hotel_portals(&view_at(eye, to), None, true, false);
        let b = point(to);
        f.sees_zone(zone_of(b), b) && f.sees(b)
    }

    #[test]
    fn hotel_portals_cull_hidden_rooms_and_preserve_doorways_and_clerestories() {
        // 01-arrival: looking north through the ballroom arch.
        let arrival = view_at(vec3(0., 1.63, 7.5), vec3(0., 1.45, -4.));
        let f = Frustum::with_hotel_portals(&arrival, None, true, false);
        assert!(f.sees_zone(Zone::Ballroom, point(vec3(0., 1., 0.))));
        assert!(!f.sees_zone(Zone::Kitchen, point(vec3(-16., 1., 0.))));
        assert!(!f.sees_zone(Zone::Suites, point(vec3(16., 1., 0.))));
        assert!(!f.sees_zone(Zone::Garage, point(vec3(0., 1., 13.))));
        // Terrace center visible through N_DOOR; far terrace behind north wall culled.
        assert!(f.sees_zone(Zone::TerraceLow, point(vec3(0., 1., -12.))));
        assert!(!f.sees_zone(Zone::TerraceLow, point(vec3(-18., 1., -12.))));
        // Tall trees above clerestory (y > 4.35) are Zone::Shared and stay visible.
        let tall_tree = Bounds::new(vec3(-12., 0., -12.), vec3(-10., 6.5, -10.));
        assert_eq!(zone_of(tall_tree), Zone::Shared);
        assert!(f.sees_zone(zone_of(tall_tree), tall_tree));

        // Outside, only what stands in line with an opening is drawn.
        assert!(f.sees(point(vec3(0., 1., -12.))));
        assert!(f.sees(point(vec3(-6., 6.5, -9.))));
        assert!(!f.sees(point(vec3(-6., 1., -9.))));
        let across_the_wall = Bounds::new(vec3(-6.5, 0., -9.), vec3(-5.5, 2., -8.));
        assert!(f.sees(across_the_wall));

        // Floor reflection from 01-arrival: Kitchen/Suites/Garage still culled.
        let mut refl = arrival;
        refl.eye_time = vec3(0., -1.63, 7.5).extend(0.);
        refl.vp = Mat4::perspective_rh(59_f32.to_radians(), 1.6, 0.05, 160.)
            * Mat4::look_at_rh(vec3(0., -1.63, 7.5), vec3(0., -1.45, -4.), Vec3::Y);
        refl.clip = Vec4::Y;
        let fr = Frustum::with_hotel_portals(&refl, None, true, true);
        assert!(!fr.sees_zone(Zone::Kitchen, point(vec3(-16., 1., 0.))));
        assert!(!fr.sees_zone(Zone::Suites, point(vec3(16., 1., 0.))));
        assert!(!fr.sees_zone(Zone::Garage, point(vec3(0., 1., 13.))));
        assert!(fr.sees_zone(Zone::TerraceLow, point(vec3(0., 1., -12.))));
        assert!(fr.sees(point(vec3(0., 1., -12.))));
        assert!(!fr.sees(point(vec3(-6., 1., -9.))));

        // Looking south at closed vs open garage partition.
        let south = view_at(vec3(0., 1.63, 2.), vec3(0., 1.5, 13.));
        let f_closed = Frustum::with_hotel_portals(&south, None, true, false);
        assert!(!f_closed.sees_zone(Zone::Garage, point(vec3(0., 1., 13.))));
        assert!(!f_closed.sees(point(vec3(0., 1., 13.))));
        let f_open = Frustum::with_hotel_portals(&south, None, false, false);
        assert!(f_open.sees_zone(Zone::Garage, point(vec3(0., 1., 13.))));
        assert!(f_open.sees(point(vec3(0., 1., 13.))));

        // Standing inside a doorway arch keeps all zones open (no pop).
        let in_arch = view_at(vec3(-10., 1.63, 0.), vec3(-16., 1.5, 0.));
        let fa = Frustum::with_hotel_portals(&in_arch, None, true, false);
        assert!(fa.sees_zone(Zone::Ballroom, point(vec3(0., 1., 0.))));
        assert!(fa.sees_zone(Zone::Kitchen, point(vec3(-16., 1., 0.))));

        // Two-hop sightline: Terrace looking straight down Kitchen corridor into Garage.
        let terrace_south = view_at(vec3(-21., 1.63, -12.), vec3(-21., 1.5, 13.));
        let ft = Frustum::with_hotel_portals(&terrace_south, None, true, false);
        assert!(ft.sees_zone(Zone::Kitchen, point(vec3(-21., 1., 0.))));
        assert!(ft.sees_zone(Zone::Garage, point(vec3(-21., 1., 13.))));
        assert!(ft.sees(point(vec3(-21., 1., 9.5))));
        // The solid north wall hides the ballroom from there, and its clerestory
        // shows the ceiling to whoever stands below.
        assert!(!ft.sees_zone(Zone::Ballroom, point(vec3(0., 6., 0.))));
        let below = view_at(vec3(-5., 1.63, -12.), vec3(-5., 7.2, -7.));
        let fb = Frustum::with_hotel_portals(&below, None, true, false);
        assert!(fb.sees_zone(Zone::Ballroom, point(vec3(-5., 7.2, -7.))));
    }

    #[test]
    fn each_storey_shows_only_through_its_openings() {
        // From the ballroom floor: the gallery, and a ceiling beyond its arch.
        let arrival = vec3(0., 1.63, 7.5);
        assert!(shows(arrival, vec3(8.7, 5., -2.)));
        assert!(shows(arrival, vec3(-15., 8.2, -5.)));
        assert!(!shows(arrival, vec3(-17., 6.2, 0.)));
        assert!(!shows(arrival, vec3(17., 6.2, -6.)));
        // Across from one gallery: into the rooms and the wing over the way.
        let gallery = vec3(8.8, 5.63, 5.);
        assert!(shows(gallery, vec3(-17., 6.2, 0.)));
        assert!(shows(gallery, vec3(-17., 1., 0.)));
        assert!(!shows(gallery, vec3(-17., 1., -6.)));
        assert!(!shows(gallery, vec3(0., 1., 13.)));
        // Down from a room: to the ballroom, the terrace and the foot of its stairs.
        assert!(shows(vec3(17., 7.1, 0.), vec3(-9., 0.5, 0.)));
        assert!(shows(vec3(20., 7.1, -7.), vec3(20., 0.5, -17.)));
        assert!(!shows(vec3(20., 7.1, -4.), vec3(20., 0.5, -12.)));
        assert!(shows(vec3(13.5, 7.1, 3.), vec3(12., 1., 5.)));
        assert!(!shows(vec3(17., 7.1, 0.), vec3(20., 1., 0.)));
        // And back up the stairwell.
        assert!(shows(vec3(14., 1.65, 3.), vec3(13., 7., 3.5)));
        assert!(!shows(vec3(20., 1.65, 3.), vec3(20., 7., 3.)));
    }

    /// Nothing that a clear line joins to the eye may go missing.
    #[test]
    fn portals_keep_whatever_no_wall_hides_on_either_storey() {
        let g = crate::game::Game::new(1737324).unwrap();
        let solids: Vec<_> = (g.hotel.solids.iter())
            // The clerestories stop a body, but not the eye.
            .filter(|s| s.size.y != 2.5)
            .collect();
        // A low-discrepancy walk over both storeys and the ground outside.
        let spot = |i: usize, seed: f32| {
            let t = Vec3::splat(seed) + i as f32 * vec3(0.819_172_5, 0.671_043_6, 0.549_700_5);
            (t - t.floor()) * vec3(47.6, 8.1, 34.) + vec3(-23.8, 0.1, -17.)
        };
        let mut clear = [[0; ZONES]; ZONES];
        for i in 0..60_000 {
            let (eye, to) = (spot(i, 0.5), spot(i * 7 + 3, 0.137));
            let Some(start) = eye_zone(eye, false) else {
                continue;
            };
            if solids.iter().any(|s| s.hit_fraction(eye, to).is_some()) {
                continue;
            }
            let zone = zone_of(point(to));
            clear[start as usize][zone as usize] += 1;
            assert!(shows(eye, to), "{start:?} {eye} lost {zone:?} {to}");
        }
        for (from, to) in [
            (Zone::Ballroom, Zone::Library),
            (Zone::Royal, Zone::Ballroom),
            (Zone::Suites, Zone::Royal),
            (Zone::Library, Zone::Kitchen),
        ] {
            assert!(
                clear[from as usize][to as usize] > 0,
                "no lines from {from:?} to {to:?}"
            );
        }
    }

    #[test]
    fn wardrobe_posed_and_grain_bounds_enclose_real_vertices_and_poses() {
        let dir = crate::data::Resources::locate().unwrap().wardrobe;
        let wardrobe = crate::wardrobe::Wardrobe::load(&dir).unwrap();
        let motions = [
            crate::wardrobe::Motion::default(),
            crate::wardrobe::Motion {
                collapse: 0.9,
                yaw: 1.1,
                pos: glam::vec2(2.3, -1.7),
                ..Default::default()
            },
            crate::wardrobe::Motion {
                seated: 1.0,
                gait: 0.4,
                pos: glam::vec2(-3.1, 2.4),
                ..Default::default()
            },
            crate::wardrobe::Motion {
                gesture: crate::data::Gesture::Duet,
                pos: glam::vec2(0.4, -0.5),
                yaw: -0.7,
                ..Default::default()
            },
        ];
        for (actor_idx, actor) in wardrobe.actors().iter().enumerate() {
            let (mut v, mut i) = actor.mesh(&dir).unwrap();
            let mut parts = actor.parts.clone();
            crate::wardrobe::satin::fit(&mut v, &mut i, &mut parts).unwrap();
            let cloud = super::super::diffraction::cloud(&v, &i, &parts);
            let joints = Joints::new(&v);
            let grain_joints = Joints::new(&cloud);
            let mut off = 0usize;
            let part_joints: Vec<_> = parts
                .iter()
                .map(|p| {
                    let end = off + p.indices;
                    let j = Joints::for_part(&v, &i[off..end]);
                    let range = off..end;
                    off = end;
                    (range, j)
                })
                .collect();
            for m in &motions {
                let pose = wardrobe.sample(actor_idx, m, 2.5, Default::default());
                let body = if actor_idx == 0 {
                    joints.posed_bride(&pose.bones, true).unwrap()
                } else {
                    joints.posed(&pose.bones).unwrap()
                };
                let gbody = grain_joints.posed(&pose.bones).unwrap();
                let lo = body.center - body.extent;
                let hi = body.center + body.extent;
                for sv in v.iter().step_by(37) {
                    let mut p = Vec3::ZERO;
                    for (&w, &j) in sv.weights.iter().zip(&sv.joints) {
                        if w > 0. {
                            p += pose.bones[j as usize].transform_point3(sv.pos.into()) * w;
                        }
                    }
                    assert!(
                        p.cmpge(lo - 1e-4).all() && p.cmple(hi + 1e-4).all(),
                        "actor {actor_idx} vertex {p:?} outside [{lo:?}, {hi:?}]"
                    );
                }
                let glo = gbody.center - gbody.extent;
                let ghi = gbody.center + gbody.extent;
                for sv in cloud.iter().step_by(19) {
                    let mut p = Vec3::ZERO;
                    for (&w, &j) in sv.weights.iter().zip(&sv.joints) {
                        if w > 0. {
                            p += pose.bones[j as usize].transform_point3(sv.pos.into()) * w;
                        }
                    }
                    assert!(
                        p.cmpge(glo - 1e-4).all() && p.cmple(ghi + 1e-4).all(),
                        "actor {actor_idx} grain {p:?} outside [{glo:?}, {ghi:?}]"
                    );
                }
                for (range, pj) in &part_joints {
                    let pb = if actor_idx == 0 {
                        pj.posed_bride(&pose.bones, true).unwrap()
                    } else {
                        pj.posed(&pose.bones).unwrap()
                    };
                    let plo = pb.center - pb.extent;
                    let phi = pb.center + pb.extent;
                    for &idx in i[range.clone()].iter().step_by(41) {
                        let sv = v[idx as usize];
                        let mut p = Vec3::ZERO;
                        for (&w, &j) in sv.weights.iter().zip(&sv.joints) {
                            if w > 0. {
                                p += pose.bones[j as usize].transform_point3(sv.pos.into()) * w;
                            }
                        }
                        assert!(p.cmpge(plo - 1e-4).all() && p.cmple(phi + 1e-4).all());
                    }
                }
            }
        }
    }

    #[test]
    fn light_field_buckets_preserve_all_points_and_keep_halos_and_folds() {
        let mut pts = vec![
            LightPoint::new(vec3(0., 1., -5.), Vec3::ONE, 0.03),
            LightPoint::new(vec3(0., 1., 6.), Vec3::ONE, 0.03),
            LightPoint::new(vec3(-2.6, 1., -3.), Vec3::ONE, 2.2),
            LightPoint::new(vec3(0., 1., -70.), Vec3::ONE, -0.02),
        ];
        let lf = LightField::build(&mut pts);
        let mut frame = camera();
        let frustum = Frustum::new(&frame, None);
        let mut seen = Vec::new();
        lf.visible(&frustum, |r| seen.extend(r));
        assert!(
            seen.iter()
                .any(|&i| (pts[i as usize].pos[2] + 5.).abs() < 0.01)
        );
        assert!(
            seen.iter()
                .any(|&i| (pts[i as usize].rgba[3] - 2.2).abs() < 0.01)
        );
        assert!(!seen.iter().any(|&i| pts[i as usize].pos[2] > 5.));
        // Fold pulls the distant drifting point into view.
        let fold = Fold::default().bend(Site::new(Vec2::ZERO, Vec2::ONE, 1.), 1.);
        let q = fold.point(vec3(0., 1., -70.));
        frame.vp *= Mat4::look_at_rh(q + Vec3::X, q, Vec3::Y);
        frame.bend = fold.bend;
        frame.hinge = fold.hinge;
        let bent = Frustum::new(&frame, None);
        let mut bent_seen = Vec::new();
        lf.visible(&bent, |r| bent_seen.extend(r));
        assert!(
            bent_seen
                .iter()
                .any(|&i| (pts[i as usize].pos[2] + 70.).abs() < 0.01)
        );
    }
}
