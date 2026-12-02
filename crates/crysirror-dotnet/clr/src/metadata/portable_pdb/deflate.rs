//! Bounded RFC 1951 decoder for embedded symbols/source (no zlib wrapper).
use crate::{Error, Result};
fn bad(message: &str) -> Error {
    Error::BadImage(format!("embedded symbol DEFLATE: {message}"))
}
struct Bits<'a> {
    bytes: &'a [u8],
    position: usize,
}
impl Bits<'_> {
    fn read(&mut self, count: usize) -> Result<u32> {
        let end = self
            .position
            .checked_add(count)
            .ok_or_else(|| bad("bit offset overflow"))?;
        if end > self.bytes.len().saturating_mul(8) {
            return Err(bad("truncated bitstream"));
        }
        let mut value = 0;
        for bit in 0..count {
            value |= (((self.bytes[self.position / 8] >> (self.position % 8)) & 1) as u32) << bit;
            self.position += 1;
        }
        Ok(value)
    }
    fn align(&mut self) {
        self.position = (self.position + 7) & !7;
    }
}
struct Node {
    next: [usize; 2],
    symbol: Option<u16>,
}
impl Default for Node {
    fn default() -> Self {
        Self {
            next: [usize::MAX; 2],
            symbol: None,
        }
    }
}
struct Huffman {
    nodes: Vec<Node>,
    max: usize,
}
impl Huffman {
    fn new(lengths: &[u8], permit_single: bool) -> Result<Self> {
        let mut counts = [0u16; 16];
        for &length in lengths {
            if length > 15 {
                return Err(bad("code exceeds 15 bits"));
            }
            if length != 0 {
                counts[length as usize] += 1;
            }
        }
        let mut left = 1i32;
        for count in counts.iter().skip(1) {
            left = left * 2 - i32::from(*count);
            if left < 0 {
                return Err(bad("oversubscribed Huffman tree"));
            }
        }
        let used: usize = counts.iter().map(|x| *x as usize).sum();
        if used == 0 || (left != 0 && !(permit_single && used == 1 && counts[1] == 1)) {
            return Err(bad("incomplete Huffman tree"));
        }
        let mut next = [0u16; 16];
        let mut code = 0;
        for bits in 1..16 {
            code = (code + counts[bits - 1]) << 1;
            next[bits] = code;
        }
        let mut nodes = Vec::<Node>::new();
        nodes
            .try_reserve_exact(used * 2 + 1)
            .map_err(|e| Error::ResourceLimit(e.to_string()))?;
        nodes.push(Node::default());
        let mut max = 0;
        for (symbol, &length) in lengths.iter().enumerate() {
            if length == 0 {
                continue;
            }
            let code = next[length as usize];
            next[length as usize] += 1;
            let reversed = code.reverse_bits() >> (16 - length);
            let mut node = 0;
            for bit in 0..length {
                let side = ((reversed >> bit) & 1) as usize;
                if nodes[node].next[side] == usize::MAX {
                    let next = nodes.len();
                    nodes.push(Node::default());
                    nodes[node].next[side] = next;
                }
                node = nodes[node].next[side];
            }
            nodes[node].symbol = Some(symbol as u16);
            max = max.max(length as usize);
        }
        Ok(Self { nodes, max })
    }
    fn symbol(&self, bits: &mut Bits<'_>) -> Result<u16> {
        let mut node = 0;
        for _ in 1..=self.max {
            node = self.nodes[node].next[bits.read(1)? as usize];
            if node == usize::MAX {
                return Err(bad("invalid Huffman symbol"));
            }
            if let Some(symbol) = self.nodes[node].symbol {
                return Ok(symbol);
            }
        }
        Err(bad("invalid Huffman symbol"))
    }
}
pub(super) fn inflate(input: &[u8], expected: usize, limit: usize) -> Result<Vec<u8>> {
    if expected > limit {
        return Err(Error::ResourceLimit(
            "embedded symbol size exceeds configured limit".into(),
        ));
    }
    let mut output = Vec::new();
    output
        .try_reserve_exact(expected)
        .map_err(|e| Error::ResourceLimit(e.to_string()))?;
    let mut bits = Bits {
        bytes: input,
        position: 0,
    };
    loop {
        let final_block = bits.read(1)? != 0;
        let kind = bits.read(2)?;
        if kind == 0 {
            bits.align();
            let count = bits.read(16)? as usize;
            if bits.read(16)? as u16 != !(count as u16) {
                return Err(bad("stored block length mismatch"));
            }
            if count > expected.saturating_sub(output.len()) {
                return Err(bad("inflated content exceeds declared size"));
            }
            for _ in 0..count {
                output.push(bits.read(8)? as u8);
            }
        } else {
            let (literals, distances) = match kind {
                1 => {
                    let mut lengths = vec![8; 288];
                    lengths[144..256].fill(9);
                    lengths[256..280].fill(7);
                    (
                        Huffman::new(&lengths, false)?,
                        Some(Huffman::new(&[5; 32], false)?),
                    )
                }
                2 => {
                    let literal_count = bits.read(5)? as usize + 257;
                    let distance_count = bits.read(5)? as usize + 1;
                    let code_count = bits.read(4)? as usize + 4;
                    if literal_count > 286 {
                        return Err(bad("reserved literal/length alphabet"));
                    }
                    let order = [
                        16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
                    ];
                    let mut code_lengths = [0; 19];
                    for &index in &order[..code_count] {
                        code_lengths[index] = bits.read(3)? as u8;
                    }
                    let codes = Huffman::new(&code_lengths, false)?;
                    let mut lengths = Vec::with_capacity(literal_count + distance_count);
                    while lengths.len() < literal_count + distance_count {
                        let symbol = codes.symbol(&mut bits)?;
                        let (value, count) = match symbol {
                            0..=15 => (symbol as u8, 1),
                            16 => (
                                *lengths
                                    .last()
                                    .ok_or_else(|| bad("repeat without previous code"))?,
                                bits.read(2)? as usize + 3,
                            ),
                            17 => (0, bits.read(3)? as usize + 3),
                            18 => (0, bits.read(7)? as usize + 11),
                            _ => return Err(bad("invalid code length symbol")),
                        };
                        if count > literal_count + distance_count - lengths.len() {
                            return Err(bad("code-length repeat exceeds alphabet"));
                        }
                        lengths.resize(lengths.len() + count, value);
                    }
                    if lengths[256] == 0 {
                        return Err(bad("missing end-of-block symbol"));
                    }
                    let distance_lengths = &lengths[literal_count..];
                    let distances = if distance_lengths.iter().all(|x| *x == 0) {
                        None
                    } else {
                        Some(Huffman::new(distance_lengths, true)?)
                    };
                    (Huffman::new(&lengths[..literal_count], true)?, distances)
                }
                _ => return Err(bad("reserved block kind")),
            };
            const LENGTHS: [usize; 29] = [
                3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83,
                99, 115, 131, 163, 195, 227, 258,
            ];
            const LENGTH_BITS: [usize; 29] = [
                0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5,
                0,
            ];
            const DISTANCES: [usize; 30] = [
                1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769,
                1025, 1537, 2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
            ];
            const DISTANCE_BITS: [usize; 30] = [
                0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11,
                12, 12, 13, 13,
            ];
            loop {
                match literals.symbol(&mut bits)? {
                    literal @ 0..=255 => {
                        if output.len() == expected {
                            return Err(bad("inflated content exceeds declared size"));
                        }
                        output.push(literal as u8);
                    }
                    256 => break,
                    symbol @ 257..=285 => {
                        let at = symbol as usize - 257;
                        let length = LENGTHS[at] + bits.read(LENGTH_BITS[at])? as usize;
                        let symbol = distances
                            .as_ref()
                            .ok_or_else(|| bad("length with no distance alphabet"))?
                            .symbol(&mut bits)? as usize;
                        if symbol >= 30 {
                            return Err(bad("reserved distance symbol"));
                        }
                        let distance =
                            DISTANCES[symbol] + bits.read(DISTANCE_BITS[symbol])? as usize;
                        if distance > output.len() || length > expected.saturating_sub(output.len())
                        {
                            return Err(bad("back-reference outside output"));
                        }
                        for _ in 0..length {
                            let byte = output[output.len() - distance];
                            output.push(byte);
                        }
                    }
                    _ => return Err(bad("reserved length symbol")),
                }
            }
        }
        if final_block {
            break;
        }
    }
    if output.len() != expected || (bits.position + 7) / 8 != input.len() {
        return Err(bad("declared size mismatch or trailing compressed bytes"));
    }
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dev25_deflate_stored_fixed_and_dynamic_blocks_and_exact_sizes() {
        assert_eq!(inflate(b"\x01\x03\x00\xfc\xffabc", 3, 3).unwrap(), b"abc");
        assert!(inflate(b"\x01\x03\x00\xfd\xffabc", 3, 3).is_err());
        assert_eq!(inflate(&[3, 0], 0, 0).unwrap(), Vec::<u8>::new());
        // Independently encoded with Python's zlib raw RFC 1951 mode.
        let encoded = &[
            237, 203, 199, 1, 130, 48, 0, 0, 192, 191, 83, 100, 4, 123, 219, 134, 0, 86, 52, 49,
            128, 109, 122, 135, 240, 123, 247, 191, 156, 202, 80, 197, 174, 13, 185, 137, 161, 79,
            99, 169, 219, 125, 152, 206, 230, 139, 229, 106, 189, 217, 238, 66, 21, 235, 166, 61,
            28, 79, 231, 203, 181, 187, 221, 83, 126, 148, 126, 24, 159, 175, 247, 231, 59, 201,
            170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170,
            170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170,
            170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170,
            170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170,
            254, 87, 127,
        ];
        let expected = b"portable pdb source: 0123456789 abcdefghijklmnopqrstuvwxyz\n".repeat(400);
        assert_eq!(
            inflate(encoded, expected.len(), expected.len()).unwrap(),
            expected
        );
        assert!(inflate(encoded, expected.len() - 1, expected.len()).is_err());
        assert!(inflate(encoded, expected.len() + 1, expected.len() + 1).is_err());
        assert!(matches!(
            inflate(encoded, expected.len(), 32),
            Err(Error::ResourceLimit(_))
        ));
    }
    #[test]
    fn dev25_deflate_truncation_and_reserved_blocks_return_checked_errors() {
        let encoded = &[
            237, 203, 199, 1, 130, 48, 0, 0, 192, 191, 83, 100, 4, 123, 219, 134, 0, 86, 52, 49,
            128, 109, 122, 135, 240, 123, 247, 191, 156, 202, 80, 197, 174, 13, 185, 137, 161, 79,
            99, 169, 219, 125, 152, 206, 230, 139, 229, 106, 189, 217, 238, 66, 21, 235, 166, 61,
            28, 79, 231, 203, 181, 187, 221, 83, 126, 148, 126, 24, 159, 175, 247, 231, 59, 201,
            170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170,
            170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170,
            170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170,
            170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170,
            254, 87, 127,
        ];
        let length = b"portable pdb source: 0123456789 abcdefghijklmnopqrstuvwxyz\n".len() * 400;
        for cut in 0..encoded.len() {
            assert!(
                std::panic::catch_unwind(|| inflate(&encoded[..cut], length, length))
                    .unwrap()
                    .is_err()
            );
        }
        assert!(inflate(&[7], 0, 0).is_err());
        assert!(inflate(&[3, 0, 0], 0, 0).is_err());
    }
}
