//! Little-endian dialogue event records for the reviewed Silky profile.
use crate::profile::resource_name;
use anyhow::{Context, Result, bail, ensure};

pub(super) const BYTE_LIMIT: usize = 256 << 10;

#[derive(Debug)]
pub(super) struct Event {
    pub enabled: bool,
    pub next: Option<usize>,
    pub time: u32,
    pub effect: Effect,
}

#[derive(Debug)]
pub(super) enum Effect {
    Background { member: Vec<u8>, asset: String },
    Portrait(PortraitCue),
}

#[derive(Debug)]
pub(super) struct PortraitCue {
    pub message_window: bool,
    pub plane: i32,
    pub scale: u8,
    pub face: i32,
    pub arm: i32,
    pub blush: i32,
    pub pose: i32,
    pub idle: i32,
    pub banks: [Vec<u8>; 2],
}

fn word(bytes: &mut &[u8]) -> Result<i32> {
    let (field, tail) = bytes.split_at_checked(4).context("short VO integer")?;
    *bytes = tail;
    Ok(i32::from_le_bytes(field.try_into()?))
}

fn member(bytes: &mut &[u8]) -> Result<Vec<u8>> {
    let (field, tail) = bytes
        .split_at_checked(260)
        .context("short VO resource field")?;
    let end = field
        .iter()
        .position(|&c| c == 0)
        .context("unterminated VO resource name")?;
    *bytes = tail;
    Ok(field[..end].to_vec())
}

fn effect(kind: i32, bytes: &mut &[u8]) -> Result<Effect> {
    if kind == 2 {
        let parameter = word(bytes)?;
        let children = word(bytes)?;
        ensure!(
            parameter == 100 && children == 0,
            "unsupported VO background parameters {parameter}, {children} child layers"
        );
        let member = member(bytes)?;
        let asset = resource_name(&member, "layer", ".AKB")?;
        return Ok(Effect::Background { member, asset });
    }
    ensure!(matches!(kind, 3 | 4), "unsupported VO event type {kind}");
    let count = word(bytes)?;
    let plane = word(bytes)?;
    let scale = u8::try_from(word(bytes)?)?;
    let face = word(bytes)?;
    let arm = word(bytes)?;
    let blush = word(bytes)?;
    let pose = word(bytes)?;
    let idle = word(bytes)?;
    let transition = word(bytes)?;
    ensure!(
        count == 2 && transition == -1,
        "unsupported VO portrait bank count {count}, transition {transition}"
    );
    ensure!(
        (0..4).contains(&plane)
            && (-1..14).contains(&face)
            && (-1..3).contains(&arm)
            && (-1..=1).contains(&blush)
            && (-1..180).contains(&pose)
            && (-1..180).contains(&idle),
        "invalid VO portrait fields"
    );
    let banks = [member(bytes)?, member(bytes)?];
    for name in &banks {
        resource_name(name, "data", ".PSB")?;
    }
    Ok(Effect::Portrait(PortraitCue {
        message_window: kind == 4,
        plane,
        scale,
        face,
        arm,
        blush,
        pose,
        idle,
        banks,
    }))
}

pub(super) fn parse(mut bytes: &[u8]) -> Result<Vec<Event>> {
    ensure!(bytes.len() <= BYTE_LIMIT, "oversized VO member");
    let count = usize::try_from(word(&mut bytes)?)?;
    // Every record has a 16-byte header before its type-specific payload.
    ensure!(count <= bytes.len() / 16, "VO count exceeds available data");
    let mut events = Vec::with_capacity(count);
    for index in 0..count {
        let kind = word(&mut bytes)?;
        let enabled = word(&mut bytes)? != 0;
        let link = word(&mut bytes)?;
        let next = if link == -1 {
            None
        } else {
            let target = usize::try_from(link).context("negative VO link")?;
            ensure!(target < count, "invalid VO link {index} -> {target}");
            Some(target)
        };
        let time = u32::try_from(word(&mut bytes)?).context("negative VO timestamp")?;
        let effect = effect(kind, &mut bytes)
            .with_context(|| format!("VO type {kind} at record {index}"))?;
        events.push(Event {
            enabled,
            next,
            time,
            effect,
        });
    }
    ensure!(bytes.is_empty(), "trailing VO bytes");
    // The native message-exit routine follows links to their terminal record.
    // Detect cycles before admitting the track, including backward links.
    let mut mark = vec![0u8; count];
    for source in 0..count {
        let mut at = Some(source);
        while let Some(i) = at {
            match mark[i] {
                2 => break,
                1 => bail!("cyclic VO link at record {i}"),
                _ => {
                    mark[i] = 1;
                    at = events[i].next;
                }
            }
        }
        at = Some(source);
        while let Some(i) = at {
            if mark[i] != 1 {
                break;
            }
            mark[i] = 2;
            at = events[i].next;
        }
    }
    Ok(events)
}
