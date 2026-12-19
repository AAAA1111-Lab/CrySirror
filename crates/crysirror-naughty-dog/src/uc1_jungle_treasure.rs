// SPDX-License-Identifier: MPL-2.0
//! BCAS20024 HiddenTreasure data and saved-type gate, not weapon ammo.
//! A30D0/A319C filters original spawners, A3210..A327C reads the type
//! property and calls 1CDF40 against the saved unique type list.
use std::collections::BTreeMap;

pub const FACTORY: u32 = 0x67a8_2b28;
const TYPE_PROPERTY: u32 = 0xb45c_9beb;
const MANUAL_FLAG: [u32; 3] = [0xbe92_d858, 1, 0xa1a9_d6e9];
const TREASURES_ROOT: u32 = 0x8ad2_cfce;
const TREASURES_CLASS: u32 = 0x035d_dea0;
const LITERAL_STRING: u32 = 0x637b_db3e;
const ARRAY_CLASS: u32 = 0x1db7_e10d;

fn sid(raw: &[u8]) -> u32 {
    let mut c = 0u32;
    for &b in raw {
        c ^= (b as u32) << 24;
        for _ in 0..8 {
            c = if c >> 31 == 0 {
                c << 1
            } else {
                (c << 1) ^ 0x04c1_1db7
            };
        }
    }
    c
}
fn word(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(
        bytes.get(at..at.checked_add(4)?)?.try_into().ok()?,
    ))
}
fn half(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(
        bytes.get(at..at.checked_add(2)?)?.try_into().ok()?,
    ))
}
fn cstr(bytes: &[u8], at: usize) -> Option<&str> {
    let tail = bytes.get(at..)?;
    let end = tail[..tail.len().min(64)].iter().position(|b| *b == 0)?;
    let name = std::str::from_utf8(&tail[..end]).ok()?;
    (!name.is_empty()).then_some(name)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Definition<'a> {
    pub native_type: u32,
    pub title: u32,
    pub pickup_message: u32,
    pub art: &'a str,
}

