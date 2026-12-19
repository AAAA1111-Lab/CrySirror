// SPDX-License-Identifier: MPL-2.0
//! Indexed, full-screen retail UC1 post passes. The caller supplies
//! original-program translations and the owning renderer's attachments;
//! this layer does not choose a camera mode or invent a missing history.
use crate::Gpu;
use anyhow::{Result, ensure};
use wgpu::util::DeviceExt;

pub(crate) type MotionConstants = [[f32; 4]; 19];
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

pub(crate) struct MotionStages {
    fullscreen: wgpu::Buffer,
    nearest: wgpu::Sampler,
    linear: wgpu::Sampler,
    produce: Stage,
    merge: Stage,
    copy: Stage,
    gather: Stage,
    extent: Option<([u32; 2], [wgpu::TextureView; 3])>,
}
struct Stage {
    pipe: wgpu::RenderPipeline,
    vertex: wgpu::BindGroup,
    layout: wgpu::BindGroupLayout,
    inputs: u8,
    has_constants: bool,
}

impl MotionStages {
    /// 0x60 ordinary coordinates, 0x62 native history merge, 0x63 native
    /// history copy, 0x64 stock color gather. Chase uses a different owner.
    pub(crate) fn new(gpu: &Gpu, wgsl: [&str; 4]) -> Result<Self> {
        let d=&gpu.device;
        let fullscreen=d.create_buffer_init(&wgpu::util::BufferInitDescriptor{
            label: Some("UC1 post triangle UV stream"),
            contents: bytemuck::cast_slice(&[[0f32,1.],[2.,1.],[0.,-1.]]),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let projection=d.create_buffer_init(&wgpu::util::BufferInitDescriptor{
            label: Some("UC1 PpScreenMatrix UV to host presentation raster"),
            contents: bytemuck::cast_slice(&[2f32,0.,0.,0.,0.,-2.,0.,0.,0.,0.,1.,0.,-1.,1.,0.,1.]),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let sampler=|filter|d.create_sampler(&wgpu::SamplerDescriptor{
            label:Some("UC1 post sampler"),
            address_mode_u:wgpu::AddressMode::ClampToEdge,
            address_mode_v:wgpu::AddressMode::ClampToEdge,
            min_filter:filter,mag_filter:filter,..Default::default()
        });
        let make=|name,source,inputs,constants|Stage::new(d,&projection,name,source,inputs,constants);
        let [a,b,c,dg]=wgsl;
        Ok(Self{
            produce:make("UC1 ordinary 0x60",a,0b01,true)?,
            merge:make("UC1 history merge 0x62",b,0b11,false)?,
            copy:make("UC1 history copy 0x63",c,0b10,false)?,
            gather:make("UC1 history color 0x64",dg,0b11,true)?,
            nearest:sampler(wgpu::FilterMode::Nearest),linear:sampler(wgpu::FilterMode::Linear),
            fullscreen,extent:None,
        })
    }

    /// Execute the attested pass shape, without a final frame composition.
    /// Texture T1 for history is the caller-owned sampler view of the
    /// prior BA vector produced by the original post attachment schedule.
    pub(crate) fn encode(
        &mut self,gpu:&Gpu,enc:&mut wgpu::CommandEncoder,size:[u32;2],
        rgba_depth:&wgpu::TextureView,hdr:&wgpu::TextureView,previous_ba:&wgpu::TextureView,
        current:Option<&MotionConstants>,gather_constants:&MotionConstants,
    )->Result<wgpu::TextureView> {
        let d=&gpu.device;
        ensure!(size.iter().all(|&x|x>0),"invalid UC1 motion extent");
        if self.extent.as_ref().is_none_or(|(old,_)|*old!=size) {
            let make=|name|d.create_texture(&wgpu::TextureDescriptor{
                label:Some(name),size:wgpu::Extent3d{width:size[0],height:size[1],depth_or_array_layers:1},
                mip_level_count:1,sample_count:1,dimension:wgpu::TextureDimension::D2,format:FORMAT,
                usage:wgpu::TextureUsages::RENDER_ATTACHMENT|wgpu::TextureUsages::TEXTURE_BINDING|
                    if cfg!(test){wgpu::TextureUsages::COPY_SRC}else{wgpu::TextureUsages::empty()},
                view_formats:&[],
            }).create_view(&Default::default());
            self.extent=Some((size,[make("UC1 slot 16 coordinates"),make("UC1 slot 17 SV history"),
                make("UC1 stock motion RGB intermediate")]));
        }
        let [coordinates,history,color]=&self.extent.as_ref().expect("allocated UC1 motion slots").1;
        let draw=|enc:&mut wgpu::CommandEncoder,stage:&Stage,dst,inputs,constants|{
            stage.draw(d,enc,&self.fullscreen,dst,inputs,constants)
        };
        if let Some(current)=current {
            draw(enc,&self.produce,coordinates,[Some((rgba_depth,&self.nearest)),None],Some(current))?;
            draw(enc,&self.merge,history,[Some((coordinates,&self.nearest)),Some((previous_ba,&self.nearest))],None)?;
        }else{
            draw(enc,&self.copy,history,[None,Some((previous_ba,&self.nearest))],None)?;
        }
        draw(enc,&self.gather,color,[Some((hdr,&self.linear)),Some((history,&self.nearest))],Some(gather_constants))?;
        Ok(color.clone())
    }
}

impl Stage {
    fn new(d:&wgpu::Device,projection:&wgpu::Buffer,name:&str,source:&str,inputs:u8,has_constants:bool)->Result<Self>{
        let parsed=naga::front::wgsl::parse_str(source)
            .map_err(|err|anyhow::anyhow!("{name}: {}",err.emit_to_string(source)))?;
        naga::valid::Validator::new(naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::SHADER_FLOAT16_IN_FLOAT32)
            .validate(&parsed).map_err(|err|anyhow::anyhow!("{name}: {}",err.emit_to_string(source)))?;
        let module=d.create_shader_module(wgpu::ShaderModuleDescriptor{
            label:Some(name),source:wgpu::ShaderSource::Wgsl(source.into()),
        });
        let attrs=wgpu::vertex_attr_array![1=>Float32x2];
        let pipe=d.create_render_pipeline(&wgpu::RenderPipelineDescriptor{
            label:Some(name),layout:None,cache:None,
            vertex:wgpu::VertexState{module:&module,entry_point:Some("vs_main"),
                buffers:&[Some(wgpu::VertexBufferLayout{array_stride:8,step_mode:wgpu::VertexStepMode::Vertex,attributes:&attrs})],
                compilation_options:Default::default()},
            fragment:Some(wgpu::FragmentState{module:&module,entry_point:Some("fs_main"),
                targets:&[Some(FORMAT.into())],compilation_options:Default::default()}),
            primitive:Default::default(),depth_stencil:None,multisample:Default::default(),multiview_mask:None,
        });
        let vertex=d.create_bind_group(&wgpu::BindGroupDescriptor{
            label:Some(name),layout:&pipe.get_bind_group_layout(0),
            entries:&[wgpu::BindGroupEntry{binding:0,resource:projection.as_entire_binding()}],
        });
        let layout=pipe.get_bind_group_layout(1);
        Ok(Self{pipe,vertex,layout,inputs,has_constants})
    }

    fn draw(&self,d:&wgpu::Device,enc:&mut wgpu::CommandEncoder,vertices:&wgpu::Buffer,out:&wgpu::TextureView,
        inputs:[Option<(&wgpu::TextureView,&wgpu::Sampler)>;2],constants:Option<&MotionConstants>)->Result<()> {
        ensure!(constants.is_some()==self.has_constants,"wrong UC1 motion constants");
        let uniform=constants.map(|c|d.create_buffer_init(&wgpu::util::BufferInitDescriptor{
            label:Some("original UC1 post FP slots"),contents:bytemuck::cast_slice(c),usage:wgpu::BufferUsages::UNIFORM,
        }));
        let mut bindings=Vec::new();
        if let Some(ref uniform)=uniform {
            bindings.push(wgpu::BindGroupEntry{binding:0,resource:uniform.as_entire_binding()});
        }
        for (i,pair) in inputs.into_iter().enumerate() {
            ensure!(pair.is_some()==(self.inputs&(1<<i)!=0),"wrong UC1 motion T{i} ownership");
            if let Some((view,sampler))=pair {
                let b=1+2*i as u32;
                bindings.push(wgpu::BindGroupEntry{binding:b,resource:wgpu::BindingResource::TextureView(view)});
                bindings.push(wgpu::BindGroupEntry{binding:b+1,resource:wgpu::BindingResource::Sampler(sampler)});
            }
        }
        let fragment=d.create_bind_group(&wgpu::BindGroupDescriptor{label:None,layout:&self.layout,entries:&bindings});
        let mut pass=enc.begin_render_pass(&wgpu::RenderPassDescriptor{
            label:Some("Original UC1 motion intermediate"),
            color_attachments:&[Some(wgpu::RenderPassColorAttachment{
                view:out,depth_slice:None,resolve_target:None,
                ops:wgpu::Operations{load:wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),store:wgpu::StoreOp::Store},
            })],
            depth_stencil_attachment:None,timestamp_writes:None,occlusion_query_set:None,multiview_mask:None,
        });
        pass.set_pipeline(&self.pipe);
        pass.set_bind_group(0,&self.vertex,&[]);
        pass.set_bind_group(1,&fragment,&[]);
        pass.set_vertex_buffer(0,vertices.slice(..));
        pass.draw(0..3,0..1);
        Ok(())
    }
}

#[test]
#[ignore = "reads GPU motion intermediates, requires WGSL translated from the installed retail material"]
fn uc1_retail_motion_stages_metal_receipt()->Result<()> {
    use crate::program::native_motion_depth::MotionDepth;
    use anyhow::Context;
    let path=std::path::PathBuf::from(std::env::var_os("ND_UC1_POST_SHADER_WITNESS")
        .context("directory containing the translated 60/62/63/64 WGSL from retail post.pak")?);
    let shaders=[0x60,0x62,0x63,0x64].map(|n|std::fs::read_to_string(path.join(format!("post-{n:02x}.wgsl"))));
    let [a,b,c,dg]=shaders;
    let (a,b,c,dg)=(a?,b?,c?,dg?);
    let instance=wgpu::Instance::default();
    let gpu=pollster::block_on(Gpu::request(&instance,None))?;
    let mut stages=MotionStages::new(&gpu,[&a,&b,&c,&dg])?;
    let size=wgpu::Extent3d{width:16,height:8,depth_or_array_layers:1};
    let view=|f,w|gpu.device.create_texture(&wgpu::TextureDescriptor{
        label:None,size,mip_level_count:1,sample_count:1,dimension:wgpu::TextureDimension::D2,
        format:f,usage:wgpu::TextureUsages::TEXTURE_BINDING|w,view_formats:&[],
    }).create_view(&Default::default());
    let raw=view(wgpu::TextureFormat::Depth32Float,wgpu::TextureUsages::RENDER_ATTACHMENT);
    let src=view(wgpu::TextureFormat::Rgba8Unorm,wgpu::TextureUsages::COPY_DST);
    let previous=view(FORMAT,wgpu::TextureUsages::COPY_DST);
    let cold=view(FORMAT,wgpu::TextureUsages::COPY_DST);
    let stripe=(0..128).flat_map(|i|{let a=if i%16==8{255}else{0};[a,a,a,255]}).collect::<Vec<_>>();
    let temporal=|v:u16|(0..128).flat_map(|_|[0u16,0,v,0].into_iter().flat_map(u16::to_le_bytes)).collect::<Vec<_>>();
    for (out,bytes,pitch) in [(&src,stripe,64),(&previous,temporal(0x4800),128),(&cold,temporal(0),128)] {
        gpu.queue.write_texture(out.texture().as_image_copy(),&bytes,wgpu::TexelCopyBufferLayout{
            offset:0,bytes_per_row:Some(pitch),rows_per_image:Some(8),
        },size);
    }
    let mut encoder=gpu.device.create_command_encoder(&Default::default());
    drop(encoder.begin_render_pass(&wgpu::RenderPassDescriptor{
        label:None,color_attachments:&[],timestamp_writes:None,occlusion_query_set:None,multiview_mask:None,
        depth_stencil_attachment:Some(wgpu::RenderPassDepthStencilAttachment{
            view:&raw,depth_ops:Some(wgpu::Operations{load:wgpu::LoadOp::Clear(0.95),store:wgpu::StoreOp::Store}),
            stencil_ops:None,
        }),
    }));
    let mut depth=MotionDepth::new(&gpu);
    let packed=depth.encode(&gpu,&mut encoder,&raw,size);
    let mut current=[[0f32;4];19];
    current[..10].copy_from_slice(&[
        [1.,-0.5,0.,0.],[1.,0.,0.,0.],[0.,1.,0.,0.],[0.,0.,-1.,0.],
        [1.,0.,0.,2.5],[0.,1.,0.,0.],[0.,0.,-1.,0.],
        [1./16.,1./8.,16.,8.],[1.,1.,0.,0.],[0.,0.,1.,0.]
    ]);
    let mut gather=[[0f32;4];19];
    gather[0]=[1./16.,1./8.,0.,0.];gather[1]=[1./16.,1./8.,16.,8.];
    const BYTES_PER_IMAGE:u64=2048;
    let read=gpu.device.create_buffer(&wgpu::BufferDescriptor{
        label:None,size:BYTES_PER_IMAGE*5,mapped_at_creation:false,
        usage:wgpu::BufferUsages::COPY_DST|wgpu::BufferUsages::MAP_READ,
    });
    let copy=|enc:&mut wgpu::CommandEncoder,view:&wgpu::TextureView,i|{
        enc.copy_texture_to_buffer(view.texture().as_image_copy(),
            wgpu::TexelCopyBufferInfo{buffer:&read,layout:wgpu::TexelCopyBufferLayout{
                offset:BYTES_PER_IMAGE*i,bytes_per_row:Some(256),rows_per_image:Some(8),
            }},size);
    };
    for (i,(old,new)) in [(&cold,None),(&previous,None),(&previous,Some(&current))].into_iter().enumerate() {
        let out=stages.encode(&gpu,&mut encoder,[16,8],&packed,&src,old,new,&gather)?;
        copy(&mut encoder,&out,i as u64);
    }
    let [coordinate,history,_]=&stages.extent.as_ref().unwrap().1;
    copy(&mut encoder,coordinate,3);copy(&mut encoder,history,4);
    gpu.queue.submit([encoder.finish()]);read.slice(..).map_async(wgpu::MapMode::Read,|_|{});
    gpu.device.poll(wgpu::PollType::wait_indefinitely())?;
    let contents=read.slice(..).get_mapped_range()?;
    let pixel=|i:usize,x:usize,ch:usize|{
        let p=i*BYTES_PER_IMAGE as usize+4*256+x*8+ch*2;
        u16::from_le_bytes(contents[p..p+2].try_into().unwrap())
    };
    let row=|i|(0..16).map(|x|pixel(i,x,0)).collect::<Vec<_>>();
    let (cold,warm,live)=(row(0),row(1),row(2));
    assert_eq!(cold[8],0x3c00);assert_eq!(cold.iter().filter(|&&v|v!=0).count(),1);
    assert_eq!(pixel(3,8,0),0x4400,"ordinary depth + projected motion ~4px");
    assert_eq!(pixel(3,8,1),0,"zero vertical movement");
    assert_eq!(pixel(4,8,0),0x4600,"new 4px coordinate + quarter of previous 8px");
    assert_eq!(pixel(4,8,2),0x4600,"history stores actual 6px magnitude");
    assert!(warm[9]>0 && live[11]>0 && warm[11]==0);
    eprintln!("retail UC1 {:?}: zero={cold:x?}; copy 2px={warm:x?}; merge 6px={live:x?}",gpu.adapter.get_info().backend);
    Ok(())
}
