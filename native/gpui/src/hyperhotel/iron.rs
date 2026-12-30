//! Hammered brass ribs, unfurling shoots and whiplash scrolls. All eight
//! copies of the gate in a chart instance one swept, round-edged casting.
use super::{BRONZE, CEILING, GALLERY, HALF, HALL, PEARL, WOOD};
use crate::geometry::{Batch, Paint, mesh_id};
use dream_scenery::{Asset, Part, Vertex};
use glam::{Mat4, Vec2, Vec3, vec2};
use std::{
    f32::consts::{PI, TAU},
    rc::Rc,
};

pub(super) fn place(
    b: &mut Batch,
    poses: &[Mat4],
    vaults: &[Mat4],
    brass: u32,
    active: Option<(Mat4, Mat4)>,
) {
    thread_local! {
        static VAULT:(u64,Rc<Asset>)=(mesh_id(),Rc::new(vault()));
        static GATE:[(u64,Rc<Asset>);2]=casting().map(|part|(mesh_id(),Rc::new(part)));
    }
    VAULT.with(|(id, asset)| {
        b.mover_with(
            *id,
            asset.clone(),
            vaults.iter().copied(),
            [0xffffffu32 as f32, 0., 91., -1.],
        )
    });
    GATE.with(|parts| {
        for ((id, asset), pose) in parts.iter().zip([active.map(|p| p.0), active.map(|p| p.1)]) {
            b.mover_with(
                *id,
                asset.clone(),
                poses.iter().copied().chain(pose),
                [brass as f32, 0., 91., -1.],
            );
        }
    });
}

// Each sweep lies in an XY drawing plane. Its tangent fixes the normal of
// a six-sided section. Shared rings keep light travelling down each curve.
fn sweep(part: &mut Part, z: f32, r: f32, count: u32, curve: impl Fn(f32) -> Vec2) {
    for i in 0..=count {
        let t = i as f32 / count as f32;
        let c = curve(t).extend(z);
        let u = (curve(t + 0.001) - curve(t - 0.001))
            .perp()
            .normalize_or_zero()
            .extend(0.);
        let k = part.vertices.len() as u32;
        for j in 0..6 {
            let a = TAU * j as f32 / 6.;
            let n = u * a.cos() + Vec3::Z * a.sin();
            part.vertices.push(Vertex {
                position: (c + n * r).into(),
                normal: n.into(),
                uv: [t, a],
            });
            if i > 0 {
                let l = k + j;
                let h = k + (j + 1) % 6;
                part.indices.extend([l - 6, h - 6, l, h - 6, h, l]);
            }
        }
    }
}

fn casting() -> [Asset; 2] {
    let mut p = gilded();
    let mut shoe = p.clone();
    for (r, w, z) in [
        (0.90, 0.024, -0.049),
        (0.948, 0.012, -0.047),
        (0.998, 0.019, -0.059),
    ] {
        sweep(&mut p, z, w, 56, |t| {
            vec2(0., 2.58) + Vec2::from_angle(t * PI) * r
        });
    }
    for s in [-1., 1.] {
        let mirror = vec2(s, 1.);
        let mut stem = |points: [(f32, f32); 4], width: f32, z: f32| {
            let [a, b, c, d] = points.map(|(x, y)| vec2(x, y) * mirror);
            sweep(&mut p, z, width, 17, |t| {
                let h = 1. - t;
                a * h * h * h + b * (3. * h * h * t) + c * (3. * h * t * t) + d * t * t * t
            });
        };
        for (points, w, z) in [
            (
                [(0.01, 3.49), (0.33, 3.26), (0.15, 2.63), (0.89, 2.59)],
                0.021,
                -0.051,
            ),
            (
                [(0.27, 3.42), (0.63, 3.24), (0.35, 2.76), (0.88, 2.58)],
                0.012,
                -0.049,
            ),
            (
                [(0.89, 2.59), (0.88, 2.95), (0.50, 3.08), (0.44, 2.86)],
                0.017,
                -0.049,
            ),
            (
                [(0.44, 2.86), (0.39, 2.62), (0.71, 2.71), (0.59, 2.83)],
                0.016,
                -0.048,
            ),
            (
                [(0.59, 2.83), (0.54, 2.88), (0.48, 2.79), (0.56, 2.78)],
                0.012,
                -0.048,
            ),
            (
                [(0.81, 2.97), (0.62, 2.88), (0.76, 3.30), (0.31, 3.42)],
                0.012,
                -0.053,
            ),
            (
                [(0.34, 3.04), (0.52, 3.32), (0.04, 3.25), (0.26, 3.15)],
                0.012,
                -0.047,
            ),
            (
                [(1.111, 2.481), (1.101, 2.91), (0.977, 2.978), (0.913, 2.96)],
                0.012,
                -0.053,
            ),
            (
                [(1.126, 2.696), (1.27, 2.953), (1.433, 2.68), (1.285, 2.667)],
                0.012,
                -0.053,
            ),
            (
                [
                    (0.777, 3.036),
                    (0.594, 3.075),
                    (0.568, 2.969),
                    (0.563, 2.916),
                ],
                0.012,
                -0.05,
            ),
            // The shoulders of the arch reach into the two pilasters.
            (
                [(1.15, 0.4), (0.92, 1.31), (1.33, 2.31), (0.79, 3.21)],
                0.018,
                -0.047,
            ),
            (
                [(1.15, 0.4), (1.38, 1.21), (0.95, 2.63), (1.38, 3.23)],
                0.014,
                -0.047,
            ),
            (
                [(1.11, 1.89), (0.89, 1.68), (0.91, 1.09), (1.15, 0.8)],
                0.013,
                -0.047,
            ),
            (
                [(1.13, 1.96), (0.71, 2.43), (1.31, 2.53), (1.02, 2.24)],
                0.014,
                -0.048,
            ),
            (
                [(1.35, 3.06), (1.09, 3.48), (0.80, 3.42), (0.15, 3.59)],
                0.018,
                -0.043,
            ),
            (
                [(1.25, 3.2), (1.04, 3.71), (0.51, 3.53), (0.71, 3.34)],
                0.019,
                -0.044,
            ),
            (
                [(0.71, 3.34), (0.87, 3.2), (0.96, 3.46), (0.82, 3.43)],
                0.013,
                -0.044,
            ),
        ] {
            stem(points, w, z)
        }
        for i in 0..4 {
            let x = 0.11 + 0.214 * i as f32;
            for side in [-1., 1.] {
                stem(
                    [
                        (x, 2.19),
                        (x + 0.008 * side, 2.36),
                        (x + 0.171 * side, 2.41),
                        (x, 2.5),
                    ],
                    0.009,
                    -0.081,
                );
                // The matching bottom scrolls descend with the sill.
                sweep(&mut shoe, -0.081, 0.009, 17, |t| {
                    let h = 1. - t;
                    vec2(
                        x + 0.48 * side * h * t * t,
                        0.39 * h * h * h + 0.78 * h * h * t + 0.72 * h * t * t + 0.1 * t * t * t,
                    ) * mirror
                });
            }
        }
    }
    [p, shoe].map(|p| Asset {
        parts: vec![p],
        ..Default::default()
    })
}

