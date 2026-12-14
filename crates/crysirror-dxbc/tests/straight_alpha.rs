// SPDX-License-Identifier: MPL-2.0
use crysirror_dxbc::{ComponentType, Linkage, Program, Shader, SigElement, Stage, wgsl};

#[test]
fn straight_alpha_only_guards_the_first_float_rgba_target() -> anyhow::Result<()> {
    let target = |index| SigElement {
        semantic: "SV_Target".to_owned(),
        index,
        system_value: 64,
        component: ComponentType::Float,
        register: index,
        mask: 15,
        used: 0,
        stream: 0,
    };
    let shader = Shader {
        program: Program {
            stage: Stage::Pixel,
            major: 4,
            minor: 0,
            instructions: Vec::new(),
        },
        inputs: Vec::new(),
        outputs: vec![target(0), target(1)],
    };
    let link = Linkage::default();
    let plain = shader.to_wgsl(1, &link)?;
    let masked = wgsl::translate_straight_alpha(&shader, 1, &link)?;
    assert!(!plain.wgsl.contains("if (output.o0.w"));
    assert!(masked.wgsl.contains("if (output.o0.w == 0.0)"));
    assert!(!masked.wgsl.contains("if (output.o1.w"));
    let module = naga::front::wgsl::parse_str(&masked.wgsl)?;
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::empty(),
    )
    .validate(&module)?;
    Ok(())
}
