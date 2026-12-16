// SPDX-License-Identifier: MPL-2.0
//! Original Unity 2021 Windows AMD64 JobsUtility compiler-mode setter.
//! The IL2CPP wrapper lazily resolves one supported name. Represent its
//! callable cache with an owning-domain CLR handle, not a guest VA.
use crate::{burst_delegate::{executable,helper_target},code::Architecture,native_image::ImageRuntime,types::RegisteredTypes};
use anyhow::{Context,Result,ensure};
use std::sync::{Arc,atomic::{AtomicBool,Ordering}};

const NAME:&[u8]=b"Unity.Jobs.LowLevel.Unsafe.JobsUtility::set_JobCompilerEnabled(System.Boolean)\0";

pub(crate) struct JobCompilerMode {
    enabled: Arc<AtomicBool>,
    setter: Option<(u32,crate::clr::MethodHandle)>,
}
impl Default for JobCompilerMode {
    fn default()->Self{
        Self{enabled:Arc::new(AtomicBool::new(true)),setter:None}
    }
}

fn verified_setter(types:&RegisteredTypes, rva:u32)->Result<Option<u32>>{
    if types.metadata.version()!=29 || types.arch!=Architecture::Amd64 {return Ok(None)}
    let pe=&types.pe;
    let b=executable(pe,rva,46)?;
    if !b.starts_with(&[0x48,0x8b,0x05]) || b[7..15]!=[0x48,0x85,0xc0,0x75,0x1c,0x48,0x8d,0x0d]
        || b[19]!=0xe8 || b[24..29]!=[0x48,0x85,0xc0,0x0f,0x84]
        || b[33..36]!=[0x48,0x89,0x05] || b[40..]!=[0x40,0x0f,0xb6,0xcf,0xff,0xd0] {
        return Ok(None)
    }
    let name=helper_target(pe,rva+12,&[0x48,0x8d,0x0d])?;
    if pe.rva_slice(name,NAME.len())?!=NAME {return Ok(None)}
    let cache=helper_target(pe,rva,&[0x48,0x8b,0x05])?;
    ensure!(cache.is_multiple_of(8) && cache==helper_target(pe,rva+33,&[0x48,0x89,0x05])?,
        "v29 JobsUtility cache must use one aligned cell");
    let data=pe.sections().iter().find(|s|s.characteristics&0xa000_0000==0x8000_0000
        && cache>=s.rva && cache.checked_sub(s.rva).and_then(|n|n.checked_add(8)).is_some_and(|z|z<=s.virtual_size.max(s.file_size)))
        .context("v29 JobsUtility cache is outside writable data")?;
    ensure!(cache-data.rva>=data.file_size || pe.rva_slice(cache,8)?==[0;8],
        "v29 JobsUtility cache does not begin empty");
    let resolver=helper_target(pe,pe.export_rva("il2cpp_resolve_icall")?,&[0xe9])?;
    ensure!(helper_target(pe,rva+19,&[0xe8])?==resolver,"different v29 internal-call resolver");
    let failure=helper_target(pe,rva+27,&[0x0f,0x84])?;
    ensure!(helper_target(pe,failure,&[0x48,0x8d,0x0d])?==name
        && executable(pe,failure+12,6)?==[0x48,0x8b,0xc8,0x33,0xd2,0xe8]
        && executable(pe,failure+22,1)?==[0xcc], "different v29 icall missing-name failure");
    let raise=pe.export_rva("il2cpp_raise_exception")?;
    ensure!(helper_target(pe,failure+17,&[0xe8])?==helper_target(pe,raise,&[0x48,0x83,0xec,0x28,0x33,0xd2,0xe8])?,
        "different v29 missing-icall raiser");
    Ok(Some(cache))
}

impl ImageRuntime {
    pub(crate) fn link_v29_job_mode_setter(
        &mut self, types:&RegisteredTypes,rva:u32,
    ) -> Result<Option<(crate::clr::MethodHandle,usize)>> {
        let Some(cache)=verified_setter(types,rva)? else{return Ok(None)};
        if let Some((present,method))=&self.job_compiler.setter {
            ensure!(*present==cache,"different v29 JobsUtility state cache");
            return Ok(Some((method.clone(),46)))
        }
        let enabled=self.job_compiler.enabled.clone();
        let method=self.shared_runtime().lock()?.define_scalar_callback(1,false,Arc::new(move |_,args|{
            enabled.store(args[0].as_i32()? as u8!=0,Ordering::Relaxed);
            Ok(None)
        }))?;
        self.job_compiler.setter=Some((cache,method.clone()));
        Ok(Some((method,46)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires SAMABAKE_ROOT; installed v29 setter profile"]
    fn installed_jobs_compiler_mode_setter_updates_real_bool_per_domain()->Result<()>{
        let root=std::path::PathBuf::from(std::env::var("SAMABAKE_ROOT")?);
        let image=std::fs::read(root.join("GameAssembly.dll"))?;
        let mut bytes=std::fs::read(root.join("SamabakeScramble_Data/il2cpp_data/Metadata/global-metadata.dat"))?;
        let directory=crate::metadata::player_directory::read(&mut bytes,&image)?.context("installed v29 metadata")?;
        let metadata=directory.metadata(&bytes)?;
        let types=RegisteredTypes::parse(&metadata,&image)?;
        let mut a=ImageRuntime::new(Default::default());
        let b=ImageRuntime::new(Default::default());
        assert!(a.job_compiler.enabled.load(Ordering::Relaxed));
        let (handle,len)=a.link_v29_job_mode_setter(&types,0x2e20cd1)?.context("v29 Jobs setter")?;
        assert_eq!(len,46);
        assert_eq!(a.link_v29_job_mode_setter(&types,0x2e20cd1)?.unwrap().0,handle);
        assert!(a.link_v29_job_mode_setter(&types,0x2e20cd2)?.is_none());
        for i in 0..=255 {
            assert_eq!(a.invoke(handle.clone(),&[crate::clr::Value::I32(0x7f120000|i)])?,None);
            assert_eq!(a.job_compiler.enabled.load(Ordering::Relaxed),i!=0);
            assert!(b.job_compiler.enabled.load(Ordering::Relaxed));
        }
        Ok(())
    }
}
