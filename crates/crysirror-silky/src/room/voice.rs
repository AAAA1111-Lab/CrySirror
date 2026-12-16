//! Standing-plane events in a Silky dialogue .VO member. All cue times are
//! relative to the same message start, including the destinations of links.
use super::{Room, Value};
use crate::profile::{check_asset, read, resource_name};
use anyhow::{Context, Result, ensure};
use crysirror_core::service::ClientStorage;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

const LIMIT: usize = 128;

#[derive(Debug)]
struct Cue {
    enabled: bool,
    next: Option<usize>,
    time: u32,
    plane: i32,
    scale: u8,
    face: i32,
    arm: i32,
    blush: i32,
    pose: i32,
    idle: i32,
    // The VM's record service preserves the original spelling of the basename.
    banks: [Vec<u8>; 2],
}

fn integer(bytes: &mut &[u8]) -> Result<i32> {
    let (field, tail) = bytes.split_at_checked(4).context("short VO integer")?;
    *bytes = tail;
    Ok(i32::from_le_bytes(field.try_into()?))
}

fn parse(mut bytes: &[u8]) -> Result<Vec<Cue>> {
    let count = usize::try_from(integer(&mut bytes)?)?;
    ensure!((1..=LIMIT).contains(&count), "VO event count out of range");
    let mut events = Vec::with_capacity(count);
    let mut linked = vec![false; count];
    for i in 0..count {
        let kind = integer(&mut bytes)?;
        ensure!(kind == 3, "unsupported VO event type {kind} at record {i}");
        let enabled = integer(&mut bytes)?;
        ensure!(
            enabled == i32::from(!linked[i]),
            "unsupported VO entry state at record {i}"
        );
        let target = integer(&mut bytes)?;
        let next = if target == -1 {
            None
        } else {
            let index = usize::try_from(target)?;
            ensure!(
                index > i && index < count && !linked[index],
                "invalid VO link {i} -> {target}"
            );
            linked[index] = true;
            Some(index)
        };
        let time = u32::try_from(integer(&mut bytes)?)?;
        let banks = integer(&mut bytes)?;
        let plane = integer(&mut bytes)?;
        let scale = u8::try_from(integer(&mut bytes)?)?;
        let face = integer(&mut bytes)?;
        let arm = integer(&mut bytes)?;
        let blush = integer(&mut bytes)?;
        let pose = integer(&mut bytes)?;
        let idle = integer(&mut bytes)?;
        let fade = integer(&mut bytes)?;
        ensure!(
            banks == 2 && fade == -1,
            "unsupported VO bank or transition at record {i}: banks {banks}, fade {fade}"
        );
        ensure!(
            (0..4).contains(&plane)
                && (-1..14).contains(&face)
                && (-1..3).contains(&arm)
                && (-1..=1).contains(&blush)
                && (-1..180).contains(&pose)
                && (-1..180).contains(&idle),
            "invalid VO standing fields at record {i}"
        );
        let mut banks = [Vec::new(), Vec::new()];
        for name in &mut banks {
            let (field, rest) = bytes
                .split_at_checked(260)
                .context("short VO bank member")?;
            bytes = rest;
            let end = field
                .iter()
                .position(|&c| c == 0)
                .context("unterminated VO bank member")?;
            resource_name(&field[..end], "data", ".PSB")?;
            *name = field[..end].to_vec();
        }
        events.push(Cue {
            enabled: enabled != 0,
            next,
            time,
            plane,
            scale,
            face,
            arm,
            blush,
            pose,
            idle,
            banks,
        });
    }
    ensure!(bytes.is_empty(), "trailing VO bytes");
    Ok(events)
}

#[derive(Serialize, Deserialize)]
pub(crate) struct VoiceTrack {
    member: String,
    digest: [u8; 32],
    elapsed_ms: u64,
    applied: Vec<bool>,
    #[serde(skip)]
    events: Vec<Cue>,
    #[serde(skip)]
    last_tick: Option<u64>,
}

impl VoiceTrack {
    pub(super) fn member(&self) -> &str {
        &self.member
    }
    pub(super) fn from_bytes(member: String, bytes: &[u8]) -> Result<Self> {
        let events = parse(bytes).with_context(|| format!("dialogue track {member}"))?;
        Ok(Self {
            member,
            digest: Sha256::digest(bytes).into(),
            elapsed_ms: 0,
            applied: vec![false; events.len()],
            events,
            last_tick: None,
        })
    }

    pub(crate) fn load(storage: &dyn ClientStorage, member: String) -> Result<Self> {
        check_asset(&member, "data", ".VO")?;
        let bytes = read(storage, &member, 256 << 10)?;
        Self::from_bytes(member, &bytes)
    }

    pub(super) fn rebind(&mut self, storage: &dyn ClientStorage) -> Result<()> {
        let source = Self::load(storage, self.member.clone())?;
        self.bind_source(source)
    }

    pub(super) fn bind_source(&mut self, source: Self) -> Result<()> {
        ensure!(
            self.member == source.member
                && self.digest == source.digest
                && self.applied.len() == source.events.len(),
            "VO checkpoint source mismatch"
        );
        let mut enabled = source.events.iter().map(|e| e.enabled).collect::<Vec<_>>();
        for (i, cue) in source.events.iter().enumerate() {
            ensure!(
                self.applied[i] == (enabled[i] && u64::from(cue.time) <= self.elapsed_ms),
                "invalid saved VO position"
            );
            if self.applied[i] {
                if let Some(next) = cue.next {
                    enabled[next] = true;
                }
            }
        }
        self.events = source.events;
        Ok(())
    }

    fn advance(&mut self, room: &mut Room, finish: bool) -> Result<bool> {
        let mut enabled: Vec<_> = self.events.iter().map(|c| c.enabled).collect();
        let mut changed = false;
        for (i, cue) in self.events.iter().enumerate() {
            if !enabled[i] {
                continue;
            }
            if !self.applied[i] && (finish || self.elapsed_ms >= u64::from(cue.time)) {
                cue.show(room)?;
                self.applied[i] = true;
                changed = true;
                if cue.next.is_some() {
                    cue.record(room)?;
                }
            }
            if self.applied[i] {
                if let Some(j) = cue.next {
                    enabled[j] = true;
                } else if finish {
                    cue.record(room)?;
                }
            }
        }
        if changed && let Some(page) = &mut room.page {
            page.scene = room.scene.clone();
        }
        Ok(changed)
    }
}

impl Cue {
    fn show(&self, room: &mut Room) -> Result<()> {
        let banks = [
            resource_name(&self.banks[0], "data", ".PSB")?,
            resource_name(&self.banks[1], "data", ".PSB")?,
        ];
        if !room
            .model
            .as_ref()
            .is_some_and(|(p, m)| *p == self.plane && m.uses(&banks))
        {
            room.model = Some((self.plane, crate::story::StandingModels::new(banks)));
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
        if let Some(previous) = track.last_tick.replace(now) {
            track.elapsed_ms = track
                .elapsed_ms
                .saturating_add(now.saturating_sub(previous));
        }
        let changed = track.advance(self, false)?;
        self.voice_track = Some(track);
        Ok(changed)
    }

    pub(super) fn finish_voice_track(&mut self) -> Result<()> {
        if let Some(mut track) = self.voice_track.take() {
            track.advance(self, true)?;
        }
        Ok(())
    }
}
