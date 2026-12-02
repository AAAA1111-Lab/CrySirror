use super::aead_primitives::*;
fn hex(s: &str) -> Vec<u8> {
    assert_eq!(s.len() % 2, 0);
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
}
fn check(mode: Mode, key: &[u8], nonce: &[u8], p: &[u8], aad: &[u8], c: &[u8], tag: &[u8]) {
    let (actual, actual_tag) = encrypt(mode, key, nonce, p, aad, tag.len()).unwrap();
    assert_eq!(actual.0, c, "{mode:?} ciphertext");
    assert_eq!(actual_tag, tag, "{mode:?} authentication tag");
    assert_eq!(decrypt(mode, key, nonce, c, aad, tag).unwrap().0, p);
    let mut bad = tag.to_vec(); bad[0] ^= 1;
    assert!(matches!(decrypt(mode, key, nonce, c, aad, &bad), Err(Failure::Authentication)));
    let mut bad_aad = aad.to_vec(); bad_aad.push(0x80);
    assert!(matches!(decrypt(mode, key, nonce, c, &bad_aad, tag), Err(Failure::Authentication)));
    if !c.is_empty() {
        let mut bad_text = c.to_vec(); bad_text[c.len() - 1] ^= 1;
        assert!(matches!(decrypt(mode, key, nonce, &bad_text, aad, tag), Err(Failure::Authentication)));
    }
}

#[test]
fn aead_standard_known_answers() {
    // GCM empty and one-block known-answer examples, NIST-submitted GCM spec.
    check(Mode::Gcm, &[0; 16], &[0; 12], &[], &[], &[], &hex("58e2fccefa7e3061367f1d57a4e7455a"));
    check(Mode::Gcm, &[0; 16], &[0; 12], &[0; 16], &[], &hex("0388dace60b6a392f328c2b971b2fe78"), &hex("ab6e47d42cec13bdf53a67b21257bddf"));
    // RFC 3610 section 8, packet vector 1. Eight clear header bytes are AAD.
    check(Mode::Ccm, &hex("c0c1c2c3c4c5c6c7c8c9cacbcccdcecf"), &hex("00000003020100a0a1a2a3a4a5"),
        &hex("08090a0b0c0d0e0f101112131415161718191a1b1c1d1e"), &hex("0001020304050607"),
        &hex("588c979a61c663d2f066d0c2c0f989806d5f6b61dac384"), &hex("17e8d12cfdf926e0"));
    // RFC 8439 section 2.8.2.
    check(Mode::ChaCha, &hex("808182838485868788898a8b8c8d8e8f909192939495969798999a9b9c9d9e9f"),
        &hex("070000004041424344454647"),
        b"Ladies and Gentlemen of the class of '99: If I could offer you only one tip for the future, sunscreen would be it.",
        &hex("50515253c0c1c2c3c4c5c6c7"),
        &hex("d31a8d34648e60db7b86afbc53ef7ec2a4aded51296e08fea9e2b5a736ee62d63dbea45e8ca9671282fafb69da92728b1a71de0a9e060b2905d6a5b67ecd3b3692ddbd7f2d778b8c9803aee328091b58fab324e4fad675945585808b4831d7bc3ff4def08e4b7a9de576d26586cec64b6116"),
        &hex("1ae10b594f09e26a7e902ecbd0600691"));
}

#[test]
fn aead_matches_2051_independent_openssl_vectors() {
    let mut count = 0;
    for (i, line) in include_str!("../../../tests/fixtures/dev29_aead_primitive_vectors.tsv").lines().enumerate() {
        let row: Vec<_> = line.split('\t').collect(); assert_eq!(row.len(), 7);
        let mode = match row[0] { "Gcm" => Mode::Gcm, "Ccm" => Mode::Ccm, "ChaCha" => Mode::ChaCha, _ => panic!("mode") };
        let v: Vec<Vec<u8>> = row[1..].iter().map(|s| hex(s)).collect();
        let result = std::panic::catch_unwind(|| check(mode, &v[0], &v[1], &v[2], &v[3], &v[4], &v[5]));
        assert!(result.is_ok(), "independent vector {i}: {mode:?}");
        count += 1;
    }
    assert_eq!(count, 2051);
}

#[test]
fn aead_rejects_nonce_tag_and_counter_overflow_without_allocating() {
    assert!(!valid_lengths(Mode::Gcm, 16, 11, 0, 0, 16));
    assert!(!valid_lengths(Mode::Gcm, 16, 12, 0, 0, 11));
    assert!(!valid_lengths(Mode::ChaCha, 24, 12, 0, 0, 16));
    assert!(!valid_lengths(Mode::ChaCha, 32, 12, 0, 0, 15));
    assert!(valid_lengths(Mode::Ccm, 16, 13, 65535, 0, 4));
    assert!(!valid_lengths(Mode::Ccm, 16, 13, 65536, 0, 4));
    for tag in [0, 1, 2, 3, 5, 7, 9, 11, 13, 15, 17] {
        assert!(!valid_lengths(Mode::Ccm, 16, 7, 0, 0, tag));
    }
    if usize::BITS >= 64 {
        let gcm_limit = usize::try_from((1u64 << 36) - 32).unwrap();
        assert!(valid_lengths(Mode::Gcm, 16, 12, gcm_limit, 0, 16));
        assert!(!valid_lengths(Mode::Gcm, 16, 12, gcm_limit + 1, 0, 16));
        let cha_limit = usize::try_from(u32::MAX as u64 * 64).unwrap();
        assert!(valid_lengths(Mode::ChaCha, 32, 12, cha_limit, 0, 16));
        assert!(!valid_lengths(Mode::ChaCha, 32, 12, cha_limit + 1, 0, 16));
    }
}
