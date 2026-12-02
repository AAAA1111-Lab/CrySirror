use super::*;
use crate::resource_limits::ResourceLimits;
use crate::runtime::symbols::SymbolLimits;

const IMAGE: &[u8] = include_bytes!("../../../validation/dev26r/loading-reference/payloads/v1/Dev26RLoadingPayload.dll");
const OTHER_VERSION: &[u8] = include_bytes!("../../../validation/dev26r/loading-reference/payloads/v2/Dev26RLoadingPayload.dll");
include!("../../../tests/fixtures/dev26r_loading_boundary_methods.rs");

fn descriptor(vm: &mut Runtime, owner: &str, name: &str, has_this: bool, parameters: Vec<TypeSig>, returned: TypeSig) -> ExternalMethod {
    ExternalMethod { owner: vm.builtin_type(owner), name: name.into(), assembly: usize::MAX,
        method_args: Vec::new(), method_token: None,
        signature: MethodSig { has_this, explicit_this: false, generic_arity: 0,
            params: parameters, return_type: returned, calling_convention: 0, sentinel: None } }
}
fn no_images_published(vm: &Runtime) {
    assert!(vm.assemblies.is_empty());
    assert!(vm.assembly_identities.is_empty());
    assert!(vm.managed_loading.assembly_contexts.is_empty());
    assert!(vm.managed_loading.caches.iter().all(HashMap::is_empty));
    assert!(vm.managed_loading.references.is_empty());
    assert_eq!(vm.resource_usage().unwrap().metadata_bytes, 0);
}

#[test]
fn managed_loading_install_resource_failure_is_transactional() {
    let mut vm = Runtime::new();
    default_context(&mut vm).unwrap();
    let mut limits = ResourceLimits::default();
    limits.max_metadata_image_bytes = Some(IMAGE.len() - 1);
    vm.set_resource_limits(limits).unwrap();
    assert!(matches!(install(&mut vm, 0, IMAGE, None), Err(Trap::Error(Error::ResourceLimit(_)))));
    no_images_published(&vm);
    vm.set_resource_limits(ResourceLimits::default()).unwrap();
    vm.config.max_steps = Some(0);
    assert!(matches!(install(&mut vm, 0, IMAGE, None), Err(Trap::Error(Error::ResourceLimit(_)))));
    no_images_published(&vm);
    vm.config.max_steps = None;
    let bad = install(&mut vm, 0, b"not a PE", None);
    assert!(bad.is_err());
    no_images_published(&vm);
    let id = install(&mut vm, 0, IMAGE, None).unwrap();
    assert_eq!(id, 0);
    assert_eq!(vm.resource_usage().unwrap().metadata_bytes, IMAGE.len());
    assert_eq!(install(&mut vm, 0, IMAGE, None).unwrap(), id);
    let mut limits = ResourceLimits::default();
    limits.max_metadata_bytes = Some(IMAGE.len());
    limits.max_loaded_assemblies = Some(1);
    vm.set_resource_limits(limits).unwrap();
    assert_eq!(install(&mut vm, 0, IMAGE, None).unwrap(), id);
    assert!(install(&mut vm, 0, OTHER_VERSION, None).is_err());
    assert_eq!(vm.assemblies.len(), 1);
    assert_eq!(vm.resource_usage().unwrap().metadata_bytes, IMAGE.len());
    assert_eq!(vm.managed_loading.caches[0].get("dev26rloadingpayload"), Some(&id));
}

#[test]
fn managed_loading_context_replacement_failure_keeps_registry_unchanged() {
    let mut vm = Runtime::new();
    default_context(&mut vm).unwrap();
    let owner = vm.builtin_type(ALC);
    let receiver = Value::Object(vm.new_object(&owner).unwrap());
    let context_count = vm.managed_loading.contexts.len();
    let static_count = vm.statics.len();
    let usage = vm.resource_usage().unwrap();
    let mut limits = ResourceLimits::default();
    limits.heap.max_live_payload_bytes = Some(usage.heap.live_payload_bytes);
    vm.set_resource_limits(limits).unwrap();
    assert!(matches!(initialize(&mut vm, &receiver, Value::Null, true), Err(Error::ResourceLimit(_))));
    assert_eq!(vm.managed_loading.contexts.len(), context_count);
    assert_eq!(vm.managed_loading.caches.len(), context_count);
    assert_eq!(vm.statics.len(), static_count);
    assert_eq!(get(&mut vm, &receiver, ID).unwrap(), Value::Null);
    assert_eq!(vm.resource_usage().unwrap(), usage);
    vm.set_resource_limits(ResourceLimits::default()).unwrap();
    assert_eq!(initialize(&mut vm, &receiver, Value::Null, true).unwrap(), context_count);
}

