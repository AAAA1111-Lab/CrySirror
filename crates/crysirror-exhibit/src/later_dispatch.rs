// SPDX-License-Identifier: MPL-2.0
//! The late residents fill all 287 method slots before applying 234 writes.
//! liteExec handles thirteen disjoint slots before indexing that table.
use crate::{Action, branch, cstring, midori_state, native_numbers, profile::Resident, registers::Change, word};
use anyhow::{Context, Result, ensure};

pub(super) fn empty_native_method(resident: Resident, op: u16) -> bool {
    // The 2011 default at 0x8f00 and both later defaults return directly.
    // 0x2f is also a distinct label in the original branch-index scan.
    matches!(op, 0 | 2..=4 | 9 | 0x0e..=0x10 | 0x19..=0x1b | 0x1f | 0x4d |
        0x59 | 0x60 | 0x68 | 0x6f | 0x7c | 0x85 | 0x89 | 0x92 | 0x9c |
        0xc9 | 0xca | 0xda | 0xe4 | 0xe5 | 0xe8 | 0xe9 | 0xeb)
        || if resident.late() {
            matches!(op, 0x2f | 0x103..=0x106 | 0x108 | 0x11a..=0x11e)
        } else {
            matches!(op, 1 | 0x100..=0x10a)
        }
}

