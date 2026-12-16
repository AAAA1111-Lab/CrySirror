use unity_clr::{Runtime, Value};

#[test]
#[ignore = "CHAR_CONVERSION_DLL points to the mcs-built CharConversion.cs"]
fn character_and_radix_conversions() -> unity_clr::Result<()> {
    for mut vm in [
        Runtime::new(),
        Runtime::with_game_config(Default::default()),
    ] {
        let id = vm.load_file(std::env::var("CHAR_CONVERSION_DLL").unwrap())?;
        assert_eq!(
            vm.invoke_static(id, "CharConversion", "Main", &[])?,
            Some(Value::I32(0))
        );
    }
    Ok(())
}

#[test]
#[ignore = "BEHAVIOR_DESIGNER_DLL points to a local managed BehaviorDesigner.Runtime.dll"]
fn managed_json_parser_uses_utf16_code_units() -> unity_clr::Result<()> {
    let mut vm = Runtime::with_game_config(Default::default());
    let id = vm.load_file(std::env::var("BEHAVIOR_DESIGNER_DLL").unwrap())?;
    for text in [r#" "a\u6d77\uD83D\uDE00""#, r#" "a海😀""#] {
        let input = Value::Object(vm.string(text)?);
        let result = vm
            .invoke_static(
                id,
                "BehaviorDesigner.Runtime.MiniJSON",
                "Deserialize",
                &[input],
            )?
            .unwrap();
        assert_eq!(
            vm.string_value(&result)?,
            "a海😀".encode_utf16().collect::<Vec<_>>()
        );
    }
    let input = Value::Object(vm.string(r#" {"name":"海","nodes":[-1, true, 1.75]}"#)?);
    let result = vm
        .invoke_static(
            id,
            "BehaviorDesigner.Runtime.MiniJSON",
            "Deserialize",
            &[input],
        )?
        .unwrap();
    assert!(matches!(result, Value::Object(_)));
    Ok(())
}
