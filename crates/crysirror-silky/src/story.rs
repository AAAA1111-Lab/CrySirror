//! Straight-line MES execution profile up to the first room-action dispatch.
use super::mes::{Instruction, Module};
use super::profile::{dimensions, member, read, scenarios};
use anyhow::{Context, Result, ensure};
use crysirror_core::service::ClientStorage;
use encoding_rs::SHIFT_JIS;

/// Label 142 starts the investigation controller and contains no dialogue.
pub const MESSAGES: usize = 142;
pub const APARTMENT_MESSAGES: usize = 28;

#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize, PartialEq)]
pub struct Scene {
    pub background: String,
    pub music: Option<u8>,
    pub portrait: Option<String>,
    pub pose: Option<usize>,
    pub idle: Option<usize>,
    /// MES command PCs distinguish a new request for the same timeline.
    pub pose_pc: Option<usize>,
    pub idle_pc: Option<usize>,
    pub face: Option<usize>,
    /// Dynamic CG object creation and difference-setting operations, if this
    /// page comes from group 48. Each load starts an independent SDK player.
    pub cg_load_pc: Option<usize>,
    pub cg_present_pc: Option<usize>,
    pub cg_face_pc: Option<usize>,
    /// Parallel SDK tracks for the arm and blush slots on the selected model.
    pub overlays: [Option<usize>; 2],
    pub scale: u8,
    /// Standing plane from group 40. Opening and Viewer use plane zero.
    #[serde(default)]
    pub(crate) standing_plane: u8,
    /// Native group 40/8 adds these logical pixels to the current plane origin.
    #[serde(default)]
    pub(crate) standing_offset: [i32; 2],
}

impl Scene {
    pub(crate) fn standing_x(&self) -> f32 {
        self.standing_offset[0] as f32 + match self.standing_plane {
            1 => -400.,
            2 | 3 => 400.,
            _ => 0.,
        }
    }
    /// Story and Viewer create these standing models about the same scaled pivot.
    pub fn model_origin_y(&self) -> f32 {
        let scale = f32::from(self.scale) / 100.;
        self.standing_offset[1] as f32 + super::profile::CANVAS[1] as f32 * 0.5 + ((1. - scale) * -50. + scale * 400.).trunc()
    }
}

mod standing;
pub(crate) use standing::{StandingModels, StandingPlane, fades_out};

#[derive(serde::Serialize, serde::Deserialize)]
pub struct Page {
    pub scene: Scene,
    pub voice: Option<String>,
    pub(crate) lip_curve: Option<String>,
    pub mouth: Vec<f32>,
    pub effect: Option<String>,
    pub stop_effect: bool,
    pub pc: usize,
    pub text: String,
    pub speaker: Option<String>,
}

pub struct Opening {
    pub(crate) script: Module,
    pub cards: Vec<String>,
    pub pages: Vec<Page>,
}

pub(crate) fn decode(bytes: &[u8], compact: bool) -> Result<String> {
    let mut sjis = Vec::with_capacity(bytes.len() * 2);
    let mut iter = bytes.iter().copied();
    while let Some(c) = iter.next() {
        match c {
            0x01..=0x53 if compact => sjis.extend([0x82, 0x9e + c]),
            0x81..=0x9f | 0xe0..=0xfc => {
                let tail = iter.next().context("truncated Shift-JIS pair")?;
                sjis.extend([c, tail]);
            }
            _ => sjis.push(c),
        }
    }
    SHIFT_JIS
        .decode_without_bom_handling_and_without_replacement(&sjis)
        .map(|s| s.into_owned())
        .context("invalid Silky Shift-JIS")
}

