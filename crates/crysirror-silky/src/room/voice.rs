//! Schedule dialogue events on the message clock. Resources belong to the
//! scoped loader; only the semantic cursor and in-flight fade enter SK02.
mod format;
#[cfg(test)]
mod tests;

use super::{Room, Value};
use crate::profile::{check_asset, cut_in_bounds, read, resource_name};
use anyhow::{Context, Result, ensure};
use crysirror_core::service::ClientStorage;
use format::{Effect, Event, PortraitCue};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

#[derive(Serialize, Deserialize)]
pub(crate) struct VoiceTrack {
    member: String,
    digest: [u8; 32],
    elapsed_ms: u64,
    applied: Vec<bool>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    fades: BTreeMap<usize, u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    message_fade: Option<VoiceFaceFade>,
    #[serde(skip)]
    events: Vec<Event>,
    #[serde(skip)]
    last_tick: Option<u64>,
}

#[derive(Serialize, Deserialize)]
struct VoiceFaceFade {
    event: usize,
    step: u8,
    steps: u8,
}

impl VoiceTrack {
    pub(super) fn has_message_crossfade(&self) -> bool {
        self.message_fade.as_ref().is_some_and(|fade| fade.steps == 8 && (1..8).contains(&fade.step))
    }

    pub(crate) fn message_alpha(&self) -> Option<u8> {
        let fade = self.message_fade.as_ref()?;
        (255 * u16::from(fade.step)).checked_div(u16::from(fade.steps)).map(|alpha| alpha as u8)
    }
    pub(super) fn member(&self) -> &str {
        &self.member
    }

    pub(super) fn from_bytes(member: String, bytes: &[u8]) -> Result<Self> {
        let events = format::parse(bytes).with_context(|| format!("dialogue track {member}"))?;
        Ok(Self {
            member,
            digest: Sha256::digest(bytes).into(),
            elapsed_ms: 0,
            applied: vec![false; events.len()],
            fades: BTreeMap::new(),
            message_fade: None,
            events,
            last_tick: None,
        })
    }

    pub(crate) fn load(storage: &dyn ClientStorage, member: String) -> Result<Self> {
        check_asset(&member, "data", ".VO")?;
        let bytes = read(storage, &member, format::BYTE_LIMIT as u64)?;
        let track = Self::from_bytes(member, &bytes)?;
        for event in &track.events {
            if let Effect::Background { asset, .. } = &event.effect {
                let bounds = cut_in_bounds(storage, asset)
                    .with_context(|| format!("VO background {asset}"))?;
                ensure!(
                    bounds == [0, 0, 1280, 720],
                    "unsupported partial VO background {asset}"
                );
            }
        }
        Ok(track)
    }

    pub(super) fn rebind(&mut self, storage: &dyn ClientStorage) -> Result<()> {
        self.bind_source(Self::load(storage, self.member.clone())?)
    }

    fn enabled(events: &[Event], applied: &[bool]) -> Vec<bool> {
        let mut enabled: Vec<_> = events.iter().map(|e| e.enabled).collect();
        let mut work: Vec<_> = (0..events.len()).filter(|&i| enabled[i]).collect();
        while let Some(i) = work.pop() {
            if applied[i]
                && let Some(link) = events[i].next
                && !enabled[link]
            {
                enabled[link] = true;
                work.push(link);
            }
        }
        enabled
    }

    pub(super) fn bind_source(&mut self, source: Self) -> Result<()> {
        ensure!(
            self.member == source.member
                && self.digest == source.digest
                && self.applied.len() == source.events.len(),
            "VO checkpoint source mismatch"
        );
        let enabled = Self::enabled(&source.events, &self.applied);
        for (i, &done) in self.applied.iter().enumerate() {
            ensure!(
                !done || enabled[i] && u64::from(source.events[i].time) <= self.elapsed_ms,
                "invalid consumed VO record {i}"
            );
        }
        for (&i, &alpha) in &self.fades {
            let event = source
                .events
                .get(i)
                .context("saved VO fade index out of range")?;
            ensure!(
                matches!(event.effect, Effect::Background { .. })
                    && enabled[i]
                    && !self.applied[i]
                    && u64::from(event.time) <= self.elapsed_ms
                    && alpha > 0
                    && alpha < 255
                    && alpha % 22 == 0,
                "invalid saved VO fade at record {i}"
            );
        }
        if let Some(fade) = &self.message_fade {
            let i = fade.event;
            let event = source.events.get(i).context("saved VO portrait fade index out of range")?;
            ensure!(matches!(&event.effect, Effect::Portrait(cue) if cue.message_window)
                && enabled[i] && !self.applied[i] && u64::from(event.time) <= self.elapsed_ms
                && matches!(fade.steps, 8 | 16) && fade.step > 0 && fade.step < fade.steps,
                "invalid saved VO portrait fade");
        }
        self.events = source.events;
        Ok(())
    }