#[test]
fn managed_loading_invalid_signatures_do_not_publish_default_context() {
    let mut vm = Runtime::new();
    let alc = vm.builtin_type(ALC);
    let good = descriptor(&mut vm, ALC, "get_Default", false, Vec::new(), TypeSig::Class(alc.token));
    let mut malformed = Vec::new();
    let mut value = good.clone(); value.signature.explicit_this = true; malformed.push(value);
    let mut value = good.clone(); value.signature.calling_convention = 5; malformed.push(value);
    let mut value = good.clone(); value.signature.sentinel = Some(0); malformed.push(value);
    let mut value = good.clone(); value.signature.generic_arity = 1; malformed.push(value);
    let mut value = good.clone(); value.method_args.push(TypeHandle::builtin(8)); malformed.push(value);
    let mut value = good.clone(); value.owner.generic_args.push(TypeHandle::builtin(8)); malformed.push(value);
    let mut value = good.clone(); value.signature.return_type = TypeSig::ValueType(alc.token); malformed.push(value);
    let mut value = good.clone(); value.signature.return_type = TypeSig::Void; malformed.push(value);
    for value in malformed {
        let before = vm.resource_usage().unwrap();
        let result = call(&mut vm, &value, &[]).unwrap();
        assert!(matches!(result, Err(Trap::Error(Error::Unsupported(_)))), "{result:?}");
        assert!(vm.managed_loading.contexts.is_empty());
        assert!(vm.managed_loading.caches.is_empty());
        assert!(vm.statics.is_empty());
        assert!(vm.transient_roots.is_empty());
        assert_eq!(vm.resource_usage().unwrap(), before);
    }
    assert!(call(&mut vm, &good, &[]).unwrap().is_ok());
    assert_eq!(vm.managed_loading.contexts.len(), 1);
}

#[test]
fn managed_loading_wrapper_budget_failure_does_not_commit_metadata() {
    let mut vm = Runtime::new();
    default_context(&mut vm).unwrap();
    let raw = Value::Object(vm.make_array(TypeHandle::builtin(5), IMAGE.iter().map(|b| Value::I32(*b as i32)).collect()).unwrap());
    let assembly_type = vm.builtin_type(ASSEMBLY);
    let method = descriptor(&mut vm, ASSEMBLY, "Load", false,
        vec![TypeSig::SzArray(Box::new(TypeSig::U1))], TypeSig::Class(assembly_type.token));
    let mut limits = ResourceLimits::default();
    // Enough for the individual context and its name, but not the returned
    // RuntimeAssembly wrapper. Failure must not publish or charge the image.
    limits.heap.max_live_objects = Some(vm.resource_usage().unwrap().heap.live_objects + 2);
    vm.set_resource_limits(limits).unwrap();
    let result = call(&mut vm, &method, &[raw]).unwrap();
    assert!(matches!(result, Err(Trap::Error(Error::ResourceLimit(_)))), "{result:?}");
    no_images_published(&vm);
}

#[test]
fn managed_loading_symbol_budget_failure_does_not_commit_metadata() {
    let mut vm = Runtime::new();
    let receiver = default_context(&mut vm).unwrap();
    let assembly = vm.io_readonly_memory_stream(include_bytes!("../../../tests/fixtures/dev25/loading/SymbolCasesPortableDebug.dll")).unwrap();
    let symbols = vm.io_readonly_memory_stream(include_bytes!("../../../tests/fixtures/dev25/loading/SymbolCasesPortableDebug.pdb")).unwrap();
    let mut limits = SymbolLimits::default(); limits.pdb.max_bytes = 0;
    vm.set_symbol_limits(limits).unwrap();
    let stream = vm.builtin_type(STREAM); let assembly_type = vm.builtin_type(ASSEMBLY);
    let method = descriptor(&mut vm, ALC, "LoadFromStream", true,
        vec![TypeSig::Class(stream.token), TypeSig::Class(stream.token)], TypeSig::Class(assembly_type.token));
    let result = call(&mut vm, &method, &[receiver, assembly, symbols]).unwrap();
    assert!(matches!(result, Err(Trap::Error(Error::ResourceLimit(_)))), "{result:?}");
    no_images_published(&vm);
    assert_eq!(vm.symbol_bytes(), 0);
}

#[test]
fn managed_loading_resolver_boundaries_match_independent_clr_and_clear_search_state() {
    for stress in [false, true] {
        for &(method, expected) in LOADING_BOUNDARY_DEV26R {
            let mut vm = Runtime::with_config(RuntimeConfig { gc_stress: stress, max_steps: Some(8_000_000), ..RuntimeConfig::default() });
            let assembly = vm.load_assembly(include_bytes!("../../../validation/dev26r/loading-boundary-probes/Probe.dll")).unwrap();
            let result = vm.invoke_static(assembly, "LoadingBoundaryDev26r.Cases", method, &[]);
            let value = result.unwrap_or_else(|error| panic!("{method}/gc={stress}: {error:?}")).unwrap();
            assert_eq!(vm.get_string(value.as_object().unwrap()).unwrap(), expected, "{method}/gc={stress}");
            assert!(vm.managed_loading.resolving.is_empty(), "{method}/gc={stress}");
            assert!(vm.filter_boundaries.is_empty(), "{method}/gc={stress}");
            assert!(vm.pending_exception.is_none(), "{method}/gc={stress}");
            assert!(vm.transient_roots.is_empty(), "{method}/gc={stress}");
        }
    }
}
