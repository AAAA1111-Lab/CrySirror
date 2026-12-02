// SPDX-License-Identifier: MPL-2.0
//! Action-table entries of the 2011 and late system screens (replay,
//! library and the scene stack), decoded from cmdAction's seven fields:
//! id, result, four arguments and the final text.
//!
//! - 151 save/load permission (both residents; RetouchSystem+0x110c).
//! - 164/166 cancel auto/skip (UxLocalCtrl::cnAuto/cnSkip, 0xb8a70/0xb8ac0).
//! - 195 stopVoice(-1) (late 0x135a50).
//! - 255 tmExitDelayFade(channel) and a zero level on a layer (0x138720).
//! - 263 zero levels on native layer groups, bit 0x10000 clears the
//!   characters (0x1395e0 → sub_100D4020).
//! - 265 the replay gallery (2011 0x12bfd0, late 0x139870).
//! - 345 the layer stack: clear, push, pop (2011 0x11b700).
use crate::{Action, native_numbers::integer2011, registers::Expression};
use anyhow::{Context, Result, bail, ensure};

/// One `tnNNNN = page, id, x, y, thumbnail, index[.v1.v2.v3], scenario`
/// entry of the replay RNF (sub_101255A0, late sub_1019ACF0).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ReplayEntry {
    pub page: i32,
    pub id: i32,
    pub pos: [i32; 2],
    pub thumbnail: String,
    /// The scene index and up to three further values (late).
    pub values: [i32; 4],
    pub scenario: Vec<u8>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Replay {
    pub lid: i32,
    /// Mode 2 disables entries whose scene is unseen.
    pub mode: i32,
    pub entries: Vec<ReplayEntry>,
    /// The shown page and its select group.
    pub shown: Option<(i32, u8)>,
}

impl Replay {
    pub fn parse(text: &[u8], mode: i32) -> Self {
        let mut keys = std::collections::BTreeMap::new();
        for line in text.split(|b| *b == b'\n') {
            let line = line.split(|b| *b == b';').next().unwrap_or_default();
            let Some(eq) = line.iter().position(|b| *b == b'=') else { continue };
            keys.insert(line[..eq].trim_ascii().to_ascii_lowercase(), line[eq + 1..].trim_ascii().to_vec());
        }
        let n = |k: &[u8], d: i32| keys.get(k).map_or(d, |v| integer2011(v));
        let mut replay = Self { lid: n(b"lid", -1), mode, entries: Vec::new(), shown: None };
        for i in 0..n(b"num_index", 0).max(0) {
            let Some(raw) = keys.get(format!("tn{i:04}").as_bytes()) else { continue };
            let f: Vec<&[u8]> = raw.splitn(8, |b| *b == b',').map(<[u8]>::trim_ascii).collect();
            if f.len() < 7 {
                continue;
            }
            let mut values = [0; 4];
            for (slot, v) in values.iter_mut().zip(f[5].split(|b| *b == b'.')) {
                *slot = integer2011(v.trim_ascii());
            }
            replay.entries.push(ReplayEntry {
                page: integer2011(f[0]),
                id: integer2011(f[1]),
                pos: [integer2011(f[2]), integer2011(f[3])],
                thumbnail: String::from_utf8_lossy(f[4]).replace('\\', "/"),
                values,
                scenario: f[6].to_vec(),
            });
        }
        replay
    }

    pub fn page(&self, page: i32) -> impl Iterator<Item = &ReplayEntry> {
        self.entries.iter().filter(move |e| e.page == page)
    }

    /// sub_10117210 / late sub_101BF930: page -1 is the shown page.
    pub fn resolve(&self, page: i32, id: i32, value: i32) -> Option<(i32, &[u8])> {
        let page = if page == -1 { self.shown?.0 } else { page };
        let e = self.page(page).find(|e| e.id == id)?;
        let v = if (0..=3).contains(&value) { e.values[value as usize] } else { 0 };
        Some((v, &e.scenario))
    }
}