fn opening_pages(module: &Module, start: usize) -> Result<Vec<Page>> {
    let boundary = module.label(MESSAGES)?;
    let code = module.code();
    let mut next_pc = start;
    let mut pages = Vec::with_capacity(MESSAGES);
    let mut scene = Scene::default();
    let mut standing = StandingPlane::default();
    let mut prev = [Instruction::default(); 8];
    let mut next_label = None;
    let mut speaker = None;
    let mut voice = None;
    let mut lip_curve = None;
    let mut effect = None;
    let mut stop_effect = false;
    let mut text = String::new();
    while next_pc < boundary {
        let pc = next_pc;
        let (ins, end) = module.fetch(pc)?;
        next_pc = end;
        let [.., b, c, d] = prev;
        standing.apply(code, ins, &prev, &mut scene)?;
        match ins.op {
            0x19 => {
                ensure!(
                    next_label.is_none()
                        && ins.integer == pages.len() as i32
                        && pc == module.label(pages.len())?,
                    "unexpected opening branch at {pc:#x}"
                );
                next_label = Some(pc);
            }
            0x0a | 0x0b => text.push_str(&decode(ins.string, ins.op == 10)?),
            0x1c if ins.integer == 0 && !text.is_empty() => text.push('\n'),
            0x33 if ins.string.to_ascii_lowercase().ends_with(b".akb") => {
                scene.background = member(code, pc, "layer", ".AKB")?;
            }
            0x33 if ins.string.to_ascii_lowercase().ends_with(b".csv") => {
                lip_curve = Some(member(code, pc, "data", ".CSV")?);
            }
            0x33 if ins.string.first().is_some_and(|c| *c >= 0x80) && next_label.is_some() => {
                speaker = Some(decode(ins.string, false)?);
            }
            0x17 if d.op == 50 && d.integer == 13 && c.op == 50 => {
                scene.music = Some(u8::try_from(c.integer)?);
            }
            0x18 if d.op == 50 && c.op == 50 => match (d.integer, c.integer) {
                (15, 3) => scene.music = None,
                (16, 1) if b.op == 51 => effect = Some(member(code, b.pc, "effect", ".WAV")?),
                (16, 3) => stop_effect = true,
                (18, 5) if b.op == 51 => voice = Some(member(code, b.pc, "voice", ".OGG")?),
                (22, 3) if !text.is_empty() => {
                    ensure!(!scene.background.is_empty(), "opening without a background");
                    pages.push(Page {
                        pc: next_label.take().context("text without label")?,
                        text: std::mem::take(&mut text),
                        speaker: speaker.take(),
                        scene: scene.clone(),
                        voice: voice.take(),
                        lip_curve: lip_curve.take(),
                        mouth: Vec::new(),
                        effect: effect.take(),
                        stop_effect: std::mem::take(&mut stop_effect),
                    });
                }
                _ => {}
            },
            _ => {}
        }
        prev.rotate_left(1);
        prev[7] = ins;
    }
    ensure!(
        pages.len() == MESSAGES && next_label.is_none(),
        "incomplete pre-investigation narration"
    );
    Ok(pages)
}

pub(crate) fn parse_mouth_curve(bytes: &[u8]) -> Result<Vec<f32>> {
    let mut values = Vec::new();
    for token in std::str::from_utf8(bytes)?.trim().split(',') {
        let sample: f32 = token.trim().parse()?;
        ensure!(
            sample.is_finite() && values.len() < 7200,
            "invalid voice curve"
        );
        values.push(sample);
    }
    Ok(values)
}

pub(crate) fn load_mouth_curves(storage: &dyn ClientStorage, pages: &mut [Page]) -> Result<()> {
    for page in pages {
        if let Some(path) = page.lip_curve.take() {
            let bytes = read(storage, &path, 128 << 10)?;
            page.mouth = parse_mouth_curve(&bytes)?;
        }
    }
    Ok(())
}

