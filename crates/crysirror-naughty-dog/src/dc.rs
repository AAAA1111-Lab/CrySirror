// SPDX-License-Identifier: MPL-2.0
//! DC script modules (`dc1.psarc/*.bin`) and the 32-bit address space the
//! script VM runs in.
//!
//! A module is `"DC00"`, version 1, payload size, 0, a root pointer at 0x10
//! and a trailing fix-up table (count, then payload offsets of pointer
//! words). Every value is preceded by its type `StringId`; the root is a
//! `script-file` `{1, count, [(name, value pointer)]}`. Modules are mapped
//! at distinct bases so script pointers stay valid 32-bit addresses, as on
//! the PPU. Native lookup (`sub_158048`) searches the sorted native table
//! first, then the DC symbol hash table; a later module's definition of a
//! name replaces an earlier one.
use anyhow::{Context, Result, bail, ensure};
use std::collections::HashMap;

/// Naughty Dog `StringId`: CRC-32 MSB-first, polynomial 0x04C11DB7, initial 0.
pub const fn sid(s: &str) -> u32 {
    sid_bytes(s.as_bytes())
}

pub(crate) const fn sid_bytes(b: &[u8]) -> u32 {
    let mut c = 0u32;
    let mut i = 0;
    while i < b.len() {
        c ^= (b[i] as u32) << 24;
        let mut k = 0;
        while k < 8 {
            c = if c & 0x8000_0000 != 0 { (c << 1) ^ 0x04C1_1DB7 } else { c << 1 };
            k += 1;
        }
        i += 1;
    }
    c
}

pub const TYPE_SCRIPT_FILE: u32 = sid("script-file");
pub const TYPE_SCRIPT_LAMBDA: u32 = sid("script-lambda");
pub const TYPE_STATE_SCRIPT: u32 = sid("state-script");
pub const TYPE_ARRAY: u32 = sid("array");
pub const TYPE_STRING: u32 = sid("string");

/// First module base. Modules pack in 1 MiB steps; `MODULE_WINDOW` bounds
/// one module and is the package window granularity.
const MODULE_BASE: u32 = 0x1000_0000;
const MODULE_WINDOW: u32 = 0x0100_0000;
/// Level package data mapped for script lambdas stored in packages (load
/// regions); each package gets a window rounded up to 16 MiB.
const PACKAGE_BASE: u32 = 0x8000_0000;
/// Script-visible runtime data (locators, strings, variables) allocated by
/// natives.
pub const HEAP_BASE: u32 = 0x0800_0000;
const HEAP_LIMIT: usize = 16 << 20;

struct Region {
    base: u32,
    data: Vec<u8>,
}

/// Script-visible memory: relocated DC modules and the native heap.
pub struct Memory {
    regions: Vec<Region>,
    /// UC3 top-level values carry no type word; their script-file entry
    /// names the type instead (see [`Dc::load`]).
    root_types: std::collections::HashMap<u32, u32>,
    /// UC1 tags values with the `StringId` of their C++ class
    /// (`ScriptLambda`, `GameTaskSubnode`); this maps the classes the
    /// runtime tests to the DC type names UC2 stores (`script-lambda`).
    class_types: std::collections::HashMap<u32, u32>,
}

impl Default for Memory {
    fn default() -> Self {
        Self { regions: vec![Region { base: HEAP_BASE, data: Vec::new() }], root_types: Default::default(), class_types: Default::default() }
    }
}

