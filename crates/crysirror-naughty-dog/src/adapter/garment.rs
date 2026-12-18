// SPDX-License-Identifier: MPL-2.0
//! UC3 separate cloth foreground packages. Bind the authored kinematic
//! anchors to the animated owner. Loose FMA particles use interpolated
//! anchor weights until the cloth collision stream drives their positions.
use super::{ArchiveMount, AssetReader, Directory, PACKAGE_LIMIT, Session, VfsProvider};
use crate::{
    mesh::{Loaded, Mesh},
    scene,
    skeleton::Skeleton,
};
use anyhow::{Context, Result, ensure};
use glam::Vec3;
use std::{collections::BTreeMap, sync::Arc};

pub(super) struct Layer {
    pub meshes: Vec<Mesh>,
    pub reader: Arc<dyn AssetReader>,
    pub directory: Directory,
}

pub(super) fn load(
    session: &Session,
    art: &str,
    owner: &[Mesh],
    rig: &Skeleton,
) -> Result<Option<Layer>> {
    let packages = session
        .plan
        .iter()
        .flat_map(|p| &p.levels)
        .filter_map(|id| session.all_levels.get(id))
        .flat_map(|l| &l.actors);
    find(
        &session.actors,
        art,
        owner,
        rig,
        packages.map(String::as_str),
    )
}

fn find<'a>(
    actors: &ArchiveMount,
    art: &str,
    owner: &[Mesh],
    rig: &Skeleton,
    packages: impl Iterator<Item = &'a str>,
) -> Result<Option<Layer>> {
    let Some((family, variant)) = art.split_once('-') else {
        return Ok(None);
    };
    let prefix = format!("{family}-cloth-");
    let mut names: Vec<_> = packages.filter(|n| n.starts_with(&prefix)).collect();
    names.sort_unstable();
    names.dedup();
    let mut layer = None;
    for base in names.iter().filter_map(|n| n.strip_suffix("-base")) {
        // Only the active level's manifest can supply the pair. Resolve
        // the optional dirt variant before consulting the material name.
        let name = match variant.split_once("-dirt-") {
            Some((_, suffix)) => format!("{base}-dirt-{suffix}"),
            None => base.to_owned(),
        };
        if !names.contains(&name.as_str()) || !actors.exists(&format!("{name}.pak")) {
            continue;
        }
        let reader = actors.open(&format!("{name}.pak"))?;
        let data = Loaded::read(reader.as_ref(), PACKAGE_LIMIT)?;
        if !data
            .directory
            .items
            .iter()
            .any(|i| i.kind == "COLLISION_DATA_CLOTH")
        {
            continue;
        }
        let mut meshes = scene::section_meshes(&data, &data.directory, &name)?;
        if !meshes.iter().flat_map(|m| &m.groups).any(|coat| {
            owner.iter().flat_map(|m| &m.groups).any(|body| {
                coat.material.name.starts_with("objects/characters/")
                    && coat.material.name == body.material.name
            })
        }) {
            continue;
        }
        ensure!(layer.is_none(), "ambiguous cloth for {art}");
        let source = actors.open(&format!("{base}-base.pak"))?;
        let hierarchy = Loaded::read(source.as_ref(), PACKAGE_LIMIT)?;
        let cloth = crate::skeleton::of_package(&hierarchy)?.context("missing cloth skeleton")?;
        bind(&mut meshes, &cloth, rig)?;
        scene::place_art_group(&mut meshes);
        layer = Some(Layer {
            meshes,
            reader,
            directory: data.directory,
        });
    }
    Ok(layer)
}

