//! Reviewed SaveData record sequence for the apartment narration safe point.
//! SaveData is one member of a native slot; FLAG, sel and thm have separate roles.
use super::story::{APARTMENT_MESSAGES, MESSAGES};
use anyhow::{Result, ensure};
use crysirror_core::{
    path::{Mount, VfsPath},
    service::ClientStorage,
};
use crysirror_resource::read_all;

pub const COUNT: usize = 8;
const QUICK: &str = "silky-kimaten-01-quick-v1.json";
pub const QUICK_COUNT: usize = 10;

pub fn quick_slots(storage: &dyn ClientStorage) -> Result<Vec<usize>> {
    let path = VfsPath::new(Mount::Save, QUICK)?;
    if storage.metadata(Mount::Save, QUICK)?.is_none() {
        return Ok(Vec::new());
    }
    let bytes = read_all(storage.open_read(&path)?.as_ref(), 128)?;
    let pages: Vec<usize> = serde_json::from_slice(&bytes)?;
    ensure!(
        pages.len() <= QUICK_COUNT && pages.iter().all(|&p| p < MESSAGES),
        "invalid Silky quick-save history"
    );
    Ok(pages)
}

pub fn quick_save(storage: &dyn ClientStorage, page: usize) -> Result<Vec<usize>> {
    ensure!(page < MESSAGES, "quick save outside Silky opening");
    let mut pages = quick_slots(storage)?;
    pages.insert(0, page);
    pages.truncate(QUICK_COUNT);
    storage.write_atomic(
        &VfsPath::new(Mount::Save, QUICK)?,
        &serde_json::to_vec(&pages)?,
    )?;
    Ok(pages)
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    Empty,
    At(usize),
    Room(u32),
    Unsupported,
}

fn path(id: usize) -> Result<VfsPath> {
    ensure!(id < COUNT, "invalid Silky slot");
    Ok(VfsPath::new(
        Mount::Save,
        &format!("SaveData{:03}.dat", id + 1),
    )?)
}

// Each entry starts with a little-endian type. The string length counts encoded bytes.
pub fn record(message: usize) -> Result<Vec<u8>> {
    ensure!(message < APARTMENT_MESSAGES, "unsupported Silky message");
    let mut data = Vec::with_capacity(103);
    let words = |data: &mut Vec<u8>, words: &[u32]| {
        for w in words {
            data.extend(w.to_le_bytes())
        }
    };
    words(&mut data, &[3, 0, 1, 0, 2, 0]);
    data.extend([0, 0, 3, 0]);
    words(&mut data, &[1, 1, 0, 9]);
    data.extend(b"bg001.akb");
    data.extend([0, 0, 0xff, 0xff]);
    words(&mut data, &[3, 1, 0, 6]);
    data.extend(b"01.mes");
    words(&mut data, &[0, message as u32, 0, 0, 1, 0]);
    Ok(data)
}
fn parse(data: &[u8]) -> Result<usize> {
    ensure!(data.len() == 103, "unsupported Silky save size");
    let page = u32::from_le_bytes(data[83..87].try_into()?) as usize;
    ensure!(
        record(page)? == data,
        "unsupported Silky scene or save state"
    );
    Ok(page)
}
fn native_slot(storage: &dyn ClientStorage, id: usize) -> Result<Slot> {
    let path = path(id)?;
    let Some(meta) = storage.metadata(Mount::Save, path.relative())? else {
        return Ok(Slot::Empty);
    };
    if meta.is_directory || meta.size.is_some_and(|n| n != 4 && n != 103) {
        return Ok(Slot::Unsupported);
    }
    let bytes = read_all(storage.open_read(&path)?.as_ref(), 103)?;
    if bytes == [0; 4] {
        return Ok(Slot::Empty);
    }
    Ok(parse(&bytes).map_or(Slot::Unsupported, Slot::At))
}
// A later scene includes additional native records. Keep its CrySirror cursor
// in a separate versioned slot; never replace a native record with a partial one.
fn checkpoint(id: usize) -> Result<VfsPath> {
    ensure!(id < COUNT, "invalid Silky checkpoint");
    Ok(VfsPath::new(
        Mount::Save,
        &format!("silky-kimaten-01-v1-{:03}.cursor", id + 1),
    )?)
}
fn cursor_record(page: usize) -> Result<[u8; 8]> {
    ensure!(page < MESSAGES, "Silky cursor outside reviewed module");
    let mut bytes = *b"SK010000";
    bytes[4..].copy_from_slice(&(page as u32).to_le_bytes());
    Ok(bytes)
}
pub fn inspect(storage: &dyn ClientStorage, id: usize) -> Result<Slot> {
    let path = checkpoint(id)?;
    let Some(meta) = storage.metadata(Mount::Save, path.relative())? else {
        return native_slot(storage, id);
    };
    if meta.is_directory || meta.size.is_some_and(|s| s > crate::room::CHECKPOINT_LIMIT as u64) {
        return Ok(Slot::Unsupported);
    }
    let bytes = read_all(storage.open_read(&path)?.as_ref(), crate::room::CHECKPOINT_LIMIT as u64)?;
    if bytes.starts_with(b"SK02") {
        return Ok(crate::room::Room::checkpoint_label(&bytes).map_or(Slot::Unsupported, Slot::Room));
    }
    let slot = bytes
        .get(4..8)
        .and_then(|n| Some(u32::from_le_bytes(n.try_into().ok()?) as usize))
        .filter(|n| cursor_record(*n).is_ok_and(|v| v.as_slice() == bytes));
    Ok(slot.map_or(Slot::Unsupported, Slot::At))
}

pub(crate) fn load_room(storage: &dyn ClientStorage, id: usize) -> Result<crate::room::Room> {
    let data = read_all(storage.open_read(&checkpoint(id)?)?.as_ref(), crate::room::CHECKPOINT_LIMIT as u64)?;
    let mut room = crate::room::Room::decode_checkpoint(&data)?;
    room.restore_assets(storage)?;
    Ok(room)
}

pub(crate) fn save_room(storage: &dyn ClientStorage, id: usize, data: &[u8]) -> Result<Slot> {
    ensure!(inspect(storage,id)? != Slot::Unsupported, "unsupported existing Silky slot");
    let label = crate::room::Room::checkpoint_label(data)?;
    storage.write_atomic(&checkpoint(id)?,data)?;
    Ok(Slot::Room(label))
}
pub fn catalogue(storage: &dyn ClientStorage) -> Result<[Slot; COUNT]> {
    let mut slots = [Slot::Empty; COUNT];
    for (i, slot) in slots.iter_mut().enumerate() {
        *slot = inspect(storage, i)?;
    }
    Ok(slots)
}
pub fn save(storage: &dyn ClientStorage, id: usize, message: usize) -> Result<()> {
    ensure!(
        inspect(storage, id)? != Slot::Unsupported,
        "unsupported existing Silky slot"
    );
    let sidecar = checkpoint(id)?;
    if message >= APARTMENT_MESSAGES || storage.metadata(Mount::Save, sidecar.relative())?.is_some()
    {
        storage.write_atomic(&sidecar, &cursor_record(message)?)?;
    } else {
        storage.write_atomic(&path(id)?, &record(message)?)?;
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn validates_the_whole_record_before_accepting_a_message() {
        let mut data = record(12).unwrap();
        assert_eq!(data.len(), 103);
        assert_eq!(parse(&data).unwrap(), 12);
        data[44] = b'X';
        assert!(parse(&data).is_err());
        assert!(parse(&data[..83]).is_err());
        assert!(record(MESSAGES).is_err());
    }
}
