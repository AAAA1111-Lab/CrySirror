//! Host validation policy tests. These malformed images are not CLR oracles.
use super::*;

const IMAGE: &[u8] =
    include_bytes!("../../tests/fixtures/assembly_resources/AssemblyResourcesFixture.dll");
const MODULE: &[u8] =
    include_bytes!("../../tests/fixtures/assembly_resources/ResourcePart.netmodule");

struct Layout {
    cli: usize,
    resources: usize,
    resource_size: u32,
    tables: usize,
    offsets: [usize; 64],
    sizes: [usize; 64],
    widths: [Vec<usize>; 64],
}

impl Layout {
    fn new(bytes: &[u8]) -> Self {
        // Start with an independently emitted, valid PE, then locate its real
        // stream/table offsets. Mutation tests never rely on hard-coded RVAs.
        let assembly = Assembly::parse(bytes).unwrap();
        let pe = u32_at(bytes, 0x3c).unwrap() as usize;
        let optional = pe + 24;
        let directories = if u16_at(bytes, optional).unwrap() == 0x10b {
            96
        } else {
            112
        };
        let cli_rva = u32_at(bytes, optional + directories + 14 * 8).unwrap();
        let cli = map_rva(
            &assembly.sections,
            assembly.size_of_headers,
            bytes.len(),
            cli_rva,
            72,
        )
        .unwrap();
        let metadata_rva = u32_at(bytes, cli + 8).unwrap();
        let metadata_size = u32_at(bytes, cli + 12).unwrap() as usize;
        let metadata_at = map_rva(
            &assembly.sections,
            assembly.size_of_headers,
            bytes.len(),
            metadata_rva,
            metadata_size,
        )
        .unwrap();
        let metadata = &bytes[metadata_at..metadata_at + metadata_size];
        let mut reader = Reader::new(metadata);
        reader.pos = align4(16 + u32_at(metadata, 12).unwrap() as usize).unwrap();
        reader.u16().unwrap();
        let count = reader.u16().unwrap();
        let mut streams = BTreeMap::new();
        for _ in 0..count {
            let offset = reader.u32().unwrap() as usize;
            let size = reader.u32().unwrap() as usize;
            let start = reader.pos;
            while reader.u8().unwrap() != 0 {}
            let name = std::str::from_utf8(&metadata[start..reader.pos - 1])
                .unwrap()
                .to_owned();
            reader.pos = align4(reader.pos).unwrap();
            streams.insert(name, (offset, size));
        }
        let &(offset, size) = streams.get("#~").or_else(|| streams.get("#-")).unwrap();
        let slice = |name: &str| {
            let &(at, length) = streams.get(name).unwrap();
            &metadata[at..at + length]
        };
        let tables = Tables::parse(
            &metadata[offset..offset + size],
            slice("#Strings"),
            slice("#Blob"),
        )
        .unwrap();
        let widths = std::array::from_fn(|table| {
            if tables.counts[table] == 0 {
                Vec::new()
            } else {
                schema(table)
                    .unwrap()
                    .iter()
                    .map(|&column| tables.width(column))
                    .collect()
            }
        });
        let resources = map_rva(
            &assembly.sections,
            assembly.size_of_headers,
            bytes.len(),
            assembly.managed_resources.rva,
            assembly.managed_resources.size as usize,
        )
        .unwrap();
        Self {
            cli,
            resources,
            resource_size: assembly.managed_resources.size,
            tables: metadata_at + offset,
            offsets: tables.offsets,
            sizes: tables.sizes,
            widths,
        }
    }

    fn column(&self, table: usize, rid: u32, column: usize) -> (usize, usize) {
        (
            self.tables
                + self.offsets[table]
                + (rid as usize - 1) * self.sizes[table]
                + self.widths[table][..column].iter().sum::<usize>(),
            self.widths[table][column],
        )
    }
    fn put(&self, bytes: &mut [u8], table: usize, rid: u32, column: usize, value: u32) {
        let (at, width) = self.column(table, rid, column);
        if width == 2 {
            assert!(value <= u16::MAX as u32);
        }
        bytes[at..at + width].copy_from_slice(&value.to_le_bytes()[..width]);
    }
    fn get(&self, bytes: &[u8], table: usize, rid: u32, column: usize) -> u32 {
        let (at, width) = self.column(table, rid, column);
        if width == 2 {
            u16_at(bytes, at).unwrap() as u32
        } else {
            u32_at(bytes, at).unwrap()
        }
    }
}

fn put32(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}
fn assert_bad(bytes: &[u8], description: &str) {
    match Assembly::parse(bytes) {
        Err(Error::BadImage(_)) => {}
        Err(error) => panic!("{description}: expected BadImage, got {error:?}"),
        Ok(_) => panic!("{description}: malformed resource metadata was accepted"),
    }
}

