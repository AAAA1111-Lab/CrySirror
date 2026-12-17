use super::*;
use std::sync::Arc;

fn number(code: &mut Vec<u8>, n: i32) {
    code.push(0x32);
    code.extend(n.to_be_bytes());
}

fn call(code: &mut Vec<u8>, target: &str) {
    code.push(0x33);
    code.extend(target.as_bytes());
    code.push(0);
    number(code, 1);
    number(code, 21);
    code.push(0x18);
}

fn scenario(name: &str, emit: impl FnOnce(&mut Vec<u8>)) -> Module {
    let mut body = vec![1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    body.extend([0x19, 0, 0, 0, 0]);
    emit(&mut body);
    body.push(0);
    Module::parse(name, body).unwrap()
}

fn nested(name: &str, child: &str) -> Module {
    scenario(name, |code| {
        number(code, 23);
        call(code, child);
        call(code, child);
    })
}

#[test]
fn scenario_calls_restore_operands_and_cursors_and_keep_child_writes() -> Result<()> {
    let lib = Library::load(Module::parse("LIB", vec![0; 9])?)?;
    let root = nested("ROOT", "MIDDLE");
    let middle = Arc::new(nested("MIDDLE", "LEAF"));
    let leaf = scenario("LEAF", |code| {
        number(code, 41);
        number(code, 3);
        code.push(0x0c);
        number(code, -1);
    });
    let mut vm = Machine::new(0);
    for _ in 0..2 {
        assert_eq!(vm.run(&root, &lib, &mut 100)?, Event::System(21));
        vm.call_scenario(&root, None, &middle, &lib)?;
        for _ in 0..2 {
            assert_eq!(vm.run(&middle, &lib, &mut 100)?, Event::System(21));
            vm.call_scenario(&root, Some(middle.clone()), &leaf, &lib)?;
            // Cold restore independently reopens each parent and verifies both links.
            let mut cold: Machine = serde_json::from_slice(&serde_json::to_vec(&vm)?)?;
            cold.rebind_callers(|name| match name {
                "ROOT" => Ok(nested("ROOT", "MIDDLE")),
                "MIDDLE" => Ok(nested("MIDDLE", "LEAF")),
                _ => bail!("unknown parent"),
            })?;
            cold.validate_callers(&root, &lib, "LEAF")?;
            vm = cold;
            assert_eq!(vm.run(&leaf, &lib, &mut 100)?, Event::End);
            assert_eq!(vm.return_scenario()?.unwrap().name(), "MIDDLE");
            assert_eq!(vm.arguments(), &[Value::Int(23)]);
            assert_eq!(vm.vars.byte(3), 41);
        }
        assert_eq!(vm.run(&middle, &lib, &mut 100)?, Event::End);
        assert_eq!(vm.return_scenario()?.unwrap().name(), "ROOT");
        assert_eq!(vm.arguments(), &[Value::Int(23)]);
    }
    assert_eq!(vm.run(&root, &lib, &mut 100)?, Event::End);
    assert!(vm.return_scenario().is_err());
    Ok(())
}

#[test]
fn failed_scenario_load_or_corrupt_caller_never_commits_a_transition() -> Result<()> {
    let lib = Library::load(Module::parse("LIB", vec![0; 9])?)?;
    let root = Arc::new(nested("LOOP", "LOOP"));
    let unrequested = nested("OTHER", "LOOP");
    let mut vm = Machine::new(0);
    for _ in 0..MAX_DEPTH {
        assert_eq!(vm.run(&root, &lib, &mut 100)?, Event::System(21));
        let waiting = serde_json::to_vec(&vm)?;
        assert!(
            vm.call_scenario(&root, Some(root.clone()), &unrequested, &lib)
                .is_err()
        );
        assert_eq!(serde_json::to_vec(&vm)?, waiting);
        vm.call_scenario(&root, Some(root.clone()), &root, &lib)?;
    }
    assert_eq!(vm.run(&root, &lib, &mut 100)?, Event::System(21));
    let saved = serde_json::to_value(&vm)?;
    assert!(
        vm.call_scenario(&root, Some(root.clone()), &root, &lib)
            .is_err()
    );
    assert_eq!(serde_json::to_value(&vm)?, saved);
    for (field, value) in [
        ("return_pc", serde_json::json!(1)),
        ("pc", serde_json::json!(0)),
        ("name", serde_json::json!("WRONG")),
        ("digest", serde_json::json!(vec![0; 32])),
    ] {
        let mut invalid = saved.clone();
        invalid["callers"][0][field] = value;
        let bad: Machine = serde_json::from_value(invalid)?;
        assert!(
            bad.validate_callers(&root, &lib, "LOOP").is_err(),
            "{field}"
        );
    }
    let mut cold: Machine = serde_json::from_value(saved)?;
    assert!(
        cold.rebind_callers(|_| Ok(nested("LOOP", "OTHER")))
            .is_err()
    );
    assert!(cold.validate_callers(&root, &lib, "OTHER").is_err());
    Ok(())
}

#[test]
fn scenario_predicates_use_signed_division_remainder_and_ordering() {
    let int = Value::Int;
    for (op, a, b, expected) in [(0x37, -7, 3, -2), (0x38, -7, 3, -1), (0x3f, -1, -2, 1)] {
        assert_eq!(Value::binary(int(a), int(b), op).unwrap(), int(expected));
    }
    for op in [0x37, 0x38] {
        assert!(Value::binary(int(7), int(0), op).is_err());
        assert!(Value::binary(int(i32::MIN), int(-1), op).is_err());
    }
}

#[test]
fn scenario_called_from_library_restores_its_local_arguments() -> Result<()> {
    let mut bytes = vec![0; 8];
    number(&mut bytes, 1);
    number(&mut bytes, 4);
    let skip = bytes.len();
    bytes.extend([0x16, 0, 0, 0, 0]);
    call(&mut bytes, "NESTED");
    number(&mut bytes, 0);
    bytes.push(0x06);
    number(&mut bytes, 9);
    bytes.push(0x0e);
    bytes.extend([0x01, 0, 0, 0, 0]);
    let end = (bytes.len() - 8) as u32;
    bytes[skip + 1..skip + 5].copy_from_slice(&end.to_be_bytes());
    bytes.push(0);
    let lib = Library::load(Module::parse("LIB", bytes)?)?;
    let parent = scenario("PARENT", |code| {
        number(code, 345);
        number(code, 77);
        number(code, 4);
        code.push(0x17);
        number(code, 9);
        code.push(0x04);
    });
    let child = scenario("NESTED", |_| {});
    let mut vm = Machine::new(0);
    assert_eq!(vm.run(&parent, &lib, &mut 80)?, Event::System(21));
    vm.call_scenario(&parent, None, &child, &lib)?;
    vm.validate_callers(&parent, &lib, child.name())?;
    assert_eq!(vm.run(&child, &lib, &mut 80)?, Event::End);
    vm.return_scenario()?;
    assert_eq!(vm.run(&parent, &lib, &mut 80)?, Event::End);
    assert_eq!(vm.arguments(), &[Value::Int(345), Value::Int(77)]);
    Ok(())
}

#[test]
fn suspended_parent_uses_the_executed_label_across_a_jump() -> Result<()> {
    let lib = Library::load(Module::parse("LIB", vec![0; 9])?)?;
    let child = scenario("LEAF", |_| {});
    // Label 0 jumps past label 1. Label 1 itself cannot reach the call.
    let mut bytes = vec![2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 10, 0, 0, 0];
    bytes.extend([0x19, 0, 0, 0, 0, 0x15, 0, 0, 0, 16, 0x19, 0, 0, 0, 1, 0]);
    call(&mut bytes, "LEAF");
    bytes.push(0);
    let root = Module::parse("ROOT", bytes)?;
    let mut vm = Machine::new(0);
    assert_eq!(vm.run(&root, &lib, &mut 32)?, Event::System(21));
    vm.call_scenario(&root, None, &child, &lib)?;
    let saved = serde_json::to_value(&vm)?;
    let cold: Machine = serde_json::from_value(saved.clone())?;
    cold.validate_callers(&root, &lib, "LEAF")?;
    for label in [Some(1), None] {
        let mut bad = saved.clone();
        bad["callers"][0]["label"] = serde_json::json!(label);
        let vm: Machine = serde_json::from_value(bad)?;
        assert!(vm.validate_callers(&root, &lib, "LEAF").is_err());
    }
    // Forging both the child name and the saved argument cannot override code.
    let mut bad = saved;
    bad["callers"][0]["stack"][0] = serde_json::to_value(Value::Bytes(b"FAKE".to_vec()))?;
    let vm: Machine = serde_json::from_value(bad)?;
    assert!(vm.validate_callers(&root, &lib, "FAKE").is_err());
    Ok(())
}

#[test]
fn only_a_parent_may_suspend_before_the_first_label() -> Result<()> {
    let lib = Library::load(Module::parse("LIB", vec![0; 9])?)?;
    let mut bytes = vec![0; 8];
    call(&mut bytes, "LEAF");
    bytes.push(0);
    let root = Module::parse("ROOT", bytes)?;
    let child = scenario("LEAF", |_| {});
    let mut vm = Machine::new(0);
    assert_eq!(vm.run(&root, &lib, &mut 32)?, Event::System(21));
    assert!(vm.validate_wait(&root, &lib).is_err());
    vm.call_scenario(&root, None, &child, &lib)?;
    vm.validate_callers(&root, &lib, "LEAF")?;
    assert_eq!(vm.run(&child, &lib, &mut 8)?, Event::End);
    vm.return_scenario()?;
    assert_eq!(vm.run(&root, &lib, &mut 8)?, Event::End);
    Ok(())
}

#[test]
fn navigation_mode_must_match_the_exact_expression_and_byte_bank() -> Result<()> {
    let lib = Library::load(Module::parse("LIB", vec![0; 9])?)?;
    let navigation = |index| {
        scenario("NAV", |code| {
            number(code, 1);
            number(code, index);
            code.extend([0x02, 0x35]);
            number(code, 10);
            number(code, 33);
            code.push(0x34);
            number(code, 29);
            code.push(0x18);
        })
    };
    let script = navigation(614);
    for byte in [0, 1] {
        let mut vm = Machine::new(0);
        vm.vars.set_byte(614, byte);
        assert_eq!(vm.run(&script, &lib, &mut 32)?, Event::System(29));
        assert_eq!(vm.validate_wait(&script, &lib)?, 29);
        assert!(vm.validate_wait(&navigation(615), &lib).is_err());
        vm.vars.set_byte(614, 1 - byte);
        assert!(vm.validate_wait(&script, &lib).is_err());
    }
    Ok(())
}

#[test]
fn recovered_choice_must_keep_the_authored_slot_and_condition() -> Result<()> {
    // A conditional second slot. Its registration is followed by the wait in LIB 8.
    let mut bytes = vec![1, 0, 0, 0, 1, 0, 0, 0, 5, 0, 0, 0, 5, 0, 0, 0];
    bytes.extend([0x1a, 0, 0, 0, 0, 0x19, 0, 0, 0, 0]);
    for n in [-1, 0, 1] {
        number(&mut bytes, n);
    }
    bytes.push(0x18);
    number(&mut bytes, 7);
    bytes.push(0x02);
    let jump = bytes.len();
    bytes.extend([0x14, 0, 0, 0, 0]);
    number(&mut bytes, 1);
    let declaration = bytes.len();
    bytes.extend([0x1b, 0, 0, 0, 0, 0x0b, b'B', 0, 0]);
    let end = (bytes.len() - 16) as u32;
    for pc in [jump, declaration] {
        bytes[pc + 1..pc + 5].copy_from_slice(&end.to_be_bytes());
    }
    number(&mut bytes, 8);
    bytes.extend([0x17, 0]);
    let script = Module::parse("CHOICE", bytes)?;
    let mut bytes = vec![0; 8];
    number(&mut bytes, 0);
    number(&mut bytes, 8);
    bytes.extend([0x16, 0, 0, 0, 31]);
    number(&mut bytes, 2);
    number(&mut bytes, 1);
    bytes.extend([0x18, 0x01, 0, 0, 0, 0, 0]);
    let lib = Library::load(Module::parse("LIB", bytes)?)?;
    let mut vm = Machine::new(0);
    vm.vars.set_byte(7, 1);
    assert_eq!(vm.run(&script, &lib, &mut 32)?, Event::System(1));
    vm.prepare_choices()?;
    vm.complete(2, None)?;
    assert_eq!(vm.run(&script, &lib, &mut 32)?, Event::System(1));
    let mut cold: Machine = serde_json::from_slice(&serde_json::to_vec(&vm)?)?;
    assert_eq!(cold.validate_wait(&script, &lib)?, 1);
    assert_eq!(cold.choice_options(&script)?, vec![(2, "B".into())]);
    let mut forged = serde_json::to_value(&vm)?;
    let slots = forged["choice_set"]["slots"].as_object_mut().unwrap();
    let body = slots.remove("2").unwrap();
    slots.insert("1".into(), body);
    let bad: Machine = serde_json::from_value(forged)?;
    assert!(bad.validate_wait(&script, &lib).is_err());
    cold.vars.set_byte(7, 0);
    assert!(cold.validate_wait(&script, &lib).is_err());
    Ok(())
}
