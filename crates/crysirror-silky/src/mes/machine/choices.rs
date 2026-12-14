//! Executed 0x1b declarations register an option body and branch past it.
//! Conditional options keep their authored slot even when earlier slots are absent.
use super::{Machine, Module, Value};
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Serialize, Deserialize)]
pub(super) struct ChoiceSet {
    marker: usize,
    slots: BTreeMap<i32, usize>,
}

impl ChoiceSet {
    pub(super) fn start(marker: usize) -> Self {
        Self {
            marker,
            slots: BTreeMap::new(),
        }
    }

    pub(super) fn options(&self, module: &Module) -> Result<Vec<(i32, String)>> {
        ensure!(
            module.fetch(self.marker)?.0.op == 0x1a && self.slots.len() <= 64,
            "invalid choice set"
        );
        let mut options = Vec::with_capacity(self.slots.len());
        for (&id, &start) in &self.slots {
            let (declaration, mut pc) = module.fetch(start)?;
            ensure!(
                (1..=64).contains(&id) && start > self.marker && declaration.op == 0x1b,
                "invalid choice declaration"
            );
            let end = usize::try_from(declaration.integer)?;
            let mut caption = String::new();
            loop {
                ensure!(
                    pc < end && caption.len() < 1024,
                    "invalid choice caption bounds"
                );
                let (ins, next) = module.fetch(pc)?;
                match ins.op {
                    0x00 if next == end => break,
                    0x0a | 0x0b => {
                        caption.push_str(&crate::story::decode(ins.string, ins.op == 0x0a)?)
                    }
                    0x1c if ins.integer == 0 => caption.push('\n'),
                    _ => bail!(
                        "{}:{pc:#x}: unsupported choice caption operation",
                        module.name()
                    ),
                }
                pc = next;
            }
            ensure!(!caption.is_empty(), "empty choice caption");
            options.push((id, caption));
        }
        Ok(options)
    }
}

impl Machine {
    pub(super) fn register_choice(&mut self, pc: usize) -> Result<()> {
        let Value::Int(slot) = self.pop()? else {
            bail!("invalid choice slot")
        };
        ensure!((0..64).contains(&slot), "choice slot out of range");
        let choices = self
            .choice_set
            .as_mut()
            .context("option outside choice registration")?;
        ensure!(
            choices.slots.insert(slot + 1, pc).is_none(),
            "duplicate choice slot"
        );
        Ok(())
    }

    pub(crate) fn prepare_choices(&mut self) -> Result<()> {
        self.choice_set
            .as_mut()
            .context("choice initialization outside a choice block")?
            .slots
            .clear();
        Ok(())
    }

    pub(crate) fn choice_options(&self, scenario: &Module) -> Result<Vec<(i32, String)>> {
        let options = self
            .choice_set
            .as_ref()
            .context("no registered choices")?
            .options(scenario)?;
        ensure!(!options.is_empty(), "no enabled choices");
        Ok(options)
    }

    pub(crate) fn validate_choices(&self, scenario: &Module) -> Result<()> {
        if let Some(set) = &self.choice_set {
            set.options(scenario)?;
        }
        Ok(())
    }
}