fn bind(meshes: &mut [Mesh], cloth: &Skeleton, owner: &Skeleton) -> Result<()> {
    let suffix = cloth
        .names
        .first()
        .and_then(|v| v.strip_prefix("root_"))
        .context("cloth root")?;
    let suffix = format!("_{suffix}");
    let map: Vec<_> = cloth
        .names
        .iter()
        .map(|s| {
            let name = s.strip_suffix(&suffix)?;
            owner
                .names
                .iter()
                .position(|n| n == name)
                .and_then(|j| u16::try_from(j).ok())
        })
        .collect();
    let mut anchors = Vec::new();
    for f in meshes.iter().flat_map(|m| &m.fragments) {
        ensure!(
            f.skin.len() == f.positions.len(),
            "incomplete cloth weights"
        );
        for (&p, skin) in f.positions.iter().zip(&f.skin) {
            let bound: Vec<_> = skin
                .iter()
                .filter_map(|&(i, w)| Some((map.get(i as usize).copied().flatten()?, w)))
                .collect();
            let sum: f32 = bound.iter().map(|(_, w)| w).sum();
            if sum > 0.5 {
                anchors.push((Vec3::from(p), bound, sum));
            }
        }
    }
    ensure!(!anchors.is_empty(), "cloth has no shared joints");
    // Compute one set of weights per simulation point. Adjacent fragments
    // referencing the same point must not separate when an arm moves.
    let mut loose = vec![Vec::new(); map.len()];
    let mut centers = vec![(Vec3::ZERO, 0.0f32); map.len()];
    for f in meshes.iter().flat_map(|m| &m.fragments) {
        for (&p, skin) in f.positions.iter().zip(&f.skin) {
            for &(j, w) in skin {
                let (v, total) = centers.get_mut(j as usize).context("cloth joint index")?;
                *v += Vec3::from(p) * w;
                *total += w;
            }
        }
    }
    for (index, (sum, weight)) in centers.into_iter().enumerate() {
        if map[index].is_some() || weight <= 0. {
            continue;
        }
        let point = sum / weight;
        let mut near = [(f32::INFINITY, 0); 8];
        for (i, (p, _, _)) in anchors.iter().enumerate() {
            let d = p.distance_squared(point);
            if d < near[7].0 {
                let at = near.partition_point(|&(v, _)| v <= d);
                near[at..].rotate_right(1);
                near[at] = (d, i);
            }
        }
        let mut mix = BTreeMap::new();
        let mut total = 0.;
        for (d, i) in near.into_iter().filter(|(d, _)| d.is_finite()) {
            let scale = 1. / d.max(0.000001);
            total += scale;
            for &(j, w) in &anchors[i].1 {
                *mix.entry(j).or_insert(0.) += scale * w / anchors[i].2;
            }
        }
        loose[index] = mix.into_iter().map(|(j, w)| (j, w / total)).collect();
    }
    for f in meshes.iter_mut().flat_map(|m| &mut m.fragments) {
        for skin in &mut f.skin {
            let mut weights = BTreeMap::new();
            for &(j, w) in skin.iter() {
                if let Some(k) = map[j as usize] {
                    *weights.entry(k).or_insert(0.) += w;
                } else {
                    for &(k, v) in &loose[j as usize] {
                        *weights.entry(k).or_insert(0.) += v * w;
                    }
                }
            }
            *skin = weights.into_iter().filter(|(_, w)| *w > 0.).collect();
            ensure!(!skin.is_empty(), "unbound cloth vertex");
        }
    }
    Ok(())
}

#[cfg(all(test, feature = "runtime"))]
#[test]
#[ignore = "requires UC3 actor33.psarc"]
fn uc3_disc_cloth_uses_owners_rig_and_variant() -> Result<()> {
    let base = std::path::PathBuf::from(std::env::var("ND_UC3_MAIN")?);
    let actors = super::tests::installed_archive_at(&base, "uc3-coat", "actor33.psarc")?;
    for (body, rig, coat) in [
        ("hero-london", "proto", "hero-cloth-suit"),
        ("sullivan-london", "sullivan-base", "sullivan-cloth-london"),
    ] {
        let read =
            |name: &str| Loaded::read(actors.open(&format!("{name}.pak"))?.as_ref(), PACKAGE_LIMIT);
        let data = read(body)?;
        let meshes = scene::meshes_of(&data, &data.directory)?;
        let skeleton = crate::skeleton::of_package(&read(rig)?)?.unwrap();
        let bank = [
            format!("{coat}-base"),
            coat.to_string(),
            format!("{coat}-dirt-01"),
        ];
        let layer = find(
            &actors,
            body,
            &meshes,
            &skeleton,
            bank.iter().map(String::as_str),
        )?
        .context("no garment")?;
        assert!(layer.directory.items.iter().any(|i| i.name == coat));
        let mut bones = std::collections::HashSet::new();
        for f in layer.meshes.iter().flat_map(|m| &m.fragments) {
            for vertex in &f.skin {
                assert!((vertex.iter().map(|(_, w)| w).sum::<f32>() - 1.).abs() < 0.03);
                for &(id, _) in vertex {
                    bones.insert(skeleton.names[id as usize].as_str());
                }
            }
        }
        assert!(
            bones.contains("spinec") && bones.contains("l_elbow") && bones.contains("r_elbow"),
            "{bones:?}"
        );
    }
    Ok(())
}
