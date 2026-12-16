// SPDX-License-Identifier: MPL-2.0
//! Original saved GameTask label selection (41FE48, not current task or UI fallback).
use super::{Graph, Node, Subnode, sid};
use crate::Strings;
use std::collections::HashSet;

/// 7E07F0 / 7E0478 use the native serialized edge order, reverse
/// direction, and a separate 64-entry visited list per domain. A
/// search may still reach a 65th distinct node. Reject malformed
/// graphs that would loop after that table fills, rather than naming
/// an arbitrary predecessor or letting UI formatting seize the game.
fn reverse_first<T>(
    edges: &[(u32, u32)],
    start: u32,
    mut accept: impl FnMut(u32) -> Result<Option<T>, ()>,
) -> Result<Option<T>, ()> {
    enum Step { Enter(u32), Leave(u32) }
    let mut pending = vec![Step::Enter(start)];
    let mut visited = HashSet::with_capacity(64);
    let mut path = HashSet::new();
    let mut visits = 0;
    while let Some(step) = pending.pop() {
        match step {
            Step::Leave(id) => { path.remove(&id); }
            Step::Enter(id) => {
                if visited.contains(&id) { continue; }
                visits += 1;
                if visits > 4096 || !path.insert(id) { return Err(()); }
                if visited.len() < 64 { visited.insert(id); }
                if let Some(result) = accept(id)? { return Ok(Some(result)); }
                pending.push(Step::Leave(id));
                for &(from, to) in edges.iter().rev() {
                    if to == id { pending.push(Step::Enter(from)); }
                }
            }
        }
    }
    Ok(None)
}

impl Graph {
    fn profile_title_source(&self, selection: (u32, u32)) -> Option<(&Node, &Subnode)> {
        let (chapter, sub) = self.find_in_node(selection.0, selection.1)?;
        let owner = &self.nodes[chapter];
        let saved = &owner.subnodes[sub];
        // 7E5FE0 returns the selected row immediately if it already has
        // bit 0x40 in subnode+36. It is not a completion/active-state bit.
        if saved.profile_flags & 0x40 != 0 { return Some((owner, saved)); }
        // 7E1238 -> 7E414C nests the local predecessor walk. When a
        // search crosses to a predecessor chapter it enters at %end,
        // not its first checkpoint, and not the live task in that chapter.
        let found = reverse_first(&self.node_edges, owner.id, |id| {
            let Some(node) = self.node(id) else { return Ok(None) };
            let origin = if node.id == owner.id { saved.id } else { sid("%end") };
            reverse_first(&node.edges, origin, |part| {
                Ok(node.subnodes.iter()
                    .find(|s| s.id == part && s.profile_flags & 0x40 != 0)
                    .map(|s| (node, s)))
            })
        }).ok()?;
        Some(found.unwrap_or((owner, saved)))
    }

    pub(crate) fn continue_caption(
        &self, selection: (u32, u32), active: Option<&Strings<'_>>,
    ) -> Option<String> {
        let (owner, part) = self.profile_title_source(selection)?;
        // 41FE48 calls the raw lookup (9293B0); an intentional empty or
        // whitespace entry is not a miss and must not be replaced. On
        // miss 41BC9C formats precisely the selected record's names into
        // a 128-byte NUL-terminated buffer. Do not use 92949C's pool head.
        if let Some(text) = active.and_then(|s| s.get(part.profile_title)) {
            return Some(text.replace('\\', "\n"));
        }
        let mut generated = format!("{}-{}", owner.name, part.name);
        generated.truncate(generated.floor_char_boundary(127));
        Some(generated)
    }

    #[cfg(test)]
    pub(crate) fn profile_title_oracle_checksum(&self) -> Option<(usize, u64)> {
        let mut ids = self.nodes.iter().flat_map(|n| n.subnodes.iter().map(|s| (s.full_id, (n.id, s.id))))
            .collect::<Vec<_>>();
        ids.sort_unstable_by_key(|(id,_)| *id);
        let mut hash = 0xcbf2_9ce4_8422_2325u64;
        for (full, selection) in &ids {
            let (_, picked) = self.profile_title_source(*selection)?;
            for b in full.to_be_bytes().into_iter().chain(picked.full_id.to_be_bytes()) {
                hash = (hash ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
            }
        }
        Some((ids.len(), hash))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_predecessor_branch_is_depth_first_and_can_exit_cycles() {
        let first = [(2,1), (3,1), (4,2), (2,4), (5,4)];
        assert_eq!(reverse_first(&first,1,|id| Ok([3,5].contains(&id).then_some(id))), Ok(Some(5)));
        assert_eq!(reverse_first(&first[..4],1,|id| Ok([3,5].contains(&id).then_some(id))), Ok(Some(3)));
        assert_eq!(reverse_first(&[(2,1),(1,2)],1,|_| Ok(None::<u32>)), Ok(None));
        assert_eq!(reverse_first(&[],1,|_| Ok(None::<u32>)), Ok(None));
    }

    #[test]
    fn filled_native_visited_table_still_reaches_stock_65th_entry() {
        let mut long = (0..65).map(|i| (i+1,i)).collect::<Vec<_>>();
        assert_eq!(reverse_first(&long,0,|id| Ok((id == 65).then_some(id))), Ok(Some(65)));
        long.push((64,65));
        assert_eq!(reverse_first(&long,0,|_| Ok(None::<u32>)), Err(()));
    }
}
