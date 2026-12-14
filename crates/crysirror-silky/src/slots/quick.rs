//! Native quick saves move the previous nine records down and load the first
//! record by default. Keep that ordering in one bounded, atomic client file.
//! Read the original opening-only list until the first successful v2 write.
use super::{QUICK_COUNT, cursor_record, legacy_quick_slots};
use crate::room::{CHECKPOINT_LIMIT, Room};
use anyhow::{Context, Result, ensure};
use crysirror_core::{
    path::{Mount, VfsPath},
    service::ClientStorage,
};
use sha2::{Digest, Sha256};

const PATH: &str = "silky-kimaten-quick-v2.bin";
const LIMIT: usize = 36 + QUICK_COUNT * (4 + CHECKPOINT_LIMIT);

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(untagged)]
pub(crate) enum Entry {
    Opening(usize),
    Room {
        module: String,
        label: u32,
        #[serde(skip)]
        key: [u8; 32],
    },
}

impl Entry {
    fn inspect(data: &[u8]) -> Result<Self> {
        if data.len() == 8 {
            let page = u32::from_le_bytes(data[4..].try_into()?) as usize;
            ensure!(cursor_record(page)? == data, "invalid Silky quick page");
            return Ok(Self::Opening(page));
        }
        let room = Room::decode_checkpoint(data)?;
        Ok(Self::Room {
            module: room.scenario_name().to_owned(),
            label: u32::try_from(room.label().context("missing quick label")?)?,
            key: Sha256::digest(data).into(),
        })
    }
}

fn encode<'a>(records: impl Iterator<Item = &'a [u8]>) -> Result<Vec<u8>> {
    let mut data = b"SKQ2".to_vec();
    data.resize(36, 0);
    for record in records.take(QUICK_COUNT) {
        ensure!(
            (8..=CHECKPOINT_LIMIT).contains(&record.len()),
            "invalid Silky quick record"
        );
        data.extend((record.len() as u32).to_le_bytes());
        data.extend(record);
    }
    let digest = Sha256::digest(&data[36..]);
    data[4..36].copy_from_slice(&digest);
    Ok(data)
}

fn decode(data: &[u8]) -> Result<Vec<&[u8]>> {
    ensure!(
        (36..=LIMIT).contains(&data.len())
            && data.starts_with(b"SKQ2")
            && Sha256::digest(&data[36..])[..] == data[4..36],
        "invalid Silky quick history"
    );
    let mut remaining = &data[36..];
    let mut records = Vec::new();
    while !remaining.is_empty() {
        ensure!(
            records.len() < QUICK_COUNT && remaining.len() >= 4,
            "invalid Silky quick count"
        );
        let size = u32::from_le_bytes(remaining[..4].try_into()?) as usize;
        ensure!(
            (8..=CHECKPOINT_LIMIT).contains(&size),
            "invalid Silky quick length"
        );
        records.push(
            remaining
                .get(4..4 + size)
                .context("short Silky quick payload")?,
        );
        remaining = &remaining[4 + size..];
    }
    Ok(records)
}

fn read(storage: &dyn ClientStorage) -> Result<Vec<u8>> {
    if storage.metadata(Mount::Save, PATH)?.is_none() {
        let pages = legacy_quick_slots(storage)?
            .into_iter()
            .map(cursor_record)
            .collect::<Result<Vec<_>>>()?;
        return encode(pages.iter().map(|page| page.as_slice()));
    }
    let file = storage.open_read(&VfsPath::new(Mount::Save, PATH)?)?;
    crysirror_resource::read_all(file.as_ref(), LIMIT as u64)
}

pub(crate) fn catalogue(storage: &dyn ClientStorage) -> Result<Vec<Entry>> {
    decode(&read(storage)?)?
        .into_iter()
        .map(Entry::inspect)
        .collect()
}

pub(crate) fn save(storage: &dyn ClientStorage, record: Vec<u8>) -> Result<Vec<Entry>> {
    let old = read(storage)?;
    let records = decode(&old)?;
    let new = encode(std::iter::once(record.as_slice()).chain(records))?;
    let catalogue = decode(&new)?
        .into_iter()
        .map(Entry::inspect)
        .collect::<Result<_>>()?;
    storage.write_atomic(&VfsPath::new(Mount::Save, PATH)?, &new)?;
    Ok(catalogue)
}

pub(crate) fn opening(page: usize) -> Result<Vec<u8>> {
    Ok(cursor_record(page)?.to_vec())
}

pub(crate) fn restore(
    storage: &dyn ClientStorage,
    index: usize,
    expected: Entry,
) -> Result<Box<Room>> {
    let history = read(storage)?;
    let record = *decode(&history)?
        .get(index)
        .context("missing Silky quick save")?;
    ensure!(
        matches!(expected, Entry::Room { key, .. } if key[..] == Sha256::digest(record)[..]),
        "Silky quick history changed"
    );
    let mut room = Box::new(Room::decode_checkpoint(record)?);
    room.restore_assets(storage)?;
    Ok(room)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reject_corrupt_or_malformed_quick_history_before_use() -> Result<()> {
        let record = opening(45)?;
        let mut history = encode(std::iter::once(record.as_slice()))?;
        assert_eq!(decode(&history)?, [record.as_slice()]);
        history[40] ^= 1;
        assert!(decode(&history).is_err());
        let mut truncated = history[..39].to_vec();
        let digest = Sha256::digest(&truncated[36..]);
        truncated[4..36].copy_from_slice(&digest);
        assert!(decode(&truncated).is_err());
        assert!(Entry::inspect(b"badbytes").is_err());
        Ok(())
    }
}
