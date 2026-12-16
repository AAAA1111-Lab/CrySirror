// SPDX-License-Identifier: MPL-2.0
//! NPC's private PathFindPs lifetime. Not the independent NavControl+232
//! request, public type-1 contact row, or a claim about ground support.

use super::scripted_ap::ActorInstance;
use crate::nav::{Navigation, OrdinaryNpcAttachment};
use std::collections::HashMap;
use std::num::NonZeroU64;
use std::sync::atomic::{AtomicU64, Ordering};

// 1A43A8 calls 2AD9A4 before the first 2AE400 selection and stores
// 127 in +24 afterward. Keep this away from the legacy Agent movement
// mask: it describes the private query, not current AP route authority.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct QueryWords {
    word_08: u32,
    word_0c: u32,
    word_10: u32,
    parent_filter: u32,
    policy: u32,
    word_1c: u32,
    word_20: u32,
    word_7c: u32,
}

impl QueryWords {
    const fn ordinary_after_constructor() -> Self {
        Self { word_08: 0x4000_0000, word_0c: 0x4040_0000, word_10: 0,
            parent_filter: u32::MAX, policy: 127, word_1c: 0xc800_0000, word_20: 0, word_7c: 0 }
    }
}

/// The host serial protects against a checkpoint reusing both the
/// concrete name and Stage's binding generation after full teardown.
/// Same-owner resets advance only the selection revision.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Ticket {
    owner: ActorInstance,
    instance: NonZeroU64,
    selection_revision: u64,
}

/// Private query +0/+4, separate from the primary row +16.
/// A supported no-mesh observation is not an unresolved transfer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PrivateSelection {
    InitialSelectionUnobserved,
    ResetSelectionUnobserved,
    Observed(OrdinaryNpcAttachment),
    UnobservedTransition,
}

