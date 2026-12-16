// SPDX-License-Identifier: MPL-2.0
//! RGBA8 volume textures. Each mip stores complete z slices in texture order.
use super::*;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Volume {
    pub extent: [u32; 3],
    pub levels: u32,
}
impl Volume {
    pub fn byte_len(self) -> Result<usize> {
        let largest = *self.extent.iter().max().unwrap();
        ensure!(
            largest <= 2048 && !self.extent.contains(&0),
            "volume extent"
        );
        ensure!(
            (1..=largest.ilog2() + 1).contains(&self.levels),
            "volume level count"
        );
        let mut size = 0u64;
        for mip in 0..self.levels {
            size += self
                .extent
                .map(|n| u64::from((n >> mip).max(1)))
                .into_iter()
                .product::<u64>()
                * 4;
        }
        ensure!(
            size <= crysirror_core::limits::LARGE_ASSET_BYTES,
            "volume payload limit"
        );
        Ok(size.try_into()?)
    }
    pub fn encode(self, data: &[u8]) -> Result<Vec<u8>> {
        ensure!(data.len() == self.byte_len()?, "volume length mismatch");
        glb(
            serde_json::json!({
                "asset":{"version":"2.0","generator":"crysirror program volume"},
                "buffers":[{"byteLength":data.len()}],
                "extras":{"crysirror_volume":self}
            }),
            data,
        )
    }
    pub fn decode(bytes: &[u8]) -> Result<(Self, &[u8])> {
        let (json, bin) = read_glb(bytes)?;
        let desc = Self::deserialize(
            json.pointer("/extras/crysirror_volume")
                .context("missing volume descriptor")?,
        )?;
        ensure!(
            bin.len() == desc.byte_len()?
                && json
                    .pointer("/buffers/0/byteLength")
                    .and_then(|v| v.as_u64())
                    == Some(bin.len() as u64),
            "invalid volume payload"
        );
        Ok((desc, bin))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn non_cubic_level_chain_has_checked_slice_lengths() -> Result<()> {
        let v = Volume {
            extent: [4, 3, 2],
            levels: 3,
        };
        let bytes: Vec<_> = (0..108).collect();
        let glb = v.encode(&bytes)?;
        assert_eq!(Volume::decode(&glb)?, (v, bytes.as_slice()));
        assert!(v.encode(&bytes[4..]).is_err());
        assert!(Volume::decode(&glb[..glb.len() - 1]).is_err());
        assert!(Volume { levels: 4, ..v }.byte_len().is_err());
        assert!(
            Volume {
                extent: [2048; 3],
                ..v
            }
            .byte_len()
            .is_err()
        );
        Ok(())
    }
}
