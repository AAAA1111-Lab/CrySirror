use super::*;
#[test]
fn uncompressed_metablocks_incremental() {
    let input = b"hello RFC7932";
    let mut encoder = Encoder::default();
    let mut encoded = encoder.write(input).unwrap();
    encoded.extend(encoder.finish().unwrap());
    let mut decoder = Decoder::new(usize::MAX, usize::MAX).unwrap();
    let mut output = Vec::new();
    for b in encoded {
        decoder.feed(&[b]).unwrap();
        loop {
            let result = decoder.read(3).unwrap();
            output.extend(result.bytes);
            if result.need_input || result.done {
                break;
            }
        }
    }
    assert_eq!(output, input);
    assert!(decoder.done);
}
#[test]
fn empty_stream() {
    let mut e = Encoder::default();
    let bytes = e.finish().unwrap();
    let mut d = Decoder::new(usize::MAX, 0).unwrap();
    d.feed(&bytes).unwrap();
    assert!(d.read(1).unwrap().done);
}

fn decode_vector(encoded: &[u8], in_chunk: usize, out_chunk: usize) -> (Vec<u8>, Decoder) {
    let mut d = Decoder::new(usize::MAX, usize::MAX).unwrap();
    let mut output = Vec::new();
    let mut at = 0;
    loop {
        if d.needs_input && at < encoded.len() {
            let end = (at + in_chunk).min(encoded.len());
            d.feed(&encoded[at..end]).unwrap();
            at = end;
        }
        let c = d.read(out_chunk).unwrap();
        output.extend(c.bytes);
        if c.done {
            break;
        }
        assert!(!c.need_input || at < encoded.len(), "unexpected truncation");
    }
    (output, d)
}
const VECTORS: &[(&str, &[u8], &[u8])] = &[
    (
        "Optimal",
        include_bytes!("../../../../tests/fixtures/dev31_brotli_vectors/Optimal.br"),
        include_bytes!("../../../../tests/fixtures/dev31_brotli_vectors/Optimal.raw"),
    ),
    (
        "Fastest",
        include_bytes!("../../../../tests/fixtures/dev31_brotli_vectors/Fastest.br"),
        include_bytes!("../../../../tests/fixtures/dev31_brotli_vectors/Fastest.raw"),
    ),
    (
        "Smallest",
        include_bytes!("../../../../tests/fixtures/dev31_brotli_vectors/Smallest.br"),
        include_bytes!("../../../../tests/fixtures/dev31_brotli_vectors/Smallest.raw"),
    ),
    (
        "Stored",
        include_bytes!("../../../../tests/fixtures/dev31_brotli_vectors/Stored.br"),
        include_bytes!("../../../../tests/fixtures/dev31_brotli_vectors/Stored.raw"),
    ),
    (
        "Quality11Window10",
        include_bytes!("../../../../tests/fixtures/dev31_brotli_vectors/Quality11Window10.br"),
        include_bytes!("../../../../tests/fixtures/dev31_brotli_vectors/Quality11Window10.raw"),
    ),
    (
        "Quality0Window10",
        include_bytes!("../../../../tests/fixtures/dev31_brotli_vectors/Quality0Window10.br"),
        include_bytes!("../../../../tests/fixtures/dev31_brotli_vectors/Quality0Window10.raw"),
    ),
    (
        "Quality5Window16",
        include_bytes!("../../../../tests/fixtures/dev31_brotli_vectors/Quality5Window16.br"),
        include_bytes!("../../../../tests/fixtures/dev31_brotli_vectors/Quality5Window16.raw"),
    ),
    (
        "Quality11Window24",
        include_bytes!("../../../../tests/fixtures/dev31_brotli_vectors/Quality11Window24.br"),
        include_bytes!("../../../../tests/fixtures/dev31_brotli_vectors/Quality11Window24.raw"),
    ),
    (
        "Binary",
        include_bytes!("../../../../tests/fixtures/dev31_brotli_vectors/Binary.br"),
        include_bytes!("../../../../tests/fixtures/dev31_brotli_vectors/Binary.raw"),
    ),
    (
        "Dictionary",
        include_bytes!("../../../../tests/fixtures/dev31_brotli_vectors/Dictionary.br"),
        include_bytes!("../../../../tests/fixtures/dev31_brotli_vectors/Dictionary.raw"),
    ),
    (
        "Utf8",
        include_bytes!("../../../../tests/fixtures/dev31_brotli_vectors/Utf8.br"),
        include_bytes!("../../../../tests/fixtures/dev31_brotli_vectors/Utf8.raw"),
    ),
    (
        "Large",
        include_bytes!("../../../../tests/fixtures/dev31_brotli_vectors/Large.br"),
        include_bytes!("../../../../tests/fixtures/dev31_brotli_vectors/Large.raw"),
    ),
];
#[test]
fn independent_coreclr_vectors_incremental() {
    let mut dictionary_uses = 0;
    let mut transforms = 0u128;
    let mut contexts = 0u8;
    for &(name, encoded, raw) in VECTORS {
        for (ic, oc) in [(1, 1), (7, 31), (8192, 8192)] {
            let (output, d) = decode_vector(encoded, ic, oc);
            assert_eq!(output, raw, "{name} input={ic} output={oc}");
            assert_eq!(d.consumed, encoded.len() as u64, "{name}");
            let (uses, mask, ctx, window) = d.metrics();
            dictionary_uses += uses;
            transforms |= mask;
            contexts |= ctx;
            eprintln!("{name} in={ic} out={oc}: {}B -> {}B, dictionary={uses} transforms={mask:032x} contexts={ctx:x} window={window} memory={:?} work={}",encoded.len(),raw.len(),d.memory(),d.work());
        }
    }
    assert!(
        dictionary_uses > 0,
        "independent inputs must exercise the static dictionary"
    );
    assert!(
        transforms.count_ones() > 3,
        "independent inputs must exercise multiple transforms"
    );
    assert!(
        contexts.count_ones() > 1,
        "independent inputs must exercise multiple literal contexts"
    );
}
#[test]
fn resource_admission_happens_before_output_and_growth() {
    let (_, encoded, raw) = VECTORS.iter().find(|v| v.0 == "Large").unwrap();
    let mut d = Decoder::new(usize::MAX, raw.len() - 1).unwrap();
    d.feed(encoded).unwrap();
    assert!(matches!(d.read(1), Err(Error::OutputLimit)));
    assert_eq!(d.memory().0, Decoder::fixed_size());
    let limit = Decoder::fixed_size() + 128;
    let mut d = Decoder::new(limit, usize::MAX).unwrap();
    d.feed(encoded).unwrap();
    assert!(matches!(d.read(1), Err(Error::StateLimit)));
    assert!(d.memory().1 <= limit);
    let mut d = Decoder::new(usize::MAX, usize::MAX).unwrap();
    d.set_work_limit(1);
    assert!(matches!(d.feed(encoded), Err(Error::WorkLimit)));
    assert_eq!(d.memory().0, Decoder::fixed_size());
}
#[test]
fn output_budget_cannot_reset_between_metablocks_or_reads() {
    let mut e = Encoder::default();
    let mut encoded = e.write(&[9; 40]).unwrap();
    encoded.extend(e.write(&[8; 40]).unwrap());
    encoded.extend(e.finish().unwrap());
    let mut d = Decoder::new(usize::MAX, 79).unwrap();
    let mut failed = false;
    for chunk in encoded.chunks(3) {
        if failed {
            break;
        }
        d.feed(chunk).unwrap();
        loop {
            match d.read(1) {
                Ok(c) => {
                    if c.done || c.need_input {
                        break;
                    }
                }
                Err(Error::OutputLimit) => {
                    failed = true;
                    break;
                }
                Err(e) => panic!("{e:?}"),
            }
        }
    }
    assert!(failed);
}
#[test]
fn full_rfc_termination_and_trailing_input_accounting() {
    for &(name, encoded, _) in VECTORS.iter().filter(|v| v.1.len() < 1000) {
        for cut in 0..encoded.len() {
            let mut d = Decoder::new(2 * 1024 * 1024, 2 * 1024 * 1024).unwrap();
            d.feed(&encoded[..cut]).unwrap();
            loop {
                let c = d.read(8192).unwrap();
                assert!(!c.done, "{name} accepted truncated prefix {cut}");
                if c.need_input {
                    break;
                }
            }
        }
    }
    let (_, encoded, raw) = VECTORS[0];
    let mut trailing = encoded.to_vec();
    trailing.extend([255, 254, 253]);
    let (output, d) = decode_vector(&trailing, 8192, 8192);
    assert_eq!(output, raw);
    assert_eq!(d.consumed, encoded.len() as u64);
}
#[test]
fn malformed_and_random_input_cannot_panic_or_escape_budgets() {
    for bytes in [&[0x11, 0, 0, 0][..], &[0x86][..], &[0x1c, 3][..]] {
        let mut d = Decoder::new(1024 * 1024, 1024 * 1024).unwrap();
        d.feed(bytes).unwrap();
        assert!(matches!(d.read(19), Err(Error::Invalid(_))));
    }
    let mut random = 0x5123e0c9u32;
    for n in 0..2048 {
        let mut input = [0u8; 64];
        for b in &mut input {
            random ^= random << 13;
            random ^= random >> 17;
            random ^= random << 5;
            *b = random as u8;
        }
        let mut d = Decoder::new(128 * 1024, 8192).unwrap();
        d.set_work_limit(1_000_000);
        d.feed(&input[..n % 65]).unwrap();
        let mut stopped = false;
        for _ in 0..512 {
            match d.read(31) {
                Ok(c) => {
                    if c.done || c.need_input {
                        stopped = true;
                        break;
                    }
                }
                Err(_) => {
                    stopped = true;
                    break;
                }
            }
        }
        assert!(
            stopped,
            "bounded random input must terminate or request more input"
        );
        assert!(d.memory().1 <= 128 * 1024);
    }
}

