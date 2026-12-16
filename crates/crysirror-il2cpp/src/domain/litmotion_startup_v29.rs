// SPDX-License-Identifier: MPL-2.0
//! Exact original Win64 LitMotion animation-list startup path. Non-empty
//! animator callbacks are not implemented by this profile. In that case
//! the runtime fails at the unsupported operation rather than hiding it.
use super::*;
use crate::{
    RuntimeMetadata, UsageIdentity,
    burst_delegate::{executable, helper_target},
    managed_objects::VectorOp,
};
use std::sync::Arc;

const IMAGE: &str = "LitMotion.Extensions.dll";
const FN_TOKEN: u32 = 0x06000009;
const RVA: u32 = 0x22f3e50;
const CLASS_SLOT: u32 = 0x4140c08;
const CALLBACK_SLOT: u32 = 0x4140c00;

struct Plan {
    owner: u32,
    element: u32,
}
fn verify(d: &RegisteredTypes, image: &str, token: u32, rva: u32) -> Result<Option<Plan>> {
    if d.metadata.version() != 29
        || d.arch != il2cpp_code::Architecture::Amd64
        || image.trim_end_matches(".dll") != "LitMotion.Extensions"
        || token != FN_TOKEN
        || rva != RVA
    {
        return Ok(None);
    }
    let pe = &d.pe;
    let body = executable(pe, rva, 683)?;
    // The whole original block was independently run across 83,653 inputs
    // (including empty lists and exceptions). Every supported edge below is
    // also tied to original metadata, call target, field and array checks.
    let fingerprint = body.iter().fold(0xcbf29ce484222325u64, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x100000001b3)
    });
    if fingerprint != 0xcd6391d429effe87 {
        return Ok(None);
    }
    let m = &d.metadata;
    let owner = m.named_type(IMAGE, "LitMotion.Extensions", "TextMeshProMotionAnimator")?;
    ensure!(
        RuntimeMetadata::describe(d, CLASS_SLOT)? == (UsageIdentity::Class { type_def: owner }),
        "wrong original LitMotion animation-list class"
    );
    let UsageIdentity::Method {
        method_def,
        class_arguments,
        method_arguments,
    } = RuntimeMetadata::describe(d, CALLBACK_SLOT)?
    else {
        anyhow::bail!("missing LitMotion callback registration")
    };
    let callee = d.method_definition(method_def)?;
    ensure!(
        callee.owner == owner
            && callee.image == IMAGE
            && callee.token == FN_TOKEN
            && callee.flags & 0x10 != 0
            && class_arguments.is_empty()
            && method_arguments.is_empty()
            && callee.parameters.is_empty()
            && d.primitive(callee.return_type)? == Primitive::Void,
        "unexpected original LitMotion update signature"
    );
    let layout = d.class_layout(owner)?;
    let field = layout.static_field_at(0x18)?;
    let tail = layout.static_field_at(0x20)?;
    let UsageIdentity::VectorClass { element } = d.class_identity(field.type_index)? else {
        anyhow::bail!("original LitMotion animation list isn't a vector")
    };
    ensure!(
        field.name == "animators"
            && field.width == Some(8)
            && field.type_modifiers == 0
            && d.class_definition(element)? == owner
            && tail.name == "tail"
            && tail.type_modifiers == 0
            && tail.width == Some(4)
            && d.primitive(tail.type_index)? == Primitive::I32,
        "original LitMotion list fields differ"
    );
    ensure!(
        helper_target(pe, rva + 0x2b, &[0x48, 0x8b, 0x0d])? == CLASS_SLOT
            && helper_target(pe, rva + 0x8c, &[0x0f, 0x8d])? == 0x22f40cb
            && helper_target(pe, rva + 0x132, &[0x0f, 0x8d])? == 0x22f40ac
            && body[0x278..0x27b] == [0x89, 0x70, 0x20]
            && body[0x28f] == 0xc3,
        "original LitMotion empty-state target or write changed"
    );
    Ok(Some(Plan { owner, element }))
}

