//! Moving hardware on an automatic handheld. Sample both sides of the
//! assembled receiver once in grip space. The same port releases the spent
//! case. A sculpture with no suitable flat section keeps its own silhouette.
use super::{form::*, report::ease};
use crate::geometry::Batch;
use dream_scenery::Asset;
use glam::{Mat4, Quat, Vec3, Vec3Swizzles, vec2, vec3};

#[derive(Debug)]
pub(crate) struct Action {
    left: Vec3,
    right: Vec3,
}

impl Action {
    pub(crate) fn fit(mesh: &Asset, fit: Mat4, tip: Vec3) -> Option<Self> {
        // Test a rail-length row of slices at different heights above the
        // grip. Reject holes, loose sights, tapered stocks and moving parts.
        const ROWS: usize = 7;
        const SLICES: usize = 9;
        let base = vec2(tip.y - 0.024, (tip.z * 0.15).clamp(-0.092, -0.043));
        let at = |i: usize, j: usize| base + vec2(i as f32 * 0.008, (j as f32 - 4.) * 0.020);
        let mut ranges = [[(f32::INFINITY, f32::NEG_INFINITY); SLICES]; ROWS];
        for part in &mesh.parts {
            let point =
                |i: u32| fit.transform_point3(Vec3::from_array(part.vertices[i as usize].position));
            for tri in part.indices.as_chunks::<3>().0 {
                let a = point(tri[0]);
                let b = point(tri[1]);
                let c = point(tri[2]);
                let lo = a.min(b).min(c).yz();
                let hi = a.max(b).max(c).yz();
                if lo.cmpgt(at(ROWS - 1, SLICES - 1)).any() || hi.cmplt(at(0, 0)).any() {
                    continue;
                }
                let ab = (b - a).yz();
                let ac = (c - a).yz();
                let det = ab.perp_dot(ac);
                if det.abs() < 1e-9 {
                    continue;
                }
                for (i, row) in ranges.iter_mut().enumerate() {
                    for (j, (l, r)) in row.iter_mut().enumerate() {
                        let p = at(i, j) - a.yz();
                        let u = p.perp_dot(ac) / det;
                        let v = ab.perp_dot(p) / det;
                        if u >= -1e-5 && v >= -1e-5 && u + v <= 1.00001 {
                            let x = a.x + (b.x - a.x) * u + (c.x - a.x) * v;
                            *l = l.min(x);
                            *r = r.max(x);
                        }
                    }
                }
            }
        }
        for i in [4, 3, 5, 2, 1] {
            for j in [4, 5, 3] {
                let (l, r) = ranges[i][j];
                if !(0.024..0.125).contains(&(r - l)) {
                    continue;
                }
                if !ranges[i - 1..=i + 1].iter().all(|row| {
                    row[j - 3..=j + 3]
                        .iter()
                        .all(|&(a, b)| (a - l).abs() < 0.003 && (b - r).abs() < 0.003)
                }) {
                    continue;
                }
                let p = at(i, j);
                return Some(Self {
                    left: vec3(l, p.x, p.y),
                    right: vec3(r, p.x, p.y),
                });
            }
        }
        None
    }

    pub(crate) fn port(&self) -> Vec3 {
        self.right + vec3(0.009, 0.004, 0.011)
    }

    pub(crate) fn draw(&self, batch: &mut Batch, grip: Mat4, age: f32, period: f32) {
        let fraction = age / period.min(0.14);
        let travel = ease(0.02, 0.35, fraction) * (1. - ease(0.39, 0.94, fraction));
        for (i, point) in [self.left, self.right].into_iter().enumerate() {
            let spin = if i == 0 {
                Quat::IDENTITY
            } else {
                Quat::from_rotation_y(std::f32::consts::PI)
            };
            let base = grip * Mat4::from_rotation_translation(spin, point);
            let moving = grip
                * Mat4::from_rotation_translation(spin, point + Vec3::Z * ((travel - 0.5) * 0.062));
            RUNNER.with(|mesh| mesh.draw(batch, base));
            CARRIER.with(|mesh| mesh.draw(batch, moving));
            if i == 0 {
                HANDLE.with(|mesh| mesh.draw(batch, moving));
            }
        }
    }
}

pub(crate) fn draw_brass(batch: &mut Batch, poses: impl Iterator<Item = Mat4>) {
    CASE.with(|m| m.loose(batch, poses))
}

thread_local! {
    static CASE:Model={
        let mut m=Form::default();
        let brass=Finish("polished brass",0xe2a04c,0.22,0.8,0.65);
        m.turn(brass, Vec3::ZERO, Vec3::Z, &[(-19.,4.),(-19.,4.7),(-14.,4.7),(-11.,6.1),(14.,6.25),(15.,5.),(16.,5.),(17.,6.25),(18.,6.25),(18.,0.)]);
        m.turn(DARK,Vec3::ZERO,Vec3::Z,&[(-19.,0.),(-19.,4.)]);
        m.collar(BRASS,Vec3::Z*18., Vec3::Z,2.7,0.6);
        m.finish()
    };

    static RUNNER:Model={
        let mut m=Form::default();
        m.fillet(DARK,vec3(-0.2,0.,0.),vec3(7.,20.,121.),2.,Quat::IDENTITY);
        for sign in [-1.,1.] {
            m.fillet(STEEL,vec3(-3.7,8.8*sign,0.),vec3(3.6,2.8,115.),0.9,Quat::IDENTITY);
            m.collar(EDGE,vec3(-3.8,0.,54.*sign),Vec3::X,2.65,1.);
        }
        m.finish()
    };
    static CARRIER:Model={
        let mut m=Form::default();
        m.fillet(EDGE,vec3(-4.3,0.,0.),vec3(3.,13.,39.),1.3,Quat::IDENTITY);
        for z in [-10.,-7.,-4.,-1.,2.,5.] {
            m.fillet(STEEL,vec3(-5.85,0.,z),vec3(0.7,11.,1.1),0.3,Quat::IDENTITY);
        }
        m.finish()
    };
    static HANDLE:Model={
        let mut m=Form::default();
        m.turn(STEEL,Vec3::ZERO,Vec3::NEG_X,
            &[(5.,2.),(6.,6.),(10.,4.),(19.,4.),(21.,6.5),(29.,6.2),(30.,5.4),(30.,0.)]);
        for x in 0..4 {
            m.collar(DARK,Vec3::NEG_X*(21.5+2.*x as f32),Vec3::X,6.6,0.9);
        }
        m.finish()
    };
}
