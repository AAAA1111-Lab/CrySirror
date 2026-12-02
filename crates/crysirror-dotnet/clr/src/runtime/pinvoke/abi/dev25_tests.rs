use super::*;

#[test]
#[cfg(all(
    target_arch = "x86_64",
    target_pointer_width = "64",
    target_os = "linux"
))]
fn dev25_native_frame_offsets_match_fixed_assembly() {
    use std::mem::offset_of;
    assert_eq!(offset_of!(Frame, function), 0);
    assert_eq!(offset_of!(Frame, integer), 8);
    assert_eq!(offset_of!(Frame, float), 56);
    assert_eq!(offset_of!(Frame, stack), 120);
    assert_eq!(offset_of!(Frame, stack_words), 128);
    assert_eq!(offset_of!(Frame, integer_return), 136);
    assert_eq!(offset_of!(Frame, float_return), 152);
}

#[test]
#[cfg(all(
    target_arch = "x86_64",
    target_pointer_width = "64",
    target_os = "linux"
))]
fn dev25_native_stack_limit_rejects_before_ffi_entry() {
    let arguments = (0..64)
        .map(|_| Argument {
            bytes: vec![0; 128],
            align: 16,
            classes: None,
        })
        .collect::<Vec<_>>();
    assert!(matches!(
        Prepared::new(1, &arguments, None),
        Err(Error::ResourceLimit(_))
    ));
}

#[test]
#[cfg(all(
    target_arch = "x86_64",
    target_pointer_width = "64",
    target_os = "linux"
))]
fn dev25_aggregate_register_exhaustion_rolls_back_both_banks() {
    let mut args = (1..=5).map(Argument::word).collect::<Vec<_>>();
    args.push(Argument {
        bytes: [17u64.to_ne_bytes(), 1.5f64.to_ne_bytes()].concat(),
        align: 8,
        classes: Some(vec![Class::Integer, Class::Integer]),
    });
    args.push(Argument::word(7));
    args.push(Argument::scalar(&Value::F64(2.5), NativeKind::F64).unwrap());
    let prepared = Prepared::new(1, &args, None).unwrap();
    assert_eq!(prepared.frame.integer, [1, 2, 3, 4, 5, 7]);
    assert_eq!(prepared.frame.float[0], 2.5f64.to_bits());
    assert_eq!(prepared.stack, [17, 1.5f64.to_bits()]);
}
