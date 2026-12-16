//! Operand stack and control flow of a single Silky scenario, with registered LIB code.
use super::{Instruction, Module};
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

const MAX_STACK: usize = 256;
const MAX_DEPTH: usize = 32;
const MAX_SLOT: usize = 16_384;
const MAX_STRING: usize = 1024;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Value {
    Int(i32),
    Bytes(Vec<u8>),
}

impl Value {
    pub(crate) fn number(&self) -> Result<i32> {
        match self {
            Self::Int(n) => Ok(*n),
            Self::Bytes(_) => bail!("integer operand required"),
        }
    }

    fn binary(left: Self, right: Self, op: u8) -> Result<Self> {
        if op == 0x34
            && let Self::Bytes(mut a) = left
        {
            let Self::Bytes(b) = right else {
                bail!("mixed addition operands")
            };
            ensure!(
                a.len() + b.len() < MAX_STRING,
                "concatenated string exceeds limit"
            );
            a.extend_from_slice(&b);
            return Ok(Self::Bytes(a));
        }
        if matches!(op, 0x42 | 0x43) {
            ensure!(
                std::mem::discriminant(&left) == std::mem::discriminant(&right),
                "mixed comparison operands"
            );
            return Ok(Self::Int(i32::from((left == right) == (op == 0x42))));
        }
        let (a, b) = (left.number()?, right.number()?);
        Ok(Self::Int(match op {
            0x34 => a.wrapping_add(b),
            0x35 => a.wrapping_sub(b),
            0x36 => a.wrapping_mul(b),
            0x3a => i32::from(a != 0 && b != 0),
            0x3c => a & b,
            0x3d => a | b,
            0x3e => i32::from(a < b),
            0x41 => i32::from(a >= b),
            _ => bail!("unknown arithmetic opcode {op:#04x}"),
        }))
    }
}

#[derive(Copy, Clone, Debug)]
struct Function {
    start: usize,
    end: usize,
    args: usize,
}

pub(crate) struct Library {
    module: Module,
    functions: BTreeMap<i32, Function>,
}

impl Library {
    pub(crate) fn load(module: Module) -> Result<Self> {
        let mut functions = BTreeMap::new();
        let mut pc = 0;
        loop {
            let (arity, next) = module.fetch(pc)?;
            if arity.op == 0 {
                ensure!(
                    next == module.code().len(),
                    "{}:{pc:#x}: trailing library code",
                    module.name
                );
                break;
            }
            let (id, next) = module.fetch(next)?;
            let (skip, start) = module.fetch(next)?;
            ensure!(
                arity.op == 0x32
                    && (0..=32).contains(&arity.integer)
                    && id.op == 0x32
                    && (0..1024).contains(&id.integer)
                    && skip.op == 0x16
                    && skip.integer > start as i32,
                "{}:{pc:#x}: invalid library registration",
                module.name
            );
            let end = skip.integer as usize;
            let def = Function {
                start,
                end,
                args: arity.integer as usize,
            };
            ensure!(
                functions.insert(id.integer, def).is_none(),
                "{}:{pc:#x}: duplicate function {}",
                module.name,
                id.integer
            );
            pc = end;
        }
        Ok(Self { module, functions })
    }
}

#[derive(Default, Debug, Serialize, Deserialize)]
pub(crate) struct Variables {
    bytes: BTreeMap<usize, u8>,
    words: BTreeMap<usize, u16>,
    values: [BTreeMap<usize, Value>; 2],
    extended_bytes: BTreeMap<usize, u8>,
    records: BTreeMap<u32, Vec<Value>>,
}

