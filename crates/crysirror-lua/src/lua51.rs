// SPDX-License-Identifier: MPL-2.0
//! Lua 5.1 binary chunks (`luac` 5.1, as shipped by cocos2d-x 0.x–2.x
//! games), translated into the interpreter's Lua 5.3 instruction words.
//!
//! The 5.1 and 5.3 encodings share the field layout (op 6, A 8, C 9, B 9
//! bits, RK bit 256, sBx bias 131071). Differences handled here:
//! `GETGLOBAL`/`SETGLOBAL` index an environment upvalue appended to every
//! function (`_ENV` of 5.2+); `LOADNIL` ranges are re-based; `TFORLOOP`
//! plus its `JMP` becomes `TFORCALL` plus `TFORLOOP`; `CLOSE` becomes a
//! closing `JMP`; `CLOSURE` pseudo-instructions become upvalue descriptors;
//! the raw `SETLIST` block word becomes `EXTRAARG`. Jump offsets are
//! remapped where an instruction expands.
use crate::chunk::{Bytes, Constant, Proto};
use anyhow::{Context, Result, bail, ensure};
use std::sync::Arc;

const MAX_CHUNK: usize = 64 << 20;
const MAX_ITEMS: usize = 1 << 22;

struct Raw {
    source: Option<Bytes>,
    line: i32,
    nups: u8,
    params: u8,
    vararg: u8,
    stack: u8,
    code: Vec<u32>,
    constants: Vec<Constant>,
    protos: Vec<Raw>,
    lines: Vec<i32>,
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
    size_t: usize,
    int: usize,
    big: bool,
}

impl Reader<'_> {
    fn take(&mut self, n: usize) -> Result<&[u8]> {
        let end = self.at.checked_add(n).context("Lua 5.1 chunk extent")?;
        let out = self.bytes.get(self.at..end).context("truncated Lua 5.1 chunk")?;
        self.at = end;
        Ok(out)
    }
    fn byte(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }
    fn uint(&mut self, width: usize) -> Result<u64> {
        let big = self.big;
        let raw = self.take(width)?;
        let mut v = 0u64;
        for (n, b) in raw.iter().enumerate() {
            let shift = if big { 8 * (width - 1 - n) } else { 8 * n };
            v |= u64::from(*b) << shift;
        }
        Ok(v)
    }
    fn int(&mut self) -> Result<i32> {
        let w = self.int;
        Ok(self.uint(w)? as i32)
    }
    fn count(&mut self) -> Result<usize> {
        let n = self.int()?;
        ensure!((0..=MAX_ITEMS as i32).contains(&n), "Lua 5.1 chunk item count {n}");
        Ok(n as usize)
    }
    fn instruction(&mut self) -> Result<u32> {
        Ok(self.uint(4)? as u32)
    }
    fn string(&mut self) -> Result<Option<Bytes>> {
        let w = self.size_t;
        let n = usize::try_from(self.uint(w)?)?;
        if n == 0 {
            return Ok(None);
        }
        ensure!(n <= MAX_CHUNK, "Lua 5.1 string budget");
        let s = self.take(n)?;
        Ok(Some(Arc::from(&s[..n - 1])))
    }
    fn number(&mut self) -> Result<f64> {
        let bits = self.uint(8)?;
        Ok(f64::from_bits(bits))
    }
    fn function(&mut self, depth: usize, parent: Option<&Bytes>) -> Result<Raw> {
        ensure!(depth < 200, "Lua 5.1 prototype nesting");
        let source = self.string()?.or_else(|| parent.cloned());
        let line = self.int()?;
        let _last = self.int()?;
        let nups = self.byte()?;
        let params = self.byte()?;
        let vararg = self.byte()?;
        let stack = self.byte()?;
        let n = self.count()?;
        let code = (0..n).map(|_| self.instruction()).collect::<Result<Vec<_>>>()?;
        let n = self.count()?;
        let mut constants = Vec::with_capacity(n);
        for _ in 0..n {
            constants.push(match self.byte()? {
                0 => Constant::Nil,
                1 => Constant::Bool(self.byte()? != 0),
                3 => Constant::Num(self.number()?),
                4 => Constant::Str(self.string()?.unwrap_or_else(|| Arc::from(&b""[..]))),
                other => bail!("Lua 5.1 constant tag {other}"),
            });
        }
        let n = self.count()?;
        let mut protos = Vec::with_capacity(n);
        for _ in 0..n {
            protos.push(self.function(depth + 1, source.as_ref())?);
        }
        let n = self.count()?;
        let lines = (0..n).map(|_| self.int()).collect::<Result<Vec<_>>>()?;
        for _ in 0..self.count()? {
            self.string()?;
            self.int()?;
            self.int()?;
        }
        for _ in 0..self.count()? {
            self.string()?;
        }
        Ok(Raw { source, line, nups, params, vararg, stack, code, constants, protos, lines })
    }
}