impl Memory {
    fn region(&self, addr: u32, len: usize) -> Result<(&Region, usize)> {
        for r in &self.regions {
            if addr >= r.base && ((addr - r.base) as usize).checked_add(len).is_some_and(|e| e <= r.data.len()) {
                return Ok((r, (addr - r.base) as usize));
            }
        }
        bail!("script address {addr:#010x} is not mapped")
    }
    pub fn bytes(&self, addr: u32, len: usize) -> Result<&[u8]> {
        let (r, o) = self.region(addr, len)?;
        Ok(&r.data[o..o + len])
    }
    pub fn u32(&self, addr: u32) -> Result<u32> {
        Ok(u32::from_be_bytes(self.bytes(addr, 4)?.try_into()?))
    }
    pub fn f32(&self, addr: u32) -> Result<f32> {
        Ok(f32::from_bits(self.u32(addr)?))
    }
    pub fn write_u32(&mut self, addr: u32, value: u32) -> Result<()> {
        for r in &mut self.regions {
            if addr >= r.base && ((addr - r.base) as usize) + 4 <= r.data.len() {
                let o = (addr - r.base) as usize;
                r.data[o..o + 4].copy_from_slice(&value.to_be_bytes());
                return Ok(());
            }
        }
        bail!("script store to unmapped address {addr:#010x}")
    }
    /// NUL-terminated string at `addr` (at most 1 KiB).
    pub fn cstr(&self, addr: u32) -> Result<String> {
        let (r, o) = self.region(addr, 1)?;
        let tail = &r.data[o..r.data.len().min(o + 1024)];
        let end = tail.iter().position(|b| *b == 0).context("unterminated script string")?;
        Ok(String::from_utf8_lossy(&tail[..end]).into_owned())
    }
    /// The type `StringId` stored before a DC value (for a UC3 top-level
    /// value, the one its script-file entry names).
    pub fn type_of(&self, value: u32) -> Result<u32> {
        if let Some(t) = self.root_types.get(&value) {
            return Ok(*t);
        }
        let tag = self.u32(value.checked_sub(4).context("DC value at address 0")?)?;
        Ok(self.class_types.get(&tag).copied().unwrap_or(tag))
    }
    /// Allocate `len` zeroed heap bytes (4-byte aligned).
    pub fn alloc(&mut self, len: usize) -> Result<u32> {
        let heap = &mut self.regions[0];
        let at = heap.data.len().next_multiple_of(4);
        ensure!(at + len <= HEAP_LIMIT, "script heap exhausted");
        heap.data.resize(at + len, 0);
        Ok(HEAP_BASE + at as u32)
    }
    /// A heap copy of `s` with its NUL.
    pub fn alloc_str(&mut self, s: &str) -> Result<u32> {
        let at = self.alloc(s.len() + 1)?;
        let o = (at - HEAP_BASE) as usize;
        self.regions[0].data[o..o + s.len()].copy_from_slice(s.as_bytes());
        Ok(at)
    }
}

/// One loaded module.
#[derive(Clone, Debug)]
pub struct Module {
    pub name: u32,
    pub base: u32,
    pub len: u32,
    /// Top-level `(name, value address)` in file order.
    pub entries: Vec<(u32, u32)>,
}

/// Loaded modules and the DC symbol table.
#[derive(Default)]
pub struct Dc {
    pub mem: Memory,
    pub modules: Vec<Module>,
    pub symbols: HashMap<u32, u32>,
    /// Mapped level packages by name `StringId`, with their base.
    pub packages: HashMap<u32, u32>,
    next_package: u32,
    /// Offset of the next module from `MODULE_BASE`.
    next_module: u32,
    /// Modules use the UC3 layout (bitmap fix-ups, inline typed root):
    /// `map` values are then `{count, keys, values}` instead of
    /// `{count, [(key, value)]}`.
    pub uc3: bool,
    /// Modules use the UC1 layout (`ScriptFile` root, class-tagged values).
    pub uc1: bool,
}

const CLASS_SCRIPT_FILE: u32 = sid("ScriptFile");
const UC1_LITERAL_STRING: u32 = 0x260d_2308;

/// UC1 value classes read by the shared runtime, with the DC type name UC2
/// tags the same record with.
const UC1_CLASSES: [(&str, &str); 14] = [
    ("ScriptFile", "script-file"),
    ("ScriptLambda", "script-lambda"),
    ("String", "string"),
    ("Array", "array"),
    ("Map", "map"),
    ("Symbol", "symbol"),
    ("Vector", "vector"),
    ("Point", "point"),
    ("Locator", "locator"),
    ("Continue", "continue"),
    ("GameTaskGraph", "game-task-graph"),
    ("GameTaskNode", "game-task-node"),
    ("GameTaskSubnode", "game-task-subnode"),
    ("StateObject", "state-object"),
];

