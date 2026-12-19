// SPDX-License-Identifier: MPL-2.0
//! Bridge normalized camera depth to the stock UC1 post motion sampler
//! format. It is separate from the water receiver's metric W input.
use crate::Gpu;
const SHADER: &str = include_str!("native_motion_depth.wgsl");
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

pub(crate) struct MotionDepth {
    pipe: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    target: Option<(wgpu::Extent3d,wgpu::TextureView)>,
}

impl MotionDepth {
    pub(crate) fn new(gpu: &Gpu) -> Self {
        let d=&gpu.device;
        let layout=d.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor{
            label:Some("UC1 post depth source"),
            entries:&[wgpu::BindGroupLayoutEntry {
                binding:0,visibility:wgpu::ShaderStages::FRAGMENT,count:None,
                ty:wgpu::BindingType::Texture {
                    sample_type:wgpu::TextureSampleType::Depth,
                    view_dimension:wgpu::TextureViewDimension::D2,multisampled:false,
                },
            }],
        });
        let pipeline_layout=d.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor{
            label:Some("UC1 post depth transfer"),bind_group_layouts:&[Some(&layout)],immediate_size:0,
        });
        let shader=d.create_shader_module(wgpu::ShaderModuleDescriptor {
            label:Some("UC1 RG_A post depth"),source:wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let pipe=d.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label:Some("UC1 post depth transfer"),layout:Some(&pipeline_layout),cache:None,
            vertex:wgpu::VertexState{module:&shader,entry_point:Some("vs_main"),buffers:&[],compilation_options:Default::default()},
            fragment:Some(wgpu::FragmentState{module:&shader,entry_point:Some("fs_main"),targets:&[Some(FORMAT.into())],compilation_options:Default::default()}),
            primitive:Default::default(),depth_stencil:None,multisample:Default::default(),multiview_mask:None,
        });
        Self{pipe,layout,target:None}
    }

    pub(crate) fn encode(&mut self,gpu:&Gpu,encoder:&mut wgpu::CommandEncoder,depth:&wgpu::TextureView,
        size:wgpu::Extent3d)->wgpu::TextureView
    {
        let d=&gpu.device;
        if self.target.as_ref().is_none_or(|(prior,_)|*prior!=size){
            let texture=d.create_texture(&wgpu::TextureDescriptor{
                label:Some("UC1 A/R/G D24 sampler image"),size,mip_level_count:1,sample_count:1,
                dimension:wgpu::TextureDimension::D2,format:FORMAT,
                usage:wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING |
                    if cfg!(test){wgpu::TextureUsages::COPY_SRC}else{wgpu::TextureUsages::empty()},
                view_formats:&[],
            });
            self.target=Some((size,texture.create_view(&Default::default())));
        }
        let (_,output)=self.target.as_ref().expect("allocated post depth");
        let bind=d.create_bind_group(&wgpu::BindGroupDescriptor {
            label:Some("UC1 post depth input"),layout:&self.layout,
            entries:&[wgpu::BindGroupEntry{binding:0,resource:wgpu::BindingResource::TextureView(depth)}],
        });
        let mut pass=encoder.begin_render_pass(&wgpu::RenderPassDescriptor{
            label:Some("Transfer opaque depth to original UC1 post ABI"),
            color_attachments:&[Some(wgpu::RenderPassColorAttachment{
                view:output,depth_slice:None,resolve_target:None,
                ops:wgpu::Operations{load:wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),store:wgpu::StoreOp::Store},
            })],
            depth_stencil_attachment:None,timestamp_writes:None,occlusion_query_set:None,multiview_mask:None,
        });
        pass.set_pipeline(&self.pipe);
        pass.set_bind_group(0,&bind,&[]);
        pass.draw(0..3,0..1);
        output.clone()
    }
}

#[test]
fn uc1_post_depth_bridge_wgsl_validates() {
    crate::effect::validate(SHADER, "UC1 post depth transfer").unwrap();
}

#[test]
#[ignore = "reads native GPU post-depth attachment"]
fn uc1_post_depth_metal_preserves_the_stock_byte_lanes()->anyhow::Result<()> {
    let instance=wgpu::Instance::default();
    let gpu=pollster::block_on(Gpu::request(&instance,None))?;
    let size=wgpu::Extent3d{width:2,height:2,depth_or_array_layers:1};
    let depth=gpu.device.create_texture(&wgpu::TextureDescriptor {
        label:Some("test current opaque depth"),dimension:wgpu::TextureDimension::D2,size,sample_count:1,mip_level_count:1,
        format:wgpu::TextureFormat::Depth32Float,usage:wgpu::TextureUsages::TEXTURE_BINDING|wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats:&[],
    }).create_view(&Default::default());
    let read=gpu.device.create_buffer(&wgpu::BufferDescriptor{label:None,size:4*512,
        usage:wgpu::BufferUsages::MAP_READ|wgpu::BufferUsages::COPY_DST,mapped_at_creation:false});
    let mut bridge=MotionDepth::new(&gpu);
    let mut commands=gpu.device.create_command_encoder(&Default::default());

    // The integer and the expected byte lanes come from the original
    // FP texel decode, independently of the WGSL packing implementation.
    let source=[(0.,[0,0,0,0]),(0x123456 as f32/16777215.,[0x34,0x56,0,0x12]),
        (0x7fffee as f32/16777215.,[0xff,0xee,0,0x7f]),(1.,[255,255,0,255])];
    for (i,(normalized,_)) in source.iter().enumerate() {
        drop(commands.begin_render_pass(&wgpu::RenderPassDescriptor {
            label:None,color_attachments:&[],timestamp_writes:None,occlusion_query_set:None,multiview_mask:None,
            depth_stencil_attachment:Some(wgpu::RenderPassDepthStencilAttachment{
                view:&depth,depth_ops:Some(wgpu::Operations{load:wgpu::LoadOp::Clear(*normalized),
                    store:wgpu::StoreOp::Store}),stencil_ops:None,
            }),
        }));
        let target=bridge.encode(&gpu,&mut commands,&depth,size);
        commands.copy_texture_to_buffer(target.texture().as_image_copy(),wgpu::TexelCopyBufferInfo{
            buffer:&read,layout:wgpu::TexelCopyBufferLayout{offset:512*i as u64,bytes_per_row:Some(256),rows_per_image:Some(2)},
        },size);
    }
    gpu.queue.submit([commands.finish()]);
    read.slice(..).map_async(wgpu::MapMode::Read,|_|{});
    gpu.device.poll(wgpu::PollType::wait_indefinitely())?;
    let data=read.slice(..).get_mapped_range()?;
    for (i,(_,want)) in source.into_iter().enumerate() {
        for at in [0,4,256,260] {assert_eq!(data[i*512+at..i*512+at+4],want);}
    }
    eprintln!("stock post motion depth A/R/G passed for all four GPU source depths");
    Ok(())
}
