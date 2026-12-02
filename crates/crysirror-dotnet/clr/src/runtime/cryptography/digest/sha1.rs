pub(super) fn compress(state: &mut [u64; 25], block: &[u8]) {
    let mut words = [0u32; 80];
    for (word, bytes) in words[..16].iter_mut().zip(block.chunks_exact(4)) {
        *word = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    }
    for i in 16..80 {
        words[i] = (words[i - 3] ^ words[i - 8] ^ words[i - 14] ^ words[i - 16]).rotate_left(1);
    }
    let [mut a, mut b, mut c, mut d, mut e] = [
        state[0] as u32, state[1] as u32, state[2] as u32, state[3] as u32, state[4] as u32,
    ];
    for (i, word) in words.into_iter().enumerate() {
        let (f, k) = match i {
            0..=19 => ((b & c) | (!b & d), 0x5a827999),
            20..=39 => (b ^ c ^ d, 0x6ed9eba1),
            40..=59 => ((b & c) | (b & d) | (c & d), 0x8f1bbcdc),
            _ => (b ^ c ^ d, 0xca62c1d6),
        };
        let next = a.rotate_left(5).wrapping_add(f).wrapping_add(e).wrapping_add(k).wrapping_add(word);
        e = d; d = c; c = b.rotate_left(30); b = a; a = next;
    }
    for (word, sum) in state[..5].iter_mut().zip([a, b, c, d, e]) {
        *word = u64::from((*word as u32).wrapping_add(sum));
    }
}
