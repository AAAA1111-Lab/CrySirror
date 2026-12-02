use super::*;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

include!("../../../tests/fixtures/dev23_app_context_embedding_cases.rs");
const FIRST: &[u8] =
    include_bytes!("../../../tests/fixtures/Dev23AppContextHostDefaultReleaseFixture.dll");
const SECOND: &[u8] =
    include_bytes!("../../../tests/fixtures/Dev23AppContextHostCustomTfmReleaseFixture.dll");
const ABSENT: &[u8] =
    include_bytes!("../../../tests/fixtures/Dev23AppContextHostNoTfmReleaseFixture.dll");
static NEXT: AtomicU64 = AtomicU64::new(0);

struct Stage {
    root: PathBuf,
    first: PathBuf,
    second: PathBuf,
    absent: PathBuf,
}
impl Stage {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "unity-clr-dev23-host-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir(&root).unwrap();
        let mut paths = Vec::new();
        for (role, bytes) in [("first", FIRST), ("second", SECOND), ("absent", ABSENT)] {
            let parent = root.join(role);
            std::fs::create_dir(&parent).unwrap();
            let path = parent.join("entry.dll");
            std::fs::write(&path, bytes).unwrap();
            paths.push(std::fs::canonicalize(path).unwrap());
        }
        Self {
            root,
            first: paths[0].clone(),
            second: paths[1].clone(),
            absent: paths[2].clone(),
        }
    }
    fn normalized(&self, value: &str) -> String {
        let mut result = value.to_owned();
        for (role, path) in [
            ("FIRST", &self.first),
            ("SECOND", &self.second),
            ("ABSENT", &self.absent),
        ] {
            result = result.replace(path.to_str().unwrap(), &format!("<{role}_LOCATION>"));
            let directory = format!(
                "{}{}",
                path.parent().unwrap().display(),
                std::path::MAIN_SEPARATOR
            );
            result = result.replace(&directory, &format!("<{role}_DIRECTORY>"));
        }
        result
    }
}
impl Drop for Stage {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}
fn flag(value: bool) -> &'static str {
    if value {
        "True"
    } else {
        "False"
    }
}
fn text(vm: &Runtime, value: Value) -> String {
    match value {
        Value::Null => "<null>".into(),
        Value::Object(object) => match vm.heap.get(object).unwrap() {
            ObjectData::String(_) => vm.get_string(object).unwrap(),
            ObjectData::Boxed {
                value: Value::I32(number),
                ..
            } => number.to_string(),
            other => panic!("unexpected host data: {other:?}"),
        },
        other => panic!("unexpected host value: {other:?}"),
    }
}
fn base(vm: &mut Runtime) -> Value {
    base_directory(vm).unwrap()
}
fn choose(vm: &mut Runtime, path: &Path) -> usize {
    let id = vm.load_file(path).unwrap();
    vm.set_entry_assembly(Some(id)).unwrap();
    id
}
fn snapshot(vm: &mut Runtime, extra: &str) -> String {
    let entry = vm.entry_assembly();
    let framework = target_framework_name(vm).unwrap();
    let framework = text(vm, framework);
    let directory = base(vm);
    let directory = text(vm, directory);
    let location = entry
        .map(|id| assembly_location_value(vm, id).unwrap())
        .unwrap_or(Value::Null);
    let location = text(vm, location);
    let data = get_data(vm, &BASE_DIRECTORY_DATA.encode_utf16().collect::<Vec<_>>()).unwrap();
    format!(
        "{}|{}|{}|{}|{}|{}",
        flag(entry.is_some()),
        framework,
        directory,
        location,
        text(vm, data),
        extra
    )
}
fn observe(case: &str, stage: &Stage, stress: bool) -> String {
    let mut vm = Runtime::with_config(RuntimeConfig {
        gc_stress: stress,
        ..RuntimeConfig::default()
    });
    vm.set_app_context_base_directory(None).unwrap();
    let extra = match case {
        "NoEntryFresh" => {
            vm.set_entry_assembly(None).unwrap();
            let actual = base(&mut vm);
            flag(actual == host_text(&mut vm, "").unwrap()).to_owned()
        }
        "NoEntryCachesEmptyThenFile" => {
            vm.set_entry_assembly(None).unwrap();
            let old = base(&mut vm);
            choose(&mut vm, &stage.first);
            vm.collect_garbage().unwrap();
            flag(old == base(&mut vm)).to_owned()
        }
        "FileChangesBeforeFallback" => {
            choose(&mut vm, &stage.first);
            vm.set_app_context_base_directory(Some("chosen")).unwrap();
            let old = base(&mut vm);
            let old = text(&vm, old);
            choose(&mut vm, &stage.second);
            vm.set_app_context_base_directory(None).unwrap();
            old
        }
        "FileChangesAfterFallback" => {
            choose(&mut vm, &stage.first);
            let old = base(&mut vm);
            choose(&mut vm, &stage.second);
            vm.collect_garbage().unwrap();
            flag(old == base(&mut vm)).to_owned()
        }
        "OverrideWinsAfterEntryChange" => {
            choose(&mut vm, &stage.first);
            let old = base(&mut vm);
            choose(&mut vm, &stage.second);
            vm.set_app_context_base_directory(Some("chosen")).unwrap();
            let chosen = base(&mut vm);
            let chosen = text(&vm, chosen);
            vm.set_app_context_base_directory(None).unwrap();
            format!("{chosen}:{}", flag(old == base(&mut vm)))
        }
        "BytesEntry" => {
            let id = vm.load_assembly(FIRST).unwrap();
            vm.set_entry_assembly(Some(id)).unwrap();
            let actual = base(&mut vm);
            flag(actual == host_text(&mut vm, "").unwrap()).to_owned()
        }
        "NoTfmEntry" => {
            choose(&mut vm, &stage.absent);
            "ok".into()
        }
        "HostStringNoEntry" => {
            vm.set_entry_assembly(None).unwrap();
            vm.set_app_context_base_directory(Some("host-root"))
                .unwrap();
            "ok".into()
        }
        "HostWrongTypeNoEntry" => {
            vm.set_entry_assembly(None).unwrap();
            let name = Value::Object(vm.string(BASE_DIRECTORY_DATA).unwrap());
            let value = vm
                .box_for_type(Value::I32(23), &TypeHandle::builtin(8))
                .unwrap();
            store(
                &mut vm,
                DATA,
                name,
                &BASE_DIRECTORY_DATA.encode_utf16().collect::<Vec<_>>(),
                value,
            )
            .unwrap();
            let actual = base(&mut vm);
            flag(actual == host_text(&mut vm, "").unwrap()).to_owned()
        }
        "NoEntryAfterOverride" => {
            choose(&mut vm, &stage.first);
            vm.set_app_context_base_directory(Some("chosen")).unwrap();
            let old = base(&mut vm);
            let old = text(&vm, old);
            vm.set_entry_assembly(None).unwrap();
            vm.set_app_context_base_directory(None).unwrap();
            old
        }
        "EntryObjectGcIdentity" => {
            let id = choose(&mut vm, &stage.first);
            let object = vm.resource_assembly_object(id).unwrap();
            vm.collect_garbage().unwrap();
            format!(
                "{}:{}",
                flag(vm.heap.is_live(object.as_object().unwrap())),
                flag(object == vm.resource_assembly_object(id).unwrap())
            )
        }
        other => panic!("unknown independent host scenario: {other}"),
    };
    stage.normalized(&snapshot(&mut vm, &extra))
}

