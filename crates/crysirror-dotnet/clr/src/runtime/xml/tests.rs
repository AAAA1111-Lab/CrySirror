use super::*;
#[test]
fn xml_parser_preserves_prefix_before_failure() {
    let n = parser::parse("<root><a/>bad&missing;</root>", parser::Options::default());
    assert_eq!(n.iter().map(|n| n.kind).collect::<Vec<_>>(), [1, 1, -1]);
}

fn method(
    vm: &mut Runtime,
    owner: &str,
    name: &str,
    params: Vec<TypeSig>,
    return_type: TypeSig,
) -> ExternalMethod {
    ExternalMethod {
        owner: vm.builtin_type(owner),
        name: name.into(),
        assembly: usize::MAX,
        method_token: None,
        method_args: vec![],
        signature: MethodSig {
            has_this: true,
            explicit_this: false,
            generic_arity: 0,
            calling_convention: 0,
            sentinel: None,
            params,
            return_type,
        },
    }
}
#[test]
fn xml_forged_reader_result_is_rejected_before_input_access() {
    let mut vm = Runtime::new();
    let reader = object(&mut vm, READER_IMPL, &[(STATE, Value::I32(0))]).unwrap();
    let e = method(&mut vm, READER, "Read", vec![], TypeSig::String);
    assert!(matches!(
        call(&mut vm, &e, &[reader.clone()]),
        Some(Err(Trap::Error(Error::Unsupported(_))))
    ));
    assert_eq!(int(&vm, &reader, STATE).unwrap(), 0);
    assert!(matches!(get(&vm, &reader, DATA).unwrap(), Value::Null));
}
#[test]
fn xml_forged_writer_result_is_rejected_before_state_publication() {
    let mut vm = Runtime::new();
    let empty = string(&mut vm, "").unwrap();
    let writer = object(
        &mut vm,
        WRITER_IMPL,
        &[(STATE, Value::I32(0)), (DATA, empty)],
    )
    .unwrap();
    let message = string(&mut vm, "payload").unwrap();
    let e = method(
        &mut vm,
        WRITER,
        "WriteString",
        vec![TypeSig::String],
        TypeSig::Bool,
    );
    assert!(matches!(
        call(&mut vm, &e, &[writer.clone(), message]),
        Some(Err(Trap::Error(Error::Unsupported(_))))
    ));
    assert_eq!(int(&vm, &writer, STATE).unwrap(), 0);
    assert_eq!(text(&vm, &get(&vm, &writer, DATA).unwrap()).unwrap(), "");
}
#[test]
fn xml_parser_counts_utf16_columns_and_cr_lines() {
    let n = parser::parse("<r>\r <a/>\r\n🙂<b/></r>", parser::Options::default());
    let a = n.iter().find(|n| n.name == "a").unwrap();
    let b = n.iter().find(|n| n.name == "b").unwrap();
    assert_eq!((a.line, a.column), (2, 3));
    assert_eq!((b.line, b.column), (3, 4));
}

#[test]
fn xml_chunk_signature_is_checked_before_buffer_or_cursor_access() {
    let mut vm = Runtime::new();
    let reader = object(&mut vm, READER_IMPL, &[(STATE, Value::I32(1))]).unwrap();
    let e = method(
        &mut vm,
        READER,
        "ReadValueChunk",
        vec![
            TypeSig::SzArray(Box::new(TypeSig::Char)),
            TypeSig::I4,
            TypeSig::I4,
        ],
        TypeSig::String,
    );
    assert!(matches!(
        call(
            &mut vm,
            &e,
            &[reader.clone(), Value::Null, Value::I32(-1), Value::I32(-1)]
        ),
        Some(Err(Trap::Error(Error::Unsupported(_))))
    ));
    assert_eq!(int(&vm, &reader, STATE).unwrap(), 1);
    assert_eq!(int(&vm, &reader, VALUE_POSITION).unwrap(), 0);
}

#[test]
fn xml_markup_signature_is_checked_before_input_access() {
    let mut vm = Runtime::new();
    let reader = object(&mut vm, READER_IMPL, &[(STATE, Value::I32(1))]).unwrap();
    let e = method(&mut vm, READER, "ReadOuterXml", vec![], TypeSig::Bool);
    assert!(matches!(
        call(&mut vm, &e, &[reader.clone()]),
        Some(Err(Trap::Error(Error::Unsupported(_))))
    ));
    assert_eq!(int(&vm, &reader, STATE).unwrap(), 1);
}

#[test]
fn xml_close_releases_reader_buffers_and_borrowed_source() {
    let mut vm = Runtime::new();
    let settings = object(&mut vm, READER_SETTINGS, &[(CLOSE_ENDPOINT, Value::I32(0))]).unwrap();
    let source = object(&mut vm, STRING_READER, &[]).unwrap();
    let reader = object(
        &mut vm,
        READER_IMPL,
        &[
            (STATE, Value::I32(1)),
            (SETTINGS, settings),
            (SOURCE, source),
            (ENDPOINT_KIND, Value::I32(1)),
        ],
    )
    .unwrap();
    let e = method(&mut vm, READER, "Close", vec![], TypeSig::Void);
    assert!(matches!(
        call(&mut vm, &e, &[reader.clone()]),
        Some(Ok(None))
    ));
    assert_eq!(int(&vm, &reader, STATE).unwrap(), 4);
    for key in [SOURCE, INPUT_BLOCK, DATA, TEXT, STACK, VALUE_RETRY_PREFIX] {
        assert!(matches!(get(&vm, &reader, key).unwrap(), Value::Null));
    }
}
