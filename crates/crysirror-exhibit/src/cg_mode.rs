// SPDX-License-Identifier: MPL-2.0
//! CG mode (cmdCgMode 0x84; 2011 0x12f3a0, late 0x160500).
//!
//! The late record leads with a gallery bank (0 or 1, 748-byte blocks at
//! this+34132); the 2011 resident has one gallery. The mode field selects:
//!
//! - 0: three `@`-separated tables (sub_1009BD60/C0C0/C330). Sequences:
//!   `NUMBER.n`, then `index` and groups of five numbers (kind and four
//!   operands). Items: `index` and the sequence indices. Pages: page, item,
//!   a reserved word, the select item id, its layer, x, y and the CG ids
//!   of which one must have been seen (none: always enabled). Defined once.
//! - 1: show a page (or -1 none) as select items of a group: the item's
//!   `<thumbnail><item:04>.gyu` three-cell atlas at its position, disabled
//!   (sub_1017C310) unless unlocked; the previous page's items go first.
//! - 2: view the shown page's item with that select id (type 1,
//!   sub_1011B7B0; late adds a fade time and a cover layer).
//! - 3: remove the page's items (late also stops the voice).
//! - 4: count unlocked and all items into two registers.
//! - 5: settings; -1 loads an RNF (sub_1012CF20).
//!
//! Entry kinds (drawCgModeItem 0xfaec0): 0 a character (character, body,
//! face, background CG), 1 a CG (id, effect (0: 9), time, parameter), 4 a
//! video (id, a CG or fill drawn first, colour); an item whose first entry
//! is a video plays it without the viewer.
use crate::{native_numbers::integer2011, registers::Expression};
use anyhow::{Context, Result, bail, ensure};
use crysirror_core::service::{InputFrame, buttons};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Entry {
    pub kind: i32,
    pub args: [i32; 4],
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Item {
    pub sequences: Vec<usize>,
    pub layer: i32,
    pub id: i32,
    pub pos: [i32; 2],
    pub required: Vec<i32>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Config {
    /// 0 ring, 1 button (this[176] & 15).
    pub kind: i32,
    pub thumbnail: String,
    pub lid_start: i32,
    pub lid_cover: i32,
    pub effect_ms: i32,
}

impl Default for Config {
    /// sub_100BD680.
    fn default() -> Self {
        Self { kind: 0, thumbnail: "res/g/sy/tn/".into(), lid_start: 600, lid_cover: 1, effect_ms: 300 }
    }
}

impl Config {
    /// sub_1012CF20 over the RNF text: `key = value ; comment` lines.
    pub fn parse(text: &[u8]) -> Self {
        let mut c = Self::default();
        for line in text.split(|b| *b == b'\n') {
            let line = line.split(|b| *b == b';').next().unwrap_or_default();
            let Some(eq) = line.iter().position(|b| *b == b'=') else { continue };
            let (key, value) = (line[..eq].trim_ascii(), line[eq + 1..].trim_ascii());
            let n = integer2011(value);
            match key {
                b"type" => c.kind = n & 15,
                b"thumbnail" => c.thumbnail = String::from_utf8_lossy(value).replace('\\', "/"),
                b"lid.start" => c.lid_start = n,
                b"lid.cover" => c.lid_cover = n,
                b"define.effect.time" => c.effect_ms = n,
                _ => {}
            }
        }
        c
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Gallery {
    pub sequences: Vec<Vec<Entry>>,
    pub items: Vec<Item>,
    pub pages: Vec<Vec<usize>>,
    pub config: Config,
    /// The shown page and its select group (this[22], this[21]).
    pub shown: Option<(usize, u8)>,
}

/// One table: its declared count and the numbered rows (fields after the
/// index, tab separated).
fn table(raw: &[u8]) -> (usize, Vec<(usize, Vec<&[u8]>)>) {
    let mut count = 0;
    let mut rows = Vec::new();
    for line in raw.split(|b| *b == b'@' || *b == b'\n').map(<[u8]>::trim_ascii) {
        match line.first() {
            Some(b'N' | b'n') => {
                let digits = line.iter().position(|b| *b == b'.').map_or(line, |d| &line[d + 1..]);
                count = integer2011(digits).max(0) as usize;
            }
            Some(b'0'..=b'9') => {
                let mut f = line.split(|b| *b == b'\t').map(<[u8]>::trim_ascii);
                let index = integer2011(f.next().unwrap_or_default());
                if index >= 0 && (index as usize) < count {
                    rows.push((index as usize, f.filter(|v| !v.is_empty()).collect()));
                }
            }
            _ => {}
        }
    }
    (count, rows)
}

impl Gallery {
    /// Mode 0; the native keeps an existing definition.
    pub fn define(&mut self, tables: [&[u8]; 3]) -> Result<()> {
        if !self.sequences.is_empty() && !self.items.is_empty() && !self.pages.is_empty() {
            return Ok(());
        }
        let (count, rows) = table(tables[0]);
        self.sequences = vec![Vec::new(); count];
        for (i, f) in rows {
            self.sequences[i] = f
                .chunks_exact(5)
                .map(|e| Entry { kind: integer2011(e[0]), args: std::array::from_fn(|k| integer2011(e[k + 1])) })
                .collect();
        }
        let (count, rows) = table(tables[1]);
        self.items = vec![Item { layer: -1, id: -1, ..Item::default() }; count];
        for (i, f) in rows {
            self.items[i].sequences = f
                .iter()
                .map(|v| integer2011(v))
                .filter(|s| *s >= 0 && (*s as usize) < self.sequences.len())
                .map(|s| s as usize)
                .collect();
        }
        let (count, rows) = table(tables[2]);
        self.pages = vec![Vec::new(); count];
        for (page, f) in rows {
            ensure!(f.len() >= 6, "short ExHibit CG mode page row");
            let n = |i: usize| integer2011(f[i]);
            let index = n(0);
            if index < 0 || index as usize >= self.items.len() {
                continue;
            }
            let item = &mut self.items[index as usize];
            item.id = n(2);
            item.layer = n(3);
            item.pos = [n(4), n(5)];
            item.required = f[6..].iter().map(|v| integer2011(v)).collect();
            self.pages[page].push(index as usize);
        }
        Ok(())
    }

    /// sub_100EDEF0 / late sub_101C8030.
    pub fn unlocked(&self, item: usize, seen: impl Fn(i32) -> Result<bool>) -> Result<bool> {
        let Some(item) = self.items.get(item) else { return Ok(false) };
        if item.required.is_empty() {
            return Ok(true);
        }
        for id in &item.required {
            if *id >= 0 && seen(*id)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    pub fn thumbnail(&self, item: usize) -> String {
        format!("{}{item:04}.gyu", self.config.thumbnail)
    }

    /// The shown page's item with select id `id` (sub_1009A350).
    pub fn item_for(&self, id: i32) -> Option<usize> {
        let (page, _) = self.shown?;
        self.pages.get(page)?.iter().copied().find(|i| self.items[*i].id == id)
    }
}

#[derive(Debug, PartialEq)]
pub(super) enum Command {
    Define { bank: usize, tables: [Vec<u8>; 3] },
    /// Show `page` (an expression) on select group `group`; -1 hides.
    Page { bank: usize, group: u8, page: Expression },
    View { bank: usize, item: Expression, ms: Option<i32>, cover: Option<i32> },
    Close { bank: usize, stop_voice: bool },
    Count { bank: usize, unlocked: i32, total: i32 },
    Load { bank: usize, path: String },
}

impl Command {
    pub fn parse(raw: &[u8], late: bool) -> Result<Self> {
        let (bank, raw) = if late {
            let comma = raw.iter().position(|b| *b == b',').context("short ExHibit CG mode record")?;
            (integer2011(&raw[..comma]), &raw[comma + 1..])
        } else {
            (0, raw)
        };
        ensure!((0..=1).contains(&bank), "unsupported ExHibit CG mode bank {bank}");
        let bank = bank as usize;
        let f: Vec<&[u8]> = raw.splitn(4, |b| *b == b',').collect();
        let n = |i: usize| f.get(i).map_or(0, |v| integer2011(v.trim_ascii()));
        Ok(match n(0) {
            0 => {
                ensure!(f.len() == 4, "short ExHibit CG mode table record");
                Self::Define { bank, tables: [f[1].to_vec(), f[2].to_vec(), f[3].to_vec()] }
            }
            1 => {
                let group = n(1);
                ensure!((0..=7).contains(&group), "unsupported ExHibit CG mode select group {group}");
                let page = f.get(2).copied().unwrap_or_default().trim_ascii();
                Self::Page { bank, group: group as u8, page: Expression::parse(page)? }
            }
            2 => {
                let item = Expression::parse(f.get(1).copied().unwrap_or_default().trim_ascii())?;
                let given = f.get(2).is_some_and(|v| !v.trim_ascii().is_empty());
                let (ms, cover) = if late && given { (Some(n(2)), Some(n(3))) } else { (None, None) };
                Self::View { bank, item, ms, cover }
            }
            3 => Self::Close { bank, stop_voice: late },
            4 => Self::Count { bank, unlocked: n(1), total: n(2) },
            5 => {
                ensure!(n(1) == -1, "unsupported ExHibit CG mode setting {}", n(1));
                let path = std::str::from_utf8(f.get(2).copied().unwrap_or_default())?.trim().replace('\\', "/");
                Self::Load { bank, path }
            }
            m => bail!("unsupported ExHibit CG mode {m}"),
        })
    }
}

/// An inline 2011 record (op, format nibble byte, words, strings).
pub(super) type Record = (u16, u8, Vec<i32>, Vec<Vec<u8>>);

#[derive(Debug, PartialEq)]
pub(super) enum Step {
    Run(Vec<Record>),
    Pending,
    Finished,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Event {
    Next,
    Previous,
    Exit,
}

/// The viewer's input: forward (left button, Enter, Space, right/down
/// arrows, wheel down), back (left/up arrows, wheel up), exit (right
/// button, Escape).
fn event(input: InputFrame) -> Option<Event> {
    let p = input.buttons_pressed;
    if p & (buttons::MOUSE_RIGHT | buttons::ESCAPE) != 0 {
        Some(Event::Exit)
    } else if p & (buttons::LEFT | buttons::UP | buttons::WHEEL_UP) != 0 {
        Some(Event::Previous)
    } else if p & (buttons::MOUSE_LEFT | buttons::ENTER | buttons::SPACE | buttons::RIGHT | buttons::DOWN | buttons::WHEEL_DOWN) != 0 {
        Some(Event::Next)
    } else {
        None
    }
}

const KEEP: i32 = -12345;

pub(super) struct Viewer {
    pub pc: usize,
    entries: Vec<Entry>,
    at: usize,
    drawn: bool,
    since: u64,
    ms: i32,
    character: Option<i32>,
    closing: bool,
}

impl Viewer {
    pub fn new(pc: usize, gallery: &Gallery, item: usize, ms: Option<i32>) -> Self {
        let entries = gallery.items.get(item).map_or_else(Vec::new, |i| {
            i.sequences.iter().flat_map(|s| gallery.sequences[*s].iter().copied()).collect()
        });
        Self { pc, entries, at: 0, drawn: false, since: 0, ms: ms.unwrap_or(gallery.config.effect_ms), character: None, closing: false }
    }

    fn records(&mut self, entry: Entry) -> Result<Vec<Record>> {
        let [a, b, c, d] = entry.args;
        let draw = |id: i32, effect: i32, param: i32, ms: i32| -> Record {
            (0x4a, 0, vec![id, effect, param, ms, 0, 0, 0, 0, 0, 0, 0, -1, -1, 0, 0, 0], Vec::new())
        };
        let mut r = Vec::new();
        match entry.kind {
            0 => {
                if d >= 0 {
                    r.push(draw(d, 9, 3, self.ms));
                }
                if let Some(prev) = self.character.filter(|p| *p != a) {
                    r.push((0x26, 0x21, vec![], vec![format!("{prev},9,0,-1,-1,0,*").into_bytes()]));
                    self.character = None;
                }
                if a >= 0 {
                    let effect = if self.ms > 0 { 9 } else { 1 };
                    r.push((0x25, 0x20, vec![a, b, c, KEEP, effect, -1, 8, -1, KEEP, KEEP, KEEP], vec![]));
                    self.character = Some(a);
                }
            }
            1 => {
                if let Some(prev) = self.character.take() {
                    r.push((0x26, 0x21, vec![], vec![format!("{prev},9,0,-1,-1,0,*").into_bytes()]));
                }
                r.push(draw(a, if b == 0 { 9 } else { b }, d, c));
            }
            4 => {
                // Video a over a draw of b (a CG or a 0x80RRGGBB fill) with
                // colour c (a grey level up to 255).
                if b != -1 {
                    r.push(draw(b, 9, 0, 500));
                }
                let colour = if (0..=255).contains(&c) { (0x01_0101 * c) | i32::MIN } else { c };
                r.push((0x70, 0x11, vec![], vec![format!("{a},{colour},1600,-1,0,0,0,0,-2,").into_bytes()]));
            }
            k => bail!("unsupported ExHibit CG mode entry kind {k}"),
        }
        Ok(r)
    }

    /// One pass; `now` in ms.
    pub fn step(&mut self, now: u64, input: InputFrame) -> Result<Step> {
        if self.closing {
            return Ok(Step::Finished);
        }
        if !self.drawn {
            let Some(entry) = self.entries.get(self.at).copied() else { return self.close() };
            self.drawn = true;
            self.since = now;
            // A leading video plays without the viewer.
            if self.at == 0 && entry.kind == 4 {
                self.at = self.entries.len();
                self.closing = true;
            }
            return Ok(Step::Run(self.records(entry)?));
        }
        if now < self.since + 300 {
            return Ok(Step::Pending);
        }
        match event(input) {
            None => Ok(Step::Pending),
            Some(Event::Exit) => self.close(),
            Some(Event::Next) => {
                self.at += 1;
                self.drawn = false;
                self.step(now, InputFrame::default())
            }
            Some(Event::Previous) => {
                if self.at > 0 {
                    self.at -= 1;
                    self.drawn = false;
                    return self.step(now, InputFrame::default());
                }
                Ok(Step::Pending)
            }
        }
    }

    fn close(&mut self) -> Result<Step> {
        self.closing = true;
        Ok(match self.character.take() {
            Some(cid) => Step::Run(vec![(0x26, 0x21, vec![], vec![format!("{cid},9,0,-1,-1,0,*").into_bytes()])]),
            None => Step::Finished,
        })
    }
}

impl crate::Vm {
    /// Execute a cmdCgMode record; Some(yield) suspends the VM.
    pub(super) fn cg_mode(
        &mut self,
        h: &mut dyn crysirror_core::service::HostServices,
        pc: usize,
        now: u64,
        command: Command,
    ) -> Result<Option<crate::VmYield>> {
        use crate::{Action, VmYield, registers::{Bank, Value}};
        let late = self.script.as_ref().and_then(|s| s.resident).is_some_and(|r| r.late());
        match command {
            Command::Define { bank, tables } => {
                self.cg_galleries[bank].define([&tables[0], &tables[1], &tables[2]])?;
            }
            Command::Load { bank, path } => {
                let storage = h.storage(self.client)?;
                let path = crysirror_core::path::VfsPath::new(crysirror_core::path::Mount::Asset, &path)?;
                self.pending_cg_config = Some((bank, self.worker.spawn(move |cancel| {
                    cancel.check()?;
                    // A missing file restores the defaults (sub_100BD680).
                    if !storage.exists(&path) {
                        return Ok(Config::default());
                    }
                    let reader = storage.open_read(&path)?;
                    Ok(Config::parse(&crysirror_resource::read_all(reader.as_ref(), 0x10000)?))
                })?));
                return Ok(Some(VmYield::BudgetExhausted));
            }
            Command::Count { bank, unlocked, total } => {
                let g = &self.cg_galleries[bank];
                let mut open = 0;
                for i in 0..g.items.len() {
                    if g.unlocked(i, |id| Ok(self.registers.read(Value::Seen(Bank::Cg, id))? > 0))? {
                        open += 1;
                    }
                }
                if unlocked > 0 {
                    self.registers.set_normal(unlocked, open)?;
                }
                if total > 0 {
                    self.registers.set_normal(total, g.items.len() as i32)?;
                }
            }
            Command::Page { bank, group, page } => {
                if !late && self.panels.pending() {
                    // Erasing composes over the parent's last published pixels.
                    let script = self.script.as_mut().context("missing ExHibit CG mode script")?;
                    script.pc = pc;
                    script.remaining += 1;
                    return Ok(Some(VmYield::BudgetExhausted));
                }
                let page = page.eval(&self.registers)?;
                self.cg_hide_page(h, bank, late)?;
                let g = &self.cg_galleries[bank];
                let Some(items) = usize::try_from(page).ok().and_then(|p| g.pages.get(p)) else { return Ok(None) };
                let mut layout = Vec::new();
                for &i in items {
                    let item = &g.items[i];
                    let open = g.unlocked(i, |id| Ok(self.registers.read(Value::Seen(Bank::Cg, id))? > 0))?;
                    let atlas = g.thumbnail(i);
                    if late {
                        layout.push((item.layer, item.id, item.pos, atlas, open));
                    } else {
                        let raw = format!("{group},1,{},{},{},{},1,{},-2,1,0,-1,-1,-1,-1,0,0,0,0,0,0,0,0,0,0,0",
                            item.layer, item.id, item.pos[0], item.pos[1], atlas.replace('/', "\\"));
                        let (_, button) = crate::select_items::Button::parse_2011(raw.as_bytes())?;
                        self.queued_actions.push_back(Action::SelectItem(button));
                        if !open {
                            let slot = crate::view_definitions::layer2011(item.layer)?;
                            self.queued_actions.push_back(Action::DisableButton(slot, item.id));
                        }
                    }
                }
                if late {
                    for (lid, id, pos, atlas, open) in layout {
                        let item = crate::script_view::Item {
                            id: u8::try_from(id).context("unsupported ExHibit CG mode item id")?,
                            origin: pos,
                            atlas,
                            cells: 3,
                            visible: crate::branch::Condition::for_abi(b"true", 3)?,
                            disabled: crate::branch::Condition::for_abi(if open { b"false" } else { b"true" }, 3)?,
                            action: (51, [0; 4], None),
                            enter: None,
                            decide: None,
                        };
                        let layout = crate::script_view::Layout {
                            layers: vec![crate::script_view::Layer {
                                lid, slot: None, background: crate::script_view::Background::None,
                                origin: [0, 0], level: None, items: vec![item],
                            }],
                            unsupported: Vec::new(),
                        };
                        self.script_views.apply(h, self.client, &mut self.panels, &self.registers, true, &self.v3_dialogs,
                            crate::script_view::Command::Attach { group, layout })?;
                    }
                }
                self.cg_galleries[bank].shown = Some((page as usize, group));
            }
            Command::Close { bank, stop_voice } => {
                if stop_voice {
                    self.queued_actions.push_back(Action::MidoriSeVoiceStop(0));
                }
                self.cg_hide_page(h, bank, late)?;
            }
            Command::View { bank, item, ms, cover: _ } => {
                if self.cg_view.as_ref().is_none_or(|v| v.pc != pc) {
                    let id = item.eval(&self.registers)?;
                    let g = &self.cg_galleries[bank];
                    let Some(index) = g.item_for(id) else { return Ok(None) };
                    self.cg_view = Some(Viewer::new(pc, g, index, ms));
                    self.pending_input = crysirror_core::service::InputFrame::default();
                }
                let input = std::mem::take(&mut self.pending_input);
                let step = self.cg_view.as_mut().expect("CG mode viewer").step(now, input)?;
                if step == Step::Finished {
                    self.cg_view = None;
                    return Ok(None);
                }
                let resident = self.script.as_ref().and_then(|s| s.resident);
                let script = self.script.as_mut().context("missing ExHibit CG mode script")?;
                script.pc = pc;
                script.remaining += 1;
                return Ok(Some(match step {
                    Step::Run(records) => {
                        let inline = crate::inline_script_flags(3, resident, &records)?;
                        let parent = self.script.replace(inline).context("missing ExHibit script")?;
                        self.inline_parent = Some(parent);
                        VmYield::BudgetExhausted
                    }
                    _ => VmYield::WaitUntil(now.saturating_add(16)),
                }));
            }
        }
        Ok(None)
    }

    /// Mode 1 with page -1: the shown page's items leave their group.
    fn cg_hide_page(&mut self, h: &mut dyn crysirror_core::service::HostServices, bank: usize, late: bool) -> Result<()> {
        let g = &self.cg_galleries[bank];
        let Some((page, group)) = g.shown else { return Ok(()) };
        let items: Vec<(i32, i32)> = g.pages.get(page).map_or_else(Vec::new, |p| p.iter().map(|i| (g.items[*i].layer, g.items[*i].id)).collect());
        let mut layers = std::collections::BTreeMap::<i32, Vec<i32>>::new();
        for (lid, id) in items {
            layers.entry(lid).or_default().push(id);
        }
        for (lid, ids) in layers {
            if late {
                let slot = u8::try_from(crate::view_definitions::layer_late(lid)?)?;
                self.script_views.remove_group_items(h, self.client, group, slot, &ids)?;
            } else {
                // One erase per parent: each composes over the published image.
                let slot = crate::view_definitions::layer2011(lid)?;
                let (first, last) = (ids.iter().min().copied().unwrap_or(0), ids.iter().max().copied().unwrap_or(0));
                self.panels.erase_items(h, self.client, i32::from(group), Some(slot), first, last)?;
            }
        }
        self.cg_galleries[bank].shown = None;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TABLES: [&[u8]; 3] = [
        b"NUMBER.4@0\t1\t1300\t9\t300\t0\t1\t1301\t0\t300\t0@1\t0\t4\t1\t0\t316@2\t4\t1298\t0x80FFFFFF\t0\t0@3\t1\t7\t9\t0\t0",
        b"NUMBER.3@0000\t0\t3@0001\t1@0002\t2",
        b"NUMBER.2@0\t0\t0\t30\t610\t17\t41\t300\t301@0\t1\t0\t31\t610\t207\t41@1\t2\t0\t30\t610\t17\t41\t999",
    ];

    #[test]
    fn tables_pages_and_unlocks_follow_the_native_rows() -> Result<()> {
        let mut g = Gallery::default();
        g.define(TABLES)?;
        assert_eq!(g.sequences[0], vec![Entry { kind: 1, args: [1300, 9, 300, 0] }, Entry { kind: 1, args: [1301, 0, 300, 0] }]);
        assert_eq!(g.sequences[2][0].args[1], 0x80FF_FFFFu32 as i32);
        assert_eq!(g.items[0].sequences, [0, 3]);
        assert_eq!(g.pages, [vec![0, 1], vec![2]]);
        assert_eq!((g.items[0].id, g.items[0].layer, g.items[0].pos), (30, 610, [17, 41]));
        assert!(g.unlocked(1, |_| Ok(false))?);
        assert!(!g.unlocked(0, |id| Ok(id == 302))?);
        assert!(g.unlocked(0, |id| Ok(id == 301))?);
        assert_eq!(g.thumbnail(2), "res/g/sy/tn/0002.gyu");
        g.shown = Some((0, 0));
        assert_eq!(g.item_for(31), Some(1));
        // A second definition keeps the first.
        g.define([b"NUMBER.1@0", b"NUMBER.1@0", b"NUMBER.1@0"])?;
        assert_eq!(g.sequences.len(), 4);
        Ok(())
    }

    #[test]
    fn records_split_the_bank_mode_and_settings() -> Result<()> {
        assert!(matches!(Command::parse(b"1,0,R1287,0", false)?, Command::Page { bank: 0, group: 0, .. }));
        assert!(matches!(Command::parse(b"0,2,R1300,300,700", true)?, Command::View { bank: 0, ms: Some(300), cover: Some(700), .. }));
        assert!(matches!(Command::parse(b"2,R1300,0,0", false)?, Command::View { ms: None, .. }));
        assert_eq!(Command::parse(b"0,4,10,11", true)?, Command::Count { bank: 0, unlocked: 10, total: 11 });
        assert_eq!(Command::parse(b"1,5,-1,res\\c\\cgmode.type1.rnf,0", true)?, Command::Load { bank: 1, path: "res/c/cgmode.type1.rnf".into() });
        assert!(Command::parse(b"5,2,x", false).is_err());
        let c = Config::parse(b"type=1\t; 0:ring\r\nlid.start=653\r\nthumbnail=res\\g\\sy\\tn\\1\\\r\ndefine.effect.time\t= 200\t; fade\r\n");
        assert_eq!((c.kind, c.lid_start, c.thumbnail.as_str(), c.effect_ms), (1, 653, "res/g/sy/tn/1/", 200));
        Ok(())
    }

    #[test]
    fn viewer_walks_sequences_and_leaves_the_character() -> Result<()> {
        let mut g = Gallery::default();
        g.define(TABLES)?;
        g.items[0].sequences = vec![0, 1];
        let mut v = Viewer::new(9, &g, 0, None);
        let none = InputFrame::default();
        let click = InputFrame { buttons_pressed: buttons::MOUSE_LEFT, ..none };
        let Step::Run(r) = v.step(0, none)? else { panic!() };
        assert_eq!(r[0].2[..4], [1300, 9, 0, 300]);
        assert_eq!(v.step(100, click)?, Step::Pending);
        let Step::Run(r) = v.step(400, click)? else { panic!() };
        assert_eq!(r[0].2[..4], [1301, 9, 0, 300]);
        let Step::Run(r) = v.step(800, click)? else { panic!() };
        assert_eq!(r.iter().map(|r| r.0).collect::<Vec<_>>(), [0x4a, 0x25]);
        let Step::Run(r) = v.step(1200, InputFrame { buttons_pressed: buttons::ESCAPE, ..none })? else { panic!() };
        assert_eq!(r[0].3[0], b"4,9,0,-1,-1,0,*");
        assert_eq!(v.step(1300, none)?, Step::Finished);
        // A leading video plays once.
        let mut v = Viewer::new(9, &g, 2, None);
        let Step::Run(r) = v.step(0, none)? else { panic!() };
        assert_eq!(r.iter().map(|r| r.0).collect::<Vec<_>>(), [0x4a, 0x70]);
        assert_eq!(r[0].2[0], 0x80FF_FFFFu32 as i32);
        assert_eq!(r[1].3[0], format!("1298,{},1600,-1,0,0,0,0,-2,", i32::MIN).into_bytes());
        assert_eq!(v.step(10, none)?, Step::Finished);
        Ok(())
    }
}