impl Dc {
    /// The first game's region script is a DC00 with a ScriptLambda
    /// root. Its relocation list is relative to this file, not its PAK.
    pub(crate) fn uc1_region_lambda(&mut self, bytes: &[u8]) -> Result<u32> {
        ensure!(self.uc1 && bytes.starts_with(b"DC00"), "expected UC1 DC00 region");
        let word = |at: usize| -> Result<usize> {
            Ok(u32::from_be_bytes(bytes.get(at..at + 4).context("short UC1 DC00")?.try_into()?) as usize)
        };
        let size = word(8)?;
        ensure!(word(4)? == 1 && (0x24..=bytes.len()).contains(&size), "UC1 region DC00 size");
        let root = word(16)?;
        ensure!(root >= 0x18 && root + 12 <= size && word(root - 4)? == sid("ScriptLambda") as usize,
            "UC1 region lambda root");
        let count = word(size)?;
        ensure!(count <= size / 4 && size + 4 + 4 * count <= bytes.len(), "UC1 region relocation count");
        // A corrupt relocation must not consume any of the VM heap.
        let relocations = || (0..count).map(|i| word(size + 4 + i * 4));
        for at in relocations() {
            let at = at?;
            ensure!(at % 4 == 0 && at + 4 <= size && word(at)? <= size, "UC1 region pointer");
        }
        let base = self.mem.alloc(size)?;
        let off = (base - HEAP_BASE) as usize;
        let data = &mut self.mem.regions[0].data[off..off + size];
        data.copy_from_slice(&bytes[..size]);
        for at in relocations() {
            let at = at?;
            data[at..at + 4].copy_from_slice(&(base + word(at)? as u32).to_be_bytes());
        }
        let root = base + root as u32;
        // Inline roots do not go through Dc::load and must have the
        // validated ScriptLambda class normalized independently.
        self.mem.root_types.insert(root, TYPE_SCRIPT_LAMBDA);
        Ok(root)
    }

    /// Map a relocated level package (pointer words hold package offsets)
    /// so script lambdas stored in it can run. Returns the package base.
    pub fn map_package(&mut self, name: u32, data: &[u8], pointers: impl Iterator<Item = usize>) -> Result<u32> {
        if let Some(base) = self.packages.get(&name) {
            return Ok(*base);
        }
        let base = PACKAGE_BASE.checked_add(self.next_package).context("package address space")?;
        let window = u32::try_from(data.len().next_multiple_of(MODULE_WINDOW as usize).max(MODULE_WINDOW as usize))?;
        ensure!(base.checked_add(window).is_some_and(|end| end <= 0xF000_0000), "package address space exhausted");
        let mut bytes = data.to_vec();
        for at in pointers {
            ensure!(at % 4 == 0 && at + 4 <= bytes.len(), "package pointer outside data");
            let v = u32::from_be_bytes(bytes[at..at + 4].try_into()?);
            bytes[at..at + 4].copy_from_slice(&(base + v).to_be_bytes());
        }
        self.mem.regions.push(Region { base, data: bytes });
        self.next_package += window;
        self.packages.insert(name, base);
        Ok(base)
    }

