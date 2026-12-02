use super::*;

fn fixed(number:usize)->Zone{Zone::fixed(format!("zone-{number}"),60,None,false)}

#[test]
fn descriptors_follow_managed_lifetime_and_release_at_collection(){
    let mut vm=Runtime::new();
    let live=vm.timezone_new(fixed(1)).unwrap();let root=vm.heap.root(live.as_object().unwrap()).unwrap();
    let dead=vm.timezone_new(fixed(2)).unwrap();
    assert_eq!(vm.time_zone_state.objects.len(),2);
    vm.collect_garbage().unwrap();
    assert_eq!(vm.time_zone_state.objects.len(),1);
    assert!(vm.timezone_data(&live).is_ok());assert!(vm.timezone_data(&dead).is_err());
    drop(root);vm.collect_garbage().unwrap();assert!(vm.time_zone_state.objects.is_empty());
}

#[test]
fn descriptor_admission_is_atomic_and_recovers_after_roots_drop(){
    let mut vm=Runtime::new();let mut roots=Vec::new();
    for i in 0..MAX_DESCRIPTORS{let value=vm.timezone_new(fixed(i)).unwrap();roots.push(vm.heap.root(value.as_object().unwrap()).unwrap());}
    let count=vm.time_zone_state.objects.len();
    assert!(matches!(vm.timezone_new(fixed(MAX_DESCRIPTORS)),Err(Error::ResourceLimit(_))));
    assert_eq!(vm.time_zone_state.objects.len(),count);
    drop(roots);vm.collect_garbage().unwrap();assert!(vm.time_zone_state.objects.is_empty());
    let value=vm.timezone_new(fixed(0)).unwrap();assert_eq!(vm.timezone_data(&value).unwrap().table.base(),60);
}

#[test]
fn timezone_work_budget_does_not_publish_partial_receivers(){
    let mut vm=Runtime::with_config(RuntimeConfig{max_steps:Some(0),..RuntimeConfig::default()});
    assert!(matches!(vm.timezone_new(fixed(0)),Err(Error::ResourceLimit(_))));
    assert!(vm.time_zone_state.objects.is_empty());
}

#[test]
fn canonical_utc_is_rooted_and_cannot_alias_custom_utc(){
    let mut vm=Runtime::with_config(RuntimeConfig{gc_stress:true,..RuntimeConfig::default()});
    let utc=vm.timezone_cache(false).unwrap();vm.collect_garbage().unwrap();
    assert_eq!(utc,vm.timezone_cache(false).unwrap());
    let custom=vm.timezone_new(Zone::fixed("UTC".into(),0,None,false)).unwrap();
    assert_eq!(vm.timezone_kind(&utc).unwrap(),1);assert_eq!(vm.timezone_kind(&custom).unwrap(),0);
}

#[test]
fn path_ids_do_not_escape_the_host_database(){
    for id in ["", "/etc/passwd", "../etc/passwd", "Asia/../../etc/passwd", "Asia//Tokyo", "Asia/./Tokyo", "Asia\\Tokyo", "Asia/Tokyo\0"]{assert!(!valid_id(id),"{id:?}");}
    assert!(valid_id("America/Argentina/Buenos_Aires"));assert!(valid_id("Etc/GMT+7"));
}