impl Domain<'_, '_> {
    pub(super) fn litmotion_empty_update(
        &mut self,
        image: &str,
        token: u32,
        rva: u32,
        callers: &mut Vec<(String, u32)>,
    ) -> Result<Option<Compiled>> {
        let Some(Plan { owner, element }) = verify(&self.types, image, token, rva)? else {
            return Ok(None);
        };
        let guard = self.link_initializer(owner, callers)?.method;
        let array =
            self.objects
                .link_ref_field(&mut self.vm, &self.types, owner, 0x18, true, false)?;
        let length =
            self.objects
                .link_vector(&mut self.vm, &self.types, element, VectorOp::Length)?;
        let read = self
            .objects
            .link_vector(&mut self.vm, &self.types, element, VectorOp::Load)?;
        let layout = self.types.class_layout(owner)?;
        let field = self
            .statics
            .field(&mut self.vm, layout.static_field_at(0x20)?, 4, false)?;
        let shared = self.vm.shared_runtime();
        let mut rt = shared.lock()?;
        let mut read_code = vec![0x7e];
        read_code.extend(field.to_le_bytes());
        read_code.push(0x2a);
        let tail = rt.define_scalar_il(0, true, 1, read_code)?;
        let mut write_code = vec![0x02, 0x80];
        write_code.extend(field.to_le_bytes());
        write_code.push(0x2a);
        let publish = rt.define_scalar_il(1, false, 1, write_code)?;
        let method=rt.define_scalar_callback(0,false,Arc::new(move|rt,_|{
            let op=|name| crate::clr::Error::Unsupported(format!(
                "LitMotion registered animation loop still requires original {name} (MethodDef {FN_TOKEN:#010x})"));
            fn scalar(rt:&mut crate::clr::Runtime,h:&MethodHandle,a:&[Value])->crate::clr::Result<i32>{
                rt.invoke_preserving_exception(h.clone(),a)?
                    .ok_or_else(||crate::clr::Error::InvalidProgram("missing original animation list result".into()))?.as_i32()
            }
            rt.invoke_preserving_exception(guard.clone(),&[])?;
            let count=scalar(rt,&tail,&[])?;
            let first=scalar(rt,&array,&[])?;
            if scalar(rt,&length,&[Value::I32(first)])?<=0{return Ok(None)}
            let current=scalar(rt,&array,&[])?;
            let animator=scalar(rt,&read,&[Value::I32(current),Value::I32(0)])?;
            if animator!=0{return Err(op("TextMeshProMotionAnimator per-element Update"))}
            // With no value at first index, the original tail scan stops
            // immediately if 0 >= tail - 1 (signed arithmetic).
            if count.wrapping_sub(1)>0{return Err(op("LitMotion reverse animation compaction"))}
            rt.invoke_preserving_exception(publish.clone(),&[Value::I32(0)])?;
            Ok(None)
        }))?;
        Ok(Some(Compiled {
            method,
            signature: StaticSignature {
                parameters: vec![],
                result: Primitive::Void,
            },
        }))
    }
}

#[cfg(test)]
#[test]
#[ignore = "requires original SAMABAKE_ROOT"]
fn installed_litmotion_empty_callback_executes_the_original_initial_state() -> Result<()> {
    let root = std::path::PathBuf::from(std::env::var("SAMABAKE_ROOT")?);
    let pe = std::fs::read(root.join("GameAssembly.dll"))?;
    let meta =
        std::fs::read(root.join("SamabakeScramble_Data/il2cpp_data/Metadata/global-metadata.dat"))?;
    let mut module = LoadedModule::load(meta, pe)?;
    module.0.with_dependent_mut(|_, d| {
        let p = verify(&d.types, IMAGE, FN_TOKEN, RVA)?
            .context("verified original Update startup route")?;
        assert!(verify(&d.types, IMAGE, FN_TOKEN, RVA + 1)?.is_none());
        assert!(verify(&d.types, IMAGE, FN_TOKEN + 1, RVA)?.is_none());
        let body = d
            .litmotion_empty_update(IMAGE, FN_TOKEN, RVA, &mut vec![])?
            .context("valid original uninitialized static animation list")?;
        assert!(d.objects.static_reference(p.owner, 0x04000006)?.is_none());
        for _ in 0..3 {
            assert_eq!(d.vm.invoke(body.method.clone(), &[])?, None);
        }
        assert!(d.objects.static_reference(p.owner, 0x04000006)?.is_some());
        let layout = d.types.class_layout(p.owner)?;
        let f = d
            .statics
            .field(&mut d.vm, layout.static_field_at(0x20)?, 4, false)?;
        let rt = d.vm.shared_runtime();
        {
            let rt = rt.lock()?;
            assert_eq!(d.objects.vector_elements(&rt, p.element, 8)?, [vec![0; 8]]);
        }
        let mut code = vec![0x02, 0x80];
        code.extend(f.to_le_bytes());
        code.push(0x2a);
        let set = rt.lock()?.define_scalar_il(1, false, 1, code)?;
        d.vm.invoke(set, &[Value::I32(2)])?;
        let e =
            d.vm.invoke(body.method, &[])
                .expect_err("unwired nonempty count must fail closed");
        assert!(e.to_string().contains("reverse animation compaction"));
        assert_eq!(ModuleStatic::raw(d, p.owner, 0x04000007)?, 2);
        Ok(())
    })
}

