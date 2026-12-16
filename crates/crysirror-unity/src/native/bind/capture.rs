// SPDX-License-Identifier: MPL-2.0
//! The presented frame for scripts: `Texture2D.ReadPixels` with no active
//! RenderTexture and `ScreenCapture.CaptureScreenshot`. The host serves
//! frame captures at its next present, so a read copies the most recent
//! completed capture and requests a newer one; screenshots are written when
//! their capture completes (Unity also writes them at the end of the frame).
use crate::native::{Engine, R, host as error};
use crysirror_core::image_processing::{ImageJob, ImageProcessState};
use crysirror_dotnet::clr::Runtime;
use std::sync::Arc;

#[derive(Default)]
pub(crate) struct Captures {
    requested: bool,
    job: Option<ImageJob>,
    /// Top-down RGBA of the latest completed capture.
    latest: Option<([u32; 2], Arc<[u8]>)>,
    /// Screenshot paths (guest) and super-size factors awaiting a capture.
    screenshots: Vec<(String, u32)>,
    warned: bool,
}

impl Captures {
    /// The latest presented frame (top-down RGBA), and request a newer one.
    pub(crate) fn frame(&mut self) -> Option<([u32; 2], Arc<[u8]>)> {
        self.requested = true;
        self.latest.clone()
    }
    pub(crate) fn screenshot(&mut self, path: String, scale: u32) {
        self.requested = true;
        self.screenshots.push((path, scale.max(1)));
    }
    /// Whether a back-buffer read found no frame yet (reported once).
    pub(crate) fn first_miss(&mut self) -> bool {
        !std::mem::replace(&mut self.warned, true)
    }
}

fn scale_up(size: [u32; 2], rgba: &[u8], k: u32) -> R<([u32; 2], Vec<u8>)> {
    if k <= 1 {
        return Ok((size, rgba.to_vec()));
    }
    let overflow=||error("capture dimensions exceed player image limits");
    let (w,h)=(size[0].checked_mul(k).ok_or_else(overflow)?,size[1].checked_mul(k).ok_or_else(overflow)?);
    let bytes=w.checked_mul(h).and_then(|n|n.checked_mul(4)).ok_or_else(overflow)? as usize;
    let mut out=Vec::new();
    out.try_reserve_exact(bytes).map_err(|_|overflow())?;
    out.resize(bytes,0);
    for y in 0..h {
        for x in 0..w {
            let s = (((y / k) * size[0] + x / k) * 4) as usize;
            let d = ((y * w + x) * 4) as usize;
            out[d..d + 4].copy_from_slice(&rgba[s..s + 4]);
        }
    }
    Ok(([w, h], out))
}

/// Poll the capture in flight, write finished screenshots, and start a
/// requested capture.
pub(crate) fn present(e: &Engine, vm: &mut Runtime, services: &mut dyn crysirror_core::service::HostServices, client: crysirror_core::state::ClientId) -> R<()> {
    let mut c = e.captures.lock().map_err(|_| error("capture lock"))?;
    if let Some(job) = c.job.as_mut() {
        match job.poll().map_err(|err| error(format!("frame capture: {err}")))? {
            ImageProcessState::Pending => {}
            ImageProcessState::Ready(image) => {
                c.job = None;
                let frame = (image.size(), image.rgba());
                for (path, scale) in std::mem::take(&mut c.screenshots) {
                    let (size, rgba) = scale_up(frame.0, &frame.1, scale)?;
                    let png = crysirror_image::encode_png(&crysirror_image::ImageSurface { width: size[0], height: size[1], rgba }).map_err(|err| error(format!("screenshot {path}: {err}")))?;
                    // A refused write (read-only install folder) is reported, as
                    // Unity logs a failed screenshot without an exception.
                    match vm.host_file_system() {
                        Some(fs) => {
                            if let Err(err) = fs.write(&fs.full_path(&path), &png) {
                                e.warn(format!("ScreenCapture.CaptureScreenshot({path}): {err}"));
                            }
                        }
                        None => e.warn(format!("ScreenCapture.CaptureScreenshot({path}): no guest file system")),
                    }
                }
                c.latest = Some(frame);
            }
            ImageProcessState::Failed(err) => {
                c.job = None;
                e.warn(format!("frame capture failed: {err}"));
            }
        }
    }
    if c.requested && c.job.is_none() {
        c.requested = false;
        c.job = Some(services.begin_frame_capture(client).map_err(|err| error(format!("frame capture: {err}")))?);
    }
    Ok(())
}
fn capture_texture(
    e: &Engine,
    vm: &mut Runtime,
    scale: u32,
) -> R<Option<crysirror_dotnet::clr::Value>> {
    use crysirror_dotnet::clr::Value;
    let Some((size, bytes)) = e.captures.lock().map_err(|_| error("capture lock"))?.frame()
    else {
        e.warn("CaptureScreenshotAsTexture waiting for first completed present");
        return Ok(Some(Value::Null));
    };
    let (size, rgba) = scale_up(size, &bytes, scale)?;
    let wrapper = Value::Object(vm.new_object(&e.managed_type(vm, "UnityEngine.Texture2D")?)?);
    let id = super::material::create_texture(e, vm, &wrapper, size[0] as i32, size[1] as i32, 4)?;
    let mut gfx = e.gfx()?;
    let revision = gfx.revision();
    gfx.textures.insert(id, crate::native::gfx::Pixels {
        width: size[0], height: size[1], rgba: rgba.into(), revision,
    });
    gfx.texture_updated(id);
    Ok(Some(wrapper))
}

