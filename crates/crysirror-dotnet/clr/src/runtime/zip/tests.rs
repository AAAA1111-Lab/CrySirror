use super::*;

#[test]
fn zip_checked_record_boundaries_and_zip64_roundtrip() {
    let row = format::Record {
        name: b"a.txt".to_vec(),
        comment: b"note".to_vec(),
        flags: 0x800,
        method: 8,
        crc: 0x12345678,
        compressed: u32::MAX as u64 + 7,
        size: u32::MAX as u64 + 100,
        offset: u32::MAX as u64 + 10,
        time: 0,
        date: 33,
        attributes: 0,
        made_by: 0x0314,
    };
    let data = format::central_header(&row).unwrap();
    let parsed = format::directory(&data, 1, u64::MAX).unwrap();
    assert_eq!(parsed[0].size, row.size);
    assert_eq!(parsed[0].compressed, row.compressed);
    assert_eq!(parsed[0].offset, row.offset);
    assert_eq!(parsed[0].name, row.name);
    for end in 0..data.len() {
        assert!(format::directory(&data[..end], 1, u64::MAX).is_err());
    }
    assert!(format::directory(&data, 2, u64::MAX).is_err());
    assert!(format::directory(&data, 1, 20).is_err());
    assert!(format::u64_at(&data, usize::MAX).is_err());
    assert!(format::u32_at(&data, usize::MAX).is_err());
    assert!(format::end_record(&[]).is_err());
}
