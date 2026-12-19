// SPDX-License-Identifier: MPL-2.0
//! Standalone 5.6 release trees adapted from Dot's historical class layouts.
use super::{RELEASE_2017, RELEASE_2018_3, TypeNode, TypeTree, parse};

fn position(tree: &TypeTree, name: &str) -> usize {
    tree.nodes
        .iter()
        .position(|n| n.level == 1 && n.name == name)
        .expect("field in the checked-in release template")
}

fn remove(tree: &mut TypeTree, name: &str) {
    let start = position(tree, name);
    let end = tree.nodes[start + 1..]
        .iter()
        .position(|n| n.level == 1)
        .map_or(tree.nodes.len(), |offset| start + 1 + offset);
    tree.nodes.drain(start..end);
}

fn trailing_flag(tree: &mut TypeTree, name: &str) {
    tree.nodes.push(TypeNode {
        level: 1,
        type_name: "bool".into(),
        name: name.into(),
        byte_size: 1,
        is_array: false,
        meta_flag: 0,
    });
}

pub(super) fn layouts() -> Vec<(i32, TypeTree)> {
    let managers = [
        5, 13, 45, 78, 92, 94, 98, 109, 116, 131, 132, 141, 142, 147, 149, 155, 184, 200, 240, 241,
        243, 245, 258, 272, 273, 290, 300, 301, 303,
    ];
    let scene = [
        1, 4, 20, 33, 49, 61, 65, 81, 102, 104, 111, 115, 124, 223, 224, 225,
    ];
    let mut out = Vec::new();
    for (table, classes) in [
        (RELEASE_2017, managers.as_slice()),
        (RELEASE_2018_3, scene.as_slice()),
    ] {
        for (class, mut tree) in parse(table) {
            if !classes.contains(&class) {
                continue;
            }
            match class {
                20 => {
                    let start = position(&tree, "m_projectionMatrixMode");
                    let end = position(&tree, "m_NormalizedViewPortRect");
                    tree.nodes.drain(start..end);
                    remove(&mut tree, "m_AllowDynamicResolution");
                    trailing_flag(&mut tree, "m_StereoMirrorMode");
                    tree.nodes[0].byte_size -= 28;
                }
                49 | 109 => {
                    let mut path =
                        tree.nodes[position(&tree, "m_Name")..position(&tree, "m_Script")].to_vec();
                    path[0].name = "m_PathName".into();
                    tree.nodes.extend(path);
                }
                104 => {
                    remove(&mut tree, "m_UseRadianceAmbientProbe");
                    tree.nodes[0].byte_size -= 1;
                }
                115 => trailing_flag(&mut tree, "m_IsEditorScript"),
                116 => remove(&mut tree, "m_AssemblyTypes"),
                142 => {
                    for field in ["m_ExplicitDataLayout", "m_SceneHashes", "m_PathFlags"] {
                        remove(&mut tree, field);
                    }
                }
                _ => {}
            }
            if class != 184 {
                // Standalone 5.6 aligns strings and Substance package bytes.
                for i in 1..tree.nodes.len() {
                    if tree.nodes[i].is_array && tree.nodes[i - 1].type_name != "string" {
                        tree.nodes[i].meta_flag &= !0x4000;
                    }
                }
            }
            out.push((class, tree));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use crate::SerializedFile;
    use anyhow::{Context, Result, ensure};
    use std::{path::PathBuf, sync::Arc};

    #[test]
    #[ignore = "set UNITY_LEGACY_DATA to an original 5.6.2f1 or 5.6.7f1 stripped Win64 _Data"]
    fn stripped_unity_56_decodes_scene_layouts() -> Result<()> {
        let path = PathBuf::from(std::env::var_os("UNITY_LEGACY_DATA").context("fixture path")?);
        let bytes = std::fs::read(path.join("level0"))?;
        let file = SerializedFile::open(Arc::new(crysirror_core::service::MemoryAssetReader(
            bytes.into(),
        )))?;
        ensure!(
            matches!(file.unity_version.as_str(), "5.6.2f1" | "5.6.7f1"),
            "unexpected version"
        );
        let trees = super::super::for_version(&file.unity_version);
        for class in [1, 4, 104] {
            let tree = &trees
                .iter()
                .find(|(id, _)| *id == class)
                .context("built-in class")?
                .1;
            let mut decoded = 0;
            for object in file.objects.iter().filter(|info| info.class_id == class) {
                ensure!(
                    file.tree(object).is_none(),
                    "class {class} fixture embeds a tree"
                );
                tree.decode(&file.bytes(object)?)
                    .with_context(|| format!("class {class}, object {}", object.path_id))?;
                decoded += 1;
            }
            ensure!(decoded > 0, "no stripped object of class {class}");
        }
        Ok(())
    }
}