impl Variables {
    pub(crate) fn replace_record(
        &mut self,
        group: u16,
        slot: u16,
        values: Option<Vec<Value>>,
    ) -> Result<()> {
        let key = u32::from(group) << 16 | u32::from(slot);
        if let Some(values) = values {
            ensure!(
                values.len() <= 128
                    && (self.records.len() < 512 || self.records.contains_key(&key)),
                "record capacity exceeded"
            );
            self.records.insert(key, values);
        } else {
            self.records.remove(&key);
        }
        Ok(())
    }
    pub(crate) fn byte(&self, index: usize) -> u8 {
        self.bytes.get(&index).copied().unwrap_or_default()
    }

    pub(crate) fn set_byte(&mut self, index: usize, value: u8) {
        self.bytes.insert(index, value);
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct Frame {
    id: i32,
    return_to: usize,
    base: usize,
    locals: Vec<Value>,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Event<'a> {
    System(i32),
    Text { compact: bool, bytes: &'a [u8] },
    Newline(i32),
    End,
}

#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct Machine {
    pub(crate) pc: usize,
    pub(crate) label: Option<i32>,
    pub(crate) vars: Variables,
    stack: Vec<Value>,
    frames: Vec<Frame>,
    // Keep the system call at its original PC until its host result is ready.
    pending: Option<(i32, usize)>,
    fault: Option<String>,
}

impl Machine {
    pub(crate) fn new(pc: usize) -> Self {
        Self {
            pc,
            label: None,
            vars: Variables::default(),
            stack: Vec::new(),
            frames: Vec::new(),
            pending: None,
            fault: None,
        }
    }

    fn base(&self) -> usize {
        self.frames.last().map_or(0, |f| f.base)
    }

    pub(crate) fn module_name<'a>(&self, scenario: &'a Module, lib: &'a Library) -> &'a str {
        if self.frames.is_empty() {
            &scenario.name
        } else {
            &lib.module.name
        }
    }

    pub(crate) fn arguments(&self) -> &[Value] {
        &self.stack[self.base()..]
    }

    // SK02 can suspend only at calls whose operands in this profile are literals
    // or a sum of two literals (e.g. 10 + 32 for group 42). Check the original
    // instructions without replaying the script or consulting saved variables.
    fn check_call(module: &Module, start: usize, pc: usize, id: i32, args: &[Value]) -> Result<()> {
        let index = module
            .starts
            .binary_search(&u32::try_from(pc)?)
            .ok()
            .context("invalid saved call site")?;
        let mut offsets = module.starts[..index].iter().rev();
        let mut previous = || -> Result<Instruction<'_>> {
            let offset = *offsets.next().context("missing saved call operand")? as usize;
            ensure!(offset >= start, "saved call crosses function boundary");
            Ok(module.fetch(offset)?.0)
        };
        ensure!(previous()?.int(id), "saved call identifier mismatch");
        for arg in args.iter().rev() {
            let ins = previous()?;
            let matches = match (arg, ins.op) {
                (Value::Int(n), 0x32) => *n == ins.integer,
                (Value::Bytes(bytes), 0x33) => *bytes == ins.string,
                (Value::Int(n), 0x34) => {
                    let (b, a) = (previous()?, previous()?);
                    a.op == 0x32 && b.op == 0x32 && a.integer.wrapping_add(b.integer) == *n
                }
                _ => false,
            };
            ensure!(matches, "saved call operand mismatch");
        }
        Ok(())
    }

    /// Validate detached state before using any saved frame as a stack or library index.
    pub(crate) fn validate_wait(&self, scenario: &Module, library: &Library) -> Result<i32> {
        ensure!(
            self.fault.is_none() && self.frames.len() <= MAX_DEPTH && self.stack.len() <= MAX_STACK,
            "invalid saved MES stack"
        );
        let valid_value = |v: &Value| !matches!(v, Value::Bytes(s) if s.len() >= MAX_STRING);
        ensure!(
            self.stack.iter().all(valid_value)
                && self
                    .vars
                    .bytes
                    .keys()
                    .chain(self.vars.words.keys())
                    .chain(self.vars.extended_bytes.keys())
                    .all(|&i| i < MAX_SLOT)
                && self
                    .vars
                    .values
                    .iter()
                    .all(|bank| bank.iter().all(|(&i, v)| i < MAX_SLOT && valid_value(v)))
                && self.vars.records.len() <= 512
                && self
                    .vars
                    .records
                    .values()
                    .all(|v| v.len() <= 128 && v.iter().all(valid_value)),
            "invalid saved MES variables"
        );
        let mut module = scenario;
        let mut bounds = 0..scenario.code().len();
        let mut base = 0;
        for frame in &self.frames {
            let call = frame
                .return_to
                .checked_sub(1)
                .context("invalid saved return address")?;
            ensure!(
                bounds.contains(&call)
                    && bounds.contains(&frame.return_to)
                    && module.fetch(call)?.0.op == 0x17,
                "invalid saved library caller"
            );
            Self::check_call(module, bounds.start, call, frame.id, &[])?;
            let function = library
                .functions
                .get(&frame.id)
                .context("unknown saved library function")?;
            ensure!(
                (base..=self.stack.len()).contains(&frame.base)
                    && frame.locals.len() == function.args
                    && frame.locals.iter().all(valid_value),
                "invalid saved library frame"
            );
            base = frame.base;
            module = &library.module;
            bounds = function.start..function.end;
        }
        let (ins, next) = module.fetch(self.pc)?;
        let (id, resume) = self
            .pending
            .context("saved MES machine has no pending host call")?;
        ensure!(
            bounds.contains(&self.pc) && bounds.contains(&next) && ins.op == 0x18 && resume == next,
            "invalid saved MES instruction or resume address"
        );
        let label = self.label.context("missing saved scenario label")?;
        let label_pc = scenario.label(usize::try_from(label)?)?;
        // The outer caller owns the scenario label while a LIB call is suspended.
        let origin = self.frames.first().map_or(self.pc, |f| f.return_to - 1);
        ensure!(
            label_pc <= origin
                && !scenario
                    .labels
                    .iter()
                    .any(|&p| label_pc < p as usize && p as usize <= origin),
            "saved label does not contain the suspended call"
        );
        Self::check_call(module, bounds.start, self.pc, id, self.arguments())?;
        Ok(id)
    }

    fn pop(&mut self) -> Result<Value> {
        ensure!(self.stack.len() > self.base(), "operand stack underflow");
        Ok(self.stack.pop().unwrap())
    }

    fn push(&mut self, v: Value) -> Result<()> {
        ensure!(self.stack.len() < MAX_STACK, "operand stack limit");
        self.stack.push(v);
        Ok(())
    }

    fn index(&mut self) -> Result<usize> {
        let n = usize::try_from(self.pop()?.number()?).context("negative variable slot")?;
        ensure!(n < MAX_SLOT, "variable slot {n} exceeds limit");
        Ok(n)
    }

    // Syscall 27 stores snapshots of the secondary tagged bank (native offset 0x48).
    // The record key is two low words, with the group in the high word.
    fn record_key(&mut self) -> Result<u32> {
        let group = self.pop()?.number()? as u16;
        let key = self.pop()?.number()? as u16;
        Ok((u32::from(group) << 16) | u32::from(key))
    }

    fn record_command(&mut self, command: i32) -> Result<()> {
        self.pop()?;
        match command {
            2 => {
                let base = self.index()?;
                let key = self.record_key()?;
                let found = self.vars.records.get(&key);
                if let Some(record) = found {
                    ensure!(
                        base + record.len() <= MAX_SLOT,
                        "record restore exceeds variable bank"
                    );
                    for (i, v) in record.iter().enumerate() {
                        self.vars.values[1].insert(base + i, v.clone());
                    }
                }
                self.push(Value::Int(i32::from(found.is_some())))?;
            }
            4 => {
                let base = self.index()?;
                let count = self.index()?;
                let key = self.record_key()?;
                ensure!(
                    count <= 128 && base + count <= MAX_SLOT,
                    "record exceeds variable bank"
                );
                ensure!(
                    self.vars.records.contains_key(&key) || self.vars.records.len() < 512,
                    "record count exceeds limit"
                );
                let values = (base..base + count)
                    .map(|i| {
                        self.vars.values[1]
                            .get(&i)
                            .cloned()
                            .unwrap_or(Value::Int(0))
                    })
                    .collect();
                self.vars.records.insert(key, values);
            }
            5 => {
                let key = self.record_key()?;
                self.vars.records.remove(&key);
            }
            6 => {
                let group = self.pop()?.number()? as u16;
                self.vars
                    .records
                    .retain(|&k, _| (k >> 16) != u32::from(group));
            }
            _ => bail!("unsupported record command {command}"),
        }
        Ok(())
    }

    pub(crate) fn complete(&mut self, consumed: usize, result: Option<Value>) -> Result<()> {
        let (_, next) = self.pending.context("no suspended MES system call")?;
        ensure!(
            consumed <= self.arguments().len(),
            "insufficient system call arguments"
        );
        let kept = self.stack.len() - consumed;
        ensure!(
            result.is_none() || kept < MAX_STACK,
            "result exceeds operand stack limit"
        );
        self.stack.truncate(kept);
        if let Some(value) = result {
            self.stack.push(value);
        }
        self.pc = next;
        self.pending = None;
        Ok(())
    }

    /// System 21/0 enters the new scenario at byte zero. No return address
    /// from the outgoing module is valid in the new code image.
    pub(crate) fn transfer(&mut self, next: &Module) -> Result<()> {
        let Some((21, _)) = self.pending else {
            bail!("no pending scenario transfer")
        };
        let [Value::Bytes(name), Value::Int(0)] = self.stack.as_slice() else {
            bail!("invalid scenario transfer operands")
        };
        ensure!(
            self.frames.is_empty() && name.eq_ignore_ascii_case(next.name().as_bytes()),
            "invalid scenario transfer target or stack"
        );
        next.fetch(0)?;
        self.stack.clear();
        self.pc = 0;
        self.label = None;
        self.pending = None;
        Ok(())
    }

    pub(crate) fn run<'a>(
        &mut self,
        scenario: &'a Module,
        library: &'a Library,
        budget: &mut usize,
    ) -> Result<Event<'a>> {
        if let Some(error) = &self.fault {
            bail!("{error}");
        }
        let result = self.run_until_event(scenario, library, budget);
        if let Err(error) = &result {
            self.fault = Some(format!("{error:#}"));
        }
        result
    }

    fn run_until_event<'a>(
        &mut self,
        scenario: &'a Module,
        library: &'a Library,
        budget: &mut usize,
    ) -> Result<Event<'a>> {
        if let Some((id, _)) = self.pending {
            return Ok(Event::System(id));
        }
        loop {
            let module = if self.frames.is_empty() {
                scenario
            } else {
                &library.module
            };
            let pc = self.pc;
            let (ins, next) = module.fetch(pc)?;
            ensure!(
                *budget > 0,
                "{}:{pc:#x}: execution budget exhausted",
                module.name
            );
            *budget -= 1;
            if let Some(frame) = self.frames.last() {
                let f = &library.functions[&frame.id];
                ensure!(
                    (f.start..f.end).contains(&pc),
                    "{}:{pc:#x}: left function {}",
                    module.name,
                    frame.id
                );
            }
            let frame = self.frames.last().map(|f| f.id);
            let step = self.execute(ins, next, library).with_context(|| format!(
                "{}:{pc:#x}: opcode {:#04x}, immediate {}, label {:?}, function {frame:?}, operands {:?}",
                module.name, ins.op, ins.integer, self.label, self.arguments()
            ))?;
            if let Some(event) = step {
                return Ok(event);
            }
        }
    }

    fn execute<'a>(
        &mut self,
        ins: Instruction<'a>,
        next: usize,
        library: &Library,
    ) -> Result<Option<Event<'a>>> {
        let mut target = next;
        match ins.op {
            0x00 => return Ok(Some(Event::End)),
            0x01 => {
                ensure!(ins.integer == 0, "unsupported return operand");
                let frame = self
                    .frames
                    .last()
                    .context("return outside library function")?;
                ensure!(
                    self.stack.len() == frame.base,
                    "unbalanced function operand stack"
                );
                target = self.frames.pop().unwrap().return_to;
            }
            0x02..=0x06 => {
                let i = self.index()?;
                let val = match ins.op {
                    0x02 => Value::Int(self.vars.byte(i).into()),
                    0x03 => Value::Int(self.vars.words.get(&i).copied().unwrap_or_default().into()),
                    0x04 | 0x05 => self.vars.values[usize::from(ins.op - 4)]
                        .get(&i)
                        .cloned()
                        .unwrap_or(Value::Int(0)),
                    _ => self
                        .frames
                        .last()
                        .and_then(|f| f.locals.get(i))
                        .context("local read outside call arguments")?
                        .clone(),
                };
                self.push(val)?;
            }
            0x0a | 0x0b => {
                self.pc = next;
                return Ok(Some(Event::Text {
                    compact: ins.op == 0x0a,
                    bytes: ins.string,
                }));
            }
            0x0c..=0x11 => {
                let i = self.index()?;
                let val = self.pop()?;
                match ins.op {
                    0x0c => {
                        self.vars.set_byte(i, val.number()? as u8);
                    }
                    0x0d => {
                        self.vars.words.insert(i, val.number()? as u16);
                    }
                    0x0e | 0x0f => {
                        self.vars.values[usize::from(ins.op - 0x0e)].insert(i, val);
                    }
                    0x10 => {
                        *self
                            .frames
                            .last_mut()
                            .and_then(|f| f.locals.get_mut(i))
                            .context("local write outside call arguments")? = val;
                    }
                    _ => {
                        self.vars.extended_bytes.insert(i, val.number()? as u8);
                    }
                }
            }
            0x14 => {
                if self.pop()?.number()? == 0 {
                    target = ins.integer as usize;
                }
            }
            0x15 => target = ins.integer as usize,
            0x17 => {
                let id = self.pop()?.number()?;
                let f = library
                    .functions
                    .get(&id)
                    .with_context(|| format!("unregistered function {id}"))?;
                ensure!(self.frames.len() < MAX_DEPTH, "call depth limit");
                ensure!(
                    self.arguments().len() >= f.args,
                    "missing arguments for function {id}"
                );
                let mut locals = self.stack.split_off(self.stack.len() - f.args);
                locals.reverse();
                self.frames.push(Frame {
                    id,
                    locals,
                    base: self.stack.len(),
                    return_to: next,
                });
                target = f.start;
            }
            0x18 => {
                let id = self.pop()?.number()?;
                if id == 27
                    && let Some(Value::Int(command @ (2 | 4 | 5 | 6))) = self.arguments().last()
                {
                    self.record_command(*command)?;
                } else {
                    self.pending = Some((id, next));
                    return Ok(Some(Event::System(id)));
                }
            }
            0x19 => self.label = Some(ins.integer),
            0x1c => {
                self.pc = next;
                return Ok(Some(Event::Newline(ins.integer)));
            }
            0x32 => self.push(Value::Int(ins.integer))?,
            0x33 => self.push(Value::Bytes(ins.string.to_vec()))?,
            0x34..=0x36 | 0x3a | 0x3c..=0x3e | 0x41..=0x43 => {
                let right = self.pop()?;
                let left = self.pop()?;
                self.push(Value::binary(left, right, ins.op)?)?;
            }
            _ => bail!("unsupported executable operation"),
        }
        self.pc = target;
        Ok(None)
    }
}

#[cfg(test)]
mod tests;
