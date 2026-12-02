//! Modifier-aware binding for selected intrinsic declarations. Resolving a
//! runtime Type still erases modifiers; binding a MemberRef must not do so.
use super::*;

fn has_modifier(ty: &TypeSig) -> bool {
    match ty {
        TypeSig::Modified { .. } => true,
        TypeSig::Ptr(t)
        | TypeSig::ByRef(t)
        | TypeSig::Array(t, _)
        | TypeSig::SzArray(t)
        | TypeSig::Pinned(t) => has_modifier(t),
        TypeSig::GenericInst { args, .. } => args.iter().any(has_modifier),
        TypeSig::FnPtr(method) => {
            has_modifier(&method.return_type) || method.params.iter().any(has_modifier)
        }
        _ => false,
    }
}
// Exact .NET 8 ref-readonly declarations. Generic variables belong to the
// declaring type, including nested Builder types; a closed concrete type in a
// forged MemberRef is not an equivalent declaration.
fn readonly_contract(owner: &str, member: &str) -> Option<(usize, Vec<TypeSig>, u32)> {
    match (owner, member) {
        ("System.ReadOnlySpan`1", "get_Item") => Some((1, vec![TypeSig::I4], 0)),
        ("System.ReadOnlySpan`1", "GetPinnableReference") => Some((1, vec![], 0)),
        (
            "System.Collections.Immutable.ImmutableArray`1"
            | "System.Collections.Immutable.ImmutableArray`1+Builder"
            | "System.Collections.Immutable.ImmutableList`1"
            | "System.Collections.Immutable.ImmutableList`1+Builder"
            | "System.Collections.Immutable.ImmutableSortedSet`1"
            | "System.Collections.Immutable.ImmutableSortedSet`1+Builder",
            "ItemRef",
        ) => Some((1, vec![TypeSig::I4], 0)),
        (
            "System.Collections.Immutable.ImmutableQueue`1"
            | "System.Collections.Immutable.ImmutableStack`1",
            "PeekRef",
        ) => Some((1, vec![], 0)),
        (
            "System.Collections.Immutable.ImmutableSortedDictionary`2"
            | "System.Collections.Immutable.ImmutableSortedDictionary`2+Builder",
            "ValueRef",
        ) => Some((2, vec![TypeSig::Var(0)], 1)),
        ("System.Collections.Frozen.FrozenDictionary`2", "get_Item" | "GetValueRefOrNullRef") => {
            Some((2, vec![TypeSig::Var(0)], 1))
        }
        _ => None,
    }
}
impl Runtime {
    pub(crate) fn validate_intrinsic_modifiers(&mut self, e: &ExternalMethod) -> Result<()> {
        // Internal descriptors have no metadata declaration to bind. Genuine
        // guest MemberRefs always carry the loaded requesting assembly index.
        if !e.owner.is_builtin() || e.assembly == usize::MAX {
            return Ok(());
        }
        let name = self.base_type_name(&e.owner)?;
        if name=="System.String" && e.name=="GetPinnableReference" {
            let invalid=||managed("System.MissingMethodException","String.GetPinnableReference declaration modifiers");
            if !e.signature.has_this || e.signature.explicit_this || e.signature.calling_convention!=0
                || e.signature.sentinel.is_some() || e.signature.generic_arity!=0 || !e.method_args.is_empty()
                || !e.owner.generic_args.is_empty() || !e.signature.params.is_empty() {return Err(invalid());}
            let TypeSig::Modified {required:true,modifier,ty}=&e.signature.return_type else {return Err(invalid());};
            if ty.as_ref()!=&TypeSig::ByRef(Box::new(TypeSig::Char)) {return Err(invalid());}
            let modifier=self.resolve_type(e.assembly,*modifier,&[],&[])?;
            return if modifier.is_builtin() && self.base_type_name(&modifier)?=="System.Runtime.InteropServices.InAttribute" {Ok(())} else {Err(invalid())};
        }
        if name == "System.Runtime.InteropServices.MemoryMarshal" && e.name == "AsRef" {
            return self.validate_memory_asref_modifiers(e);
        }
        let contract = readonly_contract(&name, &e.name);
        let readonly_return = contract.is_some();
        let modified =
            has_modifier(&e.signature.return_type) || e.signature.params.iter().any(has_modifier);
        if !modified && !readonly_return {
            return Ok(());
        }
        let missing = || {
            managed(
                "System.MissingMethodException",
                &format!(
                    "intrinsic declaration does not match modifiers on {name}::{}",
                    e.name
                ),
            )
        };
        let (arity, expected, returned_variable) = contract.ok_or_else(missing)?;
        if e.owner.generic_args.len() != arity
            || !e.signature.has_this
            || e.signature.explicit_this
            || e.signature.calling_convention != 0
            || e.signature.sentinel.is_some()
            || e.signature.generic_arity != 0
            || !e.method_args.is_empty()
        {
            return Err(missing());
        }
        if e.signature.params != expected {
            return Err(missing());
        }
        let TypeSig::Modified {
            required: true,
            modifier,
            ty,
        } = &e.signature.return_type
        else {
            return Err(missing());
        };
        let TypeSig::ByRef(element) = ty.as_ref() else {
            return Err(missing());
        };
        // MemberRef matching uses the declaration's generic variable, not the
        // instantiated runtime type. `ref int` on ReadOnlySpan<int> is not the
        // same declaration as `ref !0`; nor is a pinned variable equivalent.
        if element.as_ref() != &TypeSig::Var(returned_variable) {
            return Err(missing());
        }
        let modifier = self.resolve_type(e.assembly, *modifier, &[], &[])?;
        if !modifier.is_builtin()
            || self.base_type_name(&modifier)? != "System.Runtime.InteropServices.InAttribute"
        {
            return Err(missing());
        }
        Ok(())
    }

    fn validate_memory_asref_modifiers(&mut self,e:&ExternalMethod)->Result<()> {
        let missing=||managed("System.MissingMethodException","MemoryMarshal.AsRef declaration modifiers");
        if e.signature.has_this || e.signature.explicit_this || e.signature.calling_convention!=0
            || e.signature.sentinel.is_some() || e.signature.generic_arity!=1 || e.method_args.len()!=1
            || !e.owner.generic_args.is_empty() || e.signature.params.len()!=1 {
            return Err(missing());
        }
        let TypeSig::GenericInst { is_value_type:true,args,.. }=&e.signature.params[0] else {return Err(missing());};
        if args != &[TypeSig::U1] {return Err(missing());}
        let source=self.resolve_sig(e.assembly,&e.signature.params[0],&[],&e.method_args)?;
        let readonly=match self.base_type_name(&source)?.as_str() {
            "System.ReadOnlySpan`1"=>true,"System.Span`1"=>false,_=>return Err(missing()),
        };
        let expected=TypeSig::ByRef(Box::new(TypeSig::MVar(0)));
        if !readonly {
            return if e.signature.return_type==expected {Ok(())} else {Err(missing())};
        }
        let TypeSig::Modified {required:true,modifier,ty}=&e.signature.return_type else {return Err(missing());};
        if ty.as_ref()!=&expected {return Err(missing());}
        let modifier=self.resolve_type(e.assembly,*modifier,&[],&[])?;
        if !modifier.is_builtin() || self.base_type_name(&modifier)?!="System.Runtime.InteropServices.InAttribute" {
            return Err(missing());
        }
        Ok(())
    }
}
