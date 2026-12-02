// SPDX-License-Identifier: MPL-2.0
//! Windows x64 scalar stack words and nonvolatile register saves, addressed
//! relative to RSP at entry. Qword saves remain opaque to scalar reads.
use super::{Architecture, Decoder, Expression, Primitive, StaticSignature};
use anyhow::{Context, Result, ensure};
use std::collections::BTreeMap;

#[derive(Clone, Default)]
pub(super) struct Stack {
    words: BTreeMap<i64, Expression>,
    spills: BTreeMap<i64, SavedValue>,
    top: i64,
}

#[derive(Clone)]
struct SavedValue {
    scalar: Option<Expression>,
    low: Option<Expression>,
    pointer: Option<super::class_access::Pointer>,
}

fn intersects(a: i64, n: i64, b: i64, m: i64) -> bool {
    a < b + m && b < a + n
}

impl Stack {
    pub(super) fn new(arch: Architecture, sig: &StaticSignature) -> Result<Self> {
        let mut stack = Self::default();
        if arch == Architecture::Amd64 {
            // Return address at zero, caller-provided home slots at +8..+39,
            // fifth argument at +40, followed by eight-byte argument slots.
            stack.top = 8 + 8 * sig.parameters.len().max(4) as i64;
            for (index, &ty) in sig.parameters.iter().enumerate().skip(4) {
                ensure!(ty != Primitive::Void, "void AMD64 parameter");
                if ty != Primitive::Bool {
                    stack
                        .words
                        .insert(8 + 8 * index as i64, Expression::argument(index));
                }
            }
        }
        Ok(stack)
    }

    pub(super) fn read(&self, address: i64) -> Result<Expression> {
        self.words
            .get(&address)
            .cloned()
            .context("undefined AMD64 stack dword")
    }

    pub(super) fn release(&mut self, depth: u32) {
        self.words
            .retain(|&address, _| address >= -i64::from(depth));
        self.spills
            .retain(|&address, _| address >= -i64::from(depth));
    }
}

