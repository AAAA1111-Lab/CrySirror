use super::*;
fn method(
    ty: &TypeHandle,
    name: &str,
    has_this: bool,
    params: Vec<TypeSig>,
    result: TypeSig,
) -> ExternalMethod {
    ExternalMethod {
        owner: ty.clone(),
        name: name.into(),
        assembly: usize::MAX,
        method_args: vec![],
        method_token: None,
        signature: MethodSig {
            has_this,
            explicit_this: false,
            generic_arity: 0,
            calling_convention: 0,
            sentinel: None,
            params,
            return_type: result,
        },
    }
}
#[test]
fn forged_gc_handle_signatures_cannot_allocate_or_free_registrations() {
    let mut vm = Runtime::new();
    let assembly = vm
        .load_assembly(include_bytes!(
            "../../../tests/fixtures/GCHandlesFixture.dll"
        ))
        .unwrap();
    let tokens: Vec<_> = vm
        .assembly(assembly)
        .unwrap()
        .member_refs
        .iter()
        .filter(|member| member.name == "Alloc")
        .map(|member| member.token)
        .collect();
    let alloc = tokens
        .into_iter()
        .find_map(
            |token| match vm.resolve_method(assembly, token, &[], &[]).unwrap() {
                CallTarget::External(method)
                    if method.signature.params.len() == 1
                        && vm.base_type_name(&method.owner).unwrap() == HANDLE =>
                {
                    Some(method)
                }
                _ => None,
            },
        )
        .expect("real GCHandle.Alloc MemberRef");
    let ty = alloc.owner.clone();
    let TypeSig::ValueType(return_token) = alloc.signature.return_type else {
        panic!("GCHandle return must be metadata valuetype")
    };
    let mut malformed = Vec::new();
    let mut e = alloc.clone();
    e.signature.return_type = TypeSig::Class(return_token);
    malformed.push(e);
    let mut e = alloc.clone();
    e.signature.return_type = TypeSig::I;
    malformed.push(e);
    let mut e = alloc.clone();
    e.signature.params = vec![TypeSig::String];
    malformed.push(e);
    let mut e = alloc.clone();
    e.signature.params = vec![TypeSig::ByRef(Box::new(TypeSig::Object))];
    malformed.push(e);
    let mut e = alloc.clone();
    e.signature.has_this = true;
    malformed.push(e);
    let mut e = alloc.clone();
    e.signature.explicit_this = true;
    malformed.push(e);
    let mut e = alloc.clone();
    e.signature.generic_arity = 1;
    malformed.push(e);
    let mut e = alloc.clone();
    e.method_args.push(TypeHandle::builtin(8));
    malformed.push(e);
    let mut e = alloc.clone();
    e.signature.calling_convention = 5;
    malformed.push(e);
    let mut e = alloc.clone();
    e.signature.sentinel = Some(0);
    malformed.push(e);
    let mut e = alloc.clone();
    e.owner.generic_args.push(TypeHandle::builtin(8));
    malformed.push(e);
    for e in malformed {
        assert!(matches!(
            vm.gc_handles_call(&e, &[Value::Null]).unwrap(),
            Err(Trap::Error(Error::Unsupported(_)))
        ));
        assert_eq!(vm.heap.stats().root_registrations, 0);
    }
    let value = vm
        .gc_handles_call(&alloc, &[Value::Null])
        .unwrap()
        .unwrap()
        .unwrap();
    let id = vm.gc_handle_id(&value, &ty).unwrap();
    for e in [
        method(&ty, "Free", false, vec![], TypeSig::Void),
        method(&ty, "Free", true, vec![], TypeSig::Bool),
        method(&ty, "Free", true, vec![TypeSig::I4], TypeSig::Void),
    ] {
        assert!(matches!(
            vm.gc_handles_call(&e, std::slice::from_ref(&value))
                .unwrap(),
            Err(Trap::Error(Error::Unsupported(_)))
        ));
        assert_eq!(vm.heap.gc_handle_kind(id).unwrap(), GcHandleKind::Normal);
    }
    vm.heap.free_gc_handle(id).unwrap();
}