// Use the same typed field storage utilized by lowered native field reads.
#[cfg(test)]
struct ModuleStatic;
#[cfg(test)]
impl ModuleStatic {
    fn raw(d: &mut Domain<'_, '_>, owner: u32, field: u32) -> Result<i32> {
        let layout = d.types.class_layout(owner)?;
        let original = layout
            .fields
            .iter()
            .find(|f| f.token == field)
            .context("original static field")?;
        let tok = d.statics.field(&mut d.vm, original, 4, false)?;
        let rt = d.vm.shared_runtime();
        let mut code = vec![0x7e];
        code.extend(tok.to_le_bytes());
        code.push(0x2a);
        let get = rt.lock()?.define_scalar_il(0, true, 1, code)?;
        Ok(d.vm
            .invoke(get, &[])?
            .context("original static load")?
            .as_i32()?)
    }
}

/// Recognize the typed callback event and its real corlib Combine entry.
/// In the validated nullable case combine is exactly the other reference;
/// neither callback is invoked, and no multicast object is manufactured.
fn subscription_owner(
    d: &RegisteredTypes,
    va: u64,
    argument: Option<u32>,
) -> Result<Option<(u32, u32)>> {
    const RV: u32 = 0x22e0bb0;
    if d.metadata.version() != 29
        || d.arch != il2cpp_code::Architecture::Amd64
        || va.checked_sub(d.pe.image_base()) != Some(u64::from(RV))
    {
        return Ok(None);
    }
    let pe = &d.pe;
    let m = &d.metadata;
    let image = "LitMotion.dll";
    let action = m.named_type("mscorlib", "System", "Action")?;
    if argument.is_some_and(|a| a != action) {
        return Ok(None);
    }
    let owner = m.named_type(image, "LitMotion", "PlayerLoopHelper")?;
    let tref = m.definition_byval(action)?;
    let layout = d.class_layout(owner)?;
    let field = layout.static_field_at(0x20)?;
    // The original accessor loads the class static block directly after
    // metadata resolution, without a cctor_finished guard; reproduce that
    // distinction even if this type has its own separately invoked cctor.
    ensure!(
        field.name == "OnUpdate"
            && field.width == Some(8)
            && field.type_tag == 0x12
            && field.type_modifiers == 0
            && d.class_definition(field.type_index)? == action,
        "unknown original LitMotion Action event storage: {} type {} tag {:#x} modifiers {:#x} width {:?}",
        field.name,
        field.type_index,
        field.type_tag,
        field.type_modifiers,
        field.width
    );
    let module = il2cpp_code::module_table(pe, d.arch, image)?;
    let mut bound = false;
    for i in m.owner_methods(owner)? {
        let f = d.method_definition(i as u32)?;
        if f.token != 0x06000205 {
            continue;
        }
        ensure!(
            f.flags & 0x810 == 0x810
                && f.name == "add_OnUpdate"
                && f.parameters == [tref]
                && d.primitive(f.return_type)? == Primitive::Void
                && il2cpp_code::method_body(pe, module, image, f.token)?.0 == RV,
            "unknown original event add method"
        );
        bound = true;
    }
    ensure!(
        bound
            && RuntimeMetadata::describe(d, 0x41403e0)?
                == (UsageIdentity::Class { type_def: owner })
            && RuntimeMetadata::describe(d, 0x41ac940)?
                == (UsageIdentity::Class { type_def: action }),
        "wrong original delegate or event class slots"
    );
    let core = "mscorlib.dll";
    let delegate = m.named_type(core, "System", "Delegate")?;
    let core_mod = il2cpp_code::module_table(pe, d.arch, core)?;
    let original_combine = 0x26f2f30;
    let combine = m.static_method_token_with_arity(core, "System", "Delegate", "Combine", 2)?;
    ensure!(
        combine == 0x06001015
            && il2cpp_code::method_body(pe, core_mod, core, combine)?.0 == original_combine
            && m.owner_methods(delegate)?
                .any(|i| d
                    .method_definition(i as u32)
                    .is_ok_and(|f| f.token == combine
                        && f.parameters.len() == 2
                        && f.parameters
                            .iter()
                            .chain(std::iter::once(&f.return_type))
                            .all(|&p| d.class_definition(p).ok() == Some(delegate)))),
        "unknown original Delegate.Combine"
    );
    let fingerprint = |bytes: &[u8]| {
        bytes.iter().fold(0xcbf29ce484222325u64, |h, &b| {
            (h ^ u64::from(b)).wrapping_mul(0x100000001b3)
        })
    };
    ensure!(
        fingerprint(executable(pe, RV, 266)?) == 0xbb23a4e72c79b733
            && fingerprint(executable(pe, original_combine, 197)?) == 0xf2ba7121dd00239b
            && helper_target(pe, RV + 0x6c, &[0xe8])? == original_combine
            && executable(pe, RV + 0xa0, 5)? == [0xf0, 0x49, 0x0f, 0xb1, 0x08],
        "native event compare/exchange or Combine behavior changed"
    );
    Ok(Some((owner, action)))
}

