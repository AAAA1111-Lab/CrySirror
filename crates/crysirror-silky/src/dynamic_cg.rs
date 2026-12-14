//! Native MES library 29, group 48. Static call sites include untaken branches.
//! Playback consumers dispatch commands only after the script reaches their PC.
use crate::mes::{Instruction, instruction};
use anyhow::{Context, Result, ensure};
use crysirror_puppet_eluna::ElunaPuppet;
use serde::{Deserialize, Serialize};
mod controller;
pub(crate) use controller::{CgController, CgPhase};

/// Kimaten saves adjacent top-level configuration sections, with numeric tag
/// names in some unrelated sections. Read only the original loader's field.
fn alternate_data_setting(bytes: &[u8]) -> Result<bool> {
    use quick_xml::{Reader, events::Event};
    let mut reader = Reader::from_reader(bytes);
    let mut depth = 0usize;
    let mut emote = false;
    loop {
        match reader.read_event()? {
            Event::Start(tag) => {
                if depth == 0 {
                    emote = tag.name().as_ref() == b"E-mote";
                } else if emote && depth == 1 && tag.name().as_ref() == b"DATA" {
                    let text = reader.read_text(tag.name())?;
                    // The native integer accessor uses a signed base-ten conversion.
                    let number = text.trim_ascii_start();
                    let digits = number.strip_prefix(b"+").or_else(|| number.strip_prefix(b"-"))
                        .unwrap_or(number);
                    return Ok(digits.iter().take_while(|c| c.is_ascii_digit()).any(|&c| c != b'0'));
                }
                depth += 1;
            }
            Event::Empty(tag) if emote && depth == 1 && tag.name().as_ref() == b"DATA" => return Ok(false),
            Event::End(_) => depth = depth.checked_sub(1).context("unexpected Kimaten config end tag")?,
            Event::Eof => return Ok(false),
            _ => {}
        }
    }
}

pub(crate) fn alternate_data(storage: &dyn crysirror_core::service::ClientStorage) -> Result<bool> {
    use crysirror_core::path::{Mount, VfsPath};
    for (mount, name) in [(Mount::Save, "kimaten.xml"), (Mount::Asset, "save/kimaten.xml")] {
        if storage.metadata(mount, name)?.is_some() {
            let path = VfsPath::new(mount, name)?;
            let reader = storage.open_read(&path)?;
            return alternate_data_setting(&crysirror_resource::read_all(reader.as_ref(), 1 << 20)?)
                .with_context(|| format!("Kimaten configuration {name}"));
        }
    }
    Ok(false)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CgCommand {
    Load(String),
    Difference(usize),
    Present,
    Transition(i32),
    Main(usize),
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Call {
    pub pc: usize,
    pub command: CgCommand,
}

fn pop<'a>(stack: &mut &[Instruction<'a>]) -> Option<Instruction<'a>> {
    let (last, rest) = stack.split_last()?;
    *stack = rest;
    Some(*last)
}