pub(super) fn install(vm: &mut Runtime, e: &crate::native::Shared) {
    const TY: &str = "UnityEngine.ScreenCapture";
    const NAME: &str = "CaptureScreenshotAsTexture";
    if e.unity_version == "2017.4.24f1" {
        // EC 2017.4.24f1 registers the one-argument native callback at
        // RVA 0xb4cb80. The capture at 0x9af280 scales only when superSize > 1.
        super::on(vm, e, TY, &[NAME], 1, true, |e, vm, a| {
            capture_texture(e, vm, a[0].as_i32()?.max(1) as u32)
        });
    }
    super::on(vm, e, TY, &[NAME], 2, true, |e, vm, a| {
        let scale = u32::try_from(a[0].as_i32()?).ok().filter(|&n| n > 0)
            .ok_or_else(|| error("superSize must be positive"))?;
        let eye = a[1].as_i32()?;
        if !(1..=3).contains(&eye) {
            return Err(error("unknown stereo capture mode"));
        }
        // Non-stereo player: the left and right views share a backbuffer.
        capture_texture(e, vm, scale)
    });
}

#[test]
#[ignore = "requires the original EC 2017.4.24f1 modules in UNITY_MODULES_2017"]
fn installed_ec_capture_screenshot_as_texture() -> anyhow::Result<()> {
    use crysirror_dotnet::clr::Value;
    let Ok(dir) = std::env::var("UNITY_MODULES_2017") else {
        anyhow::bail!("set UNITY_MODULES_2017 to the original EC Managed folder");
    };
    let dir = std::path::Path::new(&dir);
    let mut vm = Runtime::with_game_config(Default::default());
    vm.load_assembly(&std::fs::read(dir.join("mscorlib.dll"))?)?;
    vm.load_assembly(&std::fs::read(dir.join("UnityEngine.CoreModule.dll"))?)?;
    let screen = vm.load_assembly(&std::fs::read(dir.join("UnityEngine.ScreenCaptureModule.dll"))?)?;
    let e = crate::native::session::empty_engine("2017.4.24f1", [2, 1]);
    install(&mut vm, &e);
    let h = vm.find_method(screen, "UnityEngine.ScreenCapture", "CaptureScreenshotAsTexture", 1)?;
    assert!(matches!(vm.invoke(h.clone(), &[Value::I32(1)])?, Some(Value::Null)));
    assert!(e.captures.lock().unwrap().requested);
    let px = [255, 32, 48, 255, 21, 245, 122, 84];
    e.captures.lock().unwrap().latest = Some(([2, 1], Arc::from(px)));
    for scale in [0, 1, 2] {
        let texture = vm.invoke(h.clone(), &[Value::I32(scale)])?.expect("capture Texture2D");
        let k = scale.max(1) as u32;
        let id = e.world()?.id(&texture)?;
        let gfx = e.gfx()?;
        let pixels = gfx.textures.get(&id).expect("texture is readable");
        assert_eq!([pixels.width, pixels.height], [2 * k, k]);
        let row = if k == 1 { px.to_vec() } else { [px[..4].repeat(2), px[4..].repeat(2)].concat() };
        assert_eq!(pixels.rgba.as_ref(), row.repeat(k as usize));
    }
    Ok(())
}

#[test]
fn scaled_backbuffer() -> anyhow::Result<()>{
    let (_,p)=scale_up([2,1],&[1,2,3,4,5,6,7,8],2)?;
    assert_eq!(p.len(),32);
    assert_eq!(&p[..8],&[1,2,3,4,1,2,3,4]);
    assert_eq!(&p[16..],&p[..16]);
    assert!(scale_up([2,1],&[0;8],u32::MAX).is_err());
    Ok(())
}
