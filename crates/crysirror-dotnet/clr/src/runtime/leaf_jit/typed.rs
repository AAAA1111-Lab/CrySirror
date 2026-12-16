// SPDX-License-Identifier: MPL-2.0
//! Bounded forward CIL control flow. Only side-effect-free, non-trapping
//! operations may be speculated across a select. No guest pointers enter IR.
use super::{HashSet, MethodBody, MethodSig, TypeSig, Value, lower::Plan};
use std::fmt::Write;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Int,
    Single,
    Wide,
}
use Kind::*;

fn kind(t: &TypeSig) -> Option<Kind> {
    match t {
        TypeSig::Bool | TypeSig::I4 | TypeSig::U4 => Some(Int),
        TypeSig::R4 => Some(Single),
        _ => None,
    }
}

pub(super) fn candidate(sig: &MethodSig, b: &MethodBody) -> bool {
    !sig.has_this
        && !sig.explicit_this
        && sig.generic_arity == 0
        && sig.calling_convention == 0
        && sig.sentinel.is_none()
        && (1..=4).contains(&sig.params.len())
        && b.locals.len() <= 8
        && b.exception_clauses.is_empty()
        && (4..=256).contains(&b.code.len())
        && b.code.last() == Some(&0x2a)
        && sig
            .params
            .iter()
            .chain([&sig.return_type])
            .chain(&b.locals)
            .all(|t| kind(t).is_some())
}

#[derive(Debug)]
pub(super) struct Method {
    pub plan: Plan,
    float_mask: u8,
    result: Kind,
}
impl Method {
    pub fn words(&self, args: &[Value]) -> Option<[i32; 4]> {
        let mut words = [0; 4];
        for (i, v) in args.iter().enumerate() {
            words[i] = match (self.float_mask & (1 << i) != 0, v) {
                (false, Value::I32(n)) => *n,
                (true, Value::F32(n)) => n.to_bits() as i32,
                _ => return None,
            };
        }
        Some(words)
    }
    pub fn decode(&self, bits: u64) -> Option<(Value, u16)> {
        // Wide arithmetic preserves the VM's unrounded result and therefore
        // requires a single fixed path cost. Other results carry their cost.
        if self.result == Wide {
            return Some((Value::F64(f64::from_bits(bits)), self.plan.count));
        }
        let steps = u16::try_from(bits >> 32).ok()?;
        if steps == 0 || steps > self.plan.count {
            return None;
        }
        Some((
            if self.result == Int {
                Value::I32(bits as i32)
            } else {
                Value::F32(f32::from_bits(bits as u32))
            },
            steps,
        ))
    }
}

