// SPDX-License-Identifier: MPL-2.0
//! Windows x64 scalar stack words and nonvolatile register saves, addressed
//! relative to RSP at entry. Qword saves remain opaque to scalar reads.
use super::{Architecture, Decoder, Expression, Primitive, StaticSignature, class_access::Pointer};
use anyhow::{Context, Result, ensure};
use std::collections::BTreeMap;

#[derive(Clone, Default)]
pub(super) struct Stack {
    words: BTreeMap<i64, Expression>,
    bytes:BTreeMap<i64,Expression>,
    spills: BTreeMap<i64, SavedValue>,
    // Caller-owned AMD64 homing of an already traced managed argument.
    // A scalar view of a managed ticket is not its guest pointer bits.
    reference_homes: BTreeMap<i64, Pointer>,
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
        ensure!(!self.reference_homes.iter().any(|(&at,p)|intersects(at,8,address,4) && *p!=Pointer::Null),
            "scalar read of an opaque AMD64 argument home");
        ensure!(!self.bytes.keys().any(|&at|intersects(at,1,address,4)), "partial AMD64 stack word");
        self.words
            .get(&address)
            .cloned()
            .context("undefined AMD64 stack dword")
    }

    pub(super) fn is_zero_qword(&self,at:i64)->bool{
        [at,at+4].iter().all(|addr|self.words.get(addr).is_some_and(|v|v.il==Expression::constant(0).il))
    }
    pub(super) fn read_byte(&self,at:i64)->Result<Expression>{
        if let Some(v)=self.bytes.get(&at){return Ok(v.clone())}
        self.read(at)?.binary(Expression::constant(255),0x5f)
    }
    fn overwrite_reference_home(&mut self,at:i64,bytes:i64){
        self.reference_homes.retain(|&home,_| !intersects(home,8,at,bytes));
    }
    pub(super) fn release(&mut self, depth: u32) {
        self.reference_homes.retain(|&addr,_|addr>=-i64::from(depth));
        self.words
            .retain(|&address, _| address >= -i64::from(depth));
        self.bytes.retain(|&address,_|address>=-i64::from(depth));
        self.spills
            .retain(|&address, _| address >= -i64::from(depth));
    }
}

