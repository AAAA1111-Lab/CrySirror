// SPDX-License-Identifier: MPL-2.0
//! LuaJIT 2.0/2.1 bytecode dumps (`luajit -b`, as shipped by cocos2d-x
//! 3.x games), translated into interpreter instruction words.
//!
//! The dump layout follows `lj_bcread.c` and the opcode tables
//! `lj_bc.h` of the v2.0 and v2.1 branches (2.1 inserts ISTYPE/ISNUM and
//! TGETR/TSETR). Prototypes arrive children first; GC constants are
//! addressed from the end (`kgc[~D]`). Both one-slot frames and the
//! two-slot frames of 64-bit GC64 builds (`BCDUMP_F_FR2`) are handled.
//!
//! Mapping: comparisons become EQ/LT/LE before the following JMP,
//! ISTC/ISFC/IST/ISF become TESTSET/TEST, arithmetic and table ops map to
//! their Lua 5.3 forms (constants beyond RK range go through scratch
//! registers), GGET/GSET index an environment upvalue appended to each
//! function, ITERC/ITERN+ITERL become TFORCALL+TFORLOOP (ISNEXT takes its
//! general fall-back path, a JMP), template tables (TDUP) expand to a
//! constructor, and FORI/FORL, FR2 calls and TSETM use the interpreter's
//! extended opcodes 47..51.
use crate::chunk::{Bytes, Constant, Proto};
use anyhow::{Context, Result, bail, ensure};
use std::collections::HashMap;
use std::sync::Arc;

pub const FCALL: u32 = 47;
pub const FTAILCALL: u32 = 48;
pub const LJ_FORI: u32 = 49;
pub const LJ_FORL: u32 = 50;
pub const LJ_TSETM: u32 = 51;

const OPS_20: [&str; 93] = [
    "ISLT", "ISGE", "ISLE", "ISGT", "ISEQV", "ISNEV", "ISEQS", "ISNES", "ISEQN", "ISNEN", "ISEQP", "ISNEP", "ISTC", "ISFC", "IST",
    "ISF", "MOV", "NOT", "UNM", "LEN", "ADDVN", "SUBVN", "MULVN", "DIVVN", "MODVN", "ADDNV", "SUBNV", "MULNV", "DIVNV", "MODNV",
    "ADDVV", "SUBVV", "MULVV", "DIVVV", "MODVV", "POW", "CAT", "KSTR", "KCDATA", "KSHORT", "KNUM", "KPRI", "KNIL", "UGET", "USETV",
    "USETS", "USETN", "USETP", "UCLO", "FNEW", "TNEW", "TDUP", "GGET", "GSET", "TGETV", "TGETS", "TGETB", "TSETV", "TSETS",
    "TSETB", "TSETM", "CALLM", "CALL", "CALLMT", "CALLT", "ITERC", "ITERN", "VARG", "ISNEXT", "RETM", "RET", "RET0", "RET1",
    "FORI", "JFORI", "FORL", "IFORL", "JFORL", "ITERL", "IITERL", "JITERL", "LOOP", "ILOOP", "JLOOP", "JMP", "FUNCF", "IFUNCF",
    "JFUNCF", "FUNCV", "IFUNCV", "JFUNCV", "FUNCC", "FUNCCW",
];
const OPS_21: [&str; 104] = [
    "ISLT", "ISGE", "ISLE", "ISGT", "ISEQV", "ISNEV", "ISEQS", "ISNES", "ISEQN", "ISNEN", "ISEQP", "ISNEP", "ISTC", "ISFC", "IST",
    "ISF", "ISTYPE", "ISNUM", "MOV", "NOT", "UNM", "LEN", "ADDVN", "SUBVN", "MULVN", "DIVVN", "MODVN", "ADDNV", "SUBNV", "MULNV",
    "DIVNV", "MODNV", "ADDVV", "SUBVV", "MULVV", "DIVVV", "MODVV", "POW", "CAT", "KSTR", "KCDATA", "KSHORT", "KNUM", "KPRI",
    "KNIL", "UGET", "USETV", "USETS", "USETN", "USETP", "UCLO", "FNEW", "TNEW", "TDUP", "GGET", "GSET", "TGETV", "TGETS", "TGETB",
    "TGETR", "TSETV", "TSETS", "TSETB", "TSETM", "TSETR", "CALLM", "CALL", "CALLMT", "CALLT", "ITERC", "ITERN", "VARG", "ISNEXT",
    "RETM", "RET", "RET0", "RET1", "FORI", "JFORI", "FORL", "IFORL", "JFORL", "ITERL", "IITERL", "JITERL", "LOOP", "ILOOP",
    "JLOOP", "JMP", "BNOT", "BAND", "BOR", "BXOR", "BSHL", "BSHR", "BSAR", "FUNCF", "IFUNCF", "JFUNCF", "FUNCV", "IFUNCV",
    "JFUNCV", "FUNCC", "FUNCCW",
];