pub(super) const RISE: f32 = 0.656;

// Barrel vault, room-side spandrel and nested mouldings share one ellipse.
// Its spring line is at the existing jumping clearance, even at the wall.
fn vault() -> Asset {
    let surface = |mat: Paint| Part {
        material: "gilt".into(),
        color: mat.0,
        roughness: mat.1[0],
        metal: mat.1[1],
        emission: mat.1[2],
        vertices: vec![],
        indices: vec![],
    };
    let mut arch = surface(WOOD);
    let mut plaster = surface(PEARL);
    let mut trim = surface(BRONZE);
    let shape = |t: f32| Vec2::from_angle(t * PI);
    let arc = |t: f32| shape(t) * vec2(HALL, RISE) + Vec2::Y * CEILING;
    for j in 0..=36 {
        let t = j as f32 / 36.;
        let q = arc(t);
        let a = q.extend(-0.012);
        let n = (-shape(t) / vec2(HALL, RISE)).normalize().extend(0.);
        for (part, b, normal) in [
            (&mut plaster, q.extend(HALF - GALLERY), n),
            (&mut arch, vec2(q.x, 4.54).extend(-0.012), -Vec3::Z),
        ] {
            let k = part.vertices.len() as u32;
            for (u, p) in [(0., a), (1., b)] {
                part.vertices.push(Vertex {
                    position: p.into(),
                    normal: normal.into(),
                    uv: [t, u],
                });
            }
            if j > 0 {
                part.indices.extend([k - 2, k - 1, k, k - 1, k + 1, k]);
            }
        }
    }
    sweep(&mut trim, -0.021, 0.036, 36, |t| arc(t) + 0.038 * shape(t));
    sweep(&mut trim, -0.029, 0.014, 36, |t| arc(t) + 0.127 * shape(t));
    sweep(&mut trim, HALF - GALLERY - 0.032, 0.026, 36, arc);
    Asset {
        parts: vec![arch, plaster, trim],
        ..Default::default()
    }
}
fn gilded() -> Part {
    Part {
        material: "gilt".into(),
        color: [1.; 4],
        roughness: 0.21,
        metal: 0.91,
        emission: 0.038,
        vertices: vec![],
        indices: vec![],
    }
}

// Turn the bezel and the paired scrolls as a single casting. The dial is
// at eye level and seen from as close as 35 cm inside the carriage.
pub(super) fn bezel(b: &mut Batch, drum: Mat4, brass: u32) {
    thread_local! {
        static FRAME:(u64,Rc<Asset>)={
            let mut p=gilded();
            for (r,z,width) in [(0.386,0.014,0.012),(0.36,0.033,0.007),(0.311,0.052,0.005),(0.049,0.076,0.005)] {
                sweep(&mut p,z,width,96,|t| Vec2::from_angle(TAU*t)*r);
            }
            for side in [-1.,1.] {
                let mirror=vec2(side,1.);
                for sign in [-1.,1.] {
                    let a=vec2(0.128,0.368*sign);
                    let b=vec2(0.308,0.409*sign);
                    let c=vec2(0.452,0.421*sign);
                    let d=vec2(0.468,0.295*sign);
                    sweep(&mut p,0.008,0.007,32,|t|{
                        let h=1.-t;
                        mirror*(a*h*h*h+b*(3.*h*h*t)+c*(3.*h*t*t)+d*t*t*t)
                    });
                    sweep(&mut p,0.008,0.006,36,|t|{
                        let theta= -TAU*1.16*t;
                        mirror*(vec2(0.399,sign*0.295)+vec2(theta.cos(),theta.sin()*sign)*(0.069-0.055*t))
                    });
                }
                sweep(&mut p,0.059,0.003,24,|t|{
                    mirror*(Vec2::from_angle(0.13-t*1.58)*0.26)
                });
            }
            (mesh_id(),Rc::new(Asset{parts:vec![p],..Default::default()}))
        };
    }
    FRAME.with(|(id, asset)| {
        b.mover_with(
            *id,
            asset.clone(),
            std::iter::once(drum),
            [brass as f32, 0., 91., -1.],
        )
    });
}
