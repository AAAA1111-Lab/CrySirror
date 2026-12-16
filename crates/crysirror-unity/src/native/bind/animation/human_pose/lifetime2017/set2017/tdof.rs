// SPDX-License-Identifier: MPL-2.0
//! The stock 2017 forward TDoF pass for the public HumanPose overload.
use super::GatheredLocal;

// UnityPlayer 10EB260 and 10EB2C0. These are native anatomical role
// ordinals and the first table's order is significant.
const CHEST: usize = 8;
const ORDER: [usize; 21] = [
    7, 8, 9, 10, 11, 1, 3, 5, 20, 2, 4, 6, 21, 12, 14, 16, 18, 13, 15, 17, 19,
];
const ANCESTOR: [usize; 22] = [
    0, 0, 0, 1, 2, 3, 4, 0, 7, 8, 9, 10, 9, 9, 12, 13, 14, 15, 16, 17, 5, 6,
];

// The original AvatarBuilder fixtures cover direct pairs plus 1–2
// unmapped axis-less transforms between spine and chest. Other indirect
// anatomical paths still reject; this is not generalized retargeting.
fn between(
    role: usize,
    parents: &[i32],
    roles: &[i32; 25],
    axes: &[Option<super::Axes>],
) -> Option<([usize; 2], usize)> {
    let target = usize::try_from(roles[role]).ok()?;
    let reference = usize::try_from(roles[ANCESTOR[role]]).ok()?;
    if *parents.get(reference)? < 0 {
        return None;
    }
    let mut back = [0; 2];
    let mut n = 0;
    let mut cursor = target;
    loop {
        let parent = usize::try_from(*parents.get(cursor)?).ok()?;
        if parent == reference {
            return Some((back, n));
        }
        if role != CHEST || parent >= cursor || axes.get(parent)?.is_some() {
            return None;
        }
        *back.get_mut(n)? = parent;
        n += 1;
        cursor = parent;
    }
}

pub(super) fn matches_supported_profile(
    parents: &[i32],
    roles: &[i32; 25],
    axes: &[Option<super::Axes>],
) -> bool {
    ORDER
        .into_iter()
        .all(|role| between(role, parents, roles, axes).is_some())
        // No unrelated axis-less compact chain is added by this tranche.
        && between(CHEST, parents, roles, axes).is_some_and(|(links, n)| {
            axes.iter().enumerate().skip(1).all(|(i, x)| x.is_some() || links[..n].contains(&i))
        })
}

pub(super) fn apply_public_rest_offsets(
    pose: &mut [GatheredLocal],
    authored: &[GatheredLocal],
    parents: &[i32],
    roles: &[i32; 25],
    axes: &[Option<super::Axes>],
) -> Option<()> {
    // The public wrapper's 1DB8A0 initializes all 21 hidden 4-float offset
    // vectors to zero; it copies only the body pose and 95 public muscles.
    // The offset contribution at 1E72E9 remains zero, but its bounded TRS
    // conversion is still executed on actual authored hierarchy transforms.
    for r in ORDER {
        let n = roles[r] as usize;
        let anchor = roles[ANCESTOR[r]] as usize;
        let (links, count) = between(r, parents, roles, axes)?;
        // 1E70BE sets the reference's parent-world row to identity.
        // 1EAE80 then visits the actual chain in parent-first order.
        // 1EB510 inverts relative to the child's immediate parent world,
        // which is distinct from the role-reference world when indirect.
        let mut parent = *pose.get(anchor)?;
        for &n in links[..count].iter().rev() {
            parent = relative_compose(parent, *pose.get(n)?);
        }
        let child = GatheredLocal {
            translation: authored.get(n)?.translation,
            ..*pose.get(n)?
        };
        let world = relative_compose(parent, child);
        // 1EB510 writes the local of this child, never of the reference.
        let q = parent.rotation.conjugate();
        let next = GatheredLocal {
            translation: (q * (world.translation - parent.translation)) / parent.scale,
            rotation: q * world.rotation,
            scale: world.scale / parent.scale,
        };
        if !super::valid_trs(next) {
            return None;
        }
        pose[n] = next;
    }
    Some(())
}

fn relative_compose(parent: GatheredLocal, child: GatheredLocal) -> GatheredLocal {
    GatheredLocal {
        translation: parent.translation + parent.rotation * (parent.scale * child.translation),
        rotation: parent.rotation * child.rotation,
        scale: parent.scale * child.scale,
    }
}
