// SPDX-License-Identifier: MPL-2.0
//! Standalone Unity 5 release trees adapted from Dot's historical class layouts.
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

fn node(level: u8, ty: &str, name: &str, byte_size: i32) -> TypeNode {
    TypeNode {
        level,
        type_name: ty.into(),
        name: name.into(),
        byte_size,
        is_array: ty == "Array",
        meta_flag: 0,
    }
}

fn component_pairs(tree: &mut TypeTree) {
    let pair = tree
        .nodes
        .iter()
        .position(|n| n.type_name == "ComponentPair")
        .expect("ComponentPair in the checked-in GameObject template");
    tree.nodes[pair] = node(3, "pair", "data", 16);
    tree.nodes[pair + 1].name = "second".into();
    tree.nodes.insert(pair + 1, node(4, "int", "first", 4));
}

pub(super) fn layouts(version: &str) -> Option<Vec<(i32, TypeTree)>> {
    let minor = match version {
        "5.0.4f1" => 0,
        "5.1.5f1" => 1,
        "5.2.5f1" => 2,
        "5.3.8f2" => 3,
        "5.4.6f3" => 4,
        "5.6.2f1" | "5.6.7f1" => 6,
        _ => return None,
    };
    let mut managers = vec![
        13, 45, 78, 92, 94, 98, 109, 116, 131, 132, 141, 142, 147, 149, 155, 184, 200, 243, 245,
        272, 273, 290, 300, 301, 303,
    ];
    let mut scene = vec![1, 4, 20, 33, 49, 65, 81, 102, 104, 111, 115, 124, 224, 225];
    if minor < 3 {
        // Only the streamed class layouts proven in the earlier Win64 Players.
        managers.clear();
        scene.retain(|class| matches!(class, 1 | 4 | 20 | 49 | 115));
    }
    if minor >= 4 {
        managers.extend([240, 241]);
    }
    if minor == 6 {
        managers.extend([5, 258]);
        scene.extend([61, 223]);
    }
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
                1 if minor < 6 => component_pairs(&mut tree),
                20 => {
                    let start = position(&tree, "m_projectionMatrixMode");
                    let end = position(&tree, "m_NormalizedViewPortRect");
                    tree.nodes.drain(start..end);
                    remove(&mut tree, "m_AllowDynamicResolution");
                    if minor > 0 {
                        tree.nodes.push(node(1, "bool", "m_StereoMirrorMode", 1));
                    } else {
                        remove(&mut tree, "m_TargetEye");
                        tree.nodes[0].byte_size -= 5;
                    }
                    tree.nodes[0].byte_size -= 28;
                    if minor < 6 {
                        remove(&mut tree, "m_AllowMSAA");
                        remove(&mut tree, "m_ForceIntoRT");
                        tree.nodes[0].byte_size -= 2;
                    }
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
                    if minor < 6 {
                        remove(&mut tree, "m_SubtractiveShadowColor");
                        tree.nodes[0].byte_size -= 16;
                    }
                    if minor == 3 {
                        remove(&mut tree, "m_IndirectSpecularColor");
                        tree.nodes[0].byte_size -= 16;
                    }
                }
                115 => tree.nodes.push(node(1, "bool", "m_IsEditorScript", 1)),
                116 => remove(&mut tree, "m_AssemblyTypes"),
                141 if minor < 6 => {
                    remove(&mut tree, "buildTags");
                    remove(&mut tree, "buildGUID");
                    for entry in &mut tree.nodes {
                        if entry.type_name == "Type*" && entry.name == "first" {
                            entry.type_name = "int".into();
                        }
                    }
                    if minor == 3 {
                        remove(&mut tree, "enabledVRDevices");
                    }
                }
                142 => {
                    for field in ["m_ExplicitDataLayout", "m_SceneHashes", "m_PathFlags"] {
                        remove(&mut tree, field);
                    }
                    if minor == 4 {
                        let at = position(&tree, "m_RuntimeCompatibility");
                        tree.nodes.splice(
                            at..at,
                            [
                                node(1, "map", "m_ClassVersionMap", -1),
                                node(2, "Array", "Array", -1),
                                node(3, "int", "size", 4),
                                node(3, "pair", "data", 8),
                                node(4, "int", "first", 4),
                                node(4, "int", "second", 4),
                            ],
                        );
                    }
                }
                _ => {}
            }
            if class != 184 {
                // These release trees align strings and Substance package bytes.
                for i in 1..tree.nodes.len() {
                    if tree.nodes[i].is_array && tree.nodes[i - 1].type_name != "string" {
                        tree.nodes[i].meta_flag &= !0x4000;
                    }
                }
            }
            out.push((class, tree));
        }
    }
    Some(out)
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
