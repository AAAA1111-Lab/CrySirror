// SPDX-License-Identifier: MPL-2.0
//! Generate canonical LLVM IR from validated, straight-line CIL. No guest
//! strings, symbols, addresses, attributes or compiler options enter the IR.
use crate::metadata::{MethodBody, MethodSig, TypeSig};
use std::fmt::Write;

#[derive(Debug, Clone)]
pub(super) struct Plan {
    pub ir: String,
    pub count: u16,
    pub last_pc: usize,
}

pub(super) fn candidate(sig: &MethodSig, body: &MethodBody) -> bool {
    !(sig.has_this
        || sig.explicit_this
        || sig.generic_arity != 0
        || sig.calling_convention != 0
        || sig.sentinel.is_some()
        || !(1..=4).contains(&sig.params.len())
        || !sig
            .params
            .iter()
            .chain([&sig.return_type])
            .all(|t| matches!(t, TypeSig::I4 | TypeSig::U4))
        || body.locals.len() > 32
        || !body
            .locals
            .iter()
            .all(|ty| matches!(ty, TypeSig::I4 | TypeSig::U4))
        || !body.exception_clauses.is_empty()
        || !(4..=320).contains(&body.code.len())
        || body.code.last() != Some(&0x2a))
}

pub(super) fn eligible(
    sig: &MethodSig,
    body: &MethodBody,
    boundaries: &super::HashSet<usize>,
) -> bool {
    candidate(sig, body)
        && !(
            // The CLR already validated instruction starts. Exclude calls,
            // jumps, memory and checked arithmetic before allocating a job.
            // Operand bytes may coincidentally contain any of these opcodes.
            !(4..=65).contains(&boundaries.len())
                || boundaries.iter().any(|&pc| match body.code[pc] {
                    0x00
                    | 0x02..=0x0e
                    | 0x11
                    | 0x13
                    | 0x15..=0x20
                    | 0x25
                    | 0x26
                    | 0x58..=0x5a
                    | 0x5f..=0x66 => false,
                    0x2a => pc + 1 != body.code.len(),
                    _ => true,
                })
        )
}

pub(super) fn lower(arity: usize, body: &MethodBody) -> Option<Plan> {
    let mut ir = String::from("define i32 @leaf(i32 %a0, i32 %a1, i32 %a2, i32 %a3) nounwind {\n");
    let mut stack = Vec::<String>::new();
    // Local slots have value semantics, including stores between two
    // loads. Never invent values for an uninitialized read.
    let mut locals = vec![body.init_locals.then(|| String::from("0")); body.locals.len()];
    let mut code = body.code.iter().copied();
    let mut last_pc = 0;
    let mut count = 0;
    while let Some(op) = code.next() {
        let pc = body.code.len() - code.len() - 1;
        let name = format!("%v{pc}");
        match op {
            0x00 => {}
            0x02..=0x05 | 0x0e => {
                let index = if op == 0x0e { code.next()? } else { op - 2 };
                if index as usize >= arity {
                    return None;
                }
                stack.push(format!("%a{index}"));
            }
            0x06..=0x09 | 0x11 => {
                let i = if op == 0x11 { code.next()? } else { op - 6 };
                stack.push(locals.get(usize::from(i))?.as_ref()?.clone());
            }
            0x0a..=0x0d | 0x13 => {
                let i = if op == 0x13 { code.next()? } else { op - 10 };
                *locals.get_mut(usize::from(i))? = Some(stack.pop()?);
            }
            0x15..=0x1e => stack.push((i32::from(op) - 0x16).to_string()),
            0x1f => stack.push((code.next()? as i8).to_string()),
            0x20 => stack.push(
                i32::from_le_bytes([code.next()?, code.next()?, code.next()?, code.next()?])
                    .to_string(),
            ),
            0x25 => stack.push(stack.last()?.clone()),
            0x26 => {
                stack.pop()?;
            }
            0x58..=0x5a | 0x5f..=0x64 => {
                let mut rhs = stack.pop()?;
                let lhs = stack.pop()?;
                let inst = match op {
                    0x58 => "add",
                    0x59 => "sub",
                    0x5a => "mul",
                    0x5f => "and",
                    0x60 => "or",
                    0x61 => "xor",
                    0x62 => "shl",
                    0x63 => "ashr",
                    _ => "lshr",
                };
                if op >= 0x62 {
                    writeln!(ir, "  %s{pc} = and i32 {rhs}, 31").ok()?;
                    rhs = format!("%s{pc}");
                }
                // No nsw/nuw. Unchecked integer arithmetic wraps in CIL.
                writeln!(ir, "  {name} = {inst} i32 {lhs}, {rhs}").ok()?;
                stack.push(name);
            }
            0x65 | 0x66 => {
                let operand = stack.pop()?;
                let inst = if op == 0x65 {
                    "sub i32 0"
                } else {
                    "xor i32 -1"
                };
                writeln!(ir, "  {name} = {inst}, {operand}").ok()?;
                stack.push(name);
            }
            0x2a if code.len() == 0 && stack.len() == 1 && count >= 3 => {
                writeln!(ir, "  ret i32 {}\n}}", stack[0]).ok()?;
                return Some(Plan { ir, count, last_pc });
            }
            _ => return None,
        }
        count += 1;
        if count > 64 || stack.len() > usize::from(body.max_stack) {
            return None;
        }
        last_pc = pc;
    }
    None
}