#[derive(Debug, PartialEq)]
pub(super) enum ReplayCommand {
    Load { path: String, mode: i32 },
    /// Show `page` (-1 hides) on select group `group`.
    Page { group: u8, page: Expression },
    Resolve { treg: i32, reg: i32, page: Expression, id: Expression, value: Expression },
    Reset,
}

#[derive(Debug, PartialEq)]
pub(super) enum LayerStack {
    Clear,
    /// Lid ranges "a-b;c" (2011 pushLayers without positions).
    Push(Vec<i32>),
    /// Restore over `ms` on move/fade channels (-1: at once).
    Pop { ms: i32, move_channel: i32, fade_channel: i32 },
}

#[derive(Debug, PartialEq)]
pub(super) enum Command {
    ExitDelayFade { channel: i32, layer: i32 },
    /// Bits 0..4, 8, 9, 11 hide the layer groups 300, 330, 340, 350, 360,
    /// 600, 650 and 800; 0x10000 clears every character with effect 9.
    HideGroups(u32),
    Replay(ReplayCommand),
    LayerStack(LayerStack),
}

/// The lid ranges of sub_100D4020's layer groups.
pub(super) const GROUPS: [(u32, std::ops::RangeInclusive<i32>); 8] = [
    (1, 300..=326),
    (2, 330..=337),
    (4, 340..=347),
    (8, 350..=357),
    (0x10, 360..=399),
    (0x100, 600..=648),
    (0x200, 650..=698),
    (0x800, 800..=809),
];

fn lid_list(raw: &[u8]) -> Result<Vec<i32>> {
    let mut out = Vec::new();
    for part in raw.split(|b| *b == b';').map(<[u8]>::trim_ascii).filter(|p| !p.is_empty()) {
        let ends: Vec<i32> = part.split(|b| *b == b'-').map(|v| integer2011(v.trim_ascii())).collect();
        match ends[..] {
            [one] => out.push(one),
            [a, b] if a <= b && b - a < 256 => out.extend(a..=b),
            _ => bail!("unsupported ExHibit layer list {:?}", String::from_utf8_lossy(part)),
        }
    }
    Ok(out)
}

/// Decode action `id`; None leaves it to the resident's table.
pub(super) fn decode(id: i32, raw: &[u8], late: bool) -> Result<Option<Action>> {
    if !matches!(id, 151 | 164 | 166 | 195 | 255 | 263 | 265 | 345 | 350) || (late && matches!(id, 345 | 350)) {
        return Ok(None);
    }
    let f: Vec<&[u8]> = raw.splitn(7, |b| *b == b',').collect();
    ensure!(f.len() == 7, "short ExHibit action {id} record");
    let n = |i: usize| integer2011(f[i].trim_ascii());
    let text = f[6];
    Ok(Some(match id {
        151 => Action::NativeSaveGuard(n(2), n(3)),
        164 => Action::CancelAuto,
        166 => Action::CancelSkip,
        195 => Action::MidoriSeVoiceStop(0),
        255 => Action::ScreenAction(Command::ExitDelayFade { channel: n(2), layer: n(3) }),
        263 => {
            if n(2) != 0 {
                return Ok(Some(Action::NativeMethodReturn));
            }
            Action::ScreenAction(Command::HideGroups(n(3) as u32))
        }
        265 => Action::ScreenAction(Command::Replay(match n(3) {
            0 => {
                let path = std::str::from_utf8(text).context("ExHibit replay path")?.trim().replace('\\', "/");
                ReplayCommand::Load { path, mode: n(4) }
            }
            1 => {
                // Field 5 names a layer that receives each entry's eighth
                // field as text; no authored entry has one.
                ensure!((0..=7).contains(&n(4)), "unsupported ExHibit replay select group {}", n(4));
                ReplayCommand::Page { group: n(4) as u8, page: Expression::parse(text.trim_ascii())? }
            }
            2 => {
                let parts: Vec<&[u8]> = text.splitn(3, |b| *b == b',').map(<[u8]>::trim_ascii).collect();
                ensure!(parts.len() >= 2 && (late || parts.len() == 2), "short ExHibit replay lookup");
                ReplayCommand::Resolve {
                    treg: n(4),
                    reg: n(5),
                    page: Expression::parse(parts[0])?,
                    id: Expression::parse(parts[1])?,
                    value: Expression::parse(parts.get(2).copied().unwrap_or(b"0"))?,
                }
            }
            9 => ReplayCommand::Reset,
            m => bail!("unsupported ExHibit replay mode {m}"),
        })),
        // action350 (2011 0x105ee0): -1 runs the built-in screens; other
        // first arguments drive the extension DLL, which is absent.
        350 if !late && n(2) == -1 => Action::MidoriChart(n(3), n(4)),
        350 if !late => Action::NativeMethodReturn,
        345 if !late => Action::ScreenAction(Command::LayerStack(match n(2) {
            0 => LayerStack::Clear,
            1 => LayerStack::Push(lid_list(text)?),
            2 => LayerStack::Pop { ms: n(3), move_channel: n(4), fade_channel: n(5) },
            m => bail!("unsupported ExHibit layer stack mode {m}"),
        })),
        _ => return Ok(None),
    }))
}

