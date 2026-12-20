// SPDX-License-Identifier: MPL-2.0
//! Length-delimited type trees and shared subtrees in serialized format 23+.

use crate::{
    Reader,
    typetree::{TypeNode, TypeTree},
};
use anyhow::{Context, Result, ensure};
use std::{collections::HashMap, sync::Arc};

type TreeId = [u8; 16];
pub(crate) type SharedTrees = HashMap<TreeId, Option<TreeFrame>>;

pub(crate) struct TreeFrame {
    tree: TypeTree,
    subtree_indices: Vec<Option<usize>>,
    subtree_ids: Vec<TreeId>,
}

impl TreeFrame {
    pub(crate) fn read(r: &mut Reader, file_format: u32) -> Result<(TreeId, Option<Self>)> {
        let id = r.take(16)?.try_into()?;
        let size = r.u32()? as usize;
        if size == 0 {
            return Ok((id, None));
        }
        let mut frame = Reader::new(r.take(size)?);
        ensure!(frame.u32()? == 0x7474_686d, "invalid Unity type tree frame");
        let version = frame.u32()?;
        ensure!(
            (file_format == 23 && version == 23)
                || (file_format >= 24 && (32..=35).contains(&version)),
            "unsupported Unity type tree frame version {version}"
        );
        let mut subtree_indices = Vec::new();
        let tree = TypeTree::read_blob_nodes(&mut frame, version, Some(&mut subtree_indices))?;
        ensure!(
            tree.nodes
                .windows(2)
                .all(|pair| pair[1].level > 0 && pair[1].level <= pair[0].level.saturating_add(1)),
            "invalid Unity type tree levels"
        );
        let subtree_ids = if version >= 32 {
            let count = frame.count(16)?;
            frame
                .take(count * 16)?
                .chunks_exact(16)
                .map(|b| b.try_into().unwrap())
                .collect::<Vec<_>>()
        } else {
            Vec::new()
        };
        ensure!(
            frame.remaining() == 0,
            "trailing Unity type tree frame bytes"
        );
        Ok((
            id,
            Some(Self {
                tree,
                subtree_indices,
                subtree_ids,
            }),
        ))
    }

    pub(crate) fn resolve(
        self,
        shared: &SharedTrees,
        budget: &mut usize,
    ) -> Result<Option<Arc<TypeTree>>> {
        let mut nodes = Vec::new();
        if !self.append(0, 0, shared, &mut nodes, budget)? {
            return Ok(None);
        }
        Ok(Some(Arc::new(TypeTree { nodes })))
    }

    /// A shared tree supplies the node's children. Keep the original node's
    /// name and flags, which come from the referring field.
    fn append(
        &self,
        start: usize,
        parent_level: u8,
        shared: &SharedTrees,
        out: &mut Vec<TypeNode>,
        budget: &mut usize,
    ) -> Result<bool> {
        const MAX_DEPTH: u8 = 64;
        for i in start..self.tree.nodes.len() {
            let raw = &self.tree.nodes[i];
            let level = parent_level
                .checked_add(raw.level)
                .filter(|n| *n < MAX_DEPTH)
                .context("Unity type tree exceeds its depth limit")?;
            ensure!(*budget > 0, "expanded Unity type tree node limit");
            *budget -= 1;
            let mut node = raw.clone();
            node.level = level;
            out.push(node);
            if let Some(index) = self.subtree_indices[i] {
                ensure!(
                    self.tree
                        .nodes
                        .get(i + 1)
                        .is_none_or(|child| child.level <= raw.level),
                    "Unity shared type tree placeholder has inline children"
                );
                let id = self
                    .subtree_ids
                    .get(index)
                    .context("Unity subtree index outside the blob")?;
                let Some(subtree) = shared.get(id).context("missing Unity shared subtree")? else {
                    return Ok(false);
                };
                ensure!(
                    subtree.subtree_indices[0].is_none(),
                    "Unity shared subtree root is another placeholder"
                );
                if !subtree.append(1, level, shared, out, budget)? {
                    return Ok(false);
                }
            }
        }
        Ok(true)
    }
}

pub(crate) fn read_shared_trees(r: &mut Reader, format: u32) -> Result<SharedTrees> {
    let count = r.count(20)?;
    let mut trees = HashMap::new();
    for _ in 0..count {
        let (id, tree) = TreeFrame::read(r, format)?;
        ensure!(
            trees.insert(id, tree).is_none(),
            "duplicate Unity shared subtree"
        );
    }
    Ok(trees)
}

pub(crate) fn read_component_tables(r: &mut Reader, format: u32) -> Result<()> {
    if format >= 27 {
        let owner_count = r.count(16)?;
        if owner_count != 0 {
            r.align()?;
            r.take(owner_count * 16)?;
        }
    }
    if format >= 28 {
        let row_size = if format == 28 { 40 } else { 36 };
        let prefab_count = r.count(row_size)?;
        if prefab_count != 0 {
            r.align()?;
            r.take(prefab_count * row_size)?;
        }
    }
    Ok(())
}