const MAX_DUMP: usize = 64 << 20;

#[derive(Clone, Debug)]
enum Kgc {
    Child(usize),
    Str(Bytes),
    Table(Vec<(Constant, Constant)>),
    Num(f64),
}

struct RawProto {
    flags: u8,
    params: u8,
    frame: u8,
    code: Vec<u32>,
    uv: Vec<u16>,
    /// By D index: kgc[D] = dumped[size - 1 - D].
    kgc: Vec<Kgc>,
    kn: Vec<f64>,
    first_line: u32,
    lines: Vec<u32>,
}

struct Reader<'a> {
    b: &'a [u8],
    at: usize,
    big: bool,
}

impl Reader<'_> {
    fn byte(&mut self) -> Result<u8> {
        let v = *self.b.get(self.at).context("truncated LuaJIT dump")?;
        self.at += 1;
        Ok(v)
    }
    fn take(&mut self, n: usize) -> Result<&[u8]> {
        let end = self.at.checked_add(n).context("LuaJIT dump extent")?;
        let s = self.b.get(self.at..end).context("truncated LuaJIT dump")?;
        self.at = end;
        Ok(s)
    }
    fn uleb(&mut self) -> Result<u32> {
        let mut v = 0u32;
        let mut shift = 0;
        loop {
            let b = self.byte()?;
            ensure!(shift < 35, "LuaJIT uleb128 overflow");
            v |= u32::from(b & 0x7f) << shift;
            if b < 0x80 {
                return Ok(v);
            }
            shift += 7;
        }
    }
    /// `bcread_uleb128_33`: the first byte's low bit is a flag.
    fn uleb33(&mut self) -> Result<u32> {
        let first = self.byte()?;
        let mut v = u32::from(first >> 1);
        if v >= 0x40 {
            v &= 0x3f;
            let mut sh = -1i32;
            loop {
                let b = self.byte()?;
                sh += 7;
                v |= u32::from(b & 0x7f) << sh;
                if b < 0x80 {
                    break;
                }
            }
        }
        Ok(v)
    }
    fn u16(&mut self) -> Result<u16> {
        let big = self.big;
        let s = self.take(2)?;
        Ok(if big { u16::from_be_bytes([s[0], s[1]]) } else { u16::from_le_bytes([s[0], s[1]]) })
    }
    fn u32(&mut self) -> Result<u32> {
        let big = self.big;
        let s = self.take(4)?;
        let a = [s[0], s[1], s[2], s[3]];
        Ok(if big { u32::from_be_bytes(a) } else { u32::from_le_bytes(a) })
    }
    fn ktab_value(&mut self) -> Result<Constant> {
        let tp = self.uleb()?;
        Ok(match tp {
            0 => Constant::Nil,
            1 => Constant::Bool(false),
            2 => Constant::Bool(true),
            3 => Constant::Num(f64::from(self.uleb()? as i32)),
            4 => {
                let lo = self.uleb()?;
                let hi = self.uleb()?;
                Constant::Num(f64::from_bits(u64::from(hi) << 32 | u64::from(lo)))
            }
            n => Constant::Str(Arc::from(self.take((n - 5) as usize)?)),
        })
    }
}