pub(super) fn check(
    resident: Resident,
    bytes: &[u8],
    start: usize,
    operands_end: usize,
    header: u32,
) -> Result<Option<(Action, usize)>> {
    let op = header as u16;
    if empty_native_method(resident, op) {
        let (_, _, end) = branch::envelope(bytes, start)?;
        return Ok(Some((Action::NativeMethodReturn, end)));
    }
    match op {
        0x06 | 0x08 => return crate::late_numeric::Assignment::decode(bytes, start, operands_end, header).map(Some),
        0x0a => return crate::late_numeric::text_assignment(bytes, start, operands_end, header).map(Some),
        0x07 | 0xf9 | 0xfa => {}
        0xbe | 0xea => {
            // cmdSetSystemSound / cmdSetSystemSound1 in both late residents
            // consume FCString[0]; registering a choice does not start it.
            let (_, first, end) = branch::envelope(bytes, start)?;
            let raw = first.unwrap_or_default();
            let command = if op == 0xbe {
                crate::midori_control_sound::Command::basic(raw)
            } else {
                crate::midori_control_sound::Command::extended(raw)
            };
            return Ok(Some((Action::BindMidoriControlSound(command), end)));
        }
        0xd0..=0xd2 => return crate::later_string_db::decode(bytes, start, header).map(Some),
        0x14 | 0x16 | 0x17 => return crate::later_flow::Flow::decode(bytes, start, operands_end, header).map(Some),
        0x05 if matches!(header >> 16, 0x0102 | 0x1100 | 0x2100) => {}
        0x47 if header >> 16 == 0x2100 => {}
        // cmdCreateCharacter (0x165f40) and cmdDefCharacter (0x166480) keep
        // the 2011 fields; the latter allows 51 faces.
        0x30 if header >> 16 == 0x0100 => {}
        0x31 if header >> 16 == 0x1100 => {}
        0xdd if header >> 16 == 0x0100 => {
            let (raw, end) = cstring(bytes, operands_end)?;
            let definition = crate::midori_prelude::MarkerDefinition::parse_command(raw)?;
            return Ok(Some((Action::DefineMidoriMarker(definition), end)));
        }
        // cmdFrameView, cmdClearMessage, cmdExecMoveCharacters,
        // cmdExitMoveCharacters, cmdPlaySE/StopSE/PlaySyncSE, cmdLeaveMove and
        // cmdLeaveFade read the 2011 operands (late 0x16c5f0..0x18e020).
        0x12 | 0x13 | 0x1e | 0x23 | 0x24 | 0x38..=0x3a | 0x65 | 0x6a => {}
        0x5e if matches!(header >> 16, 0x4100 | 0x6100) => {}
        0x1c if matches!(header >> 16, 0x220c | 0x620e | 0x630e) => {}
        0xc0 if header >> 16 == 0x0100 => {
            let (raw, end) = cstring(bytes, operands_end)?;
            return Ok(Some((Action::TimeKeeperStart(crate::time_keeper::Start::parse(raw)?), end)));
        }
        0xc1 if header >> 16 == 0x0005 => {
            let w: Vec<i32> = (0..5).map(|i| word(bytes, start + 4 + 4 * i).map(|v| v as i32)).collect::<Result<_>>()?;
            return Ok(Some((Action::TimeKeeperCheck(crate::time_keeper::Check::parse(&w)?), operands_end)));
        }
        // cmdSetDoneFlag (0x18c320): kind (0 CG, 1 sound, 2 scene, 3
        // message), set or clear, then ids and "(a - b)" ranges.
        0xbd if header >> 16 == 0x0100 => {
            let (raw, end) = cstring(bytes, operands_end)?;
            let f: Vec<&[u8]> = raw.splitn(3, |b| *b == b',').collect();
            ensure!(f.len() == 3, "unsupported ExHibit done flag record");
            let kind = crate::branch::number(f[0])?;
            ensure!((0..=3).contains(&kind), "unsupported ExHibit done flag kind {kind}");
            let set = crate::branch::number(f[1])? != 0;
            let mut items = Vec::new();
            for item in f[2].split(|b| *b == b'.').map(<[u8]>::trim_ascii).filter(|s| !s.is_empty()) {
                if let Some(inner) = item.strip_prefix(b"(").and_then(|s| s.strip_suffix(b")")) {
                    let mut ends = inner.splitn(2, |b| *b == b'-');
                    let a = crate::branch::number(ends.next().unwrap_or_default().trim_ascii())?;
                    let b = crate::branch::number(ends.next().context("ExHibit done flag range")?.trim_ascii())?;
                    ensure!(b >= a && b - a < 0x10000, "unsupported ExHibit done flag range");
                    items.push((a, b, true));
                } else {
                    let id = crate::branch::number(item)?;
                    items.push((id, id, false));
                }
            }
            return Ok(Some((Action::SetDoneFlag { kind: kind as u8, set, items }, end)));
        }
        // cmdInputLayerControl (0x17f650): both bounds pass cmdLid2lid.
        0x8b if header >> 16 == 0x0004 => {
            let w: Vec<i32> = (0..4).map(|i| word(bytes, start + 4 + 4 * i).map(|v| v as i32)).collect::<Result<_>>()?;
            let lid = |l: i32| -> Result<i32> { if l < 0 { Ok(l) } else { crate::view_definitions::layer_late(l) } };
            let (first, last) = (lid(w[0])?, lid(w[1])?);
            let action = if first == last && first >= 0 {
                Action::ControlInput(first, w[2] != 0, w[3] != 0)
            } else {
                Action::ControlInputRange(first, last, w[2] != 0, w[3] != 0)
            };
            return Ok(Some((action, operands_end)));
        }
        // cmdCorrectCharacter (0x162620): character, body, flags, offset
        // x/y, absolute x/y. Flags: 0x40000 clears the corrector, 0x10000
        // sets (bit 0 the offset; 0x100 zeroes it), 0x20000 clears; 0x400000
        // addresses the stored corrector, 0x800000 the entered character.
        // The absolute position (bit 1) is not admitted.
        0xbc if header >> 16 == 0x0007 => {
            let w: Vec<i32> = (0..7).map(|i| word(bytes, start + 4 + 4 * i).map(|v| v as i32)).collect::<Result<_>>()?;
            let flags = w[2] as u32;
            ensure!(flags & !0x00c7_0301 == 0, "unsupported ExHibit character correction flags {flags:#x}");
            let action = if flags & 0x4_0000 != 0 {
                Action::ClearCharacterCorrections
            } else if flags & 0x1_0000 != 0 {
                let offset = if flags & 0x100 != 0 { [0, 0] } else { [w[3], w[4]] };
                if flags & 1 == 0 {
                    Action::Label
                } else {
                    Action::CorrectCharacter { cid: w[0], body: w[1], offset: Some(offset),
                        store: flags & 0x40_0000 != 0, entered: flags & 0x80_0000 != 0 }
                }
            } else if flags & 0x2_0000 != 0 {
                Action::CorrectCharacter { cid: w[0], body: w[1], offset: None,
                    store: flags & 0x40_0000 != 0, entered: flags & 0x80_0000 != 0 }
            } else {
                Action::Label
            };
            return Ok(Some((action, operands_end)));
        }
        0xd8 if header >> 16 == 0x0100 => {
            let (raw, end) = cstring(bytes, operands_end)?;
            let e = crate::transform::Enter::parse(raw, |lid| {
                u8::try_from(crate::view_definitions::layer_late(lid)?).context("unsupported ExHibit transform layer")
            })?;
            return Ok(Some((Action::EnterTransform(e), end)));
        }
        0xd9 if header >> 16 == 0x0100 => {
            let (raw, end) = cstring(bytes, operands_end)?;
            let (channel, wait) = crate::transform::leave(raw)?;
            return Ok(Some((Action::LeaveTransform(channel, wait), end)));
        }
        // cmdGlitch (0x17ddf0) and cmdLeaveGlitch (0x181fd0).
        0x111 if matches!(header >> 16, 0x0100 | 0x2100) => {
            let (raw, end) = cstring(bytes, operands_end)?;
            let g = crate::glitch::Glitch::parse(raw, |lid| {
                u8::try_from(crate::view_definitions::layer_late(lid)?).context("unsupported ExHibit glitch layer")
            })?;
            return Ok(Some((Action::Glitch(g), end)));
        }
        0x112 if header >> 16 == 0x0100 => {
            let (raw, end) = cstring(bytes, operands_end)?;
            let channel = crate::branch::number(raw)?;
            ensure!((0..=3).contains(&channel), "unsupported ExHibit glitch channel");
            return Ok(Some((Action::LeaveGlitch(channel as u8), end)));
        }
        // cmdMosic (0x183e20): one string record.
        0x110 if header >> 16 == 0x0100 => {
            let (raw, end) = cstring(bytes, operands_end)?;
            let m = crate::mosaic::Mosaic::parse(raw, |lid| {
                u8::try_from(crate::view_definitions::layer_late(lid)?).context("unsupported ExHibit mosaic layer")
            })?;
            return Ok(Some((Action::Mosaic(m), end)));
        }
        // cmdPlayEnvVoice/cmdStopEnvVoice (0x1842f0/0x18dd90): one string,
        // format 1 with the lane field.
        0xf0 | 0xf1 if matches!(header >> 16, 0x0100 | 0x1100) => {
            let (raw, end) = cstring(bytes, operands_end)?;
            let command = crate::env_voice::Command::parse(op, (header >> 28) as u8, raw)?;
            return Ok(Some((Action::EnvVoice(command), end)));
        }
        0x25 if header >> 16 == 0x200b => {}
        0x4a if header >> 16 == 0x0010 => {}
        // cmdEnterMove/cmdEnterFade (late 0x174d30/0x175a30) keep the 2011
        // lanes; layer names resolve through the late alias table.
        0x64 if matches!(header >> 16, 0x0100 | 0x1100 | 0x2100) => {}
        0x69 if header >> 16 == 0x0100 => {}
        // cmdPlayMusic/StopMusic/PlayEnv/StopEnv (late 0x184c80..) keep the
        // 2011 record forms.
        0x32 if header >> 16 == 0x3100 => {}
        // cmdDefDrawCharacter/DrawCharacter/ClearCharacter (late 0x16d4c0..)
        // keep the 2011 fields.
        0xfc | 0xfd if header >> 16 == 0x0100 => {}
        0x21 if header >> 16 == 0x1006 => {}
        // anim fork: cmdEnterAnimation/cmdViewAnimation/cmdLeaveAnimation
        // (late 0x16c700/0x18e5f0/0x179170) keep the 2011 field order; the
        // position fields are expressions, admitted as integers.
        0x73 | 0x74 if header >> 16 & 0x0fff == 0x0100 => {}
        0x75 if header >> 16 == 0x0003 => {}
        // cmdEnterTempHideFrame (0x171840): "flags,time" for
        // enterInvisibleWindow; cmdLeaveTempHideFrame (0x182560) takes the
        // fade time from word 0 only when the header nibble is set.
        0xdf if header >> 16 == 0x0100 => {
            let (raw, end) = cstring(bytes, operands_end)?;
            let f: Vec<&[u8]> = raw.splitn(2, |b| *b == b',').collect();
            ensure!(f.len() == 2, "short ExHibit temporary frame hide");
            let flags = native_numbers::integer2011(f[0]) as u32;
            let ms = native_numbers::integer2011(f[1]);
            // Bit 4 also hides layers 144..152; bit 0 cancels skip/auto.
            ensure!(flags & !0x13 == 0, "unsupported ExHibit temporary frame hide flags {flags:#x}");
            return Ok(Some((Action::TempHideFrame { flags, ms }, end)));
        }
        0xf2 if header >> 16 == 0x3100 => {
            let (raw, end) = cstring(bytes, operands_end)?;
            return Ok(Some((Action::FaceUp(crate::face_up::FaceUp::parse(raw)?), end)));
        }
        0xe0 if matches!(header >> 16, 0x0000 | 0x1001) => {
            let ms = if header >> 28 == 0 { 0 } else { word(bytes, start + 4)? as i32 };
            return Ok(Some((Action::TempShowFrame(ms), operands_end)));
        }
        0x26 if header >> 16 == 0x2100 => {}
        0x36 if header >> 16 == 0x1100 => {}
        0x48 if header >> 16 == 0x3100 => {}
        0x4e if matches!(header >> 16, 0x1100 | 0x2100) => {}
        // cmdSetVolume/cmdWaitFadeVolume keep the 2011 words.
        0x3b if header >> 16 == 0x0006 => {}
        0x3c if header >> 16 == 0x0002 => {}
        // cmdStopLoop (0x18deb0): fade, and in format 1 a minimum play time
        // and a waited part since the loop started; zero times stop at once.
        0x37 if matches!(header >> 16, 0x0001 | 0x1003) => {
            let fade = word(bytes, start + 4)? as i32;
            if header >> 16 == 0x1003 {
                let times = [word(bytes, start + 8)? as i32, word(bytes, start + 12)? as i32];
                ensure!(times == [0, 0], "unsupported ExHibit late loop stop minimum time");
            }
            return Ok(Some((Action::Sound(crate::sound::Sound::StopLoop(fade)), operands_end)));
        }
        // liteExec case 17: cmdChangeScenario (late 0x167e80).
        0x11 if matches!(header >> 16, 0x0100 | 0x1200 | 0x2100 | 0x3100) => {}
        0x33..=0x35 => {}
        // fx fork: cmdClip/EnterClip/LeaveClip (late 0x161e70, 0x16e450,
        // 0x181b10) read the 2011 words; the format nibble carries no field.
        0x50 | 0x51 if header >> 16 == 0x0008 => {}
        0x52 if header >> 16 & 0x0fff == 0x000a => {}
        // cmdCreateClipper/DestroyClipper (late 0x162be0, 0x16b030).
        0xa0 if header >> 16 == 0x0100 => {}
        0xa2 if header >> 16 == 0x0002 => {}
        0x5f if matches!(header >> 16, 0x1100 | 0x2100 | 0x3100) => {
            let (raw, end) = cstring(bytes, operands_end)?;
            return Ok(Some((remove_billboard(raw)?, end)));
        }
        // liteExec cases 12 (block message/autosave) and 13 (wait) match 2011.
        0x0c if matches!(header >> 16, 0x0100 | 0x1100) => {}
        0x0d if matches!(header >> 16, 0x0001 | 0x0002) => {}
        // cmdDefSelect (0x16ac20) splits the 2011 field counts.
        0x2e if header >> 16 & 0x0fff == 0x0100 => {}
        // cmdDefMessageArea parses the 2011 field layout (0x169b50).
        0x49 if header >> 16 == 0x9100 => {}
        0x42 if header >> 16 == 0x0100 => {}
        0x40 if header >> 16 & 0x0fff == 0x0100 => {}
        0xfb if header >> 16 == 0x0100 => {}
        0x2d if header >> 16 == 0x0101 => {}
        0x2c if header >> 16 == 0x0100 => {
            let (raw, end) = cstring(bytes, operands_end)?;
            let bundle = crate::midori_control_parts::Notification::bundle(raw)
                .ok_or_else(|| anyhow::anyhow!("unsupported ExHibit {resident:?} control-parts selector"))?;
            return Ok(Some((Action::DefineNotifications(bundle), end)));
        }
        0x100 if header >> 16 == 0x0100 => {
            let (raw, end) = cstring(bytes, operands_end)?;
            let action = crate::midori_control_parts::Notification::parse(raw)
                .map_or(Action::NativeMethodReturn, Action::DefineNotification);
            return Ok(Some((action, end)));
        }
        0x3d..=0x3f => {
            // Both late residents keep eight INTDB tables and signed keys.
            // Their expression evaluators are separate from the 2011 one.
            let (raw, end) = cstring(bytes, operands_end)?;
            let scalar = |field: &[u8]| crate::late_numeric::scalar(field).map(Into::into);
            let change = match (op, header >> 16) {
                (0x3d, 0x0101) => Change::MidoriDefineDb(midori_state::DbDefinition::parse(
                    word(bytes, start + 4)? as i32, raw,
                )?),
                // cmdGetDbInt/cmdSetDbInt (0x17dca0): the key passes
                // calcExpression in either format.
                (0x3e, 0x0100 | 0x1100) => Change::MidoriGetDb(midori_state::DbLookup::parse_with(raw, |f| {
                    scalar(f).or_else(|_| crate::registers::Expression::parse(f.trim_ascii()))
                })?),
                (0x3f, 0x0100 | 0x1100) => Change::MidoriSetDb(midori_state::DbWrite::parse_with(raw, |f| {
                    scalar(f).or_else(|_| crate::registers::Expression::parse(f.trim_ascii()))
                })?),
                _ => anyhow::bail!("unsupported ExHibit {resident:?} integer table encoding {header:#010x}"),
            };
            return Ok(Some((Action::Change(change), end)));
        }
        // ui fork: cmdPrepareView..cmdRemoveView (0x189940, 0x18d660,
        // 0x18ba30, 0x16b3d0, 0x18ae60), cmdCtrlSelectItem (0x165da0) and
        // the movie string forms keep the 2011 fields.
        0xcb..=0xcf | 0x5a => {}
        // cmdCgMode (0x160500) leads the 2011 fields with a gallery bank.
        0x84 if header >> 16 == 0x1100 => {}
        // cmdExecSelectItem/cmdExitSelectItem (0x...; 0x17aaf0) keep the
        // 2011 words; the late groups hold script-view items.
        0x5c if header >> 16 == 0x200a => {}
        0x93..=0x96 if header >> 16 <= 6 => {}
        0x101 if header >> 16 == 0x3100 => {
            let (raw, end) = cstring(bytes, operands_end)?;
            return Ok(Some((Action::Manpu(crate::scene_effects::Manpu::parse(raw, (header >> 28) as u8)?), end)));
        }
        0x107 if header >> 16 == 0x0100 => {
            let (raw, end) = cstring(bytes, operands_end)?;
            return Ok(Some((Action::Focus(crate::scene_effects::Focus::parse(raw)?), end)));
        }
        0x10c if matches!(header >> 16, 0x0100 | 0x1100) => {
            let (raw, end) = cstring(bytes, operands_end)?;
            return Ok(Some((crate::scene_effects::frame(raw)?, end)));
        }
        0x113 if header >> 16 == 0x0100 => {
            let (raw, end) = cstring(bytes, operands_end)?;
            return Ok(Some((Action::ExpandFlags(crate::scene_effects::enter_raster(raw)?), end)));
        }
        0x115 if header >> 16 == 0x0100 => {
            let (raw, end) = cstring(bytes, operands_end)?;
            let channel = native_numbers::integer2011(raw.split(|b| *b == b',').next().unwrap_or_default().trim_ascii());
            ensure!((0..=1).contains(&channel), "unsupported ExHibit raster channel {channel}");
            let command = crate::v1_raster::Command::Exit { channel: channel as u8, destroy: false };
            return Ok(Some((Action::V1Raster(command), end)));
        }
        // cmdRetMessage (0x18aea0): format 1 reads the history flag.
        0x1d if matches!(header >> 16, 0x0000 | 0x1100) => {
            let (_, first, end) = branch::envelope(bytes, start)?;
            let history = first.is_some_and(|f| native_numbers::integer2011(f.trim_ascii()) & 1 != 0);
            return Ok(Some((Action::RetMessage(history), end)));
        }
        // cmdQuestion format 6 (0x18a0a0).
        0x15 if header >> 16 == 0x6100 => {}
        // Adapter pseudo-records inside composite expansions (never in RLD).
        0xfff0 | 0xfff1 => {}
        // cmdQuake keeps the 2011 words.
        0x88 if header >> 16 == 0x000f => {}
        // cmdDrawLayer (0x16bba0); format 1 adds the level word.
        0x4b if matches!(header >> 16, 0x0011 | 0x1012) => {}
        0x5d if header >> 16 == 0x0001 => {}
        // cmdPrepareSelectItems (0x189140): group, format (bit 0: the text
        // is the layout itself, else a view file name).
        0x10b if header >> 16 == 0x0102 => {
            let (raw, end) = cstring(bytes, operands_end)?;
            let group = word(bytes, start + 4)? as i32;
            let format = word(bytes, start + 8)? as i32;
            ensure!((0..=7).contains(&group) && format & 1 != 0, "unsupported ExHibit select item preparation {group}/{format}");
            let layout = crate::script_view::Layout::parse(raw)?;
            ensure!(layout.unsupported.is_empty(), "unsupported ExHibit select item keys: {}", layout.unsupported.join(", "));
            let command = crate::script_view::Command::Attach { group: group as u8, layout };
            return Ok(Some((Action::ScriptView(command), end)));
        }
        // cmdUserDialog (0x18e490) reads seven words like the 2011 one.
        0x41 if header >> 16 == 0x0007 => {}
        0x70..=0x72 if matches!(header >> 16, 0x1100 | 0x2100) => {}
        0x0b if header >> 16 == 0x100 && matches!(
            native_numbers::integer2011(cstring(bytes, operands_end)?.0.split(|b| *b == b',').next().unwrap_or_default()),
            27 | 28) => {
            let (raw, end) = cstring(bytes, operands_end)?;
            let code = native_numbers::integer2011(raw.split(|b| *b == b',').next().unwrap_or_default());
            return Ok(Some((crate::system_screens::service(code), end)));
        }
        0x0b | 0xbf => {
            ensure!(
                header >> 16 == 0x100,
                "unsupported ExHibit {resident:?} opcode {op:#06x} argument encoding"
            );
            let (csv, end) = cstring(bytes, operands_end)?;
            let mut fields = csv.splitn(7, |b| *b == b',');
            let id = native_numbers::integer2011(fields.next().unwrap_or_default());
            if op == 0xbf && matches!(id, 117 | 118 | 286 | 349) {
                return Ok(Some((Action::LateText(crate::later_text::Command::parse(id, fields)?), end)));
            }
            if (op, id) == (0xbf, 288) {
                return Ok(Some((Action::FavoriteVoice(crate::favorite_voice::Call::parse(fields)?), end)));
            }
            if (op, id) == (0xbf, 338) {
                let (raw, _) = crate::cstring(bytes, operands_end)?;
                let update = crate::midori_control_parts::SoundUpdate::parse_profile(raw, true)?;
                return Ok(Some((Action::MidoriControlSounds(update), end)));
            }
            if (op, id) == (0x0b, 46) {
                let tail: Vec<&[u8]> = fields.collect();
                // cmdExHIBIT splits id, result, a field count and the rest.
                ensure!(tail.len() >= 3 && native_numbers::integer2011(tail[1]) == 4,
                    "unsupported ExHibit {resident:?} service 46 layout");
                let rest = tail[2..].join(&b","[..]);
                let fill = crate::late_numeric::RangeFill::parse(&rest)?;
                return Ok(Some((Action::LateRangeFill(fill), end)));
            }
            if op == 0xbf && let Some(action) = crate::screen_actions::decode(id, csv, true)? {
                return Ok(Some((action, end)));
            }
            if op == 0xbf && matches!(id, 123 | 242 | 280) {
                let (raw, _) = crate::cstring(bytes, operands_end)?;
                let f: Vec<&[u8]> = raw.splitn(7, |b| *b == b',').collect();
                ensure!(f.len() == 7, "short ExHibit action {id} record");
                let n = |i: usize| native_numbers::integer2011(f[i]);
                let action = match id {
                    // action123 (0x133e20) asks the native window for a
                    // display-mode change; the CrySirror host owns the window.
                    123 => Action::NativeMethodReturn,
                    242 => Action::FaceSequence(u8::try_from(n(2))?, n(3), n(4), n(5), f[6].to_vec()),
                    _ => Action::NotifyControls(n(2), n(3)),
                };
                return Ok(Some((action, end)));
            }
            if (op, id) == (0xbf, 268) {
                // action268 (0x139da0): mode 0 toggles, 1 sets, 2 clears.
                let (raw, _) = crate::cstring(bytes, operands_end)?;
                let f: Vec<&[u8]> = raw.splitn(7, |b| *b == b',').collect();
                ensure!(f.len() == 7, "short ExHibit action268 record");
                let n = |i: usize| native_numbers::integer2011(f[i]);
                return Ok(Some((Action::SystemOption67(n(2), n(3)), end)));
            }
            if (op, id) == (0xbf, 269) {
                // action269 (0x139e20) modes 0 and 1; the others are dialogs.
                let (raw, _) = crate::cstring(bytes, operands_end)?;
                let f: Vec<&[u8]> = raw.splitn(7, |b| *b == b',').collect();
                ensure!(f.len() == 7, "short ExHibit action269 record");
                let mode = native_numbers::integer2011(f[2]);
                ensure!(matches!(mode, 0 | 1), "unsupported ExHibit {resident:?} shortcut mode {mode}");
                let path = crate::rnf::path(f[6])?;
                return Ok(Some((Action::LoadShortcuts { user_first: mode == 0, path }, end)));
            }
            if (op, id) == (0xbf, 250) {
                // action250 (0x137540) reads the 2011 RNF directive set.
                let (raw, _) = crate::cstring(bytes, operands_end)?;
                return Ok(Some((Action::LoadSettings(crate::settings_call(raw)?), end)));
            }
            if (op, id) == (0xbf, 271) {
                return Ok(Some((Action::LateScreenUpdate(crate::later_screen::Command::parse(fields)?), end)));
            }
            ensure!(
                matches!((op, id), (0x0b, 30) | (0xbf, 342)),
                "unsupported ExHibit {resident:?} opcode {op:#06x} selector {id}"
            );
            if op == 0xbf {
                // These residents have their own calcExpression. Admit the
                // scalar integer inputs established by the original calls.
                for field in fields.skip(1).take(4) {
                    ensure!(
                        field.is_empty()
                            || std::str::from_utf8(field)
                                .ok()
                                .and_then(|s| s.parse::<i32>().ok())
                                .is_some(),
                        "unverified ExHibit {resident:?} action {id} expression"
                    );
                }
            }
        }
        _ => anyhow::bail!("unsupported ExHibit {resident:?} execution opcode {op:#06x}"),
    }
    Ok(None)
}