#[test]
fn explicit_embedding_hosts_match_independent_coreclr_entry_and_cache_observations() {
    let stage = Stage::new();
    for stress in [false, true] {
        for &(name, expected) in DEV23_EMBEDDING_CASES {
            assert_eq!(
                observe(name, &stage, stress),
                expected,
                "case={name} stress={stress}"
            );
        }
    }
}

#[test]
fn application_identity_and_base_cache_are_domain_owned_and_invalid_selection_is_atomic() {
    let stage = Stage::new();
    let mut first = Runtime::new();
    let mut second = Runtime::new();
    assert_eq!(first.entry_assembly(), None);
    let first_id = first.load_file(&stage.first).unwrap();
    let second_id = second.load_file(&stage.second).unwrap();
    assert_eq!(
        first.entry_assembly(),
        None,
        "loading an assembly does not create an entry"
    );
    first.configure_managed_application(first_id).unwrap();
    second.configure_managed_application(second_id).unwrap();
    let first_base = base(&mut first);
    let second_base = base(&mut second);
    assert_eq!(
        text(&first, first_base.clone()),
        format!(
            "{}{}",
            stage.first.parent().unwrap().display(),
            std::path::MAIN_SEPARATOR
        )
    );
    assert_eq!(
        text(&second, second_base.clone()),
        format!(
            "{}{}",
            stage.second.parent().unwrap().display(),
            std::path::MAIN_SEPARATOR
        )
    );
    first.set_app_context_base_directory(None).unwrap();
    let first_fallback = base(&mut first);
    first.set_entry_assembly(None).unwrap();
    first.collect_garbage().unwrap();
    second.collect_garbage().unwrap();
    assert_eq!(base(&mut first), first_fallback);
    assert_eq!(base(&mut second), second_base);
    assert_eq!(target_framework_name(&mut first).unwrap(), Value::Null);
    let target = target_framework_name(&mut second).unwrap();
    assert_eq!(
        text(&second, target),
        "Example.Runtime, Version = v3.5, Profile = Portable"
    );
    assert!(second.set_entry_assembly(Some(usize::MAX)).is_err());
    assert_eq!(second.entry_assembly(), Some(second_id));
}