impl Decoder<'_> {
    fn local_range(&self, address:i64, len:i64)->Result<()> {
        ensure!(address>=-i64::from(self.stack_bytes) && address+len<=self.win_stack.top && !intersects(address,len,0,8)
            && !self.saved.iter().any(|(depth,_,_)|intersects(address,len,-i64::from(*depth),8))
            && !self.frame_saves.iter().any(|(slot,_)|intersects(address,len,*slot,8))
            && !self.xmm_frame_alias(address,len), "stack operand overlaps protected storage");
        Ok(())
    }

    fn xmm_frame_alias(&self, address: i64, bytes: i64) -> bool {
        self.xmm_frame_saves.iter().any(|&(slot, _, _)| intersects(slot, 16, address, bytes))
    }

    pub(super) fn xmm_frame_release(&self) -> Result<()> {
        ensure!(self.xmm_frame_saves.iter().all(|&(slot, _, _)| slot >= -i64::from(self.stack_bytes)),
            "stack adjustment discards a saved AMD64 XMM register");
        Ok(())
    }

    /// MOVAPS saves the caller's opaque nonvolatile SIMD state, never a
    /// scalar IL value. Preserve the full protected interval and prove its
    /// paired restore. SIMD arithmetic/working-register moves are separate.
    fn nonvolatile_xmm_move(&mut self) -> Result<bool> {
        let bytes = &self.input[self.pc..];
        let ext = usize::from(bytes.first() == Some(&0x44));
        let [0x0f, op @ (0x28 | 0x29), mode, 0x24, ..] = &bytes[ext..] else {
            return Ok(false);
        };
        if mode & 7 != 4 || mode >> 6 == 3 {
            return Ok(false);
        }
        let reg = usize::from((mode >> 3) & 7) + 8 * ext;
        if reg < 6 {
            return Ok(false);
        }
        let (disp, size) = match mode >> 6 {
            0 => (0, 0),
            1 => (i64::from(*bytes.get(ext + 4).context("truncated XMM save")? as i8), 1),
            2 => (i64::from(i32::from_le_bytes(bytes.get(ext+4..ext+8)
                .context("truncated XMM save displacement")?.try_into()?)), 4),
            _ => unreachable!(),
        };
        let address = disp - i64::from(self.stack_bytes);
        // On Win64 the entry RSP is 8 modulo 16.
        ensure!(disp >= 0 && address < 0 && address+16 <= 0 && (address+8)%16 == 0,
            "unaligned or out-of-frame AMD64 XMM save");
        if *op == 0x29 {
            self.local_range(address,16)?;
            ensure!(!self.xmm_frame_saves.iter().any(|&(_, prior, _)| prior == reg),
                "duplicate nonvolatile AMD64 XMM save");
            self.win_stack.words.retain(|&off,_| !intersects(off,4,address,16));
            self.win_stack.bytes.retain(|&off,_| !intersects(off,1,address,16));
            self.win_stack.overwrite_reference_home(address,16);
            self.xmm_frame_saves.push((address,reg,true));
        } else {
            let index = self.xmm_frame_saves.iter().position(|&save| save == (address,reg,true))
                .context("mismatched or clobbered AMD64 XMM register restore")?;
            self.xmm_frame_saves.swap_remove(index);
        }
        self.pc += ext + 4 + size;
        Ok(true)
    }

    pub(super) fn frame_value(&mut self)->Result<bool>{
        if self.nonvolatile_xmm_move()? { return Ok(true); }
        use super::class_access::{Pointer,WideValue};
        let code=&self.input[self.pc..];
        if code.starts_with(&[0x48,0x8b,0xec]) || code.starts_with(&[0x48,0x89,0xe5]) {
            self.tag_pointer(5,Pointer::StackAddress(-i64::from(self.stack_bytes)))?;
            self.pc+=3;
            return Ok(true)
        }
        if code.starts_with(&[0x48,0x8d]) && let Some(&m)=code.get(2) && m & 0xc7==0x45
            && let Some(Pointer::StackAddress(frame))=self.pointers[5] {
            let at=frame+i64::from(*code.get(3).context("truncated frame address")? as i8);
            self.local_range(at,1)?;
            self.tag_pointer(usize::from(m>>3&7),Pointer::StackAddress(at))?;
            self.pc+=4;
            return Ok(true)
        }
        if code.starts_with(&[0x0f,0x57]) && let Some(&m)=code.get(2)
            && m>>6==3 && m>>3&7==m&7 && m&7<6{
            let r=usize::from(m&7);
            self.xmm_block[r]=Some(std::array::from_fn(|_|Expression::constant(0)));
            self.xmm_low[r]=Some(WideValue::Constant(0));
            self.pc+=3;return Ok(true)
        }
        if matches!(code,[0x0f,0x10|0x11,m,0x24,_,..] if m & 0xc7==0x44) {
            // MOVUPS xmm, [rsp + disp8] or its store twin. This is the
            // original PlayerLoopSystem's unaligned 16-byte scratch ABI.
            let r=usize::from((code[2]>>3)&7);
            ensure!(r<6,"unsupported nonvolatile SIMD register");
            let disp=i64::from(code[4] as i8);
            ensure!(disp>=0,"SIMD scratch access below current RSP");
            let at=disp-i64::from(self.stack_bytes);
            self.local_range(at,16)?;
            if code[1]==0x11 {
                self.win_stack.overwrite_reference_home(at,16);
                self.win_stack.bytes.retain(|&off,_|!intersects(off,1,at,16));
                let block=self.xmm_block[r].as_ref().context("undefined SIMD scratch source")?;
                for (i,lane) in block.iter().enumerate(){self.win_stack.words.insert(at+4*i as i64,lane.clone());}
            }else{
                let get=|i|self.win_stack.read(at+i);
                self.xmm_block[r]=Some([get(0)?,get(4)?,get(8)?,get(12)?]);
                self.xmm_low[r]=None;
            }
            self.pc+=5;
            return Ok(true)
        }
        if code.first()==Some(&0x0f) && matches!(code.get(1),Some(0x10|0x11))
            && let Some(&m)=code.get(2) && matches!(m>>6,0|1) && m&7!=4 && (m>>6!=0 || m&7!=5)
            && let Some(Pointer::StackAddress(base))=self.pointers[usize::from(m&7)] {
            let r=usize::from(m>>3&7);
            ensure!(r<6,"unsupported nonvolatile SIMD register");
            let disp=if m>>6==1{i64::from(*code.get(3).context("truncated MOVUPS displacement")? as i8)}else{0};
            let at=base+disp;
            self.local_range(at,16)?;
            if code[1]==0x11{
                self.win_stack.overwrite_reference_home(at,16);
                let block=self.xmm_block[r].as_ref().context("undefined SIMD stack source")?;
                for (i,lane) in block.iter().enumerate(){self.win_stack.words.insert(at+4*i as i64,lane.clone());}
            }else{
                let get=|i|self.win_stack.read(at+i);
                self.xmm_block[r]=Some([get(0)?,get(4)?,get(8)?,get(12)?]);
                self.xmm_low[r]=None;
            }
            self.pc+=3+usize::from(m>>6==1);
            return Ok(true)
        }
        // MSVC passes narrow booleans in the low byte of an outgoing slot.
        if code.starts_with(&[0xc6,0x44,0x24]) && let [_,_,_,disp,value,..]=code {
            let at=i64::from(*disp as i8)-i64::from(self.stack_bytes);
            self.local_range(at,1)?;
            self.win_stack.overwrite_reference_home(at,1);
            self.win_stack.bytes.insert(at,Expression::constant(i32::from(*value)));
            self.pc+=5;
            return Ok(true)
        }
        Ok(false)
    }

    /// MSVC may update one half of an initialized scalar spill before
    /// reading the full dword again (e.g. AllocatorManager in Unity v29).
    /// Keep the untouched half and do not treat a partial first write as
    /// initialization of the other bytes.
    fn stack_store_word(&mut self) -> Result<bool> {
        let mut pos = self.pc;
        let rex = if matches!(self.input.get(pos), Some(0x40 | 0x44)) {
            let prefix = self.input[pos];
            pos += 1;
            prefix
        } else {
            0
        };
        if self.input.get(pos) != Some(&0x89) {
            return Ok(false);
        }
        let Some(&mode) = self.input.get(pos + 1) else {
            return Ok(false);
        };
        if mode >> 6 == 3 || mode & 7 != 4 || self.input.get(pos + 2) != Some(&0x24) {
            return Ok(false);
        }
        let reg = usize::from(mode >> 3 & 7) + usize::from(rex & 4) * 2;
        self.pc = pos + 3;
        let disp = match mode >> 6 {
            0 => 0,
            1 => i32::from(self.byte()? as i8),
            2 => self.imm32()?,
            _ => unreachable!(),
        };
        let address = i64::from(disp) - i64::from(self.stack_bytes);
        ensure!(disp >= 0 && address % 2 == 0, "unaligned AMD64 stack word");
        self.local_range(address, 2)?;
        let base = address & !3;
        let shift = ((address - base) * 8) as i32;
        let mask = 0xffffi32.wrapping_shl(shift as u32);
        let old = self.win_stack.read(base)?;
        let source = self.read(reg)?.binary(Expression::constant(0xffff), 0x5f)?;
        let inserted = if shift == 0 { source } else {
            // Scalar ImageRuntime provides wrapping Mul; for 16 bits
            // this is exactly a left shift in a dword.
            source.binary(Expression::constant(1 << shift), 0x5a)?
        };
        let kept = old.binary(Expression::constant(!mask), 0x5f)?;
        self.win_stack.overwrite_reference_home(address,2);
        self.win_stack.words.insert(base, kept.binary(inserted, 0x60)?);
        Ok(true)
    }

    pub(super) fn stack_move(&mut self, first: u8) -> Result<bool> {
        if first == 0x66 {
            return self.stack_store_word();
        }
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
            op != 0xc7 || reg == 0,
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
        ensure!(!self.xmm_frame_alias(address,width), "AMD64 stack access aliases an XMM save");
        if wide && op==0xc7 {
            self.local_range(address,8)?;
            let value=self.imm32()?;
            self.win_stack.overwrite_reference_home(address,8);
            self.win_stack.words.insert(address,Expression::constant(value));
            self.win_stack.words.insert(address+4,Expression::constant(value>>31));
            self.win_stack.bytes.retain(|&at,_|!intersects(at,1,address,8));
            return Ok(true)
        }
        if wide {
            if op==0x8b && let Some(&pointer)=self.win_stack.reference_homes.get(&address) {
                self.local_range(address,8)?;
                self.tag_pointer(reg,pointer)?;
                return Ok(true)
            }
            if op==0x89 && (8..=32).contains(&address) && matches!(reg,1|2|8|9)
                && let Some(pointer @ (Pointer::Object{owner:Some(_),..}|Pointer::Null))=self.pointers[reg]
            {
                self.local_range(address,8)?;
                self.win_stack.words.retain(|&at,_|!intersects(at,4,address,8));
                self.win_stack.bytes.retain(|&at,_|!intersects(at,1,address,8));
                if pointer==Pointer::Null {
                    self.win_stack.words.insert(address,Expression::constant(0));
                    self.win_stack.words.insert(address+4,Expression::constant(0));
                }
                self.win_stack.reference_homes.insert(address,pointer);
                return Ok(true)
            }
            if op==0x89 {self.win_stack.overwrite_reference_home(address,8);}
            if op==0x89 && self.pointers[reg]==Some(Pointer::Null)
                && (matches!(reg,0..=2|8..=11) || self.frame_saves.iter().any(|(_,r)|*r==reg))
            {
                self.local_range(address,8)?;
                self.win_stack.bytes.retain(|&at,_|!intersects(at,1,address,8));
                self.win_stack.words.insert(address,Expression::constant(0));
                self.win_stack.words.insert(address+4,Expression::constant(0));
            }else{self.nonvolatile_move(op, reg, address)?;}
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
            self.win_stack.overwrite_reference_home(address,4);
            self.win_stack.bytes.retain(|&at,_|!intersects(at,1,address,4));
            self.win_stack.words.insert(address, value);
        }
        Ok(true)
    }

    pub(super) fn store_stack_wide(
        &mut self,
        disp: i8,
        bits: super::class_access::WideValue,
    ) -> Result<()> {
        let at = i64::from(disp) - i64::from(self.stack_bytes);
        ensure!(
            disp >= 0
                && at % 8 == 0
                && at + 8 <= self.win_stack.top
                && !intersects(at, 8, 0, 8)
                && !self
                    .saved
                    .iter()
                    .any(|(depth, _, _)| intersects(at, 8, -i64::from(*depth), 8))
                && !self
                    .frame_saves
                    .iter()
                    .any(|(other, _)| intersects(at, 8, *other, 8))
                && !self.xmm_frame_alias(at,8),
            "scalar XMM spill overlaps protected stack storage"
        );
        self.win_stack.overwrite_reference_home(at,8);
        self.win_stack.words.insert(at, bits.lane(0));
        self.win_stack.words.insert(at + 4, bits.lane(1));
        Ok(())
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
        self.xmm_low.fill(None);
        self.xmm_block.fill(None);
        let start = -i64::from(self.stack_bytes);
        let end = start + 8 * args.max(4) as i64;
        for (slot, _, intact) in &mut self.xmm_frame_saves {
            *intact &= !intersects(*slot,16,start,end-start);
        }
        self.win_stack.overwrite_reference_home(start,end-start);
        self.win_stack.bytes.retain(|&at,_|!intersects(at,1,start,end-start));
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
    fn original_playerloop_qword_and_two_simd_scratch_writes_cover_every_lane() -> Result<()> {
        let prefix=[0x48,0x83,0xec,0x78,0x33,0xc0,0x0f,0x57,0xc0,
            0x48,0x89,0x44,0x24,0x40,0x0f,0x11,0x44,0x24,0x20,0x0f,0x11,0x44,0x24,0x30];
        let sig=signature();
        for at in (0x20..=0x44).step_by(4) {
            let mut body=prefix.to_vec();
            body.extend([0x8b,0x44,0x24,at,0x48,0x83,0xc4,0x78,0xc3]);
            let lift=lift_for(Architecture::Amd64,&body,0x180000000,0x1000,&sig)?;
            let mut vm=ImageRuntime::new(Default::default());
            let m=vm.install(&sig,lift,|_,_|bail!("unexpected global read"))?;
            assert_eq!(vm.invoke(m,&[Value::I32(12345)])?,Some(Value::I32(0)));
        }
        let mut missing=prefix.to_vec();
        missing[7]=0x10; // not XORPS xmm0,xmm0, so the store is not validated
        missing.extend([0x48,0x83,0xc4,0x78,0xc3]);
        assert!(lift_for(Architecture::Amd64,&missing,0x180000000,0x1000,&sig).is_err());
        let mut out_of_bounds=prefix.to_vec();
        out_of_bounds[18]=0x74; // touches return address; eight verified bytes alone are insufficient
        out_of_bounds.extend([0x48,0x83,0xc4,0x78,0xc3]);
        assert!(lift_for(Architecture::Amd64,&out_of_bounds,0x180000000,0x1000,&sig).is_err());
        Ok(())
    }

    #[test]
    fn win64_nonvolatile_movaps_requires_full_aligned_unclobbered_pair() -> Result<()> {
        let begin = [0x48,0x83,0xec,0x78, 0x0f,0x29,0x74,0x24,0x60,
            0x44,0x0f,0x29,0x44,0x24,0x40];
        let finish = [0x44,0x0f,0x28,0x44,0x24,0x40, 0x0f,0x28,0x74,0x24,0x60,
            0x8b,0xc1, 0x48,0x83,0xc4,0x78,0xc3];
        let sig = signature();
        let bytes = [&begin[..],&finish[..]].concat();
        let lifted = lift_for(Architecture::Amd64,&bytes,0x180000000,0x1000,&sig)?;
        let mut vm = ImageRuntime::new(Default::default());
        let entry = vm.install(&sig,lifted,|_,_|bail!("unexpected image byte"))?;
        for value in [0,12,i32::MIN,i32::MAX] {
            assert_eq!(vm.invoke(entry.clone(),&[Value::I32(value)])?,Some(Value::I32(value)));
        }
        let mut broken = vec![];
        for (offset, value) in [(8,0x64),(14,0x68),(17,0x4c),(23,0x7c)] {
            let mut copy=bytes.clone();
            copy[offset] = value;
            broken.push(copy);
        }
        broken.push([&begin[..], &[0x89,0x4c,0x24,0x44], &finish[..]].concat());
        broken.push([&begin[..], &finish[11..]].concat()); // return without restoring either
        for copy in broken {
            assert!(lift_for(Architecture::Amd64,&copy,0x180000000,0x1000,&sig).is_err(),"{copy:02x?}");
        }
        let noargs = StaticSignature{parameters:vec![],result:Primitive::Void};
        let call = vm.shared_runtime().lock()?.define_scalar_action(|| Ok(()))?;
        let caller = |disp| [0x48,0x83,0xec,0x78,
            0x0f,0x29,0x74,0x24,disp, 0xe8,0,0x01,0,0,
            0x0f,0x28,0x74,0x24,disp, 0x48,0x83,0xc4,0x78,0xc3];
        for (disp, succeeds) in [(0x10,false),(0x20,true)] {
            let result=lift_linked(Architecture::Amd64,&caller(disp),0x180000000,0x1000,&noargs,
                &mut |_,_|Ok(CallTarget{method:call.clone(),signature:noargs.clone()}));
            assert_eq!(result.is_ok(),succeeds, "Win64 home alias {disp:#x}");
        }
        Ok(())
    }

    #[test]
    fn native_win64_tail_passes_proven_scalar_and_null_hidden_method() -> Result<()> {
        // One original compiled PlayerLoopTiming closure restores RSP, then
        // E9 transfers ECX and explicit null RDX (hidden MethodInfo).
        let input=[0x48,0x83,0xec,0x28,0x33,0xd2,0xb9,2,0,0,0,
            0x48,0x83,0xc4,0x28,0xe9,0x20,0,0,0];
        let signature=StaticSignature{parameters:vec![],result:Primitive::Void};
        let mut vm=ImageRuntime::new(Default::default());
        let shared=vm.shared_runtime();
        let seen=std::sync::Arc::new(std::sync::atomic::AtomicI32::new(-1));
        let host=seen.clone();
        let method=shared.lock()?.define_scalar_callback(1,false,std::sync::Arc::new(move|_,args|{
            host.store(args[0].as_i32()?,std::sync::atomic::Ordering::Relaxed);Ok(None)
        }))?;
        let link=|bytes:&[u8]| lift_linked(Architecture::Amd64,bytes,0x180000000,0x1000,&signature,
            &mut |va,info|{
                ensure!(va==0x180001034 && info.is_none(),"unexpected native tail target");
                Ok(CallTarget{method:method.clone(),signature:StaticSignature{parameters:vec![Primitive::I32],result:Primitive::Void}})
            });
        let entry=vm.install(&signature,link(&input)?,|_,_|bail!("unexpected image field"))?;
        vm.invoke(entry,&[])?;
        assert_eq!(seen.load(std::sync::atomic::Ordering::Relaxed),2);
        let mut wrong=input;wrong[5]=0xc0; // EAX zero does not establish hidden null RDX.
        assert!(link(&wrong).is_err());
        wrong=input;wrong[14]=0x20; // wrong restored frame size
        assert!(link(&wrong).is_err());
        Ok(())
    }

    #[test]
    fn exact_win64_test_reference_refines_only_the_matching_branch_and_alias() -> Result<()> {
        // push rdi; mov rdi,rcx; test rdi,rdi; jne live.
        // The null arm retests the alias RCX, the live arm retests RDI.
        // UD2 is reachable if either arm applies the fact backwards.
        let code = [0x57,0x48,0x8b,0xf9,0x48,0x85,0xff,0x75,14,
            0x48,0x85,0xc9,0x75,7,0xb8,11,0,0,0,0x5f,0xc3,0x0f,0x0b,
            0x48,0x85,0xff,0x74,7,0xb8,22,0,0,0,0x5f,0xc3,0x0f,0x0b];
        let sig=signature();
        let lift=|bytes:&[u8]| super::super::lift_typed(
            Architecture::Amd64,bytes,0x180000000,0x1000,&sig,
            &mut super::super::CallsOnly(&mut |_,_|bail!("unexpected native call")),
            &[super::super::InstanceArgument::Class(1)],None);
        let lifted=lift(&code)?;
        let mut rt=crate::clr::Runtime::new();
        let method=rt.define_scalar_il_with_locals(1,true,lifted.depth,lifted.locals,lifted.code)?;
        assert_eq!(rt.invoke(method.clone(),&[Value::I32(0)])?,Some(Value::I32(11)));
        assert_eq!(rt.invoke(method,&[Value::I32(37)])?,Some(Value::I32(22)));
        let mut wrong=code; wrong[12]=0x74; // null arm now reaches UD2
        assert!(lift(&wrong).is_err());
        wrong=code; wrong[9]=0x4d; wrong[11]=0xc0; // untracked R8, unlike the hidden null RDX
        assert!(lift(&wrong).is_err());
        Ok(())
    }

    #[test]
    fn litmotion_stack_homes_reload_only_homed_traced_arguments() -> Result<()> {
        // Original optimizer-local animator entry homes hidden MethodInfo
        // (known null here) and RCX. The large frame changes the displacement
        // but later full-width receiver reload must keep the same reference.
        let mut bytes=vec![0x48,0x89,0x54,0x24,0x10,0x48,0x89,0x4c,0x24,0x08,
            0x57,0x48,0x81,0xec,0x48,1,0,0,0x48,0x8b,0xbc,0x24,0x58,1,0,0,
            0x48,0x85,0xff,0x74,0x0e];
        for result in [1,0] {
            bytes.extend([0xb8,result,0,0,0,0x48,0x81,0xc4,0x48,1,0,0,0x5f,0xc3]);
        }
        let sig=signature();
        let lift=|bytes:&[u8]| {
            super::super::lift_typed(
                Architecture::Amd64,bytes,0x180000000,0x1000,&sig,
                &mut super::super::CallsOnly(&mut |_,_|bail!("no native call expected")),
                &[super::super::InstanceArgument::Class(1)],None)
        };
        let body=lift(&bytes)?;
        let mut rt=crate::clr::Runtime::new();
        let method=rt.define_scalar_il_with_locals(1,true,body.depth,body.locals,body.code)?;
        assert_eq!(rt.invoke(method.clone(),&[Value::I32(0)])?,Some(Value::I32(0)));
        assert_eq!(rt.invoke(method,&[Value::I32(41)])?,Some(Value::I32(1)));
        let mut overwritten=bytes.clone();
        overwritten.splice(10..10,[0xc7,0x44,0x24,0x08,1,0,0,0]);
        assert!(lift(&overwritten).is_err());
        let mut untyped=bytes.clone();
        untyped[18]=0x40; // scalar MOV cannot reveal a typed ticket's pointer bits
        assert!(lift(&untyped).is_err());
        let mut oversized=bytes;
        oversized[16]=0x10; // 0x100148 is outside the selected frame budget
        assert!(lift(&oversized).is_err());
        Ok(())
    }

    #[test]
    fn stack_word_updates_only_the_selected_half_of_a_dword() -> Result<()> {
        let sig = signature();
        let setup = [0x48, 0x83, 0xec, 0x28, 0xc7, 0x44, 0x24, 0x38, 0xef, 0xbe, 0xad, 0xde];
        let ret = [0x8b, 0x44, 0x24, 0x38, 0x48, 0x83, 0xc4, 0x28, 0xc3];
        // Incoming home slot +16; overlapping aligned words may be
        // written at +0x38 or +0x3a. The nonzero other half stays alive.
        for (disp, expected) in [(0x38, 0xdead_cafeu32), (0x3a, 0xcafe_beefu32)] {
            let mut body = setup.to_vec();
            body.extend([0x66, 0x89, 0x4c, 0x24, disp]);
            body.extend(ret);
            let lift = lift_for(Architecture::Amd64, &body, 0, 0, &sig)?;
            let mut vm = ImageRuntime::new(Default::default());
            let f = vm.install(&sig, lift, |_, _| bail!("unexpected image access"))?;
            assert_eq!(vm.invoke(f, &[Value::I32(0x1122_cafe)])?, Some(Value::I32(expected as i32)));
        }
        // Negative tests: undefined containing dword, overlap with the
        // return address, and a misaligned multi-byte write.
        for (setup, disp, msg) in [
            (&setup[..4], 0x38, "undefined AMD64 stack dword"),
            (&setup[..], 0x28, "stack operand overlaps protected storage"),
            (&setup[..], 0x39, "unaligned AMD64 stack word"),
        ] {
            let mut body = setup.to_vec();
            body.extend([0x66, 0x89, 0x4c, 0x24, disp]);
            body.extend(ret);
            let err = lift_for(Architecture::Amd64, &body, 0, 0, &sig).err().context("must reject")?;
            assert!(format!("{err:#}").contains(msg), "{err:#}");
        }
        Ok(())
    }

    #[test]
    #[ignore = "requires SAMABAKE_ROOT"]
    fn installed_samabake_allocator_cctor_stack_words_execute_in_clr() -> Result<()> {
        let root = std::path::PathBuf::from(std::env::var_os("SAMABAKE_ROOT").context("SAMABAKE_ROOT")?);
        let source = std::fs::read(root.join("GameAssembly.dll"))?;
        let image = crysirror_resource::pe::PeData::parse_with_file_limit(
            &source, crate::code::PLAYER_IMAGE_LIMIT,
        )?;
        let sig = StaticSignature { parameters: vec![], result: Primitive::I32 };
        let mut vm = ImageRuntime::new(Default::default());
        for (literal, store, next_load, expected) in [(0x2e281e4, 0x2e281e9, 0x2e281fe, 1),
            (0x2e28209, 0x2e2820e, 0x2e28221, 2)] {
            let mut body = image.rva_slice(0x2e281b0, 4)?.to_vec();
            // The original xor / mov initialize the containing dword.
            body.extend(image.rva_slice(0x2e281d7, 6)?);
            body.extend(image.rva_slice(literal, 5)?);
            let narrow = image.rva_slice(store, 5)?;
            assert_eq!(narrow, &[0x66, 0x89, 0x4c, 0x24, 0x38]);
            body.extend(narrow);
            // Read back into EAX for this isolated caller; the native
            // caller's own ECX load must read the exact same stack slot.
            let load = image.rva_slice(next_load, 4)?;
            assert_eq!(load, &[0x8b, 0x4c, 0x24, 0x38]);
            body.extend(load);
            body.extend([0x8b, 0xc1, 0x48, 0x83, 0xc4, 0x28, 0xc3]);
            let lifted = lift_for(Architecture::Amd64, &body, 0, 0, &sig)?;
            let f = vm.install(&sig, lifted, |_, _| bail!("unexpected image access"))?;
            assert_eq!(vm.invoke(f, &[])?, Some(Value::I32(expected)));
        }
        Ok(())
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
