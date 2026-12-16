use unity_clr::Runtime;

#[test]
fn checks_owned_domain_only_and_rejects_expired_borrow_even_after_reuse() {
    let mut vm = Runtime::new();
    let owner = vm.allocate_domain_storage(64, 16).unwrap();
    let p = owner + 8;
    vm.write_native(p, &[1, 3, 5, 7]).unwrap();
    let key = vm.borrow_native_buffer(p, 4).unwrap();
    assert_eq!(vm.read_native_buffer_borrow(key).unwrap(), [1, 3, 5, 7]);
    assert!(vm.check_owned_guest_range(owner + 48, 17).is_err());
    let mut foreign = [0u8; 4];
    assert!(
        vm.check_owned_guest_range(foreign.as_mut_ptr() as usize, 4)
            .is_err()
    );
    assert!(
        vm.borrow_native_buffer(foreign.as_mut_ptr() as usize, 4)
            .is_err()
    );
    let other = Runtime::new();
    assert!(other.read_native_buffer_borrow(key).is_err());
    vm.release_domain_storage(owner).unwrap();
    assert!(vm.read_native_buffer_borrow(key).is_err());
    let mut other_allocations = Vec::new();
    let mut same = None;
    for _ in 0..4096 {
        let address = vm.allocate_domain_storage(64, 16).unwrap();
        if address == owner {
            same = Some(address);
            break;
        }
        other_allocations.push(address);
    }
    if let Some(same) = same {
        assert!(vm.check_owned_guest_range(same + 8, 4).is_ok());
        vm.write_native(same + 8, &[2, 4, 6, 8]).unwrap();
        assert!(vm.read_native_buffer_borrow(key).is_err());
        let replaced = vm.borrow_native_buffer(same + 8, 4).unwrap();
        assert_eq!(
            vm.read_native_buffer_borrow(replaced).unwrap(),
            [2, 4, 6, 8]
        );
        vm.release_domain_storage(same).unwrap();
        eprintln!("different allocation at identical numeric address verified");
    }
    for address in other_allocations {
        vm.release_domain_storage(address).unwrap();
    }
}
