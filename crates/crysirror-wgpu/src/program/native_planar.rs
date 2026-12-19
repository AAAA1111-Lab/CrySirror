// SPDX-License-Identifier: MPL-2.0
//! Texture pyramid for the specialized legacy reflection receiver. Its
//! material samples T12 trilinearly, unlike generic PBR's direct planar view.
use crate::Gpu;

const SOURCE:&str=r#"
@group(0) @binding(0) var src:texture_2d<f32>;
@group(0) @binding(1) var linear:sampler;
struct Out {
    @builtin(position) pos:vec4<f32>,
    @location(0) uv:vec2<f32>,
};
@vertex fn vs(@builtin(vertex_index) i:u32)->Out {
    let q=vec2<f32>(f32((i<<1u)&2u),f32(i&2u));
    return Out(vec4<f32>(q*2.-1.,0.,1.),vec2<f32>(q.x,1.-q.y));
}
@fragment fn fs(i:Out)->@location(0) vec4<f32>{
    return textureSampleLevel(src,linear,i.uv,0.);
}
"#;

pub(super) struct PlanarMips {
    layout:wgpu::BindGroupLayout,
    pipeline:wgpu::RenderPipeline,
    sampler:wgpu::Sampler,
    images:Option<(wgpu::Extent3d,wgpu::TextureView,Vec<wgpu::TextureView>)>,
}
impl PlanarMips {
    pub(super) fn new(gpu:&Gpu)->Self {
        let d=&gpu.device;
        let layout=d.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label:Some("legacy planar reflection pyramid"),entries:&[
                wgpu::BindGroupLayoutEntry {binding:0,visibility:wgpu::ShaderStages::FRAGMENT,
                    ty:wgpu::BindingType::Texture{sample_type:wgpu::TextureSampleType::Float{filterable:true},
                        view_dimension:wgpu::TextureViewDimension::D2,multisampled:false},count:None},
                wgpu::BindGroupLayoutEntry {binding:1,visibility:wgpu::ShaderStages::FRAGMENT,
                    ty:wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),count:None},
            ],
        });
        let module=d.create_shader_module(wgpu::ShaderModuleDescriptor{label:Some("legacy planar reflection pyramid"),
            source:wgpu::ShaderSource::Wgsl(SOURCE.into())});
        let pl=d.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor{label:Some("legacy planar mips"),
            bind_group_layouts:&[Some(&layout)],immediate_size:0});
        let pipeline=d.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label:Some("legacy planar reflection mip downsample"),layout:Some(&pl),cache:None,
            vertex:wgpu::VertexState {module:&module,entry_point:Some("vs"),buffers:&[],compilation_options:Default::default()},
            fragment:Some(wgpu::FragmentState{module:&module,entry_point:Some("fs"),
                targets:&[Some(wgpu::TextureFormat::Rgba16Float.into())],compilation_options:Default::default()}),
            primitive:Default::default(),depth_stencil:None,multisample:Default::default(),multiview_mask:None,
        });
        let sampler=d.create_sampler(&wgpu::SamplerDescriptor{label:Some("legacy planar downsample linear"),
            min_filter:wgpu::FilterMode::Linear,mag_filter:wgpu::FilterMode::Linear,..Default::default()});
        Self {layout,pipeline,sampler,images:None}
    }

    pub(super) fn render(&mut self,gpu:&Gpu,encoder:&mut wgpu::CommandEncoder,
        source:&wgpu::TextureView,size:wgpu::Extent3d)->wgpu::TextureView
    {
        let d=&gpu.device;
        if self.images.as_ref().is_none_or(|(s,_,_)|*s!=size){
            let count=size.width.max(size.height).ilog2()+1;
            let tex=d.create_texture(&wgpu::TextureDescriptor{
                label:Some("legacy trilinear planar reflection"),size,mip_level_count:count,sample_count:1,
                dimension:wgpu::TextureDimension::D2,format:wgpu::TextureFormat::Rgba16Float,
                usage:wgpu::TextureUsages::TEXTURE_BINDING|wgpu::TextureUsages::RENDER_ATTACHMENT
                    | if cfg!(test) {wgpu::TextureUsages::COPY_SRC} else {wgpu::TextureUsages::empty()},
                view_formats:&[],
            });
            let full=tex.create_view(&Default::default());
            let mips=(0..count).map(|base_mip_level|tex.create_view(&wgpu::TextureViewDescriptor{
                base_mip_level,mip_level_count:Some(1),..Default::default()
            })).collect();
            self.images=Some((size,full,mips));
        }
        let (_,full,mips)=self.images.as_ref().expect("native mirrored texture and mip views");
        for (mip,target) in mips.iter().enumerate(){
            let previous=if mip==0 {source} else {&mips[mip-1]};
            let bind=d.create_bind_group(&wgpu::BindGroupDescriptor {
                label:Some("legacy planar reflection input mip"),layout:&self.layout,entries:&[
                    wgpu::BindGroupEntry{binding:0,resource:wgpu::BindingResource::TextureView(previous)},
                    wgpu::BindGroupEntry{binding:1,resource:wgpu::BindingResource::Sampler(&self.sampler)},
                ],
            });
            let mut pass=encoder.begin_render_pass(&wgpu::RenderPassDescriptor{
                label:Some("legacy planar reflection mip"),color_attachments:&[Some(wgpu::RenderPassColorAttachment{
                    view:target,resolve_target:None,depth_slice:None,
                    ops:wgpu::Operations{load:wgpu::LoadOp::Clear(wgpu::Color::BLACK),store:wgpu::StoreOp::Store}
                })],depth_stencil_attachment:None,timestamp_writes:None,occlusion_query_set:None,multiview_mask:None,
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0,&bind,&[]);
            pass.draw(0..3,0..1);
        }
        full.clone()
    }
}

