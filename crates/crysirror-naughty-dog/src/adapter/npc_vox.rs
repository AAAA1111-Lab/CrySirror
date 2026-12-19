// SPDX-License-Identifier: MPL-2.0
use crate::vox::SpeechDelivery;
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(super) struct Owner {
    pub object: u32,
    pub generation: u64,
}

struct Preparation {
    ticket: u64,
    delivery: Option<SpeechDelivery>,
}

struct Source {
    _delivery: Option<SpeechDelivery>,
}

struct Playback {
    channel: u32,
    pending: Option<Preparation>,
    published: Option<Source>,
}

/// BCAS20097 330320 publishes a concrete VoxProcess to the NPC. 32C998
/// tests that object's liveness independently of the SSC wait-say receipt.
/// 333240 promotes that receipt from pending +144 to active +44; real
/// completion/stop transfers it back to the requesting track via 7BF860.
#[derive(Default)]
pub(super) struct VoiceProcesses(HashMap<Owner, Playback>);

impl VoiceProcesses {
    pub fn active(&self, owner: Owner) -> bool {
        self.0.contains_key(&owner)
    }

    pub fn channel(&self, owner: Owner) -> Option<u32> {
        self.0.get(&owner).map(|p| p.channel)
    }

    pub fn admit(&mut self, owner: Owner, channel: u32, ticket: u64, delivery: Option<SpeechDelivery>) {
        let playback = self.0.entry(owner).or_insert(Playback { channel, pending: None, published: None });
        debug_assert_eq!(playback.channel, channel);
        // A new preparation supersedes only the old unpublished request.
        // The already playing source still owns its receipt until replacement
        // really publishes or it otherwise stops.
        playback.pending = Some(Preparation { ticket, delivery });
    }

    pub fn finish_preparation(&mut self, owner: Owner, ticket: u64, ready: bool) {
        let Some(p) = self.0.get_mut(&owner) else { return; };
        if p.pending.as_ref().is_none_or(|p| p.ticket != ticket) { return; }
        let pending = p.pending.take().expect("matching pending voice");
        if ready {
            p.published = Some(Source { _delivery: pending.delivery });
        } else if let Some(delivery) = pending.delivery {
            delivery.not_admitted();
        }
        if p.published.is_none() {
            self.0.remove(&owner);
        }
    }

    /// 31DD68/7095F0: lose the published process on source termination,
    /// not when the original nominal duration runs out.
    pub fn observe_sources(&mut self, mut live: impl FnMut(u32) -> Option<bool>) {
        self.0.retain(|_, p| {
            if p.published.is_some() && live(p.channel) == Some(false) {
                p.published = None;
            }
            p.pending.is_some() || p.published.is_some()
        });
    }

    /// 32D2F4 clears the NPC receipt immediately. A separate mixer stop
    /// can still use the returned, now unowned channel.
    pub fn stop(&mut self, owner: Owner) -> Option<u32> {
        self.0.remove(&owner).map(|p| p.channel)
    }

    pub fn retire_actor(&mut self, object: u32) {
        self.0.retain(|owner, _| owner.object != object);
    }

    pub fn channels(&self) -> impl Iterator<Item = u32> + '_ {
        self.0.values().map(|p| p.channel)
    }

    pub fn reset(&mut self) {
        self.0.clear();
    }
}