impl crate::Vm {
    fn screen_slot(&self, lid: i32) -> Result<u8> {
        let late = self.script.as_ref().and_then(|s| s.resident).is_some_and(|r| r.late());
        let alias = if late { crate::view_definitions::layer_late(lid)? } else { crate::view_definitions::layer2011(lid)? };
        u8::try_from(alias).context("unsupported ExHibit screen layer")
    }

    /// Execute a system-screen action; Some(yield) suspends the VM.
    pub(super) fn screen_action(
        &mut self,
        h: &mut dyn crysirror_core::service::HostServices,
        pc: usize,
        command: Command,
    ) -> Result<Option<crate::VmYield>> {
        use crate::{VmYield, panel_animation::Kind};
        let late = self.script.as_ref().and_then(|s| s.resident).is_some_and(|r| r.late());
        let now = h.now_ms();
        match command {
            Command::ExitDelayFade { channel, layer } => {
                self.animations.leave(Kind::Fade, channel, false);
                if layer >= 0 {
                    let slot = self.screen_slot(layer)?;
                    if self.panels.is_bound(slot) {
                        self.panels.set_values(h, self.client, slot, Kind::Fade, [0, 0])?;
                    }
                }
            }
            Command::HideGroups(bits) => {
                for (bit, lids) in GROUPS {
                    if bits & bit == 0 {
                        continue;
                    }
                    for lid in lids {
                        let Ok(slot) = self.screen_slot(lid) else { continue };
                        if self.panels.is_bound(slot) {
                            self.panels.set_values(h, self.client, slot, Kind::Fade, [0, 0])?;
                        }
                    }
                }
                if bits & 0x1_0000 != 0 {
                    self.portraits.clear_all(h, self.client, &mut self.panels)?;
                }
            }
            Command::LayerStack(LayerStack::Clear) => self.layer_stack.clear(),
            Command::LayerStack(LayerStack::Push(lids)) => {
                for lid in lids {
                    let slot = self.screen_slot(lid)?;
                    if self.panels.is_bound(slot) {
                        let origin = self.panels.values(slot, Kind::Move)?;
                        let [level, _] = self.panels.values(slot, Kind::Fade)?;
                        self.layer_stack.push((slot, origin, level));
                    }
                }
            }
            Command::LayerStack(LayerStack::Pop { ms, move_channel, fade_channel }) => {
                let stack = std::mem::take(&mut self.layer_stack);
                let animate = ms > 0 && move_channel >= 0 && fade_channel >= 0 && !self.controls.skip;
                let (mut moves, mut fades) = (Vec::new(), Vec::new());
                for (slot, origin, level) in stack {
                    if !self.panels.is_bound(slot) {
                        continue;
                    }
                    if animate {
                        if self.panels.values(slot, Kind::Move)? != origin {
                            moves.push((slot, origin));
                        }
                        if self.panels.values(slot, Kind::Fade)?[0] != level {
                            fades.push((slot, [level, 0]));
                        }
                    } else {
                        self.panels.set_values(h, self.client, slot, Kind::Move, origin)?;
                        self.panels.set_values(h, self.client, slot, Kind::Fade, [level, 0])?;
                    }
                }
                use crate::panel_animation::Spec;
                if !moves.is_empty() {
                    self.animations.begin(Spec::many(Kind::Move, move_channel, moves, ms as u32, 0), &self.panels, now, false)?;
                }
                if !fades.is_empty() {
                    self.animations.begin(Spec::many(Kind::Fade, fade_channel, fades, ms as u32, 0), &self.panels, now, false)?;
                }
            }
            Command::Replay(ReplayCommand::Load { path, mode }) => {
                let storage = h.storage(self.client)?;
                let path = crysirror_core::path::VfsPath::new(crysirror_core::path::Mount::Asset, &path)?;
                self.pending_replay = Some(self.worker.spawn(move |cancel| {
                    cancel.check()?;
                    if !storage.exists(&path) {
                        return Ok(None);
                    }
                    let reader = storage.open_read(&path)?;
                    Ok(Some(Replay::parse(&crysirror_resource::read_all(reader.as_ref(), 0x10000)?, mode)))
                })?);
                return Ok(Some(VmYield::BudgetExhausted));
            }
            Command::Replay(ReplayCommand::Reset) => {
                self.replay_hide(h, late)?;
                self.replay = Replay::default();
            }
            Command::Replay(ReplayCommand::Resolve { treg, reg, page, id, value }) => {
                let (page, id, value) = (page.eval(&self.registers)?, id.eval(&self.registers)?, value.eval(&self.registers)?);
                if let Some((number, scenario)) = self.replay.resolve(page, id, value) {
                    let scenario = scenario.to_vec();
                    if reg >= 0 {
                        self.registers.set_normal(reg, number)?;
                    }
                    if treg >= 0 {
                        self.registers.change(crate::registers::Change::TextAssign {
                            dest: treg, mode: 0, source: crate::registers::TextValue::Literal(scenario),
                            replacement: Vec::new(), when: crate::branch::Condition::text(b"*")?,
                        })?;
                    }
                }
            }
            Command::Replay(ReplayCommand::Page { group, page }) => {
                if !late && self.panels.pending() {
                    let script = self.script.as_mut().context("missing ExHibit replay script")?;
                    script.pc = pc;
                    script.remaining += 1;
                    return Ok(Some(VmYield::BudgetExhausted));
                }
                let page = page.eval(&self.registers)?;
                self.replay_hide(h, late)?;
                if page < 0 {
                    return Ok(None);
                }
                let lid = self.replay.lid;
                let entries: Vec<ReplayEntry> = self.replay.page(page).cloned().collect();
                let mut items = Vec::new();
                for e in entries {
                    let open = self.replay.mode != 2
                        || self.registers.read(crate::registers::Value::Seen(crate::registers::Bank::Scene, e.values[0]))? > 0;
                    if late {
                        items.push(crate::script_view::Item {
                            id: u8::try_from(e.id).context("unsupported ExHibit replay item id")?,
                            origin: e.pos,
                            atlas: e.thumbnail.clone(),
                            cells: 3,
                            visible: crate::branch::Condition::for_abi(b"true", 3)?,
                            disabled: crate::branch::Condition::for_abi(if open { b"false" } else { b"true" }, 3)?,
                            action: (51, [0; 4], None),
                            enter: None,
                            decide: None,
                        });
                    } else {
                        let raw = format!("{group},1,{lid},{},{},{},1,{},-2,1,0,-1,-1,-1,-1,0,0,0,0,0,0,0,0,0,0,0",
                            e.id, e.pos[0], e.pos[1], e.thumbnail.replace('/', "\\"));
                        let (_, button) = crate::select_items::Button::parse_2011(raw.as_bytes())?;
                        self.queued_actions.push_back(crate::Action::SelectItem(button));
                        if !open {
                            let slot = crate::view_definitions::layer2011(lid)?;
                            self.queued_actions.push_back(crate::Action::DisableButton(slot, e.id));
                        }
                    }
                }
                if late && !items.is_empty() {
                    let layout = crate::script_view::Layout {
                        layers: vec![crate::script_view::Layer {
                            lid, slot: None, background: crate::script_view::Background::None,
                            origin: [0, 0], level: None, items,
                        }],
                        unsupported: Vec::new(),
                    };
                    self.script_views.apply(h, self.client, &mut self.panels, &self.registers, true, &self.v3_dialogs,
                        crate::script_view::Command::Attach { group, layout })?;
                }
                self.replay.shown = Some((page, group));
            }
        }
        Ok(None)
    }

