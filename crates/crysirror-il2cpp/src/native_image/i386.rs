// SPDX-License-Identifier: MPL-2.0
//! Symbolically track the Windows i386 cdecl frame. Positions are relative to
//! ESP on entry, where offset zero contains the caller's return address.
use super::{Decoder, Expression, Primitive, StaticSignature};
use anyhow::{Context, Result, bail, ensure};
use std::collections::BTreeMap;

#[derive(Clone)]
struct Word {
    value: Option<Expression>,
    byte_only: bool,
    saved: Option<(usize, bool)>,
    frame_pointer: Option<i32>,
}

impl Word {
    fn scalar(value: Expression) -> Self {
        Self {
            value: Some(value),
            byte_only: false,
            saved: None,
            frame_pointer: None,
        }
    }
}

#[derive(Clone)]
pub(super) struct Frame {
    sp: i32,
    bp: Option<i32>,
    dirty: [bool; 8],
    words: BTreeMap<i32, Word>,
    argc: usize,
}

impl Frame {
    pub(super) fn new(signature: &StaticSignature) -> Result<Self> {
        let mut words = BTreeMap::new();
        for (index, &ty) in signature.parameters.iter().enumerate() {
            ensure!(ty != Primitive::Void, "void i386 parameter");
            let mut word = Word::scalar(Expression::argument(index));
            word.byte_only = ty == Primitive::Bool;
            words.insert(4 * (index as i32 + 1), word);
        }
        Ok(Self {
            sp: 0,
            bp: None,
            dirty: [false; 8],
            words,
            argc: signature.parameters.len(),
        })
    }

    pub(super) fn written(&mut self, reg: usize) -> Result<()> {
        ensure!(
            reg < 8 && !matches!(reg, 4 | 5),
            "unsupported i386 stack/frame register write"
        );
        if matches!(reg, 3 | 6 | 7) {
            self.dirty[reg] = true;
        }
        Ok(())
    }

    pub(super) fn arguments(&self, signature: &StaticSignature) -> Result<Vec<Expression>> {
        signature
            .parameters
            .iter()
            .enumerate()
            .map(|(index, ty)| {
                let at = self.sp + index as i32 * 4;
                let word = self
                    .words
                    .get(&at)
                    .context("unavailable i386 outgoing argument")?;
                ensure!(
                    !word.byte_only || *ty == Primitive::Bool,
                    "undefined i386 argument high bits"
                );
                let value = word
                    .value
                    .clone()
                    .context("opaque i386 outgoing argument")?;
                if *ty == Primitive::Bool {
                    value.binary(Expression::constant(255), 0x5f)
                } else {
                    Ok(value)
                }
            })
            .collect()
    }

    pub(super) fn clobber_outgoing(&mut self, args: usize) {
        let end = self.sp + args as i32 * 4;
        self.words
            .retain(|&address, _| address < self.sp || address >= end);
    }

    fn push(&mut self, word: Word) -> Result<()> {
        self.adjust(-4)?;
        self.words.insert(self.sp, word);
        Ok(())
    }

    pub(super) fn can_return(&self) -> Result<()> {
        ensure!(
            self.sp == 0 && self.dirty.iter().all(|&changed| !changed),
            "i386 return with unrestored stack or callee-saved register"
        );
        Ok(())
    }

    fn adjust(&mut self, delta: i32) -> Result<()> {
        let new = self
            .sp
            .checked_add(delta)
            .context("i386 stack displacement overflow")?;
        ensure!(
            (-65536..=0).contains(&new) && new % 4 == 0,
            "invalid i386 stack displacement"
        );
        if new > self.sp {
            self.words.retain(|&pos, _| pos >= new);
        }
        self.sp = new;
        Ok(())
    }

    fn address(&self, base: usize, disp: i32) -> Result<i32> {
        let origin = match base {
            4 => self.sp,
            5 => self.bp.context("undefined i386 frame pointer")?,
            _ => bail!("unsupported i386 base register {base}"),
        };
        let pos = origin
            .checked_add(disp)
            .context("i386 stack address overflow")?;
        ensure!(
            pos % 4 == 0 && pos != 0 && pos >= self.sp && pos <= self.argc as i32 * 4,
            "i386 access outside modeled stack words at entry ESP{pos:+}"
        );
        Ok(pos)
    }
}

