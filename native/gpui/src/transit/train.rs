//! Each rigid pair of wheels rides the two rails. The truck rests between
//! its journals and the carriage seats on the two truck centres.
use super::*;
use dream_scenery::line::{AXLE, HALF_GAUGE, JOURNAL, TRUCKS, WHEEL};
use motion::Ground;

// Keep the same solids and wheel positions when long consists would exceed
// the motion budget. The near mesh costs just over 80k triangles per coach.
pub(super) fn detail(motions: &[Spec]) -> Detail {
    let coaches: usize = motions
        .iter()
        .filter(|s| matches!(&s.body, Body::Kit(kind) if kind == "train"))
        .map(|s| s.count as usize)
        .sum();
    if coaches > 11 {
        Detail::Far
    } else {
        Detail::Near
    }
}

impl Assembly {
    pub(super) fn supports(&self, detail: Detail) -> bool {
        self.gear.as_ref().is_none_or(|gear| gear.detail == detail)
    }
}

pub(super) struct Gear {
    detail: Detail,
    bogie: Mesh,
    axle: Mesh,
}
impl Gear {
    pub(super) fn new(bogie: Asset, axle: Asset, detail: Detail) -> Self {
        let part = |model: Asset| {
            let half = model
                .parts
                .iter()
                .flat_map(|p| &p.vertices)
                .map(|v| Vec3::from(v.position).abs())
                .fold(Vec3::ZERO, Vec3::max);
            Mesh {
                id: mesh_id(),
                model: Rc::new(model),
                joint: None,
                solid: false,
                center: Vec3::ZERO,
                half,
                radius: half.length(),
            }
        };
        Self {
            detail,
            bogie: part(bogie),
            axle: part(axle),
        }
    }
    pub(super) fn frames<'a>(
        &'a self,
        trucks: &'a [Truck],
    ) -> impl Iterator<Item = (&'a Mesh, Mat4)> {
        trucks.iter().flat_map(|t| {
            [
                (&self.bogie, t.bogie),
                (&self.axle, t.axles[0]),
                (&self.axle, t.axles[1]),
            ]
        })
    }
    pub(super) fn triangles(&self) -> usize {
        TRUCKS.len() * (self.bogie.model.triangles() + 2 * self.axle.model.triangles())
    }
    pub(super) fn draw(&self, trucks: &[Truck], out: &mut Batch) {
        out.mover(
            self.bogie.id,
            self.bogie.model.clone(),
            trucks.iter().map(|p| p.bogie),
        );
        out.mover(
            self.axle.id,
            self.axle.model.clone(),
            trucks.iter().flat_map(|p| p.axles),
        );
    }
}
#[derive(Clone, Copy)]
pub(super) struct Truck {
    bogie: Mat4,
    axles: [Mat4; 2],
}

fn frame(p: Vec3, across: Vec3, along: Vec3, scale: f32) -> Mat4 {
    let x = across.normalize();
    let y = along.cross(x).normalize();
    let z = x.cross(y);
    Mat4::from_cols(
        (x * scale).extend(0.),
        (y * scale).extend(0.),
        (z * scale).extend(0.),
        p.extend(1.),
    )
}

impl Run {
    pub(super) fn seated_on_rails(&self) -> bool {
        let s = &self.spec;
        self.model.gear.is_some()
            && matches!(s.route, Route::Guide(Guide::Street))
            && s.rails
            && s.ground
            && s.face
            && s.yaw == 0.
            && s.spin == 0.
    }
    pub(super) fn running_gear(&self, d: f32, root: &mut Mat4, floor: &Ground<'_>) -> [Truck; 2] {
        let scale = self.scale;
        // Path distance winds back on a shuttle. On a closed route use
        // whole revolutions per lap to avoid a jump across the seam.
        let radius = WHEEL * scale;
        let phase = if self.spec.travel == Travel::Loop {
            let length = self.path.length();
            let turns = (length / (radius * std::f32::consts::TAU)).round().max(1.);
            std::f32::consts::TAU * turns * (d / length)
        } else {
            d / radius
        };
        let roll = Mat4::from_rotation_x(phase);
        let on_street = self.seated_on_rails();
        let head = root.w_axis.y + dream_scenery::line::TREAD * scale;
        let across = root.x_axis.truncate();
        let trucks = TRUCKS.map(|z| {
            let p = root.transform_point3(vec3(0., AXLE, z));
            if !on_street {
                return Truck {
                    bogie: *root * Mat4::from_translation(vec3(0., AXLE, z)),
                    axles: [-JOURNAL, JOURNAL]
                        .map(|a| *root * Mat4::from_translation(vec3(0., AXLE, z + a)) * roll),
                };
            }
            let bearings = [-JOURNAL, JOURNAL].map(|a| {
                let mid = p + root.z_axis.truncate() * a;
                let [left, right] = [-HALF_GAUGE, HALF_GAUGE].map(|x| {
                    let q = mid + across * x;
                    q.with_y(floor.height(q.xz()) + head)
                });
                let axle = right - left;
                let rise = Vec3::Y.reject_from_normalized(axle.normalize()).normalize();
                ((left + right) * 0.5 + rise * (WHEEL * scale), axle)
            });
            let [(a, x), (b, y)] = bearings;
            let bogie = frame((a + b) * 0.5, x + y, b - a, scale);
            let axles = bearings.map(|(p, axis)| frame(p, axis, b - a, scale) * roll);
            Truck { bogie, axles }
        });
        if on_street {
            let [a, b] = trucks.map(|t| t.bogie.w_axis.truncate());
            let axis = (root.z_axis.truncate() * (TRUCKS[1] - TRUCKS[0])).with_y(b.y - a.y);
            let pose = frame(root.w_axis.truncate(), across, axis, scale);
            let height = (a.y + b.y) * 0.5
                - AXLE * pose.y_axis.y
                - (TRUCKS[0] + TRUCKS[1]) * 0.5 * pose.z_axis.y;
            *root = pose;
            root.w_axis.y = height;
        }
        trucks
    }
}