/// The late cmdRemoveBillboard (0x18a330): layer, time and, in the
/// four-field form, flags and a rule image. Flag bits 8..11 select the
/// removeBillboardEx mode (0: bit 0 picks the rule, else a fade when the
/// time is not negative): 1 removes at once, 2 fades, 3 wipes by the rule.
fn remove_billboard(raw: &[u8]) -> Result<Action> {
    let f: Vec<&[u8]> = raw.splitn(4, |b| *b == b',').collect();
    ensure!(matches!(f.len(), 2 | 4), "unsupported late ExHibit billboard removal layout");
    let n = |i: usize| crate::branch::number(f[i]);
    let lid = n(0)?;
    let ms = n(1)?;
    let flags = if f.len() == 4 { n(2)? } else { 0 };
    // Bits 1..4 become TmAsyncAlphaTransition flags 2/4/8/0x10: stretch a
    // differently sized mask, mirror it horizontally or vertically, invert it.
    ensure!(flags & !0x0f9f == 0, "unsupported late ExHibit billboard removal flags {flags:#x}");
    let mode = match (flags >> 8) & 15 {
        0 if flags & 1 != 0 => 3 + (flags >> 7 & 1),
        0 => 1 + i32::from(ms >= 0),
        m => m,
    };
    let slot = u8::try_from(crate::view_definitions::layer_late(lid)?)?;
    Ok(match mode {
        1 => Action::RemoveSurface(slot, 0),
        2 => Action::RemoveSurface(slot, u32::try_from(ms.max(0))?),
        3 => {
            let rule = std::str::from_utf8(f.get(3).copied().unwrap_or_default())?.replace('\\', "/");
            ensure!(rule.starts_with("res/g/gn/m/") && rule.ends_with(".gyu"), "unsupported late ExHibit billboard rule image");
            Action::RuleRemoveSurface {
                slot, ms: u32::try_from(ms.max(0))?, rule,
                flip: (flags >> 2 & 3) as u8, stretch: flags & 2 != 0, invert: flags & 0x10 != 0,
            }
        }
        m => anyhow::bail!("unsupported late ExHibit billboard removal mode {m}"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Script, Value};

    #[test]
    fn late_sound_bindings_replace_and_clear_the_native_control_slots() -> Result<()> {
        for resident in [Resident::LateVol1, Resident::LateVol2] {
            let mut records = Vec::new();
            let mut push = |op: u16, data: &[u8]| {
                records.extend(op.to_le_bytes());
                records.extend([1, 0x22]);
                records.extend(97i32.to_le_bytes());
                records.extend(data);
                records.extend(b"\0unused\0");
            };
            push(0xbe, b"-1,10.20.30");
            push(0xea, b"2,42,1,custom.wav,first,57,extra;42,duplicate;57,duplicate");
            push(0xbe, b"100,250");
            push(0xea, b"99,7,2,last.wav,label");
            let mut script = Script::new(crate::scenario_load_tests::scenario(3, &records, 4), 3)?;
            script.resident = Some(resident);
            let mut catalog = crate::midori_control_sound::Catalog::default();
            let mut apply = |catalog: &mut crate::midori_control_sound::Catalog| -> Result<()> {
                let Action::BindMidoriControlSound(command) = script.next()? else {
                    anyhow::bail!("expected registered control sound");
                };
                catalog.apply(command);
                Ok(())
            };
            apply(&mut catalog)?;
            assert_eq!([catalog.ids[&0], catalog.ids[&1], catalog.ids[&2]], [10, 20, 30]);
            apply(&mut catalog)?;
            let details = serde_json::to_value(&catalog.details[&2])?;
            assert_eq!(details["filename"], serde_json::json!(b"custom.wav"));
            assert_eq!(details["choices"], serde_json::json!([
                {"id":42,"label":[0x95,0x57,0x8f,0x80,0x89,0xb9]},
                {"id":57,"label":b"extra"},
            ]));
            apply(&mut catalog)?;
            assert_eq!(catalog.ids.len(), 3);
            apply(&mut catalog)?;
            assert_eq!(catalog.ids.len(), 100);
            assert_eq!(catalog.ids[&99], 7);
            assert!(catalog.ids.iter().all(|(k, id)| *k == 99 || *id == -1));
            // Reset preserves filenames on unaffected slots and empties choices.
            let old = serde_json::to_value(&catalog.details[&2])?;
            assert_eq!(old["filename"], details["filename"]);
            assert_eq!(old["choices"], serde_json::json!([]));
            assert_eq!(script.remaining, 0);
        }
        Ok(())
    }

    #[test]
    fn midori_default_methods_keep_the_following_record_and_late_ids_distinct() -> Result<()> {
        let midori = Resident::Midori2011;
        assert_eq!((0..=0x10a).filter(|op| empty_native_method(midori, *op)).count(), 42);
        assert!(!empty_native_method(midori, 0x2f));
        assert!(!empty_native_method(Resident::LateVol1, 0x100));
        let records = b"\0\x01\x01\x01\x7f\0\0\0ignored\0\x0d\0\x01\0\x19\0\0\0";
        let mut script = Script::new(crate::scenario_load_tests::scenario(3, records, 2), 3)?;
        script.resident = Some(midori);
        assert_eq!(script.next()?, Action::NativeMethodReturn);
        assert_eq!(script.next()?, Action::Wait(25));
        assert_eq!(script.remaining, 0);
        Ok(())
    }

    #[test]
    fn v3_precache_dispatches_the_same_scoped_read_with_the_native_limit() -> Result<()> {
        let records = b"\x2d\0\x01\x01\x09\0\0\0.\\res\\clip.dat\0";
        for resident in [Resident::Midori2011, Resident::LateVol1, Resident::LateVol2] {
            let mut script = Script::new(crate::scenario_load_tests::scenario(3, records, 1), 3)?;
            script.resident = Some(resident);
            let Action::PreCache(Some(path), limit) = script.next()? else {
                anyhow::bail!("missing v3 precache action");
            };
            assert_eq!(path.relative(), "res/clip.dat");
            assert_eq!(limit, 9);
            assert_eq!(script.remaining, 0);
        }
        Ok(())
    }

    #[test]
    fn late_integer_tables_keep_signed_rows_and_use_live_register_operands() -> Result<()> {
        for resident in [Resident::LateVol1, Resident::LateVol2] {
            let mut records = Vec::new();
            let mut push = |header: u32, words: &[i32], raw: &[u8]| {
                records.extend(header.to_le_bytes());
                for value in words {
                    records.extend(value.to_le_bytes());
                }
                records.extend(raw);
                records.push(0);
            };
            push(0x0101_003d, &[3], b"; ignored\r\n-5 1 2\n-5,0x10,0b11\n7,99");
            push(0x1100_003e, &[], b"3,R10,0,2,1,3,8,4");
            push(0x1100_003f, &[], b"3,R10,1,R11,-1,0,0,999");
            push(0x1100_003e, &[], b"3,-5,0,5,1,6");
            push(0x1100_003e, &[], b"3,6,0,5,1,6");
            push(0x0101_003d, &[3], b"7,20");
            push(0x1100_003e, &[], b"3,-5,0,5");
            let mut script = Script::new(crate::scenario_load_tests::scenario(3, &records, 7), 3)?;
            script.resident = Some(resident);
            let mut regs = crate::native_state_tests::fresh(3)?;
            regs.set_local(10, -5)?;
            regs.set_local(11, -123)?;
            for _ in 0..7 {
                let Action::Change(change) = script.next()? else {
                    anyhow::bail!("expected a native integer-table operation");
                };
                regs.change(change)?;
            }
            assert_eq!(regs.read(Value::Local(2))?, 16);
            assert_eq!(regs.read(Value::Local(3))?, 3);
            assert_eq!(regs.read(Value::Local(4))?, 0);
            assert_eq!(regs.read(Value::Local(5))?, 16);
            assert_eq!(regs.read(Value::Local(6))?, -123);
        }
        Ok(())
    }

    #[test]
    fn late_profiles_use_native_empty_methods_and_calc_reg_without_midori_fallback() -> Result<()> {
        assert_eq!((0..=0x11e).filter(|op| empty_native_method(Resident::LateVol1, *op)).count(), 41);
        for profile in [Resident::LateVol1, Resident::LateVol2] {
            let mut bytes = vec![0; 20];
            bytes[..4].copy_from_slice(b"\0DLR");
            bytes[4..8].copy_from_slice(&3u32.to_le_bytes());
            bytes[8..12].copy_from_slice(&16u32.to_le_bytes());
            bytes[12..16].copy_from_slice(&3u32.to_le_bytes());
            bytes.extend(0x0101_00dau32.to_le_bytes());
            bytes.extend(33u32.to_le_bytes());
            bytes.extend(b"unused\0");
            bytes.extend(0x0007_0007u32.to_le_bytes());
            for operand in [1i32, 27, 0, 0, 15, 0, 3] {
                bytes.extend(operand.to_le_bytes());
            }
            bytes.extend(0x0100_00bfu32.to_le_bytes());
            bytes.extend(b"271,-1,1,0,0,0,*\0");
            let mut script = Script::new(bytes, 3)?;
            script.resident = Some(profile);
            assert_eq!(script.next()?, Action::NativeMethodReturn);
            let Action::Change(change) = script.next()? else { anyhow::bail!("expected calcReg") };
            let mut regs = crate::native_state_tests::fresh(3)?;
            regs.change(change)?;
            assert_eq!(regs.read(Value::Local(27))?, 18);
            assert!(matches!(script.next()?, Action::LateScreenUpdate(_)));
            assert_eq!(script.remaining, 0);
        }
        Ok(())
    }
}