fn op(w: u32) -> u32 {
    w & 0x3f
}
fn fa(w: u32) -> u32 {
    (w >> 6) & 0xff
}
fn fb(w: u32) -> u32 {
    (w >> 23) & 0x1ff
}
fn fc(w: u32) -> u32 {
    (w >> 14) & 0x1ff
}
fn fbx(w: u32) -> u32 {
    w >> 14
}
fn sbx(w: u32) -> i32 {
    (w >> 14) as i32 - 131071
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

/// 5.1 opcode -> 5.3 opcode for the one-to-one cases.
const DIRECT: [(u32, u32); 25] = [
    (0, 0), (1, 1), (2, 3), (4, 5), (6, 7), (8, 9), (9, 10), (10, 11), (11, 12), (12, 13), (13, 14), (14, 15),
    (15, 18), (16, 16), (17, 17), (18, 25), (19, 27), (20, 28), (21, 29), (23, 31), (24, 32), (25, 33), (26, 34),
    (27, 35), (37, 45),
];

/// Translate `raw` whose upvalue descriptors `upvalues` the parent's
/// `CLOSURE` supplied; the environment is upvalue `upvalues.len()`.
fn translate(raw: &Raw, mut upvalues: Vec<(bool, u8)>, env_from_parent: (bool, u8)) -> Result<Proto> {
    let env = upvalues.len() as u32;
    upvalues.push(env_from_parent);
    let scratch = u32::from(raw.stack);
    let mut out: Vec<(usize, Vec<u32>)> = Vec::with_capacity(raw.code.len());
    let mut children: Vec<Option<Arc<Proto>>> = (0..raw.protos.len()).map(|_| None).collect();
    let mut pc = 0;
    // Jumps to fix: (output block, index in block, old target pc, opcode).
    let mut jumps: Vec<(usize, usize, usize)> = Vec::new();
    let mut used_scratch = false;
    while pc < raw.code.len() {
        let w = raw.code[pc];
        let o = op(w);
        let a = fa(w);
        let mut block = Vec::new();
        let target = |pc: usize, w: u32| (pc as i64 + 1 + i64::from(sbx(w))) as usize;
        if let Some((_, to)) = DIRECT.iter().find(|(from, _)| *from == o) {
            block.push((w & !0x3f) | to);
        } else {
            match o {
                3 => block.push(abc(4, a, fb(w).saturating_sub(a), 0)),
                5 => {
                    let k = fbx(w);
                    if k < 256 {
                        block.push(abc(6, a, env, k | 256));
                    } else {
                        block.push(abx(1, a, k));
                        block.push(abc(6, a, env, a));
                    }
                }
                7 => {
                    let k = fbx(w);
                    if k < 256 {
                        block.push(abc(8, env, k | 256, a));
                    } else {
                        used_scratch = true;
                        block.push(abx(1, scratch, k));
                        block.push(abc(8, env, scratch, a));
                    }
                }
                22 => {
                    jumps.push((out.len(), 0, target(pc, w)));
                    block.push(asbx(30, 0, 0));
                }
                28 => block.push((w & !0x3f) | 36),
                29 => block.push((w & !0x3f) | 37),
                30 => block.push((w & !0x3f) | 38),
                31 => {
                    jumps.push((out.len(), 0, target(pc, w)));
                    block.push(asbx(39, a, 0));
                }
                32 => {
                    jumps.push((out.len(), 0, target(pc, w)));
                    block.push(asbx(40, a, 0));
                }
                33 => {
                    // TFORLOOP A C; JMP back -> TFORCALL A C; TFORLOOP A+2 back.
                    let next = *raw.code.get(pc + 1).context("TFORLOOP without JMP")?;
                    ensure!(op(next) == 22, "Lua 5.1 TFORLOOP must precede a JMP");
                    block.push(abc(41, a, 0, fc(w)));
                    jumps.push((out.len(), 1, target(pc + 1, next)));
                    block.push(asbx(42, a + 2, 0));
                    out.push((pc, block));
                    // The JMP's slot keeps the pc map aligned.
                    out.push((pc + 1, Vec::new()));
                    pc += 2;
                    continue;
                }
                34 => {
                    if fc(w) == 0 {
                        let n = *raw.code.get(pc + 1).context("SETLIST block word")?;
                        block.push(w & !0x3f | 43);
                        block.push(46 | n << 6);
                        out.push((pc, block));
                        out.push((pc + 1, Vec::new()));
                        pc += 2;
                        continue;
                    }
                    block.push((w & !0x3f) | 43);
                }
                35 => block.push(asbx(30, a + 1, 0)),
                36 => {
                    // CLOSURE A Bx and its upvalue pseudo-instructions.
                    let index = fbx(w) as usize;
                    let child = raw.protos.get(index).context("Lua 5.1 CLOSURE index")?;
                    let mut desc = Vec::with_capacity(usize::from(child.nups));
                    for k in 0..usize::from(child.nups) {
                        let p = *raw.code.get(pc + 1 + k).context("CLOSURE upvalue")?;
                        desc.push(match op(p) {
                            0 => (true, fb(p) as u8),
                            4 => (false, fb(p) as u8),
                            other => bail!("Lua 5.1 CLOSURE pseudo-instruction {other}"),
                        });
                    }
                    if children[index].is_none() {
                        children[index] = Some(Arc::new(translate(child, desc, (false, env as u8))?));
                    }
                    block.push(abx(44, a, index as u32));
                    out.push((pc, block));
                    for k in 0..usize::from(child.nups) {
                        // Placeholders keep jump targets into the run valid.
                        out.push((pc + 1 + k, vec![asbx(30, 0, 0)]));
                    }
                    pc += 1 + usize::from(child.nups);
                    continue;
                }
                other => bail!("Lua 5.1 opcode {other}"),
            }
        }
        out.push((pc, block));
        pc += 1;
    }
    // New pc of each old pc.
    let mut map = vec![0usize; raw.code.len() + 1];
    let mut at = 0;
    for (old, block) in &out {
        map[*old] = at;
        at += block.len();
    }
    map[raw.code.len()] = at;
    let mut starts = Vec::with_capacity(out.len());
    let mut acc = 0;
    for (_, block) in &out {
        starts.push(acc);
        acc += block.len();
    }
    for (bi, idx, old_target) in jumps {
        let from = starts[bi] + idx;
        let to = *map.get(old_target).context("Lua 5.1 jump target")?;
        let word = out[bi].1[idx];
        let offset = to as i64 - from as i64 - 1;
        out[bi].1[idx] = (word & 0x3fff) | (((offset + 131071) as u32) << 14);
    }
    let mut code = Vec::with_capacity(acc);
    let mut lines = Vec::with_capacity(acc);
    for (old, block) in &out {
        let line = raw.lines.get(*old).copied().unwrap_or(raw.line);
        for w in block {
            code.push(*w);
            lines.push(line);
        }
    }
    let protos = children.into_iter().enumerate().map(|(i, c)| match c {
        Some(c) => Ok(c),
        // A prototype no CLOSURE instantiates still translates.
        None => Ok(Arc::new(translate(&raw.protos[i], Vec::new(), (false, env as u8))?)),
    }).collect::<Result<Vec<_>>>()?;
    let stack = u32::from(raw.stack) + u32::from(used_scratch) + 1;
    ensure!(stack <= 255, "Lua 5.1 frame size");
    Ok(Proto {
        source: raw.source.clone(),
        line: raw.line,
        params: raw.params,
        vararg: raw.vararg & 2 != 0,
        stack: stack as u8,
        code,
        constants: raw.constants.clone(),
        upvalues,
        protos,
        lines,
        compat_arg: raw.vararg & 4 != 0,
        env_upvalue: Some(env as u8),
    })
}

/// Parse a Lua 5.1 binary chunk.
pub fn load(bytes: &[u8]) -> Result<Arc<Proto>> {
    ensure!(bytes.len() <= MAX_CHUNK, "Lua 5.1 chunk budget");
    ensure!(bytes.starts_with(b"\x1bLua\x51") && bytes.len() >= 12, "not a Lua 5.1 binary chunk");
    let h = &bytes[5..12];
    ensure!(h[0] == 0, "Lua 5.1 chunk format {}", h[0]);
    ensure!(matches!(h[2], 4 | 8) && matches!(h[3], 4 | 8) && h[4] == 4 && h[5] == 8 && h[6] == 0,
        "Lua 5.1 chunk sizes {h:?} (int, size_t, instruction, number, integral)");
    let mut r = Reader { bytes, at: 12, size_t: usize::from(h[3]), int: usize::from(h[2]), big: h[1] == 0 };
    let raw = r.function(0, None)?;
    ensure!(r.at == bytes.len(), "trailing bytes after Lua 5.1 chunk");
    // The main chunk's only upvalue is the global environment.
    let mut main = translate(&raw, Vec::new(), (true, 0))?;
    main.upvalues = vec![(true, 0)];
    main.env_upvalue = Some(0);
    Ok(Arc::new(main))
}