/// Authored birth information, independent of the lower movement
/// gates or the current root. A parent SID is only the requested
/// relationship, not a live native +C8 rigid reference.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ReferenceBasis {
    WorldAtBirth,
    AuthoredParent(u32),
    UnobservedMutation,
}
impl ReferenceBasis {
    pub(super) fn from_spawner(spawn: &crate::scene::SpawnerRecord) -> Self {
        spawn.parent.as_deref().map(super::sid).map_or(Self::WorldAtBirth, Self::AuthoredParent)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct SelectionInput {
    pub(super) physical: [f32; 3],
    pub(super) reference: [f32; 3],
}

#[derive(Clone, Copy, Debug)]
struct CompletedAgentStep {
    epoch: u64,
    root: [f32; 3],
}

#[derive(Clone, Copy, Debug)]
struct Controller {
    ticket: Ticket,
    words: QueryWords,
    selection: PrivateSelection,
    reference_basis: ReferenceBasis,
    agent_step: Option<CompletedAgentStep>,
}

#[derive(Default)]
#[cfg_attr(test, derive(Clone))]
pub(super) struct NpcNavControllers {
    by_owner: HashMap<u32, Controller>,
}

impl NpcNavControllers {
    /// Called at actual Stage NPC creation before its contact source is
    /// entered. Idempotent for the same life, even if Agents resynchronizes
    /// the same concrete spawn. Real handles, never a party-role alias.
    pub(super) fn birth(&mut self, owner: ActorInstance, reference_basis: ReferenceBasis) -> bool {
        if self.by_owner.get(&owner.object).is_some_and(|c| c.ticket.owner.generation >= owner.generation) {
            return false;
        }
        static NEXT_CONTROLLER: AtomicU64 = AtomicU64::new(1);
        let id = NEXT_CONTROLLER.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_add(1))
            .expect("NPC private NAV controller identity overflow");
        let ticket = Ticket { owner, instance: NonZeroU64::new(id).expect("nonzero controller identity"),
            selection_revision: 0 };
        self.by_owner.insert(owner.object, Controller { ticket,
            words: QueryWords::ordinary_after_constructor(), selection: PrivateSelection::InitialSelectionUnobserved,
            reference_basis, agent_step: None });
        true
    }

    /// 1A43A8 private constructor seed. Does not publish row +16;
    /// that native weak row does not yet exist on this lane. Caller is
    /// the actual birth; later frames cannot reuse an old spawn point.
    pub(super) fn seed_ordinary_birth(&mut self, owner: ActorInstance, root: [f32; 3], nav: &Navigation) {
        let Some(c) = self.by_owner.get_mut(&owner.object).filter(|c|
            c.ticket.owner == owner && c.reference_basis == ReferenceBasis::WorldAtBirth
                && c.selection == PrivateSelection::InitialSelectionUnobserved) else { return; };
        if let Some(selection) = nav.ordinary_npc_attachment(root.into(), root.into(), None) {
            c.selection = PrivateSelection::Observed(selection);
        }
    }

    #[cfg(test)]
    pub(super) fn birth_seed_snapshot(&self, ticket: Ticket) -> Option<OrdinaryNpcAttachment> {
        let c = self.by_owner.get(&ticket.owner.object).filter(|c| c.ticket == ticket && c.agent_step.is_none())?;
        match c.selection {
            PrivateSelection::Observed(result) => Some(result),
            _ => None,
        }
    }

    pub(super) fn ticket(&self, owner: ActorInstance) -> Option<Ticket> {
        self.by_owner.get(&owner.object).filter(|c| c.ticket.owner == owner).map(|c| c.ticket)
    }

    /// 1A42D0 -> 2ACA1C clears the private mesh and face only. It
    /// neither rebuilds the controller defaults nor clears a contact row.
    /// Model the resulting need for a fresh native selection, but require
    /// an exact same-life receipt rather than reusing stale requests.
    /// No hosted same-life motion reset is wired by inference.
    #[allow(dead_code)]
    pub(super) fn reset_query(&mut self, expected: Ticket) -> Option<Ticket> {
        let c = self.by_owner.get_mut(&expected.owner.object).filter(|c| c.ticket == expected)?;
        c.ticket.selection_revision = c.ticket.selection_revision.checked_add(1)
            .expect("NPC NAV selection revision overflow");
        c.selection = PrivateSelection::ResetSelectionUnobserved;
        c.agent_step = None;
        Some(c.ticket)
    }

    /// Owned output of the same Stage Agent phase, not a mesh selection,
    /// contact update, or evidence that retail world physics was run.
    pub(super) fn finish_agent_step(&mut self, expected: Ticket, epoch: u64, root: [f32; 3]) {
        if let Some(c) = self.by_owner.get_mut(&expected.owner.object).filter(|c| c.ticket == expected) {
            c.agent_step = root.iter().all(|v| v.is_finite()).then_some(CompletedAgentStep { epoch, root });
        }
    }

    /// 2AE400 asks two different questions of the same physical point:
    /// raw owner input and 299E4 -> 1CF10's resolved reference input.
    /// Only F5640's proved no-parent birth and ordinary live step give
    /// an identity basis. A vanished/retired parent is not that case.
    pub(super) fn post_agent_selection_input(&self, expected: Ticket, epoch: u64,
        current: [f32; 3]) -> Option<SelectionInput> {
        let c = self.by_owner.get(&expected.owner.object).filter(|c| c.ticket == expected)?;
        let step = c.agent_step?;
        (c.reference_basis == ReferenceBasis::WorldAtBirth && step.epoch == epoch && step.root == current)
            .then_some(SelectionInput { physical: step.root, reference: step.root })
    }

    /// Execute the ordinary PathFindPs selector on the actual current
    /// step of this exact controller. Native +24=127 / +1C bit26 clear
    /// keeps a valid incumbent resident across a physical miss. An
    /// unsupported transition cannot lend that old resident next frame.
    pub(super) fn select_after_agent_step(&mut self, expected: Ticket, epoch: u64, current: [f32; 3],
        nav: &Navigation) -> Option<OrdinaryNpcAttachment> {
        let input = self.post_agent_selection_input(expected, epoch, current)?;
        let c = self.by_owner.get_mut(&expected.owner.object)?;
        if c.words.parent_filter != u32::MAX || c.words.policy != 127
            || c.words.word_1c & 0x0400_0000 != 0 || nav.meshes.is_empty()
        { return None; }
        let held = match c.selection {
            PrivateSelection::Observed(select) => select.resident,
            PrivateSelection::ResetSelectionUnobserved => None,
            // Missing genuine birth evidence is not a native detached
            // state. A later owned reset can authorize cold acquisition.
            PrivateSelection::InitialSelectionUnobserved | PrivateSelection::UnobservedTransition => return None,
        };
        let result = nav.ordinary_npc_attachment(input.reference.into(), input.physical.into(), held);
        c.selection = result.map_or(PrivateSelection::UnobservedTransition, PrivateSelection::Observed);
        result
    }

    pub(super) fn observed_selection(&self, ticket: Ticket, epoch: u64,
        current: [f32; 3]) -> Option<OrdinaryNpcAttachment> {
        self.post_agent_selection_input(ticket, epoch, current)?;
        match self.by_owner.get(&ticket.owner.object)?.selection {
            PrivateSelection::Observed(result) => Some(result),
            _ => None
        }
    }

    /// The host has no equivalent for the original weak-body cached
    /// reference handoff. Conflicting placement or detach cannot rebrand
    /// an old life as a newly constructed unparented actor.
    pub(super) fn invalidate_reference(&mut self, owner: ActorInstance) {
        if let Some(c) = self.by_owner.get_mut(&owner.object).filter(|c| c.ticket.owner == owner) {
            c.reference_basis = ReferenceBasis::UnobservedMutation;
            c.agent_step = None;
        }
    }

    /// 2C49B4 uses the Actor+144 reference basis, not the current
    /// visible body yaw. Only the still-owned identity world reference
    /// has a proven live host producer.
    pub(super) fn has_world_reference(&self, expected: Ticket) -> bool {
        self.by_owner.get(&expected.owner.object).is_some_and(|c|
            c.ticket == expected && c.reference_basis == ReferenceBasis::WorldAtBirth)
    }

    #[cfg(test)]
    pub(super) fn reference_basis(&self, expected: Ticket) -> Option<ReferenceBasis> {
        self.by_owner.get(&expected.owner.object).filter(|c| c.ticket == expected).map(|c| c.reference_basis)
    }

    pub(super) fn retire(&mut self, owner: ActorInstance) {
        if self.ticket(owner).is_some() {
            self.by_owner.remove(&owner.object);
        }
    }

    pub(super) fn clear(&mut self) { self.by_owner.clear(); }

    #[cfg(test)]
    pub(super) fn initializing_words(&self, ticket: Ticket) -> Option<[u32; 8]> {
        let c = self.by_owner.get(&ticket.owner.object).filter(|c| c.ticket == ticket)?;
        let w = c.words;
        Some([w.word_08, w.word_0c, w.word_10, w.parent_filter, w.policy, w.word_1c, w.word_20, w.word_7c])
    }
}
