// SPDX-License-Identifier: MPL-2.0
use super::*;
use crysirror_core::{image_processing::RgbaImage, state::ClientId};

// Independent EMF header and a single multi-record comment. The production
// writer instead uses the extended header and one comment per record.
fn fixture(ops: &[u32]) -> Vec<u8> {
    let comment = 16 + 28 + ops.len() as u32 * 4 + 12;
    let mut words = vec![
        1,
        88,
        0,
        0,
        31,
        15,
        0,
        0,
        847,
        423,
        0x464d4520,
        65536,
        88 + comment + 20,
        3,
        1,
        0,
        0,
        0,
        960,
        960,
        254,
        254,
        70,
        comment,
        comment - 12,
        0x2b464d45,
        0x4001,
        28,
        16,
        0xdbc01001,
        1,
        96,
        96,
    ];
    words.extend_from_slice(ops);
    words.extend([0x4002, 12, 0, 14, 20, 0, 16, 20]);
    words.into_iter().flat_map(u32::to_le_bytes).collect()
}

#[test]
fn compressed_rectangles_restore_container_and_keep_argb() {
    let data = fixture(&[
        0x4028,
        16,
        4,
        27,
        0x402d,
        20,
        8,
        3f32.to_bits(),
        5f32.to_bits(),
        0xc000400a,
        28,
        16,
        0x7f123456,
        1,
        0x00020001,
        0x00040003,
        0x4029,
        16,
        4,
        27,
        0xc000400a,
        28,
        16,
        0xff0000ff,
        1,
        0x00020001,
        0x00040003,
    ]);
    let rec = Recording::decode_emf_plus(&data).unwrap();
    assert_eq!(rec.intrinsic_size(), Some([32, 16]));
    let nodes = &rec.passes[0].nodes;
    let VectorNode::Path {
        commands,
        transform,
        fill: Some(Brush::Solid { color }),
        ..
    } = &nodes[0]
    else {
        panic!()
    };
    assert_eq!(*transform, [1., 0., 0., 1., 3., 5.]);
    assert_eq!(*color, [0x12, 0x34, 0x56, 0x7f]);
    assert!(matches!(commands.first(),Some(Cmd::Move{to}) if *to==[1.,2.]));
    assert!(matches!(&nodes[1],VectorNode::Path{transform,..} if *transform==IDENTITY));
}

#[test]
fn path_with_continuations_and_dashed_pen_roundtrips() {
    let mut commands = vec![
        Cmd::Move { to: [0., 0.] },
        Cmd::Quad {
            control: [1., 0.],
            to: [1., 1.],
        },
    ];
    commands.extend((0..2400).map(|n| Cmd::Line {
        to: [(n % 64) as f32, (n / 64) as f32],
    }));
    commands.push(Cmd::Close);
    let mut rec = Recording::default();
    rec.clear([8, 9, 10, 255]);
    rec.append(
        vec![VectorNode::Path {
            commands,
            transform: [1., 0., 0., 1., 2., 3.],
            anti_alias: true,
            even_odd: true,
            fill: Some(Brush::Hatch {
                style: crysirror_core::vector_scene::VectorHatch::Cross,
                fore: [255; 4],
                back: [0; 4],
            }),
            stroke: Some(Pen {
                brush: Brush::Solid {
                    color: [1, 2, 3, 255],
                },
                width: 2.,
                cap: Cap::Round,
                join: Join::Bevel,
                miter_limit: 5.,
                dash: vec![6., 2.],
                dash_offset: 1.,
                start_cap: Some(End::Triangle),
                end_cap: Some(End::Arrow {
                    width: 6.,
                    height: 8.,
                    middle_inset: 1.,
                    filled: true,
                }),
                inset: false,
                outset: false,
                compound: vec![],
                min_device_width: 0.,
            }),
        }],
        None,
        IDENTITY,
    )
    .unwrap();
    let file = rec.encode_emf_plus([80, 60], &[]).unwrap();
    assert_eq!(&file[40..44], b" EMF");
    assert_eq!(&file[120..124], b"EMF+");
    assert_eq!(
        u32::from_le_bytes(file[48..52].try_into().unwrap()) as usize,
        file.len()
    );
    let result = Recording::load(file).unwrap();
    assert_eq!(result.color, rec.color);
    let nodes = &result.passes[0].nodes;
    assert_eq!(nodes.len(), 2);
    let VectorNode::Path {
        commands,
        stroke: Some(pen),
        ..
    } = &nodes[1]
    else {
        panic!()
    };
    assert!(matches!(commands[1], Cmd::Cubic { .. }));
    assert!(matches!(commands.last(), Some(Cmd::Close)));
    assert_eq!(pen.dash, [6., 2.]);
    assert_eq!(
        pen.end_cap,
        Some(End::Arrow {
            width: 6.,
            height: 8.,
            middle_inset: 1.,
            filled: true
        })
    );
}

