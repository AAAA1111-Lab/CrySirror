// SPDX-License-Identifier: MPL-2.0
//! The third string of the late cmdMessage (0x1837a0): UxRuMessageExplain.
//!
//! sub_10103400 reads it by record format: format 5 is a bare command
//! group (flag 1); format 6 splits at the first form feed into "flags,param"
//! and the group, keeping the group when flag bit 0 is set and the 9-field
//! parameter (sub_101032D0) when bit 1 is set. Bit 1 is not admitted.
//!
//! sub_101DDEA0 splits the group at form feeds into timed records
//! "fmt,op,count,strings,format,time,_,[_,]rest": `rest` holds `count`
//! integers, or one string when `count` is 0 and `strings` is 1; other
//! shapes are discarded natively and rejected here. Each record becomes a
//! CMD_DATA whose header is op | count << 16 | (format << 4 | strings) << 24
//! (sub_10102540). Items are ordered by time, stably.
//!
//! cmdMessage appends the group (svdAppendGroup) before
//! RetouchAdvCharacter::say and removes it after say returns. The svd
//! thread (svdProc, sub_101B6F30) runs every record whose time in
//! milliseconds since the group's first poll has passed, through the
//! ordinary method table; while skipping, sub_101F5A10 runs them all at
//! once. Records not yet run when the say returns are dropped.
use anyhow::{Context, Result, bail, ensure};

pub(super) type Record = (u16, u8, Vec<i32>, Vec<Vec<u8>>);

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Item {
    pub at_ms: u32,
    pub record: Record,
}

fn int(field: &[u8]) -> Result<i32> {
    let text = std::str::from_utf8(field)?.trim_matches([' ', '\t']);
    text.parse::<i32>().with_context(|| format!("invalid ExHibit message explain number {text:?}"))
}

/// The timed command group of a late message, if any.
pub(super) fn parse(raw: &[u8], format: u8) -> Result<Vec<Item>> {
    if raw.is_empty() || format < 5 {
        return Ok(Vec::new());
    }
    let group = if format == 5 {
        raw
    } else {
        let split = raw.iter().position(|&b| b == 0x0c);
        let head = split.map_or(raw, |i| &raw[..i]);
        let flags = int(head.split(|&b| b == b',').next().unwrap_or_default())?;
        ensure!(flags & !1 == 0, "unsupported ExHibit message explain flags {flags:#x}");
        if flags & 1 == 0 {
            return Ok(Vec::new());
        }
        split.map_or(&b""[..], |i| &raw[i + 1..])
    };
    let mut items: Vec<Item> = Vec::new();
    for record in group.split(|&b| b == 0x0c) {
        let record = record.trim_ascii();
        if record.is_empty() {
            continue;
        }
        let fmt = int(record.split(|&b| b == b',').next().unwrap_or_default())?;
        let parts = if fmt < 2 { 8 } else { 9 };
        let f: Vec<&[u8]> = record.splitn(parts, |&b| b == b',').collect();
        ensure!(f.len() == parts, "short ExHibit message explain record");
        let op = u16::try_from(int(f[1])?)?;
        let count = int(f[2])?;
        let strings = int(f[3])?;
        let nibble = int(f[4])?;
        let at_ms = u32::try_from(int(f[5])?).context("negative ExHibit message explain time")?;
        ensure!((0..=15).contains(&nibble), "invalid ExHibit message explain format");
        let rest = f[parts - 1];
        let (words, texts) = if count != 0 {
            ensure!((1..=20).contains(&count) && strings == 0, "unsupported ExHibit message explain record shape");
            let words = rest.splitn(count as usize, |&b| b == b',').map(int).collect::<Result<Vec<_>>>()?;
            ensure!(words.len() == count as usize, "short ExHibit message explain operands");
            (words, Vec::new())
        } else if strings == 1 {
            (Vec::new(), vec![rest.to_vec()])
        } else {
            bail!("unsupported ExHibit message explain record shape")
        };
        let flags = (nibble as u8) << 4 | texts.len() as u8;
        let index = items.partition_point(|i| i.at_ms <= at_ms);
        items.insert(index, Item { at_ms, record: (op, flags, words, texts) });
    }
    Ok(items)
}

/// A message's group while its say runs.
pub(super) struct Group {
    started: u64,
    items: std::collections::VecDeque<Item>,
}

impl Group {
    pub fn new(items: Vec<Item>, now: u64) -> Self {
        Self { started: now, items: items.into() }
    }
    /// Records whose time has passed (all of them while skipping).
    pub fn due(&mut self, now: u64, all: bool) -> Vec<Record> {
        let elapsed = now.saturating_sub(self.started);
        let mut out = Vec::new();
        while self.items.front().is_some_and(|i| all || u64::from(i.at_ms) <= elapsed) {
            out.push(self.items.pop_front().expect("due item").record);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_decode_to_ordered_method_records() -> Result<()> {
        let raw = b"1,\x0c2,37,11,0,2,5222,0,11,7,7,8,-12345,9,-1,-1,-1,-12345,-12345,-12345\x0c2,101,2,0,0,2230,0,1,0,1\x0c2,100,0,1,2,63,0,8,0,-1,1007,2.0,-3,*";
        let items = parse(raw, 6)?;
        assert_eq!(items.len(), 3);
        assert_eq!(items[0].at_ms, 63);
        assert_eq!(items[0].record, (100, 0x21, vec![], vec![b"0,-1,1007,2.0,-3,*".to_vec()]));
        assert_eq!(items[1].record, (101, 0, vec![0, 1], vec![]));
        assert_eq!(items[2].record.0, 37);
        assert_eq!(items[2].record.1, 0x20);
        assert_eq!(items[2].record.2, vec![7, 7, 8, -12345, 9, -1, -1, -1, -12345, -12345, -12345]);
        let mut group = Group::new(items, 1000);
        assert!(group.due(1062, false).is_empty());
        assert_eq!(group.due(1063, false).len(), 1);
        assert_eq!(group.due(1063, true).len(), 2);
        assert!(parse(b"0,\x0c2,37,1,0,0,1,0,1,5", 6)?.is_empty());
        assert!(parse(b"2,x", 6).is_err());
        assert!(parse(b"1,\x0c2,37,0,2,0,1,0,1,5", 6).is_err());
        assert!(parse(b"anything", 4)?.is_empty());
        Ok(())
    }
}
