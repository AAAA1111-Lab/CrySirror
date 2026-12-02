//! Fixed legacy compatibility policy and read-only metadata evidence.
//!
//! None of these reports is a sandbox or an authorization decision. They
//! describe the built-in profile; trusted explicit host bindings remain outside
//! that profile. No metadata inspection here executes guest code.
use crate::metadata::MemberRefSig;
use crate::{Assembly, Result};
use std::fmt::{self, Write};

pub const PROFILE_ID: &str = "net8-legacy-disabled-v1";
pub const BINARY_FORMATTER_SWITCH: &str =
    "System.Runtime.Serialization.EnableUnsafeBinaryFormatterSerialization";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LegacyPolicyReport {
    pub profile: &'static str,
    pub reference_contract: &'static str,
    pub binary_formatter_enabled: bool,
    pub app_context_switch_can_enable_binary_formatter: bool,
    pub cas_enforced: bool,
    pub declarative_security_enforced: bool,
    pub security_transparency_enforced: bool,
    pub additional_appdomains_enabled: bool,
    pub remoting_enabled: bool,
    pub provides_security_boundary: bool,
}

impl LegacyPolicyReport {
    pub const fn current() -> Self {
        Self {
            profile: PROFILE_ID,
            reference_contract: "CoreCLR 8.0.22 observations plus explicit immutable host policy",
            binary_formatter_enabled: false,
            app_context_switch_can_enable_binary_formatter: false,
            cas_enforced: false,
            declarative_security_enforced: false,
            security_transparency_enforced: false,
            additional_appdomains_enabled: false,
            remoting_enabled: false,
            provides_security_boundary: false,
        }
    }

    pub fn to_json(&self) -> String {
        format!(
            "{{\"schema_version\":1,\"profile\":{},\"reference_contract\":{},\"binary_formatter_enabled\":{},\"app_context_switch_can_enable_binary_formatter\":{},\"cas_enforced\":{},\"declarative_security_enforced\":{},\"security_transparency_enforced\":{},\"additional_appdomains_enabled\":{},\"remoting_enabled\":{},\"provides_security_boundary\":{},\"binary_formatter_policy\":{},\"cas_policy\":{},\"local_objects\":{},\"managed_loading\":{},\"host_bindings\":{},\"scope\":{}}}",
            json(self.profile), json(self.reference_contract), self.binary_formatter_enabled,
            self.app_context_switch_can_enable_binary_formatter, self.cas_enforced,
            self.declarative_security_enforced, self.security_transparency_enforced,
            self.additional_appdomains_enabled, self.remoting_enabled, self.provides_security_boundary,
            json("Construction/configuration are data only; Serialize and Deserialize throw NotSupportedException before stream, graph, binder or surrogate callbacks, even when the AppContext switch is true."),
            json("PermissionSet construction is metadata only; selected permission execution and mutation APIs throw PlatformNotSupportedException. This intentionally differs from CoreCLR no-op compatibility stubs."),
            json("MarshalByRefObject subclasses and ObjectHandle are ordinary local objects. Local user overrides are ordinary managed code, not remote leases or proxies."),
            json("The existing AssemblyLoadContext implementation remains available under its documented contract. It is not a CAS or process security boundary. Selected CurrentDomain identity/data APIs describe one local domain only."),
            json("Trusted explicit host bindings precede intrinsic dispatch and are outside this built-in policy. This report does not constrain arbitrary host/native code."),
            json("A fixed built-in legacy profile, not a complete .NET Framework security, remoting or formatter implementation. AppContext stores requested switch values without granting these disabled mechanisms.")
        )
    }
}

impl Default for LegacyPolicyReport {
    fn default() -> Self {
        Self::current()
    }
}

