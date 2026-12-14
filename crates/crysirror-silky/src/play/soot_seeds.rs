use super::*;
use crysirror_core::service::{
    MAX_SESSION_SEED_WORDS, SessionSeedQuery, SessionSeedSource, SessionSeedState,
};
use std::collections::VecDeque;

/// Preserve request order even if seed workers finish in a different order.
#[derive(Default)]
pub(super) struct SootSeeds {
    pending: VecDeque<Box<dyn SessionSeedQuery>>,
    words: VecDeque<u32>,
}

impl SootSeeds {
    pub(super) fn step(
        &mut self,
        host: &mut dyn HostServices,
        client: ClientId,
        effect: &mut crate::room::soot::Soot,
    ) -> Result<bool> {
        let needed = effect.seed_count();
        let batch = MAX_SESSION_SEED_WORDS;
        while self.words.len() + self.pending.len() * batch < needed + batch {
            self.pending.push_back(
                host.begin_session_seed(client, SessionSeedSource::Os { words: batch as u8 })?,
            );
        }
        while let Some(request) = self.pending.front_mut() {
            match request.poll()? {
                SessionSeedState::Pending => break,
                SessionSeedState::Ready(material) => {
                    ensure!(
                        material.client == client && material.words.len() == batch,
                        "invalid effect seed receipt"
                    );
                    self.words.extend(material.words);
                    self.pending.pop_front();
                }
                SessionSeedState::Failed(reason) => anyhow::bail!("surface effect seed: {reason}"),
                SessionSeedState::Cancelled => anyhow::bail!("surface effect seeds cancelled"),
            }
        }
        if self.words.len() < needed {
            return Ok(false);
        }
        let seeds = self.words.drain(..needed).collect::<Vec<_>>();
        effect.tick(&seeds)?;
        Ok(true)
    }
}
