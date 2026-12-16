//! CrySirror room slots persist the suspended interpreter and the authored scene.
use super::{Library, Module, Room, Value, Wait};
use crate::profile::check_asset;
use anyhow::{Context, Result, ensure};
use sha2::{Digest, Sha256};

pub(crate) const LIMIT: usize = 1 << 20;
const MAGIC: &[u8; 4] = b"SK02";
const HEADER: usize = 40;

impl Room {
    pub(crate) fn checkpoint(&self) -> Result<Vec<u8>> {
        ensure!(
            matches!(
                self.wait,
                Wait::Action(_) | Wait::Hotspot { .. } | Wait::Message
            ),
            "cannot save between room presentations"
        );
        let label = u32::try_from(self.vm.label.context("missing room label")?)?;
        let body = serde_json::to_vec(self)?;
        ensure!(body.len() <= LIMIT - HEADER, "room checkpoint is too large");
        let mut data = Vec::with_capacity(HEADER + body.len());
        data.extend_from_slice(MAGIC);
        data.extend(label.to_le_bytes());
        data.extend(Sha256::digest(&body));
        data.extend(body);
        Ok(data)
    }

    pub(crate) fn checkpoint_label(data: &[u8]) -> Result<u32> {
        ensure!(
            (HEADER..=LIMIT).contains(&data.len()) && data.starts_with(MAGIC),
            "unsupported room checkpoint"
        );
        ensure!(
            Sha256::digest(&data[HEADER..])[..] == data[8..HEADER],
            "damaged room checkpoint"
        );
        Ok(u32::from_le_bytes(data[4..8].try_into()?))
    }

    pub(crate) fn decode_checkpoint(data: &[u8]) -> Result<Self> {
        let label = Self::checkpoint_label(data)?;
        let room: Self = serde_json::from_slice(&data[HEADER..])?;
        ensure!(
            room.vm.label == Some(i32::try_from(label)?),
            "room checkpoint label mismatch"
        );
        Ok(room)
    }

    pub(crate) fn restore_assets(
        &mut self,
        storage: &dyn crysirror_core::service::ClientStorage,
    ) -> Result<()> {
        if self.scenario != "01.MES" {
            self.loaded_module = Some(std::sync::Arc::new(Self::read_module(
                storage,
                &format!("silky/script/{}", self.scenario),
            )?));
        }
        if let Some(track) = &mut self.voice_track {
            ensure!(
                matches!(self.wait, Wait::Message),
                "saved VO outside a message wait"
            );
            track.rebind(storage)?;
        }
        Ok(())
    }

    /// Called on detached state. No input is acknowledged and no sound is dispatched here.
    pub(crate) fn validate(&self, scenario: &Module, library: &Library) -> Result<()> {
        use Value::{Bytes, Int};
        let scenario = self.loaded_module.as_deref().unwrap_or(scenario);
        ensure!(
            self.scenario == scenario.name(),
            "room checkpoint belongs to a different scenario"
        );
        let id = self.vm.validate_wait(scenario, library)?;
        ensure!(self.notices.len() <= 32 && self.notices.iter().all(|s|s.len() <= 1536),
            "oversized saved notebook notifications");
        let args = self.vm.arguments();
        let matches_wait = match (&self.wait, id, args) {
            (Wait::Action(options), 29, [Int(1), Int(42)]) => {
                *options == std::array::from_fn(|i| self.vm.vars.byte(i) != 0)
            }
            (Wait::Hotspot { member, count }, 29, [Int(n), Bytes(name), Int(41)]) => {
                (1..255).contains(n)
                    && i32::from(*count) == *n
                    && matches!(member.as_str(), "BG009_03_A.CAREA" | "BG009_A.CAREA")
                    && name.eq_ignore_ascii_case(member.as_bytes())
            }
            (Wait::Message, 22, [Int(3)]) => true,
            _ => false,
        };
        ensure!(
            matches_wait && self.page.is_some() == matches!(self.wait, Wait::Message),
            "saved host call does not match its wait"
        );
        check_asset(&self.scene.background, "layer", ".AKB")?;
        ensure!(self.scene.standing_plane < 4, "invalid saved plane number");
        if let Some(change) = &self.standing_change {
            ensure!(
                change.step <= change.steps
                    && change.steps <= i32::MAX as u32
                    && scenario.fetch(change.pc)?.0.op == 0x18
                    && change.source.standing_plane < 4,
                "invalid saved standing transition"
            );
            check_asset(
                change
                    .source
                    .portrait
                    .as_deref()
                    .context("missing outgoing standing object")?,
                "data",
                ".PSB",
            )?;
        }
        for path in self
            .pending_background
            .iter()
            .chain(&self.staged_background)
        {
            check_asset(path, "layer", ".AKB")?;
        }
        if let Some((plane, model)) = &self.model {
            ensure!((0..4).contains(plane), "invalid saved standing plane");
            model.validate()?;
        }
        if let Some(path) = &self.scene.portrait {
            check_asset(path, "data", ".PSB")?;
        }
        if let Some(path) = &self.voice {
            check_asset(path, "voice", ".OGG")?;
        }
        if let Some(path) = &self.lip_curve {
            check_asset(path, "data", ".CSV")?;
        }
        ensure!(
            self.text.len() <= 8192 && self.speaker.as_ref().is_none_or(|s| s.len() <= 4096),
            "oversized saved dialogue buffer"
        );
        if let Some(page) = &self.page {
            ensure!(
                page.pc == self.vm.pc
                    && page.scene == self.scene
                    && page.text.len() <= 8192
                    && page.speaker.as_ref().is_none_or(|s| s.len() <= 4096)
                    && page.mouth.len() <= 7200
                    && page.mouth.iter().all(|v| v.is_finite()),
                "invalid saved dialogue presentation"
            );
            if let Some(path) = &page.voice {
                check_asset(path, "voice", ".OGG")?;
            }
            if let Some(path) = &page.lip_curve {
                check_asset(path, "data", ".CSV")?;
            }
            if let Some(path) = &page.effect {
                check_asset(path, "effect", ".WAV")?;
            }
        }
        Ok(())
    }
}
