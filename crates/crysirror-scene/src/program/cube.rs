// SPDX-License-Identifier: MPL-2.0
//! Face-major cubemap packages. Each face (+X,-X,+Y,-Y,+Z,-Z) contains
//! the authored mip chain in GPU row order, including the small block tail.
use super::*;

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Compression {
    Bc1,
    Bc3,
    Bc7,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cube {
    pub edge: u32,
    pub levels: u32,
    pub format: Compression,
}

impl Cube {
    pub fn byte_len(self) -> Result<usize> {
        ensure!((1..=8192).contains(&self.edge), "cubemap dimensions");
        ensure!(
            (1..=self.edge.ilog2() + 1).contains(&self.levels),
            "cubemap mip count"
        );
        let stride = if self.format == Compression::Bc1 {
            8
        } else {
            16
        };
        let mut len = 0usize;
        for level in 0..self.levels {
            let blocks = (self.edge >> level).div_ceil(4) as usize;
            len += 6 * blocks * blocks * stride;
        }
        Ok(len)
    }

    pub fn encode(self, bytes: &[u8]) -> Result<Vec<u8>> {
        ensure!(
            bytes.len() == self.byte_len()?,
            "invalid cubemap byte count"
        );
        glb(
            serde_json::json!({
                "asset":{"version":"2.0","generator":"crysirror program cube"},
                "buffers":[{"byteLength":bytes.len()}],
                "extras":{"crysirror_cube":self}
            }),
            bytes,
        )
    }

    pub fn decode(bytes: &[u8]) -> Result<(Self, &[u8])> {
        let (mut value, bin) = read_glb(bytes)?;
        let cube: Self = serde_json::from_value(
            value
                .pointer_mut("/extras/crysirror_cube")
                .context("missing cubemap descriptor")?
                .take(),
        )?;
        ensure!(
            bin.len() == cube.byte_len()?
                && value
                    .pointer("/buffers/0/byteLength")
                    .and_then(|n| n.as_u64())
                    == Some(bin.len() as u64),
            "invalid program cube length"
        );
        Ok((cube, bin))
    }
}

#[test]
fn six_faces_include_complete_block_tails() -> Result<()> {
    let cube = Cube {
        edge: 8,
        levels: 4,
        format: Compression::Bc1,
    };
    let mut data = Vec::new();
    for face in 0..6 {
        data.extend([face; 56]);
    }
    let package = cube.encode(&data)?;
    let (header, raw) = Cube::decode(&package)?;
    assert_eq!(header, cube);
    assert_eq!(raw, data);
    assert!(cube.encode(&data[8..]).is_err());
    let wrong = glb(serde_json::json!({"extras":"unrelated"}), &data)?;
    assert!(Cube::decode(&wrong).is_err());
    assert!(Cube::decode(&package[..package.len() - 1]).is_err());
    assert!(Cube { levels: 5, ..cube }.byte_len().is_err());
    Ok(())
}