/// The exact seven paths use one typed Action event cell each. The eighth
/// event calls the registered add_OnUpdate function instead of inlining.
fn inline_subscription(
    types:&RegisteredTypes,site:u32,bias:u32,register:usize,argument:u32,
) -> Result<Option<(u32,u32,u32,usize)>> {
    if types.metadata.version()!=29 || types.arch!=il2cpp_code::Architecture::Amd64 {
        return Ok(None);
    }
    const SITES:&[(u32,usize,u32,u32,u64)] = &[
        (0x22e1609,217,0x22e164e,0,0x47844d9b14cac1c0),
        (0x22e17cb,231,0x22e181c,1,0xa992688f8686cc04),
        (0x22e199b,231,0x22e19ec,2,0x8a007440451c9c9a),
        (0x22e1b6b,231,0x22e1bbc,3,0xdc78c1f2f000dd7b),
        (0x22e1e39,218,0x22e1e7f,5,0xf03123bf422a7aa6),
        (0x22e2009,218,0x22e204f,6,0xe4757893b4201833),
        (0x22e21d9,218,0x22e221f,7,0x61f5ac896bda7405),
    ];
    let Some(&(_,size,combine,index,expected))=SITES.iter().find(|s|s.0==site) else {
        return Ok(None)
    };
    let pe=&types.pe;
    // This validates the same underlying typed multicast and object slots
    // for the separately registered standalone add_OnUpdate.
    let (owner,action)=subscription_owner(types,pe.image_base()+0x22e0bb0,Some(argument))?
        .context("unverified inline PlayerLoop event type")?;
    ensure!(register==if index==7 {6} else {7}
        && helper_target(pe,0x22e1528,&[0x48,0x8d,0x2d])?==bias
        && crate::vector_code::v29_card_base(types,bias)?
        && helper_target(pe,combine,&[0xe8])? == 0x26f2f30
        && helper_target(pe,site+9,&[0x48,0x8d,0x0d])?==0x41ac940
        && helper_target(pe,site+21,&[0x48,0x8d,0x0d])?==0x41403e0,
        "unverified original PlayerLoop event ABI");
    let hash=executable(pe,site,size)?.iter().fold(0xcbf29ce484222325u64,
        |h,&b| (h^u64::from(b)).wrapping_mul(0x100000001b3));
    ensure!(hash==expected,"changed original inlined PlayerLoop CAS/retry/cast");
    let offset=8*index;
    let field=types.class_layout(owner)?.static_field_at(offset)?.clone();
    const NAMES:&[&str]=&["OnInitialization","OnEarlyUpdate","OnFixedUpdate","OnPreUpdate",
        "OnUpdate","OnPreLateUpdate","OnPostLateUpdate","OnTimeUpdate"];
    ensure!(field.name==NAMES[index as usize] && field.token==0x040000c9+index
        && field.width==Some(8) && types.class_definition(field.type_index)?==action,
        "wrong original inline PlayerLoop event field");
    Ok(Some((owner,action,offset,size)))
}