    /// Copy a UC3 `state-script` into the UC2 layout the state-script
    /// runtime reads, on the script heap, and return the copy's value
    /// address (its type word precedes it).
    ///
    /// UC3 script: `{name, ?, ?, dictionary, initial state, options, 0,
    /// state count, states}` (two words after the name that UC2 lacks).
    /// UC2: `{name, dictionary, initial state, 0, options, state count,
    /// states}`. States are `{name, block count, blocks}` in both. A UC3
    /// block is 32 bytes `{kind, event, 0, u16 track count | u16 lambda
    /// count, tracks, debug string, 0, 0}`; a UC2 block is `{kind, event,
    /// 0, track group}` with the group `{track count, tracks}`. Tracks are
    /// `{name, entry count, entries}` (UC3: `u16 track index | u16 entry
    /// count`); UC3 entries are `(lambda, label)`,
    /// UC2 entries `(label, lambda)`.
    fn uc3_state_script(&mut self, s3: u32) -> Result<u32> {
        let m = &self.mem;
        let (name, dict, initial, options, states_n, states3) =
            (m.u32(s3)?, m.u32(s3 + 0xc)?, m.u32(s3 + 0x10)?, m.u32(s3 + 0x14)?, m.u32(s3 + 0x1c)?, m.u32(s3 + 0x20)?);
        ensure!(states_n < 4096, "UC3 state count");
        let base = self.mem.alloc(4 + 28)?;
        let s2 = base + 4;
        for (k, w) in [TYPE_STATE_SCRIPT, name, dict, initial, 0, options, states_n].into_iter().enumerate() {
            self.mem.write_u32(base + 4 * k as u32, w)?;
        }
        let states2 = self.mem.alloc(12 * states_n as usize)?;
        self.mem.write_u32(s2 + 0x18, states2)?;
        for i in 0..states_n {
            let (st3, st2) = (states3 + 12 * i, states2 + 12 * i);
            let (sname, blocks_n, blocks3) = (self.mem.u32(st3)?, self.mem.u32(st3 + 4)?, self.mem.u32(st3 + 8)?);
            ensure!(blocks_n < 4096, "UC3 block count");
            let blocks2 = self.mem.alloc(16 * blocks_n as usize)?;
            for (k, w) in [sname, blocks_n, blocks2].into_iter().enumerate() {
                self.mem.write_u32(st2 + 4 * k as u32, w)?;
            }
            for j in 0..blocks_n {
                let (b3, b2) = (blocks3 + 32 * j, blocks2 + 16 * j);
                let (kind, event, counts, tracks3) = (self.mem.u32(b3)?, self.mem.u32(b3 + 4)?, self.mem.u32(b3 + 0xc)?, self.mem.u32(b3 + 0x10)?);
                let tracks_n = counts >> 16;
                ensure!(tracks_n <= 64, "UC3 track count");
                let group = if tracks_n == 0 { 0 } else {
                    let group = self.mem.alloc(8 + 12 * tracks_n as usize)?;
                    self.mem.write_u32(group, tracks_n)?;
                    self.mem.write_u32(group + 4, group + 8)?;
                    for t in 0..tracks_n {
                        let (t3, t2) = (tracks3 + 12 * t, group + 8 + 12 * t);
                        let (tname, entries_n, entries3) = (self.mem.u32(t3)?, self.mem.u32(t3 + 4)? & 0xffff, self.mem.u32(t3 + 8)?);
                        ensure!(entries_n < 4096, "UC3 track entry count");
                        let entries2 = self.mem.alloc(8 * entries_n as usize)?;
                        for e in 0..entries_n {
                            let (lambda, label) = (self.mem.u32(entries3 + 8 * e)?, self.mem.u32(entries3 + 8 * e + 4)?);
                            self.mem.write_u32(entries2 + 8 * e, label)?;
                            self.mem.write_u32(entries2 + 8 * e + 4, lambda)?;
                        }
                        for (k, w) in [tname, entries_n, entries2].into_iter().enumerate() {
                            self.mem.write_u32(t2 + 4 * k as u32, w)?;
                        }
                    }
                    group
                };
                for (k, w) in [kind, event, 0, group].into_iter().enumerate() {
                    self.mem.write_u32(b2 + 4 * k as u32, w)?;
                }
            }
        }
        Ok(s2)
    }

    /// Entries of a `map` value: `{count, [(key, value)]}` before UC3,
    /// `{count, keys, values}` in UC3.
    pub fn map_entries(&self, at: u32) -> Result<Vec<(u32, u32)>> {
        let n = self.mem.u32(at)?;
        ensure!(n < 65536, "DC map size");
        if self.uc3 && self.mem.type_of(at)? == sid("map") {
            let (keys, values) = (self.mem.u32(at + 4)?, self.mem.u32(at + 8)?);
            return (0..n).map(|i| Ok((self.mem.u32(keys + 4 * i)?, self.mem.u32(values + 4 * i)?))).collect();
        }
        let e = self.mem.u32(at + 4)?;
        // UC1 `Map` entries are `(name string, StringId, value)`.
        if self.uc1 && self.mem.type_of(at)? == sid("map") {
            return (0..n).map(|i| Ok((self.mem.u32(e + 12 * i + 4)?, self.mem.u32(e + 12 * i + 8)?))).collect();
        }
        (0..n).map(|i| Ok((self.mem.u32(e + 8 * i)?, self.mem.u32(e + 8 * i + 4)?))).collect()
    }