fn read(bytes: &[u8]) -> Result<(Vec<RawProto>, bool, Option<Bytes>)> {
    ensure!(bytes.len() <= MAX_DUMP, "LuaJIT dump budget");
    ensure!(bytes.starts_with(b"\x1bLJ"), "not a LuaJIT bytecode dump");
    let mut r = Reader { b: bytes, at: 3, big: false };
    let version = r.byte()?;
    ensure!(matches!(version, 1 | 2), "LuaJIT bytecode version {version}");
    let flags = r.uleb()?;
    ensure!(flags & !0x1f == 0, "unknown LuaJIT dump flags {flags:#x}");
    r.big = flags & 1 != 0;
    let strip = flags & 2 != 0;
    let fr2 = flags & 8 != 0;
    let chunkname = if strip { None } else {
        let n = r.uleb()? as usize;
        Some(Arc::from(r.take(n)?))
    };
    let mut protos: Vec<RawProto> = Vec::new();
    let mut stack: Vec<usize> = Vec::new();
    loop {
        let len = r.uleb()? as usize;
        if len == 0 {
            break;
        }
        let start = r.at;
        let pflags = r.byte()?;
        let params = r.byte()?;
        let frame = r.byte()?;
        let sizeuv = r.byte()?;
        let sizekgc = r.uleb()? as usize;
        let sizekn = r.uleb()? as usize;
        let sizebc = r.uleb()? as usize;
        let (mut sizedbg, mut first_line, mut numline) = (0usize, 0u32, 0u32);
        if !strip {
            sizedbg = r.uleb()? as usize;
            if sizedbg > 0 {
                first_line = r.uleb()?;
                numline = r.uleb()?;
            }
        }
        ensure!(sizebc <= 1 << 24 && sizekgc <= 1 << 24 && sizekn <= 1 << 24, "LuaJIT prototype size");
        let code = (0..sizebc).map(|_| r.u32()).collect::<Result<Vec<_>>>()?;
        let uv = (0..sizeuv).map(|_| r.u16()).collect::<Result<Vec<_>>>()?;
        let mut dumped = Vec::with_capacity(sizekgc);
        for _ in 0..sizekgc {
            let tp = r.uleb()?;
            dumped.push(match tp {
                0 => Kgc::Child(stack.pop().context("LuaJIT child prototype underflow")?),
                1 => {
                    let narray = r.uleb()? as usize;
                    let nhash = r.uleb()? as usize;
                    let mut entries = Vec::new();
                    for i in 0..narray {
                        let v = r.ktab_value()?;
                        if !matches!(v, Constant::Nil) {
                            entries.push((Constant::Num(i as f64), v));
                        }
                    }
                    for _ in 0..nhash {
                        let k = r.ktab_value()?;
                        let v = r.ktab_value()?;
                        if !matches!(v, Constant::Nil) {
                            entries.push((k, v));
                        }
                    }
                    Kgc::Table(entries)
                }
                2 | 3 => {
                    // FFI int64/uint64 literals become numbers.
                    let lo = r.uleb()?;
                    let hi = r.uleb()?;
                    let bits = u64::from(hi) << 32 | u64::from(lo);
                    Kgc::Num(if tp == 2 { bits as i64 as f64 } else { bits as f64 })
                }
                4 => {
                    for _ in 0..4 {
                        r.uleb()?;
                    }
                    bail!("LuaJIT complex constants (FFI) are not supported")
                }
                n => Kgc::Str(Arc::from(r.take((n - 5) as usize)?)),
            });
        }
        dumped.reverse();
        let mut kn = Vec::with_capacity(sizekn);
        for _ in 0..sizekn {
            let is_num = r.b.get(r.at).context("truncated LuaJIT dump")? & 1 != 0;
            let lo = r.uleb33()?;
            if is_num {
                let hi = r.uleb()?;
                kn.push(f64::from_bits(u64::from(hi) << 32 | u64::from(lo)));
            } else {
                kn.push(f64::from(lo as i32));
            }
        }
        let mut lines = Vec::new();
        if sizedbg > 0 {
            let dbg_start = r.at;
            let width = if numline < 256 { 1 } else if numline < 65536 { 2 } else { 4 };
            for _ in 0..sizebc {
                let d = match width {
                    1 => u32::from(r.byte()?),
                    2 => u32::from(r.u16()?),
                    _ => r.u32()?,
                };
                lines.push(first_line + d);
            }
            r.at = dbg_start + sizedbg;
        }
        ensure!(r.at == start + len, "LuaJIT prototype length mismatch");
        protos.push(RawProto { flags: pflags, params, frame, code, uv, kgc: dumped, kn, first_line, lines });
        stack.push(protos.len() - 1);
    }
    ensure!(stack.len() == 1, "LuaJIT dump must end with one main prototype");
    Ok((protos, fr2, chunkname))
}

fn abc(op: u32, a: u32, b: u32, c: u32) -> u32 {
    op | a << 6 | c << 14 | b << 23
}
fn abx(op: u32, a: u32, bx: u32) -> u32 {
    op | a << 6 | bx << 14
}
fn asbx(op: u32, a: u32, s: i32) -> u32 {
    abx(op, a, (s + 131071) as u32)
}

