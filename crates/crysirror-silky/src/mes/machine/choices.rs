//! Executed 0x1b declarations register an option body and branch past it.
//! Conditional options keep their authored slot even when earlier slots are absent.
use super::{Library, Machine, Module, Value};
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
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
                (1..=64).contains(&id)
                    && start > self.marker
                    && declaration.op == 0x1b
                    && module
                        .fetch(start.checked_sub(5).context("missing slot")?)?
                        .0
                        .int(id - 1),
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

    pub(super) fn validate_choices(
        &self,
        scenario: &Module,
        library: &Library,
        service: i32,
    ) -> Result<()> {
        use Value::Int;
        let function = match (service, self.arguments()) {
            (1, [Int(2)]) => 8,
            (29, [Int(45)]) => 9,
            _ => {
                // A completed choice can survive in a parent or across a loop.
                // Its original variables need no longer match the live bank.
                if let Some(set) = &self.choice_set {
                    set.options(scenario)?;
                }
                return Ok(());
            }
        };
        let frame = self.frames.first().context("choice outside LIB")?;
        let set = self
            .choice_set
            .as_ref()
            .context("missing choice registration")?;
        // validate_position has checked the outer return address and function.
        let origin = frame.return_to - 1;
        let end = scenario
            .starts
            .partition_point(|&pc| (pc as usize) < origin);
        let marker = scenario.starts[..end]
            .iter()
            .rfind(|&&pc| scenario.code()[pc as usize] == 0x1a);
        ensure!(
            frame.id == function && marker.map(|&pc| pc as usize) == Some(set.marker),
            "saved choice belongs to another block"
        );

        // Re-evaluate just the declarations. These blocks only read byte flags.
        // Use the VM's branch and comparison rules on scratch state, with no
        // stores, library execution or host dispatch. The longest reviewed
        // registration prefix takes 51 instructions including the terminator.
        let mut probe = Machine::new(set.marker);
        probe.vars.bytes.clone_from(&self.vars.bytes);
        for _ in 0..128 {
            ensure!(probe.pc <= origin, "choice registration crosses wait");
            let (ins, next) = scenario.fetch(probe.pc)?;
            match ins.op {
                0x02 | 0x14 | 0x15 | 0x19..=0x1b | 0x32 | 0x3a | 0x3f | 0x42 => {
                    ensure!(
                        probe.execute(ins, next, library)?.is_none(),
                        "unexpected choice event"
                    );
                }
                0x18 if probe.stack == [Int(-1), Int(0), Int(1)] => {
                    probe.prepare_choices()?;
                    probe.stack.clear();
                    probe.pc = next;
                }
                0x17 | 0x18 => {
                    ensure!(
                        probe.choice_set.as_ref() == Some(set) && !set.slots.is_empty(),
                        "saved options do not match the enabled declarations"
                    );
                    return Ok(());
                }
                _ => bail!("unsupported choice registration"),
            }
        }
        bail!("choice registration budget exhausted")
    }
}