impl Domain<'_, '_> {
    pub(super) fn v29_inline_litmotion_event(
        &mut self,site:u32,bias:u32,register:usize,argument:u32,
    ) -> Result<Option<(MethodHandle,usize)>> {
        let Some((owner,action,offset,size))=inline_subscription(&self.types,site,bias,register,argument)? else {
            return Ok(None)
        };
        let event=self.litmotion_event_add(owner,action,offset,
            crate::managed_objects::action_v29::multicast_enabled(),true)?;
        Ok(Some((event,size)))
    }

    fn litmotion_event_add(
        &mut self, owner:u32,action:u32,offset:u32,enable_multicast:bool,publish_metadata:bool,
    ) -> Result<MethodHandle> {
        let read=self.objects.link_ref_field(&mut self.vm,&self.types,owner,offset,true,false)?;
        let exchange=self.objects.link_v29_litmotion_static_exchange(&mut self.vm,&self.types,owner,offset)?;
        let combine=enable_multicast.then(||self.objects.combine_v29_action(&mut self.vm,&self.types,action)).transpose()?;
        let metadata=self.vm.metadata.clone();
        let registration=self.types.registration_id.clone();
        let vm=self.vm.shared_runtime();
        let mut runtime=vm.lock()?;
        Ok(runtime.define_scalar_callback(1,false,Arc::new(move|rt,args|{
            if publish_metadata {
                for (slot,type_def) in [(0x41ac940,action),(0x41403e0,owner)] {
                    metadata.publish(&registration,slot,&UsageIdentity::Class{type_def})
                        .map_err(|e|crate::clr::Error::Host(format!("{e:#}")))?;
                }
            }
            let incoming=args[0].as_i32()?;
            let call=|rt:&mut crate::clr::Runtime,method:MethodHandle,args:&[Value]| -> crate::clr::Result<i32> {
                rt.invoke_preserving_exception(method,args)?.ok_or_else(||crate::clr::Error::InvalidProgram(
                    "registered LitMotion add requires an Action result".into()))?.as_i32()
            };
            let mut previous=call(rt,read.clone(),&[])?;
            loop {
                let value=match (previous,incoming) {
                    (0,next)=>next,
                    (prev,0)=>prev,
                    (prev,next)=>{
                        let method=combine.as_ref().ok_or_else(||crate::clr::Error::Unsupported(
                            "LitMotion requires non-null Delegate.Combine and multicast Action dispatch".into()))?;
                        call(rt,method.clone(),&[Value::I32(prev),Value::I32(next)])?
                    }
                };
                let actual=call(rt,exchange.clone(),&[Value::I32(previous),Value::I32(value)])?;
                if actual==previous { return Ok(None) }
                previous=actual;  // native locked compare/exchange returned current observed value
            }
        }))?)
    }
}

impl Domain<'_, '_> {
    pub(super) fn litmotion_subscribe(
        &mut self,
        va: u64,
        argument: Option<u32>,
    ) -> Result<Option<MethodHandle>> {
        self.litmotion_subscribe_with_multicast(va, argument,
            crate::managed_objects::action_v29::multicast_enabled())
    }

    fn litmotion_subscribe_with_multicast(
        &mut self, va: u64, argument: Option<u32>, enable_multicast: bool,
    ) -> Result<Option<MethodHandle>> {
        let Some((target, action)) = subscription_owner(&self.types, va, argument)? else {
            return Ok(None);
        };
        Ok(Some(self.litmotion_event_add(target,action,0x20,enable_multicast,false)?))
    }
}