impl Opening {
    pub fn load(storage: &dyn ClientStorage, main: &[u8]) -> Result<Self> {
        let opening = member(main, 0xdb0, "script", ".MES")?;
        let module = scenarios::load(storage, &opening)?;
        ensure!(module.name() == scenarios::OPENING, "unexpected Silky opening module");
        let code = module.code();
        let cards = [0x21d, 0x426, 0x564, 0x7a1]
            .into_iter()
            .map(|pc| member(code, pc, "layer", ".AKB"))
            .collect::<Result<Vec<_>>>()?;
        let background = member(code, 0x91e, "layer", ".AKB")?;
        for asset in cards.iter().chain(std::iter::once(&background)) {
            ensure!(
                dimensions(storage, asset)? == [1280, 720],
                "opening canvas mismatch"
            );
        }
        let mut pages = opening_pages(&module, 0x91e)?;
        load_mouth_curves(storage, &mut pages)?;
        Ok(Self { cards, pages, script: module })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn voice_curve_preserves_signed_samples_and_rejects_invalid_values() {
        assert_eq!(
            parse_mouth_curve(b"+0.0, -1.0, 4.5\r\n").unwrap(),
            [0., -1., 4.5]
        );
        assert!(parse_mouth_curve(b"0,NaN").is_err());
        assert!(parse_mouth_curve(b"0,,3").is_err());
    }

    #[test]
    fn post_message_cues_belong_to_the_following_line() {
        let mut code = Vec::new();
        let mut labels = vec![0; 8];
        let offset =
            |table: &mut Vec<u8>, code: &[u8]| table.extend((code.len() as u32).to_le_bytes());
        let integer = |code: &mut Vec<u8>, n: i32| {
            code.push(50);
            code.extend(n.to_be_bytes());
        };
        let portrait_command = |code: &mut Vec<u8>, args: &[i32]| {
            for &arg in args.iter().chain(&[10, 30]) {
                integer(code, arg);
            }
            code.push(0x34);
            integer(code, 29);
            code.push(24);
        };
        code.extend(b"\x33bg.akb\0");
        for i in 0..MESSAGES {
            offset(&mut labels, &code);
            code.push(25);
            code.extend((i as u32).to_be_bytes());
            code.extend(b"\x0bTest\0");
            integer(&mut code, 3);
            integer(&mut code, 22);
            code.push(24);
            if i == 0 {
                code.extend(b"\x33next.akb\0\x33chime.wav\0");
                integer(&mut code, 1);
                integer(&mut code, 16);
                code.push(24);
                integer(&mut code, 7);
                integer(&mut code, 13);
                code.push(23);
                integer(&mut code, 50);
                integer(&mut code, 0);
                code.extend(b"\x33secondary.psb\0\x33primary.psb\0");
                integer(&mut code, 35);
                code.push(23);
                for (kind, index) in [(14, 2), (15, 31), (13, 168)] {
                    portrait_command(&mut code, &[index, 0, kind]);
                }
            } else if i == 1 {
                portrait_command(&mut code, &[2, 0, 15]);
                portrait_command(&mut code, &[0, 1, 9, 1]);
                portrait_command(&mut code, &[1, 0, 14]);
            } else if i == 2 {
                portrait_command(&mut code, &[0, 0, 0, 1]);
                portrait_command(&mut code, &[2, 0, 15]);
            }
        }
        offset(&mut labels, &code);
        code.push(0x19);
        code.extend((MESSAGES as u32).to_be_bytes());
        labels[..4].copy_from_slice(&((MESSAGES + 1) as u32).to_le_bytes());
        labels.extend(code);
        let module = Module::parse("synthetic opening", labels).unwrap();
        let pages = opening_pages(&module, 0).unwrap();
        assert_eq!(pages[0].scene.background, "silky/layer/BG.AKB");
        assert!(pages[0].effect.is_none());
        assert_eq!(pages[1].effect.as_deref(), Some("silky/effect/CHIME.WAV"));
        assert_eq!(pages[1].scene.background, "silky/layer/NEXT.AKB");
        assert_eq!(pages[1].scene.music, Some(7));
        // The native load starts the first face. Subcommand 14 changes arms.
        assert_eq!(pages[1].scene.face, Some(0));
        assert_eq!(pages[1].scene.model_origin_y(), 535.);
        assert_eq!(pages[1].scene.portrait.as_deref(), Some("silky/data/PRIMARY.PSB"));
        assert_eq!(pages[1].scene.overlays, [Some(12), Some(8)]);
        assert_eq!(
            (pages[1].scene.pose, pages[1].scene.idle),
            (Some(31), Some(168))
        );
        assert_eq!((pages[2].scene.pose, pages[2].scene.idle), (Some(2), None));
        assert!(pages[2].effect.is_none());
        assert_eq!(pages[2].scene.music, Some(7));
        assert_eq!(pages[2].scene.portrait.as_deref(), Some("silky/data/SECONDARY.PSB"));
        assert_eq!(pages[2].scene.face, Some(2));
        assert_eq!(pages[2].scene.overlays, [Some(10), Some(8)]);
        assert_eq!(pages[3].scene.portrait.as_deref(), Some("silky/data/PRIMARY.PSB"));
        assert_eq!(pages[3].scene.face, Some(0));
        assert_eq!(pages[3].scene.overlays, [Some(11), Some(8)]);
        assert_eq!(pages[2].scene.pose, pages[3].scene.pose);
        assert_ne!(pages[2].scene.pose_pc, pages[3].scene.pose_pc);
        assert_eq!(pages[3].scene.pose_pc, pages[4].scene.pose_pc);
    }
    #[test]
    fn compact_kana_does_not_expand_a_double_byte_trail() {
        assert_eq!(
            decode(&[0x28, 2, 0x4b, 0x81, 0x41], true).unwrap(),
            "とある、"
        );
        assert_eq!(decode(b"ABC", false).unwrap(), "ABC");
        assert!(decode(&[0x82], true).is_err());
    }
}
