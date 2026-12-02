use super::*;

const DIGEST_VECTORS: &str = include_str!("../../../../validation/dev26r/crypto-primitives/digest-vectors.tsv");
const HMAC_VECTORS: &str = include_str!("../../../../validation/dev26r/crypto-primitives/hmac-vectors.tsv");

fn pattern(length: usize, multiplier: usize, offset: usize) -> Vec<u8> {
    (0..length).map(|i| ((i * multiplier + offset) & 255) as u8).collect()
}

fn unhex(value: &str) -> Vec<u8> {
    value.as_bytes().chunks_exact(2).map(|pair| {
        let digit = |value: u8| match value { b'0'..=b'9' => value - b'0', b'a'..=b'f' => value - b'a' + 10, _ => panic!("invalid oracle hex") };
        digit(pair[0]) * 16 + digit(pair[1])
    }).collect()
}

#[test]
fn independent_hashlib_vectors_and_streaming_snapshots() {
    let mut observations = 0;
    for line in DIGEST_VECTORS.lines() {
        let fields: Vec<_> = line.split('\t').collect();
        let algorithm = Algorithm::from_name(fields[0]).unwrap();
        let length: usize = fields[1].parse().unwrap();
        let output_length: usize = fields[2].parse().unwrap();
        let expected = unhex(fields[3]);
        let input = pattern(length, 37, 11);
        let mut full = Digest::new(algorithm);
        full.update(&input).unwrap();
        let before = full.encode();
        assert_eq!(full.digest(output_length).unwrap(), expected, "full {line}");
        assert_eq!(full.encode(), before, "snapshot changed source state");
        // Each short case exercises every saved partial block. Larger cases
        // still cross block/rate boundaries and serialize between updates.
        let chunk_sizes: &[usize] = if length <= 4097 { &[1, 17, 131] } else { &[4093] };
        for &chunk in chunk_sizes {
            let mut streaming = Digest::new(algorithm);
            for piece in input.chunks(chunk) {
                streaming.update(piece).unwrap();
                let encoded = streaming.encode();
                streaming = Digest::decode(&encoded).unwrap();
                assert_eq!(streaming.encode(), encoded);
            }
            assert_eq!(streaming.digest(output_length).unwrap(), expected, "chunk {chunk} {line}");
        }
        observations += 1;
    }
    assert_eq!(observations, 1932);
}

#[test]
fn shake_continuous_output_survives_serialization_and_rate_boundaries() {
    let mut observations = 0;
    for line in DIGEST_VECTORS.lines() {
        let fields: Vec<_> = line.split('\t').collect();
        let algorithm = Algorithm::from_name(fields[0]).unwrap();
        if !algorithm.is_xof() || fields[2] != "1025" { continue; }
        let input = pattern(fields[1].parse().unwrap(), 37, 11);
        let expected = unhex(fields[3]);
        let mut state = Digest::new(algorithm);
        state.update(&input).unwrap();
        let mut actual = vec![0; expected.len()];
        for out in actual.chunks_mut(17) {
            state.squeeze(out).unwrap();
            let saved = state.encode();
            state = Digest::decode(&saved).unwrap();
            assert_eq!(state.encode(), saved);
        }
        assert_eq!(actual, expected, "continuous output {line}");
        let saved = state.encode();
        assert_eq!(state.update(b"additional input"), Err(DigestError::Finalized));
        assert_eq!(state.encode(), saved);
        observations += 1;
    }
    assert_eq!(observations, 92);
}