impl Decoder<'_> {
    fn frame(&mut self) -> &mut Frame {
        self.i386.as_mut().expect("i386 decoder")
    }

    fn x86_address(&mut self, modrm: u8) -> Result<i32> {
        let mode = modrm >> 6;
        let base = usize::from(modrm & 7);
        ensure!(
            mode != 3 && matches!(base, 4 | 5) && !(base == 5 && mode == 0),
            "unsupported i386 addressing mode"
        );
        if base == 4 {
            ensure!(
                self.byte()? & 0x3f == 0x24,
                "unsupported i386 indexed stack address"
            );
        }
        let disp = match mode {
            0 => 0,
            1 => i32::from(self.byte()? as i8),
            2 => self.imm32()?,
            _ => unreachable!(),
        };
        self.frame().address(base, disp)
    }

    pub(super) fn i386_instruction(&mut self, op: u8) -> Result<bool> {
        match op {
            0x40..=0x4f => {
                // INC/DEC in legacy mode, never a REX prefix
                let reg = usize::from(op & 7);
                let v = self
                    .read(reg)?
                    .binary(Expression::constant(1), if op < 0x48 { 0x58 } else { 0x59 })?;
                self.write(reg, v)?;
            }
            0x68 | 0x6a => {
                let n = if op == 0x68 {
                    self.imm32()?
                } else {
                    i32::from(self.byte()? as i8)
                };
                self.frame().push(Word::scalar(Expression::constant(n)))?;
            }
            0xff if self
                .input
                .get(self.pc)
                .is_some_and(|m| (m >> 3) & 7 == 6 && m >> 6 != 3) =>
            {
                let m = self.byte()?;
                let at = self.x86_address(m)?;
                let word = self
                    .frame()
                    .words
                    .get(&at)
                    .cloned()
                    .context("push of undefined i386 stack word")?;
                self.frame().push(word)?;
            }
            0x50..=0x57 => {
                let reg = usize::from(op - 0x50);
                ensure!(reg != 4, "push esp is unsupported");
                let value = self.regs[reg].clone();
                let f = self.frame();
                let word = Word {
                    value,
                    byte_only: false,
                    saved: Some((reg, f.dirty[reg])),
                    frame_pointer: f.bp,
                };
                f.push(word)?;
            }
            0x58..=0x5f | 0xc9 => {
                let reg = if op == 0xc9 {
                    5
                } else {
                    usize::from(op - 0x58)
                };
                ensure!(reg != 4, "pop esp is unsupported");
                let f = self.frame();
                if op == 0xc9 {
                    let bp = f.bp.context("leave without an i386 frame pointer")?;
                    ensure!(bp >= f.sp, "invalid leave frame");
                    f.adjust(bp - f.sp)?;
                }
                let word = f
                    .words
                    .get(&f.sp)
                    .cloned()
                    .context("i386 pop of uninitialized word")?;
                f.adjust(4)?;
                if reg == 5 {
                    ensure!(
                        word.saved.is_some_and(|(r, _)| r == 5),
                        "invalid saved frame pointer"
                    );
                    f.bp = word.frame_pointer;
                }
                if matches!(reg, 3 | 5 | 6 | 7) {
                    f.dirty[reg] = !matches!(word.saved,Some((r,false)) if r==reg);
                }
                self.regs[reg] = word.value;
                self.low[reg] = None;
            }
            0x8b | 0x89
                if matches!(
                    (op, self.input.get(self.pc)),
                    (0x8b, Some(0xec)) | (0x89, Some(0xe5))
                ) =>
            {
                self.byte()?;
                let f = self.frame();
                f.bp = Some(f.sp);
                f.dirty[5] = true;
            }
            0x83 | 0x81 if matches!(self.input.get(self.pc), Some(0xec | 0xc4)) => {
                let sub = self.byte()? == 0xec;
                let delta = if op == 0x83 {
                    i32::from(self.byte()? as i8)
                } else {
                    self.imm32()?
                };
                let delta = if sub {
                    delta
                        .checked_neg()
                        .context("i386 frame adjustment overflow")?
                } else {
                    delta
                };
                self.frame().adjust(delta)?;
            }
            0x0f if self.input.get(self.pc) == Some(&0xb6)
                && self.input.get(self.pc + 1).is_some_and(|m| m >> 6 != 3) =>
            {
                self.byte()?;
                let m = self.byte()?;
                let pos = self.x86_address(m)?;
                let value = self
                    .frame()
                    .words
                    .get(&pos)
                    .and_then(|w| w.value.clone())
                    .context("read of unknown i386 byte")?;
                self.write(
                    usize::from(m >> 3 & 7),
                    value.binary(Expression::constant(255), 0x5f)?,
                )?;
            }
            0x8b | 0x89 | 0x03 | 0x2b | 0x33 | 0x23 | 0x0b | 0x69 | 0x6b
                if self.input.get(self.pc).is_some_and(|m| m >> 6 != 3) =>
            {
                let m = self.byte()?;
                let reg = usize::from(m >> 3 & 7);
                let pos = self.x86_address(m)?;
                if op == 0x89 {
                    let v = self.read(reg)?;
                    self.frame().words.insert(pos, Word::scalar(v));
                } else {
                    let word = self
                        .frame()
                        .words
                        .get(&pos)
                        .context("read of uninitialized i386 stack word")?;
                    ensure!(
                        !word.byte_only,
                        "undefined high bits of i386 narrow argument"
                    );
                    let value = word
                        .value
                        .clone()
                        .context("read of opaque i386 stack word")?;
                    let v = match op {
                        0x8b => value,
                        0x69 | 0x6b => {
                            let imm = if op == 0x6b {
                                i32::from(self.byte()? as i8)
                            } else {
                                self.imm32()?
                            };
                            value.binary(Expression::constant(imm), 0x5a)?
                        }
                        _ => self.read(reg)?.binary(
                            value,
                            match op {
                                0x03 => 0x58,
                                0x2b => 0x59,
                                0x33 => 0x61,
                                0x23 => 0x5f,
                                0x0b => 0x60,
                                _ => unreachable!(),
                            },
                        )?,
                    };
                    self.write(reg, v)?;
                }
            }
            _ => return Ok(false),
        }
        Ok(true)
    }
}
