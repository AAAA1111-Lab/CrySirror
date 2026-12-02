use super::*;
fn hex(s: &str) -> Vec<u8> {
    assert_eq!(s.len() % 2, 0);
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
        .collect()
}
fn corpus() -> Vec<Vec<&'static str>> {
    include_str!("../../../tests/fixtures/dev30_rsa_vectors.tsv")
        .lines()
        .map(|line| line.split('\t').collect())
        .collect()
}
fn key(rows: &[Vec<&str>], bits: &str, w: &mut math::Work) -> math::Key {
    let row = rows.iter().find(|r| r[0] == "KEY" && r[1] == bits).unwrap();
    let mut p = Parameters::empty();
    for i in 0..8 {
        p.0[i] = Some(Secret(hex(row[i + 2])));
    }
    to_key(&p, w).unwrap()
}
fn alg(name: &str) -> digest::Algorithm {
    digest::Algorithm::from_name(name).unwrap()
}
fn entropy(out: &mut [u8]) -> math::Result<()> {
    random::fill_os(out).map_err(|_| math::Failure::Entropy)
}
#[test]
fn rsa_montgomery_matches_92_independent_integer_pow_vectors() {
    let rows = corpus();
    let mut count = 0;
    for row in rows.iter().filter(|r| r[0] == "RAW") {
        let mut w = math::Work::new(None);
        let n = math::Nat::from_be(&hex(row[1]), &mut w).unwrap();
        let e = math::Nat::from_be(&hex(row[2]), &mut w).unwrap();
        let a = math::Nat::from_be(&hex(row[3]), &mut w).unwrap();
        let engine = math::Montgomery::new(&n, &mut w).unwrap();
        let out = engine.pow(&a, &e, false, &mut w).unwrap();
        let expected = hex(row[4]);
        assert_eq!(
            out.to_be(expected.len(), &mut w).unwrap(),
            expected,
            "modulus {} bits",
            n.bits()
        );
        if n.bits() <= 513 {
            let out = engine.pow(&a, &e, true, &mut w).unwrap();
            assert_eq!(out.to_be(expected.len(), &mut w).unwrap(), expected);
        }
        count += 1;
    }
    assert_eq!(count, 92);
}
#[test]
fn rsa_pkcs_oaep_pss_match_independent_openssl_ciphertexts_and_signatures() {
    let rows = corpus();
    let mut encrypted = 0;
    let mut signed = 0;
    for row in &rows {
        if row[0] != "ENC" && row[0] != "SIG" {
            continue;
        }
        let mut w = math::Work::new(None);
        let key = key(&rows, row[1], &mut w);
        let k = key.n.bits().div_ceil(8);
        if row[0] == "ENC" {
            let pad = if row[2] == "Pkcs1" {
                padding::Encryption::Pkcs1
            } else {
                padding::Encryption::Oaep(alg(row[2]))
            };
            let c = math::Nat::from_be(&hex(row[4]), &mut w).unwrap();
            let block = key
                .private(&c, &mut w, &mut entropy)
                .unwrap()
                .to_be(k, &mut w)
                .unwrap();
            assert_eq!(
                padding::decrypt(pad, Secret(block), &mut w).unwrap().0,
                hex(row[3])
            );
            let encoded = padding::encrypt(pad, &hex(row[3]), k, &mut w, &mut entropy).unwrap();
            let input = math::Nat::from_be(&encoded.0, &mut w).unwrap();
            let cipher = key.public(&input, &mut w).unwrap();
            let recovered = key
                .private(&cipher, &mut w, &mut entropy)
                .unwrap()
                .to_be(k, &mut w)
                .unwrap();
            assert_eq!(
                padding::decrypt(pad, Secret(recovered), &mut w).unwrap().0,
                hex(row[3])
            );
            encrypted += 1;
        } else {
            let pad = if row[2] == "Pkcs1" {
                padding::Signature::Pkcs1
            } else {
                padding::Signature::Pss
            };
            let algorithm = alg(row[3]);
            let hash = padding::hash(algorithm, &hex(row[4]), &mut w).unwrap();
            assert_eq!(hash.0, hex(row[5]));
            let signature = math::Nat::from_be(&hex(row[6]), &mut w).unwrap();
            let encoded = key
                .public(&signature, &mut w)
                .unwrap()
                .to_be(k, &mut w)
                .unwrap();
            assert!(
                padding::verify(pad, algorithm, &hash.0, &encoded, key.n.bits(), &mut w).unwrap()
            );
            let encoded =
                padding::sign(pad, algorithm, &hash.0, key.n.bits(), &mut w, &mut entropy).unwrap();
            let input = math::Nat::from_be(&encoded.0, &mut w).unwrap();
            let signature = key.private(&input, &mut w, &mut entropy).unwrap();
            if pad == padding::Signature::Pkcs1 {
                assert_eq!(signature.to_be(k, &mut w).unwrap(), hex(row[6]));
            }
            let decoded = key
                .public(&signature, &mut w)
                .unwrap()
                .to_be(k, &mut w)
                .unwrap();
            assert!(
                padding::verify(pad, algorithm, &hash.0, &decoded, key.n.bits(), &mut w).unwrap()
            );
            signed += 1;
        }
    }
    assert_eq!((encrypted, signed), (27, 17));
}
#[test]
fn rsa_der_matches_eight_independent_public_and_private_encodings() {
    let rows = corpus();
    let mut count = 0;
    for row in rows.iter().filter(|r| r[0] == "DER") {
        let format = match row[2] {
            "Public" => der::Format::Public,
            "Private" => der::Format::Private,
            "Spki" => der::Format::Spki,
            "Pkcs8" => der::Format::Pkcs8,
            _ => panic!(),
        };
        let mut w = math::Work::new(None);
        let key = key(&rows, row[1], &mut w);
        let private = matches!(format, der::Format::Private | der::Format::Pkcs8);
        let params = from_key(&key, private, &mut w).unwrap();
        let expected = hex(row[3]);
        assert_eq!(der::encode(&params, format, &mut w).unwrap().0, expected);
        let mut trailing = expected.clone();
        trailing.extend_from_slice(&[9, 8, 7]);
        let (imported, n) = der::decode(&trailing, format, &mut w).unwrap();
        assert_eq!(n, expected.len());
        let decoded = to_key(&imported, &mut w).unwrap();
        assert_eq!(decoded.n.compare(&key.n), std::cmp::Ordering::Equal);
        assert_eq!(decoded.d.is_some(), private);
        count += 1;
    }
    assert_eq!(count, 8);
    // Only the first encoded object is copied, independent of trailing input.
    assert_eq!(
        der::object_length(&[0x30, 0x03, 1, 2, 3], usize::MAX).unwrap(),
        5
    );
    for header in [
        &[0x30, 0x80][..],
        &[0x30, 0x81, 0x03],
        &[0x30, 0x82, 0x80, 0x01],
    ] {
        assert!(matches!(
            der::object_length(header, usize::MAX),
            Err(math::Failure::Invalid)
        ));
    }
}
#[test]
fn rsa_generated_key_is_consistent_and_arithmetic_budget_interrupts() {
    let mut w = math::Work::new(None);
    let key = math::generate(512, &mut w, &mut entropy).unwrap();
    assert_eq!(key.n.bits(), 512);
    key.validate(&mut w).unwrap();
    let msg = math::Nat::small(42);
    let c = key.public(&msg, &mut w).unwrap();
    assert_eq!(
        key.private(&c, &mut w, &mut entropy).unwrap().compare(&msg),
        std::cmp::Ordering::Equal
    );
    let mut w = math::Work::new(Some(12));
    assert!(matches!(
        key.private(&c, &mut w, &mut entropy),
        Err(math::Failure::Budget)
    ));
}

