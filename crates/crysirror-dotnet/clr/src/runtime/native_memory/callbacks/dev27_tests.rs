use super::*;

#[test]
fn callback_lease_has_bounds_and_expires_without_freeing_native_storage() {
    let mut vm = Runtime::new();
    let mut bytes = [1_u8, 2, 3, 4];
    let address = bytes.as_mut_ptr() as usize;
    assert!(vm.native_memory_read(address, 1).is_err());
    let lease = vm.begin_native_callback_lease().unwrap();
    unsafe {
        vm.borrow_native_callback_region(&lease, address, bytes.len())
            .unwrap();
    }
    assert_eq!(vm.native_memory_read(address, 4).unwrap(), [1, 2, 3, 4]);
    assert!(vm.native_memory_read(address + 3, 2).is_err());
    assert!(vm.native_memory_read(address + 5, 1).is_err());
    assert!(vm.native_memory_read(usize::MAX, 1).is_err());
    assert!(vm.native_memory_read(address - 1, 1).is_err());
    vm.native_memory_write(address + 1, &[7, 8]).unwrap();
    assert_eq!(bytes, [1, 7, 8, 4]);
    vm.end_native_callback_lease(lease);
    assert!(vm.native_memory_read(address, 1).is_err());
    assert!(vm.native_memory_write(address, &[0]).is_err());
    assert_eq!(bytes, [1, 7, 8, 4]);
    assert!(vm.native_memory.callback_regions.is_empty());
    assert_eq!(vm.resource_usage().unwrap().native_buffer_bytes, 0);
}

#[test]
fn owned_range_for_engine_bindings_excludes_live_callback_lease() {
    let mut vm = Runtime::new();
    let mut bytes = [1_u8, 2, 3, 4];
    let address = bytes.as_mut_ptr() as usize;
    let lease = vm.begin_native_callback_lease().unwrap();
    unsafe {
        vm.borrow_native_callback_region(&lease, address, bytes.len()).unwrap();
    }
    assert!(vm.check_guest_range(address, 4).is_ok());
    assert!(vm.check_owned_guest_range(address, 4).is_err());
    let guest = vm.allocate_domain_storage(8, 4).unwrap();
    assert!(vm.check_owned_guest_range(guest + 4, 4).is_ok());
    assert!(vm.check_owned_guest_range(guest + 4, 5).is_err());
    vm.release_domain_storage(guest).unwrap();
    assert!(vm.check_owned_guest_range(guest, 8).is_err());
    vm.end_native_callback_lease(lease);
}

#[test]
fn deferred_native_borrow_rejects_reused_allocation_identity() {
    let mut vm = Runtime::new();
    let data = vm.allocate_domain_storage(8, 8).unwrap();
    vm.write_native(data, &[1, 2, 3, 4, 5, 6, 7, 8]).unwrap();
    let old = vm.borrow_native_buffer(data + 2, 4).unwrap();
    assert_eq!(vm.read_native_buffer_borrow(old).unwrap(), [3, 4, 5, 6]);
    let foreign = Runtime::new();
    assert!(foreign.read_native_buffer_borrow(old).is_err());

    // Model exact-address reuse deterministically (without relying on the OS
    // malloc reuse schedule) by substituting a different generation.
    vm.native_memory.allocations.get_mut(&data).unwrap().generation += 1;
    assert!(vm.check_owned_guest_range(data + 2, 4).is_ok());
    assert!(vm.read_native_buffer_borrow(old).is_err());
    let fresh = vm.borrow_native_buffer(data + 2, 4).unwrap();
    assert_eq!(vm.read_native_buffer_borrow(fresh).unwrap(), [3, 4, 5, 6]);
    vm.release_domain_storage(data).unwrap();
    assert!(vm.read_native_buffer_borrow(fresh).is_err());
    let mut host = [0u8; 4];
    let addr = host.as_mut_ptr() as usize;
    let lease = vm.begin_native_callback_lease().unwrap();
    unsafe { vm.borrow_native_callback_region(&lease, addr, host.len()).unwrap(); }
    assert!(vm.check_guest_range(addr, 4).is_ok());
    assert!(vm.borrow_native_buffer(addr, 4).is_err());
    vm.end_native_callback_lease(lease);
}

