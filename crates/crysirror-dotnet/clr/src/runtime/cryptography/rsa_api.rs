use super::*;

fn valid_size(vm: &mut Runtime, bits: i32) -> VmResult<()> {
    if !(512..=16384).contains(&bits) || bits % 8 != 0 {
        Err(crypto_error(
            "Specified key is not a valid size for this algorithm.",
        ))
    } else {
        let _ = vm;
        Ok(())
    }
}
fn padding_call(
    vm: &mut Runtime,
    e: &ExternalMethod,
    args: &[Value],
    p: &[String],
    ret: &str,
    family: &str,
) -> VmResult<Option<Value>> {
    let enc = family == ENC_PADDING;
    let mode_token = if enc { E_MODE } else { S_MODE };
    if !e.signature.has_this {
        let parameter = if enc { ENC_PADDING } else { SIG_PADDING };
        if e.name == "op_Equality" || e.name == "op_Inequality" {
            if p != [parameter, parameter] || ret != BOOL {
                return Err(unsupported(e));
            }
            let same = padding_equal(vm, &args[0], &args[1], enc)?;
            return Ok(Some(Value::I32(i32::from(
                same == (e.name == "op_Equality"),
            ))));
        }
        if enc && e.name == "CreateOaep" && p == [ALGORITHM_NAME] && ret == ENC_PADDING {
            let hash_name = get(vm, &args[0], NAME)?;
            if hash_name == Value::Null {
                return Err(argument(
                    vm,
                    "System.ArgumentNullException",
                    "hashAlgorithm",
                ));
            }
            if vm.get_string(hash_name.as_object()?)?.is_empty() {
                return Err(argument(vm, "System.ArgumentException", "hashAlgorithm"));
            }
            return Ok(Some(new(
                vm,
                ENC_PADDING,
                &[(E_MODE, Value::I32(1)), (E_HASH, args[0].clone())],
            )?));
        }
        if !p.is_empty() || ret != parameter {
            return Err(unsupported(e));
        }
        let (mode, name) = match e.name.as_str() {
            "get_Pkcs1" => (0, ""),
            "get_Pss" if !enc => (1, ""),
            "get_OaepSHA1" if enc => (1, "SHA1"),
            "get_OaepSHA256" if enc => (1, "SHA256"),
            "get_OaepSHA384" if enc => (1, "SHA384"),
            "get_OaepSHA512" if enc => (1, "SHA512"),
            _ => return Err(unsupported(e)),
        };
        let token = 0xfcc6_4080u32
            + (if !enc {
                16 + mode
            } else {
                match name {
                    "SHA1" => 1,
                    "SHA256" => 2,
                    "SHA384" => 3,
                    "SHA512" => 4,
                    _ => 0,
                }
            }) as u32;
        let cache = FieldHandle::new(usize::MAX, token as u32, vm.builtin_type(parameter));
        if let Some(value) = vm.statics.get(&cache) {
            return Ok(Some(value.clone()));
        }
        let mut entries = vec![(mode_token, Value::I32(mode))];
        if enc {
            let value = if mode == 0 {
                let ty = vm.builtin_type(ALGORITHM_NAME);
                Value::Struct(Box::new(StructValue::new(ty)))
            } else {
                algorithm_value(vm, name)?
            };
            entries.push((E_HASH, value));
        }
        let value = new(vm, parameter, &entries)?;
        vm.statics.insert(cache, value.clone());
        return Ok(Some(value));
    }
    let receiver = &args[0];
    let mode = number(vm, receiver, mode_token)?;
    if e.name == "get_Mode" && p.is_empty() && ret == if enc { ENC_MODE } else { SIG_MODE } {
        return Ok(Some(Value::I32(mode)));
    }
    if enc && e.name == "get_OaepHashAlgorithm" && p.is_empty() && ret == ALGORITHM_NAME {
        return Ok(Some(get(vm, receiver, E_HASH)?));
    }
    if e.name == "ToString" && p.is_empty() && ret == STRING {
        let name = if !enc {
            if mode == 0 {
                "Pkcs1".into()
            } else {
                "Pss".into()
            }
        } else if mode == 0 {
            "Pkcs1".into()
        } else {
            let hash = get(vm, &get(vm, receiver, E_HASH)?, NAME)?;
            format!("Oaep{}", vm.get_string(hash.as_object()?)?)
        };
        return Ok(Some(text(vm, &name)?));
    }
    if e.name == "Equals"
        && (p == [if enc { ENC_PADDING } else { SIG_PADDING }] || p == ["System.Object"])
        && ret == BOOL
    {
        return Ok(Some(Value::I32(i32::from(padding_equal(
            vm, receiver, &args[1], enc,
        )?))));
    }
    if e.name == "GetHashCode" && p.is_empty() && ret == INT {
        let mut code = mode;
        if enc && mode != 0 {
            let value = get(vm, &get(vm, receiver, E_HASH)?, NAME)?;
            for byte in vm.get_string(value.as_object()?)?.bytes() {
                code = code.wrapping_mul(31).wrapping_add(byte as i32);
            }
        }
        return Ok(Some(Value::I32(code)));
    }
    Err(unsupported(e))
}
fn padding_equal(vm: &mut Runtime, a: &Value, b: &Value, enc: bool) -> VmResult<bool> {
    if *a == Value::Null || *b == Value::Null {
        return Ok(*a == *b);
    }
    let expected = if enc { ENC_PADDING } else { SIG_PADDING };
    if actual(vm, a)? != expected || actual(vm, b)? != expected {
        return Ok(false);
    }
    let token = if enc { E_MODE } else { S_MODE };
    if number(vm, a, token)? != number(vm, b, token)? {
        return Ok(false);
    }
    if !enc {
        return Ok(true);
    }
    let a = get(vm, &get(vm, a, E_HASH)?, NAME)?;
    let b = get(vm, &get(vm, b, E_HASH)?, NAME)?;
    Ok(if a == Value::Null || b == Value::Null {
        a == b
    } else {
        vm.get_string(a.as_object()?)? == vm.get_string(b.as_object()?)?
    })
}
fn stream_hash(vm: &mut Runtime, value: &Value, algorithm: digest::Algorithm) -> VmResult<Secret> {
    if *value == Value::Null {
        return Err(argument(vm, "System.ArgumentNullException", "data"));
    }
    let buffer = bytes(vm, &[0; 4096])?;
    let mut digest = digest::Digest::new(algorithm);
    let result = (|| {
        loop {
            work(vm, 1)?;
            let count = virtual_call(
                vm,
                value,
                STREAM,
                "Read",
                vec![
                    TypeSig::SzArray(Box::new(TypeSig::U1)),
                    TypeSig::I4,
                    TypeSig::I4,
                ],
                TypeSig::I4,
                &[buffer.clone(), Value::I32(0), Value::I32(4096)],
            )?
            .ok_or_else(|| invalid("RSA stream Read returned void"))?
            .as_i32()?;
            if !(0..=4096).contains(&count) {
                return Err(managed(
                    "System.IO.IOException",
                    "Stream returned an invalid byte count.",
                )
                .into());
            }
            if count == 0 {
                break;
            }
            let part = read_bytes(vm, &buffer, true, 0, count as usize)?;
            work(vm, count as usize * 8)?;
            digest.update(&part.0).map_err(algorithm_error)?;
        }
        Ok(Secret(digest.finish().map_err(algorithm_error)?))
    })();
    erase(vm, &buffer)?;
    result
}
fn input_hash(
    vm: &mut Runtime,
    value: &Value,
    is_array: bool,
    start: usize,
    length: usize,
    algorithm: digest::Algorithm,
) -> VmResult<Secret> {
    let mut digest = digest::Digest::new(algorithm);
    let mut at = 0;
    while at < length {
        let count = (length - at).min(4096);
        let part = read_bytes(vm, value, is_array, start + at, count)?;
        work(vm, count * 8)?;
        digest.update(&part.0).map_err(algorithm_error)?;
        at += count;
    }
    work(vm, 512)?;
    Ok(Secret(digest.finish().map_err(algorithm_error)?))
}
fn array_slice(
    vm: &mut Runtime,
    value: &Value,
    offset: Option<&Value>,
    count: Option<&Value>,
    param: &str,
) -> VmResult<(usize, usize)> {
    let n = byte_length(vm, value, true, param)?;
    if let (Some(offset), Some(count)) = (offset, count) {
        let offset = offset.as_i32()?;
        let count = count.as_i32()?;
        if offset < 0 {
            return Err(argument(vm, "System.ArgumentOutOfRangeException", "offset"));
        }
        if count < 0 {
            return Err(argument(vm, "System.ArgumentOutOfRangeException", "count"));
        }
        if offset as usize > n {
            return Err(argument(vm, "System.ArgumentOutOfRangeException", "offset"));
        }
        if count as usize > n - offset as usize {
            return Err(argument(vm, "System.ArgumentOutOfRangeException", "count"));
        }
        Ok((offset as usize, count as usize))
    } else {
        Ok((0, n))
    }
}
fn emit(
    vm: &mut Runtime,
    receiver: &Value,
    key: &math::Key,
    fresh: bool,
    data: &[u8],
    dest: Option<&Value>,
    out: Option<ManagedByRef>,
    try_mode: bool,
) -> VmResult<Option<Value>> {
    if let Some(dest) = dest {
        if capacity(vm, dest)? < data.len() {
            if let Some(out) = out {
                vm.write_byref(&out, Value::I32(0))?;
            }
            return if try_mode {
                Ok(Some(Value::I32(0)))
            } else {
                Err(argument(vm, "System.ArgumentException", "destination"))
            };
        }
        if fresh {
            publish(vm, receiver, key)?;
        }
        write_bytes(vm, dest, data)?;
        if let Some(out) = out {
            vm.write_byref(&out, Value::I32(data.len() as i32))?;
        }
        Ok(Some(Value::I32(if try_mode {
            1
        } else {
            data.len() as i32
        })))
    } else {
        let result = bytes(vm, data)?;
        if fresh {
            if let Err(error) = publish(vm, receiver, key) {
                erase(vm, &result)?;
                return Err(error);
            }
        }
        Ok(Some(result))
    }
}
fn short_output(
    vm: &mut Runtime,
    out: Option<&ManagedByRef>,
    trying: bool,
) -> VmResult<Option<Value>> {
    if let Some(out) = out {
        vm.write_byref(out, Value::I32(0))?;
    }
    if trying {
        Ok(Some(Value::I32(0)))
    } else {
        Err(argument(vm, "System.ArgumentException", "destination"))
    }
}
fn encryption(
    vm: &mut Runtime,
    e: &ExternalMethod,
    args: &[Value],
    p: &[String],
    ret: &str,
) -> VmResult<Option<Value>> {
    let receiver = &args[0];
    let encrypt = matches!(e.name.as_str(), "Encrypt" | "TryEncrypt");
    let try_mode = e.name.starts_with("Try");
    let allocated = (p == [BYTE_ARRAY, ENC_PADDING] || p == [READ_SPAN, ENC_PADDING])
        && ret == BYTE_ARRAY
        && !try_mode;
    let span = p == [READ_SPAN, SPAN, ENC_PADDING] && ret == INT && !try_mode;
    let trying = p == [READ_SPAN, SPAN, ENC_PADDING, OUT_INT] && ret == BOOL && try_mode;
    if !(allocated || span || trying) {
        return Err(unsupported(e));
    }
    let is_array = p[0] == BYTE_ARRAY;
    let length = byte_length(vm, &args[1], is_array, "data")?;
    let pad = encryption_padding(vm, &args[if allocated { 2 } else { 3 }])?;
    let dest = if allocated {
        None
    } else {
        destination(vm, &args[2])?;
        Some(&args[2])
    };
    let out = if trying {
        Some(out_integer(vm, &args[4])?)
    } else {
        None
    };
    open(vm, receiver)?;
    let (key, fresh) = load_key(vm, receiver)?;
    let k = key.n.bits().div_ceil(8);
    if encrypt && dest.is_some_and(|v| capacity(vm, v).is_ok_and(|n| n < k)) {
        if fresh {
            publish(vm, receiver, &key)?;
        }
        return short_output(vm, out.as_ref(), trying);
    }
    if encrypt {
        let overhead = match pad {
            padding::Encryption::Pkcs1 => 11,
            padding::Encryption::Oaep(a) => {
                2 * a
                    .output_len()
                    .ok_or_else(|| crypto_error("Unknown hash algorithm."))?
                    + 2
            }
        };
        if k < overhead || length > k - overhead {
            return Err(crypto_error(
                "The data is too large for the RSA key and padding.",
            ));
        }
    } else if length != k {
        return Err(crypto_error(
            "RSA ciphertext length does not match the key size.",
        ));
    }
    if allocated {
        vm.heap.check_array_allocation(k, 1, &Value::I32(0))?;
    }
    let input = read_bytes(vm, &args[1], is_array, 0, length)?;
    let output = arithmetic(vm, |w, rng| {
        if encrypt {
            let encoded = padding::encrypt(pad, &input.0, k, w, rng)?;
            let input = math::Nat::from_be(&encoded.0, w)?;
            Ok(Secret(key.public(&input, w)?.to_be(k, w)?))
        } else {
            let input = math::Nat::from_be(&input.0, w)?;
            let encoded = Secret(key.private(&input, w, rng)?.to_be(k, w)?);
            padding::decrypt(pad, encoded, w)
        }
    })?;
    emit(vm, receiver, &key, fresh, &output.0, dest, out, trying)
}
fn signing(
    vm: &mut Runtime,
    e: &ExternalMethod,
    args: &[Value],
    p: &[String],
    ret: &str,
) -> VmResult<Option<Value>> {
    let receiver = &args[0];
    let signing = matches!(
        e.name.as_str(),
        "SignData" | "SignHash" | "TrySignData" | "TrySignHash"
    );
    let hashed = e.name.ends_with("Hash");
    let trying = e.name.starts_with("Try");
    let range =
        !hashed && p.first().is_some_and(|p| p == BYTE_ARRAY) && p.get(1).is_some_and(|p| p == INT);
    let stream = !hashed && p.first().is_some_and(|p| p == STREAM);
    let span_dest = signing && p.get(1).is_some_and(|p| p == SPAN);
    let alg_index = if range {
        if signing {
            4
        } else {
            5
        }
    } else if span_dest || !signing {
        3
    } else {
        2
    };
    let pad_index = alg_index + 1;
    let expected: Vec<&str> = if range {
        if signing {
            vec![BYTE_ARRAY, INT, INT, ALGORITHM_NAME, SIG_PADDING]
        } else {
            vec![
                BYTE_ARRAY,
                INT,
                INT,
                BYTE_ARRAY,
                ALGORITHM_NAME,
                SIG_PADDING,
            ]
        }
    } else if stream {
        if signing {
            vec![STREAM, ALGORITHM_NAME, SIG_PADDING]
        } else {
            vec![STREAM, BYTE_ARRAY, ALGORITHM_NAME, SIG_PADDING]
        }
    } else if span_dest {
        let mut v = vec![READ_SPAN, SPAN, ALGORITHM_NAME, SIG_PADDING];
        if trying {
            v.push(OUT_INT);
        }
        v
    } else if signing {
        vec![
            if p.first().is_some_and(|p| p == BYTE_ARRAY) {
                BYTE_ARRAY
            } else {
                READ_SPAN
            },
            ALGORITHM_NAME,
            SIG_PADDING,
        ]
    } else {
        let first = if p.first().is_some_and(|p| p == BYTE_ARRAY) {
            BYTE_ARRAY
        } else {
            READ_SPAN
        };
        vec![first, first, ALGORITHM_NAME, SIG_PADDING]
    };
    if p.iter().map(String::as_str).collect::<Vec<_>>() != expected
        || ret
            != if !signing || trying {
                BOOL
            } else if span_dest {
                INT
            } else {
                BYTE_ARRAY
            }
        || trying && !span_dest
    {
        return Err(unsupported(e));
    }
    let is_array = p[0] == BYTE_ARRAY;
    let (start, length) = if stream {
        if args[1] == Value::Null {
            return Err(argument(vm, "System.ArgumentNullException", "data"));
        }
        (0, 0)
    } else if is_array {
        array_slice(
            vm,
            &args[1],
            range.then_some(&args[2]),
            range.then_some(&args[3]),
            if hashed { "hash" } else { "data" },
        )?
    } else {
        (
            0,
            byte_length(vm, &args[1], false, if hashed { "hash" } else { "data" })?,
        )
    };
    let sig_index = if range { 4 } else { 2 };
    let signature_length = if !signing {
        Some(byte_length(
            vm,
            &args[sig_index],
            p[sig_index - 1] == BYTE_ARRAY,
            "signature",
        )?)
    } else {
        None
    };
    let algorithm = algorithm(vm, &args[alg_index], "hashAlgorithm")?;
    let pad = signature_padding(vm, &args[pad_index])?;
    let dest = if span_dest {
        destination(vm, &args[2])?;
        Some(&args[2])
    } else {
        None
    };
    let out = if trying {
        Some(out_integer(vm, &args[pad_index + 1])?)
    } else {
        None
    };
    // .NET's Span SignData uses the destination as hash scratch. Stage that
    // effect until all resource checks complete, so host budget refusal never
    // publishes a partial hash. Ordinary provider errors retain that hash.
    let hash_scratch = span_dest && !hashed;
    if hash_scratch && capacity(vm, &args[2])? < algorithm.output_len().unwrap_or(0) {
        return short_output(vm, out.as_ref(), trying);
    }
    let cached = if stream {
        Some(stream_hash(vm, &args[1], algorithm)?)
    } else if !hashed {
        Some(input_hash(
            vm, &args[1], is_array, start, length, algorithm,
        )?)
    } else {
        None
    };
    let result = (|| {
        open(vm, receiver)?;
        let (key, fresh) = load_key(vm, receiver)?;
        let k = key.n.bits().div_ceil(8);
        if signing && dest.is_some_and(|v| capacity(vm, v).is_ok_and(|n| n < k)) {
            if fresh {
                publish(vm, receiver, &key)?;
            }
            let short = short_output(vm, out.as_ref(), trying);
            if hash_scratch && !matches!(&short, Err(Trap::Error(Error::ResourceLimit(_)))) {
                write_bytes(vm, &args[2], &cached.as_ref().unwrap().0)?;
            }
            return short;
        }
        if hashed && Some(length) != algorithm.output_len() {
            return if signing {
                Err(crypto_error(
                    "The hash length does not match the hash algorithm.",
                ))
            } else {
                Ok(Some(Value::I32(0)))
            };
        }
        let prepared;
        let digest = if let Some(digest) = &cached {
            digest
        } else {
            prepared = read_bytes(vm, &args[1], is_array, start, length)?;
            &prepared
        };
        if signing {
            if !span_dest {
                vm.heap.check_array_allocation(k, 1, &Value::I32(0))?;
            }
            let output = arithmetic(vm, |w, rng| {
                let encoded = padding::sign(pad, algorithm, &digest.0, key.n.bits(), w, rng)?;
                let input = math::Nat::from_be(&encoded.0, w)?;
                Ok(Secret(key.private(&input, w, rng)?.to_be(k, w)?))
            })?;
            emit(
                vm,
                receiver,
                &key,
                fresh,
                &output.0,
                dest,
                out.clone(),
                trying,
            )
        } else {
            if signature_length != Some(k) {
                return Ok(Some(Value::I32(0)));
            }
            let signature = read_bytes(vm, &args[sig_index], p[sig_index - 1] == BYTE_ARRAY, 0, k)?;
            let valid = arithmetic(vm, |w, _| {
                let s = math::Nat::from_be(&signature.0, w)?;
                if s.compare(&key.n) != std::cmp::Ordering::Less {
                    return Ok(false);
                }
                let encoded = Secret(key.public(&s, w)?.to_be(k, w)?);
                padding::verify(pad, algorithm, &digest.0, &encoded.0, key.n.bits(), w)
            })?;
            if fresh {
                publish(vm, receiver, &key)?;
            }
            Ok(Some(Value::I32(i32::from(valid))))
        }
    })();
    if hash_scratch
        && matches!(&result,Err(error)if !matches!(error,Trap::Error(Error::ResourceLimit(_))))
    {
        write_bytes(vm, &args[2], &cached.as_ref().unwrap().0)?;
    }
    result
}
fn der_call(
    vm: &mut Runtime,
    e: &ExternalMethod,
    args: &[Value],
    p: &[String],
    ret: &str,
) -> VmResult<Option<Value>> {
    let receiver = &args[0];
    let name = e.name.trim_start_matches("Try");
    let format = if name.ends_with("RSAPublicKey") {
        der::Format::Public
    } else if name.ends_with("RSAPrivateKey") {
        der::Format::Private
    } else if name.ends_with("SubjectPublicKeyInfo") {
        der::Format::Spki
    } else if name.ends_with("Pkcs8PrivateKey") {
        der::Format::Pkcs8
    } else {
        return Err(unsupported(e));
    };
    if name.starts_with("Import") {
        if e.name != name || p != [READ_SPAN, OUT_INT] || ret != VOID {
            return Err(unsupported(e));
        }
        let n = byte_length(vm, &args[1], false, "source")?;
        let out = out_integer(vm, &args[2])?;
        open(vm, receiver)?;
        let prefix = read_bytes(
            vm,
            &args[1],
            false,
            0,
            n.min(2 + std::mem::size_of::<usize>()),
        )?;
        let length = der::object_length(&prefix.0, n).map_err(math_error)?;
        let source = read_bytes(vm, &args[1], false, 0, length)?;
        let (parameters, consumed) = arithmetic(vm, |w, _| der::decode(&source.0, format, w))?;
        import(vm, receiver, parameters)?;
        vm.write_byref(&out, Value::I32(consumed as i32))?;
        return Ok(None);
    }
    if !name.starts_with("Export") {
        return Err(unsupported(e));
    }
    let trying = e.name.starts_with("Try");
    if !(trying && p == [SPAN, OUT_INT] && ret == BOOL
        || !trying && p.is_empty() && ret == BYTE_ARRAY)
    {
        return Err(unsupported(e));
    }
    let (dest, out) = if trying {
        destination(vm, &args[1])?;
        (Some(&args[1]), Some(out_integer(vm, &args[2])?))
    } else {
        (None, None)
    };
    let (key, fresh) = load_key(vm, receiver)?;
    let private = matches!(format, der::Format::Private | der::Format::Pkcs8);
    let encoded = arithmetic(vm, |w, _| {
        let params = from_key(&key, private, w)?;
        der::encode(&params, format, w)
    })?;
    emit(vm, receiver, &key, fresh, &encoded.0, dest, out, trying)
}
pub(super) fn call(
    vm: &mut Runtime,
    e: &ExternalMethod,
    args: &[Value],
    p: &[String],
    ret: &str,
    family: &str,
) -> VmResult<Option<Value>> {
    if family == ENC_PADDING || family == SIG_PADDING {
        return padding_call(vm, e, args, p, ret, family);
    }
    if !e.signature.has_this {
        if family != RSA || e.name != "Create" || ret != RSA {
            return Err(unsupported(e));
        }
        if !(p.is_empty() || p == [INT] || p == [PARAMETERS]) {
            return Err(unsupported(e));
        }
        let bits = if p == [INT] {
            let n = args[0].as_i32()?;
            valid_size(vm, n)?;
            n
        } else {
            2048
        };
        let receiver = new(
            vm,
            WRAPPER,
            &[(K_BITS, Value::I32(bits)), (K_CLOSED, Value::I32(0))],
        )?;
        if p == [PARAMETERS] {
            let parameters = read_parameters(vm, &args[0])?;
            import(vm, &receiver, parameters)?;
        }
        return Ok(Some(receiver));
    }
    let receiver = &args[0];
    if e.name == ".ctor" && p.is_empty() && ret == VOID {
        return put(
            vm,
            receiver,
            &[(K_BITS, Value::I32(2048)), (K_CLOSED, Value::I32(0))],
        )
        .map(|_| None)
        .map_err(Into::into);
    }
    let concrete = actual(vm, receiver)?;
    if concrete != WRAPPER && concrete != RSA {
        return Err(unsupported(e));
    }
    if matches!(e.name.as_str(), "Dispose" | "Clear") && p.is_empty() && ret == VOID {
        let mut entries = Vec::new();
        for i in 0..8 {
            let value = get(vm, receiver, K_FIRST + i)?;
            erase(vm, &value)?;
            entries.push((K_FIRST + i, Value::Null));
        }
        entries.push((K_CLOSED, Value::I32(1)));
        put(vm, receiver, &entries)?;
        return Ok(None);
    }
    if e.name == "get_KeySize" && p.is_empty() && ret == INT {
        return Ok(Some(Value::I32(number(vm, receiver, K_BITS)?)));
    }
    if e.name == "set_KeySize" && p == [INT] && ret == VOID {
        let bits = args[1].as_i32()?;
        valid_size(vm, bits)?;
        if bits != number(vm, receiver, K_BITS)? {
            open(vm, receiver)?;
            let old: Vec<_> = (0..8)
                .map(|i| get(vm, receiver, K_FIRST + i))
                .collect::<Result<_>>()?;
            let mut entries: Vec<_> = (0..8).map(|i| (K_FIRST + i, Value::Null)).collect();
            entries.push((K_BITS, Value::I32(bits)));
            put(vm, receiver, &entries)?;
            for value in old {
                erase(vm, &value)?;
            }
        }
        return Ok(None);
    }
    if e.name == "get_LegalKeySizes"
        && p.is_empty()
        && ret == "System.Security.Cryptography.KeySizes[]"
    {
        let size = new(
            vm,
            "System.Security.Cryptography.KeySizes",
            &[
                (0xfcc6_1020, Value::I32(512)),
                (0xfcc6_1021, Value::I32(16384)),
                (0xfcc6_1022, Value::I32(8)),
            ],
        )?;
        let ty = vm.builtin_type("System.Security.Cryptography.KeySizes");
        return Ok(Some(Value::Object(vm.make_array(ty, vec![size])?)));
    }
    if matches!(
        e.name.as_str(),
        "get_SignatureAlgorithm" | "get_KeyExchangeAlgorithm"
    ) && p.is_empty()
        && ret == STRING
    {
        return Ok(Some(text(vm, "RSA")?));
    }
    if e.name == "ImportParameters" && p == [PARAMETERS] && ret == VOID {
        open(vm, receiver)?;
        let parameters = read_parameters(vm, &args[1])?;
        import(vm, receiver, parameters)?;
        return Ok(None);
    }
    if e.name == "ExportParameters" && p == [BOOL] && ret == PARAMETERS {
        return Ok(Some(export(vm, receiver, args[1].as_i32()? != 0)?));
    }
    match e.name.as_str() {
        "Encrypt" | "Decrypt" | "TryEncrypt" | "TryDecrypt" => encryption(vm, e, args, p, ret),
        "SignData" | "SignHash" | "TrySignData" | "TrySignHash" | "VerifyData" | "VerifyHash" => {
            signing(vm, e, args, p, ret)
        }
        name if name.starts_with("Export")
            || name.starts_with("Import")
            || name.starts_with("TryExport") =>
        {
            der_call(vm, e, args, p, ret)
        }
        _ => Err(unsupported(e)),
    }
}