#[derive(Clone)]
struct Reg(Kind, String);
#[derive(Clone, Default)]
struct State {
    stack: Vec<Reg>,
    locals: Vec<Option<Reg>>,
    count: u16,
}
struct Emit<'a> {
    ir: String,
    args: Vec<Reg>,
    body: &'a MethodBody,
    starts: &'a HashSet<usize>,
    budget: u16,
    serial: u16,
    result: Option<Kind>,
    max: u16,
}
impl Emit<'_> {
    fn emit(&mut self, inst: String) -> String {
        self.serial += 1;
        let n = format!("%r{}", self.serial);
        writeln!(self.ir, "  {n} = {inst}").unwrap();
        n
    }
    fn widen(&mut self, v: Reg) -> Option<String> {
        match v.0 {
            Int => None,
            Wide => Some(v.1),
            Single => Some(self.emit(format!("fpext float {} to double", v.1))),
        }
    }
    fn compare(&mut self, s: &mut State, k: u8) -> Option<String> {
        let b = s.stack.pop()?;
        let a = s.stack.pop()?;
        let i = usize::from(k.checked_sub(3)?);
        let op = if a.0 == Int && b.0 == Int {
            let pred = [
                "eq", "sge", "sgt", "sle", "slt", "ne", "uge", "ugt", "ule", "ult",
            ]
            .get(i)?;
            format!("icmp {pred} i32 {}, {}", a.1, b.1)
        } else {
            let pred = [
                "oeq", "oge", "ogt", "ole", "olt", "une", "uge", "ugt", "ule", "ult",
            ]
            .get(i)?;
            format!("fcmp {pred} double {}, {}", self.widen(a)?, self.widen(b)?)
        };
        Some(self.emit(op))
    }
    fn path(&mut self, mut s: State, mut pc: usize, depth: u8) -> Option<String> {
        let body = self.body;
        let code = &body.code;
        if depth > 4 {
            return None;
        }
        loop {
            self.budget = self.budget.checked_sub(1)?;
            if s.count > 64
                || s.stack.len() > usize::from(body.max_stack)
                || !self.starts.contains(&pc)
            {
                return None;
            }
            let op = *code.get(pc)?;
            pc += 1;
            let input = |pc: &mut usize| {
                let v = *code.get(*pc)?;
                *pc += 1;
                Some(v)
            };
            let word = |pc: &mut usize| {
                let v = i32::from_le_bytes(code.get(*pc..*pc + 4)?.try_into().ok()?);
                *pc += 4;
                Some(v)
            };
            match op {
                0x00 => {}
                0x02..=0x05 | 0x0e => {
                    let i = if op == 0x0e { input(&mut pc)? } else { op - 2 };
                    s.stack.push(self.args.get(i as usize)?.clone());
                }
                0x06..=0x09 | 0x11 => {
                    let i = if op == 0x11 { input(&mut pc)? } else { op - 6 };
                    s.stack.push(s.locals.get(i as usize)?.as_ref()?.clone());
                }
                0x0a..=0x0d | 0x13 => {
                    let i = if op == 0x13 { input(&mut pc)? } else { op - 10 } as usize;
                    let v = s.stack.pop()?;
                    if (kind(body.locals.get(i)?)? == Int) != (v.0 == Int) {
                        return None;
                    }
                    *s.locals.get_mut(i)? = Some(v);
                }
                0x15..=0x20 => {
                    let val = match op {
                        0x20 => word(&mut pc)?,
                        0x1f => input(&mut pc)? as i8 as i32,
                        _ => i32::from(op) - 22,
                    };
                    s.stack.push(Reg(Int, val.to_string()));
                }
                0x22 => {
                    let bits = word(&mut pc)?;
                    s.stack.push(Reg(
                        Single,
                        self.emit(format!("bitcast i32 {bits} to float")),
                    ));
                }
                0x25 => s.stack.push(s.stack.last()?.clone()),
                0x26 => {
                    s.stack.pop()?;
                }
                0x2b..=0x44 => {
                    let (k, off) = if op <= 0x37 {
                        (op - 0x2b, input(&mut pc)? as i8 as i32)
                    } else {
                        (op - 0x38, word(&mut pc)?)
                    };
                    let target = pc.checked_add(usize::try_from(off).ok()?)?;
                    if k == 0 {
                        pc = target;
                    } else {
                        let pred = if k <= 2 {
                            let Reg(Int, val) = s.stack.pop()? else {
                                return None;
                            };
                            let cond = if k == 1 { "eq" } else { "ne" };
                            self.emit(format!("icmp {cond} i32 {val}, 0"))
                        } else {
                            self.compare(&mut s, k)?
                        };
                        s.count += 1;
                        let a = self.path(s.clone(), target, depth + 1)?;
                        let b = self.path(s, pc, depth + 1)?;
                        return Some(self.emit(format!("select i1 {pred}, i64 {a}, i64 {b}")));
                    }
                }
                0x58..=0x5b | 0x5f..=0x61 => {
                    let b = s.stack.pop()?;
                    let a = s.stack.pop()?;
                    let v = if a.0 == Int && b.0 == Int {
                        let inst = match op {
                            0x58 => "add",
                            0x59 => "sub",
                            0x5a => "mul",
                            0x5f => "and",
                            0x60 => "or",
                            0x61 => "xor",
                            _ => return None,
                        };
                        Reg(Int, self.emit(format!("{inst} i32 {}, {}", a.1, b.1)))
                    } else {
                        let inst = ["fadd", "fsub", "fmul", "fdiv"].get((op - 0x58) as usize)?;
                        let a = self.widen(a)?;
                        let b = self.widen(b)?;
                        Reg(Wide, self.emit(format!("{inst} double {a}, {b}")))
                    };
                    s.stack.push(v);
                }
                0x65 => {
                    let Reg(k, v) = s.stack.pop()?;
                    let inst = match k {
                        Int => "sub i32 0,",
                        Single => "fneg float",
                        Wide => "fneg double",
                    };
                    s.stack.push(Reg(k, self.emit(format!("{inst} {v}"))));
                }
                0xfe => {
                    let k = *[3, 5, 10, 7, 12].get(usize::from(input(&mut pc)?.checked_sub(1)?))?;
                    let c = self.compare(&mut s, k)?;
                    s.stack
                        .push(Reg(Int, self.emit(format!("zext i1 {c} to i32"))));
                }
                0x2a if s.stack.len() == 1 && s.count > 0 => {
                    let Reg(k, v) = s.stack.pop()?;
                    if self
                        .result
                        .is_some_and(|old| old != k || (k == Wide && s.count != self.max))
                    {
                        return None;
                    }
                    self.max = self.max.max(s.count);
                    self.result = Some(k);
                    if k == Wide {
                        return Some(self.emit(format!("bitcast double {v} to i64")));
                    }
                    let bits = if k == Single {
                        self.emit(format!("bitcast float {v} to i32"))
                    } else {
                        v
                    };
                    let x = self.emit(format!("zext i32 {bits} to i64"));
                    return Some(self.emit(format!("or i64 {x}, {}", u64::from(s.count) << 32)));
                }
                _ => return None,
            }
            s.count += 1;
        }
    }
}

pub(super) fn compile(
    sig: &MethodSig,
    body: &MethodBody,
    starts: &HashSet<usize>,
) -> Option<Method> {
    if !candidate(sig, body) || !(4..=65).contains(&starts.len()) {
        return None;
    }
    let mut e = Emit {
        ir: "define i64 @leaf(i32 %a0, i32 %a1, i32 %a2, i32 %a3) nounwind {\n".into(),
        args: vec![],
        body,
        starts,
        budget: 160,
        serial: 0,
        result: None,
        max: 0,
    };
    let mut float_mask = 0;
    for (i, t) in sig.params.iter().enumerate() {
        let k = kind(t)?;
        let v = if k == Single {
            float_mask |= 1 << i;
            e.emit(format!("bitcast i32 %a{i} to float"))
        } else {
            format!("%a{i}")
        };
        e.args.push(Reg(k, v));
    }
    // Leave reads of unassigned locals to the interpreter.
    let s = State {
        locals: vec![None; body.locals.len()],
        ..Default::default()
    };
    let ret = e.path(s, 0, 0)?;
    let result = e.result?;
    if (result == Int) != (kind(&sig.return_type)? == Int) {
        return None;
    }
    writeln!(e.ir, "  ret i64 {ret}\n}}").ok()?;
    Some(Method {
        plan: Plan {
            ir: e.ir,
            count: e.max,
            last_pc: body.code.len() - 1,
        },
        float_mask,
        result,
    })
}