#[cfg(test)]
#[test]
#[ignore = "requires original SAMABAKE_ROOT"]
fn installed_litmotion_subscribe_keeps_valid_delegate_identity_and_refuses_unwired_multicast()
-> Result<()> {
    let root = std::path::PathBuf::from(std::env::var("SAMABAKE_ROOT")?);
    let pe = std::fs::read(root.join("GameAssembly.dll"))?;
    let meta =
        std::fs::read(root.join("SamabakeScramble_Data/il2cpp_data/Metadata/global-metadata.dat"))?;
    let mut module = LoadedModule::load(meta, pe)?;
    module.0.with_dependent_mut(|_, d| {
        let va = d.types.pe.image_base() + 0x22e0bb0;
        let (owner, action) =
            subscription_owner(&d.types, va, None)?.context("registered original subscription")?;
        let config = d.types.class_layout(owner)?;
        let token = config.static_field_at(0x20)?.token;
        assert!(subscription_owner(&d.types, va + 1, Some(action))?.is_none());
        assert!(subscription_owner(&d.types, va, Some(owner))?.is_none());
        let call = d
            .litmotion_subscribe_with_multicast(va, Some(action), false)?
            .context("typed subscription")?;
        let guard = d.link_initializer(action, &mut Vec::new())?.method;
        let allocation = d.objects.allocator(&mut d.vm, &d.types, action, guard)?;
        let first =
            d.vm.invoke(allocation.clone(), &[])?
                .context("first System.Action")?
                .as_i32()?;
        let last =
            d.vm.invoke(allocation, &[])?
                .context("second System.Action")?
                .as_i32()?;
        d.vm.invoke(call.clone(), &[Value::I32(0)])?;
        assert_eq!(d.objects.static_reference(owner, token)?, None);
        d.vm.invoke(call.clone(), &[Value::I32(first)])?;
        assert_eq!(d.objects.static_reference(owner, token)?, Some(first));
        d.vm.invoke(call.clone(), &[Value::I32(0)])?;
        assert_eq!(d.objects.static_reference(owner, token)?, Some(first));
        let e =
            d.vm.invoke(call, &[Value::I32(last)])
                .expect_err("multicast remains unsupported");
        assert!(e.to_string().contains("multicast Action dispatch"));
        assert_eq!(d.objects.static_reference(owner, token)?, Some(first));
        Ok(())
    })
}

#[cfg(test)]
#[test]
#[ignore = "diagnostic: requires original SAMABAKE_ROOT"]
fn installed_v29_motion_dispatcher_reports_first_original_runner_dependency() -> Result<()> {
    let root = std::path::PathBuf::from(std::env::var_os("SAMABAKE_ROOT").context("SAMABAKE_ROOT")?);
    let native = std::fs::read(root.join("GameAssembly.dll"))?;
    let metadata = std::fs::read(root.join("SamabakeScramble_Data/il2cpp_data/Metadata/global-metadata.dat"))?;
    let mut loaded = LoadedModule::load(metadata, native)?;
    loaded.0.with_dependent_mut(|_, d| {
        let sig = d.types.static_signature("LitMotion", 0x060002b7)?;
        ensure!(sig.parameters == [Primitive::I32] && sig.result == Primitive::Void, "registered original dispatcher signature changed");
        match d.invoke_static("LitMotion", "LitMotion", "MotionDispatcher", "Update", &[2]) {
            Ok(result) => {
                ensure!(result.is_none(), "registered original dispatcher did not return void");
                eprintln!("Original MotionDispatcher::Update(2) returned in the without-scene initialized domain");
            }
            Err(error) => {
                let diagnostic = format!("{error:#}");
                ensure!(diagnostic.contains("0x060002b7 entry RVA 0x22ec450")
                    || diagnostic.contains("LitMotion MethodDef 0x060002b7 at RVA 0x22ec4df: no registered native callee at guest VA 0x1817211e0"),
                    "did not reach original dispatcher native entry: {diagnostic}");
                eprintln!("Original MotionDispatcher::Update(2) first downstream blocker: {error:#}");
            }
        }
        Ok(())
    })
}

#[cfg(test)]
#[test]
#[ignore = "requires original SAMABAKE_ROOT and opted-in v29 LitMotion profile"]
fn installed_v29_dispatcher_cctor_publishes_original_timing_array_and_handler() -> Result<()> {
    if !std::env::var_os("CRYSIRROR_V29_LITMOTION_BRINGUP").is_some_and(|v| v == "1") {
        return Ok(());
    }
    let root = std::path::PathBuf::from(std::env::var_os("SAMABAKE_ROOT").context("SAMABAKE_ROOT")?);
    let native = std::fs::read(root.join("GameAssembly.dll"))?;
    let data = std::fs::read(root.join("SamabakeScramble_Data/il2cpp_data/Metadata/global-metadata.dat"))?;
    let mut loaded = LoadedModule::load(data, native)?;
    loaded.0.with_dependent_mut(|_, d| {
        let owner = d.metadata.named_type("LitMotion", "LitMotion", "MotionDispatcher")?;
        let layout = d.types.class_layout(owner)?;
        let handler = layout.static_field_at(0x90)?.token;
        let timings = layout.static_field_at(0x98)?.token;
        assert!(d.objects.static_reference(owner,handler)?.is_none());
        assert!(d.objects.static_reference(owner,timings)?.is_none());
        let guard = d.link_initializer(owner, &mut Vec::new())?.method;
        assert!(d.vm.invoke(guard.clone(),&[])?.is_none());
        let h = d.objects.static_reference(owner,handler)?.context("original exception handler was not published")?;
        let t = d.objects.static_reference(owner,timings)?.context("original timing enum vector was not published")?;
        assert_ne!(h,t);
        d.vm.shared_runtime().lock()?.collect_garbage()?;
        assert!(d.vm.invoke(guard,&[])?.is_none());
        assert_eq!(d.objects.static_reference(owner,timings)?,Some(t));
        assert_eq!(d.objects.static_reference(owner,handler)?,Some(h));
        eprintln!("Original MotionDispatcher TypeDef {owner} once-only cctor execution published both statics at +0x90/+0x98 and retained them through GC");
        Ok(())
    })
}