    pub(crate) fn background_layer(&self) -> Option<(&str, u8)> {
        // Surface 6 can already bind its incoming image while still invisible.
        let enabled = Self::enabled(&self.events, &self.applied);
        self.events
            .iter()
            .enumerate()
            .rev()
            .find_map(|(i, event)| match &event.effect {
                Effect::Background { asset, .. } if enabled[i] && !self.applied[i] => {
                    Some((asset.as_str(), self.fades.get(&i).copied().unwrap_or(0)))
                }
                _ => None,
            })
    }

    fn apply(&mut self, room: &mut Room, i: usize, finish: bool) -> Result<()> {
        match &self.events[i].effect {
            Effect::Background { asset, .. } => {
                let alpha = self.fades.entry(i).or_default();
                *alpha = if finish {
                    255
                } else {
                    alpha.saturating_add(22)
                };
                if *alpha < 255 {
                    return Ok(());
                }
                room.gallery_requests.push(asset.clone());
                room.scene.background = asset.clone();
                room.revealed_strips.clear();
                self.fades.remove(&i);
            }
            Effect::Portrait(cue) => {
                if cue.message_window && room.bind_message_face(cue.model_banks()?)? {
                    self.message_fade = Some(VoiceFaceFade {
                        event: i, step: 0, steps: if room.outgoing_face.is_some() { 8 } else { 16 },
                    });
                }
                cue.show(room)?;
                if let Some(fade) = self.message_fade.as_mut().filter(|fade| fade.event == i) {
                    fade.step += 1;
                    if !finish && fade.step < fade.steps { return Ok(()); }
                    room.outgoing_face = None;
                    self.message_fade = None;
                }
            }
        }
        self.applied[i] = true;
        Ok(())
    }

    fn record(&self, room: &mut Room, i: usize) -> Result<()> {
        match &self.events[i].effect {
            Effect::Background { member, .. } => {
                room.vm.vars.clear_record_group(3);
                room.vm.vars.clear_record_group(4);
                room.vm
                    .vars
                    .replace_record(3, 0, Some(vec![Value::Bytes(member.clone())]))
            }
            Effect::Portrait(cue) => cue.record(room),
        }
    }

    fn advance(&mut self, room: &mut Room, finish: bool) -> Result<bool> {
        let mut enabled = Self::enabled(&self.events, &self.applied);
        let mut changed = false;
        if finish {
            // Original exit follows each enabled chain immediately, even if the
            // linked record precedes its source or its deadline is still ahead.
            let mut visited = vec![false; self.events.len()];
            for root in 0..self.events.len() {
                if !enabled[root] {
                    continue;
                }
                let mut next = Some(root);
                while let Some(i) = next {
                    if visited[i] {
                        break;
                    }
                    visited[i] = true;
                    let was_applied = self.applied[i];
                    if !was_applied {
                        self.apply(room, i, true)?;
                        changed = true;
                    }
                    if !was_applied || self.events[i].next.is_none() {
                        self.record(room, i)?;
                    }
                    next = self.events[i].next;
                }
            }
        } else {
            for i in 0..self.events.len() {
                if !enabled[i]
                    || self.applied[i]
                    || self.elapsed_ms < u64::from(self.events[i].time)
                {
                    continue;
                }
                self.apply(room, i, false)?;
                changed = true;
                if self.applied[i]
                    && let Some(link) = self.events[i].next
                {
                    self.record(room, i)?;
                    enabled[link] = true;
                }
            }
        }
        if changed && let Some(page) = &mut room.page {
            page.scene = room.scene.clone();
        }
        Ok(changed)
    }
}

impl PortraitCue {
    fn model_banks(&self) -> Result<[String; 2]> {
        Ok([
            resource_name(&self.banks[0], "data", ".PSB")?,
            resource_name(&self.banks[1], "data", ".PSB")?,
        ])
    }