fn method(vm: &mut Runtime, name: &str) -> ExternalMethod {
    ExternalMethod {
        owner: vm.builtin_type(RSA),
        name: name.into(),
        assembly: usize::MAX,
        method_token: None,
        method_args: vec![],
        signature: MethodSig {
            has_this: true,
            explicit_this: false,
            calling_convention: 0,
            generic_arity: 0,
            sentinel: None,
            params: vec![],
            return_type: TypeSig::Void,
        },
    }
}
fn managed_key(vm: &mut Runtime) -> Value {
    let r = new(
        vm,
        WRAPPER,
        &[(K_BITS, Value::I32(1024)), (K_CLOSED, Value::I32(0))],
    )
    .unwrap();
    let mut w = math::Work::new(None);
    let key = key(&corpus(), "1024", &mut w);
    publish(vm, &r, &key).unwrap();
    r
}
fn as_span(vm: &mut Runtime, value: Value, writable: bool) -> Value {
    let mut ty = vm.builtin_type(if writable {
        "System.Span`1"
    } else {
        "System.ReadOnlySpan`1"
    });
    ty.generic_args.push(TypeHandle::builtin(5));
    vm.span_from_array(&ty, value, 0, None).unwrap()
}
fn key_snapshot(vm: &Runtime, r: &Value) -> Vec<Vec<u8>> {
    (0..8)
        .map(|i| vm.io_bytes(&get(vm, r, K_FIRST + i).unwrap()).unwrap())
        .collect()
}