impl Decoder<'_> {
    pub(super) fn stack_move(&mut self, first: u8) -> Result<bool> {
        let mut pos = self.pc;
        let wide = matches!(first, 0x48 | 0x4c);
        let (op, ext) = if matches!(first, 0x40 | 0x44 | 0x48 | 0x4c) {
            let Some(&op) = self.input.get(pos) else {
                return Ok(false);
            };
            pos += 1;
            (op, usize::from(first & 4) * 2)
        } else {
            (first, 0)
        };
        if !matches!(op, 0x8b | 0x89 | 0xc7) {
            return Ok(false);
        }
        let Some(&m) = self.input.get(pos) else {
            return Ok(false);
        };
        if m >> 6 == 3 || m & 7 != 4 || self.input.get(pos + 1) != Some(&0x24) {
            return Ok(false);
        }
        let reg = usize::from(m >> 3 & 7) + ext;
        ensure!(
            op != 0xc7 || (reg == 0 && !wide),
            "unknown AMD64 immediate store"
        );
        self.pc = pos + 2;
        let disp = match m >> 6 {
            0 => 0,
            1 => i32::from(self.byte()? as i8),
            2 => self.imm32()?,
            _ => unreachable!(),
        };
        let address = i64::from(disp) - i64::from(self.stack_bytes);
        let width = if wide { 8 } else { 4 };
        ensure!(
            disp >= 0
                && address % width == 0
                && address + width <= self.win_stack.top
                && !intersects(address, width, 0, 8),
            "AMD64 stack access outside frame"
        );
        ensure!(
            !self.saved.iter().any(|(depth, _, _)| intersects(
                address,
                width,
                -i64::from(*depth),
                8
            )),
            "AMD64 stack access aliases a pushed register"
        );
        if wide {
            self.nonvolatile_move(op, reg, address)?;
            return Ok(true);
        }
        ensure!(
            !self
                .frame_saves
                .iter()
                .any(|(slot, _)| intersects(address, width, *slot, 8)),
            "AMD64 dword aliases a qword register save"
        );
        if op == 0x8b {
            self.write(reg, self.win_stack.read(address)?)?;
        } else {
            let value = if op == 0xc7 {
                Expression::constant(self.imm32()?)
            } else {
                self.read(reg)?
            };
            self.win_stack.words.insert(address, value);
        }
        Ok(true)
    }

    fn nonvolatile_move(&mut self, op: u8, reg: usize, address: i64) -> Result<()> {
        ensure!(
            matches!(reg, 3 | 5..=7 | 12..=15),
            "unsupported AMD64 qword stack register"
        );
        if op == 0x8b {
            let saved = self
                .frame_saves
                .iter()
                .position(|&s| s == (address, reg))
                .context("AMD64 qword reload has no matching register save")?;
            let value = self
                .win_stack
                .spills
                .remove(&address)
                .context("AMD64 register save was discarded or clobbered by a call")?;
            self.regs[reg] = value.scalar;
            self.low[reg] = value.low;
            self.pointers[reg] = value.pointer;
            self.frame_saves.swap_remove(saved);
        } else {
            ensure!(
                !self
                    .frame_saves
                    .iter()
                    .any(|&(slot, r)| reg == r || intersects(slot, 8, address, 8)),
                "overlapping AMD64 qword register saves"
            );
            ensure!(
                !self
                    .win_stack
                    .words
                    .keys()
                    .any(|at| intersects(*at, 4, address, 8)),
                "AMD64 qword save aliases a live dword stack slot"
            );
            self.win_stack.spills.insert(
                address,
                SavedValue {
                    scalar: self.regs[reg].clone(),
                    low: self.low[reg].clone(),
                    pointer: self.pointers[reg],
                },
            );
            self.frame_saves.push((address, reg));
        }
        Ok(())
    }

    // A callee can overwrite the entire home area and its caller-provided
    // argument slots. Values retained in the caller's higher locals survive.
    pub(super) fn clobber_outgoing(&mut self, args: usize) {
        let start = -i64::from(self.stack_bytes);
        let end = start + 8 * args.max(4) as i64;
        self.win_stack
            .words
            .retain(|&addr, _| !intersects(addr, 4, start, end - start));
        self.win_stack
            .spills
            .retain(|&addr, _| !intersects(addr, 8, start, end - start));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        clr::Value,
        native_image::{CallTarget, ImageRuntime, lift_for, lift_linked},
    };
    use anyhow::bail;

    fn signature() -> StaticSignature {
        StaticSignature {
            parameters: vec![Primitive::I32],
            result: Primitive::I32,
        }
    }

    #[test]
    fn saved_nonvolatiles_survive_a_call_and_restore_in_frame_order() -> Result<()> {
        let sig = signature();
        let mut vm = ImageRuntime::new(Default::default());
        let leaf = lift_for(
            Architecture::Amd64,
            &[0x8b, 0xc1, 0xc3],
            0x400000,
            0x1100,
            &sig,
        )?;
        let leaf = vm.install(&sig, leaf, |_, _| bail!("unexpected image access"))?;
        // Save RBX/RSI/RDI exactly as RG.Setup does (two incoming homes
        // and one local slot). These three lie outside the nested call's home.
        let mut body = vec![
            0x48, 0x83, 0xec, 0x28, 0x48, 0x89, 0x5c, 0x24, 0x30, 0x48, 0x89, 0x74, 0x24, 0x38,
            0x48, 0x89, 0x7c, 0x24, 0x20, 0x89, 0xcb, 0x89, 0xce, 0x89, 0xcf, 0xe8,
        ];
        let end = 0x1000 + body.len() as i32 + 4;
        body.extend((0x1100i32 - end).to_le_bytes());
        body.extend([
            0x03, 0xc3, 0x03, 0xc6, 0x03, 0xc7, 0x48, 0x8b, 0x7c, 0x24, 0x20, 0x48, 0x8b, 0x74,
            0x24, 0x38, 0x48, 0x8b, 0x5c, 0x24, 0x30, 0x48, 0x83, 0xc4, 0x28, 0xc3,
        ]);
        let f = lift_linked(
            Architecture::Amd64,
            &body,
            0x400000,
            0x1000,
            &sig,
            &mut |target, _| {
                ensure!(target == 0x401100, "wrong leaf");
                Ok(CallTarget {
                    method: leaf.clone(),
                    signature: sig.clone(),
                })
            },
        )?;
        let f = vm.install(&sig, f, |_, _| bail!("unexpected image access"))?;
        assert_eq!(vm.invoke(f, &[Value::I32(17)])?, Some(Value::I32(68)));
        Ok(())
    }

    #[test]
    #[ignore = "requires ROOM_GIRL_ROOT"]
    fn installed_display_setter_frames_save_before_and_restore_after_allocation() -> Result<()> {
        use std::{fs, path::PathBuf};
        let path = PathBuf::from(std::env::var_os("ROOM_GIRL_ROOT").context("ROOM_GIRL_ROOT")?);
        let bytes = fs::read(path.join("GameAssembly.dll"))?;
        let image = crysirror_resource::pe::PeData::parse(&bytes)?;
        let sig = signature();
        let mut vm = ImageRuntime::new(Default::default());
        for (entry, restore) in [
            (0x2835df0, 0x2835e25),
            (0x2835e40, 0x2835e75),
            (0x2835e90, 0x2835ec3),
        ] {
            // Test the installed save/allocation and deallocation/restore
            // spans only. The icall and indirect tailcall are outside this
            // frame test. Consume the incoming scalar in two saved registers.
            let mut body = image.rva_slice(entry, 10)?.to_vec();
            body.extend([0x89, 0xcb, 0x89, 0xcf, 0x8b, 0xc3, 0x03, 0xc7]);
            body.extend(image.rva_slice(restore, 10)?);
            body.push(0xc3);
            let body = lift_for(Architecture::Amd64, &body, 0, 0, &sig)?;
            let handle = vm.install(&sig, body, |_, _| bail!("unexpected image access"))?;
            assert_eq!(vm.invoke(handle, &[Value::I32(19)])?, Some(Value::I32(38)));
        }
        Ok(())
    }

    #[test]
    fn qword_saves_reject_aliases_lost_homes_and_unmatched_restores() -> Result<()> {
        let sig = signature();
        let mut vm = ImageRuntime::new(Default::default());
        let leaf = lift_for(Architecture::Amd64, &[0x8b, 0xc1, 0xc3], 0, 0, &sig)?;
        let leaf = vm.install(&sig, leaf, |_, _| bail!("unexpected image access"))?;
        for (middle, err) in [
            (&[0x89, 0x4c, 0x24, 0x24][..], "dword aliases"), // high half
            (&[0x48, 0x89, 0x74, 0x24, 0x20], "overlapping AMD64"),
            (&[0x48, 0x8b, 0x74, 0x24, 0x20], "no matching register save"),
            (&[0x48, 0x8b, 0x5c, 0x24, 0x28], "outside frame"), // return address
            (
                &[0x48, 0x83, 0xc4, 0x28, 0xc3],
                "unbalanced native stack at return",
            ),
        ] {
            let mut body = vec![0x48, 0x83, 0xec, 0x28, 0x48, 0x89, 0x5c, 0x24, 0x20];
            body.extend(middle);
            let error = lift_for(Architecture::Amd64, &body, 0, 0, &sig)
                .err()
                .context("accepted invalid spill")?;
            assert!(format!("{error:#}").contains(err), "{error:#}");
        }
        // A register parked in the *outgoing* fourth home slot gets clobbered.
        let body = [
            0x48, 0x83, 0xec, 0x28, 0x48, 0x89, 0x5c, 0x24, 0x18, 0xe8, 0, 0, 0, 0, 0x48, 0x8b,
            0x5c, 0x24, 0x18, 0x48, 0x83, 0xc4, 0x28, 0xc3,
        ];
        let error = lift_linked(Architecture::Amd64, &body, 0, 0, &sig, &mut |_, _| {
            Ok(CallTarget {
                method: leaf.clone(),
                signature: sig.clone(),
            })
        })
        .err()
        .context("accepted destroyed register save")?;
        assert!(
            format!("{error:#}").contains("clobbered by a call"),
            "{error:#}"
        );
        Ok(())
    }
}