#[test]
fn resource_directory_requires_consistent_and_mapped_rva_and_size() {
    let layout = Layout::new(IMAGE);
    let current_rva = u32_at(IMAGE, layout.cli + 24).unwrap();
    for (rva, size) in [
        (0, layout.resource_size),
        (current_rva, 0),
        (0, 0),
        (u32::MAX, 4),
        (current_rva, u32::MAX),
        (1, u32::MAX),
    ] {
        let mut bytes = IMAGE.to_vec();
        put32(&mut bytes, layout.cli + 24, rva);
        put32(&mut bytes, layout.cli + 28, size);
        assert_bad(&bytes, &format!("directory rva={rva} size={size}"));
    }
}

#[test]
fn embedded_offsets_and_lengths_cannot_escape_cli_resource_directory() {
    let layout = Layout::new(MODULE);
    for offset in [layout.resource_size, layout.resource_size - 3, u32::MAX] {
        let mut bytes = MODULE.to_vec();
        layout.put(&mut bytes, 40, 1, 0, offset);
        assert_bad(&bytes, &format!("resource prefix offset={offset}"));
    }
    let mut bytes = MODULE.to_vec();
    put32(&mut bytes, layout.resources, u32::MAX);
    assert_bad(&bytes, "resource payload length overflow");
    // The PE still contains the payload byte. Only the declared resource
    // directory is one byte too short, so file-length checking alone fails.
    let mut bytes = MODULE.to_vec();
    put32(&mut bytes, layout.cli + 28, 4);
    assert_bad(
        &bytes,
        "payload is inside PE but outside resource directory",
    );
    let mut bytes = MODULE.to_vec();
    put32(&mut bytes, layout.cli + 28, 3);
    assert_bad(
        &bytes,
        "length prefix is inside PE but outside resource directory",
    );
}

#[test]
fn exact_resource_end_and_empty_payload_are_valid() {
    let layout = Layout::new(MODULE);
    let mut bytes = MODULE.to_vec();
    put32(&mut bytes, layout.cli + 28, 5);
    let assembly = Assembly::parse(&bytes).unwrap();
    assert_eq!(
        assembly.manifest_resource_bytes(0x2800_0001).unwrap(),
        Some([33].as_slice())
    );
    put32(&mut bytes, layout.resources, 0);
    put32(&mut bytes, layout.cli + 28, 4);
    let assembly = Assembly::parse(&bytes).unwrap();
    assert_eq!(
        assembly.manifest_resource_bytes(0x2800_0001).unwrap(),
        Some([].as_slice())
    );
    assert!(matches!(
        assembly.manifest_resource_bytes(0x2800_0000),
        Err(Error::BadImage(_))
    ));
    assert!(matches!(
        assembly.manifest_resource_bytes(0x2600_0001),
        Err(Error::BadImage(_))
    ));
}

#[test]
fn manifest_resource_flags_names_and_coded_indices_are_validated() {
    let layout = Layout::new(IMAGE);
    for flags in [0, 3, 4, 9, u32::MAX] {
        let mut bytes = IMAGE.to_vec();
        layout.put(&mut bytes, 40, 1, 1, flags);
        assert_bad(&bytes, &format!("resource flags={flags}"));
    }
    for name in [0, u16::MAX as u32] {
        let mut bytes = IMAGE.to_vec();
        layout.put(&mut bytes, 40, 1, 2, name);
        assert_bad(&bytes, "empty or invalid resource name heap index");
    }
    let mut bytes = IMAGE.to_vec();
    let name = layout.get(IMAGE, 40, 1, 2);
    layout.put(&mut bytes, 40, 2, 2, name);
    assert_bad(&bytes, "duplicate resource names");
    for implementation in [3, 6, 40000, 40001] {
        let mut bytes = IMAGE.to_vec();
        layout.put(&mut bytes, 40, 1, 3, implementation);
        assert_bad(&bytes, &format!("invalid Implementation={implementation}"));
    }
}

#[test]
fn file_metadata_and_external_resource_offset_are_validated() {
    let layout = Layout::new(IMAGE);
    for (column, value) in [
        (0, 2),
        (0, u32::MAX),
        (1, 0),
        (1, u16::MAX as u32),
        (2, u16::MAX as u32),
    ] {
        let mut bytes = IMAGE.to_vec();
        layout.put(&mut bytes, 38, 1, column, value);
        assert_bad(&bytes, "invalid File flags/name/hash blob");
    }
    let assembly = Assembly::parse(IMAGE).unwrap();
    let linked = assembly
        .manifest_resources
        .iter()
        .find(|r| r.name == "linked")
        .unwrap();
    let mut bytes = IMAGE.to_vec();
    layout.put(&mut bytes, 40, linked.token & 0x00ff_ffff, 0, 1);
    assert_bad(&bytes, "File-backed resource offset must be zero");
}
