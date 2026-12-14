//! Service 21/1 suspends the caller at the host instruction. The variable banks
//! and record database belong to the interpreter and stay live across scenarios.
use super::{ChoiceSet, Frame, Library, MAX_DEPTH, Machine, Module, Suspension, Value};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Debug, Serialize, Deserialize)]
pub(super) struct Caller {
    pub(super) name: String,
    digest: [u8; 32],
    pc: usize,
    pub(super) return_pc: usize,
    label: Option<i32>,
    stack: Vec<Value>,
    frames: Vec<Frame>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    choice_set: Option<ChoiceSet>,
    #[serde(skip)]
    module: Option<Arc<Module>>,
}

impl Caller {
    fn validate(&self, opening: &Module, library: &Library, child: &str) -> Result<()> {
        let module = self.module.as_deref().unwrap_or(opening);
        ensure!(
            module.name() == self.name && module.digest == self.digest,
            "saved caller identity mismatch"
        );
        if let Some(set) = &self.choice_set {
            set.options(module)?;
        }
        Machine::validate_position(
            module,
            library,
            self.pc,
            self.label,
            Suspension::Caller(self.return_pc),
            &self.stack,
            &self.frames,
        )?;
        let base = self.frames.last().map_or(0, |f| f.base);
        ensure!(
            matches!(&self.stack[base..], [.., Value::Bytes(name), Value::Int(1)]
            if name.eq_ignore_ascii_case(child.as_bytes())),
            "saved scenario call target mismatch"
        );
        Ok(())
    }
}

impl Machine {
    pub(crate) fn call_scenario(
        &mut self,
        opening: &Module,
        active: Option<Arc<Module>>,
        next: &Module,
        library: &Library,
    ) -> Result<()> {
        let parent = active.as_deref().unwrap_or(opening);
        ensure!(self.callers.len() < MAX_DEPTH, "scenario call depth limit");
        let (id, return_pc) = self.pending.context("no pending scenario call")?;
        ensure!(
            id == 21
                && matches!(self.arguments(), [.., Value::Bytes(name), Value::Int(1)]
            if name.eq_ignore_ascii_case(next.name().as_bytes())),
            "invalid scenario call target"
        );
        Self::validate_position(
            parent,
            library,
            self.pc,
            self.label,
            Suspension::Caller(return_pc),
            &self.stack,
            &self.frames,
        )?;
        next.fetch(0)?;
        self.callers.push(Caller {
            name: parent.name().to_owned(),
            digest: parent.digest,
            pc: self.pc,
            return_pc,
            label: self.label,
            choice_set: self.choice_set.take(),
            stack: std::mem::take(&mut self.stack),
            frames: std::mem::take(&mut self.frames),
            module: active,
        });
        self.pc = 0;
        self.label = None;
        self.pending = None;
        Ok(())
    }

    pub(crate) fn return_scenario(&mut self) -> Result<Option<Arc<Module>>> {
        ensure!(
            self.pending.is_none() && self.frames.is_empty(),
            "unfinished subscenario host or library call"
        );
        let mut caller = self
            .callers
            .pop()
            .context("scenario ended without a caller or module transfer")?;
        // Service 21/1 itself produces no operand. Discard the child's VM exit status.
        caller.stack.truncate(caller.stack.len() - 2);
        self.stack = caller.stack;
        self.frames = caller.frames;
        self.choice_set = caller.choice_set;
        self.pc = caller.return_pc;
        self.label = caller.label;
        Ok(caller.module)
    }

    pub(crate) fn rebind_callers(
        &mut self,
        mut load: impl FnMut(&str) -> Result<Module>,
    ) -> Result<()> {
        ensure!(
            self.callers.len() <= MAX_DEPTH,
            "saved scenario call depth limit"
        );
        let modules: Vec<_> = self
            .callers
            .iter()
            .map(|c| {
                let module = load(&c.name)?;
                ensure!(
                    module.name() == c.name && module.digest == c.digest,
                    "saved caller identity mismatch"
                );
                Ok(Arc::new(module))
            })
            .collect::<Result<_>>()?;
        for (frame, module) in self.callers.iter_mut().zip(modules) {
            frame.module = Some(module);
        }
        Ok(())
    }

    pub(crate) fn validate_callers(
        &self,
        opening: &Module,
        library: &Library,
        active: &str,
    ) -> Result<()> {
        ensure!(
            self.callers.len() <= MAX_DEPTH,
            "saved scenario call depth limit"
        );
        let mut child = active;
        for frame in self.callers.iter().rev() {
            frame.validate(opening, library, child)?;
            child = &frame.name;
        }
        Ok(())
    }
}