#[test]
fn callback_lease_retirement_is_per_invocation_even_out_of_order() {
    let mut vm = Runtime::new();
    let mut bytes = [1_u8, 2, 3, 4];
    let address = bytes.as_mut_ptr() as usize;
    let first = vm.begin_native_callback_lease().unwrap();
    unsafe {
        vm.borrow_native_callback_region(&first, address, 4)
            .unwrap();
    }
    let second = vm.begin_native_callback_lease().unwrap();
    unsafe {
        vm.borrow_native_callback_region(&second, address + 1, 2)
            .unwrap();
    }
    vm.native_memory_write(address + 1, &[5, 6]).unwrap();
    assert_eq!(vm.native_memory_read(address, 4).unwrap(), [1, 5, 6, 4]);
    vm.end_native_callback_lease(first);
    assert!(vm.native_memory_read(address, 4).is_err());
    assert_eq!(vm.native_memory_read(address + 1, 2).unwrap(), [5, 6]);
    vm.end_native_callback_lease(second);
    assert!(vm.native_memory_read(address + 1, 2).is_err());
    assert!(vm.native_memory.callback_regions.is_empty());
}

#[test]
fn callback_lease_rejects_other_managed_context_and_domain() {
    let mut vm = Runtime::new();
    let mut foreign = Runtime::new();
    let mut bytes = [1_u8, 2, 3, 4];
    let address = bytes.as_mut_ptr() as usize;
    let lease = vm.begin_native_callback_lease().unwrap();
    unsafe {
        vm.borrow_native_callback_region(&lease, address, 4)
            .unwrap();
    }
    assert!(foreign.native_memory_read(address, 4).is_err());
    assert!(unsafe { foreign.borrow_native_callback_region(&lease, address, 4) }.is_err());
    let owner = vm.thread_id;
    vm.thread_id += 1;
    assert!(vm.native_memory_read(address, 4).is_err());
    assert!(vm.native_memory_write(address, &[0]).is_err());
    assert!(unsafe { vm.borrow_native_callback_region(&lease, address, 4) }.is_err());
    vm.thread_id = owner;
    assert_eq!(vm.native_memory_read(address, 4).unwrap(), bytes);
    vm.end_native_callback_lease(lease);
}

#[test]
fn callback_lease_rejects_null_overflow_and_limits_before_publication() {
    let mut vm = Runtime::new();
    let mut bytes = [0_u8; 8];
    let address = bytes.as_mut_ptr() as usize;
    let lease = vm.begin_native_callback_lease().unwrap();
    assert!(
        matches!(unsafe { vm.borrow_native_callback_region(&lease, 0, 4) }, Err(Error::Managed { ref type_name, .. }) if type_name == "System.NullReferenceException")
    );
    assert!(unsafe { vm.borrow_native_callback_region(&lease, usize::MAX - 2, 4) }.is_err());
    let mut limits = vm.resource_limits();
    limits.max_native_allocation_bytes = Some(3);
    vm.set_resource_limits(limits.clone()).unwrap();
    assert!(matches!(
        unsafe { vm.borrow_native_callback_region(&lease, address, 4) },
        Err(Error::ResourceLimit(_))
    ));
    assert!(vm.native_memory.callback_regions.is_empty());
    limits.max_native_allocation_bytes = Some(8);
    vm.set_resource_limits(limits.clone()).unwrap();
    unsafe {
        vm.borrow_native_callback_region(&lease, address, 8)
            .unwrap();
    }
    limits.max_native_allocation_bytes = Some(4);
    assert!(matches!(
        vm.set_resource_limits(limits.clone()),
        Err(Error::ResourceLimit(_))
    ));
    vm.end_native_callback_lease(lease);
    vm.set_resource_limits(limits.clone()).unwrap();
}

#[test]
fn callback_lease_preserves_native_scalar_and_interior_aliases() {
    let mut vm = Runtime::new();
    let mut native = [7_i32, 8_i32];
    let address = native.as_mut_ptr() as usize;
    let lease = vm.begin_native_callback_lease().unwrap();
    unsafe {
        vm.borrow_native_callback_region(&lease, address, 8)
            .unwrap();
    }
    let byref = ManagedByRef::Native {
        address: address + 4,
        element: TypeHandle::builtin(8),
        read_only: false,
    };
    vm.memory_view_layout(&TypeHandle::builtin(8)).unwrap();
    assert_eq!(vm.read_byref(&byref).unwrap(), Value::I32(8));
    vm.write_byref(&byref, Value::I32(19)).unwrap();
    assert_eq!(native, [7, 19]);
    native[1] = 23;
    assert_eq!(vm.read_byref(&byref).unwrap(), Value::I32(23));
    vm.end_native_callback_lease(lease);
    assert!(vm.read_byref(&byref).is_err());
    assert!(vm.write_byref(&byref, Value::I32(99)).is_err());
    assert_eq!(native, [7, 23]);
}