    fn replay_hide(&mut self, h: &mut dyn crysirror_core::service::HostServices, late: bool) -> Result<()> {
        let Some((page, group)) = self.replay.shown.take() else { return Ok(()) };
        let ids: Vec<i32> = self.replay.page(page).map(|e| e.id).collect();
        if ids.is_empty() {
            return Ok(());
        }
        let lid = self.replay.lid;
        if late {
            let slot = u8::try_from(crate::view_definitions::layer_late(lid)?)?;
            self.script_views.remove_group_items(h, self.client, group, slot, &ids)?;
        } else {
            let slot = crate::view_definitions::layer2011(lid)?;
            let (first, last) = (ids.iter().min().copied().unwrap_or(0), ids.iter().max().copied().unwrap_or(0));
            self.panels.erase_items(h, self.client, i32::from(group), Some(slot), first, last)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replay_rnf_pages_and_lookup_follow_both_residents() -> Result<()> {
        let r = Replay::parse(b"LID = 600\r\nNUM_INDEX = 3\r\ntn0000=0,30,16,40,res\\g\\sy\\07\\07_066.gyu,1,R0401001\r\ntn0001=0,31,206,40,a.gyu,2.1,s2\r\ntn0002=1,30,16,40,b.gyu,13,s3\r\n", 2);
        assert_eq!((r.lid, r.entries.len()), (600, 3));
        assert_eq!(r.entries[0].thumbnail, "res/g/sy/07/07_066.gyu");
        assert_eq!(r.entries[1].values, [2, 1, 0, 0]);
        assert_eq!(r.page(1).count(), 1);
        assert_eq!(r.resolve(0, 31, 1), Some((1, &b"s2"[..])));
        assert_eq!(r.resolve(-1, 31, 0), None);
        let Some(Action::ScreenAction(Command::Replay(ReplayCommand::Resolve { treg: 20, reg: 1020, .. }))) =
            decode(265, b"265,-1,0,2,20,1020,-1,R1300,1", true)? else { panic!() };
        let Some(Action::ScreenAction(Command::Replay(ReplayCommand::Load { path, mode: 2 }))) =
            decode(265, b"265,-1,0,0,2,0x0000,res\\c\\replay.type.rnf", false)? else { panic!() };
        assert_eq!(path, "res/c/replay.type.rnf");
        assert_eq!(decode(345, b"345,-1,1,0,0,0,50-53", false)?, Some(Action::ScreenAction(Command::LayerStack(LayerStack::Push(vec![50, 51, 52, 53])))));
        assert_eq!(decode(151, b"151,-1,-1,0x8002,0,0,*", true)?, Some(Action::NativeSaveGuard(-1, 0x8002)));
        assert_eq!(decode(999, b"999,-1,0,0,0,0,*", true)?, None);
        Ok(())
    }
}
