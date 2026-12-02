//! A fixed, compiled System V x86-64 call bridge. This module emits no runtime
//! code and allocates no executable memory. Classification precedes entry and
//! supplies exact GP/XMM/stack placement, including whole-aggregate rollback.
use super::*;
use crate::heap::{NativeScalar, NativeValueKind, NativeValueLayout};
#[cfg(test)]
mod dev25_tests;

pub(super) const TYPED_AVAILABLE: bool = cfg!(all(
    target_arch = "x86_64",
    target_pointer_width = "64",
    target_os = "linux"
));
const MAX_STACK_BYTES: usize = 4096;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Class {
    None,
    Integer,
    Sse,
}

pub(super) struct Argument {
    pub bytes: Vec<u8>,
    pub align: usize,
    pub classes: Option<Vec<Class>>,
}

impl Argument {
    pub fn word(value: usize) -> Self {
        Self {
            bytes: value.to_ne_bytes().to_vec(),
            align: std::mem::align_of::<usize>(),
            classes: Some(vec![Class::Integer]),
        }
    }
    pub fn scalar(value: &Value, kind: NativeKind) -> Result<Self> {
        match kind {
            NativeKind::F32 => Ok(Self {
                bytes: (marshal_word(value, kind)? as u32).to_ne_bytes().to_vec(),
                align: 4,
                classes: Some(vec![Class::Sse]),
            }),
            NativeKind::F64 => Ok(Self {
                bytes: (marshal_word(value, kind)? as u64).to_ne_bytes().to_vec(),
                align: 8,
                classes: Some(vec![Class::Sse]),
            }),
            _ => Ok(Self::word(marshal_word(value, kind)?)),
        }
    }
    pub fn structure(bytes: Vec<u8>, layout: &NativeValueLayout) -> Result<Self> {
        Ok(Self {
            bytes,
            align: layout.align,
            classes: classify(layout)?,
        })
    }
}

fn visit(layout: &NativeValueLayout, base: usize, classes: &mut [Class]) -> Result<bool> {
    match &layout.kind {
        NativeValueKind::Scalar(scalar) => {
            if base % scalar.layout().align != 0 {
                return Ok(false);
            }
            let first = base / 8;
            let last = base
                .checked_add(layout.size.saturating_sub(1))
                .ok_or_else(|| invalid("native ABI field range overflow"))?
                / 8;
            let class = if matches!(scalar, NativeScalar::F32 | NativeScalar::F64) {
                Class::Sse
            } else {
                Class::Integer
            };
            for slot in first..=last {
                let target = classes
                    .get_mut(slot)
                    .ok_or_else(|| invalid("native ABI field outside aggregate"))?;
                if *target == Class::None || class == Class::Integer {
                    *target = class;
                }
            }
            Ok(true)
        }
        NativeValueKind::Fields(fields) => {
            for (_, offset, field) in fields {
                if !visit(
                    field,
                    base.checked_add(*offset)
                        .ok_or_else(|| invalid("native ABI field offset overflow"))?,
                    classes,
                )? {
                    return Ok(false);
                }
            }
            Ok(true)
        }
    }
}

pub(super) fn classify(layout: &NativeValueLayout) -> Result<Option<Vec<Class>>> {
    if layout.size > 16 || layout.align > 16 {
        return Ok(None);
    }
    let mut classes = vec![Class::None; layout.size.max(1).div_ceil(8)];
    if !visit(layout, 0, &mut classes)? {
        return Ok(None);
    }
    // The CLR's one-byte empty value type has an integer ABI slot.
    if classes.iter().all(|class| *class == Class::None) {
        classes[0] = Class::Integer;
    }
    Ok(Some(classes))
}

#[repr(C)]
#[derive(Default)]
struct Frame {
    function: usize,
    integer: [u64; 6],
    float: [u64; 8],
    stack: *const u64,
    stack_words: usize,
    integer_return: [u64; 2],
    float_return: [u64; 2],
}

#[derive(Default)]
pub(super) struct Return {
    pub integer: [u64; 2],
    pub float: [u64; 2],
}

impl Return {
    pub fn scalar(&self, kind: NativeKind) -> Result<Value> {
        match kind {
            NativeKind::F32 => Ok(Value::F32(f32::from_bits(self.float[0] as u32))),
            NativeKind::F64 => Ok(Value::F64(f64::from_bits(self.float[0]))),
            _ => unmarshal_word(self.integer[0] as usize, kind),
        }
    }
    pub fn structure(&self, classes: &[Class], bytes: &mut [u8]) {
        let (mut integer, mut float) = (0, 0);
        for (index, class) in classes.iter().enumerate() {
            let word = match class {
                Class::Integer => {
                    let value = self.integer[integer];
                    integer += 1;
                    value
                }
                Class::Sse => {
                    let value = self.float[float];
                    float += 1;
                    value
                }
                Class::None => 0,
            }
            .to_ne_bytes();
            let begin = index * 8;
            let count = bytes.len().saturating_sub(begin).min(8);
            bytes[begin..begin + count].copy_from_slice(&word[..count]);
        }
    }
}

pub(super) struct Prepared {
    frame: Frame,
    stack: Vec<u64>,
}