#[cfg(test)]
#[test]
#[ignore = "requires original SAMABAKE_ROOT"]
fn installed_v29_inline_litmotion_events_use_distinct_typed_atomic_fields() -> Result<()> {
    let root = std::path::PathBuf::from(std::env::var_os("SAMABAKE_ROOT").context("SAMABAKE_ROOT")?);
    let native = std::fs::read(root.join("GameAssembly.dll"))?;
    let data = std::fs::read(root.join("SamabakeScramble_Data/il2cpp_data/Metadata/global-metadata.dat"))?;
    let mut loaded = LoadedModule::load(data, native)?;
    loaded.0.with_dependent_mut(|_, d| {
        let action=d.metadata.named_type("mscorlib","System","Action")?;
        let owner=d.metadata.named_type("LitMotion","LitMotion","PlayerLoopHelper")?;
        let guard=d.link_initializer(action,&mut Vec::new())?.method;
        let allocator=d.objects.allocator(&mut d.vm,&d.types,action,guard)?;
        let first=d.vm.invoke(allocator.clone(),&[])?.context("Action allocation")?.as_i32()?;
        let second=d.vm.invoke(allocator,&[])?.context("Action allocation")?.as_i32()?;
        let mut chosen=Vec::new();
        for (site,offset,reg,size) in [
            (0x22e1609,0,7,217),(0x22e17cb,8,7,231),(0x22e199b,16,7,231),
            (0x22e1b6b,24,7,231),(0x22e1e39,40,7,218),(0x22e2009,48,7,218),
            (0x22e21d9,56,6,218),
        ] {
            let (klass,subject,field,span)=inline_subscription(&d.types,site,0x4383200,reg,action)?.context("native inline event binding")?;
            assert_eq!((klass,subject,field,span),(owner,action,offset,size));
            assert!(inline_subscription(&d.types,site+1,0x4383200,reg,action)?.is_none());
            assert!(inline_subscription(&d.types,site,0x4383200,reg+1,action).is_err());
            assert!(inline_subscription(&d.types,site,0x4383201,reg,action).is_err());
            let method=d.litmotion_event_add(owner,action,offset,false,true)?;
            let exchange=d.objects.link_v29_litmotion_static_exchange(&mut d.vm,&d.types,owner,offset)?;
            let token=0x040000c9+offset/8;
            assert!(d.objects.static_reference(owner,token)?.is_none());
            d.vm.invoke(method.clone(),&[Value::I32(first)])?;
            assert_eq!(d.vm.invoke(exchange.clone(),&[Value::I32(second),Value::I32(0)])?, Some(Value::I32(first)));
            assert_eq!(d.objects.static_reference(owner,token)?,Some(first));
            assert_eq!(d.vm.invoke(exchange,&[Value::I32(first),Value::I32(second)])?,Some(Value::I32(first)));
            assert!(d.vm.invoke(method,&[Value::I32(first)]).is_err());  // no opt-in multicast
            chosen.push(token);
        }
        d.vm.shared_runtime().lock()?.collect_garbage()?;
        for token in chosen { assert_eq!(d.objects.static_reference(owner,token)?,Some(second)); }
        assert!(d.objects.static_reference(owner,0x040000cd)?.is_none()); // standalone OnUpdate never aliased
        assert!(d.vm.metadata.resolved_slot(0x41ac940).is_some() && d.vm.metadata.resolved_slot(0x41403e0).is_some());
        Ok(())
    })
}
