//! The church tower over the old town: a clock stage, a belfry behind lit
//! louvres, an iron gallery and a ribbed copper spire with its lucarnes.
use super::house::{Kit, cover};
use super::*;

pub(super) fn build(kit: &mut Kit, f: &Field, plan: Vec2, h: f32, [roof, trim, stone]: [u32; 3]) {
    let pitch = 1.36;
    kit.part(
        Piece::Roof,
        Vec3::Y * (h + pitch * 0.5),
        vec3(plan.x + 0.57, pitch, plan.y + 0.53),
        roof,
    );
    let foot = h + 0.5;
    let clock = 4.3;
    let belfry = 3.2;
    let deck = foot + clock + belfry;
    let sides = [Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z];
    // A panel hung on one side of a square stage.
    let hung = |side: Vec3, half: f32, wide: f32, high: f32, y: f32| {
        let size = if side.x == 0. {
            vec3(wide, high, 0.06)
        } else {
            vec3(0.06, high, wide)
        };
        (side * half + Vec3::Y * y, size)
    };
    let dressed = 0.;
    for (y, wide, high, cover) in [
        (foot + clock * 0.5, 3.7, clock, dressed),
        (foot + clock - 0.22, 3.94, 0.3, cover::DENTILS),
        (foot + clock, 4.2, 0.17, dressed),
        (foot + clock + belfry * 0.5, 3.16, belfry, dressed),
        (deck - 0.24, 3.4, 0.3, cover::DENTILS),
        (deck, 4.05, 0.2, dressed),
    ] {
        let tint = if high > 1. { stone } else { trim };
        kit.covered(cover, Vec3::Y * y, vec3(wide, high, wide), tint);
    }
    // Clasping buttresses turn the corners of both stages.
    for x in [-1., 1.] {
        for z in [-1., 1.] {
            for (y, reach, wide, high) in [
                (foot + clock * 0.46, 1.8, 0.52, clock * 0.92),
                (foot + clock + belfry * 0.45, 1.53, 0.4, belfry * 0.9),
            ] {
                kit.part(
                    Piece::Cornice,
                    vec3(x * reach, y, z * reach),
                    vec3(wide, high, wide),
                    trim,
                );
            }
            // Pinnacles on the gallery corners.
            let p = vec3(x * 1.86, deck, z * 1.86);
            kit.part(
                Piece::Cornice,
                p + Vec3::Y * 0.52,
                vec3(0.26, 0.9, 0.26),
                trim,
            );
            kit.part(
                Piece::Spire,
                p + Vec3::Y * 1.32,
                vec3(0.18, 0.72, 0.18),
                0x47635a,
            )
            .course[0] = cover::COPPER_SPIRE;
        }
    }
    for side in sides {
        let (p, size) = hung(side, 1.87, 2.3, 2.3, foot + clock - 1.75);
        kit.covered(cover::CLOCK, p, size, f.spec.lights);
        let (p, size) = hung(side, 1.6, 1.5, 2.35, foot + clock + 1.42);
        kit.covered(cover::LOUVRES, p, size, stone);
        let (p, size) = hung(side, 1.86, 3.5, 0.9, deck + 0.55);
        kit.covered(
            cover::GRILLE,
            p,
            size * (Vec3::ONE - side.abs() * 0.6),
            0x26262b,
        );
    }
    // The broach: a flared skirt below the long needle.
    let rise = 8.6;
    for (y, radius, high) in [
        (deck + 0.75, 1.74, 1.3),
        (deck + 0.4 + rise * 0.5, 1.45, rise),
    ] {
        kit.part(
            Piece::Spire,
            Vec3::Y * y,
            vec3(radius, high, radius),
            0x47635a,
        )
        .course[0] = cover::COPPER_SPIRE;
    }
    for side in sides {
        // Lucarnes sit low on the cone, one to each point of the compass.
        let (p, size) = hung(side, 1.33, 0.62, 1.05, deck + 1.75);
        kit.covered(cover::LOUVRES, p, size, 0x7d8b97);
        kit.part(
            Piece::Cornice,
            p - side * 0.32,
            size + side.abs() * 0.58 - Vec3::Y * 0.02,
            0x5b6a72,
        );
        kit.part(
            Piece::Roof,
            p - side * 0.28 + Vec3::Y * 0.72,
            vec3(0.82, 0.46, 0.82),
            0x47635a,
        );
    }
    let tip = deck + 0.4 + rise;
    let gilt = 0xb98a4e;
    kit.part(Piece::Post, Vec3::Y * tip, vec3(0.42, 0.34, 0.42), gilt);
    kit.part(
        Piece::Spire,
        Vec3::Y * (tip + 0.95),
        vec3(0.07, 1.7, 0.07),
        gilt,
    );
    kit.part(
        Piece::Iron,
        Vec3::Y * (tip + 1.12),
        vec3(0.72, 0.045, 0.045),
        gilt,
    );
    kit.part(
        Piece::Light,
        Vec3::Y * (tip + 1.86),
        Vec3::splat(0.13),
        f.spec.lights,
    );
}