impl fmt::Display for LegacyPolicyReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "Legacy profile: {}", self.profile)?;
        writeln!(
            f,
            "BinaryFormatter execution: disabled; managed AppContext switches cannot enable it"
        )?;
        writeln!(
            f,
            "CAS, declarative security and security transparency: no enforcement or sandbox"
        )?;
        writeln!(
            f,
            "Additional AppDomains and remoting: disabled; ordinary local objects remain usable"
        )?;
        writeln!(
            f,
            "Existing AssemblyLoadContext loading is separate from legacy domain isolation"
        )?;
        write!(
            f,
            "Trusted explicit host bindings are outside this intrinsic profile"
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LegacyRequirement {
    pub token: u32,
    pub owner: String,
    pub member: String,
    pub signature: String,
    pub classification: &'static str,
    pub behavior: &'static str,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LegacySecurityDeclaration {
    pub token: u32,
    pub parent: u32,
    pub action: u16,
    pub permission_set_bytes: usize,
    pub permission_set_prefix_hex: String,
    pub enforced: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LegacySecurityAttribute {
    pub token: u32,
    pub parent: u32,
    pub type_name: String,
    pub enforced: bool,
}

#[derive(Clone, Debug)]
pub struct LegacyAssemblyReport {
    pub policy: LegacyPolicyReport,
    pub assembly: String,
    pub requirements: Vec<LegacyRequirement>,
    pub declarative_security: Vec<LegacySecurityDeclaration>,
    pub security_attributes: Vec<LegacySecurityAttribute>,
}

/// Classifies a referenced member, not IL reachability or successful execution.
pub fn classify_member(owner: &str, name: &str) -> Option<(&'static str, &'static str)> {
    Some(match owner {
        "System.Runtime.Serialization.Formatters.Binary.BinaryFormatter" => match name {
            "Serialize" | "Deserialize" => ("disabled-binary-formatter", "The admitted signatures throw NotSupportedException before any formatter or stream callback. AppContext cannot enable them."),
            ".ctor" | "get_TypeFormat" | "set_TypeFormat" | "get_AssemblyFormat" | "set_AssemblyFormat" | "get_FilterLevel" | "set_FilterLevel" | "get_Context" | "set_Context" | "get_Binder" | "set_Binder" | "get_SurrogateSelector" | "set_SurrogateSelector" => ("local-formatter-configuration", "Selected exact constructors/properties store configuration only; they do not enable serialization."),
            _ => ("outside-legacy-profile", "No execution contract is implemented for this member."),
        },
        "System.Runtime.Serialization.IFormatter" => ("receiver-dependent-formatter", "Built-in BinaryFormatter execution is disabled; ordinary guest IFormatter implementations execute their own managed code."),
        "System.Security.PermissionSet" => if name == ".ctor" {
            ("local-permission-descriptor", "Selected constructors retain no enforced grant or stack-walk state.")
        } else {
            ("disabled-cas", "Selected exact PermissionSet permission APIs throw PlatformNotSupportedException instead of reporting a successful security action; unlisted members are unsupported.")
        },
        "System.Security.IStackWalk" => ("receiver-dependent-cas-interface", "Built-in PermissionSet stack-walk calls are rejected. A guest implementation is ordinary code and creates no CAS authority."),
        "System.AppDomain" => match name {
            "CreateDomain" => ("disabled-additional-appdomains", "The admitted overload validates friendlyName then throws PlatformNotSupportedException. No domain is created."),
            "Unload" => ("disabled-domain-unload", "Null is rejected with ArgumentNullException(domain); the current domain raises CannotUnloadAppDomainException, as independently observed on CoreCLR 8.0.22. No domain is unloaded."),
            "get_CurrentDomain" | "get_Id" | "IsDefaultAppDomain" | "IsFinalizingForUnload" | "GetData" | "SetData" => ("local-current-domain-view", "A single local domain identity/data view, without isolation, remoting or CAS permissions."),
            _ => ("outside-legacy-profile", "This member is outside the selected current-domain contract; it is not evidence of a working domain isolation facility."),
        },
        "System.MarshalByRefObject" => match name {
            "GetLifetimeService" | "InitializeLifetimeService" => ("disabled-remoting-lifetime", "The built-in base implementation throws PlatformNotSupportedException. An ordinary guest override does not create a remoting facility."),
            ".ctor" => ("local-object", "Local object construction only; no transparent proxy or remote lifetime exists."),
            _ => return None,
        },
        "System.Runtime.Remoting.ObjectHandle" => match name {
            ".ctor" | "Unwrap" => ("local-object-handle", "Holds and returns one GC-traced local reference; no cross-domain transport occurs."),
            "GetLifetimeService" | "InitializeLifetimeService" => ("disabled-remoting-lifetime", "The admitted base lifetime signatures throw PlatformNotSupportedException."),
            _ => ("outside-legacy-profile", "No execution contract is implemented for this member."),
        },
        _ if owner.starts_with("System.Runtime.Remoting.") || owner == "System.Security.CodeAccessPermission" || owner == "System.Security.SecurityManager" =>
            ("unimplemented-legacy-mechanism", "No remoting transport, proxy, CAS stack walk or grant infrastructure exists; this unlisted surface is unsupported."),
        _ => return None,
    })
}

fn intrinsic_reference(assembly: &Assembly, mut token: u32) -> Result<bool> {
    for _ in 0..=assembly.type_refs.len() {
        match token >> 24 {
            1 => {
                let Some(reference) = assembly.type_refs.iter().find(|r| r.token == token) else {
                    return Ok(false);
                };
                token = reference.scope;
            }
            0x23 => {
                let Some(reference) = assembly.references.iter().find(|r| r.token == token) else {
                    return Ok(false);
                };
                return Ok(crate::runtime::binding::intrinsic_assembly_profile(
                    &reference.identity()?,
                )
                .is_some());
            }
            _ => return Ok(false),
        }
    }
    Ok(false)
}

pub fn inspect_assembly(assembly: &Assembly) -> Result<LegacyAssemblyReport> {
    let mut requirements = Vec::new();
    for member in &assembly.member_refs {
        if !matches!(member.signature, MemberRefSig::Method(_))
            || !intrinsic_reference(assembly, member.parent)?
        {
            continue;
        }
        let owner = assembly.type_name(member.parent)?;
        if let Some((classification, behavior)) = classify_member(&owner, &member.name) {
            requirements.push(LegacyRequirement {
                token: member.token,
                owner,
                member: member.name.clone(),
                signature: format!("{:?}", member.signature),
                classification,
                behavior,
            });
        }
    }
    let declarative_security = assembly
        .declarative_security
        .iter()
        .map(|row| {
            let mut prefix = String::new();
            for byte in row.permission_set.iter().take(32) {
                let _ = write!(prefix, "{byte:02x}");
            }
            LegacySecurityDeclaration {
                token: row.token,
                parent: row.parent,
                action: row.action,
                permission_set_bytes: row.permission_set.len(),
                permission_set_prefix_hex: prefix,
                enforced: false,
            }
        })
        .collect();
    let mut security_attributes = Vec::new();
    for (index, row) in assembly.custom_attributes.iter().enumerate() {
        let name = assembly.custom_attribute_type_name(row)?;
        if matches!(
            name.as_str(),
            "System.Security.SecurityCriticalAttribute"
                | "System.Security.SecuritySafeCriticalAttribute"
                | "System.Security.SecurityTransparentAttribute"
                | "System.Security.SecurityRulesAttribute"
                | "System.Security.AllowPartiallyTrustedCallersAttribute"
                | "System.Security.SuppressUnmanagedCodeSecurityAttribute"
        ) {
            // The vector preserves the actual Table 12 row order; its public
            // raw attribute records do not separately store that row token.
            let token = 0x0c00_0000 | (index as u32 + 1);
            security_attributes.push(LegacySecurityAttribute {
                token,
                parent: row.parent,
                type_name: name,
                enforced: false,
            });
        }
    }
    Ok(LegacyAssemblyReport {
        policy: LegacyPolicyReport::current(),
        assembly: assembly.identity()?.to_string(),
        requirements,
        declarative_security,
        security_attributes,
    })
}

impl LegacyAssemblyReport {
    pub fn to_json(&self) -> String {
        let mut out = format!("{{\"schema_version\":1,\"assembly\":{},\"policy\":{},\"executed_guest_code\":false,\"reachability_proven\":false,\"requirements\":[", json(&self.assembly), self.policy.to_json());
        for (i, row) in self.requirements.iter().enumerate() {
            if i != 0 {
                out.push(',');
            }
            let _ = write!(out, "{{\"token\":{},\"owner\":{},\"member\":{},\"signature\":{},\"classification\":{},\"behavior\":{}}}",
                row.token, json(&row.owner), json(&row.member), json(&row.signature), json(row.classification), json(row.behavior));
        }
        out.push_str("],\"declarative_security\":[");
        for (i, row) in self.declarative_security.iter().enumerate() {
            if i != 0 {
                out.push(',');
            }
            let _ = write!(out, "{{\"token\":{},\"parent\":{},\"action\":{},\"permission_set_bytes\":{},\"permission_set_prefix_hex\":{},\"enforced\":false}}",
                row.token,row.parent,row.action,row.permission_set_bytes,json(&row.permission_set_prefix_hex));
        }
        out.push_str("],\"security_attributes\":[");
        for (i, row) in self.security_attributes.iter().enumerate() {
            if i != 0 {
                out.push(',');
            }
            let _ = write!(
                out,
                "{{\"token\":{},\"parent\":{},\"type_name\":{},\"enforced\":false}}",
                row.token,
                row.parent,
                json(&row.type_name)
            );
        }
        out.push_str("],\"scope\":\"Read-only metadata evidence; signatures are recorded but reachability and complete API admission are not certified. Declarative security blobs and attributes confer no sandbox or authority.\"}");
        out
    }
}

impl fmt::Display for LegacyAssemblyReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "{}\nAssembly: {}", self.policy, self.assembly)?;
        for row in &self.requirements {
            writeln!(
                f,
                "  0x{:08x} {}::{} [{}]: {}",
                row.token, row.owner, row.member, row.classification, row.behavior
            )?;
        }
        for row in &self.declarative_security {
            writeln!(f, "  DeclSecurity 0x{:08x}, parent 0x{:08x}, action {}, {} bytes: retained, NOT ENFORCED", row.token,row.parent,row.action,row.permission_set_bytes)?;
        }
        for row in &self.security_attributes {
            writeln!(
                f,
                "  {} on 0x{:08x}: metadata, NOT ENFORCED",
                row.type_name, row.parent
            )?;
        }
        write!(f, "No guest code executed; metadata references do not establish IL reachability or a security boundary")
    }
}

fn json(value: &str) -> String {
    let mut out = String::from("\"");
    for c in value.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c <= '\u{1f}' => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}
