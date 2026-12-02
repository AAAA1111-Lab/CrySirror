use super::*;
use crate::resource_limits::HeapResourceLimits;

const IMAGE: &[u8] = include_bytes!("../../../tests/fixtures/SpinPrimitivesFixture.dll");

#[test]
fn metadata_limits_reject_without_publishing_or_charging() {
    let mut runtime = Runtime::new();
    let mut limits = ResourceLimits::default();
    limits.max_metadata_image_bytes = Some(IMAGE.len() - 1);
    runtime.set_resource_limits(limits.clone()).unwrap();
    assert!(matches!(
        runtime.load_assembly(IMAGE),
        Err(Error::ResourceLimit(_))
    ));
    assert_eq!(runtime.resource_usage().unwrap().metadata_bytes, 0);
    assert_eq!(runtime.assemblies().count(), 0);
    limits.max_metadata_image_bytes = Some(IMAGE.len());
    limits.max_metadata_bytes = Some(IMAGE.len());
    limits.max_loaded_assemblies = Some(1);
    runtime.set_resource_limits(limits.clone()).unwrap();
    assert!(runtime.load_assembly(&[0x4d, 0x5a]).is_err());
    assert_eq!(runtime.resource_usage().unwrap().metadata_bytes, 0);
    runtime.load_assembly(IMAGE).unwrap();
    let usage = runtime.resource_usage().unwrap();
    assert_eq!(usage.metadata_bytes, IMAGE.len());
    assert_eq!(usage.loaded_assemblies, 1);
    assert!(matches!(
        runtime.load_assembly(IMAGE),
        Err(Error::ResourceLimit(_))
    ));
    assert_eq!(runtime.resource_usage().unwrap(), usage);
    limits.max_metadata_bytes = Some(IMAGE.len() - 1);
    assert!(matches!(
        runtime.set_resource_limits(limits),
        Err(Error::ResourceLimit(_))
    ));
    assert_eq!(
        runtime.resource_limits().max_metadata_bytes,
        Some(IMAGE.len())
    );
    assert_eq!(runtime.resource_usage().unwrap(), usage);
}

#[test]
fn duplicate_identity_does_not_consume_metadata_budget() {
    let mut runtime = Runtime::new();
    runtime.load_assembly(IMAGE).unwrap();
    let before = runtime.resource_usage().unwrap();
    assert!(matches!(
        runtime.load_assembly(IMAGE),
        Err(Error::TypeLoad(_))
    ));
    assert_eq!(runtime.resource_usage().unwrap(), before);
}

#[test]
fn metadata_file_path_obeys_the_same_limits_before_reading() {
    let mut runtime = Runtime::new();
    let mut limits = ResourceLimits::default();
    limits.max_metadata_image_bytes = Some(1);
    runtime.set_resource_limits(limits.clone()).unwrap();
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/SpinPrimitivesFixture.dll");
    assert!(matches!(
        runtime.load_file(&path),
        Err(Error::ResourceLimit(_))
    ));
    assert_eq!(runtime.assemblies().count(), 0);
    limits.max_metadata_image_bytes = Some(IMAGE.len());
    runtime.set_resource_limits(limits).unwrap();
    runtime.load_file(&path).unwrap();
    assert_eq!(
        runtime.resource_usage().unwrap().metadata_bytes,
        IMAGE.len()
    );
}

#[test]
fn task_and_guest_thread_limits_are_weak_admission_records() {
    for (name, task) in [
        ("System.Threading.Tasks.Task", true),
        ("System.Threading.Thread", false),
    ] {
        let mut runtime = Runtime::new();
        let mut limits = ResourceLimits::default();
        if task {
            limits.max_live_tasks = Some(1);
        } else {
            limits.max_guest_threads = Some(1);
        }
        runtime.set_resource_limits(limits).unwrap();
        let ty = runtime.builtin_type(name);
        let first = runtime.new_object(&ty).unwrap();
        let root = runtime.root(first).unwrap();
        let before = runtime.resource_usage().unwrap();
        assert!(matches!(
            runtime.new_object(&ty),
            Err(Error::ResourceLimit(_))
        ));
        assert_eq!(runtime.resource_usage().unwrap(), before);
        runtime.collect_garbage().unwrap();
        assert!(runtime.heap.is_live(first));
        assert!(matches!(
            runtime.new_object(&ty),
            Err(Error::ResourceLimit(_))
        ));
        drop(root);
        runtime.collect_garbage().unwrap();
        assert!(!runtime.heap.is_live(first));
        let second = runtime.new_object(&ty).unwrap();
        assert_ne!(first, second);
        let usage = runtime.resource_usage().unwrap();
        assert_eq!(
            if task {
                usage.live_tasks
            } else {
                usage.guest_threads
            },
            1
        );
        assert_eq!(
            if task {
                usage.guest_threads
            } else {
                usage.live_tasks
            },
            0
        );
    }
}

#[test]
fn queue_backpressure_rejects_before_roots_or_worker_publication() {
    let mut runtime = Runtime::new();
    let object = runtime.string("queue root").unwrap();
    let mut limits = ResourceLimits::default();
    limits.max_queued_pool_work = Some(0);
    limits.max_guest_threads = Some(0);
    runtime.set_resource_limits(limits).unwrap();
    let before = runtime.resource_usage().unwrap();
    assert!(matches!(
        runtime.queue_thread_pool(&[Value::Object(object)], |_| {
            panic!("rejected queue work must never run")
        }),
        Err(Error::ResourceLimit(_))
    ));
    assert_eq!(runtime.resource_usage().unwrap(), before);
    assert_eq!(runtime.pool_resource_worker_count(), 0);
    runtime.collect_garbage().unwrap();
    assert!(!runtime.heap.is_live(object));
}

#[test]
fn rejected_policy_change_keeps_both_heap_and_domain_policy() {
    let mut runtime = Runtime::new();
    let string = runtime.string("retained").unwrap();
    let root = runtime.root(string).unwrap();
    let task = runtime.builtin_type("System.Threading.Tasks.Task");
    runtime.new_object(&task).unwrap();
    let original = runtime.resource_limits();
    let mut limits = original.clone();
    limits.heap.max_string_code_units = Some(10);
    limits.max_live_tasks = Some(0);
    assert!(runtime.set_resource_limits(limits).is_err());
    assert_eq!(runtime.resource_limits(), original);
    let mut direct = HeapResourceLimits::default();
    direct.max_string_code_units = Some(8);
    runtime.heap.set_resource_limits(direct.clone()).unwrap();
    assert_eq!(runtime.resource_limits().heap, direct);
    let before = runtime.resource_usage().unwrap();
    assert!(matches!(
        runtime.string("123456789"),
        Err(Error::ResourceLimit(_))
    ));
    assert_eq!(runtime.resource_usage().unwrap(), before);
    assert_eq!(runtime.get_string(root.object()).unwrap(), "retained");
}
