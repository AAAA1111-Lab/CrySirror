//! Two-pass exception search joins CIL, expression, and emitted execution.
use super::execute::{EmitCursor, EmitMachine, EmitStep};
use super::*;

#[derive(Clone, Copy)]
enum Mode {
    Main,
    Filter,
    Cleanup,
}
struct RunError {
    trap: Trap,
    pc: usize,
}
type RunResult<T> = std::result::Result<T, RunError>;

fn protected(clause: &exception_builder::Clause, at: usize) -> bool {
    clause.try_start <= at && at < clause.try_end
}
fn within(clause: &exception_builder::Clause, boundary: Option<(usize, usize)>) -> bool {
    boundary.is_none_or(|(start, end)| start <= clause.try_start && clause.end <= end)
}

impl Runtime {
    pub(super) fn emit_run_main(&mut self, machine: &mut EmitMachine) -> VmResult<Option<Value>> {
        let scope = self.interpreted_handler_enter(InterpretedHandlerKind::Emitted {
            machine: machine.clone(), pc: 0, boundary: None,
        })?;
        machine.handler_scope = scope;
        let result = match self.emit_run(machine, 0, Vec::new(), Mode::Main, None) {
            Ok(EmitStep::Return(value)) => Ok(value),
            Ok(_) => Err(invalid_il().into()),
            Err(error) => Err(error.trap),
        };
        self.interpreted_handler_leave(scope)?;
        result
    }

    fn emit_scope_location(&mut self, machine: &EmitMachine, pc: usize) -> VmResult<()> {
        let scope = self.interpreted_handlers.iter_mut()
            .find(|scope| scope.id == machine.handler_scope)
            .ok_or_else(|| invalid("lost emitted exception scope"))?;
        let InterpretedHandlerKind::Emitted { machine: saved, pc: at, .. } = &mut scope.kind else {
            return Err(invalid("wrong emitted exception scope kind").into());
        };
        saved.handler_scope = machine.handler_scope;
        saved.initialized.clone_from(&machine.initialized);
        *at = pc;
        Ok(())
    }

    pub(in crate::runtime::reflection_completion) fn emit_merge_filter_initialization(
        &mut self, id: u64, machine: &EmitMachine,
    ) -> VmResult<()> {
        let scope = self.interpreted_handlers.iter_mut().find(|scope| scope.id == id)
            .ok_or_else(|| invalid("lost emitted filter scope"))?;
        let InterpretedHandlerKind::Emitted { machine: saved, .. } = &mut scope.kind else {
            return Err(invalid("wrong emitted filter scope kind").into());
        };
        for (saved, initialized) in saved.initialized.iter_mut().zip(&machine.initialized) {
            *saved |= *initialized;
        }
        Ok(())
    }

    fn emit_apply_filter_initialization(&self, machine: &mut EmitMachine) -> VmResult<()> {
        let scope = self.interpreted_handlers.iter().find(|scope| scope.id == machine.handler_scope)
            .ok_or_else(|| invalid("lost emitted filter scope"))?;
        let InterpretedHandlerKind::Emitted { machine: saved, .. } = &scope.kind else {
            return Err(invalid("wrong emitted filter scope kind").into());
        };
        for (initialized, saved) in machine.initialized.iter_mut().zip(&saved.initialized) {
            *initialized |= *saved;
        }
        Ok(())
    }

    fn emit_run(
        &mut self,
        machine: &mut EmitMachine,
        start: usize,
        stack: Vec<Value>,
        mode: Mode,
        boundary: Option<(usize, usize)>,
    ) -> RunResult<EmitStep> {
        let state = self
            .reflection_interpreted_enter()
            .map_err(|error| RunError {
                trap: error.into(),
                pc: start,
            })?;
        let mark = self.transient_roots.len();
        let result = self.emit_run_loop(machine, start, stack, mode, boundary);
        self.transient_roots.truncate(mark);
        self.reflection_interpreted_exit(state);
        result
    }