impl Prepared {
    pub fn new(symbol: usize, args: &[Argument], hidden_return: Option<usize>) -> Result<Self> {
        if !TYPED_AVAILABLE {
            return Err(Error::Unsupported(
                "typed native-call backend for this target".into(),
            ));
        }
        let mut frame = Frame {
            function: symbol,
            ..Frame::default()
        };
        let (mut integer, mut float) = (0usize, 0usize);
        if let Some(pointer) = hidden_return {
            frame.integer[0] = pointer as u64;
            integer = 1;
        }
        let mut stack = Vec::<u64>::new();
        for argument in args {
            let classes = argument.classes.as_deref();
            let needed_integer =
                classes.map_or(0, |c| c.iter().filter(|&&c| c == Class::Integer).count());
            let needed_float =
                classes.map_or(0, |c| c.iter().filter(|&&c| c == Class::Sse).count());
            if let Some(classes) =
                classes.filter(|_| integer + needed_integer <= 6 && float + needed_float <= 8)
            {
                for (index, class) in classes.iter().enumerate() {
                    let mut word = [0u8; 8];
                    let begin = index * 8;
                    let count = argument.bytes.len().saturating_sub(begin).min(8);
                    word[..count].copy_from_slice(&argument.bytes[begin..begin + count]);
                    let word = u64::from_ne_bytes(word);
                    match class {
                        Class::Integer => {
                            frame.integer[integer] = word;
                            integer += 1;
                        }
                        Class::Sse => {
                            frame.float[float] = word;
                            float += 1;
                        }
                        Class::None => {}
                    }
                }
            } else {
                let align = argument.align.max(8);
                if align > 16 || !align.is_power_of_two() {
                    return Err(Error::Unsupported(
                        "native stack aggregate alignment over sixteen bytes".into(),
                    ));
                }
                let begin = (stack.len() * 8)
                    .checked_add(align - 1)
                    .map(|n| n & !(align - 1))
                    .ok_or_else(|| invalid("native stack size overflow"))?;
                let words = argument.bytes.len().max(1).div_ceil(8);
                let end = begin
                    .checked_add(words * 8)
                    .ok_or_else(|| invalid("native stack size overflow"))?;
                if end > MAX_STACK_BYTES {
                    return Err(Error::ResourceLimit(
                        "native outgoing stack exceeds 4096 bytes".into(),
                    ));
                }
                stack
                    .try_reserve_exact(end / 8 - stack.len())
                    .map_err(|e| Error::ResourceLimit(e.to_string()))?;
                stack.resize(end / 8, 0);
                for (index, chunk) in argument.bytes.chunks(8).enumerate() {
                    let mut word = [0u8; 8];
                    word[..chunk.len()].copy_from_slice(chunk);
                    stack[begin / 8 + index] = u64::from_ne_bytes(word);
                }
            }
        }
        if stack.len() % 2 != 0 {
            stack.push(0);
        }
        frame.stack_words = stack.len();
        Ok(Self { frame, stack })
    }

    /// Every buffer and native handle has already been admitted. No allocation
    /// or managed callback occurs between the error-slot clear and this call.
    pub unsafe fn invoke(&mut self) -> Return {
        self.frame.stack = self.stack.as_ptr();
        #[cfg(all(
            target_arch = "x86_64",
            target_pointer_width = "64",
            target_os = "linux"
        ))]
        unity_clr_dev25_sysv_call(&mut self.frame);
        Return {
            integer: self.frame.integer_return,
            float: self.frame.float_return,
        }
    }
}

#[cfg(all(
    target_arch = "x86_64",
    target_pointer_width = "64",
    target_os = "linux"
))]
unsafe extern "C" {
    fn unity_clr_dev25_sysv_call(frame: *mut Frame);
}

#[cfg(all(
    target_arch = "x86_64",
    target_pointer_width = "64",
    target_os = "linux"
))]
core::arch::global_asm!(
    r#"
    .text
    .p2align 4
    .global unity_clr_dev25_sysv_call
    .hidden unity_clr_dev25_sysv_call
    .type unity_clr_dev25_sysv_call,@function
unity_clr_dev25_sysv_call:
    .cfi_startproc
    push rbp
    .cfi_def_cfa_offset 16
    .cfi_offset rbp,-16
    mov rbp,rsp
    .cfi_def_cfa_register rbp
    push r12
    .cfi_offset r12,-24
    push r13
    .cfi_offset r13,-32
    mov r12,rdi
    mov r13,[r12]
    mov rcx,[r12+128]
    lea rax,[rcx*8]
    sub rsp,rax
    mov rdi,rsp
    mov rsi,[r12+120]
    rep movsq
    movq xmm0,[r12+56]
    movq xmm1,[r12+64]
    movq xmm2,[r12+72]
    movq xmm3,[r12+80]
    movq xmm4,[r12+88]
    movq xmm5,[r12+96]
    movq xmm6,[r12+104]
    movq xmm7,[r12+112]
    mov rdi,[r12+8]
    mov rsi,[r12+16]
    mov rdx,[r12+24]
    mov rcx,[r12+32]
    mov r8,[r12+40]
    mov r9,[r12+48]
    mov eax,8
    call r13
    mov [r12+136],rax
    mov [r12+144],rdx
    movq [r12+152],xmm0
    movq [r12+160],xmm1
    lea rsp,[rbp-16]
    pop r13
    .cfi_restore r13
    pop r12
    .cfi_restore r12
    pop rbp
    .cfi_restore rbp
    .cfi_def_cfa rsp,8
    ret
    .cfi_endproc
    .size unity_clr_dev25_sysv_call,.-unity_clr_dev25_sysv_call
"#
);