#[test]
fn typed_allocations_and_inline_state_are_released_on_drop() {
    let (_, encoded, _) = VECTORS.iter().find(|v| v.0 == "Large").unwrap();
    let mut d = Decoder::new(usize::MAX, usize::MAX).unwrap();
    let account = d.account.clone();
    d.feed(encoded).unwrap();
    d.read(1).unwrap();
    assert!(account.lock().unwrap().live > 131072);
    drop(d);
    assert_eq!(account.lock().unwrap().live, 0);
}

#[test]
fn all_121_dictionary_transforms_match_coreclr() {
    let vectors: &[(&[u8], &[u8])] = &[
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/000.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/000.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/001.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/001.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/002.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/002.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/003.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/003.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/004.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/004.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/005.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/005.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/006.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/006.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/007.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/007.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/008.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/008.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/009.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/009.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/010.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/010.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/011.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/011.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/012.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/012.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/013.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/013.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/014.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/014.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/015.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/015.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/016.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/016.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/017.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/017.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/018.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/018.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/019.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/019.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/020.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/020.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/021.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/021.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/022.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/022.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/023.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/023.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/024.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/024.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/025.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/025.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/026.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/026.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/027.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/027.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/028.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/028.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/029.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/029.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/030.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/030.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/031.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/031.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/032.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/032.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/033.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/033.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/034.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/034.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/035.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/035.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/036.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/036.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/037.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/037.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/038.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/038.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/039.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/039.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/040.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/040.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/041.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/041.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/042.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/042.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/043.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/043.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/044.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/044.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/045.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/045.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/046.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/046.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/047.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/047.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/048.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/048.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/049.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/049.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/050.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/050.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/051.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/051.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/052.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/052.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/053.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/053.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/054.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/054.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/055.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/055.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/056.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/056.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/057.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/057.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/058.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/058.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/059.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/059.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/060.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/060.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/061.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/061.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/062.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/062.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/063.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/063.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/064.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/064.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/065.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/065.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/066.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/066.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/067.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/067.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/068.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/068.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/069.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/069.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/070.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/070.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/071.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/071.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/072.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/072.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/073.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/073.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/074.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/074.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/075.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/075.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/076.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/076.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/077.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/077.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/078.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/078.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/079.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/079.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/080.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/080.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/081.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/081.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/082.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/082.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/083.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/083.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/084.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/084.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/085.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/085.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/086.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/086.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/087.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/087.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/088.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/088.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/089.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/089.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/090.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/090.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/091.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/091.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/092.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/092.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/093.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/093.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/094.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/094.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/095.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/095.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/096.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/096.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/097.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/097.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/098.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/098.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/099.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/099.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/100.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/100.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/101.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/101.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/102.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/102.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/103.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/103.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/104.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/104.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/105.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/105.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/106.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/106.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/107.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/107.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/108.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/108.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/109.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/109.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/110.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/110.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/111.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/111.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/112.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/112.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/113.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/113.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/114.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/114.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/115.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/115.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/116.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/116.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/117.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/117.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/118.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/118.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/119.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/119.raw"),
        ),
        (
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/120.br"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_transforms/120.raw"),
        ),
    ];
    let mut mask = 0u128;
    let mut contexts = 0u8;
    for (t, &(encoded, raw)) in vectors.iter().enumerate() {
        for (ic, oc) in [(1, 1), (8192, 8192)] {
            let (output, d) = decode_vector(encoded, ic, oc);
            assert_eq!(output, raw, "transform={t}");
            let (uses, transforms, ctx, window) = d.metrics();
            assert_eq!(uses, 1);
            assert_eq!(transforms, 1u128 << t);
            assert_eq!(window, 16);
            mask |= transforms;
            contexts |= ctx;
        }
    }
    assert_eq!(mask, (1u128 << 121) - 1);
    assert_eq!(contexts, 15);
}
#[test]
fn google_v110_primary_vectors() {
    let vectors: &[(&str, &[u8], &[u8])] = &[
        (
            "alice29.txt.compressed",
            include_bytes!("../../../../tests/fixtures/dev31_brotli_google/alice29.txt.compressed"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_google/alice29.txt"),
        ),
        (
            "backward65536.compressed",
            include_bytes!(
                "../../../../tests/fixtures/dev31_brotli_google/backward65536.compressed"
            ),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_google/backward65536"),
        ),
        (
            "cp1251-utf16le.compressed",
            include_bytes!(
                "../../../../tests/fixtures/dev31_brotli_google/cp1251-utf16le.compressed"
            ),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_google/cp1251-utf16le"),
        ),
        (
            "cp852-utf8.compressed",
            include_bytes!("../../../../tests/fixtures/dev31_brotli_google/cp852-utf8.compressed"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_google/cp852-utf8"),
        ),
        (
            "empty.compressed",
            include_bytes!("../../../../tests/fixtures/dev31_brotli_google/empty.compressed"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_google/empty"),
        ),
        (
            "empty.compressed.00",
            include_bytes!("../../../../tests/fixtures/dev31_brotli_google/empty.compressed.00"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_google/empty"),
        ),
        (
            "empty.compressed.01",
            include_bytes!("../../../../tests/fixtures/dev31_brotli_google/empty.compressed.01"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_google/empty"),
        ),
        (
            "empty.compressed.02",
            include_bytes!("../../../../tests/fixtures/dev31_brotli_google/empty.compressed.02"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_google/empty"),
        ),
        (
            "empty.compressed.03",
            include_bytes!("../../../../tests/fixtures/dev31_brotli_google/empty.compressed.03"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_google/empty"),
        ),
        (
            "empty.compressed.04",
            include_bytes!("../../../../tests/fixtures/dev31_brotli_google/empty.compressed.04"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_google/empty"),
        ),
        (
            "empty.compressed.05",
            include_bytes!("../../../../tests/fixtures/dev31_brotli_google/empty.compressed.05"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_google/empty"),
        ),
        (
            "empty.compressed.06",
            include_bytes!("../../../../tests/fixtures/dev31_brotli_google/empty.compressed.06"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_google/empty"),
        ),
        (
            "empty.compressed.07",
            include_bytes!("../../../../tests/fixtures/dev31_brotli_google/empty.compressed.07"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_google/empty"),
        ),
        (
            "empty.compressed.08",
            include_bytes!("../../../../tests/fixtures/dev31_brotli_google/empty.compressed.08"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_google/empty"),
        ),
        (
            "empty.compressed.09",
            include_bytes!("../../../../tests/fixtures/dev31_brotli_google/empty.compressed.09"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_google/empty"),
        ),
        (
            "empty.compressed.10",
            include_bytes!("../../../../tests/fixtures/dev31_brotli_google/empty.compressed.10"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_google/empty"),
        ),
        (
            "empty.compressed.11",
            include_bytes!("../../../../tests/fixtures/dev31_brotli_google/empty.compressed.11"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_google/empty"),
        ),
        (
            "empty.compressed.12",
            include_bytes!("../../../../tests/fixtures/dev31_brotli_google/empty.compressed.12"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_google/empty"),
        ),
        (
            "empty.compressed.13",
            include_bytes!("../../../../tests/fixtures/dev31_brotli_google/empty.compressed.13"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_google/empty"),
        ),
        (
            "empty.compressed.14",
            include_bytes!("../../../../tests/fixtures/dev31_brotli_google/empty.compressed.14"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_google/empty"),
        ),
        (
            "empty.compressed.15",
            include_bytes!("../../../../tests/fixtures/dev31_brotli_google/empty.compressed.15"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_google/empty"),
        ),
        (
            "empty.compressed.16",
            include_bytes!("../../../../tests/fixtures/dev31_brotli_google/empty.compressed.16"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_google/empty"),
        ),
        (
            "empty.compressed.17",
            include_bytes!("../../../../tests/fixtures/dev31_brotli_google/empty.compressed.17"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_google/empty"),
        ),
        (
            "empty.compressed.18",
            include_bytes!("../../../../tests/fixtures/dev31_brotli_google/empty.compressed.18"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_google/empty"),
        ),
        (
            "quickfox_repeated.compressed",
            include_bytes!(
                "../../../../tests/fixtures/dev31_brotli_google/quickfox_repeated.compressed"
            ),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_google/quickfox_repeated"),
        ),
        (
            "random_org_10k.bin.compressed",
            include_bytes!(
                "../../../../tests/fixtures/dev31_brotli_google/random_org_10k.bin.compressed"
            ),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_google/random_org_10k.bin"),
        ),
        (
            "x.compressed",
            include_bytes!("../../../../tests/fixtures/dev31_brotli_google/x.compressed"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_google/x"),
        ),
        (
            "x.compressed.00",
            include_bytes!("../../../../tests/fixtures/dev31_brotli_google/x.compressed.00"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_google/x"),
        ),
        (
            "x.compressed.01",
            include_bytes!("../../../../tests/fixtures/dev31_brotli_google/x.compressed.01"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_google/x"),
        ),
        (
            "x.compressed.02",
            include_bytes!("../../../../tests/fixtures/dev31_brotli_google/x.compressed.02"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_google/x"),
        ),
        (
            "x.compressed.03",
            include_bytes!("../../../../tests/fixtures/dev31_brotli_google/x.compressed.03"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_google/x"),
        ),
        (
            "zeros.compressed",
            include_bytes!("../../../../tests/fixtures/dev31_brotli_google/zeros.compressed"),
            include_bytes!("../../../../tests/fixtures/dev31_brotli_google/zeros"),
        ),
    ];
    for &(name, encoded, raw) in vectors {
        for (ic, oc) in [(7, 31), (8192, 8192)] {
            let (output, d) = decode_vector(encoded, ic, oc);
            assert_eq!(output, raw, "Google/{name} {ic}/{oc}");
            assert_eq!(d.consumed, encoded.len() as u64, "Google/{name}");
            eprintln!(
                "Google/{name} {ic}/{oc}: {:?}, memory={:?}",
                d.metrics(),
                d.memory()
            );
        }
    }
}
