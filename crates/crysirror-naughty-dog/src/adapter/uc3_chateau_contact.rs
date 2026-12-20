// SPDX-License-Identifier: MPL-2.0
//! BCAS25009's ordinary free-move NPC class pass, initially scoped to
//! the mounted Chateau #4 standing EuroThug whose root locator is proven.
use anyhow::{Context, Result, ensure};
use crysirror_physics::{Pose, Shape, ShapeQuery, decompose_transform};
use glam::{Mat4, Quat, Vec3};

pub(super) const GUARD: u32 = 0x93f6_b49e;
pub(super) const MODULE: &str = "characters-collision-settings";

#[derive(Clone, Copy)]
pub(super) struct RootShape {
    offset: Vec3,
    rotation: Quat,
    radius: f32,
    length: f32,
}

impl RootShape {
    pub(super) fn read(raw: &[u8]) -> Result<Self> {
        use crate::dc::{Dc, sid};
        let mut dc = Dc::default();
        let m = dc.load(sid(MODULE), raw)?.clone();
        ensure!(dc.uc3 && !dc.uc1, "not UC3 character collision settings");
        let row = m
            .entries
            .iter()
            .find(|(id, _)| *id == sid("*npc-collision-settings*"))
            .map(|(_, p)| *p)
            .context("NPC collision settings export")?;
        let inside = |p: u32, n: u32| {
            p.checked_sub(m.base)
                .and_then(|x| x.checked_add(n))
                .is_some_and(|x| x <= m.len)
        };
        let kind = row.checked_sub(4).context("NPC collision settings type")?;
        ensure!(
            inside(kind, 12) && dc.mem.u32(kind)? == 0xeafb_9f69 && dc.mem.u32(row)? == 11,
            "unrecognized NPC collision profile"
        );
        let start = dc.mem.u32(row + 4)?;
        ensure!(
            inside(start, 11 * 64),
            "NPC collision settings rows outside module"
        );
        let p = start + 10 * 64;
        let label = dc.mem.u32(p + 0x30)?;
        ensure!(
            inside(label, 5)
                && dc.mem.cstr(label)? == "root"
                && dc.mem.u32(p + 0x34)? == sid("root"),
            "unresolved stock animated root locator"
        );
        let offset = Vec3::new(dc.mem.f32(p)?, dc.mem.f32(p + 4)?, dc.mem.f32(p + 8)?);
        let rotation = Quat::from_xyzw(
            dc.mem.f32(p + 16)?,
            dc.mem.f32(p + 20)?,
            dc.mem.f32(p + 24)?,
            dc.mem.f32(p + 28)?,
        );
        let radius = dc.mem.f32(p + 0x20)?;
        let length = dc.mem.f32(p + 0x24)?;
        ensure!(
            offset.is_finite()
                && dc.mem.f32(p + 12)? == 1.
                && rotation.is_finite()
                && (rotation.length_squared() - 1.).abs() < 1e-4
                && radius == 0.5
                && length == 1.,
            "unqualified stock root shape"
        );
        Ok(Self {
            offset,
            rotation: rotation.normalize(),
            radius,
            length,
        })
    }
    pub(super) fn bind(self, body: Mat4) -> Result<ShapeQuery> {
        let (root, scale) = decompose_transform(body)?;
        ensure!(
            scale.abs_diff_eq(Vec3::ONE, 1e-4),
            "nonrigid standing NPC locator"
        );
        let shape = Shape::Capsule {
            radius: self.radius,
            half_height: self.length * 0.5,
        };
        ShapeQuery::new(
            &shape,
            Pose {
                translation: root.translation + root.rotation * self.offset,
                rotation: (root.rotation * self.rotation).normalize(),
            },
        )
    }
}

/// 91D5F4 seeds the first origin +.5m for a stock unit-scale ordinary
/// Player. 3E1A54→3E0BE8 carries that sphere and a second one +.8 above.
/// Their hit positions/normals are compared by fraction, not actor distance.
/// The admitted horizontal response 91DB8C + 91DD20→91DF68 keeps the
/// remaining travel length along the contact tangent, at most 5 queries.
pub(super) fn move_against_pose(
    guard: &ShapeQuery,
    foot: Vec3,
    delta: Vec3,
) -> Result<(Vec3, bool)> {
    if delta.y != 0. || delta.length_squared() < 1e-12 {
        return Ok((delta, false));
    }
    let mut moved = Vec3::ZERO;
    let mut remaining = delta;
    let mut contacted = false;
    for _ in 0..5 {
        let len = remaining.length();
        if len < 1e-6 {
            break;
        }
        let mut earliest: Option<(f32, Vec3)> = None;
        for height in [0.5, 1.3] {
            let ball = ShapeQuery::new(
                &Shape::Ball { radius: 0.5 },
                Pose::at(foot + moved + Vec3::Y * height),
            )?;
            let hit = if let Some((normal, _)) = ball.separation(guard)? {
                // Already touching an actual posed collider: allow movement
                // away. Do not displace or shove either entity out by fiat.
                Some((0., normal))
            } else {
                ball.sweep(remaining, len, guard)?
                    .map(|h| (h.distance, h.normal))
            };
            if let Some((distance, normal)) = hit
                && normal.dot(remaining) < -1e-6
                && earliest.is_none_or(|(old, _)| distance < old)
            {
                earliest = Some((distance, normal));
            }
        }
        let Some((distance, normal)) = earliest else {
            return Ok((moved + remaining, contacted));
        };
        contacted = true;
        // The observed upright horizontal capsule response only. Sloped
        // cap/jump/special-role projection has not yet been adjudicated.
        let Some(normal) = normal.with_y(0.).try_normalize() else {
            return Ok((moved, contacted));
        };
        let fraction = (distance / len).clamp(0., 1.);
        moved += remaining * fraction;
        let until_end = remaining * (1. - fraction);
        let tangent = until_end - normal * until_end.dot(normal);
        let Some(direction) = tangent
            .try_normalize()
            .filter(|_| tangent.length_squared() > 1e-12)
        else {
            return Ok((moved, contacted));
        };
        remaining = direction * until_end.length();
    }
    Ok((moved, contacted))
}

#[test]
fn uc3_chateau_ordinary_capsule_keeps_native_tangent_and_never_pushes_away() -> Result<()> {
    let guard = ShapeQuery::new(
        &Shape::Capsule {
            radius: 0.5,
            half_height: 0.5,
        },
        Pose::at(Vec3::Y * 1.0671),
    )?;
    let (front, hit) = move_against_pose(&guard, Vec3::X * 1.1, -Vec3::X * 0.3)?;
    // Our convex cast converges conservatively to the wall (within 1 mm).
    // The native response must stop at the returned hit, never cross it.
    assert!(
        hit && front.y == 0. && front.z == 0. && (-0.100001..=-0.099).contains(&front.x),
        "{front:?}"
    );
    let leave = Vec3::X * 0.2;
    assert_eq!(
        move_against_pose(&guard, Vec3::X * 0.9, leave)?,
        (leave, false)
    );
    let (glance, hit) = move_against_pose(&guard, Vec3::X * 0.9, Vec3::new(-0.1, 0., 0.05))?;
    assert!(
        hit && glance.abs_diff_eq(Vec3::Z * 0.1f32.hypot(0.05), 1e-5),
        "{glance:?}"
    );
    assert_eq!(
        move_against_pose(&guard, Vec3::X * 0.9, Vec3::ZERO)?,
        (Vec3::ZERO, false)
    );
    Ok(())
}