fn number(stack: &mut &[Instruction<'_>]) -> Option<i32> {
    let token = pop(stack)?;
    match token.op {
        0x32 => Some(token.integer),
        0x34 => {
            let right = number(stack)?;
            number(stack)?.checked_add(right)
        }
        _ => None,
    }
}

fn command(mut stack: &[Instruction<'_>]) -> Result<Option<CgCommand>> {
    if number(&mut stack) != Some(29) || number(&mut stack) != Some(48) {
        return Ok(None);
    }
    let selector = number(&mut stack).context("dynamic CG selector is not constant")?;
    let integer = |stack: &mut &[Instruction<'_>]| {
        number(stack).context("dynamic CG operand is not constant")
    };
    Ok(Some(match selector {
        0 => {
            let arg = pop(&mut stack)
                .filter(|v| v.op == 0x33)
                .context("CG model must be resolved by the caller")?;
            let stem = std::str::from_utf8(arg.string)?;
            ensure!(
                !stem.is_empty()
                    && stem.len() <= 96
                    && stem.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_'),
                "invalid CG resource stem"
            );
            CgCommand::Load(stem.to_ascii_uppercase())
        }
        1 => CgCommand::Difference(usize::try_from(integer(&mut stack)?)?),
        2 => CgCommand::Present,
        3 => CgCommand::Transition(integer(&mut stack)?),
        15 => CgCommand::Main(usize::try_from(integer(&mut stack)?)?),
        _ => anyhow::bail!("unsupported dynamic CG selector {selector}"),
    }))
}

/// Decode constant calls in a story or recollection module. A library using
/// symbolic arguments needs its caller's VM stack and fails explicitly here.
pub fn call_sites(module: &[u8]) -> Result<Vec<Call>> {
    let code = crate::profile::code(module)?;
    let mut cursor = code;
    let mut preceding = [Instruction::default(); 12];
    let mut sites = Vec::new();
    while !cursor.is_empty() {
        let pc = code.len() - cursor.len();
        let token = instruction(code, pc, &mut cursor)?;
        if token.op == 0x18
            && let Some(command) =
                command(&preceding).with_context(|| format!("MES group 48 at {pc:#x}"))?
        {
            sites.push(Call { pc, command });
        }
        preceding.rotate_left(1);
        preceding[11] = token;
    }
    Ok(sites)
}

/// The recall selector dispatches the result in local 18 through system
/// 21/1. Decode the native table so its ordering follows SCMODE.MES.
pub fn selection_modules(module: &[u8]) -> Result<Vec<String>> {
    let code = crate::profile::code(module)?;
    let mut cursor = code;
    let mut preceding = [Instruction::default(); 8];
    let mut slots = Vec::new();
    while !cursor.is_empty() {
        let pc = code.len() - cursor.len();
        let token = instruction(code, pc, &mut cursor)?;
        let [variable, read, index, equal, branch, path, sub, system] = preceding;
        if token.op == 0x18
            && system.op == 0x32
            && system.integer == 21
            && sub.op == 0x32
            && sub.integer == 1
            && path.op == 0x33
            && variable.op == 0x32
            && variable.integer == 18
            && read.op == 0x04
            && index.op == 0x32
            && equal.op == 0x42
            && branch.op == 0x14
        {
            ensure!(
                usize::try_from(index.integer)? == slots.len(),
                "nonsequential recall dispatch at {pc:#x}"
            );
            slots.push(crate::profile::member(code, path.pc, "script", ".MES")?);
        }
        preceding.rotate_left(1);
        preceding[7] = token;
    }
    ensure!(!slots.is_empty(), "no native recall dispatch found");
    Ok(slots)
}

pub(crate) fn unlocks(data: &[u8], flag_ids: &[u32]) -> Result<Vec<bool>> {
    ensure!(
        data.len() == 14848 && data.starts_with(b"flagini.mes\0"),
        "unrecognized Kimaten system flags"
    );
    flag_ids
        .iter()
        .map(|&id| {
            let at = 0x3acusize
                .checked_add(usize::try_from(id)?)
                .context("scene flag offset")?;
            Ok(*data.get(at).context("scene flag outside native record")? != 0)
        })
        .collect()
}

fn recall_marker(flag: u32) -> Result<crysirror_core::path::VfsPath> {
    use crysirror_core::path::{Mount, VfsPath};
    Ok(VfsPath::new(Mount::Save, &format!("silky-kimaten-recall-{flag}-v1"))?)
}

/// One monotonic marker per authored scene flag. Independent writers can never
/// discard a different scene grant or overwrite an imported native system file.
pub(crate) fn save_grants(
    storage: &dyn crysirror_core::service::ClientStorage, flags: &[u32; 8], grants: u8,
) -> Result<()> {
    for (index, &flag) in flags.iter().enumerate() {
        if grants & (1 << index) != 0 { storage.write_atomic(&recall_marker(flag)?, &[1])?; }
    }
    Ok(())
}

pub(crate) struct Menu {
    pub controls: Vec<crate::profile::Area>,
    pub pointer: Option<[i32; 2]>,
    pub modules: Vec<String>,
    pub unlocked: Vec<bool>,
    pub hover: Option<u32>,
}
impl Menu {
    pub fn load(
        storage: &dyn crysirror_core::service::ClientStorage,
        flags: &[u32; 8],
    ) -> Result<Self> {
        use crysirror_core::path::{Mount, VfsPath};
        let controls = crate::profile::areas(
            storage,
            "SCMODE",
            "d4ad732ab7f6bfc5a11c6cc1f90247deb525b7820845221b518c707e47022523",
        )?;
        let module = crate::profile::read(storage, "silky/script/SCMODE.MES", 1 << 20)?;
        let modules = selection_modules(&module)?;
        ensure!(
            modules.len() == flags.len(),
            "recall menu and script dispatch differ"
        );
        let mut unlocked = if storage.metadata(Mount::Save, "FLAG000")?.is_some() {
            let p = VfsPath::new(Mount::Save, "FLAG000")?;
            unlocks(
                &crysirror_resource::read_all(storage.open_read(&p)?.as_ref(), 14848)?,
                flags,
            )?
        } else {
            vec![false; flags.len()]
        };
        for (seen, &flag) in unlocked.iter_mut().zip(flags) {
            let path = recall_marker(flag)?;
            if !*seen && storage.metadata(Mount::Save, path.relative())?.is_some() {
                let value = crysirror_resource::read_all(storage.open_read(&path)?.as_ref(), 1)?;
                ensure!(value == [1], "invalid saved recall grant {flag}");
                *seen = true;
            }
        }
        Ok(Self {
            controls,
            modules,
            unlocked,
            hover: None,
            pointer: None,
        })
    }
}

/// Resolve library 48's bare resource name at the actual asset mount.
pub fn model_path(stem: &str, alternate_data: bool) -> Result<String> {
    ensure!(
        !stem.is_empty()
            && stem.len() <= 96
            && stem.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_'),
        "invalid CG resource stem"
    );
    let suffix = if alternate_data { "_S.PSB" } else { ".PSB" };
    Ok(format!("silky/data/{}{suffix}", stem.to_ascii_uppercase()))
}

/// Kimaten centers a CG at the negated, integer-truncated midpoint of
/// the four profile bounds. This is independent of the standing portrait pivot.
pub fn initial_placement(puppet: &ElunaPuppet) -> Result<[f32; 2]> {
    let center = |a: &str, b: &str| -> Result<f32> {
        let lo = puppet
            .pixel_marker(a)
            .with_context(|| format!("missing CG pixel marker {a}"))?;
        let hi = puppet
            .pixel_marker(b)
            .with_context(|| format!("missing CG pixel marker {b}"))?;
        ensure!(lo <= hi, "invalid CG pixel bounds {a}, {b}");
        Ok((-(lo + hi) * 0.5).trunc())
    };
    Ok([
        center("boundsLeft", "boundsRight")?,
        center("boundsTop", "boundsBottom")?,
    ])
}

pub(crate) struct Segment {
    pub pages: Vec<crate::story::Page>,
    pub stills: crate::room::recall::Stills,
    pub choices: std::collections::BTreeMap<usize, String>,
    pub boundary: Option<usize>,
    /// Selector 3 completes before the following dialogue (or the module end).
    pub dismissals: std::collections::BTreeMap<usize, Dismissal>,
}

// A single registered option returns to its caller and falls through after
// LIB 8 succeeds. Reject other dispatch shapes at this boundary.
fn single_choice(code: &[u8], start: Instruction<'_>, history: &[Instruction<'_>],
                 cursor: &[u8]) -> Option<String> {
    let [.., block, label, minus_one, zero, one, init, slot] = history else { return None };
    if !(block.op == 0x1a && label.op == 0x19 && minus_one.int(-1) && zero.int(0)
        && one.int(1) && init.op == 0x18 && slot.int(0)) { return None; }
    let mut scan = cursor;
    let mut next = || {
        let pc = code.len() - scan.len();
        instruction(code, pc, &mut scan).ok()
    };
    let text = next()?;
    if !matches!(text.op, 0x0a | 0x0b) || next()?.op != 0 { return None; }
    let dispatch = next()?;
    if usize::try_from(start.integer).ok()? != dispatch.pc || !dispatch.int(4) { return None; }
    for (op, arg) in [(0x32,10),(0x32,29),(0x18,0),(0x32,0),(0x17,0),(0x32,2),
                      (0x17,0),(0x32,8),(0x17,0),(0x32,18),(0x04,0),(0x32,-1),(0x42,0)] {
        let i = next()?;
        if i.op != op || i.integer != arg { return None; }
    }
    let branch = next()?;
    if branch.op != 0x14 || !next()?.int(-1) || next()?.op != 0 { return None; }
    let jump = next()?;
    if jump.op != 0x15 || jump.integer != branch.integer
        || usize::try_from(branch.integer).ok()? != next()?.pc { return None; }
    crate::story::decode(text.string, text.op == 0x0a).ok()
}

#[derive(Clone, Copy, Serialize)]
pub(crate) struct Dismissal {
    pub pc: usize,
    pub steps: u32,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct OpacityRamp {
    pub source_pc: usize,
    pub from: u8,
    pub to: u8,
    pub steps: u32,
    pub step: u32,
}

impl OpacityRamp {
    pub(crate) fn present(pc: usize) -> Self { Self::new(pc, 0, 255, 32) }

    pub fn new(source_pc: usize, from: u8, to: u8, steps: u32) -> Self {
        Self { source_pc, from, to, steps: steps.max(1), step: 0 }
    }

    pub(crate) fn advance_at(&mut self, clock: &mut crate::motion::EffectClock, now: u64, skip: bool) -> u8 {
        self.step = clock.advance(now, self.step, self.steps, skip);
        self.opacity()
    }

    // Script-only route fixtures supply one authored update per call.
    #[cfg(test)]
    pub(crate) fn advance(&mut self, skip: bool) -> u8 {
        let mut clock = crate::motion::EffectClock::default();
        clock.advance(0, self.step, self.steps, false);
        self.advance_at(&mut clock, if self.step == 0 { 0 } else { 17 }, skip)
    }

    pub(crate) fn opacity(&self) -> u8 {
        let start = i64::from(self.from);
        (start + (i64::from(self.to) - start) * i64::from(self.step) / i64::from(self.steps)) as u8
    }
}

impl Segment {
    pub(crate) fn load(storage: &dyn crysirror_core::service::ClientStorage, path: &str) -> Result<Self> {
        let bytes = crate::profile::read(storage, path, 1 << 20)?;
        let mut segment = if call_sites(&bytes)?.is_empty() {
            use crate::mes::{Module, machine::Library};
            let name = path.strip_prefix("silky/script/").context("unscoped recall script")?;
            let script = Module::parse(name, bytes)?;
            let data = crate::profile::read(storage, "silky/script/LIBLARY.LIB", 1 << 20)?;
            crate::profile::verify_bytes(&data, crate::profile::LIBRARY, "recall library")?;
            let library = Library::load(Module::parse("LIBLARY.LIB", data)?)?;
            crate::room::recall::project(&script, &library)?
        } else {
            opening_cg_pages(&bytes, alternate_data(storage)?)?
        };
        crate::story::load_mouth_curves(storage, &mut segment.pages)?;
        Ok(segment)
    }
}

/// Project the dialogue and CG commands up to the first unsupported script branch.
pub(crate) fn opening_cg_pages(module: &[u8], alternate: bool) -> Result<Segment> {
    use crate::profile::member;
    use crate::story::{Page, Scene, decode};
    let code = crate::profile::code(module)?;
    let authored_pages = u32::from_le_bytes(module[..4].try_into()?) as usize;
    let mut boundary = None;
    let sites = call_sites(module)?;
    ensure!(
        sites
            .iter()
            .any(|site| matches!(site.command, CgCommand::Load(_))),
        "recollection has no dynamic CG entry"
    );
    let mut next_call = sites.iter().peekable();
    let mut cursor = code;
    let mut pages = Vec::new();
    let mut choices = std::collections::BTreeMap::new();
    let mut dismissals = std::collections::BTreeMap::new();
    let mut scene = Scene {
        scale: 100,
        ..Scene::default()
    };
    let mut preceding = [Instruction::default(); 27];
    let mut standing = crate::story::StandingPlane::default();
    let mut lip_curve = None;
    let mut label = None;
    let mut text = String::new();
    let mut speaker = None;
    let mut voice = None;
    let mut effect = None;
    let mut stop_effect = false;
    while !cursor.is_empty() {
        let pc = code.len() - cursor.len();
        let token = instruction(code, pc, &mut cursor)?;
        let direct = next_call.next_if(|call| call.pc == pc).map(|call| &call.command);
        // LIB 20's outgoing branch calls 48/3 with 32 updates, before LIB 38.
        let command = direct.or_else(|| (token.op == 0x17 && crate::story::fades_out(&preceding, pc))
            .then_some(&CgCommand::Transition(32)));
        if let Some(command) = command {
            match command {
                CgCommand::Load(_) | CgCommand::Main(_) | CgCommand::Difference(_) | CgCommand::Present => {
                    if matches!(command, CgCommand::Load(_)) {
                        standing = Default::default();
                        lip_curve = None;
                    }
                    command.configure(&mut scene, pc, alternate)?;
                }
                CgCommand::Transition(ticks) => {
                    if scene.cg_load_pc.is_some() {
                        dismissals.insert(pages.len(), Dismissal { pc, steps: (*ticks).max(1) as u32 });
                        scene = Scene {
                            background: scene.background, music: scene.music, scale: 100,
                            ..Scene::default()
                        };
                    }
                }
            }
        }
        if scene.cg_load_pc.is_none() {
            standing.apply(code, token, &preceding, &mut scene)?;
        }
        let [.., arg, sub, system] = preceding;
        match token.op {
            0x1b => {
                let Some(option) = single_choice(code, token, &preceding, cursor) else {
                    boundary = Some(pc);
                    break;
                };
                let previous: &Page = pages.last().context("choice without preceding dialogue")?;
                ensure!(text.is_empty(), "unexpected dialogue before recall choice");
                let at = label.take().context("choice without label")?;
                choices.insert(pages.len(), option);
                pages.push(Page {
                    scene: scene.clone(), pc: at, text: previous.text.clone(), speaker: previous.speaker.clone(),
                    voice: None, effect: None, stop_effect: false, lip_curve: None, mouth: Vec::new(),
                });
            }
            0x19 => {
                if label.is_some() || usize::try_from(token.integer)? != pages.len() {
                    boundary = Some(label.unwrap_or(pc));
                    break;
                }
                label = Some(pc);
            }
            0x0a | 0x0b if label.is_some() => {
                text.push_str(&decode(token.string, token.op == 0x0a)?)
            }
            0x1c if token.integer == 0 && !text.is_empty() => text.push('\n'),
            0x33 if token.string.to_ascii_lowercase().ends_with(b".akb") => {
                scene.background = member(code, pc, "layer", ".AKB")?;
            }
            0x33 if scene.cg_load_pc.is_none() && scene.portrait.is_some()
                && token.string.to_ascii_lowercase().ends_with(b".csv") =>
            {
                lip_curve = Some(member(code, pc, "data", ".CSV")?);
            }
            0x33 if label.is_some() && token.string.first().is_some_and(|b| *b >= 0x80) => {
                speaker = Some(decode(token.string, false)?);
            }
            0x17 if system.op == 0x32 && system.integer == 13 && sub.op == 0x32 => {
                scene.music = Some(u8::try_from(sub.integer)?);
            }
            0x18 if system.op == 0x32 && sub.op == 0x32 => match (system.integer, sub.integer) {
                (15, 3) => scene.music = None,
                (16, 1) if arg.op == 0x33 => effect = Some(member(code, arg.pc, "effect", ".WAV")?),
                (16, 3) => stop_effect = true,
                (18, 5) if arg.op == 0x33 => voice = Some(member(code, arg.pc, "voice", ".OGG")?),
                (22, 3) if !text.is_empty() => {
                    ensure!(
                        !scene.background.is_empty()
                            && (scene.cg_load_pc.is_none()
                                || scene.pose.is_some() && scene.face.is_some()),
                        "incomplete CG state at {pc:#x}"
                    );
                    pages.push(Page {
                        pc: label.take().context("missing recall label")?,
                        scene: scene.clone(),
                        text: std::mem::take(&mut text),
                        speaker: speaker.take(),
                        voice: voice.take(),
                        effect: effect.take(),
                        stop_effect: std::mem::take(&mut stop_effect),
                        lip_curve: lip_curve.take(),
                        mouth: Vec::new(),
                    });
                }
                _ => {}
            },
            _ => {}
        }
        preceding.rotate_left(1);
        preceding[26] = token;
    }
    ensure!(
        !pages.is_empty(),
        "no supported dynamic CG dialogue segment"
    );
    if pages.len() == authored_pages {
        boundary = None;
    } else if boundary.is_none() {
        boundary = Some(code.len());
    }
    Ok(Segment { pages, choices, boundary, dismissals, stills: Default::default() })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_opacity_ramps_use_signed_integer_steps_and_can_finish_on_skip() {
        let mut hide = OpacityRamp::new(10, 255, 0, 32);
        let mut show = OpacityRamp::new(20, 0, 255, 32);
        let mut clock = crate::motion::EffectClock::default();
        let fading: Vec<_> = (0u64..32)
            .map(|i| hide.advance_at(&mut clock, (i * 1000).div_ceil(60), false))
            .collect();
        assert_eq!(&fading[..4], &[248, 240, 232, 224]);
        assert_eq!(&fading[28..], &[24, 16, 8, 0]);
        assert_eq!(show.advance_at(&mut clock, 900, false), 7);
        assert_eq!(show.advance_at(&mut clock, 900, true), 255);
        assert_eq!(show.step, 32);
        assert_eq!(OpacityRamp::new(30, 255, 0, 0).advance_at(&mut clock, 950, false), 0);
    }
    #[test]
    fn cg_data_family_reads_only_the_native_top_level_setting() -> Result<()> {
        let before = b"<Config><00><E-mote><DATA>1</DATA></E-mote></00></Config><!-- <E-mote><DATA>1</DATA></E-mote> -->";
        assert!(!alternate_data_setting(before)?);
        for (value, expected) in [("0", false), (" -00", false), (" +001", true),
            ("-12suffix", true), ("0x10", false), ("", false)] {
            let mut config = before.to_vec();
            config.extend_from_slice(format!("<E-mote><other/><DATA>{value}</DATA></E-mote>").as_bytes());
            assert_eq!(alternate_data_setting(&config)?, expected, "{value}");
        }
        Ok(())
    }
    #[test]
    fn group_sum_is_evaluated_and_unrelated_calls_do_not_load_resources() {
        let mut module = vec![0; 8];
        module.extend_from_slice(b"\x33example_0\0");
        for i in [0i32, 10, 38] {
            module.push(0x32);
            module.extend(i.to_be_bytes());
        }
        module.extend([0x34, 0x32, 0, 0, 0, 29, 0x18]);
        let pc = module.len() - 9;
        module.extend([0x32, 0, 0, 0, 2, 0x32, 0, 0, 0, 49, 0x32, 0, 0, 0, 29, 0x18]);
        assert_eq!(
            call_sites(&module).unwrap(),
            [Call {
                pc,
                command: CgCommand::Load("EXAMPLE_0".into())
            }]
        );
        assert_eq!(
            model_path("example_0", true).unwrap(),
            "silky/data/EXAMPLE_0_S.PSB"
        );
        assert!(model_path("../other", false).is_err());
    }

    #[test]
    fn recall_unlocks_are_native_bytes_and_do_not_use_the_gallery_bitset() {
        let mut save = vec![0; 14848];
        save[..11].copy_from_slice(b"flagini.mes");
        save[0x1090] = 255;
        save[0xfcc] = 1;
        assert_eq!(
            unlocks(&save, &[3101, 3102, 3103, 3104, 3105, 3106, 3107, 3108]).unwrap(),
            [false, false, false, true, false, false, false, false]
        );
        assert!(unlocks(&save[..14000], &[3101]).is_err());
    }

    #[test]
    #[ignore = "requires locally mounted native recall scripts"]
    fn installed_menu_dispatch_and_first_dynamic_dialogue() -> Result<()> {
        use std::{fs, path::PathBuf};
        let root = PathBuf::from(
            std::env::var_os("KIMATEN_SCENE_SCRIPTS").context("local recall scripts")?,
        );
        let modules = selection_modules(&fs::read(root.join("SCMODE.MES"))?)?;
        assert_eq!(modules.len(), 8);
        for path in modules {
            let module = path
                .strip_prefix("silky/script/")
                .context("scoped recall module")?;
            let bytes = fs::read(root.join(module))?;
            let sites = call_sites(&bytes)?;
            if sites.is_empty() {
                use crate::mes::{Module, machine::Library};
                assert_eq!(module, "KI_SCENE_06.MES");
                let script = Module::parse(module, bytes)?;
                let library = Library::load(Module::parse("LIBLARY.LIB", fs::read(root.join("LIBLARY.LIB"))?)?)?;
                let segment = crate::room::recall::project(&script, &library)?;
                assert_eq!(segment.pages.len(), 132);
                assert!(segment.boundary.is_none() && segment.choices.is_empty());
                assert!(segment.pages.iter().all(|page| page.scene.music == Some(17)
                    && page.scene.portrait.is_none() && page.scene.cg_load_pc.is_none()));
                assert_eq!(segment.pages.iter().filter(|page|page.voice.is_some()).count(), 50);
                for (index, stem) in [(0,"HG011300_00"), (5,"HG011300_10"), (8,"HG011300_20"),
                    (15,"HG011300_21"), (19,"HG011300_22"), (24,"HG011300_10"), (34,"HG011300_30"),
                    (45,"HG011300_31"), (58,"HG011300_33"), (79,"HG011300_43"), (85,"HG011300_41"),
                    (90,"HG011300_43"), (125,"BG009_02")] {
                    assert_eq!(segment.pages[index].scene.background, format!("silky/layer/{stem}.AKB"));
                }
                assert_eq!(segment.pages[0].pc, 0x2a5);
                assert_eq!(segment.pages[131].pc, 0x8233);
                assert_eq!(segment.pages[131].voice.as_deref(), Some("silky/voice/KT_A2965.OGG"));
                segment.stills.check_installed();
                continue;
            }
            match opening_cg_pages(&bytes, false) {
                Ok(segment) => {
                    let pages = segment.pages;
                    eprintln!(
                        "{module}: {} calls, {} dynamic dialogue pages",
                        sites.len(),
                        pages.len()
                    );
                    if module == "KI_SCENE_04.MES" {
                        assert_eq!(pages.len(), 181);
                        assert_eq!(pages[0].pc, 0x55a);
                        assert_eq!(pages[0].scene.cg_load_pc, Some(0x165));
                        assert_eq!(
                            pages[0].scene.portrait.as_deref(),
                            Some("silky/data/HG010800_0.PSB")
                        );
                        assert_eq!(pages[0].scene.pose, Some(0));
                        assert_eq!(pages[0].scene.face, Some(0));
                        assert!(pages[0].voice.is_some());
                    }
                }
                Err(error) => return Err(error),
            }
        }
        Ok(())
    }

    #[test]
    #[ignore = "requires the installed native recall scripts"]
    fn single_option_wait_preserves_the_following_cg_script() -> Result<()> {
        let root = std::env::var_os("KIMATEN_SCENE_SCRIPTS").context("local recall scripts")?;
        let path = std::path::Path::new(&root).join("KI_SCENE_02.MES");
        let bytes = std::fs::read(path)?;
        let segment = opening_cg_pages(&bytes, false)?;
        assert_eq!(segment.pages.len(), 482);
        assert!(segment.boundary.is_none());
        assert_eq!(segment.choices.keys().copied().collect::<Vec<_>>(), [81]);
        assert_eq!(segment.choices[&81].chars().count(), 5);
        assert_eq!(segment.pages[81].text, segment.pages[80].text);
        assert!(segment.pages[81].voice.is_none());
        assert_eq!(segment.pages[82].pc, 0x7e0d);
        assert!(segment.pages[82].scene.portrait.is_some());
        assert!(segment.pages[82].voice.is_some());
        let mut unsupported = bytes.clone();
        let base = bytes.len() - crate::profile::code(&bytes)?.len();
        // A nonzero slot is outside this single-option dispatch profile.
        unsupported[base + 0x7b17 + 4] = 1;
        let prefix = opening_cg_pages(&unsupported, false)?;
        assert_eq!(prefix.pages.len(), 81);
        assert_eq!(prefix.boundary, Some(0x7b1c));
        Ok(())
    }

    #[test]
    #[ignore = "requires the installed recall module in KIMATEN_SCENE_SCRIPTS"]
    fn cg_hide_reaches_the_authored_still_and_following_model() -> Result<()> {
        let root = std::env::var_os("KIMATEN_SCENE_SCRIPTS").context("local recall scripts")?;
        let bytes = std::fs::read(std::path::Path::new(&root).join("KI_SCENE_08.MES"))?;
        let segment = opening_cg_pages(&bytes, false)?;
        assert!(segment.pages.len() > 146);
        let first = segment.dismissals.get(&124).context("missing first CG hide")?;
        assert_eq!((first.pc, first.steps), (0xa5d2, 32));
        assert!(segment.pages[123].scene.portrait.as_deref().unwrap().ends_with("HG011500_2.PSB"));
        assert!(segment.pages[124].scene.cg_load_pc.is_none());
        assert!(segment.pages[124].scene.portrait.is_none());
        assert!(segment.pages[124].scene.background.ends_with("HG011500_32.AKB"));
        assert!(segment.pages[129].scene.portrait.as_deref().unwrap().ends_with("HG011500_4.PSB"));
        Ok(())
    }

    #[test]
    #[ignore = "requires the installed recall module in KIMATEN_SCENE_SCRIPTS"]
    fn recall_standing_prologue_reaches_the_authored_cg() -> Result<()> {
        let root = std::env::var_os("KIMATEN_SCENE_SCRIPTS").context("local recall scripts")?;
        let module = std::fs::read(std::path::Path::new(&root).join("KI_SCENE_03.MES"))?;
        let segment = opening_cg_pages(&module, false)?;
        assert!(segment.pages.len() >= 197);
        let first = &segment.pages[0];
        assert_eq!(first.pc, 0x50d);
        assert_eq!(first.scene.background, "silky/layer/BG004.AKB");
        assert_eq!(first.scene.portrait.as_deref(), Some("silky/data/TA20_H0813.PSB"));
        assert_eq!((first.scene.scale, first.scene.face, first.scene.pose, first.scene.idle),
                   (50, Some(1), Some(12), Some(172)));
        assert_eq!(first.scene.overlays, [Some(10), Some(7)]);
        assert_eq!(first.lip_curve.as_deref(), Some("silky/data/KT_A1808.CSV"));
        assert!(segment.pages[2].scene.portrait.is_none());
        let before = &segment.pages[205];
        let closeup = &segment.pages[206];
        assert_eq!(before.scene.portrait.as_deref(), Some("silky/data/TA00_H0007.PSB"));
        assert_eq!(closeup.pc, 0x16ea6);
        assert_eq!(closeup.scene.background, "silky/layer/HG010600_00.AKB");
        assert!(closeup.scene.portrait.is_none());
        assert!(closeup.lip_curve.is_none());
        assert!(segment.pages[207].scene.portrait.is_none());
        let first_cg = segment.pages.iter().position(|p| p.scene.cg_load_pc.is_some())
            .context("first CG following the standing prologue")?;
        assert_eq!(first_cg, 23);
        let page = &segment.pages[first_cg];
        assert_eq!(page.scene.portrait.as_deref(), Some("silky/data/HG010700_0.PSB"));
        assert_eq!((page.scene.scale, page.scene.overlays, page.scene.idle), (100, [None; 2], None));
        assert!(page.lip_curve.is_none());
        Ok(())
    }

    #[test]
    #[ignore = "requires the installed dynamic CG PSBs in KIMATEN_CG_MODELS"]
    fn native_closed_eye_draws_keep_their_empty_inclusion_scope() -> Result<()> {
        use std::{fs, path::PathBuf};
        let dir = PathBuf::from(std::env::var_os("KIMATEN_CG_MODELS").context("local CG models")?);
        let bytes = fs::read(dir.join("HG010200_2.PSB"))?;
        let mut player = ElunaPuppet::from_psb(
            &[&bytes],
            crysirror_puppet_eluna::emote_key_from_header(&bytes),
        )?;
        player.set_placement([0., 0.], 1.)?;
        player.crossfade_indexed_action(None, 0, 24., 1.)?;
        player.play_indexed_overlay(0)?;
        player.advance_windows_sdk_ms(0)?;
        let frame = player.frame_on_canvas([1280., 720.])?;
        frame.validate()?;
        let eyes: Vec<_> = frame
            .parts
            .iter()
            .filter(|p| p.id.starts_with("eye_L#") || p.id.starts_with("eye_R#"))
            .collect();
        assert_eq!(eyes.len(), 2);
        for eye in eyes {
            assert!(eye.visible && !eye.indices.is_empty());
            assert_eq!(eye.masks.len(), 1);
            assert!(frame.parts[eye.masks[0]].indices.is_empty());
            assert!(!eye.invert_mask);
        }
        Ok(())
    }
}
