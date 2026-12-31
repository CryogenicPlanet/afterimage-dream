//! A family of four-seat luxury cars (GT coupe, executive saloon, sport tourer).
//! One continuous C2 hull feeds every stamped panel so highlights flow without
//! facets while rolled hems form deep recessed panel gaps over a dark inner tub.
use crate::Vertex;
use crate::model::*;

const RUBBER: Finish = surface("tyre", 0x17171b, 78, 0);
const SEAL: Finish = surface("tyre", 0x131317, 84, 0);
const TRIM: Finish = surface("graphite", 0x16171c, 28, 36);
const MATTE: Finish = surface("graphite", 0x1c1d22, 74, 5);
const GAP: Finish = surface("shadow", 0x060608, 90, 0);
const CHROME: Finish = surface("steel", 0xe2e8ee, 14, 92);
const ALLOY: Finish = surface("steel", 0xb8c0c8, 22, 86);
const ROTOR: Finish = surface("steel", 0x7c7d82, 34, 82);
const GLASS: Finish = surface("auto glass", 0x081014, 6, 15).alpha(56);
const LENS: Finish = surface("auto glass", 0xe8f0f4, 4, 15).alpha(16);
const TAIL_LENS: Finish = surface("auto glass", 0x5c060c, 4, 15).alpha(34);
const DAY: Finish = surface("headlamp", 0xfff3dd, 12, 10).lit(22);
const STOP: Finish = surface("headlamp", 0xff1618, 16, 10).lit(18);
const MARKER: Finish = surface("headlamp", 0xff821c, 18, 6).lit(9);
const GAUGE: Finish = surface("headlamp", 0xffd28a, 24, 5).lit(7);
const PLATE_BG: Finish = surface("ivory", 0xf2e9d2, 34, 4);
const PLATE_BLUE: Finish = surface("graphite", 0x16326e, 34, 8);
const CREST_GOLD: Finish = surface("gilt", 0xd8a854, 18, 88);
const CAR_SHADOW: Finish = surface("car shadow", 0x040406, 95, 0).alpha(99);

const ZMAX: f32 = 2.22;
const HALF_W: f32 = 0.918;
const TIRE_R: f32 = 0.346;
const RIM_R: f32 = 0.242;
const CUT: f32 = 0.396;
const WHEEL_OUT: f32 = 0.922;
const WHEEL_IN: f32 = 0.684;

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

/// Emit a parametric patch with explicit smooth normals and CCW winding
/// (+u cross +v aligns with the returned outward normal).
fn surf(
    m: &mut Model,
    finish: Finish,
    nu: usize,
    nv: usize,
    wrap_u: bool,
    eval: impl Fn(f32, f32) -> (V, V, [f32; 2]),
) {
    let nu = if m.distant && nu > 6 {
        (nu / 2).max(6)
    } else {
        nu
    };
    let nv = if m.distant && nv > 4 {
        (nv / 2).max(4)
    } else {
        nv
    };
    let pitch = nu + 1;
    let mut verts = Vec::with_capacity((nu + 1) * (nv + 1));
    let mut indices = Vec::with_capacity(nu * nv * 6);
    for iy in 0..=nv {
        let fv = iy as f32 / nv as f32;
        for ix in 0..=nu {
            let fu = if wrap_u && ix == nu {
                1.
            } else {
                ix as f32 / nu as f32
            };
            let (p, n, uv) = eval(fu, fv);
            verts.push(Vertex {
                position: p.into(),
                normal: n.try_normalize().unwrap_or(V::Y).into(),
                uv,
            });
            if ix < nu && iy < nv {
                let i = (ix + iy * pitch) as u32;
                let j = i + pitch as u32;
                indices.extend_from_slice(&[i, i + 1, j, j, i + 1, j + 1]);
            }
        }
    }
    m.append(finish, &verts, &indices);
}

struct Car {
    seed: u32,
    coat: Finish,
    hide: Finish,
    caliper: Finish,
    style: usize,
    axle: f32,
    sill: f32,
    roof: f32,
    tail: f32,
    back: f32,
    wind: f32,
    cowl_z: f32,
}

impl Car {
    fn new(seed: u32, f: Form) -> Self {
        let style = (seed % 3) as usize;
        let coat = surface(
            "enamel",
            [
                0x711f31, 0x274362, 0xe7d8bf, 0x1d4a41, 0x3b3944, 0xac714a, 0x8f9ca8, 0x2e3345,
            ][seed as usize % 8],
            4,
            0,
        );
        let hide = surface("leather", [0x4c3029, 0x292529, 0x674736][style], 52, 0);
        let caliper = surface("caliper", [0x9e1a18, 0xb88628, 0x2b2f38][style], 26, 48);
        Self {
            seed,
            coat,
            hide,
            caliper,
            style,
            axle: [1.335, 1.372, 1.395][style],
            sill: [0.878, 0.916, 0.955][style],
            roof: f.height + [-0.093, 0.011, 0.096][style],
            tail: [1.74, 1.48, 1.96][style],
            back: [0.68, 0.90, 1.54][style],
            wind: [0.27, 0.35, 0.41][style],
            cowl_z: [1.02, 1.04, 1.05][style],
        }
    }

    /// Plan-view superellipse perimeter at angle `phi` (0 = +Z nose, +PI/2 = +X right flank).
    /// Returns `(x, z, outward_normal_x, outward_normal_z)`.
    fn plan(&self, phi: f32) -> (f32, f32, f32, f32) {
        let (sn, cs) = phi.sin_cos();
        let p = mix(4.6, 4.15, smoothstep(-0.25, 0.25, cs));
        let ax = sn.abs().max(1e-6);
        let az = cs.abs().max(1e-6);
        let r = (ax.powf(p) + az.powf(p)).powf(-1. / p);
        let mut x = sn * r * HALF_W;
        let z = cs * r * ZMAX;
        let side_w = sn.abs().powf(1.8);
        let front_haunch = 0.036 * (-((z - self.axle) * 2.15).powi(2)).exp();
        let rear_haunch = 0.052 * (-((z + self.axle) * 1.92).powi(2)).exp();
        let waist = -0.015 * (-(z * 1.25).powi(2)).exp();
        x += sn.signum() * (front_haunch + rear_haunch + waist) * side_w;
        // Outward normal of the superellipse plan curve.
        let nx = sn.signum() * ax.powf(p - 1.) / HALF_W;
        let nz = cs.signum() * az.powf(p - 1.) / ZMAX;
        let inv = (nx * nx + nz * nz).sqrt().max(1e-6).recip();
        (x, z, nx * inv, nz * inv)
    }

    fn y_base(&self, phi: f32) -> f32 {
        let cs = phi.cos();
        let front = smoothstep(0.45, 0.85, cs);
        let rear = smoothstep(0.45, 0.85, -cs);
        0.155 - 0.012 * front + 0.032 * rear
    }

    /// Beltline / shoulder height around the perimeter `phi`.
    fn y_shoulder(&self, phi: f32) -> f32 {
        let (_, z, _, _) = self.plan(phi);
        let nose = smoothstep(0.55, ZMAX, z);
        let rear_hip = (-((z + 1.15) * 1.42).powi(2)).exp();
        let tail_drop = smoothstep(1.55, ZMAX, -z);
        let nose_drop = [0.200, 0.220, 0.225][self.style];
        let rear_lift = [0.0, 0.012, 0.032][self.style];
        self.sill - 0.014 * z - nose_drop * nose.powf(1.52) + 0.038 * rear_hip
            - (0.042 - rear_lift) * tail_drop.powf(1.4)
    }

    /// Circular wheel arch height along the flanks; 0 outside wheel spans.
    fn arch_y(&self, phi: f32) -> f32 {
        let (x, z, _, _) = self.plan(phi);
        if x.abs() < 0.72 {
            return 0.;
        }
        let d = (z.abs() - self.axle).abs();
        if d >= CUT {
            0.
        } else {
            TIRE_R + (CUT * CUT - d * d).max(0.).sqrt()
        }
    }

    /// Unified Class-A C2 lower-body surface for `phi in [0, TAU)` and `h in [0, 1]`.
    /// Completely independent of wheel-arch cutouts so normals stay kink-free.
    fn hull_pt(&self, phi: f32, h: f32) -> V {
        let (px, pz, nx, nz) = self.plan(phi);
        let y0 = self.y_base(phi);
        let y1 = self.y_shoulder(phi);
        let side = phi.sin().abs().powf(1.6);
        let mid_door = (1. - smoothstep(0.65, 1.15, (pz.abs() - 0.08).abs())).max(0.);
        let near_wheel = (-((pz.abs() - self.axle) * 2.5).powi(2)).exp();

        let tuck = -0.066 * (1. - h).powi(3) * (0.65 + 0.35 * side);
        let belly = 0.028 * (h * PI).sin();
        let door_cove =
            -0.018 * (-((h - 0.34) * 5.0).powi(2)).exp() * side * mid_door * (1. - near_wheel);
        let belt_ridge = 0.016 * (-((h - 0.76) * 6.2).powi(2)).exp() * side;
        let roll_t = smoothstep(0.73, 1.0, h);
        let roll_in = -0.070 * roll_t.powf(2.1);
        let outset = tuck + belly + door_cove + belt_ridge + roll_in;

        // Slight nose wedge taper and rear overhang tumblehome.
        let y = mix(y0, y1, h) + 0.018 * roll_t * (1. - 0.25 * roll_t);
        v(px + nx * outset, y, pz + nz * outset)
    }

    /// Exact analytical outward normal of `hull_pt(phi, h)`.
    fn hull_norm(&self, phi: f32, h: f32) -> V {
        let ep = 1.2e-3;
        let eh = 1.2e-3;
        let dp = self.hull_pt(phi + ep, h) - self.hull_pt(phi - ep, h);
        let dh = self.hull_pt(phi, (h + eh).min(1.)) - self.hull_pt(phi, (h - eh).max(0.));
        dp.cross(dh).try_normalize().unwrap_or(V::Y)
    }

    /// Top deck / bonnet / boot surface for `u in [-1, 1]` across width, `z` along car.
    /// Meets `hull_pt(phi, 1.0)` cleanly and flush around the entire perimeter (sides, nose & tail).
    fn deck_pt(&self, z: f32, u: f32) -> V {
        let zc = z.clamp(-ZMAX + 0.001, ZMAX - 0.001);
        // Query positive side (+1) so edge.x >= 0 and edge.z matches the exact
        // rolled-in perimeter of hull_pt(phi, 1.0) on both left and right halves.
        let phi_edge = self.phi_for_z(1., zc);
        let edge = self.hull_pt(phi_edge, 1.0);
        let ua = u.abs();
        let end_fade = 1. - smoothstep(ZMAX - 0.34, ZMAX - 0.004, zc.abs());
        let nose = smoothstep(0.65, ZMAX, zc);
        let dome = (0.046 - 0.012 * nose) * (1. - ua * ua) * end_fade;
        // Subtle twin bonnet power-dome contours (wide and smooth so zero faceting).
        let power_ridge = 0.011
            * smoothstep(0.85, 1.25, zc)
            * (1. - smoothstep(1.85, ZMAX - 0.08, zc))
            * (-((ua - 0.44) * 5.2).powi(2)).exp();
        let fender_swell =
            0.015 * (-((ua - 0.84) * 6.5).powi(2)).exp() * (1. - 0.5 * nose) * end_fade;
        v(
            edge.x * u,
            edge.y + dome + power_ridge + fender_swell,
            edge.z,
        )
    }

    fn deck_norm(&self, z: f32, u: f32) -> V {
        let ez = 2.5e-3;
        let eu = 2.5e-3;
        let zc = z.clamp(-ZMAX + 0.006, ZMAX - 0.006);
        let du = self.deck_pt(zc, (u + eu).min(1.)) - self.deck_pt(zc, (u - eu).max(-1.));
        let dz = self.deck_pt((zc - ez).max(-ZMAX + 0.002), u)
            - self.deck_pt((zc + ez).min(ZMAX - 0.002), u);
        du.cross(dz).try_normalize().unwrap_or(V::Y)
    }