    fn emit_run_loop(
        &mut self,
        machine: &mut EmitMachine,
        start: usize,
        stack: Vec<Value>,
        mode: Mode,
        boundary: Option<(usize, usize)>,
    ) -> RunResult<EmitStep> {
        let mut cursor = EmitCursor {
            pc: start,
            stack,
            exception: None,
        };
        let base = self.transient_roots.len();
        let mut active: Vec<(usize, ObjectRef)> = Vec::new();
        loop {
            let from = cursor.pc;
            if boundary.is_some_and(|(start, end)| from < start || from >= end) {
                return Err(RunError {
                    trap: invalid_il().into(),
                    pc: from,
                });
            }
            active.retain(|(index, _)| {
                let clause = &machine.clauses[*index];
                clause.start <= from && from < clause.end
            });
            cursor.exception = active.last().map(|(_, object)| *object);
            self.transient_roots.truncate(base);
            self.transient_roots.extend(cursor.stack.iter().cloned());
            self.transient_roots
                .extend(active.iter().map(|(_, object)| Value::Object(*object)));
            self.emit_work(1 + cursor.stack.len())
                .map_err(|trap| RunError { trap, pc: from })?;
            self.emit_scope_location(machine, from).map_err(|trap| RunError { trap, pc: from })?;
            let step = self.emit_step(machine, &mut cursor);
            self.emit_apply_filter_initialization(machine)
                .map_err(|trap| RunError { trap, pc: from })?;
            let step = step.map_err(|trap| {
                let trap = match trap {
                    Trap::Error(Error::InvalidProgram(_)) => invalid_il().into(),
                    error => error,
                };
                RunError { trap, pc: from }
            });
            match step {
                Ok(EmitStep::Continue) => {
                    if cursor.pc != from + 1 {
                        // An ordinary branch cannot cross a protected-region,
                        // handler or filter boundary. Leave performs an unwind.
                        for clause in &machine.clauses {
                            let part = |at: usize| {
                                (
                                    protected(clause, at),
                                    clause.start <= at && at < clause.end,
                                    clause
                                        .filter
                                        .is_some_and(|filter| filter <= at && at < clause.start),
                                )
                            };
                            if part(from) != part(cursor.pc) {
                                return Err(RunError {
                                    trap: invalid_il().into(),
                                    pc: from,
                                });
                            }
                        }
                    }
                }
                Ok(EmitStep::Return(value)) => {
                    if !matches!(mode, Mode::Main)
                        || machine.clauses.iter().any(|clause| {
                            protected(clause, from) || clause.start <= from && from < clause.end
                        })
                    {
                        return Err(RunError {
                            trap: invalid_il().into(),
                            pc: from,
                        });
                    }
                    return Ok(EmitStep::Return(value));
                }
                Ok(EmitStep::EndFinally) if matches!(mode, Mode::Cleanup) => {
                    return Ok(EmitStep::EndFinally)
                }
                Ok(EmitStep::EndFilter(accepted)) if matches!(mode, Mode::Filter) => {
                    return Ok(EmitStep::EndFilter(accepted))
                }
                Ok(EmitStep::EndFinally | EmitStep::EndFilter(_)) => {
                    return Err(RunError {
                        trap: invalid_il().into(),
                        pc: from,
                    })
                }
                Ok(EmitStep::Leave(target)) => {
                    if boundary.is_some_and(|(start, end)| target < start || target >= end) {
                        return Err(RunError {
                            trap: invalid_il().into(),
                            pc: from,
                        });
                    }
                    let cleanup = self.emit_cleanup(machine, from, Some(target), false, boundary);
                    match cleanup {
                        Ok(()) => {
                            cursor.stack.clear();
                            cursor.pc = target;
                        }
                        Err(error) => {
                            let (handler, exception) =
                                self.emit_dispatch(machine, error, boundary)?;
                            active.push((handler, exception));
                            cursor.stack = vec![Value::Object(exception)];
                            cursor.pc = machine.clauses[handler].start;
                        }
                    }
                }
                Err(error) => {
                    let (handler, exception) = self.emit_dispatch(machine, error, boundary)?;
                    active.push((handler, exception));
                    cursor.stack = vec![Value::Object(exception)];
                    cursor.pc = machine.clauses[handler].start;
                }
            }
        }
    }

    fn emit_cleanup(
        &mut self,
        machine: &mut EmitMachine,
        from: usize,
        target: Option<usize>,
        exceptional: bool,
        boundary: Option<(usize, usize)>,
    ) -> RunResult<()> {
        let mut clauses: Vec<_> = machine
            .clauses
            .iter()
            .enumerate()
            .filter(|(_, clause)| {
                (clause.kind == 2 || exceptional && clause.kind == 4)
                    && protected(clause, from)
                    && target.is_none_or(|target| !protected(clause, target))
                    && within(clause, boundary)
            })
            .map(|(index, clause)| (index, clause.try_end - clause.try_start, clause.start))
            .collect();
        clauses.sort_by_key(|(_, length, start)| (*length, *start));
        for (index, _, _) in clauses {
            let clause = machine.clauses[index].clone();
            let original = self.pending_exception.take();
            let _root = original.as_ref().map(|plan| self.heap.root(plan.object)).transpose()
                .map_err(|trap| RunError { trap: trap.into(), pc: clause.start })?;
            let result = self.emit_run(
                machine,
                clause.start,
                Vec::new(),
                Mode::Cleanup,
                Some((clause.start, clause.end)),
            );
            if result.is_ok() {
                self.pending_exception = original;
                self.emit_scope_location(machine, from)
                    .map_err(|trap| RunError { trap, pc: from })?;
            }
            match result? {
                EmitStep::EndFinally => {}
                _ => {
                    return Err(RunError {
                        trap: invalid_il().into(),
                        pc: clause.start,
                    })
                }
            }
        }
        Ok(())
    }