    fn show(&self, room: &mut Room) -> Result<()> {
        if self.message_window {
            let face = room
                .message_face
                .as_mut()
                .context("message VO without a loaded portrait")?;
            face.visible = true;
            if self.face >= 0 {
                face.models.cue_expression(self.face, self.blush)?;
            }
            if self.arm >= 0 {
                face.models.arm(self.arm)?;
            }
            face.publish_expression();
            if let Ok(action) = usize::try_from(self.pose)
                && face.scene.pose != Some(action)
            {
                face.scene.pose = Some(action);
                face.scene.pose_pc = Some(room.vm.pc);
                face.scene.idle = None;
                face.scene.idle_pc = None;
            }
            if let Ok(idle) = usize::try_from(self.idle) {
                face.scene.idle = Some(idle);
                face.scene.idle_pc = Some(room.vm.pc);
            }
            return Ok(());
        }
        let banks = self.model_banks()?;
        if !room
            .model
            .as_ref()
            .is_some_and(|(p, m)| *p == self.plane && m.uses(&banks))
        {
            room.model = Some((self.plane, crate::story::StandingModels::new(banks)));
            room.scene.standing_offset = [0, 0];
            room.scene.pose = None;
            room.scene.idle = None;
            room.scene.pose_pc = None;
            room.scene.idle_pc = None;
        }
        let model = &mut room.model.as_mut().unwrap().1;
        room.scene.standing_plane = self.plane as u8;
        room.scene.scale = self.scale;
        if self.face >= 0 {
            model.cue_expression(self.face, self.blush)?;
        }
        if self.arm >= 0 {
            model.arm(self.arm)?;
        }
        model.publish(&mut room.scene);
        if let Ok(pose) = usize::try_from(self.pose)
            && room.scene.pose != Some(pose)
        {
            room.scene.pose = Some(pose);
            room.scene.pose_pc = Some(room.vm.pc);
            room.scene.idle = None;
            room.scene.idle_pc = None;
        }
        if let Ok(idle) = usize::try_from(self.idle)
            && room.scene.idle != Some(idle)
        {
            room.scene.idle = Some(idle);
            room.scene.idle_pc = Some(room.vm.pc);
        }
        Ok(())
    }

    // Native 0x468960 replaces the per-plane LIB records as each link is
    // retired. The argument order is specific to each service 27 key.
    fn record(&self, room: &mut Room) -> Result<()> {
        use Value::Int;
        let vars = &mut room.vm.vars;
        if self.message_window {
            // The native type-4 writer rebuilds keys 90..96 at slot zero.
            for group in 90..=96 {
                vars.replace_record(group, 0, None)?;
            }
            vars.replace_record(
                90,
                0,
                Some(self.banks.iter().cloned().map(Value::Bytes).collect()),
            )?;
            for (group, value) in [
                (91, self.face),
                (93, self.arm),
                (92, self.blush),
                (94, self.pose),
                (95, self.idle),
            ] {
                if value != -1 {
                    vars.replace_record(group, 0, Some(vec![Int(value)]))?;
                }
            }
            return Ok(());
        }
        let plane = self.plane as u16;
        for group in [32, 35, 34, 36, 38, 39, 40, 37, 41] {
            vars.replace_record(group, plane, None)?;
        }
        vars.replace_record(
            32,
            plane,
            Some(vec![
                Value::Bytes(self.banks[0].clone()),
                Value::Bytes(self.banks[1].clone()),
                Int(self.plane),
                Int(i32::from(self.scale)),
            ]),
        )?;
        for (group, value, args) in [
            (36, self.face, [self.face, self.plane]),
            (38, self.arm, [self.plane, self.arm]),
            (40, self.blush, [self.blush, self.arm]),
            (37, self.pose, [self.plane, self.pose]),
            (39, self.idle, [self.plane, self.idle]),
        ] {
            if value >= 0 {
                vars.replace_record(group, plane, Some(args.into_iter().map(Int).collect()))?;
            }
        }
        Ok(())
    }
}

impl Room {
    pub(crate) fn suspend_voice_clock(&mut self) {
        if let Some(track) = &mut self.voice_track {
            track.last_tick = None;
        }
    }
    pub(crate) fn tick_voice_track(&mut self, now: u64) -> Result<bool> {
        let Some(mut track) = self.voice_track.take() else {
            return Ok(false);
        };
        let previous = track.last_tick.replace(now);
        // Host input and publication can visit the same frame twice. A restored
        // partial fade also needs its first host timestamp purely as an anchor.
        if previous.is_some_and(|t| now <= t)
            || previous.is_none()
                && (track.elapsed_ms > 0
                    || !track.fades.is_empty()
                    || track.message_fade.is_some()
                    || track.applied.contains(&true))
        {
            track.last_tick = Some(previous.unwrap_or(now));
            self.voice_track = Some(track);
            return Ok(false);
        }
        if let Some(previous) = previous {
            track.elapsed_ms = track
                .elapsed_ms
                .saturating_add(now.saturating_sub(previous));
        }
        let changed = track.advance(self, false);
        self.voice_track = Some(track);
        changed
    }
    pub(super) fn finish_voice_track(&mut self) -> Result<()> {
        if let Some(mut track) = self.voice_track.take() {
            track.advance(self, true)?;
        }
        Ok(())
    }
}
