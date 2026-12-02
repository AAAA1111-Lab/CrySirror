use super::*;

const PAYLOAD: &[u8] = include_bytes!("../../../tests/fixtures/Dev28ReclamationPayload.dll");
fn create(vm: &mut Runtime) -> (Value, usize, usize) {
    default_context(vm).unwrap();
    let ty = vm.builtin_type(ALC);
    let context = Value::Object(vm.new_object(&ty).unwrap());
    let id = initialize(vm, &context, Value::Null, true).unwrap();
    let assembly = install(vm, id, PAYLOAD, None).unwrap();
    vm.transient_roots.clear();
    (context, id, assembly)
}
fn drain(vm: &mut Runtime) {
    for _ in 0..6 { vm.collect_garbage().unwrap(); vm.run_pending_finalizers().unwrap(); }
    vm.collect_garbage().unwrap();
}
#[test]
fn dev28_unload_releases_real_metadata_and_budget_exactly_once() {
    let mut vm = Runtime::new();
    let (context, id, assembly) = create(&mut vm);
    let image_weak = Arc::downgrade(&vm.assemblies[assembly]);
    let ty = vm.find_type(assembly, "Dev28ReclamationPayload.Api").unwrap();
    let method = vm.find_method(assembly, "Dev28ReclamationPayload.Api", "StaticRead", 0).unwrap();
    vm.invoke(method.clone(), &[]).unwrap();
    assert!(vm.bodies.contains_key(&(assembly, method.token)));
    unload(&mut vm, &context, id).unwrap();
    drain(&mut vm);
    assert_eq!(vm.resource_usage().unwrap().metadata_bytes, 0);
    assert_eq!(vm.resource_usage().unwrap().loaded_assemblies, 0);
    assert_eq!(vm.assemblies().count(), 0);
    assert!(image_weak.upgrade().is_none(), "original PE/metadata Arc was actually released");
    assert!(vm.assembly(assembly).is_err());
    assert!(vm.type_name(&ty).is_err());
    assert!(vm.invoke(method.clone(), &[]).is_err());
    assert!(!vm.bodies.contains_key(&(assembly, method.token)));
    assert!(!vm.heap.is_live(context.as_object().unwrap()));
    drain(&mut vm);
    assert_eq!(vm.resource_usage().unwrap().metadata_bytes, 0);
    let (_, _, next) = create(&mut vm);
    assert!(next > assembly);
    assert!(vm.assembly(assembly).is_err());
    assert_eq!(vm.resource_usage().unwrap().metadata_bytes, PAYLOAD.len());
}
#[test]
fn dev28_external_assembly_root_defers_reclamation_until_drop() {
    let mut vm=Runtime::new(); let (context,id,assembly)=create(&mut vm);
    let wrapper=context_assembly(&mut vm,assembly).unwrap();
    let root=vm.root(wrapper.as_object().unwrap()).unwrap();
    unload(&mut vm,&context,id).unwrap();drain(&mut vm);
    assert!(vm.assembly(assembly).is_ok());assert!(vm.heap.is_live(context.as_object().unwrap()));
    drop(root);drain(&mut vm);assert!(vm.assembly(assembly).is_err());
}
#[test]
fn dev28_raw_method_token_and_byref_roots_own_metadata() {
    for kind in 0..4 {
        let mut vm=Runtime::new(); let (context,id,assembly)=create(&mut vm);
        let ty=vm.find_type(assembly,"Dev28ReclamationPayload.Api").unwrap();
        let method=vm.find_method(assembly,"Dev28ReclamationPayload.Api","StaticRead",0).unwrap();
        let field=vm.assembly(assembly).unwrap().type_def(ty.token).unwrap().fields[0];
        let field=FieldHandle::new(assembly,field,ty.clone());
        let value=match kind {
            0=>Value::MethodPtr(method),
            1=>Value::Token(RuntimeToken::Type(ty)),
            2=>Value::ByRef(ManagedByRef::Static(field)),
            _=>Value::ByRef(ManagedByRef::Native{address:0,element:ty,read_only:true}),
        };
        vm.transient_roots.push(value);unload(&mut vm,&context,id).unwrap();drain(&mut vm);
        assert!(vm.assembly(assembly).is_ok(),"kind={kind}");
        vm.transient_roots.clear();drain(&mut vm);assert!(vm.assembly(assembly).is_err(),"kind={kind}");
    }
}
#[test]
fn dev28_reclaimed_image_budget_allows_another_private_load() {
    let mut vm=Runtime::new();let (context,id,assembly)=create(&mut vm);
    let mut limits=vm.resource_limits();limits.max_loaded_assemblies=Some(1);limits.max_metadata_bytes=Some(PAYLOAD.len());vm.set_resource_limits(limits).unwrap();
    unload(&mut vm,&context,id).unwrap();drain(&mut vm);
    let (_,_,next)=create(&mut vm);assert!(next>assembly);assert_eq!(vm.resource_usage().unwrap().loaded_assemblies,1);
}
#[test]
fn dev28_private_thread_static_cycle_does_not_self_root_after_unload() {
    let mut vm=Runtime::new();let (context,id,assembly)=create(&mut vm);
    let ty=vm.find_type(assembly,"Dev28ReclamationPayload.Api").unwrap();
    let key=FieldHandle::new(assembly,0x04000001,ty);
    let thread_id=vm.thread_id;
    vm.thread_statics.entry(thread_id).or_default().insert(key.clone(),context.clone());
    vm.thread_static_defaults.insert(key.clone(),context.clone());
    unload(&mut vm,&context,id).unwrap();drain(&mut vm);
    assert!(vm.assembly(assembly).is_err());assert!(!vm.thread_static_defaults.contains_key(&key));
    assert!(!vm.thread_statics[&thread_id].contains_key(&key));
}
#[test]
fn dev28_resolved_cross_context_dependency_keeps_owner_then_collects_cycle() {
    let mut vm=Runtime::new();let (a,ac,aa)=create(&mut vm);let (b,bc,ba)=create(&mut vm);
    let identity=vm.assembly(ba).unwrap().identity().unwrap();
    vm.managed_loading.references.insert((ac,identity.clone()),AssemblyBinding::Loaded{requested:identity.clone(),effective:identity.clone(),assembly:ba,redirected:false});
    vm.managed_loading.references.insert((bc,identity.clone()),AssemblyBinding::Loaded{requested:identity.clone(),effective:identity,assembly:aa,redirected:false});
    let wrapper=context_assembly(&mut vm,aa).unwrap();let root=vm.root(wrapper.as_object().unwrap()).unwrap();
    unload(&mut vm,&a,ac).unwrap();unload(&mut vm,&b,bc).unwrap();drain(&mut vm);
    assert!(vm.assembly(aa).is_ok()&&vm.assembly(ba).is_ok());
    drop(root);drain(&mut vm);assert!(vm.assembly(aa).is_err()&&vm.assembly(ba).is_err());
    assert!(vm.managed_loading.references.is_empty());
}
#[test]
fn dev28_private_finalizer_promotes_loader_before_scout_can_release_context() {
    let mut vm=Runtime::new();let (context,id,assembly)=create(&mut vm);
    let ty=vm.find_type(assembly,"Dev28ReclamationPayload.Finalizable").unwrap();
    let object=vm.new_object(&ty).unwrap();
    unload(&mut vm,&context,id).unwrap();
    vm.collect_garbage().unwrap();
    assert!(vm.heap.is_live(object));
    assert_eq!(vm.run_pending_finalizers().unwrap(),1,"only private destructor, not loader scout");
    assert!(vm.heap.is_live(context.as_object().unwrap()));assert!(vm.assembly(assembly).is_ok());
    vm.collect_garbage().unwrap();
    assert_eq!(vm.run_pending_finalizers().unwrap(),1,"loader scout follows destructor phase");
    vm.collect_garbage().unwrap();
    assert!(vm.assembly(assembly).is_err());assert!(!vm.heap.is_live(context.as_object().unwrap()));
}
#[test]
fn dev28_ephemeron_fixed_point_traces_metadata_without_self_rooting_dead_key() {
    let mut vm=Runtime::new();let (context,id,assembly)=create(&mut vm);
    let ty=vm.find_type(assembly,"Dev28ReclamationPayload.Box").unwrap();let value=vm.new_object(&ty).unwrap();
    let table=vm.new_object(&TypeHandle::builtin(28)).unwrap();let key=vm.new_object(&TypeHandle::builtin(28)).unwrap();
    vm.heap.initialize_ephemeron_table(table).unwrap();vm.heap.ephemeron_insert(table,key,Some(value),false).unwrap();
    let table_root=vm.root(table).unwrap();let key_root=vm.root(key).unwrap();
    unload(&mut vm,&context,id).unwrap();drain(&mut vm);assert!(vm.assembly(assembly).is_ok());
    drop(key_root);drain(&mut vm);assert!(vm.assembly(assembly).is_err());
    assert!(vm.heap.ephemeron_enumeration_empty(table_root.object()).unwrap());
}
#[test]
fn dev28_collected_compound_type_identity_cannot_alias_a_reloaded_type() {
    let mut vm=Runtime::new();let (context,id,assembly)=create(&mut vm);
    let ty=vm.find_type(assembly,"Dev28ReclamationPayload.Box").unwrap();
    let array=vm.compound_type(ty.clone(),CompoundTypeKind::Vector).unwrap();
    let reflected=vm.reflection_object(RuntimeToken::Type(array.clone())).unwrap();
    let root=vm.root(reflected).unwrap();
    unload(&mut vm,&context,id).unwrap();drain(&mut vm);assert!(vm.type_name(&array).is_ok());
    drop(root);drain(&mut vm);assert!(vm.type_name(&array).is_err());assert!(!vm.compound_elements.contains_key(&array));
    let (_,_,next)=create(&mut vm);let next_ty=vm.find_type(next,"Dev28ReclamationPayload.Box").unwrap();
    let next_array=vm.compound_type(next_ty,CompoundTypeKind::Vector).unwrap();assert_ne!(next_array,array);
}
#[test]
fn dev28_bound_private_method_owns_metadata_during_pre_frame_host_callback() {
    let mut vm=Runtime::new();let (context,id,assembly)=create(&mut vm);
    vm.bind(MethodKey::new("Dev28ReclamationPayload.Api","StaticRead",&[],true),move |runtime,_| {
        for _ in 0..3 { runtime.collect_garbage()?; runtime.run_pending_finalizers()?; }
        runtime.assembly(assembly)?;
        Ok(Some(Value::I32(91)))
    });
    let method=vm.find_method(assembly,"Dev28ReclamationPayload.Api","StaticRead",0).unwrap();
    unload(&mut vm,&context,id).unwrap();
    assert_eq!(vm.invoke(method,&[]).unwrap(),Some(Value::I32(91)));
    assert!(vm.assembly(assembly).is_ok());drain(&mut vm);assert!(vm.assembly(assembly).is_err());
}
#[test]
fn dev28_failed_initializer_transport_root_becomes_conditional_real_exception_edge() {
    let mut vm=Runtime::new();let (context,id,assembly)=create(&mut vm);
    let ty=vm.find_type(assembly,"Dev28ReclamationPayload.Api").unwrap();
    let fault=vm.find_type(assembly,"Dev28ReclamationPayload.Fault").unwrap();
    let object=vm.heap.allocate(ObjectData::Exception{ty:fault,message:"cached initialization failure".into(),inner:None,stack_trace:vec![]}).unwrap();
    let error=vm.transport_error(Trap::Exception(object));
    vm.type_init.insert(ty.clone(),TypeInit::Failed(Trap::Error(error)));
    assert_eq!(vm.heap.stats().root_registrations,1);
    let wrapper=context_assembly(&mut vm,assembly).unwrap();let held=vm.root(wrapper.as_object().unwrap()).unwrap();
    unload(&mut vm,&context,id).unwrap();vm.collect_garbage().unwrap();
    assert!(matches!(vm.type_init.get(&ty),Some(TypeInit::Failed(Trap::Exception(same))) if *same==object));
    assert!(vm.heap.is_live(object));assert_eq!(vm.heap.stats().root_registrations,1,"only explicit host Assembly root remains");
    drop(held);drain(&mut vm);assert!(vm.assembly(assembly).is_err());assert!(!vm.heap.is_live(object));
    assert_eq!(vm.heap.stats().root_registrations,0);
}