struct Out {
    constants: Vec<Constant>,
    index: HashMap<Vec<u8>, u32>,
    code: Vec<u32>,
    lines: Vec<i32>,
    scratch: u32,
}

impl Out {
    fn konst(&mut self, c: Constant) -> u32 {
        let key = match &c {
            Constant::Nil => b"n".to_vec(),
            Constant::Bool(b) => vec![b'b', u8::from(*b)],
            Constant::Int(i) => [b"i".as_slice(), &i.to_le_bytes()].concat(),
            Constant::Num(v) => [b"f".as_slice(), &v.to_bits().to_le_bytes()].concat(),
            Constant::Str(s) => [b"s".as_slice(), s].concat(),
        };
        if let Some(i) = self.index.get(&key) {
            return *i;
        }
        let i = self.constants.len() as u32;
        self.constants.push(c);
        self.index.insert(key, i);
        i
    }
    fn emit(&mut self, w: u32, line: i32) {
        self.code.push(w);
        self.lines.push(line);
    }
    /// An RK operand for constant `c`, loading it into scratch `n` when its
    /// index does not fit.
    fn rk(&mut self, c: Constant, n: u32, line: i32) -> u32 {
        let k = self.konst(c);
        if k < 256 {
            return k | 256;
        }
        let r = self.scratch + n;
        self.emit(abx(1, r, k), line);
        r
    }
}

