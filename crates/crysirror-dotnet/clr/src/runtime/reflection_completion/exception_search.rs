//! First-pass exception scopes for evaluators which do not own a CIL frame.
//! Their state contains managed values, never addresses into the Rust stack.
use super::*;

#[derive(Clone)]
pub(crate) enum InterpretedHandlerKind {
    Expression {
        handlers: Vec<Value>,
        environment: Value,
        depth: usize,
        selected: Option<(ObjectRef, usize, Value, Value, bool)>,
    },
    Emitted {
        machine: emit::execute::EmitMachine,
        pc: usize,
        boundary: Option<(usize, usize)>,
    },
}

#[derive(Clone)]
pub(crate) struct InterpretedHandlerScope {
    pub(crate) id: u64,
    pub(crate) frame_depth: usize,
    pub(crate) active: bool,
    pub(crate) kind: InterpretedHandlerKind,
}

impl Runtime {
    pub(super) fn interpreted_handler_enter(
        &mut self,
        kind: InterpretedHandlerKind,
    ) -> VmResult<u64> {
        if self.interpreted_handlers.len().saturating_add(self.frames.len())
            >= self.config.max_frames.min(256)
        {
            return Err(Error::ResourceLimit("exception evaluator scope depth".into()).into());
        }
        let id = self.next_frame;
        self.next_frame = self
            .next_frame
            .checked_add(1)
            .ok_or_else(|| Error::ResourceLimit("exception scope id exhausted".into()))?;
        self.interpreted_handlers.push(InterpretedHandlerScope {
            id,
            frame_depth: self.frames.len(),
            active: true,
            kind,
        });
        Ok(id)
    }

    pub(super) fn interpreted_handler_leave(&mut self, id: u64) -> VmResult<()> {
        let scope = self
            .interpreted_handlers
            .pop()
            .ok_or_else(|| invalid("missing evaluator exception scope"))?;
        if scope.id != id {
            return Err(invalid("evaluator exception scope ordering corrupted").into());
        }
        Ok(())
    }

    pub(super) fn interpreted_handler_deactivate(&mut self, id: u64) -> VmResult<()> {
        let scope = self
            .interpreted_handlers
            .iter_mut()
            .find(|scope| scope.id == id)
            .ok_or_else(|| invalid("missing evaluator exception scope"))?;
        scope.active = false;
        Ok(())
    }

    pub(crate) fn interpreted_handler_roots(&self, roots: &mut Vec<Value>) {
        for scope in &self.interpreted_handlers {
            match &scope.kind {
                InterpretedHandlerKind::Expression {
                    handlers,
                    environment,
                    selected,
                    ..
                } => {
                    roots.extend(handlers.iter().cloned());
                    roots.push(environment.clone());
                    if let Some((object, _, body, local, _)) = selected {
                        roots.extend([Value::Object(*object), body.clone(), local.clone()]);
                    }
                }
                InterpretedHandlerKind::Emitted { machine, .. } => {
                    machine.exception_roots(roots);
                }
            }
        }
    }

    pub(crate) fn search_interpreted_handler(
        &mut self,
        id: u64,
        object: ObjectRef,
    ) -> VmResult<Option<usize>> {
        let kind = self
            .interpreted_handlers
            .iter()
            .find(|scope| scope.id == id)
            .ok_or_else(|| invalid("lost evaluator during exception search"))?
            .kind
            .clone();
        match kind {
            InterpretedHandlerKind::Expression {
                handlers,
                environment,
                depth,
                ..
            } => {
                let selection = self.expr_search_handler(&handlers, &environment, depth, object)?;
                let index = selection.as_ref().map(|(index, _, _, _)| *index);
                let scope = self
                    .interpreted_handlers
                    .iter_mut()
                    .find(|scope| scope.id == id)
                    .ok_or_else(|| invalid("lost expression during exception search"))?;
                if let InterpretedHandlerKind::Expression { selected, .. } = &mut scope.kind {
                    *selected = selection
                        .map(|(index, body, local, missing)| (object, index, body, local, missing));
                }
                Ok(index)
            }
            InterpretedHandlerKind::Emitted { mut machine, pc, boundary } => {
                let result = self.emit_search_handler(&mut machine, pc, object, boundary);
                self.emit_merge_filter_initialization(id, &machine)?;
                result
            }
        }
    }
}
