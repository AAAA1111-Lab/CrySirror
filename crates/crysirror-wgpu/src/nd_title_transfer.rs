// SPDX-License-Identifier: MPL-2.0
//! BCAS20097 default one-dimensional RT141 output transfer, not a native
//! RT140 reconstruction, colour grade or a display HDR mode.
use crysirror_scene::{
    model::Camera,
    view::{Environment, OutputTransfer, Tonemap},
};

pub(crate) fn eligible(
    env: &Environment,
    camera: &Camera,
    canvas: [u32; 2],
    output: wgpu::TextureFormat,
    photo_alpha: bool,
) -> bool {
    canvas == [1280, 720]
        && env.nd_title_sdr_camera.as_ref() == Some(camera)
        && matches!(
            output,
            wgpu::TextureFormat::Rgba8UnormSrgb | wgpu::TextureFormat::Bgra8UnormSrgb
        )
        && env.tonemap == Tonemap::Filmic
        && env.output_transfer == OutputTransfer::Srgb
        && !photo_alpha
        && env.auto_exposure.is_none()
        && env.color_lut.is_none()
        && env.smaa.is_none()
}

fn default_byte(i: usize) -> u8 {
    // 7808B0 with c9230's display controls (50, 100, 0).
    // The default exponent is exactly 1; 7809C0 stores trunc(SDR * 256).
    let x = i as f32 * (1. / 8192.);
    let y = if x <= 0.0031308 {
        x * 12.92
    } else {
        x.powf(1. / 2.4).mul_add(1.055, -0.055)
    };
    (y * 256.) as u8
}

pub(crate) fn upload(device: &wgpu::Device, queue: &wgpu::Queue) -> wgpu::TextureView {
    let size = wgpu::Extent3d {
        width: 256,
        height: 32,
        depth_or_array_layers: 1,
    };
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("ND retail title SDR display bytes"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::R8Unorm,
        usage: wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    let bytes: [u8; 8192] = std::array::from_fn(default_byte);
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: &texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        &bytes,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(256),
            rows_per_image: Some(32),
        },
        size,
    );
    texture.create_view(&Default::default())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn camera() -> Camera {
        Camera {
            eye: [1., 2., 3.],
            target: [1., 2., 4.],
            up: [0., 1., 0.],
            fov_y_degrees: 40.,
            near: 0.1,
            far: 20_000.,
            orthographic: None,
        }
    }

    #[test]
    fn nd_title_transfer_is_not_a_default_or_rgb_cube() {
        let cam = camera();
        let mut env = Environment {
            tonemap: Tonemap::Filmic,
            ..Environment::default()
        };
        let fmt = wgpu::TextureFormat::Bgra8UnormSrgb;
        let wh = [1280, 720];
        assert!(!eligible(&env, &cam, wh, fmt, false));
        env.nd_title_sdr_camera = Some(cam.clone());
        assert!(eligible(&env, &cam, wh, fmt, false));
        let mut wrong = cam.clone();
        wrong.eye[1] += 0.14;
        assert!(!eligible(&env, &wrong, wh, fmt, false));
        assert!(!eligible(&env, &cam, wh, fmt, true));
        assert!(!eligible(
            &env,
            &cam,
            wh,
            wgpu::TextureFormat::Rgba16Float,
            false
        ));
        assert!(!eligible(&env, &cam, [1920, 1080], fmt, false));
        env.tonemap = Tonemap::Aces;
        assert!(!eligible(&env, &cam, wh, fmt, false));
        env.tonemap = Tonemap::Filmic;
        env.output_transfer = OutputTransfer::None;
        assert!(!eligible(&env, &cam, wh, fmt, false));
        env.output_transfer = OutputTransfer::Srgb;
        env.color_lut = Some(crysirror_scene::view::ColorLut {
            texture: "cube.png".into(),
            contribution: 1.,
        });
        assert!(!eligible(&env, &cam, wh, fmt, false));
        env.color_lut = None;
        assert!(eligible(&env, &cam, wh, fmt, false));
        env.nd_title_sdr_camera = None;
        assert!(!eligible(&env, &cam, wh, fmt, false));
    }

    #[test]
    fn nd_title_transfer_world_camera_and_environment_replacement() {
        use crysirror_core::state::ClientId;
        use crysirror_scene::{World, WorldCommand};
        use serde_json::json;
        let title_camera = camera();
        let fmt = wgpu::TextureFormat::Rgba8UnormSrgb;
        let wh = [1280, 720];
        let mut world = World::default();
        let owner = ClientId(1);
        let title: Vec<WorldCommand> = serde_json::from_value(json!([
            {"op": "set_environment", "environment": {
                "tonemap":"filmic", "nd_title_sdr_camera": &title_camera
            }},
            {"op": "set_camera", "camera": &title_camera}
        ]))
        .unwrap();
        world.apply_batch(owner, &title).unwrap();
        let scene = world.pbr_scene(None).unwrap().unwrap();
        assert!(eligible(&scene.environment, &scene.camera, wh, fmt, false));

        let mut other = title_camera.clone();
        other.target[0] += 1.;
        world
            .apply_batch(owner, &[WorldCommand::SetCamera { camera: other }])
            .unwrap();
        let scene = world.pbr_scene(None).unwrap().unwrap();
        assert!(!eligible(&scene.environment, &scene.camera, wh, fmt, false));

        let replacement: WorldCommand = serde_json::from_value(json!({
            "op":"set_environment", "environment":{"tonemap":"filmic"}
        }))
        .unwrap();
        world
            .apply_batch(
                owner,
                &[
                    replacement,
                    WorldCommand::SetCamera {
                        camera: title_camera,
                    },
                ],
            )
            .unwrap();
        let scene = world.pbr_scene(None).unwrap().unwrap();
        assert!(scene.environment.nd_title_sdr_camera.is_none());
        assert!(!eligible(&scene.environment, &scene.camera, wh, fmt, false));
        assert!(
            serde_json::to_value(&scene.environment)
                .unwrap()
                .get("nd_title_sdr_camera")
                .is_none()
        );
    }

    #[test]
    fn nd_title_transfer_native_truncation_and_srgb_view_pair() {
        assert_eq!(
            [0, 2, 4, 26, 1474, 4095, 8191].map(default_byte),
            [0, 0, 1, 10, 118, 188, 255]
        );
        for code in 0..=255 {
            let e = code as f32 / 255.;
            let x = if e <= 0.04045 {
                e / 12.92
            } else {
                ((e + 0.055) / 1.055).powf(2.4)
            };
            let round_trip = if x <= 0.0031308 {
                x * 12.92
            } else {
                1.055 * x.powf(1. / 2.4) - 0.055
            };
            assert_eq!((round_trip * 255.).round() as u8, code);
        }
    }
}
