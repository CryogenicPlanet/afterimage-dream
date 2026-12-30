// A place setting starts inside a combined table mesh. After a blast its
// socket still identifies the piece, even when the draw order changes.
use super::Support;
use crate::{
    dynamics::facets::Facets,
    game::Game,
    geometry::{Shape, transform},
    hotel::{SurfaceHit, service::Socket},
};
use dream_scenery::{TablePart, table_items};
use glam::{Mat3, Mat4, Vec3};

#[derive(Clone, Debug)]
pub(super) struct Setting {
    table: Support,
    socket: Socket,
    upper: bool,
    part: TablePart,
    local: Vec3,
    normal: Vec3,
    mounted: Option<(u32, Mat4)>,
}

// A tipped candle loses its flame and a tilted glass spills its wine. The
// opaque body still has the same faces. A broken bowl becomes a distinct stem.
fn body(part: TablePart) -> TablePart {
    match part {
        TablePart::Glass(_) => TablePart::Glass(false),
        TablePart::Candle(i, _) => TablePart::Candle(i, false),
        _ => part,
    }
}

impl Setting {
    pub(super) fn capture(g: &Game, hit: SurfaceHit) -> Option<(Self, bool)> {
        let (shape, slot) = hit.draw;
        let (owner, socket, upper) = g.hotel.service.socket(hit.draw)?;
        let (table, _) = Support::capture(g, owner)?;
        let frame = g.hotel.room.opaque[&shape][slot].transform;
        let point = frame.inverse().transform_point3(hit.point);
        let n = (Mat3::from_mat4(frame).transpose() * hit.normal).try_normalize()?;
        let (socket, part, local, normal, mounted) = match shape {
            Shape::Setting(part, _) => (socket, part, point, n, None),
            Shape::Recipe("table", seed, ..) => {
                // A napkin, plate and cloth can share a position on the table.
                // Match the actual triangle before the first blast separates them.
                table_items(seed)
                    .into_iter()
                    .enumerate()
                    .find_map(|(i, item)| {
                        if point.distance_squared(item.at) > 0.25 * 0.25 {
                            return None;
                        }
                        let pose = transform(item.at, Vec3::splat(item.scale), item.rotation);
                        let p = pose.inverse().transform_point3(point);
                        let normal = item.rotation.inverse() * n;
                        let asset = item.part.asset();
                        let delta = 0.0002 / item.scale;
                        Facets::new(&asset).cast(
                            &asset,
                            [p + normal * delta, -normal],
                            2. * delta,
                            0.,
                            true,
                            |v| v,
                        )?;
                        Some((Socket::item(i), item.part, p, normal, Some((seed, pose))))
                    })?
            }
            _ => return None,
        };
        let feeds = matches!(part, TablePart::Linen(_) | TablePart::Bloom(_));
        Some((
            Self {
                table,
                socket,
                upper,
                part: body(part),
                local,
                normal,
                mounted,
            },
            feeds,
        ))
    }

    pub(super) fn locate(&mut self, g: &Game) -> Option<(Vec3, Vec3)> {
        let owner = self.table.owner(g)?;
        let (shape, slot) = g
            .hotel
            .service
            .setting_draw(owner, self.socket, self.upper)?;
        let mut frame = g.hotel.room.opaque[&shape][slot].transform;
        match shape {
            Shape::Setting(p, _) if body(p) == self.part => {}
            Shape::Recipe("table", seed, ..) => {
                if self.mounted.is_none_or(|(s, _)| s != seed) {
                    let item = *table_items(seed).get(self.socket.index()?)?;
                    if body(item.part) != self.part {
                        return None;
                    }
                    self.mounted = Some((
                        seed,
                        transform(item.at, Vec3::splat(item.scale), item.rotation),
                    ));
                }
                frame *= self.mounted?.1;
            }
            _ => return None,
        }
        Some((
            frame.transform_point3(self.local),
            (Mat3::from_mat4(frame).inverse().transpose() * self.normal).try_normalize()?,
        ))
    }
}