    /// Invert `plan(phi).z == z` for `side = +1` (phi in 0..PI) or `side = -1` (phi in PI..TAU).
    fn phi_for_z(&self, side: f32, target_z: f32) -> f32 {
        let mut lo = 0.0_f32;
        let mut hi = PI;
        for _ in 0..16 {
            let mid = 0.5 * (lo + hi);
            let (_, z, _, _) = self.plan(mid);
            if z > target_z {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        let phi = 0.5 * (lo + hi);
        if side >= 0. { phi } else { TAU - phi }
    }

    /// Smooth cavity recess on the front & rear bumpers so grilles, intakes,
    /// headlamps and tail lamps sit deep inside watertight housings behind flush lenses.
    fn fascia_recess(&self, phi: f32, h: f32) -> f32 {
        let mut d = 0.0_f32;
        // Front nose openings (phi near 0)
        let pf = phi.sin().atan2(phi.cos()).abs();
        if phi.cos() > 0.35 {
            // Upper radiator grille
            let g_span = 0.252 * (1. - 0.15 * (1. - ((h - 0.24) / 0.50).clamp(0., 1.)).powi(2));
            let grille = (1. - smoothstep(g_span - 0.022, g_span + 0.008, pf))
                * smoothstep(0.22, 0.26, h)
                * (1. - smoothstep(0.72, 0.76, h));
            d = d.max(grille * 0.056);
            // Lower central air dam
            let air_dam = (1. - smoothstep(0.45, 0.49, pf))
                * smoothstep(0.04, 0.07, h)
                * (1. - smoothstep(0.17, 0.20, h));
            d = d.max(air_dam * 0.036);
            // Corner brake-cooling ducts & fog lamps
            let corner_duct = smoothstep(0.30, 0.33, pf)
                * (1. - smoothstep(0.52, 0.55, pf))
                * smoothstep(0.16, 0.20, h)
                * (1. - smoothstep(0.34, 0.38, h));
            d = d.max(corner_duct * 0.034);
            // Swept headlamp pockets
            let u_hl = ((pf - 0.285) / 0.300).clamp(0., 1.);
            let hl_bot = 0.555 + 0.075 * u_hl;
            let hl_top = 0.775 + 0.035 * u_hl;
            let headlamp = smoothstep(0.275, 0.305, pf)
                * (1. - smoothstep(0.565, 0.595, pf))
                * smoothstep(hl_bot - 0.015, hl_bot + 0.025, h)
                * (1. - smoothstep(hl_top - 0.025, hl_top + 0.015, h));
            d = d.max(headlamp * 0.056);
        }
        // Rear fascia openings (phi near PI)
        if phi.cos() < -0.35 {
            let pr = (phi - PI).sin().atan2((phi - PI).cos()).abs();
            let u_tl = ((pr - 0.20) / 0.36).clamp(0., 1.);
            let tl_bot = 0.60 + 0.04 * u_tl;
            let tl_top = 0.77 + 0.02 * u_tl;
            let taillamp = smoothstep(0.19, 0.22, pr)
                * (1. - smoothstep(0.54, 0.57, pr))
                * smoothstep(tl_bot - 0.015, tl_bot + 0.025, h)
                * (1. - smoothstep(tl_top - 0.025, tl_top + 0.015, h));
            d = d.max(taillamp * 0.046);
            // Lower rear diffuser cutout
            let diff = (1. - smoothstep(0.44, 0.48, pr)) * (1. - smoothstep(0.19, 0.23, h));
            d = d.max(diff * 0.026);
        }
        d
    }

    /// Emit one hull panel spanning `[phi_a, phi_b]` and `[h_lo, h_hi]` (clipped to wheel arches),
    /// with optional rolled 6mm beveled hems at its seam edges for genuine 3D panel-gap depth.
    #[allow(clippy::too_many_arguments)]
    fn hull_panel(
        &self,
        m: &mut Model,
        phi_a: f32,
        phi_b: f32,
        h_lo: f32,
        h_hi: f32,
        nu: usize,
        nv: usize,
        hem_a: bool,
        hem_b: bool,
        hem_bot: bool,
    ) {
        let nu = if m.distant { (nu / 2).max(4) } else { nu };
        let nv = if m.distant { (nv / 2).max(3) } else { nv };
        let mut phis: Vec<(f32, f32, f32)> = Vec::with_capacity(nu + 5);
        let d_gap = 0.0017; // ~3.4mm physical shutline gap between stamped panels
        let d_bevel = 0.0036;
        let pa = if hem_a { phi_a + d_gap } else { phi_a };
        let pb = if hem_b { phi_b - d_gap } else { phi_b };
        if pb <= pa + 0.002 {
            return;
        }
        if hem_a && !m.distant {
            phis.push((pa, -0.0052, -0.28));
            phis.push((pa + d_bevel * 0.45, -0.0015, -0.14));
        }
        for i in 0..=nu {
            let t = i as f32 / nu as f32;
            let p = mix(
                if hem_a && !m.distant {
                    pa + d_bevel
                } else {
                    pa
                },
                if hem_b && !m.distant {
                    pb - d_bevel
                } else {
                    pb
                },
                t,
            );
            phis.push((p, 0., 0.));
        }
        if hem_b && !m.distant {
            phis.push((pb - d_bevel * 0.45, -0.0015, 0.14));
            phis.push((pb, -0.0052, 0.28));
        }

        let mut hs: Vec<(f32, f32, f32)> = Vec::with_capacity(nv + 3);
        let h_start = if hem_bot { h_lo + 0.003 } else { h_lo };
        if hem_bot && !m.distant {
            hs.push((h_start, -0.0050, -0.28));
            hs.push((h_start + 0.006, -0.0014, -0.12));
        }
        for j in 0..=nv {
            let t = j as f32 / nv as f32;
            let hj = mix(
                if hem_bot && !m.distant {
                    h_start + 0.016
                } else {
                    h_start
                },
                h_hi,
                t,
            );
            hs.push((hj, 0., 0.));
        }

        let cols = phis.len() - 1;
        let rows = hs.len() - 1;
        let pitch = cols + 1;
        let mut verts = Vec::with_capacity((cols + 1) * (rows + 1));
        let mut indices = Vec::with_capacity(cols * rows * 6);

        for (iy, &(hf, depth_y, tilt_y)) in hs.iter().enumerate() {
            for (ix, &(phi, depth_x, tilt_x)) in phis.iter().enumerate() {
                let y0 = self.y_base(phi);
                let y1 = self.y_shoulder(phi);
                let ay = self.arch_y(phi);
                let h_arch = if ay > y0 {
                    ((ay - y0) / (y1 - y0).max(0.1)).clamp(0., 0.88)
                } else {
                    0.
                };
                let h = mix(
                    h_arch.max(h_lo),
                    h_hi,
                    (hf - h_lo) / (h_hi - h_lo).max(1e-4),
                );
                let mut p = self.hull_pt(phi, h);
                let mut n = self.hull_norm(phi, h);
                let cavity = self.fascia_recess(phi, h);
                if cavity > 0. {
                    p -= n * cavity;
                }
                let inset = depth_x.min(depth_y);
                if inset < 0. {
                    p += n * inset;
                    if tilt_x != 0. {
                        let t_phi = (self.hull_pt(phi + 0.002, h) - self.hull_pt(phi - 0.002, h))
                            .try_normalize()
                            .unwrap_or(V::Z);
                        n = (n + t_phi * tilt_x).try_normalize().unwrap_or(n);
                    }
                    if tilt_y != 0. {
                        let t_y = (self.hull_pt(phi, (h + 0.003).min(1.))
                            - self.hull_pt(phi, (h - 0.003).max(0.)))
                        .try_normalize()
                        .unwrap_or(V::Y);
                        n = (n + t_y * tilt_y).try_normalize().unwrap_or(n);
                    }
                }
                verts.push(Vertex {
                    position: p.into(),
                    normal: n.into(),
                    uv: [ix as f32 / cols as f32, iy as f32 / rows as f32],
                });
                if ix < cols && iy < rows {
                    let i = (ix + iy * pitch) as u32;
                    let j = i + pitch as u32;
                    indices.extend_from_slice(&[i, i + 1, j, j, i + 1, j + 1]);
                }
            }
        }
        m.append(self.coat, &verts, &indices);
    }

    /// Emit a top deck panel (bonnet, boot lid, or fender shoulder strip) with rolled hems.
    #[allow(clippy::too_many_arguments)]
    fn deck_panel(
        &self,
        m: &mut Model,
        z_lo: f32,
        z_hi: f32,
        u_lo: f32,
        u_hi: f32,
        nu: usize,
        nv: usize,
        hem_u_lo: bool,
        hem_u_hi: bool,
        hem_z_lo: bool,
        hem_z_hi: bool,
    ) {
        let nu = if m.distant { (nu / 2).max(4) } else { nu };
        let nv = if m.distant { (nv / 2).max(3) } else { nv };
        let mut us: Vec<(f32, f32, f32)> = Vec::with_capacity(nu + 5);
        let ug = 0.0024;
        let ub = 0.0065;
        let ua = if hem_u_lo { u_lo + ug } else { u_lo };
        let uc = if hem_u_hi { u_hi - ug } else { u_hi };
        if hem_u_lo && !m.distant {
            us.push((ua, -0.0052, -0.28));
            us.push((ua + ub * 0.45, -0.0015, -0.14));
        }
        for i in 0..=nu {
            let t = i as f32 / nu as f32;
            us.push((
                mix(
                    if hem_u_lo && !m.distant { ua + ub } else { ua },
                    if hem_u_hi && !m.distant { uc - ub } else { uc },
                    t,
                ),
                0.,
                0.,
            ));
        }
        if hem_u_hi && !m.distant {
            us.push((uc - ub * 0.45, -0.0015, 0.14));
            us.push((uc, -0.0052, 0.28));
        }

        let mut zs: Vec<(f32, f32, f32)> = Vec::with_capacity(nv + 5);
        let zg = 0.0022;
        let zb = 0.0065;
        let za = if hem_z_hi { z_hi - zg } else { z_hi };
        let zc = if hem_z_lo { z_lo + zg } else { z_lo };
        if hem_z_hi && !m.distant {
            zs.push((za, -0.0052, 0.28));
            zs.push((za - zb * 0.45, -0.0015, 0.14));
        }
        for j in 0..=nv {
            let t = j as f32 / nv as f32;
            zs.push((
                mix(
                    if hem_z_hi && !m.distant { za - zb } else { za },
                    if hem_z_lo && !m.distant { zc + zb } else { zc },
                    t,
                ),
                0.,
                0.,
            ));
        }
        if hem_z_lo && !m.distant {
            zs.push((zc + zb * 0.45, -0.0015, -0.14));
            zs.push((zc, -0.0052, -0.28));
        }

        let cols = us.len() - 1;
        let rows = zs.len() - 1;
        let pitch = cols + 1;
        let mut verts = Vec::with_capacity((cols + 1) * (rows + 1));
        let mut indices = Vec::with_capacity(cols * rows * 6);
        for (iy, &(z, dz_in, tz)) in zs.iter().enumerate() {
            for (ix, &(u, du_in, tu)) in us.iter().enumerate() {
                let mut p = self.deck_pt(z, u);
                let mut n = self.deck_norm(z, u);
                let inset = du_in.min(dz_in);
                if inset < 0. {
                    p += n * inset;
                    if tu != 0. {
                        n = (n + V::X * tu).try_normalize().unwrap_or(n);
                    }
                    if tz != 0. {
                        n = (n + V::Z * tz).try_normalize().unwrap_or(n);
                    }
                }
                verts.push(Vertex {
                    position: p.into(),
                    normal: n.into(),
                    uv: [ix as f32 / cols as f32, iy as f32 / rows as f32],
                });
                if ix < cols && iy < rows {
                    let i = (ix + iy * pitch) as u32;
                    let j = i + pitch as u32;
                    indices.extend_from_slice(&[i, i + 1, j, j, i + 1, j + 1]);
                }
            }
        }
        m.append(self.coat, &verts, &indices);
    }

    fn shell(&self, m: &mut Model) {
        // Dark recessed inner body tub beneath all panel gaps so seams show true pitch-black depth.
        surf(m, GAP, 48, 8, true, |u, t| {
            let phi = u * TAU;
            let y0 = self.y_base(phi);
            let y1 = self.y_shoulder(phi);
            let ay = self.arch_y(phi);
            let h_arch = if ay > y0 {
                ((ay - y0) / (y1 - y0).max(0.1)).clamp(0., 0.88)
            } else {
                0.
            };
            let h = mix(h_arch, 0.99, t);
            let n = self.hull_norm(phi, h);
            (self.hull_pt(phi, h) - n * 0.015, n, [u, t])
        });
        // Dark backing beneath bonnet & boot shutlines.
        for (zlo, zhi) in [(self.cowl_z, ZMAX - 0.04), (-ZMAX + 0.04, -self.tail)] {
            surf(m, GAP, 20, 12, false, |u, t| {
                let z = mix(zhi, zlo, t);
                let ux = u * 2. - 1.;
                let n = self.deck_norm(z, ux);
                (self.deck_pt(z, ux) - n * 0.014, n, [u, t])
            });
        }

        // Solid dark underbody floorpan and lower chassis shield.
        m.block(GAP, v(0., 0.162, 0.), v(1.50, 0.042, 4.10), 0.025);
        // Dark cabin floorpan and rear parcel shelf inside the greenhouse.
        m.block(MATTE, v(0., 0.31, -0.10), v(1.54, 0.04, 2.35), 0.015);
        m.block(
            MATTE,
            v(0., self.sill - 0.04, -self.tail + 0.28),
            v(1.48, 0.06, 0.62),
            0.02,
        );

        // --- Stamped perimeter panels with real 3D recessed panel gaps ---
        // Key seam angles on the right side (0 = nose, PI = tail); left side mirrors via TAU - phi.
        let phi_fbumper = self.phi_for_z(1., self.axle + CUT + 0.06); // front bumper-to-fender
        let phi_door_f = self.phi_for_z(1., 0.84); // front door shutline
        let phi_door_m = self.phi_for_z(1., -0.12); // B-pillar rear door cut (4-door)
        let phi_door_r = self.phi_for_z(1., if self.style == 0 { -0.66 } else { -0.96 });
        let phi_rbumper = self.phi_for_z(1., -(self.axle + CUT + 0.06)); // rear bumper-to-quarter

        // 1. Front bumper wrap (-phi_fbumper .. +phi_fbumper)
        self.hull_panel(
            m,
            -phi_fbumper,
            phi_fbumper,
            0.,
            1.,
            56,
            22,
            true,
            true,
            false,
        );
        // 2. Rear bumper wrap (phi_rbumper .. TAU - phi_rbumper)
        self.hull_panel(
            m,
            phi_rbumper,
            TAU - phi_rbumper,
            0.,
            1.,
            52,
            20,
            true,
            true,
            false,
        );

        // 3. Left & right fenders, doors, rocker sills, and rear quarters!
        for s in [-1., 1.] {
            let mut seg = |a: f32,
                           b: f32,
                           h_lo: f32,
                           h_hi: f32,
                           nu: usize,
                           nv: usize,
                           ha: bool,
                           hb: bool,
                           hbot: bool| {
                if s > 0. {
                    self.hull_panel(m, a, b, h_lo, h_hi, nu, nv, ha, hb, hbot);
                } else {
                    self.hull_panel(m, TAU - b, TAU - a, h_lo, h_hi, nu, nv, hb, ha, hbot);
                }
            };
            // Front fender (spans front wheel arch cleanly)
            seg(phi_fbumper, phi_door_f, 0., 1., 34, 14, true, true, false);
            // Continuous lower rocker sill beneath the doors
            seg(phi_door_f, phi_door_r, 0., 0.135, 22, 4, true, true, false);
            // Door panels (above rocker sill seam!)
            if self.style == 0 {
                // GT Coupe: one long sculpted door per side
                seg(phi_door_f, phi_door_r, 0.135, 1., 28, 14, true, true, true);
            } else {
                // Saloon / Sport Tourer: front + rear doors with crisp B-pillar gap
                seg(phi_door_f, phi_door_m, 0.135, 1., 18, 14, true, true, true);
                seg(phi_door_m, phi_door_r, 0.135, 1., 16, 14, true, true, true);
            }
            // Rear quarter panel (spans rear wheel arch cleanly)
            seg(phi_door_r, phi_rbumper, 0., 1., 34, 14, true, true, false);

            // Recessed door handles on each door
            if self.style == 0 {
                self.door_handle(m, s, -0.46, 0.77);
            } else {
                self.door_handle(m, s, 0.06, 0.77);
                self.door_handle(m, s, -0.78, 0.77);
            }

            // Sleek chrome & dark rocker sill skirt moulding between the wheel arches
            let phi_sill_a = self.phi_for_z(1., self.axle - CUT - 0.04);
            let phi_sill_b = self.phi_for_z(1., -(self.axle - CUT - 0.04));
            surf(m, TRIM, 24, 3, false, |u, t| {
                let phi = if s > 0. {
                    mix(phi_sill_a, phi_sill_b, u)
                } else {
                    mix(TAU - phi_sill_b, TAU - phi_sill_a, u)
                };
                let h = 0.01 + 0.055 * t;
                let n = self.hull_norm(phi, h);
                (
                    self.hull_pt(phi, h) + n * (0.005 + 0.006 * (t * PI).sin()),
                    n,
                    [u, t],
                )
            });
            surf(m, CHROME, 24, 2, false, |u, t| {
                let phi = if s > 0. {
                    mix(phi_sill_a, phi_sill_b, u)
                } else {
                    mix(TAU - phi_sill_b, TAU - phi_sill_a, u)
                };
                let h = 0.088 + 0.018 * t;
                let n = self.hull_norm(phi, h);
                (
                    self.hull_pt(phi, h) + n * (0.004 + 0.004 * (t * PI).sin()),
                    n,
                    [u, t],
                )
            });

            // Wheel arches, fender flares, deep dark wheel wells, and full wheels!
            for &az in &[-self.axle, self.axle] {
                self.wheel_arch(m, s, az);
                self.wheel(m, s, az);
            }
        }

        // Fuel filler door recessed seam on right rear quarter panel (+X side)
        if !m.distant {
            let pf = self.phi_for_z(1., -self.axle - 0.24);
            let hf = 0.78;
            let fc = self.hull_pt(pf, hf);
            let fn_ = self.hull_norm(pf, hf);
            let ft = (self.hull_pt(pf + 0.005, hf) - self.hull_pt(pf - 0.005, hf))
                .try_normalize()
                .unwrap_or(-V::Z);
            let fu = fn_.cross(ft).try_normalize().unwrap_or(V::Y);
            m.tube(GAP, 5, 24, |t| {
                let a = t * TAU;
                let p = fc + ft * (0.068 * a.cos()) + fu * (0.056 * a.sin()) + fn_ * 0.0012;
                (p, 0.0022)
            });
        }

        // --- Stamped Top Deck Panels (Bonnet, Front Fender Crowns, Beltline Shoulders, Boot Lid) ---
        let bonnet_u = 0.72;
        let bonnet_z_front = ZMAX - 0.16;
        // Center sculpted bonnet panel (rolled hems on all 4 sides!)
        self.deck_panel(
            m,
            self.cowl_z,
            bonnet_z_front,
            -bonnet_u,
            bonnet_u,
            32,
            26,
            true,
            true,
            true,
            true,
        );
        // Front header strip ahead of bonnet shutline meeting hull_pt(phi, 1.0) flush
        self.deck_panel(
            m,
            bonnet_z_front,
            ZMAX - 0.002,
            -1.0,
            1.0,
            36,
            8,
            false,
            false,
            true,
            false,
        );
        // Left & right front fender top crowns beside the bonnet
        self.deck_panel(
            m,
            self.cowl_z,
            bonnet_z_front,
            -1.0,
            -bonnet_u,
            8,
            24,
            false,
            true,
            false,
            true,
        );
        self.deck_panel(
            m,
            self.cowl_z,
            bonnet_z_front,
            bonnet_u,
            1.0,
            8,
            24,
            true,
            false,
            false,
            true,
        );
        // Left & right beltline shoulder strips alongside cabin windows
        self.deck_panel(
            m,
            -self.tail,
            self.cowl_z,
            -1.0,
            -0.89,
            5,
            28,
            false,
            false,
            false,
            false,
        );
        self.deck_panel(
            m,
            -self.tail,
            self.cowl_z,
            0.89,
            1.0,
            5,
            28,
            false,
            false,
            false,
            false,
        );

        // Rear boot lid (with rolled hems!) + rear quarter top crowns
        let boot_u = 0.70;
        let boot_z_rear = -ZMAX + 0.11;
        if -self.tail > boot_z_rear + 0.05 {
            self.deck_panel(
                m,
                boot_z_rear,
                -self.tail,
                -boot_u,
                boot_u,
                26,
                16,
                true,
                true,
                true,
                true,
            );
            self.deck_panel(
                m,
                boot_z_rear,
                -self.tail,
                -1.0,
                -boot_u,
                6,
                14,
                false,
                true,
                false,
                false,
            );
            self.deck_panel(
                m,
                boot_z_rear,
                -self.tail,
                boot_u,
                1.0,
                6,
                14,
                true,
                false,
                false,
                false,
            );
        }
        self.deck_panel(
            m,
            -ZMAX + 0.002,
            boot_z_rear,
            -1.0,
            1.0,
            32,
            7,
            false,
            false,
            false,
            true,
        );

        // Recessed cowl plenum vent grille between bonnet and windscreen base
        surf(m, MATTE, 28, 4, false, |u, t| {
            let ux = (u * 2. - 1.) * 0.86;
            let z = mix(self.cowl_z + 0.015, self.cowl_z - 0.09, t);
            let p = self.deck_pt(z, ux) - V::Y * 0.014;
            (p, V::Y, [u, t])
        });
        if !m.distant {
            for i in 0..3 {
                let z = self.cowl_z - 0.018 - i as f32 * 0.022;
                m.tube(TRIM, 4, 20, |u| {
                    let ux = (u * 2. - 1.) * 0.72;
                    (self.deck_pt(z, ux) - V::Y * 0.010, 0.003)
                });
            }
        }

        // Front & rear fascias (grille, intake, splitter, headlamps, tail lamps, plates, badges, exhaust)
        self.front_fascia(m);
        self.rear_fascia(m);

        // Greenhouse (roof, pillars, dark smoked glass, rubber seals, mirrors, wipers)
        self.greenhouse(m);

        // Real detailed cabin interior (seats, dashboard, faint glowing gauges, steering wheel, console)
        self.cabin(m);

        // Analytical soft dark contact shadow quad right above y = 0.0
        self.contact_shadow(m);
    }

    /// Rolled painted fender arch flare + dark rubber lip + enclosed pitch-black wheel well housing.
    fn wheel_arch(&self, m: &mut Model, side: f32, axle_z: f32) {
        let segs = if m.distant { 18 } else { 44 };
        let arch_pt = |u: f32| -> (f32, f32, f32) {
            let a = PI * u; // 0 = rear of arch, PI = front of arch
            let z = axle_z - CUT * a.cos();
            let y = TIRE_R + CUT * a.sin();
            let phi = self.phi_for_z(side, z);
            (phi, z, y)
        };
        // Smooth painted rolled flare lip curving outward +13mm and folding inward -48mm.
        surf(m, self.coat, segs, 6, false, |u, t| {
            let ua = if side > 0. { u } else { 1. - u };
            let (phi, _, y) = arch_pt(ua);
            let y0 = self.y_base(phi);
            let y1 = self.y_shoulder(phi);
            let h_edge = ((y - y0) / (y1 - y0).max(0.1)).clamp(0., 0.90);
            let base = self.hull_pt(phi, h_edge);
            let n_hull = self.hull_norm(phi, h_edge);
            // Cross-section from outer fender blend (t=0) over rolled lip (t=0.5) into wheel well (t=1)
            let ang = t * PI;
            let flare_out = 0.013 * ang.sin() - 0.048 * smoothstep(0.42, 1.0, t);
            let up_shift = 0.018 * (1. - smoothstep(0.0, 0.55, t));
            let r_dir = v(0., (y - TIRE_R) / CUT, (base.z - axle_z) / CUT);
            let p = base + r_dir * up_shift + V::X * (side * flare_out);
            let n = (n_hull * (1. - 0.75 * t) - r_dir * (0.65 * t)
                + V::X * (side * 0.25 * ang.cos()))
            .try_normalize()
            .unwrap_or(n_hull);
            (p, n, [u, t])
        });
        // Matte rubber edge seal tucked right inside the fender lip.
        m.tube(SEAL, 5, segs, |u| {
            let (phi, _, y) = arch_pt(u);
            let y0 = self.y_base(phi);
            let y1 = self.y_shoulder(phi);
            let h_edge = ((y - y0) / (y1 - y0).max(0.1)).clamp(0., 0.90);
            (self.hull_pt(phi, h_edge) - V::X * (side * 0.006), 0.008)
        });
        // Deep pitch-black closed wheel well drum & inner wall so light never leaks through.
        surf(m, GAP, segs, 3, false, |u, t| {
            let ua = if side > 0. { 1. - u } else { u };
            let a = mix(-0.08 * PI, 1.08 * PI, ua);
            let z = axle_z - (CUT + 0.018) * a.cos();
            let y = (TIRE_R + (CUT + 0.018) * a.sin()).max(0.09);
            let x = side * mix(0.42, 0.96, t);
            let n = v(0., -a.sin(), a.cos());
            (v(x, y, z), n, [u, t])
        });
        // Inner vertical backing plate of the wheel well
        surf(m, GAP, 14, 2, false, |u, t| {
            let ua = if side > 0. { 1. - u } else { u };
            let a = mix(-0.08 * PI, 1.08 * PI, ua);
            let r = mix(0.05, CUT + 0.018, t);
            let z = axle_z - r * a.cos();
            let y = (TIRE_R + r * a.sin()).max(0.09);
            (v(side * 0.42, y, z), V::X * side, [u, t])
        });
    }

    /// Sculpted recessed door handle pocket + ergonomic pull handle + chrome highlight.
    fn door_handle(&self, m: &mut Model, side: f32, z: f32, h: f32) {
        let phi = self.phi_for_z(side, z);
        let c = self.hull_pt(phi, h);
        let n = self.hull_norm(phi, h);
        let fwd = (self.hull_pt(phi - 0.004 * side, h) - self.hull_pt(phi + 0.004 * side, h))
            .try_normalize()
            .unwrap_or(V::Z);
        let up = fwd.cross(n * side).try_normalize().unwrap_or(V::Y);
        let out_x = up.cross(fwd).try_normalize().unwrap_or(V::X);
        let q = Quat::from_mat3(&glam::Mat3::from_cols(out_x, up, fwd));
        m.apply(c, q, |m| {
            // Recessed dark finger cup
            m.oval(
                GAP,
                v(-0.003 * side, -0.002, 0.),
                v(0.010, 0.026, 0.098),
                12,
            );
            // Sculpted handle bezel
            m.block(TRIM, v(0.004 * side, 0., 0.), v(0.010, 0.030, 0.165), 0.009);
            // Body-colored grip bar with slim chrome upper accent
            m.block(
                self.coat,
                v(0.016 * side, 0.001, 0.008),
                v(0.014, 0.022, 0.138),
                0.007,
            );
            m.block(
                CHROME,
                v(0.021 * side, 0.008, 0.008),
                v(0.006, 0.005, 0.128),
                0.002,
            );
            // Small rear escutcheon cap with keyhole
            m.block(
                self.coat,
                v(0.012 * side, 0., -0.068),
                v(0.012, 0.022, 0.024),
                0.006,
            );
        });
    }

    /// Front fascia: sculpted recessed grille, lower intake + chin splitter, fog lamps,
    /// multi-element flush headlamps (housing, chrome reflector, bulb, DRL, clear lens), badge & plate.
    fn front_fascia(&self, m: &mut Model) {
        let hull_at = |phi: f32, h: f32, off: f32| -> (V, V) {
            let n = self.hull_norm(phi, h);
            (self.hull_pt(phi, h) + n * off, n)
        };

        // --- Upper Radiator Grille ---
        let g_phi = 0.255;
        let g_h0 = 0.24;
        let g_h1 = 0.74;
        // Deep pitch-black backing inside the grille opening
        surf(m, GAP, 24, 6, false, |u, t| {
            let phi = mix(-g_phi, g_phi, u) * (1. - 0.16 * (1. - t).powi(2));
            let h = mix(g_h0, g_h1, t);
            let (p, n) = hull_at(phi, h, -0.042);
            (p, n, [u, t])
        });
        // Sculpted dark bevel inner surround walls with true inward-facing normal
        surf(m, TRIM, 28, 3, false, |u, t| {
            let a = u * TAU;
            let sx = a.cos();
            let sy = a.sin();
            let rx = sx.abs().powf(0.45).copysign(sx);
            let ry = sy.abs().powf(0.45).copysign(sy);
            let phi = rx * g_phi * (1. - 0.14 * (0.5 - 0.5 * ry).powi(2));
            let h = mix(g_h0, g_h1, 0.5 + 0.5 * ry);
            let (p, n_hull) = hull_at(phi, h, mix(0.006, -0.040, t));
            let n_in = (v(-sx, -sy, 0.) * 0.85 + n_hull * 0.52)
                .try_normalize()
                .unwrap_or(n_hull);
            (p, n_in, [u, t])
        });
        // Chrome grille perimeter bezel
        m.tube(CHROME, 8, 40, |u| {
            let a = u * TAU;
            let sx = a.cos();
            let sy = a.sin();
            let rx = sx.abs().powf(0.45).copysign(sx);
            let ry = sy.abs().powf(0.45).copysign(sy);
            let phi = rx * (g_phi + 0.006) * (1. - 0.14 * (0.5 - 0.5 * ry).powi(2));
            let h = mix(g_h0 - 0.01, g_h1 + 0.01, 0.5 + 0.5 * ry);
            let (p, _) = hull_at(phi, h, 0.007);
            (p, 0.010)
        });
        // Recessed horizontal dark louvres + vertical brushed-chrome grille vanes
        let h_bars = if m.distant { 3 } else { 6 };
        for i in 0..h_bars {
            let f = (i as f32 + 0.5) / h_bars as f32;
            let h = mix(g_h0 + 0.04, g_h1 - 0.04, f);
            let span = g_phi * (0.94 - 0.14 * (1. - f).powi(2));
            m.tube(TRIM, 4, 16, |u| {
                let (p, _) = hull_at(mix(-span, span, u), h, -0.018);
                (p, 0.0055)
            });
        }
        let v_bars = if m.distant { 7 } else { 19 };
        for i in 0..v_bars {
            let f = (i as f32 / (v_bars - 1) as f32) * 2. - 1.;
            let phi = f * g_phi * 0.90;
            let h_bot = g_h0 + 0.05 + 0.12 * f.abs().powi(3);
            let finish = if i % 2 == 0 { CHROME } else { ALLOY };
            m.tube(finish, 4, 8, |t| {
                let (p, _) = hull_at(phi, mix(h_bot, g_h1 - 0.03, t), -0.012);
                (p, 0.0042)
            });
        }

        // --- Lower Air Dam Intake, Chin Splitter & Lower Fog Lamps ---
        surf(m, GAP, 28, 4, false, |u, t| {
            let phi = mix(-0.48, 0.48, u);
            let h = mix(0.055, 0.185, t);
            let (p, n) = hull_at(phi, h, -0.025);
            (p, n, [u, t])
        });
        for row in [0.095, 0.145] {
            m.tube(TRIM, 4, 24, |u| {
                let (p, _) = hull_at(mix(-0.45, 0.45, u), row, -0.008);
                (p, 0.005)
            });
        }
        // Sculpted dark front aero chin splitter hugging the base of the bumper
        surf(m, TRIM, 36, 4, false, |u, t| {
            let phi = mix(-0.62, 0.62, u);
            let (p0, n0) = hull_at(phi, 0.01, 0.);
            let lip = 0.032 * (1. - (phi / 0.62).powi(4)) * (t * PI).sin();
            let p = p0 + n0 * (0.010 + lip) - V::Y * (0.012 * t);
            (
                p,
                (n0 * 0.5 + V::Y * (0.6 - 1.2 * t))
                    .try_normalize()
                    .unwrap_or(V::Y),
                [u, t],
            )
        });

        // --- Side Intakes & Multi-Element Headlamps (Left & Right) ---
        for side in [-1., 1.] {
            // Lower corner brake-cooling intake & recessed rectangular fog lamp
            surf(m, GAP, 12, 4, false, |u, t| {
                let phi = side * mix(0.32, 0.54, if side > 0. { u } else { 1. - u });
                let h = mix(0.18, 0.36, t);
                let (p, n) = hull_at(phi, h, -0.022);
                (p, n, [u, t])
            });
            if !m.distant {
                for j in 0..2 {
                    let h = 0.23 + j as f32 * 0.065;
                    m.tube(TRIM, 4, 10, |u| {
                        let (p, _) = hull_at(side * mix(0.33, 0.53, u), h, -0.006);
                        (p, 0.0055)
                    });
                }
                // Compact recessed fog lamp with reflector, bulb & flush clear lens
                let (fp, fn_) = hull_at(side * 0.42, 0.27, -0.010);
                m.oval(CHROME, fp - fn_ * 0.006, v(0.034, 0.020, 0.012), 10);
                m.oval(DAY, fp - fn_ * 0.002, v(0.020, 0.012, 0.008), 8);
            }

            // --- Sculpted Multi-Element Headlamp Assembly ---
            let hl_phi = |u: f32| -> f32 {
                let u_ord = if side > 0. { u } else { 1. - u };
                side * mix(0.285, 0.585, u_ord)
            };
            let hl_h = |u_inner: f32, t: f32| -> f32 {
                // Sleek swept headlamp profile rising subtly toward the fender corner
                let bot = 0.555 + 0.075 * u_inner;
                let top = 0.775 + 0.035 * u_inner;
                mix(bot, top, t)
            };

            // 1. Recessed dark housing bucket (-0.044m inward, flush with nose curve!)
            surf(m, GAP, 16, 6, false, |u, t| {
                let u_in = if side > 0. { u } else { 1. - u };
                let phi = hl_phi(u);
                let h = hl_h(u_in, t);
                let inset = -0.044 * (t * PI).sin().max(0.25) * (u * PI).sin().max(0.25);
                let (p, n) = hull_at(phi, h, inset);
                (p, n, [u, t])
            });
            // 2. Dark gloss inner bezel mask
            m.tube(TRIM, 6, 24, |u| {
                let a = u * TAU;
                let rx = 0.5 + 0.5 * a.cos().abs().powf(0.55).copysign(a.cos());
                let ry = 0.5 + 0.5 * a.sin().abs().powf(0.55).copysign(a.sin());
                let phi = side * mix(0.285, 0.585, rx);
                let h = hl_h(rx, ry);
                let (p, _) = hull_at(phi, h, -0.002);
                (p, 0.007)
            });
            // 3. Dual parabolic chrome reflector bowls + projector lens rings + glowing bulbs
            for (idx, u_in) in [0.28_f32, 0.64_f32].into_iter().enumerate() {
                let phi = side * mix(0.285, 0.585, u_in);
                let h = hl_h(u_in, 0.52);
                let (p, n) = hull_at(phi, h, -0.024);
                let r = if idx == 0 { 0.044 } else { 0.036 };
                let q = Quat::from_rotation_arc(V::Y, n);
                m.apply(p, q, |m| {
                    // Parabolic concave chrome reflector dish
                    m.turn(
                        CHROME,
                        V::ZERO,
                        if m.distant { 10 } else { 20 },
                        &[
                            (0.012, -0.016),
                            (r * 0.55, -0.012),
                            (r * 0.88, -0.002),
                            (r, 0.006),
                            (r * 0.90, 0.009),
                            (r * 0.82, 0.002),
                        ],
                    );
                    // Glowing halogen / xenon bulb core seated inside the reflector
                    m.oval(DAY, V::Y * -0.004, v(r * 0.42, r * 0.36, r * 0.42), 10);
                });
            }
            // 4. Crisp recessed lower DRL light guide (strictly behind the outer cover lens!)
            m.tube(DAY, 5, 16, |u| {
                let phi = side * mix(0.30, 0.55, u);
                let h = hl_h(u, 0.14 + 0.04 * u * u);
                let (p, _) = hull_at(phi, h, -0.010);
                (p, 0.0052)
            });
            // 5. Recessed amber corner turn / side marker reflector
            surf(m, MARKER, 4, 4, false, |u, t| {
                let u_in = mix(0.84, 0.96, if side > 0. { u } else { 1. - u });
                let phi = side * mix(0.285, 0.585, u_in);
                let h = hl_h(u_in, mix(0.22, 0.78, t));
                let (p, n) = hull_at(phi, h, -0.012);
                (p, n, [u, t])
            });
            // 6. Flush curved crystal-clear polycarbonate outer cover lens sealing the lamp!
            surf(m, LENS, 16, 6, false, |u, t| {
                let u_in = if side > 0. { u } else { 1. - u };
                let phi = hl_phi(u);
                let h = hl_h(u_in, t);
                let (p, n) = hull_at(phi, h, 0.003);
                (p, n, [u, t])
            });
        }

        // --- Sculpted Multi-Layer Bonnet Emblem Badge ---
        let (bp, bn) = (
            self.deck_pt(ZMAX - 0.085, 0.),
            self.deck_norm(ZMAX - 0.085, 0.),
        );
        let bq = Quat::from_rotation_arc(V::Y, bn);
        m.apply(bp + bn * 0.003, bq, |m| {
            m.disc(CHROME, V::ZERO, 0.036, 0.007, 18);
            m.disc(TRIM, V::Y * 0.003, 0.029, 0.005, 16);
            m.block(CREST_GOLD, V::Y * 0.0055, v(0.032, 0.003, 0.008), 0.001);
            m.block(CREST_GOLD, V::Y * 0.0055, v(0.008, 0.003, 0.026), 0.001);
        });

        // --- Front Licence Plate ---
        self.licence_plate(m, true);
    }

    /// Rear fascia: wrap-around flush ruby tail lamps with clear/smoked lens, boot badge,
    /// licence plate, sculpted diffuser with aero fins, and hollow bevel-cut chrome exhausts!
    fn rear_fascia(&self, m: &mut Model) {
        let hull_at = |phi: f32, h: f32, off: f32| -> (V, V) {
            let n = self.hull_norm(phi, h);
            (self.hull_pt(phi, h) + n * off, n)
        };

        // Sculpted dark rear diffuser valance across lower bumper
        surf(m, TRIM, 32, 5, false, |u, t| {
            let phi = mix(PI - 0.46, PI + 0.46, u);
            let h = mix(0.01, 0.21, t);
            let (p, n) = hull_at(phi, h, -0.014 + 0.012 * t);
            (p, n, [u, t])
        });
        // Vertical aero diffuser strakes
        if !m.distant {
            for &x_off in &[-0.28_f32, -0.10, 0.10, 0.28] {
                let phi = PI - x_off * 0.65;
                let (p0, n0) = hull_at(phi, 0.04, -0.006);
                let (p1, _) = hull_at(phi, 0.18, -0.006);
                m.rod(TRIM, p0 + n0 * 0.016, p1 + n0 * 0.008, 0.008, 0.005, 6);
            }
        }

        // Hollow bevel-cut chrome exhaust tips tucked neatly inside the rear diffuser contour!
        let pipe_phis: &[f32] = if self.style == 0 {
            &[0.24, 0.305]
        } else {
            &[0.265]
        };
        for side in [-1., 1.] {
            for &p_phi in pipe_phis {
                let (hp, _) = hull_at(PI - side * p_phi, 0.085, -0.012);
                let p = v(hp.x, 0.212, hp.z);
                m.apply(p, Quat::from_rotation_x(-HALF_PI), |m| {
                    // Beveled polished stainless outer pipe (only ~2.2cm proud of diffuser)
                    m.turn(
                        CHROME,
                        V::ZERO,
                        if m.distant { 12 } else { 22 },
                        &[
                            (0.036, -0.10),
                            (0.039, 0.010),
                            (0.039, 0.028),
                            (0.034, 0.031),
                            (0.030, 0.020),
                            (0.030, -0.06),
                        ],
                    );
                    // Soot-blackened deep inner exhaust bore
                    m.disc(GAP, V::Y * -0.010, 0.029, 0.055, 14);
                });
            }

            // --- Flush Wrap-Around Ruby Tail Lamp Assembly ---
            let tl_phi = |u: f32| -> f32 {
                let u_in = if side > 0. { 1. - u } else { u };
                PI - side * mix(0.20, 0.56, u_in)
            };
            let tl_h = |u_in: f32, t: f32| -> f32 {
                let bot = 0.60 + 0.04 * u_in;
                let top = 0.77 + 0.02 * u_in;
                mix(bot, top, t)
            };
            // 1. Recessed dark housing
            surf(m, GAP, 16, 5, false, |u, t| {
                let u_in = if side > 0. { 1. - u } else { u };
                let (p, n) = hull_at(tl_phi(u), tl_h(u_in, t), -0.032);
                (p, n, [u, t])
            });
            // 2. Dark housing surround bezel
            m.tube(TRIM, 5, 22, |u| {
                let a = u * TAU;
                let rx = 0.5 + 0.5 * a.cos().abs().powf(0.55).copysign(a.cos());
                let ry = 0.5 + 0.5 * a.sin().abs().powf(0.55).copysign(a.sin());
                let phi = PI - side * mix(0.20, 0.56, rx);
                let (p, _) = hull_at(phi, tl_h(rx, ry), -0.002);
                (p, 0.006)
            });
            // 3. Recessed faceted chrome reflector strip + twin crimson LED light blades
            for row in [0.26_f32, 0.72_f32] {
                m.tube(STOP, 5, 16, |u| {
                    let phi = PI - side * mix(0.22, 0.53, u);
                    let (p, _) = hull_at(phi, tl_h(u, row), -0.012);
                    (p, 0.0065)
                });
            }
            // Inner crisp reverse light crystal + outer amber turn strip
            surf(m, CHROME, 6, 3, false, |u, t| {
                let u_in = mix(0.05, 0.24, if side > 0. { 1. - u } else { u });
                let phi = PI - side * mix(0.20, 0.56, u_in);
                let (p, n) = hull_at(phi, tl_h(u_in, mix(0.40, 0.60, t)), -0.014);
                (p, n, [u, t])
            });
            surf(m, MARKER, 5, 3, false, |u, t| {
                let u_in = mix(0.76, 0.94, if side > 0. { 1. - u } else { u });
                let phi = PI - side * mix(0.20, 0.56, u_in);
                let (p, n) = hull_at(phi, tl_h(u_in, mix(0.38, 0.62, t)), -0.012);
                (p, n, [u, t])
            });
            // 4. Flush smoked-ruby outer lens cover (follows rear curvature seamlessly!)
            surf(m, TAIL_LENS, 16, 5, false, |u, t| {
                let u_in = if side > 0. { 1. - u } else { u };
                let (p, n) = hull_at(tl_phi(u), tl_h(u_in, t), 0.0025);
                (p, n, [u, t])
            });
        }

        // Sleek chrome boot trim bar & rear crest badge
        m.tube(CHROME, 6, 20, |u| {
            let (p, _) = hull_at(mix(PI - 0.19, PI + 0.19, u), 0.69, 0.005);
            (p, 0.005)
        });
        let (rp, rn) = hull_at(PI, 0.78, 0.005);
        m.apply(rp, Quat::from_rotation_arc(V::Y, rn), |m| {
            m.disc(CHROME, V::ZERO, 0.032, 0.006, 16);
            m.disc(TRIM, V::Y * 0.0025, 0.025, 0.004, 14);
            m.block(CREST_GOLD, V::Y * 0.0045, v(0.024, 0.0025, 0.007), 0.001);
        });

        // Rear licence plate
        self.licence_plate(m, false);
    }

    /// Recessed licence plate with blue EU country band, mounting bolts, and real distinct
    /// alphanumeric characters (varying cleanly per car seed).
    fn licence_plate(&self, m: &mut Model, front: bool) {
        let phi = if front { 0. } else { PI };
        let h = if front { 0.25 } else { 0.43 };
        let (c, n) = (self.hull_pt(phi, h), self.hull_norm(phi, h));
        // Build right-handed upright viewer frame: +X = viewer right, +Y = up, +Z = outward (+n)!
        let right = V::Y.cross(n).try_normalize().unwrap_or(V::X);
        let up = n.cross(right).try_normalize().unwrap_or(V::Y);
        let rot = Quat::from_mat3(&glam::Mat3::from_cols(right, up, n));
        let codes = [
            "VR 408", "GH 219", "MS 714", "KL 532", "AT 891", "BE 603", "NC 147", "DL 925",
        ];
        let text = codes[self.seed as usize % codes.len()];
        m.apply(c + n * 0.010, rot, |m| {
            // Black surround plinth
            m.block(TRIM, v(0., 0., 0.), v(0.515, 0.122, 0.014), 0.005);
            // Crisp ivory enamel plate field
            m.block(PLATE_BG, v(0., 0., 0.005), v(0.494, 0.104, 0.008), 0.003);
            // Dark blue European country strip on viewer's left (-X)
            m.block(
                PLATE_BLUE,
                v(-0.222, 0., 0.0075),
                v(0.044, 0.100, 0.005),
                0.001,
            );
            if m.distant {
                return;
            }
            // Tiny chrome mounting bolts
            for bx in [-0.175_f32, 0.195] {
                m.oval(CHROME, v(bx, 0.036, 0.0095), v(0.0045, 0.0045, 0.0025), 6);
            }
            // Real embossed stroke glyphs reading cleanly left-to-right!
            for (idx, ch) in text.chars().enumerate() {
                if ch == ' ' {
                    continue;
                }
                let x0 = -0.155 + idx as f32 * 0.068;
                draw_glyph(m, ch, x0, 0., 0.010, 0.044, 0.068);
            }
        });
    }

    /// Continuous glasshouse: curved dark smoked windscreen/side/rear glass, sculpted painted
    /// roof and A/C pillars, gloss B-pillar, matte rubber weatherstrip seals, chrome DLO trim,
    /// aerodynamic side mirrors, and curved articulated windscreen wipers.
    fn window_pt(&self, side: f32, u: f32, t: f32) -> V {
        let low = self.deck_pt(mix(self.cowl_z, -self.tail, u), side * 0.905);
        let arc = (2. * u - 1.).powi(2);
        let roof_w = [0.655, 0.675, 0.685][self.style];
        let high = v(
            side * (roof_w - 0.032 * arc),
            self.roof - 0.062 - 0.044 * arc,
            mix(self.wind, -self.back, u),
        );
        // Smooth automotive side-glass tumblehome curvature
        let bow = 0.036 * side * (t * PI).sin();
        low.lerp(high, t) + v(bow, 0.010 * (t * PI).sin(), 0.)
    }

    fn pane_pt(&self, front: bool, u: f32, t: f32) -> V {
        let p = self.window_pt(1., if front { 0. } else { 1. }, t);
        let z_bot = if front { self.cowl_z } else { -self.tail };
        let seat = self.deck_pt(z_bot, u * 0.905).y - self.deck_pt(z_bot, 0.905).y;
        let crown = 0.062 * (1. - u * u);
        let rise = mix(seat, crown, t);
        let s = if front { 1. } else { -1. };
        let curve_z = s * 0.088 * (t * PI).sin() * (1. - u * u);
        v(u * p.x, p.y + rise, p.z + curve_z)
    }

    fn greenhouse(&self, m: &mut Model) {
        // Sculpted smooth crowned roof panel (`coat`, peaks strictly at `self.roof`!)
        let roof_pt = |u: f32, t: f32| -> V {
            let p = self.window_pt(1., t, 1.);
            let k = 2. * u - 1.;
            // Smooth longitudinal & transverse crown matching front & rear glass headers exactly
            v(k * p.x, p.y + 0.062 * (1. - k * k), p.z)
        };
        surf(m, self.coat, 28, 28, false, |u, t| {
            let p = roof_pt(u, t);
            let e = 0.004;
            let du = roof_pt((u + e).min(1.), t) - roof_pt((u - e).max(0.), t);
            let dt = roof_pt(u, (t + e).min(1.)) - roof_pt(u, (t - e).max(0.));
            (p, du.cross(dt).try_normalize().unwrap_or(V::Y), [u, t])
        });
        // Dark interior headliner beneath roof so roof never looks paper-thin through glass
        surf(m, MATTE, 12, 12, false, |u, t| {
            let p = roof_pt(u, t) - V::Y * 0.028;
            (p, -V::Y, [u, t])
        });

        // Front windscreen & rear window (proper outward normals + flush rubber seals!)
        for front in [true, false] {
            surf(m, GLASS, 28, 16, false, |u, t| {
                let uu = if front { u * 2. - 1. } else { 1. - u * 2. };
                let p = self.pane_pt(front, uu, t);
                let e = 0.004;
                let du = self.pane_pt(front, (uu + if front { e } else { -e }).clamp(-1., 1.), t)
                    - self.pane_pt(front, (uu - if front { e } else { -e }).clamp(-1., 1.), t);
                let dt = self.pane_pt(front, uu, (t + e).min(1.))
                    - self.pane_pt(front, uu, (t - e).max(0.));
                (p, du.cross(dt).try_normalize().unwrap_or(V::Y), [u, t])
            });
            // Flush matte-black rubber weatherstrip seals along top & bottom edges of windscreen/rear glass
            for edge_t in [0.005, 0.995] {
                m.tube(SEAL, 6, 26, |u| {
                    let p = self.pane_pt(front, u * 2. - 1., edge_t);
                    (p + v(0., 0.002, if front { 0.003 } else { -0.003 }), 0.009)
                });
            }
        }

        // Curved articulated windscreen wipers hugging the lower windscreen glass!
        if !m.distant {
            for &(u0, u1) in &[(-0.78_f32, -0.06), (0.04, 0.74)] {
                let base_p = self.pane_pt(true, u0, 0.02) + v(0., -0.012, 0.020);
                let mid_p = self.pane_pt(true, mix(u0, u1, 0.42), 0.11) + v(0., 0.004, 0.014);
                // Wiper pivot cap & arm
                m.disc(TRIM, base_p, 0.012, 0.014, 8);
                m.rod(TRIM, base_p, mid_p, 0.0055, 0.004, 6);
                // Flexible curved aero wiper blade hugging glass curvature
                m.tube(SEAL, 5, 14, |k| {
                    let u = mix(u0 + 0.08, u1, k);
                    let t = mix(0.06, 0.15, k);
                    let p = self.pane_pt(true, u, t) + v(0., 0.004, 0.011);
                    (p, 0.0045)
                });
            }
        }

        // Side windows, sculpted painted A/C pillars, gloss B-pillar, rubber seals, chrome trim & mirrors!
        let b_pillar = if self.style == 0 { 0.56 } else { 0.465 };
        for side in [-1., 1.] {
            // Side window glass with strictly outward normals on BOTH sides!
            surf(m, GLASS, 34, 12, false, |u, t| {
                let u_car = if side > 0. { u } else { 1. - u };
                let p = self.window_pt(side, u_car, t);
                let e = 0.004;
                let du = self.window_pt(
                    side,
                    (u_car + if side > 0. { e } else { -e }).clamp(0., 1.),
                    t,
                ) - self.window_pt(
                    side,
                    (u_car - if side > 0. { e } else { -e }).clamp(0., 1.),
                    t,
                );
                let dt = self.window_pt(side, u_car, (t + e).min(1.))
                    - self.window_pt(side, u_car, (t - e).max(0.));
                (
                    p,
                    du.cross(dt).try_normalize().unwrap_or(V::X * side),
                    [u, t],
                )
            });

            // Sculpted A-pillar, gloss-black B-pillar, and muscular swept C-pillar
            let pillars: [(f32, f32, Finish, f32); 3] = [
                (0.0, 0.056, self.coat, 0.012),
                (b_pillar, 0.044, TRIM, 0.006),
                (0.865, 0.135, self.coat, 0.012),
            ];
            for (u0, w, fin, thick) in pillars {
                surf(m, fin, 6, 14, false, |a, t| {
                    let u_a = if side > 0. { a } else { 1. - a };
                    let u_car = (u0 + w * u_a).clamp(0., 1.);
                    let p0 = self.window_pt(side, u_car, t);
                    let e = 0.004;
                    let du = self.window_pt(
                        side,
                        (u_car + if side > 0. { e } else { -e }).clamp(0., 1.),
                        t,
                    ) - self.window_pt(
                        side,
                        (u_car - if side > 0. { e } else { -e }).clamp(0., 1.),
                        t,
                    );
                    let dt = self.window_pt(side, u_car, (t + e).min(1.))
                        - self.window_pt(side, u_car, (t - e).max(0.));
                    let n = du.cross(dt).try_normalize().unwrap_or(V::X * side);
                    let crown = thick * (u_a * PI).sin().max(0.25);
                    (p0 + n * crown, n, [a, t])
                });
            }
            // Smooth structural A-pillar & roof cant rail connecting windscreen edge seamlessly to roof!
            m.tube(self.coat, 10, 20, |t| {
                let p = self.pane_pt(true, side, t);
                (p + v(side * 0.006, 0.003, -0.004), 0.022)
            });
            m.tube(self.coat, 10, 20, |t| {
                let p = self.pane_pt(false, side, t);
                (p + v(side * 0.006, 0.003, 0.004), 0.024)
            });
            m.tube(self.coat, 10, 24, |u| {
                let p = self.window_pt(side, u, 1.0);
                (p + v(side * 0.005, 0.004, 0.), 0.022)
            });

            // Flush matte-black rubber weatherstrip seals + fine brushed-chrome DLO surround
            for (t_pos, mat, rad, off_x) in [
                (0.015, SEAL, 0.009, 0.005),
                (0.032, CHROME, 0.005, 0.010),
                (0.955, SEAL, 0.008, 0.007),
                (0.985, CHROME, 0.005, 0.012),
            ] {
                m.tube(mat, 5, 32, |u| {
                    let p = self.window_pt(side, u, t_pos);
                    (p + V::X * (side * off_x), rad)
                });
            }

            // Sleek alloy roof rails on the sport tourer (style 2)
            if self.style == 2 {
                m.tube(ALLOY, 8, 20, |t| {
                    let p = self.window_pt(side, 0.07 + 0.86 * t, 1.0);
                    (
                        p + v(
                            -0.055 * side,
                            0.044 * (t * PI).sin().max(0.).powf(0.45) + 0.008,
                            0.,
                        ),
                        0.015,
                    )
                });
            }

            // Aerodynamic sculpted door-mounted side mirror!
            let stalk_base = self.window_pt(side, 0.085, 0.04) + V::X * (side * 0.018);
            let stalk_top = stalk_base + v(side * 0.092, 0.054, -0.022);
            let cap_c = stalk_top + v(side * 0.068, 0.022, -0.018);
            m.rod(TRIM, stalk_base, stalk_top, 0.020, 0.015, 8);
            // Swept teardrop painted upper mirror cap
            m.apply(cap_c, Quat::from_rotation_y(-side * 0.16), |m| {
                m.oval(self.coat, v(0., 0.010, 0.008), v(0.098, 0.048, 0.068), 16);
                // Gloss-black lower housing shell
                m.oval(TRIM, v(0., -0.016, 0.004), v(0.090, 0.028, 0.060), 14);
                // Recessed bright mirror glass facing rearward (-Z)
                m.oval(GAP, v(0., 0., -0.042), v(0.084, 0.040, 0.010), 12);
                m.oval(CHROME, v(0., 0., -0.047), v(0.076, 0.034, 0.006), 12);
                // Slim LED turn indicator strip along front leading edge
                m.block(
                    DAY,
                    v(0.014 * side, -0.002, 0.066),
                    v(0.095, 0.007, 0.008),
                    0.003,
                );
            });
        }
    }

    /// Real detailed cabin interior visible through dark smoked tinted glass:
    /// 4 sculpted leather seats with side bolsters & headrests, contoured dashboard with
    /// binnacle hood & faint glowing instrument gauges, center console with gear selector,
    /// 3-spoke steering wheel on column with stalks, inner door cards & rearview mirror.
    fn cabin(&self, m: &mut Model) {
        // Sculpted 4 touring seats (strictly kept below self.roof - 0.16 for recipes.rs!)
        for side in [-1., 1.] {
            // Inner door trim panel + leather armrest
            m.block(TRIM, v(side * 0.77, 0.62, 0.04), v(0.06, 0.44, 1.92), 0.02);
            m.block(
                self.hide,
                v(side * 0.72, 0.65, 0.06),
                v(0.055, 0.055, 1.15),
                0.018,
            );

            for &z_seat in &[0.16_f32, -0.62] {
                let seat_top = (self.roof
                    - 0.165
                    - if self.style == 0 && z_seat < 0. {
                        0.095
                    } else {
                        0.
                    })
                .min(1.24);
                let cx = 0.375 * side;
                // Lower seat cushion pan + side thigh bolsters
                m.block(
                    self.hide,
                    v(cx, 0.45, z_seat + 0.24),
                    v(0.47, 0.12, 0.46),
                    0.042,
                );
                for b in [-1., 1.] {
                    m.block(
                        self.hide,
                        v(cx + b * 0.20, 0.49, z_seat + 0.22),
                        v(0.095, 0.13, 0.44),
                        0.036,
                    );
                }
                // Angled sculpted backrest + lateral torso bolsters + chrome posts + headrest
                let back_p = v(cx, seat_top - 0.44, z_seat);
                m.apply(back_p, Quat::from_rotation_x(-0.20), |m| {
                    m.block(self.hide, V::ZERO, v(0.44, 0.46, 0.135), 0.048);
                    for b in [-1., 1.] {
                        m.block(
                            self.hide,
                            v(b * 0.20, -0.02, 0.04),
                            v(0.095, 0.42, 0.13),
                            0.038,
                        );
                    }
                    // Twin chrome headrest posts
                    for px in [-0.068, 0.068] {
                        m.rod(CHROME, v(px, 0.21, 0.), v(px, 0.295, 0.), 0.007, 0.007, 6);
                    }
                    // Contoured headrest
                    m.block(self.hide, V::Y * 0.342, v(0.245, 0.158, 0.132), 0.052);
                });
            }
        }

        // Full-length center console tunnel, leather armrest & gear selector
        m.block(TRIM, v(0., 0.56, 0.04), v(0.24, 0.34, 1.75), 0.032);
        m.block(self.hide, v(0., 0.72, -0.06), v(0.21, 0.065, 0.46), 0.024);
        if !m.distant {
            // Brushed-alloy shifter surround & sculpted leather/chrome gear knob
            m.block(ALLOY, v(0., 0.725, 0.38), v(0.14, 0.012, 0.19), 0.005);
            m.rod(
                CHROME,
                v(0., 0.72, 0.38),
                v(0., 0.84, 0.40),
                0.008,
                0.007,
                8,
            );
            m.oval(self.hide, v(0., 0.86, 0.405), v(0.026, 0.032, 0.028), 10);
            m.disc(CHROME, v(0., 0.888, 0.405), 0.016, 0.006, 10);
        }

        // Multi-tiered sculpted dashboard & instrument binnacle hood
        let dash_y = self.sill - 0.045;
        m.block(MATTE, v(0., dash_y, 0.82), v(1.48, 0.14, 0.44), 0.042);
        m.block(TRIM, v(0., dash_y - 0.11, 0.78), v(1.44, 0.18, 0.34), 0.030);
        // Sculpted cowl hood arching above driver's instrument dials (+X = left-hand drive!)
        let drv = 0.37_f32;
        m.oval(
            MATTE,
            v(drv, dash_y + 0.082, 0.76),
            v(0.22, 0.072, 0.16),
            14,
        );
        m.block(
            GAP,
            v(drv, dash_y + 0.055, 0.70),
            v(0.32, 0.092, 0.04),
            0.012,
        );

        if !m.distant {
            // Twin faintly glowing speedometer & tachometer gauges with chrome bezels & needles!
            for &gx in &[drv - 0.075, drv + 0.075] {
                m.apply(
                    v(gx, dash_y + 0.055, 0.676),
                    Quat::from_rotation_x(-HALF_PI + 0.16),
                    |m| {
                        m.ring(ALLOY, V::ZERO, 0.044, 0.0045, 16);
                        m.disc(GAP, V::Y * -0.004, 0.041, 0.004, 14);
                        // Faint warm glowing dial ring
                        m.ring(GAUGE, V::Y * 0.001, 0.034, 0.0036, 16);
                        // Tiny illuminated needle & center hub
                        m.rod(
                            self.caliper,
                            V::Y * 0.003,
                            v(0.018, 0.003, 0.022),
                            0.0024,
                            0.0014,
                            5,
                        );
                        m.disc(ALLOY, V::Y * 0.004, 0.006, 0.004, 8);
                    },
                );
            }
            // Center dash softly lit display / clock bezel + twin brushed-alloy air vents
            m.block(
                TRIM,
                v(0., dash_y + 0.035, 0.65),
                v(0.20, 0.105, 0.024),
                0.008,
            );
            m.block(
                GAUGE,
                v(0., dash_y + 0.035, 0.637),
                v(0.165, 0.072, 0.004),
                0.002,
            );
            for &vx in &[-0.60_f32, -0.16, 0.60] {
                m.ring(ALLOY, v(vx, dash_y + 0.01, 0.65), 0.032, 0.004, 12);
            }
            // Interior rearview mirror hanging from top center of windscreen
            let top_w = self.pane_pt(true, 0., 0.87) - v(0., 0.05, 0.09);
            m.rod(TRIM, top_w + v(0., 0.065, 0.03), top_w, 0.007, 0.006, 6);
            m.block(TRIM, top_w, v(0.20, 0.052, 0.024), 0.010);
            m.block(CHROME, top_w - V::Z * 0.012, v(0.185, 0.042, 0.004), 0.004);
        }

        // Sculpted 3-spoke steering wheel on angled steering column with indicator stalks
        let wheel_p = v(drv, dash_y + 0.085, 0.49);
        m.rod(
            TRIM,
            v(drv, dash_y + 0.02, 0.72),
            wheel_p + V::Z * 0.03,
            0.036,
            0.032,
            10,
        );
        if !m.distant {
            for s in [-1., 1.] {
                m.rod(
                    TRIM,
                    v(drv + s * 0.028, dash_y + 0.065, 0.56),
                    v(drv + s * 0.125, dash_y + 0.085, 0.54),
                    0.006,
                    0.005,
                    6,
                );
            }
        }
        m.apply(wheel_p, Quat::from_rotation_x(-1.18), |m| {
            m.ring(
                self.hide,
                V::ZERO,
                0.158,
                0.0185,
                if m.distant { 16 } else { 32 },
            );
            m.disc(TRIM, V::ZERO, 0.058, 0.044, 16);
            m.disc(CHROME, V::Y * 0.023, 0.018, 0.004, 12);
            for &ang in &[-1.38_f32, 1.38, PI] {
                let dir = radial(ang);
                m.rod(ALLOY, dir * 0.035, dir * 0.146, 0.020, 0.012, 6);
            }
        });
    }

    /// Deep sculpted wheel: grooved rubber tyre with ground-contact weight bulge & sidewall UVs,
    /// stepped alloy rim barrel & machined lip, 3-style concave spokes, recessed chrome lug bolts,
    /// valve stem, ventilated brake rotor with cross-drilled holes, and properly-mounted caliper!
    fn wheel(&self, m: &mut Model, side: f32, axle_z: f32) {
        let center = v(0., TIRE_R, axle_z);
        let front = axle_z > 0.;

        // --- 1. Rubber Tyre with Circumferential Tread Grooves & Ground Contact Weight Bulge ---
        // Profile points `(radius, x_from_car_center, uv_v)`:
        // uv_v in [0..0.24] inner sidewall, [0.24..0.76] tread crown, [0.76..1.0] outer sidewall.
        let prof: [(f32, f32, f32); 23] = [
            (RIM_R - 0.004, WHEEL_IN + 0.008, 0.00),
            (0.285, WHEEL_IN - 0.006, 0.10),
            (0.324, WHEEL_IN + 0.002, 0.19),
            (0.342, WHEEL_IN + 0.020, 0.25),
            (TIRE_R, WHEEL_IN + 0.044, 0.30),
            // Groove 1
            (TIRE_R, WHEEL_IN + 0.068, 0.36),
            (TIRE_R - 0.006, WHEEL_IN + 0.072, 0.38),
            (TIRE_R - 0.006, WHEEL_IN + 0.080, 0.40),
            (TIRE_R, WHEEL_IN + 0.084, 0.42),
            // Center rib + Groove 2
            (TIRE_R, WHEEL_IN + 0.114, 0.49),
            (TIRE_R - 0.006, WHEEL_IN + 0.118, 0.50),
            (TIRE_R - 0.006, WHEEL_IN + 0.126, 0.52),
            (TIRE_R, WHEEL_IN + 0.130, 0.54),
            // Groove 3
            (TIRE_R, WHEEL_IN + 0.160, 0.61),
            (TIRE_R - 0.006, WHEEL_IN + 0.164, 0.63),
            (TIRE_R - 0.006, WHEEL_IN + 0.172, 0.65),
            (TIRE_R, WHEEL_IN + 0.176, 0.67),
            // Outer tread shoulder -> curved sidewall -> rim protector bead!
            (TIRE_R, WHEEL_OUT - 0.042, 0.74),
            (0.342, WHEEL_OUT - 0.018, 0.78),
            (0.322, WHEEL_OUT + 0.002, 0.83),
            (0.288, WHEEL_OUT + 0.008, 0.90),
            (0.256, WHEEL_OUT + 0.004, 0.96),
            (RIM_R - 0.005, WHEEL_OUT - 0.008, 1.00),
        ];

        // Evaluate tyre vertex directly in car space so ground-contact bulge sits at y = 0.0!
        let tyre_pt = |u: f32, idx: usize| -> (V, [f32; 2]) {
            let (mut r, mut x_mag, uv_v) = prof[idx];
            // Angle `a`: (+u cross +v) points strictly outward on both left & right tyres.
            let a = if side > 0. { -u * TAU } else { u * TAU };
            let (sa, ca) = a.sin_cos();
            // Smooth weight-compression bulge right at the bottom contact patch!
            let ground = smoothstep(0.55, 1.0, -sa);
            // Flatten bottom contact patch gently onto y = 0 while bulging lower sidewalls outward!
            let sidewall_bulge = (1. - ((uv_v - 0.88).abs() / 0.12).clamp(0., 1.))
                .max(1. - ((uv_v - 0.12).abs() / 0.12).clamp(0., 1.));
            let sign_side = if uv_v > 0.5 { 1. } else { -1. };
            x_mag += sign_side * 0.0068 * ground * sidewall_bulge;
            // Subtle molded shoulder tread blocks around circumference
            if !m.distant && (idx == 3 || idx == 18) {
                r -= 0.0018 * (0.5 + 0.5 * (a * 36.).cos());
            }
            let mut y = TIRE_R + r * sa;
            // Flat ground contact patch strictly at y = 0.0 (guarantees recipes.rs bottom.abs() < 0.001)
            if y < 0.0035 {
                y = y.max(0.0);
            }
            let z = axle_z + r * ca;
            (v(side * x_mag, y, z), [u, uv_v])
        };

        let n_ang = if m.distant { 24 } else { 52 };
        let n_prof = prof.len() - 1;
        let pitch = n_ang + 1;
        let mut verts = Vec::with_capacity((n_ang + 1) * (n_prof + 1));
        let mut indices = Vec::with_capacity(n_ang * n_prof * 6);
        for iy in 0..=n_prof {
            for ix in 0..=n_ang {
                let u = ix as f32 / n_ang as f32;
                let (p, uv) = tyre_pt(u, iy);
                verts.push(Vertex {
                    position: p.into(),
                    normal: [0.; 3],
                    uv,
                });
            }
        }
        // Compute smooth vertex normals across wrapped wheel circumference
        for iy in 0..=n_prof {
            for ix in 0..=n_ang {
                let k = ix + iy * pitch;
                let at = |x: usize, y: usize| V::from_array(verts[x + y * pitch].position);
                let next_x = if ix == n_ang { 1 } else { ix + 1 };
                let prev_x = if ix == 0 { n_ang - 1 } else { ix - 1 };
                let dx = at(next_x, iy) - at(prev_x, iy);
                let dy = at(ix, (iy + 1).min(n_prof)) - at(ix, iy.saturating_sub(1));
                verts[k].normal = dx.cross(dy).try_normalize().unwrap_or(V::X * side).into();
                if ix < n_ang && iy < n_prof {
                    let i = k as u32;
                    let j = (k + pitch) as u32;
                    indices.extend_from_slice(&[i, i + 1, j, j, i + 1, j + 1]);
                }
            }
        }
        m.append(RUBBER, &verts, &indices);

        // --- 2. Deep Alloy Rim, Concave Spokes, Valve Stem, Ventilated Rotor & Brake Caliper ---
        m.apply(center, Quat::from_rotation_z(-side * HALF_PI), |m| {
            let sides = if m.distant { 20 } else { 44 };
            // Deep gunmetal inner wheel barrel & back plate
            m.turn(
                TRIM,
                V::ZERO,
                sides,
                &[
                    (0., WHEEL_IN + 0.04),
                    (RIM_R - 0.014, WHEEL_IN + 0.04),
                    (RIM_R - 0.014, WHEEL_OUT - 0.055),
                    (RIM_R - 0.008, WHEEL_OUT - 0.018),
                ],
            );
            // Stepped machined bright alloy outer rim flange & drop-well lip
            m.turn(
                CHROME,
                V::ZERO,
                sides,
                &[
                    (RIM_R + 0.005, WHEEL_OUT - 0.012),
                    (RIM_R + 0.002, WHEEL_OUT + 0.002),
                    (RIM_R - 0.010, WHEEL_OUT + 0.003),
                    (RIM_R - 0.016, WHEEL_OUT - 0.014),
                    (RIM_R - 0.022, WHEEL_OUT - 0.048),
                    (RIM_R - 0.020, WHEEL_OUT - 0.055),
                ],
            );

            // Ventilated steel brake disc (rotor) + dark rotor hat recessed behind spokes!
            let rotor_y = WHEEL_OUT - 0.098;
            m.disc(
                ROTOR,
                V::Y * rotor_y,
                0.186,
                0.022,
                if m.distant { 16 } else { 36 },
            );
            m.disc(TRIM, V::Y * (rotor_y + 0.008), 0.094, 0.026, 20);
            if !m.distant {
                // Cross-drilled ventilation hole clusters around the brake rotor
                for i in 0..12 {
                    let a = i as f32 * TAU / 12.;
                    for (k, rad) in [0.118_f32, 0.142, 0.165].into_iter().enumerate() {
                        let q = radial(a + k as f32 * 0.055) * rad + V::Y * (rotor_y + 0.012);
                        m.disc(GAP, q, 0.0042, 0.002, 5);
                    }
                }
            }

            // Sculpted multi-piston brake caliper at PROPER automotive position:
            // Trailing on front axle (toward cabin = -Z), leading on rear axle (+Z) — NEVER at bottom!
            let cal_ang = if front { PI } else { 0.0 };
            for i in -2..=2 {
                let a = cal_ang + i as f32 * 0.155;
                let dir = radial(a);
                let p = dir * 0.162 + V::Y * (rotor_y + 0.016);
                m.apply(p, Quat::from_rotation_y(a), |m| {
                    m.block(self.caliper, V::ZERO, v(0.058, 0.052, 0.068), 0.012);
                });
            }
            if !m.distant {
                // Caliper bridge accent bolts
                for off in [-0.18_f32, 0.0, 0.18] {
                    let p = radial(cal_ang + off) * 0.165 + V::Y * (rotor_y + 0.043);
                    m.disc(CHROME, p, 0.0055, 0.004, 6);
                }
            }

            // Concave sculpted alloy wheel spokes (distinct luxury wheel design per style!)
            let hub_y = WHEEL_OUT - 0.042;
            let lip_y = WHEEL_OUT - 0.012;
            match self.style {
                0 => {
                    // GT Coupe: concave forged split-5 twin Y-spokes!
                    for j in 0..5 {
                        let a = j as f32 * TAU / 5.;
                        let h0 = radial(a) * 0.048 + V::Y * hub_y;
                        let mid = radial(a) * 0.118 + V::Y * mix(hub_y, lip_y, 0.48);
                        m.rod(ALLOY, h0, mid, 0.022, 0.016, 7);
                        for d in [-0.165_f32, 0.165] {
                            let end = radial(a + d) * (RIM_R - 0.014) + V::Y * lip_y;
                            m.rod(ALLOY, mid, end, 0.014, 0.009, 7);
                            m.rod(
                                CHROME,
                                mid + V::Y * 0.006,
                                end + V::Y * 0.004,
                                0.008,
                                0.0055,
                                6,
                            );
                        }
                    }
                }
                1 => {
                    // Executive Saloon: sculpted 10-spoke concave turbine alloys!
                    for j in 0..10 {
                        let a = j as f32 * TAU / 10.;
                        let h0 = radial(a) * 0.046 + V::Y * hub_y;
                        let mid = radial(a + 0.06) * 0.145 + V::Y * mix(hub_y, lip_y, 0.58);
                        let end = radial(a + 0.09) * (RIM_R - 0.014) + V::Y * lip_y;
                        m.rod(ALLOY, h0, mid, 0.015, 0.011, 6);
                        m.rod(ALLOY, mid, end, 0.011, 0.008, 6);
                        m.rod(
                            CHROME,
                            h0 + V::Y * 0.005,
                            end + V::Y * 0.003,
                            0.006,
                            0.0045,
                            5,
                        );
                    }
                }
                _ => {
                    // Sport Tourer: sculpted 7-twin-spoke concave mesh alloys!
                    for j in 0..7 {
                        let a = j as f32 * TAU / 7.;
                        for d in [-0.075_f32, 0.075] {
                            let h0 = radial(a + d * 0.5) * 0.048 + V::Y * hub_y;
                            let end = radial(a + d * 1.45) * (RIM_R - 0.014) + V::Y * lip_y;
                            m.rod(ALLOY, h0, end, 0.012, 0.0085, 6);
                        }
                    }
                }
            }

            // Recessed center hub bowl, emblem cap & 5 chrome lug bolts in dark pockets!
            m.disc(ALLOY, V::Y * (hub_y - 0.006), 0.066, 0.028, 20);
            m.disc(TRIM, V::Y * (hub_y + 0.010), 0.032, 0.008, 16);
            m.ring(CHROME, V::Y * (hub_y + 0.014), 0.028, 0.0025, 16);
            m.disc(CREST_GOLD, V::Y * (hub_y + 0.015), 0.009, 0.003, 10);
            if !m.distant {
                for j in 0..5 {
                    let q = radial(j as f32 * TAU / 5. + 0.31) * 0.047;
                    m.disc(GAP, q + V::Y * (hub_y + 0.008), 0.0095, 0.005, 8);
                    m.disc(CHROME, q + V::Y * (hub_y + 0.009), 0.0062, 0.008, 6);
                }
                // Metal valve stem with black cap seated in the inner rim drop-well!
                let v_dir = radial(0.68);
                let v_base = v_dir * (RIM_R - 0.015) + V::Y * (WHEEL_OUT - 0.028);
                let v_tip = v_dir * (RIM_R - 0.034) + V::Y * (WHEEL_OUT - 0.008);
                m.rod(CHROME, v_base, v_tip, 0.0036, 0.0030, 6);
                m.disc(SEAL, v_tip, 0.0042, 0.007, 6);
            }
        });
    }

    /// Ground contact shadow card sitting 7mm above y = 0; `car_shadow_pixel` evaluates
    /// an exact rounded chassis + 4-tyre contact SDF and fades out cleanly when levitated.
    fn contact_shadow(&self, m: &mut Model) {
        let hw = 1.48;
        let hl = 2.75;
        let y = 0.007;
        let ax = self.axle;
        let verts = [
            Vertex {
                position: [-hw, y, hl],
                normal: [0., 1., 0.],
                uv: [ax, 0.],
            },
            Vertex {
                position: [hw, y, hl],
                normal: [0., 1., 0.],
                uv: [ax, 0.],
            },
            Vertex {
                position: [-hw, y, -hl],
                normal: [0., 1., 0.],
                uv: [ax, 1.],
            },
            Vertex {
                position: [hw, y, -hl],
                normal: [0., 1., 0.],
                uv: [ax, 1.],
            },
        ];
        m.append(CAR_SHADOW, &verts, &[0, 1, 2, 2, 1, 3]);
    }
}

/// Draw crisp embossed stroke characters on the licence plate (no more `|||||||` bars!).
fn draw_glyph(m: &mut Model, ch: char, cx: f32, cy: f32, z: f32, w: f32, h: f32) {
    let hw = w * 0.5;
    let hh = h * 0.5;
    let r = 0.0042;
    let mut seg = |x0: f32, y0: f32, x1: f32, y1: f32| {
        m.rod(
            GAP,
            v(cx + x0 * hw, cy + y0 * hh, z),
            v(cx + x1 * hw, cy + y1 * hh, z),
            r,
            r,
            5,
        );
    };
    let strokes: &[(f32, f32, f32, f32)] = match ch {
        'A' => &[
            (-1., -1., 0., 1.),
            (1., -1., 0., 1.),
            (-0.6, -0.1, 0.6, -0.1),
        ],
        'B' => &[
            (-0.9, -1., -0.9, 1.),
            (-0.9, 1., 0.7, 1.),
            (0.7, 1., 0.9, 0.5),
            (0.9, 0.5, 0.6, 0.05),
            (-0.9, 0.05, 0.7, 0.05),
            (0.7, 0.05, 0.95, -0.5),
            (0.95, -0.5, 0.7, -1.),
            (-0.9, -1., 0.7, -1.),
        ],
        'C' => &[
            (0.9, 0.7, 0.4, 1.),
            (0.4, 1., -0.6, 1.),
            (-0.6, 1., -0.9, 0.5),
            (-0.9, 0.5, -0.9, -0.5),
            (-0.9, -0.5, -0.6, -1.),
            (-0.6, -1., 0.4, -1.),
            (0.4, -1., 0.9, -0.7),
        ],
        'D' => &[
            (-0.9, -1., -0.9, 1.),
            (-0.9, 1., 0.4, 1.),
            (0.4, 1., 0.9, 0.5),
            (0.9, 0.5, 0.9, -0.5),
            (0.9, -0.5, 0.4, -1.),
            (-0.9, -1., 0.4, -1.),
        ],
        'E' => &[
            (-0.9, -1., -0.9, 1.),
            (-0.9, 1., 0.9, 1.),
            (-0.9, 0.0, 0.6, 0.0),
            (-0.9, -1., 0.9, -1.),
        ],
        'G' => &[
            (0.9, 0.7, 0.4, 1.),
            (0.4, 1., -0.6, 1.),
            (-0.6, 1., -0.9, 0.5),
            (-0.9, 0.5, -0.9, -0.5),
            (-0.9, -0.5, -0.6, -1.),
            (-0.6, -1., 0.7, -1.),
            (0.7, -1., 0.9, -0.5),
            (0.9, -0.5, 0.9, 0.0),
            (0.1, 0.0, 0.9, 0.0),
        ],
        'H' => &[
            (-0.9, -1., -0.9, 1.),
            (0.9, -1., 0.9, 1.),
            (-0.9, 0., 0.9, 0.),
        ],
        'K' => &[
            (-0.9, -1., -0.9, 1.),
            (-0.9, 0., 0.9, 1.),
            (-0.3, 0.3, 0.9, -1.),
        ],
        'L' => &[(-0.9, 1., -0.9, -1.), (-0.9, -1., 0.9, -1.)],
        'M' => &[
            (-0.95, -1., -0.95, 1.),
            (-0.95, 1., 0., -0.1),
            (0., -0.1, 0.95, 1.),
            (0.95, 1., 0.95, -1.),
        ],
        'N' => &[
            (-0.9, -1., -0.9, 1.),
            (-0.9, 1., 0.9, -1.),
            (0.9, -1., 0.9, 1.),
        ],
        'R' => &[
            (-0.9, -1., -0.9, 1.),
            (-0.9, 1., 0.6, 1.),
            (0.6, 1., 0.9, 0.5),
            (0.9, 0.5, 0.6, 0.05),
            (-0.9, 0.05, 0.6, 0.05),
            (0.1, 0.05, 0.9, -1.),
        ],
        'S' => &[
            (0.8, 0.8, 0.4, 1.),
            (0.4, 1., -0.6, 1.),
            (-0.6, 1., -0.9, 0.55),
            (-0.9, 0.55, -0.5, 0.08),
            (-0.5, 0.08, 0.5, -0.08),
            (0.5, -0.08, 0.9, -0.55),
            (0.9, -0.55, 0.5, -1.),
            (0.5, -1., -0.6, -1.),
            (-0.6, -1., -0.9, -0.75),
        ],
        'T' => &[(-0.95, 1., 0.95, 1.), (0., 1., 0., -1.)],
        'V' => &[(-0.95, 1., 0., -1.), (0., -1., 0.95, 1.)],
        '0' => &[
            (-0.6, 1., 0.6, 1.),
            (0.6, 1., 0.9, 0.6),
            (0.9, 0.6, 0.9, -0.6),
            (0.9, -0.6, 0.6, -1.),
            (0.6, -1., -0.6, -1.),
            (-0.6, -1., -0.9, -0.6),
            (-0.9, -0.6, -0.9, 0.6),
            (-0.9, 0.6, -0.6, 1.),
        ],
        '1' => &[
            (-0.4, 0.65, 0.1, 1.),
            (0.1, 1., 0.1, -1.),
            (-0.5, -1., 0.7, -1.),
        ],
        '2' => &[
            (-0.8, 0.65, -0.4, 1.),
            (-0.4, 1., 0.5, 1.),
            (0.5, 1., 0.9, 0.55),
            (0.9, 0.55, -0.9, -1.),
            (-0.9, -1., 0.9, -1.),
        ],
        '3' => &[
            (-0.8, 0.75, -0.3, 1.),
            (-0.3, 1., 0.6, 1.),
            (0.6, 1., 0.9, 0.55),
            (0.9, 0.55, 0.4, 0.05),
            (-0.2, 0.05, 0.4, 0.05),
            (0.4, 0.05, 0.9, -0.5),
            (0.9, -0.5, 0.5, -1.),
            (0.5, -1., -0.5, -1.),
            (-0.5, -1., -0.85, -0.7),
        ],
        '4' => &[
            (-0.8, 1., -0.8, -0.05),
            (-0.8, -0.05, 0.9, -0.05),
            (0.55, 1., 0.55, -1.),
        ],
        '5' => &[
            (0.85, 1., -0.8, 1.),
            (-0.8, 1., -0.8, 0.1),
            (-0.8, 0.1, 0.5, 0.1),
            (0.5, 0.1, 0.9, -0.35),
            (0.9, -0.35, 0.5, -1.),
            (0.5, -1., -0.6, -1.),
            (-0.6, -1., -0.85, -0.7),
        ],
        '6' => &[
            (0.7, 0.9, 0.1, 1.),
            (0.1, 1., -0.6, 0.7),
            (-0.6, 0.7, -0.9, 0.0),
            (-0.9, 0.0, -0.9, -0.65),
            (-0.9, -0.65, -0.5, -1.),
            (-0.5, -1., 0.5, -1.),
            (0.5, -1., 0.9, -0.55),
            (0.9, -0.55, 0.5, -0.05),
            (0.5, -0.05, -0.85, -0.05),
        ],
        '7' => &[(-0.9, 1., 0.9, 1.), (0.9, 1., -0.25, -1.)],
        '8' => &[
            (-0.5, 1., 0.5, 1.),
            (0.5, 1., 0.85, 0.55),
            (0.85, 0.55, 0.5, 0.05),
            (-0.5, 0.05, 0.5, 0.05),
            (-0.5, 0.05, -0.85, 0.55),
            (-0.85, 0.55, -0.5, 1.),
            (0.5, 0.05, 0.9, -0.5),
            (0.9, -0.5, 0.5, -1.),
            (0.5, -1., -0.5, -1.),
            (-0.5, -1., -0.9, -0.5),
            (-0.9, -0.5, -0.5, 0.05),
        ],
        '9' => &[
            (-0.7, -0.9, -0.1, -1.),
            (-0.1, -1., 0.6, -0.7),
            (0.6, -0.7, 0.9, 0.0),
            (0.9, 0.0, 0.9, 0.65),
            (0.9, 0.65, 0.5, 1.),
            (0.5, 1., -0.5, 1.),
            (-0.5, 1., -0.9, 0.55),
            (-0.9, 0.55, -0.5, 0.05),
            (-0.5, 0.05, 0.85, 0.05),
        ],
        _ => &[(0., -1., 0., 1.)],
    };
    for &(x0, y0, x1, y1) in strokes {
        seg(x0, y0, x1, y1);
    }
}

pub(crate) fn vehicle(m: &mut Model, seed: u32, f: Form) {
    let car = Car::new(seed, f);
    m.solid(v(0., 0.506, 0.), v(f.width, 1.012, f.depth));
    m.solid(v(0., 1.047, -0.249), v(1.67, car.roof - 0.695, 2.56));
    car.shell(m)
}