pub struct Catalog<'a>(BTreeMap<u32, Definition<'a>>);
impl<'a> Catalog<'a> {
    pub fn read(bytes: &'a [u8]) -> Option<Self> {
        if bytes.get(..4)? != b"DC00" || word(bytes, 4)? != 1 {
            return None;
        }
        let end = word(bytes, 8)? as usize;
        let body = bytes.get(..end)?;
        let nfix = word(bytes, end)? as usize;
        if nfix > 1024 {
            return None;
        }
        let trailer_end = end.checked_add(4 + 4 * nfix)?;
        let padding = bytes.get(trailer_end..)?;
        if padding.len() > 15 || padding.iter().any(|w| *w != 0) {
            return None;
        }
        let mut fix = std::collections::BTreeSet::new();
        for i in 0..nfix {
            let at = word(bytes, end + 4 + 4 * i)? as usize;
            if at % 4 != 0 || at.checked_add(4)? > end || !fix.insert(at) {
                return None;
            }
        }
        let ptr = |at: usize| {
            if !fix.contains(&at) {
                return None;
            }
            let dst = word(body, at)? as usize;
            (dst < end).then_some(dst)
        };
        let root = ptr(0x10)?;
        if word(body, root)? != 1
            || word(body, root + 4)? != 0
            || word(body, root + 8)? != 1
            || word(body, root + 12)? != TREASURES_ROOT
            || word(body, root + 16)? != 0xf6e5_ac56
            || cstr(body, ptr(root + 20)?)? != "*treasures*"
            || word(body, root + 24)? != 0
        {
            return None;
        }
        let value = ptr(root + 28)?;
        if word(body, value.checked_sub(4)?)? != TREASURES_CLASS {
            return None;
        }
        let count = word(body, value)? as usize;
        if count == 0 || count > 128 {
            return None;
        }
        let first = ptr(value + 4)?;
        if word(body, first.checked_sub(4)?)? != ARRAY_CLASS {
            return None;
        }
        let cell = |at: usize| {
            let text_at = ptr(at)?;
            if word(body, text_at.checked_sub(4)?)? != LITERAL_STRING {
                return None;
            }
            let name = cstr(body, text_at)?;
            let id = word(body, at + 4)?;
            (sid(name.as_bytes()) == id).then_some((name, id))
        };
        let mut definitions = BTreeMap::new();
        for i in 0..count {
            let row = first + i * 32;
            let (kind, native_type) = cell(row)?;
            let (title_name, title) = cell(row + 8)?;
            let (pickup_name, pickup_message) = cell(row + 16)?;
            let (art, _) = cell(row + 24)?;
            if !kind.starts_with("treasure-type-")
                || !title_name.ends_with("_TITLE")
                || !pickup_name.ends_with("_PICKUP")
                || !art.starts_with("treasure-")
            {
                return None;
            }
            if definitions
                .insert(
                    native_type,
                    Definition {
                        native_type,
                        title,
                        pickup_message,
                        art,
                    },
                )
                .is_some()
            {
                return None;
            }
        }
        Some(Self(definitions))
    }
    pub fn get(&self, native_type: u32) -> Option<Definition<'a>> {
        self.0.get(&native_type).copied()
    }
    pub fn len(&self) -> usize {
        self.0.len()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Birth {
    Ambient,
    ManualOnly,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement<'a> {
    pub world_name: u32,
    pub position: [f32; 3],
    pub definition: Definition<'a>,
    pub birth: Birth,
    pub collected_type: bool,
}

/// Mounted native class row and its serialized property path, not an art-name guess.
/// Explicit manual-only rows are recognized but not authorized here.
pub fn placement<'a>(
    bytes: &[u8],
    relocate: impl Fn(usize) -> Option<usize>,
    group: usize,
    row: usize,
    catalog: &Catalog<'a>,
    saved: &Collected,
) -> Option<Placement<'a>> {
    bytes.get(row..row.checked_add(0x70)?)?;
    let first = group.checked_add(0x18)?;
    let index = row.checked_sub(first)?;
    if index % 0x70 != 0 || index / 0x70 >= word(bytes, group + 0x10)? as usize {
        return None;
    }
    // The original registered factory is present directly; this four-row
    // slice does not infer an implementation from an unknown parent class.
    let table = relocate(group + 0x14)?;
    let nr = word(bytes, table + 4)? as usize;
    if nr > 4096 {
        return None;
    }
    let class_key = sid(b"treasure");
    let mut class = None;
    for i in 0..nr {
        let def = table.checked_add(8 + i * 16)?;
        if word(bytes, def)? == class_key && class.replace(def).is_some() {
            return None;
        }
    }
    let def = class?;
    if word(bytes, def + 4)? != FACTORY
        || word(bytes, def + 12)? != 0xffff0000
        || cstr(bytes, relocate(def + 8)?)? != "treasure"
    {
        return None;
    }
    let at = |offset| row + offset;
    let name = word(bytes, at(0x44))?;
    if word(bytes, at(0x58))? != sid(b"treasure")
        || sid(cstr(bytes, relocate(at(0x54))?)?.as_bytes()) != name
    {
        return None;
    }
    let count = word(bytes, at(0x68))?;
    let manual = match count {
        0 => false,
        1 => {
            let flags = relocate(at(0x6c))?;
            if [
                word(bytes, flags)?,
                word(bytes, flags + 4)?,
                word(bytes, flags + 8)?,
            ] != MANUAL_FLAG
            {
                return None;
            }
            true
        }
        _ => return None,
    };
    let props = relocate(at(0x50))?;
    if word(bytes, props)? != 1 || word(bytes, props + 4)? != TYPE_PROPERTY {
        return None;
    }
    let property = relocate(props + 8)?;
    if word(bytes, property)? != TYPE_PROPERTY
        || half(bytes, property + 6)? != 6
        || half(bytes, property + 8)? != 4
    {
        return None;
    }
    let name_ptr = relocate(property + 0x10)?;
    let definition = catalog.get(sid(cstr(bytes, name_ptr)?.as_bytes()))?;
    let position =
        core::array::from_fn::<_, 3, _>(|i| f32::from_bits(word(bytes, row + 4 * i).unwrap()));
    if !position.into_iter().all(f32::is_finite) {
        return None;
    }
    let birth = if manual {
        Birth::ManualOnly
    } else {
        Birth::Ambient
    };
    let collected_type = saved.contains(definition.native_type);
    Some(Placement {
        world_name: name,
        position,
        definition,
        birth,
        collected_type,
    })
}