#[test]
fn rsa_work_refusal_keeps_outputs_out_count_and_imported_key_atomic() {
    for name in ["TryEncrypt", "TryDecrypt", "TrySignData", "TrySignHash"] {
        let mut vm = Runtime::new();
        let r = managed_key(&mut vm);
        let before = key_snapshot(&vm, &r);
        let input = bytes(
            &mut vm,
            &vec![
                7;
                if name == "TryDecrypt" {
                    128
                } else if name == "TrySignHash" {
                    32
                } else {
                    29
                }
            ],
        )
        .unwrap();
        let input = as_span(&mut vm, input, false);
        let output = bytes(&mut vm, &[0x55; 128]).unwrap();
        let dest = as_span(&mut vm, output.clone(), true);
        let output_count = vm
            .make_array(TypeHandle::builtin(8), vec![Value::I32(77)])
            .unwrap();
        let byref = Value::ByRef(ManagedByRef::ArrayElement {
            array: output_count,
            index: 0,
        });
        let signing = name.starts_with("TrySign");
        let pad = new(
            &mut vm,
            if signing { SIG_PADDING } else { ENC_PADDING },
            &[(if signing { S_MODE } else { E_MODE }, Value::I32(0))],
        )
        .unwrap();
        let hash = algorithm_value(&mut vm, "SHA256").unwrap();
        let (args, p) = if signing {
            (
                vec![r.clone(), input, dest, hash, pad, byref],
                [READ_SPAN, SPAN, ALGORITHM_NAME, SIG_PADDING, OUT_INT]
                    .iter()
                    .map(|s| s.to_string())
                    .collect::<Vec<_>>(),
            )
        } else {
            (
                vec![r.clone(), input, dest, pad, byref],
                [READ_SPAN, SPAN, ENC_PADDING, OUT_INT]
                    .iter()
                    .map(|s| s.to_string())
                    .collect(),
            )
        };
        let e = method(&mut vm, name);
        vm.config.max_steps = Some(vm.steps + 50_000);
        let usage = vm.heap.resource_usage().unwrap();
        let result = call(&mut vm, &e, &args, &p, BOOL, RSA);
        assert!(
            matches!(result, Err(Trap::Error(Error::ResourceLimit(_)))),
            "{name}: {result:?}"
        );
        assert_eq!(vm.io_bytes(&output).unwrap(), [0x55; 128]);
        assert_eq!(
            vm.read_byref(&ManagedByRef::ArrayElement {
                array: output_count,
                index: 0
            })
            .unwrap(),
            Value::I32(77)
        );
        assert_eq!(key_snapshot(&vm, &r), before);
        assert_eq!(vm.heap.resource_usage().unwrap(), usage);
    }
}