    pub fn module(&self, name: u32) -> Option<&Module> {
        self.modules.iter().find(|m| m.name == name)
    }

    /// Relocate and map a module, then define its top-level names. A module
    /// already loaded under `name` is kept.
    pub fn load(&mut self, name: u32, bytes: &[u8]) -> Result<&Module> {
        if let Some(i) = self.modules.iter().position(|m| m.name == name) {
            return Ok(&self.modules[i]);
        }
        ensure!(bytes.len() >= 0x18 && &bytes[..4] == b"DC00", "not a DC module");
        let be = |o: usize| -> Result<u32> { Ok(u32::from_be_bytes(bytes.get(o..o + 4).context("DC module truncated")?.try_into()?)) };
        ensure!(be(4)? == 1, "DC module version {}", be(4)?);
        let size = be(8)? as usize;
        ensure!(size <= bytes.len() && size < MODULE_WINDOW as usize, "DC module size");
        // UC1/UC2 trail a count and the offsets of the pointer words; UC3
        // trails a byte count and a bitmap, MSB first, one bit per word.
        let trailer = be(size)? as usize;
        let bitmap = size + 4 + 4 * trailer != bytes.len() && size + 4 + trailer == bytes.len();
        ensure!(bitmap || size + 4 + 4 * trailer <= bytes.len(), "DC fix-up table");
        let pointers: Vec<usize> = if bitmap {
            let bits = &bytes[size + 4..];
            (0..bits.len() * 8).filter(|i| bits[i >> 3] >> (7 - (i & 7)) & 1 != 0).map(|i| 4 * i).collect()
        } else {
            (0..trailer).map(|f| be(size + 4 + 4 * f).map(|at| at as usize)).collect::<Result<_>>()?
        };
        // Modules pack in 1 MiB steps below the package range; UC3 loads
        // over 110 modules, more than fixed 16 MiB windows could hold.
        let base = MODULE_BASE + self.next_module;
        let window = u32::try_from(size.max(1).next_multiple_of(1 << 20))?;
        ensure!(base.checked_add(window).is_some_and(|end| end <= PACKAGE_BASE), "DC module address space exhausted");
        self.next_module += window;
        let mut data = bytes[..size].to_vec();
        for at in pointers {
            ensure!(at % 4 == 0 && at + 4 <= size, "DC fix-up outside module");
            let v = u32::from_be_bytes(data[at..at + 4].try_into()?);
            // An empty array at the end of a module points at its end.
            ensure!((v as usize) <= size, "DC pointer outside module");
            data[at..at + 4].copy_from_slice(&(base + v).to_be_bytes());
        }
        self.mem.regions.push(Region { base, data });
        self.uc3 |= bitmap;
        // UC2: 0x10 points at a typed `script-file {1, count, [(name,
        // value)]}`. UC1: a `ScriptFile {1, 0, count, [(name, type, name
        // string, 0, value)]}`. UC3: the script-file is inline at 0x10 and
        // each entry also names the value's type: `[(name, type, value)]`.
        let (root, stride, typed) = if bitmap {
            (base + 0x10, 12, true)
        } else {
            let root = self.mem.u32(base + 0x10)?;
            if self.mem.u32(root.wrapping_sub(4)).ok() == Some(CLASS_SCRIPT_FILE) {
                if !self.uc1 {
                    self.uc1 = true;
                    self.mem.class_types = UC1_CLASSES.iter().map(|(class, name)| (sid(class), sid(name))).collect();
                    // Statics and literal strings carry this class tag;
                    // its class name is not recovered.
                    self.mem.class_types.insert(UC1_LITERAL_STRING, TYPE_STRING);
                }
                (root + 4, 20, true)
            } else {
                ensure!(self.mem.type_of(root)? == TYPE_SCRIPT_FILE, "DC root is not a script-file");
                (root, 8, false)
            }
        };
        let count = self.mem.u32(root + 4)?;
        ensure!(count < 65536, "DC entry count");
        let mut entries = Vec::with_capacity(count as usize);
        for i in 0..count {
            let at = root + 8 + stride * i;
            let (n, mut v) = (self.mem.u32(at)?, self.mem.u32(at + stride - 4)?);
            if typed {
                let t = self.mem.u32(at + 4)?;
                if t == TYPE_STATE_SCRIPT {
                    v = self.uc3_state_script(v)?;
                }
                self.mem.root_types.insert(v, t);
            }
            entries.push((n, v));
            self.symbols.insert(n, v);
        }
        self.modules.push(Module { name, base, len: size as u32, entries });
        Ok(self.modules.last().expect("pushed"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A one-entry module: `buddy`-style `float` value.
    fn module() -> Vec<u8> {
        let mut b = Vec::new();
        for w in [u32::from_be_bytes(*b"DC00"), 1, 0x30, 0, 0x18, TYPE_SCRIPT_FILE, 1, 1, sid("x"), 0x2c, sid("float"), 1.5f32.to_bits()] {
            b.extend_from_slice(&w.to_be_bytes());
        }
        for w in [2u32, 0x10, 0x24] {
            b.extend_from_slice(&w.to_be_bytes());
        }
        b
    }

    /// The UC3 layout of [`module`]: inline root, typed entries, bitmap.
    fn module_uc3() -> Vec<u8> {
        let mut b = Vec::new();
        for w in [u32::from_be_bytes(*b"DC00"), 1, 0x2c, 0, 1, 1, sid("x"), sid("float"), 0x28, sid("float"), 1.5f32.to_bits()] {
            b.extend_from_slice(&w.to_be_bytes());
        }
        // 11 words: only word 8 (offset 0x20) is a pointer.
        b.extend_from_slice(&2u32.to_be_bytes());
        b.extend_from_slice(&[0b0000_0000, 0b1000_0000]);
        b
    }

    #[test]
    fn uc1_bad_region_fixup_does_not_advance_heap() -> Result<()> {
        let mut dc = Dc { uc1: true, ..Default::default() };
        let mut file = [0u8; 0x2c];
        file[..4].copy_from_slice(b"DC00");
        for (offset, value) in [(4, 1), (8, 0x24), (16, 0x18), (20, sid("ScriptLambda")),
                                (0x24, 1), (0x28, 0x24)] {
            file[offset..offset + 4].copy_from_slice(&value.to_be_bytes());
        }
        assert!(dc.uc1_region_lambda(&file).is_err());
        assert!(dc.mem.regions[0].data.is_empty());
        file[0x28..].copy_from_slice(&16u32.to_be_bytes());
        let root = dc.uc1_region_lambda(&file)?;
        assert_eq!(root, HEAP_BASE + 0x18);
        assert_eq!(dc.mem.u32(HEAP_BASE + 16)?, root);
        assert_eq!(dc.mem.type_of(root)?, TYPE_SCRIPT_LAMBDA);
        Ok(())
    }

    #[test]
    fn relocates_uc3_bitmap_modules() {
        let mut dc = Dc::default();
        let m = dc.load(sid("m"), &module_uc3()).unwrap().clone();
        let v = dc.symbols[&sid("x")];
        assert_eq!(v, m.base + 0x28);
        assert_eq!(dc.mem.type_of(v).unwrap(), sid("float"));
        assert_eq!(f32::from_bits(dc.mem.u32(v).unwrap()), 1.5);
    }

    #[test]
    fn known_string_ids() {
        assert_eq!(sid("script-lambda"), 0x9ed4_99e1);
        assert_eq!(sid("go"), 0xc2c0_5f3a);
    }

    #[test]
    fn relocates_and_defines() {
        let mut dc = Dc::default();
        let m = dc.load(sid("m"), &module()).unwrap().clone();
        let v = dc.symbols[&sid("x")];
        assert_eq!(v, m.base + 0x2c);
        assert_eq!(dc.mem.f32(v).unwrap(), 1.5);
        assert_eq!(dc.mem.type_of(v).unwrap(), sid("float"));
        let h = dc.mem.alloc_str("abc").unwrap();
        assert_eq!(dc.mem.cstr(h).unwrap(), "abc");
    }
}