#[test]
fn execution_accepts_raw_attribute_strings_without_relaxing_the_strict_metadata_api() {
    for bytes in [
        include_bytes!("../../../tests/fixtures/Dev23AppContextHostRawTfmReleaseFixture.dll")
            .as_slice(),
        include_bytes!("../../../tests/fixtures/Dev23AppContextHostEmptyTfmReleaseFixture.dll")
            .as_slice(),
        include_bytes!("../../../tests/fixtures/Dev23AppContextHostUnicodeTfmReleaseFixture.dll")
            .as_slice(),
        include_bytes!("../../../tests/fixtures/Dev23AppContextHostFakeIntTfmReleaseFixture.dll")
            .as_slice(),
        include_bytes!("../../../tests/fixtures/Dev23AppContextHostFakeZeroTfmReleaseFixture.dll")
            .as_slice(),
    ] {
        assert!(
            Assembly::parse(bytes).is_err(),
            "public analysis API must keep its strict contract"
        );
        assert!(Assembly::parse_for_execution(bytes).is_ok());
        let mut vm = Runtime::new();
        let id = vm.load_assembly(bytes).unwrap();
        assert!(vm.assembly_location(id).unwrap().is_none());
        vm.set_entry_assembly(Some(id)).unwrap();
        target_framework_name(&mut vm).unwrap();
    }
}

#[test]
fn malformed_property_signatures_do_not_initialize_host_data_or_fallback() {
    let mut vm = Runtime::new();
    let e = ExternalMethod {
        owner: vm.builtin_type(OWNER),
        name: "get_BaseDirectory".into(),
        signature: MethodSig {
            has_this: false,
            explicit_this: false,
            calling_convention: 0,
            generic_arity: 0,
            params: Vec::new(),
            return_type: TypeSig::Object,
            sentinel: None,
        },
        assembly: usize::MAX,
        method_args: Vec::new(),
        method_token: None,
    };
    let heap = vm.heap.stats();
    let statics = vm.statics.clone();
    assert!(matches!(
        call(&mut vm, &e, &[]).unwrap(),
        Err(Trap::Error(Error::Unsupported(_)))
    ));
    assert_eq!(vm.statics, statics);
    assert_eq!(vm.heap.stats(), heap);
    assert_eq!(vm.entry_assembly(), None);
}