#[test]
fn bitmap_is_embedded_without_its_original_storage_name() {
    let mut rec = Recording::default();
    let pixels = vec![31, 37, 91, 255, 144, 99, 2, 128];
    let image = Arc::new(RgbaImage::new(ClientId(1), [2, 1], pixels.clone().into()).unwrap());
    let input = ImageInput::Asset {
        path: "private/path.png".into(),
        size: [2, 1],
        fingerprint: None,
    };
    rec.append(
        vec![VectorNode::Bitmap {
            id: 0,
            transform: IDENTITY,
            smoothing: true,
            opacity: 1.,
        }],
        Some((input, [2, 1])),
        IDENTITY,
    )
    .unwrap();
    assert!(rec.encode_emf_plus([2, 1], &[]).is_err());
    let file = rec.encode_emf_plus([2, 1], &[image]).unwrap();
    assert!(!file.windows(7).any(|s| s == b"private"));
    let loaded = Recording::load(file).unwrap();
    let Some(ImageInput::Encoded { bytes, .. }) = loaded.texture_inputs().next() else {
        panic!()
    };
    assert_eq!(crate::decode_standard(bytes).unwrap().rgba, pixels);
}

#[test]
fn invalid_frames_and_references_fail_without_partial_replay() {
    for ops in [
        vec![0x4015, 16, 4, 3],
        vec![0x4029, 16, 4, 1],
        vec![0x4009, 0, 0],
        vec![0x4009, 16, u32::MAX, 0],
        vec![0x83014008, 20, 8, 20, 0],
        vec![0xc000400a, 20, 8, 0xffffffff, u32::MAX],
    ] {
        assert!(Recording::decode_emf_plus(&fixture(&ops)).is_err());
    }
    let mut truncated = fixture(&[]);
    truncated.pop();
    assert!(Recording::decode_emf_plus(&truncated).is_err());
}

#[test]
fn frame_supplies_size_when_device_bounds_are_empty() {
    let mut data = fixture(&[]);
    data[16..24].fill(0xff);
    let rec = Recording::decode_emf_plus(&data).unwrap();
    assert_eq!(rec.as_image().unwrap().1, [32, 16]);
}

#[test]
fn relative_points_and_type_runs_are_independent() {
    for (flags, coords, types) in [
        (0x0800, vec![1, 2, 3, 0x7f], vec![0, 1]),
        (0x5000, vec![1, 0, 2, 0, 4, 0, 1, 0], vec![0x41, 0, 0x41, 1]),
        (0x1800, vec![1, 2, 3, 0x7f], vec![0x41, 0, 0x41, 1]),
    ] {
        let mut data: Vec<_> = [VERSION, 2, flags]
            .into_iter()
            .flat_map(u32::to_le_bytes)
            .collect();
        data.extend(coords);
        data.extend(types);
        let objects::Object::Path(commands, _) =
            objects::parse(3, &data, 0, &|_| unreachable!()).unwrap()
        else {
            panic!()
        };
        assert!(matches!(&commands[1], Cmd::Line { to } if *to == [4., 1.]));
    }
}

#[test]
fn draw_string_requires_the_owners_layout_service() {
    let data = fixture(&[
        0x06004008,
        40,
        28,
        VERSION,
        12f32.to_bits(),
        2,
        1,
        0,
        1,
        65,
        0x8000401c,
        44,
        32,
        0xffff0000,
        u32::MAX,
        2,
        0,
        0,
        0,
        0,
        0x00690048,
    ]);
    assert!(Recording::decode_emf_plus(&data).is_err());
    let rec = Recording::load_with_layout(data, &|request| {
        assert_eq!(request.family, "A");
        assert_eq!(request.text, "Hi");
        assert_eq!(request.style, 1);
        Ok(MetafileOutlines {
            commands: geo::gdi_rectangle([0., 0., 3., 4.]),
            origin: [3., 5.],
            embolden: 0.,
        })
    })
    .unwrap();
    assert!(
        matches!(&rec.passes[0].nodes[0], VectorNode::Path {transform, ..} if transform[4..] == [3.,5.])
    );
}