#[test]
fn uc1_native_planar_mip_transfer_validates() {
    crate::effect::validate(SOURCE,"legacy planar reflection mip").unwrap();
}

#[test]
#[ignore = "requires actual Metal/Vulkan render and mip texture readback"]
fn uc1_native_planar_mips_retain_mirror_and_downsample() -> anyhow::Result<()> {
    let gpu = pollster::block_on(Gpu::request(&wgpu::Instance::default(),None))?;
    let size=wgpu::Extent3d{width:4,height:4,depth_or_array_layers:1};
    let source=gpu.device.create_texture(&wgpu::TextureDescriptor{
        label:Some("mirror-specific output test"),size,mip_level_count:1,sample_count:1,
        dimension:wgpu::TextureDimension::D2,format:wgpu::TextureFormat::Rgba16Float,
        usage:wgpu::TextureUsages::COPY_DST|wgpu::TextureUsages::TEXTURE_BINDING,view_formats:&[],
    });
    let mut bytes=Vec::new();
    for y in 0..4 { for x in 0..4 {
        for lane in [x as f32,y as f32,(x+y) as f32,1.] {
            bytes.extend(half::f16::from_f32(lane).to_bits().to_le_bytes());
        }
    }}
    gpu.queue.write_texture(source.as_image_copy(),&bytes,wgpu::TexelCopyBufferLayout{
        offset:0,bytes_per_row:Some(32),rows_per_image:Some(4)
    },size);
    let mut e=gpu.device.create_command_encoder(&Default::default());
    let mut plan=PlanarMips::new(&gpu);
    let output=plan.render(&gpu,&mut e,&source.create_view(&Default::default()),size);
    assert_eq!(output.texture().mip_level_count(),3);
    let buf=gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label:Some("mirror top/last mip readback"),size:512,
        usage:wgpu::BufferUsages::COPY_DST|wgpu::BufferUsages::MAP_READ,mapped_at_creation:false,
    });
    for mip in [0,2]{
        let from=wgpu::TexelCopyTextureInfo {
            texture:output.texture(),mip_level:mip,origin:wgpu::Origin3d::ZERO,aspect:wgpu::TextureAspect::All,
        };
        e.copy_texture_to_buffer(from,wgpu::TexelCopyBufferInfo{
            buffer:&buf,layout:wgpu::TexelCopyBufferLayout{
                offset:128*u64::from(mip),bytes_per_row:None,rows_per_image:None
            },
        },wgpu::Extent3d{width:1,height:1,depth_or_array_layers:1});
    }
    gpu.queue.submit([e.finish()]);
    buf.slice(..).map_async(wgpu::MapMode::Read, |_|{});
    gpu.device.poll(wgpu::PollType::wait_indefinitely())?;
    let data=buf.slice(..).get_mapped_range()?;
    let pixel=|start:usize| -> [f32;4] {
        std::array::from_fn(|i|half::f16::from_bits(u16::from_le_bytes(
            data[start+2*i..start+2*i+2].try_into().unwrap())).to_f32())
    };
    assert_eq!(pixel(0),[0.,0.,0.,1.],"keep the real mirrored image at level zero");
    assert_eq!(pixel(256),[1.5,1.5,3.,1.],"full linear pyramid retains mirror average");
    Ok(())
}
