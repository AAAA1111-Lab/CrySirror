//! Constructor-bound interpreter factories and runners. Original pattern,
//! options and culture live in traced fields of the factory/runner, separately
//! from the mutable protected fields of Regex. A borrowed factory and an already
//! cached runner retain their own original program, as the framework does.
use super::*;
pub(super) const FACTORY: &str = "System.Text.RegularExpressions.RegexInterpreterFactory";
pub(super) const RUNNER: &str = "System.Text.RegularExpressions.RegexInterpreter";
pub(super) fn is_runner(vm: &mut Runtime, value: &Value) -> bool {
    vm.value_type(value)
        .and_then(|t| vm.base_type_name(&t))
        .is_ok_and(|n| n == RUNNER)
}
pub(super) fn factory(vm: &mut Runtime, regex: &Value) -> Result<Value> {
    let entries = [
        (PATTERN, get(vm, regex, PATTERN)?),
        (OPTIONS, get(vm, regex, OPTIONS)?),
        (CULTURE, get(vm, regex, CULTURE)?),
    ];
    object(vm, FACTORY, &entries)
}
pub(super) fn new_runner(vm: &mut Runtime, factory: &Value) -> Result<Option<Value>> {
    if !vm
        .value_type(factory)
        .and_then(|t| vm.base_type_name(&t))
        .is_ok_and(|n| n == FACTORY)
    {
        return Ok(None);
    }
    let entries = [
        (PATTERN, get(vm, factory, PATTERN)?),
        (OPTIONS, get(vm, factory, OPTIONS)?),
        (CULTURE, get(vm, factory, CULTURE)?),
    ];
    let value = object(vm, RUNNER, &entries)?;
    runner::ctor(vm, &value)?;
    Ok(Some(value))
}
pub(super) fn find(
    vm: &mut Runtime,
    receiver: &Value,
    _regex: &Value,
    input: &[u16],
    beginning: usize,
    end: usize,
    start: usize,
    scan_start: usize,
    deadline: Option<std::time::Instant>,
) -> VmResult<Option<engine::Found>> {
    let pattern = get(vm, receiver, PATTERN)?;
    let pattern = vm.string_value(&pattern)?;
    charge(vm, pattern.len())?;
    let options = number(vm, receiver, OPTIONS)?;
    let culture = get(vm, receiver, CULTURE)?;
    let culture = vm.get_string(culture.as_object()?)?;
    let effective = if culture.is_empty() {
        options | engine::INVARIANT
    } else {
        options
    };
    let program = compiled(vm, &pattern, effective)?;
    let mut budget = engine::Budget {
        vm,
        deadline,
        turkish: matches!(culture.split('-').next(), Some("tr" | "az")),
        attempts: 0,
    };
    match program.find_start(input, beginning, end, start, scan_start, &mut budget) {
        Ok(found) => Ok(found),
        Err(Error::Managed {
            type_name, message, ..
        }) if type_name == TIMEOUT_ERROR => Err(runner::timed_out(vm, receiver, &message)?),
        Err(error) => Err(error.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ordinary_regex_cached_runner_does_not_retain_ismatched_input() {
        for input_text in ["aaaa", "bbbb"] {
            let mut vm = Runtime::new();
            let pattern = Value::Object(vm.string("a+").unwrap());
            let regex = create(&mut vm, pattern, 0, -10_000, None).unwrap();
            let _root = vm.root(regex.as_object().unwrap()).unwrap();
            let input = vm.string(input_text).unwrap();
            let origin = Value::Object(input);
            let units: Vec<_> = input_text.encode_utf16().collect();
            let found = super::super::find(
                &mut vm,
                &regex,
                &units,
                &origin,
                0,
                units.len(),
                0,
                0,
                0,
                None,
            )
            .unwrap();
            assert_eq!(found.is_some(), input_text == "aaaa");
            drop(found);
            vm.transient_roots.clear();
            vm.collect_garbage().unwrap();
            assert!(
                !vm.heap.is_live(input),
                "cached interpreter retained {input_text}"
            );
            let factory = get(&vm, &regex, runner_metadata::FACTORY_FIELD).unwrap();
            let runner = get(&vm, &regex, runner_metadata::RUNNER_CACHE).unwrap();
            assert!(vm.heap.is_live(factory.as_object().unwrap()));
            assert!(vm.heap.is_live(runner.as_object().unwrap()));
        }
    }
}