fn translate(protos: &[RawProto], index: usize, fr2: bool, upvalues: Vec<(bool, u8)>, env_from_parent: (bool, u8),
    v21: bool, source: &Option<Bytes>) -> Result<Proto> {
    let p = &protos[index];
    let names: &[&str] = if v21 { &OPS_21 } else { &OPS_20 };
    let mut upvalues = upvalues;
    let env = upvalues.len() as u32;
    upvalues.push(env_from_parent);
    let mut out = Out { constants: Vec::new(), index: HashMap::new(), code: Vec::new(), lines: Vec::new(), scratch: u32::from(p.frame) };
    let mut children: Vec<Arc<Proto>> = Vec::new();
    let mut child_index: HashMap<usize, u32> = HashMap::new();
    let mut map = Vec::with_capacity(p.code.len() + 1);
    let mut jumps: Vec<(usize, usize)> = Vec::new();
    let kstr = |d: u32| -> Result<Bytes> {
        match p.kgc.get(d as usize) {
            Some(Kgc::Str(s)) => Ok(s.clone()),
            other => bail!("LuaJIT string constant {d}: {other:?}"),
        }
    };
    let knum = |d: u32| -> Result<f64> { p.kn.get(d as usize).copied().context("LuaJIT number constant") };
    let pri = |d: u32| match d {
        0 => Constant::Nil,
        1 => Constant::Bool(false),
        _ => Constant::Bool(true),
    };
    for (pc, &w) in p.code.iter().enumerate() {
        map.push(out.code.len());
        let line = p.lines.get(pc).copied().unwrap_or(p.first_line) as i32;
        let op = (w & 0xff) as usize;
        let a = (w >> 8) & 0xff;
        let c = (w >> 16) & 0xff;
        let b = w >> 24;
        let d = w >> 16;
        let target = (pc as i64 + 1 + i64::from(d) - 0x8000) as usize;
        let name = *names.get(op).with_context(|| format!("LuaJIT opcode {op}"))?;
        let mut jump = |out: &mut Out, word: u32| {
            jumps.push((out.code.len(), target));
            out.emit(word, line);
        };
        match name {
            "ISLT" | "ISGE" | "ISLE" | "ISGT" => {
                let (code, flag) = match name {
                    "ISLT" => (32, 1),
                    "ISGE" => (32, 0),
                    "ISLE" => (33, 1),
                    _ => (33, 0),
                };
                out.emit(abc(code, flag, a, d), line);
            }
            "ISEQV" | "ISNEV" => out.emit(abc(31, u32::from(name == "ISEQV"), a, d), line),
            "ISEQS" | "ISNES" => {
                let k = out.rk(Constant::Str(kstr(d)?), 0, line);
                out.emit(abc(31, u32::from(name == "ISEQS"), a, k), line);
            }
            "ISEQN" | "ISNEN" => {
                let k = out.rk(Constant::Num(knum(d)?), 0, line);
                out.emit(abc(31, u32::from(name == "ISEQN"), a, k), line);
            }
            "ISEQP" | "ISNEP" => {
                let k = out.rk(pri(d), 0, line);
                out.emit(abc(31, u32::from(name == "ISEQP"), a, k), line);
            }
            "ISTC" => out.emit(abc(35, a, d, 1), line),
            "ISFC" => out.emit(abc(35, a, d, 0), line),
            "IST" => out.emit(abc(34, d, 0, 1), line),
            "ISF" => out.emit(abc(34, d, 0, 0), line),
            "MOV" => out.emit(abc(0, a, d, 0), line),
            "NOT" => out.emit(abc(27, a, d, 0), line),
            "UNM" => out.emit(abc(25, a, d, 0), line),
            "LEN" => out.emit(abc(28, a, d, 0), line),
            "ADDVN" | "SUBVN" | "MULVN" | "DIVVN" | "MODVN" | "ADDNV" | "SUBNV" | "MULNV" | "DIVNV" | "MODNV" | "ADDVV" | "SUBVV"
            | "MULVV" | "DIVVV" | "MODVV" | "POW" => {
                let code = match &name[..3] {
                    "ADD" => 13,
                    "SUB" => 14,
                    "MUL" => 15,
                    "DIV" => 18,
                    "MOD" => 16,
                    _ => 17,
                };
                let (x, y) = if name.ends_with("VN") {
                    (b, out.rk(Constant::Num(knum(c)?), 0, line))
                } else if name.ends_with("NV") {
                    (out.rk(Constant::Num(knum(c)?), 0, line), b)
                } else {
                    (b, c)
                };
                out.emit(abc(code, a, x, y), line);
            }
            "CAT" => out.emit(abc(29, a, b, c), line),
            "KSTR" => {
                let k = out.konst(Constant::Str(kstr(d)?));
                out.emit(abx(1, a, k), line);
            }
            "KCDATA" => {
                let v = match p.kgc.get(d as usize) {
                    Some(Kgc::Num(v)) => *v,
                    other => bail!("LuaJIT cdata constant {other:?}"),
                };
                let k = out.konst(Constant::Num(v));
                out.emit(abx(1, a, k), line);
            }
            "KSHORT" => {
                let k = out.konst(Constant::Num(f64::from(d as u16 as i16)));
                out.emit(abx(1, a, k), line);
            }
            "KNUM" => {
                let k = out.konst(Constant::Num(knum(d)?));
                out.emit(abx(1, a, k), line);
            }
            "KPRI" => match d {
                0 => out.emit(abc(4, a, 0, 0), line),
                1 => out.emit(abc(3, a, 0, 0), line),
                _ => out.emit(abc(3, a, 1, 0), line),
            },
            "KNIL" => out.emit(abc(4, a, d.saturating_sub(a), 0), line),
            "UGET" => out.emit(abc(5, a, d, 0), line),
            "USETV" => out.emit(abc(9, d, a, 0), line),
            "USETS" | "USETN" | "USETP" => {
                let value = match name {
                    "USETS" => Constant::Str(kstr(d)?),
                    "USETN" => Constant::Num(knum(d)?),
                    _ => pri(d),
                };
                let k = out.konst(value);
                out.emit(abx(1, out.scratch, k), line);
                out.emit(abc(9, out.scratch, a, 0), line);
            }
            "UCLO" => jump(&mut out, asbx(30, a + 1, 0)),
            "FNEW" => {
                let child = match p.kgc.get(d as usize) {
                    Some(Kgc::Child(i)) => *i,
                    other => bail!("LuaJIT FNEW constant {other:?}"),
                };
                let ci = match child_index.get(&child) {
                    Some(i) => *i,
                    None => {
                        let desc = protos[child].uv.iter().map(|u| ((u & 0x8000) != 0, (u & 0xff) as u8)).collect();
                        let proto = translate(protos, child, fr2, desc, (false, env as u8), v21, source)?;
                        children.push(Arc::new(proto));
                        let i = (children.len() - 1) as u32;
                        child_index.insert(child, i);
                        i
                    }
                };
                out.emit(abx(44, a, ci), line);
            }
            "TNEW" => out.emit(abc(11, a, 0, 0), line),
            "TDUP" => {
                let entries = match p.kgc.get(d as usize) {
                    Some(Kgc::Table(e)) => e.clone(),
                    other => bail!("LuaJIT TDUP constant {other:?}"),
                };
                out.emit(abc(11, a, 0, 0), line);
                for (k, v) in entries {
                    let kr = out.rk(k, 0, line);
                    let vr = out.rk(v, 1, line);
                    out.emit(abc(10, a, kr, vr), line);
                }
            }
            "GGET" => {
                let k = out.rk(Constant::Str(kstr(d)?), 0, line);
                out.emit(abc(6, a, env, k), line);
            }
            "GSET" => {
                let k = out.rk(Constant::Str(kstr(d)?), 0, line);
                out.emit(abc(8, env, k, a), line);
            }
            "TGETV" | "TGETR" => out.emit(abc(7, a, b, c), line),
            "TGETS" => {
                let k = out.rk(Constant::Str(kstr(c)?), 0, line);
                out.emit(abc(7, a, b, k), line);
            }
            "TGETB" => {
                let k = out.rk(Constant::Num(f64::from(c)), 0, line);
                out.emit(abc(7, a, b, k), line);
            }
            "TSETV" | "TSETR" => out.emit(abc(10, b, c, a), line),
            "TSETS" => {
                let k = out.rk(Constant::Str(kstr(c)?), 0, line);
                out.emit(abc(10, b, k, a), line);
            }
            "TSETB" => {
                let k = out.rk(Constant::Num(f64::from(c)), 0, line);
                out.emit(abc(10, b, k, a), line);
            }
            "TSETM" => {
                // The number's low 32 bits are the first index.
                let start = (knum(d)?.to_bits() & 0xffff_ffff) as u32 as i32;
                let k = out.konst(Constant::Num(f64::from(start)));
                out.emit(abx(LJ_TSETM, a, k), line);
            }
            "CALLM" | "CALL" => {
                let nargs = if name == "CALLM" { 0 } else { c };
                let code = if fr2 { FCALL } else { 36 };
                // LuaJIT B = results + 1 and C = args + 1; CALLM adds MULTRES.
                out.emit(abc(code, a, nargs, b), line);
            }
            "CALLMT" | "CALLT" => {
                let nargs = if name == "CALLMT" { 0 } else { d };
                let code = if fr2 { FTAILCALL } else { 37 };
                out.emit(abc(code, a, nargs, 0), line);
            }
            "ITERC" | "ITERN" => out.emit(abc(41, a - 3, 0, b - 1), line),
            "ITERL" | "IITERL" => jump(&mut out, asbx(42, a - 1, 0)),
            "VARG" => out.emit(abc(45, a, b, 0), line),
            "ISNEXT" => jump(&mut out, asbx(30, 0, 0)),
            "RETM" => out.emit(abc(38, a, 0, 0), line),
            "RET" => out.emit(abc(38, a, d, 0), line),
            "RET0" => out.emit(abc(38, a, 1, 0), line),
            "RET1" => out.emit(abc(38, a, 2, 0), line),
            "FORI" => jump(&mut out, asbx(LJ_FORI, a, 0)),
            "FORL" | "IFORL" => jump(&mut out, asbx(LJ_FORL, a, 0)),
            "LOOP" | "ILOOP" => out.emit(asbx(30, 0, 0), line),
            "JMP" => jump(&mut out, asbx(30, 0, 0)),
            other => bail!("LuaJIT opcode {other} in bytecode dump"),
        }
    }
    map.push(out.code.len());
    for (at, old) in jumps {
        let to = *map.get(old).context("LuaJIT jump target")?;
        let offset = to as i64 - at as i64 - 1;
        let w = out.code[at];
        out.code[at] = (w & 0x3fff) | (((offset + 131071) as u32) << 14);
    }
    let stack = u32::from(p.frame) + 2;
    ensure!(stack <= 255, "LuaJIT frame size");
    Ok(Proto {
        source: source.clone(),
        line: p.first_line as i32,
        params: p.params,
        vararg: p.flags & 2 != 0,
        stack: stack as u8,
        code: out.code,
        constants: out.constants,
        upvalues,
        protos: children,
        lines: out.lines,
        compat_arg: false,
        env_upvalue: Some(env as u8),
    })
}

/// Parse a LuaJIT bytecode dump; `chunkname` names a stripped dump.
pub fn load(bytes: &[u8], chunkname: &str) -> Result<Arc<Proto>> {
    let (protos, fr2, name) = read(bytes)?;
    let v21 = bytes[3] == 2;
    let source = Some(name.unwrap_or_else(|| Arc::from(chunkname.as_bytes())));
    let main = protos.len() - 1;
    let mut proto = translate(&protos, main, fr2, Vec::new(), (true, 0), v21, &source)?;
    proto.upvalues = vec![(true, 0)];
    proto.env_upvalue = Some(0);
    Ok(Arc::new(proto))
}
