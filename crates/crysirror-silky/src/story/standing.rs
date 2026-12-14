//! The installed library builds expression banks in two ways before calling
//! library 35. Both feed the same standing plane and group-40 controls.
use super::{Instruction, Scene};
use crate::profile::member;
use anyhow::{Context, Result, ensure};

#[derive(serde::Serialize, serde::Deserialize)]
pub(crate) struct StandingModels {
    banks: [String; 2],
    face: usize,
    arm: Option<usize>,
    blush: usize,
}

impl StandingModels {
    pub(crate) fn active_bank(&self) -> usize { usize::from(self.face >= 8) }
    pub(crate) fn arm_overlay(&self, bank: usize) -> Option<usize> {
        self.arm.map(|arm| arm + if bank == 1 { 9 } else { 10 })
    }
    pub(crate) fn banks(&self) -> &[String; 2] { &self.banks }
    pub(crate) fn uses(&self, banks: &[String; 2]) -> bool { self.banks == *banks }
    pub(crate) fn cue_expression(&mut self, face: i32, blush: i32) -> Result<()> {
        if self.face != usize::try_from(face)? { self.expression(face, blush.max(0))?; }
        Ok(())
    }
    pub(crate) fn validate(&self) -> Result<()> {
        ensure!(self.face < 14 && self.blush <= 1 && self.arm.is_none_or(|a| a < 3), "invalid saved standing expression");
        for bank in &self.banks {
            crate::profile::check_asset(bank, "data", ".PSB")?;
        }
        Ok(())
    }
    pub(crate) fn new(banks: [String;2]) -> Self {
        Self {banks,face:0,arm:None,blush:0}
    }
    pub(crate) fn expression(&mut self, face:i32, blush:i32)->Result<()> {
        ensure!((0..14).contains(&face) && (0..=1).contains(&blush), "unsupported standing face or blush");
        self.face=face as usize;self.blush=blush as usize;
        Ok(())
    }
    pub(crate) fn arm(&mut self, arm:i32)->Result<()> {
        ensure!((0..3).contains(&arm),"unsupported standing arm");
        self.arm=Some(arm as usize);Ok(())
    }
    pub(crate) fn publish(&self, scene: &mut Scene) {
        let second = self.face >= 8;
        scene.portrait = Some(self.banks[usize::from(second)].clone());
        scene.face = Some(if second { self.face - 7 } else { self.face });
        scene.overlays = [
            self.arm_overlay(usize::from(second)),
            Some(self.blush + if second { 7 } else { 8 }),
        ];
    }
}