#[test]
fn rsa_import_heap_refusal_preserves_the_old_key() {
    let mut vm = Runtime::new();
    let r = managed_key(&mut vm);
    let before = key_snapshot(&vm, &r);
    let mut w = math::Work::new(None);
    let replacement = key(&corpus(), "2048", &mut w);
    let live = vm.heap.resource_usage().unwrap().live_objects;
    vm.heap
        .set_resource_limits(crate::HeapResourceLimits {
            max_live_objects: Some(live),
            ..Default::default()
        })
        .unwrap();
    let result = publish(&mut vm, &r, &replacement);
    assert!(matches!(result, Err(Trap::Error(Error::ResourceLimit(_)))));
    assert_eq!(key_snapshot(&vm, &r), before);
    assert_eq!(number(&vm, &r, K_BITS).unwrap(), 1024);
}

#[test]
fn rsa_lazy_generation_budget_failure_publishes_no_partial_key() {
    let mut vm = Runtime::new();
    let r = new(
        &mut vm,
        WRAPPER,
        &[(K_BITS, Value::I32(2048)), (K_CLOSED, Value::I32(0))],
    )
    .unwrap();
    let before = vm.heap.resource_usage().unwrap();
    vm.config.max_steps = Some(vm.steps + 1000);
    assert!(matches!(
        load_key(&mut vm, &r),
        Err(Trap::Error(Error::ResourceLimit(_)))
    ));
    for i in 0..8 {
        assert_eq!(get(&vm, &r, K_FIRST + i).unwrap(), Value::Null);
    }
    assert_eq!(before, vm.heap.resource_usage().unwrap());
    assert_eq!(number(&vm, &r, K_BITS).unwrap(), 2048);
}

#[test]
fn rsa_dispose_erases_retained_key_arrays_and_remains_idempotent() {
    let mut vm = Runtime::new();
    let r = managed_key(&mut vm);
    let retained: Vec<_> = (0..8).map(|i| get(&vm, &r, K_FIRST + i).unwrap()).collect();
    let e = method(&mut vm, "Dispose");
    call(&mut vm, &e, &[r.clone()], &[], VOID, RSA).unwrap();
    call(&mut vm, &e, &[r.clone()], &[], VOID, RSA).unwrap();
    for (i, value) in retained.iter().enumerate() {
        assert!(vm.io_bytes(value).unwrap().iter().all(|b| *b == 0));
        assert_eq!(get(&vm, &r, K_FIRST + i as u32).unwrap(), Value::Null);
    }
    assert_eq!(number(&vm, &r, K_CLOSED).unwrap(), 1);
}

#[test]
fn rsa_forged_signature_and_wrong_output_type_are_rejected_before_mutation() {
    let mut vm = Runtime::new();
    let r = managed_key(&mut vm);
    let before = key_snapshot(&vm, &r);
    let mut e = method(&mut vm, "get_KeySize");
    e.signature.return_type = TypeSig::I8;
    let usage = vm.heap.resource_usage().unwrap();
    let result = super::super::call(&mut vm, &e, &[r.clone()]).expect("RSA dispatch");
    assert!(matches!(result, Err(Trap::Error(Error::Unsupported(_)))));
    assert_eq!(before, key_snapshot(&vm, &r));
    assert_eq!(usage, vm.heap.resource_usage().unwrap());
    let wrong = vm
        .make_array(TypeHandle::builtin(5), vec![Value::I32(55)])
        .unwrap();
    assert!(out_integer(
        &mut vm,
        &Value::ByRef(ManagedByRef::ArrayElement {
            array: wrong,
            index: 0
        })
    )
    .is_err());
    assert_eq!(vm.io_bytes(&Value::Object(wrong)).unwrap(), [55]);
}

#[test]
fn rsa_key_components_are_traced_from_the_receiver() {
    let mut vm = Runtime::new();
    let r = managed_key(&mut vm);
    let before = key_snapshot(&vm, &r);
    let _root = vm.heap.root(r.as_object().unwrap()).unwrap();
    vm.transient_roots.clear();
    vm.collect_garbage().unwrap();
    assert_eq!(key_snapshot(&vm, &r), before);
    let (key, fresh) = load_key(&mut vm, &r).unwrap();
    assert!(!fresh);
    let mut w = math::Work::new(None);
    key.validate(&mut w).unwrap();
}