#[test]
fn independent_hmac_vectors_long_keys_reusable_pads_and_snapshots() {
    let mut observations = 0;
    for line in HMAC_VECTORS.lines() {
        let fields: Vec<_> = line.split('\t').collect();
        let algorithm = Algorithm::from_name(fields[0]).unwrap();
        let key = pattern(fields[1].parse().unwrap(), 29, 7);
        let input = pattern(fields[2].parse().unwrap(), 37, 11);
        let expected = unhex(fields[3]);
        let prepared = PreparedHmac::new(algorithm, &key).unwrap();
        assert_eq!(prepared.mac(&input).unwrap(), expected, "prepared {line}");
        assert_eq!(prepared.mac(&input).unwrap(), expected, "reused {line}");
        let mut state = Hmac::new(algorithm, &key).unwrap();
        for part in input.chunks(17) {
            state.update(part).unwrap();
            let snapshot = state.encode();
            state = Hmac::decode(&snapshot).unwrap();
            assert_eq!(state.encode(), snapshot);
        }
        assert_eq!(state.algorithm(), algorithm);
        assert_eq!(state.finish().unwrap(), expected, "streaming {line}");
        assert_eq!(state.finish().unwrap(), expected, "repeat finalization {line}");
        observations += 1;
    }
    assert_eq!(observations, 648);
}

#[test]
fn state_decoder_rejects_invalid_headers_lengths_and_noncanonical_storage() {
    let state = Digest::new(Algorithm::Sha256);
    let encoded = state.encode();
    for length in [0, 1, 399, 401, 800] {
        assert!(Digest::decode(&vec![0; length]).is_err());
    }
    for offset in [0, 4, 5, 6, 7, 8, 24, 26, 28, 32, 96, 399] {
        let mut bad = encoded;
        bad[offset] = 255;
        assert!(Digest::decode(&bad).is_err(), "offset {offset}");
    }
    let mut bad = encoded;
    bad[36] = 1; // high bits of a 32-bit chaining word
    assert!(Digest::decode(&bad).is_err());
    let mut shake = Digest::new(Algorithm::Shake128);
    shake.update(b"abc").unwrap();
    shake.squeeze(&mut [0; 168]).unwrap();
    assert!(Digest::decode(&shake.encode()).is_ok());
    let mut bad = shake.encode();
    bad[26..28].copy_from_slice(&169u16.to_le_bytes());
    assert!(Digest::decode(&bad).is_err());
    let mut bad = shake.encode();
    bad[24] = 1;
    assert!(Digest::decode(&bad).is_err());
}

#[test]
fn length_and_output_errors_are_failure_atomic() {
    let mut state = Digest::new(Algorithm::Sha256);
    state.total_len = u128::from(u64::MAX / 8);
    let before = state.encode();
    assert_eq!(state.update(b"x"), Err(DigestError::LengthOverflow));
    assert_eq!(state.encode(), before);
    let mut state = Digest::new(Algorithm::Sha512);
    state.total_len = u128::MAX / 8;
    let before = state.encode();
    assert_eq!(state.update(b"x"), Err(DigestError::LengthOverflow));
    assert_eq!(state.encode(), before);
    let mut state = Digest::new(Algorithm::Sha256);
    state.update(b"abc").unwrap();
    let before = state.encode();
    assert_eq!(state.digest(31), Err(DigestError::InvalidOutputLength));
    assert_eq!(state.squeeze(&mut [0; 32]), Err(DigestError::InvalidAlgorithm));
    assert_eq!(state.encode(), before);
    let state = Digest::new(Algorithm::Shake128);
    let before = state.encode();
    assert_eq!(state.digest(usize::MAX), Err(DigestError::AllocationFailed));
    assert_eq!(state.encode(), before);
    assert!(Hmac::new(Algorithm::Shake128, b"key").is_err());
}

#[test]
fn hmac_decode_checks_both_algorithms_and_outer_pad_boundary() {
    let value = Hmac::new(Algorithm::Sha256, b"key").unwrap();
    let snapshot = value.encode();
    assert!(Hmac::decode(&snapshot).is_ok());
    assert!(Hmac::decode(&snapshot[..399]).is_err());
    let mut bad = snapshot;
    bad[ENCODED_LEN + 5] = Algorithm::Sha1 as u8;
    assert!(Hmac::decode(&bad).is_err());
    let mut bad = snapshot;
    bad[ENCODED_LEN + 8..ENCODED_LEN + 24].copy_from_slice(&128u128.to_le_bytes());
    assert!(Hmac::decode(&bad).is_err());
    let mut bad = snapshot;
    bad[..ENCODED_LEN].copy_from_slice(&Digest::new(Algorithm::Sha256).encode());
    assert!(Hmac::decode(&bad).is_err());
}