/// Original 1CDF40/1CDFD0 saves unique treasure types, up to 128.
/// The initial save list is an input, not a fabricated empty game profile.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Collected(Vec<u32>);
/// CrySirror's UC1 profile transport; the PS3 save container is
/// not encoded here. No checkpoint-slot data or another title's save.
pub const PROFILE_PATH: &str = "naughty-dog/uc1-collectibles.bin";
const PROFILE_TAG: &[u8; 4] = b"UCT1";
impl Collected {
    pub fn from_saved(types: Vec<u32>) -> Option<Self> {
        if types.len() > 128 || types.contains(&0) {
            return None;
        }
        for (at, t) in types.iter().enumerate() {
            if types[..at].contains(t) {
                return None;
            }
        }
        Some(Self(types))
    }
    pub fn decode_profile(bytes: &[u8]) -> Option<Self> {
        if bytes.get(..4)?!=PROFILE_TAG {return None;}
        let count=word(bytes,4)? as usize;
        if count>128 || bytes.len()!=8+4*count {return None;}
        Self::from_saved((0..count).map(|i|word(bytes,8+4*i)).collect::<Option<_>>()?)
    }
    pub fn encode_profile(&self)->Vec<u8> {
        let mut bytes=Vec::with_capacity(8+4*self.0.len());
        bytes.extend_from_slice(PROFILE_TAG);
        bytes.extend_from_slice(&(self.0.len() as u32).to_be_bytes());
        for &kind in &self.0 {bytes.extend_from_slice(&kind.to_be_bytes());}
        bytes
    }
    pub fn contains(&self, kind: u32) -> bool {
        self.0.contains(&kind)
    }
    pub fn snapshot(&self) -> &[u32] {
        &self.0
    }
    /// This is the state mutation part only; not a Triangle/timing
    /// producer. The caller must own and consume that native transition.
    pub fn record_picked_up(&mut self, kind: u32) -> bool {
        if kind == 0 || self.0.len() == 128 || self.contains(kind) {
            return false;
        }
        self.0.push(kind);
        true
    }
}

/// Process weak references include generation zero, but a null process
/// cannot own 141198's request or the resulting PickedUp transition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Weak {
    pub entity: u32,
    pub generation: u64,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CandidateResponse {
    pub priority: u32,
    pub additive_score: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NativeAction {
    pub player: Weak,
    pub target: Weak,
    pub action_generation: u64,
}
/// One original collectible process. A separately established current actor
/// and native graph must own the 89F980D7 event to retire it. This never
/// derives admission from the item merely being inside a distance radius.
pub struct Instance {
    owner: Weak,
    kind: u32,
    picked: bool,
}
impl Instance {
    pub fn from_registered(placement: Placement<'_>, owner: Weak) -> Option<Self> {
        if owner.entity == 0 || placement.collected_type {
            return None;
        }
        Some(Self {
            owner,
            kind: placement.definition.native_type,
            picked: false,
        })
    }
    /// 2032D185 (bool true, priority 3) + FE666E44 (score 20).
    pub fn response(&self, owner: Weak) -> Option<CandidateResponse> {
        (self.owner == owner && !self.picked).then_some(CandidateResponse {
            priority: 3,
            additive_score: 20.,
        })
    }
    /// 141358 sets Process object byte +C4 before virtual +54 increments
    /// its PickedUp request. A collected process no longer advertises.
    pub fn accept_at_graph_signal(&mut self, offered: NativeAction, posted: NativeAction) -> bool {
        if offered != posted
            || posted.target != self.owner
            || posted.player.entity == 0
            || posted.player == posted.target
            || posted.action_generation == 0
            || self.picked
        {
            return false;
        }
        self.picked = true;
        true
    }
    /// bafe0 native state Enter saves by type, then disposes even when the
    /// saved-type insertion was duplicate or already at capacity.
    pub fn enter_picked_up(self, save: &mut Collected) -> Option<bool> {
        self.picked.then(|| save.record_picked_up(self.kind))
    }
}