/// Library 7 writes stem + the selected bank suffix to global 8. The caller
/// appends ".psb" and stores the result in a temporary before calling 35.
fn bank_assignment(code: &[Instruction<'_>]) -> Result<(i32, String)> {
    let [bank, stem, lib, call, result, get, ext, add, slot, store] = code else {
        anyhow::bail!("incomplete standing bank expression")
    };
    ensure!(
        bank.op == 0x32
            && stem.op == 0x33
            && lib.int(7)
            && call.op == 0x17
            && result.int(8)
            && get.op == 0x04
            && ext.op == 0x33
            && ext.string.eq_ignore_ascii_case(b".psb")
            && add.op == 0x34
            && slot.op == 0x32
            && store.op == 0x0f,
        "unsupported standing bank expression"
    );
    ensure!(
        !stem.string.is_empty()
            && stem.string.len() <= 96
            && stem
                .string
                .iter()
                .all(|c| c.is_ascii_alphanumeric() || *c == b'_'),
        "invalid standing resource stem"
    );
    let stem = std::str::from_utf8(stem.string)?.to_ascii_uppercase();
    let suffix = if bank.integer == 0 { "H0007" } else { "H0813" };
    Ok((slot.integer, format!("silky/data/{stem}_{suffix}.PSB")))
}

fn load_args(code: &[u8], previous: &[Instruction<'_>]) -> Result<(u8, [String; 2])> {
    if let [.., scale, plane, second, first, _] = previous
        && scale.op == 0x32
        && plane.int(0)
        && first.op == 0x33
        && second.op == 0x33
    {
        return Ok((
            u8::try_from(scale.integer)?,
            [
                member(code, first.pc, "data", ".PSB")?,
                member(code, second.pc, "data", ".PSB")?,
            ],
        ));
    }
    let (assignments, [scale, plane, second, read_second, first, read_first, _]) = previous
        .split_last_chunk::<7>()
        .context("missing standing plane operands")?;
    let assignments = assignments
        .last_chunk::<20>()
        .context("missing assembled standing banks")?;
    ensure!(
        scale.op == 0x32
            && plane.int(0)
            && first.op == 0x32
            && second.op == 0x32
            && read_first.op == 0x05
            && read_second.op == 0x05,
        "unsupported standing plane operands"
    );
    let stores = [
        bank_assignment(&assignments[..10])?,
        bank_assignment(&assignments[10..])?,
    ];
    let resolve = |slot| {
        stores
            .iter()
            .rev()
            .find(|(key, _)| *key == slot)
            .map(|(_, path)| path.clone())
            .context("unresolved standing bank temporary")
    };
    Ok((
        u8::try_from(scale.integer)?,
        [resolve(first.integer)?, resolve(second.integer)?],
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fade_dispatch_only_dismisses_standing_on_a_taken_outgoing_fade() {
        let ins = |op, integer| Instruction { op, integer, ..Default::default() };
        for (name, arm, mode, expected) in [
            (b"fo", b"fo", 1, true), (b"fo", b"wo", 2, false),
            (b"fi", b"fo", 1, false), (b"fi", b"fi", 0, false),
            (b"wo", b"wo", 2, true), (b"wi", b"wi", 0, false),
        ] {
            let mut code = [ins(0x33, 0), ins(0x33, 0), ins(0x42, 0), ins(0x14, 90),
                ins(0x32, mode), ins(0x32, 19)];
            code[0].string = name;
            code[1].string = arm;
            assert_eq!(fades_out(&code, 89), expected);
        }
    }

    #[test]
    fn generated_banks_use_the_named_temporaries_and_confine_resource_names() {
        let op = |op| Instruction {
            op,
            ..Default::default()
        };
        let int = |n| Instruction {
            integer: n,
            ..op(0x32)
        };
        let string = |s| Instruction {
            string: s,
            ..op(0x33)
        };
        let store = |bank, stem, slot| {
            [
                int(bank),
                string(stem),
                int(7),
                op(0x17),
                int(8),
                op(0x04),
                string(b".psb"),
                op(0x34),
                int(slot),
                op(0x0f),
            ]
        };
        let mut history = store(1, b"second", 4).to_vec();
        history.extend(store(0, b"first", 9));
        history.extend([int(80), int(0), int(4), op(0x05), int(9), op(0x05), int(35)]);
        let (scale, banks) = load_args(&[], &history).unwrap();
        assert_eq!(scale, 80);
        assert_eq!(
            banks,
            ["silky/data/FIRST_H0007.PSB", "silky/data/SECOND_H0813.PSB"]
        );
        history[24] = int(5);
        assert!(load_args(&[], &history).is_err());
        assert!(bank_assignment(&store(0, b"../name", 1)).is_err());
    }
}

#[derive(Default)]
pub(crate) struct StandingPlane(Option<StandingModels>);

// LIB 19 supplies the default duration and calls LIB 20. Its fade-in arm
// returns before LIB 38; both fade-out arms run the standing-plane dismissal.
// The caller emits all four string comparisons, including the untaken arms.
pub(crate) fn fades_out(previous: &[Instruction<'_>], pc: usize) -> bool {
    let [.., left, right, compare, jump, mode, library] = previous else { return false };
    if !(mode.int(1) || mode.int(2)) {
        return false;
    }
    if library.int(19) && left.op == 0x33 && right.op == 0x33
        && compare.op == 0x42 && jump.op == 0x14
        && usize::try_from(jump.integer).is_ok_and(|target| target > pc)
    {
        return left.string == right.string;
    }
    library.int(20) && jump.op == 0x32
}

impl StandingPlane {
    pub(crate) fn apply(
        &mut self,
        code: &[u8],
        ins: Instruction<'_>,
        previous: &[Instruction<'_>],
        scene: &mut Scene,
    ) -> Result<()> {
        let [
            ..,
            extra,
            value,
            plane,
            kind,
            family,
            selector,
            expression,
            call,
        ] = previous
        else {
            anyhow::bail!("short standing instruction history")
        };
        if ins.op == 0x17 && call.int(35) {
            let (scale, banks) = load_args(code, previous)?;
            scene.scale = scale;
            scene.pose = None;
            scene.idle = None;
            scene.pose_pc = None;
            scene.idle_pc = None;
            let model = StandingModels::new(banks);
            model.publish(scene);
            self.0 = Some(model);
        } else if ins.op == 0x17 && (call.int(38) || call.int(39) || fades_out(previous, ins.pc)) {
            self.0 = None;
            scene.portrait = None;
        } else if ins.op == 0x18
            && call.int(29)
            && expression.op == 0x34
            && selector.int(30)
            && family.int(10)
            && kind.op == 0x32
            && plane.op == 0x32
            && value.op == 0x32
        {
            match kind.integer {
                1 if extra.int(0) => {
                    if let Some(model) = &mut self.0 {
                        ensure!(
                            (0..14).contains(&plane.integer) && (0..=1).contains(&value.integer),
                            "unsupported standing face or blush at {:#x}",
                            ins.pc
                        );
                        model.face = plane.integer as usize;
                        model.blush = value.integer as usize;
                        model.publish(scene);
                    }
                }
                13 if plane.int(0) => {
                    scene.idle = usize::try_from(value.integer).ok();
                    scene.idle_pc = Some(ins.pc);
                }
                14 if plane.int(0) => {
                    if let Some(model) = &mut self.0 {
                        ensure!(
                            (0..3).contains(&value.integer),
                            "unsupported standing arm at {:#x}",
                            ins.pc
                        );
                        model.arm = Some(value.integer as usize);
                        model.publish(scene);
                    }
                }
                15 if plane.int(0) => {
                    scene.pose = usize::try_from(value.integer).ok();
                    scene.pose_pc = Some(ins.pc);
                    scene.idle = None;
                    scene.idle_pc = None;
                }
                _ => {}
            }
        }
        Ok(())
    }
}