    fn emit_dispatch(
        &mut self,
        machine: &mut EmitMachine,
        error: RunError,
        boundary: Option<(usize, usize)>,
    ) -> RunResult<(usize, ObjectRef)> {
        let state = self
            .reflection_interpreted_enter()
            .map_err(|trap| RunError {
                trap: trap.into(),
                pc: error.pc,
            })?;
        let result = self.emit_dispatch_inner(machine, error, boundary);
        self.reflection_interpreted_exit(state);
        result
    }

    fn emit_dispatch_inner(
        &mut self,
        machine: &mut EmitMachine,
        error: RunError,
        boundary: Option<(usize, usize)>,
    ) -> RunResult<(usize, ObjectRef)> {
        self.emit_scope_location(machine, error.pc)
            .map_err(|trap| RunError { trap, pc: error.pc })?;
        let trap = self.prepare_unwind(error.trap);
        let Trap::Exception(exception) = trap else {
            return Err(RunError { trap, pc: error.pc });
        };
        self.transient_roots.push(Value::Object(exception));
        self.emit_apply_filter_initialization(machine)
            .map_err(|trap| RunError { trap, pc: error.pc })?;
        let selected = self.pending_exception.as_ref()
            .and_then(|plan| plan.target)
            .filter(|(scope, index)| {
                *scope == machine.handler_scope
                    && machine.clauses.get(*index).is_some_and(|clause| within(clause, boundary))
            })
            .map(|(_, index)| index);
        let target = selected.map(|index| machine.clauses[index].start);
        if let Err(replacement) = self.emit_cleanup(machine, error.pc, target, true, boundary) {
            return self.emit_dispatch(machine, replacement, boundary);
        }
        match selected {
            Some(index) => {
                self.pending_exception = None;
                Ok((index, exception))
            }
            None => Err(RunError { trap: Trap::Exception(exception), pc: error.pc }),
        }
    }

    pub(in crate::runtime::reflection_completion) fn emit_search_handler(
        &mut self,
        machine: &mut EmitMachine,
        pc: usize,
        exception: ObjectRef,
        boundary: Option<(usize, usize)>,
    ) -> VmResult<Option<usize>> {
        let mut candidates: Vec<_> = machine.clauses.iter().enumerate()
            .filter(|(_, clause)| {
                matches!(clause.kind, 0 | 1) && protected(clause, pc) && within(clause, boundary)
            })
            .map(|(index, clause)| (index, clause.try_end - clause.try_start, clause.try_start))
            .collect();
        candidates.sort_by_key(|(_, length, start)| (*length, std::cmp::Reverse(*start)));
        for (index, _, _) in candidates {
            let clause = machine.clauses[index].clone();
            let accepted = if let Some(filter) = clause.filter {
                // The filter is itself a swallowing exception boundary. Give
                // its nested EH clauses a fresh scope above that boundary,
                // while retaining the same heap-backed argument/local cells.
                let original_scope = machine.handler_scope;
                let outcome = self.with_exception_boundary(|runtime| {
                    let scope = runtime.interpreted_handler_enter(InterpretedHandlerKind::Emitted {
                        machine: machine.clone(), pc: filter,
                        boundary: Some((filter, clause.start)),
                    })?;
                    machine.handler_scope = scope;
                    let result = runtime.emit_run(
                        machine, filter, vec![Value::Object(exception)], Mode::Filter,
                        Some((filter, clause.start)),
                    );
                    let left = runtime.interpreted_handler_leave(scope);
                    machine.handler_scope = original_scope;
                    left?;
                    match result {
                        Ok(EmitStep::EndFilter(value)) => Ok(value),
                        Ok(_) => Err(invalid_il().into()),
                        Err(error) => Err(error.trap),
                    }
                });
                self.emit_scope_location(machine, pc)?;
                match outcome {
                    Ok(value) => value,
                    Err(error) => match self.normalize_trap(error) {
                        Trap::Exception(_) => false,
                        error => return Err(error),
                    },
                }
            } else if let Some(ty) = &clause.catch_type {
                self.assignable(&Value::Object(exception), ty)?
            } else {
                return Err(invalid_il().into());
            };
            if accepted {
                return Ok(Some(index));
            }
        }
        Ok(None)
    }
}
