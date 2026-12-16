// SPDX-License-Identifier: MPL-2.0
//! Exact default PlayerLoop data for the verified 2021.3.33f1 Win64 IL2CPP
//! player. These guest identities are not host pointers or scheduled callbacks.
use crate::{class_layout::FieldStorage, code::Architecture, types::RegisteredTypes};
use anyhow::{Context, Result, ensure};
use crysirror_resource::pe::PeData;
use std::{collections::HashSet, ops::Range};

impl UpdateCellRva {
    pub(crate) fn v29_opaque(self) -> u32 {
        self.0
    }
}
impl ConditionEntryRva {
    pub(crate) fn v29_opaque(self) -> u32 {
        self.0
    }
}

const CORE: &str = "UnityEngine.CoreModule.dll";
const LOW_LEVEL: &str = "UnityEngine.LowLevel";
const LOOP_NS: &str = "UnityEngine.PlayerLoop";
const ORIGINAL_SHA: [u8; 32] = [
    0xc3, 0x5b, 0xd5, 0x93, 0x1c, 0x22, 0x3a, 0xdc, 0xd6, 0xb4, 0x3a, 0x4c, 0x35, 0xc8, 0xd1, 0x7b,
    0x1e, 0xd5, 0x82, 0x95, 0xf7, 0x91, 0x3c, 0xb8, 0x26, 0x3a, 0xc8, 0x72, 0x98, 0xb9, 0x8e, 0x88,
];
type OriginalRow = (Option<&'static str>, u16, u32, u32);
const ORIGINAL_ROWS: [OriginalRow; 127] = include!("playerloop_v29_rows.in");

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct LoopType {
    pub definition: u32,
    pub by_value: u32,
}

/// UnityPlayer +0x58 points to a mutable native function *cell*. Calling
/// this number would be invalid. Only the owning engine may dispatch it.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct UpdateCellRva(u32);

/// UnityPlayer +0x60 stores a native entry, unlike UpdateCellRva.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct ConditionEntryRva(u32);

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DefaultLoopRecord {
    pub type_id: Option<LoopType>,
    pub descendants: u16,
    pub update_cell: Option<UpdateCellRva>,
    pub condition_entry: Option<ConditionEntryRva>,
}

/// Public PlayerLoopSystem projection of verified *default* rows. A leaf's
/// subSystemList is null, not a zero-element array. All default updateDelegate
/// fields are null, so there is no stored managed reference in this snapshot.
#[derive(Debug, Eq, PartialEq)]
pub struct DefaultLoopSystem {
    pub type_id: Option<LoopType>,
    pub subsystems: Option<Box<[DefaultLoopSystem]>>,
    pub update_cell: Option<UpdateCellRva>,
    pub condition_entry: Option<ConditionEntryRva>,
}

/// Registered flat ABI, nominally distinct from the public nested struct.
/// Default rows all have a null managed updateDelegate.
#[derive(Debug)]
pub struct VerifiedPlayerLoopV29 {
    internal: LoopType,
    public: LoopType,
    update_delegate: LoopType,
    default: Box<[DefaultLoopRecord]>,
}

fn rva(pe: &PeData<'_>, va: u64) -> Result<u32> {
    Ok(va
        .checked_sub(pe.image_base())
        .context("VA below UnityPlayer")?
        .try_into()?)
}

fn word(pe: &PeData<'_>, rva: u32) -> Result<u64> {
    Ok(u64::from_le_bytes(pe.rva_slice(rva, 8)?.try_into()?))
}

fn match_engine(pe: &PeData<'_>) -> Result<()> {
    ensure!(
        pe.sha256() == ORIGINAL_SHA,
        "unverified UnityPlayer build for Win64 v29 PlayerLoop"
    );
    // RuntimeInitializeOnLoads native registration: domain_get, lookup,
    // assembly_get_image, then a zero stored into the assembly slot if
    // lookup fails, followed by a jump over its entries.
    ensure!(
        pe.rva_slice(0x630e58, 6)? == [0xff, 0x15, 0x3a, 0x87, 0x50, 0x01]
            && pe.rva_slice(0x630e64, 7)? == [0x41, 0xff, 0xd6, 0x48, 0x85, 0xc0, 0x74]
            && pe.rva_slice(0x630e7d, 3)? == [0x49, 0x8b, 0xcc]
            && pe.rva_slice(0x630e8a, 6)? == [0x0f, 0x84, 0xfa, 0, 0, 0],
        "unverified original v29 initialization assembly dispatch"
    );
    let data_path_name=b"UnityEngine.Application::get_dataPath\0";
    let data_path=rva(pe,word(pe,0x1a63000+283*8)?)?;
    ensure!(pe.rva_slice(data_path,data_path_name.len())?==data_path_name
        && rva(pe,word(pe,0x1a69830+283*8)?)?==0xf0920
        && pe.rva_slice(0xf0954,5)?==[0xe8,0x07,0x07,0x53,0],
        "unverified v29 Application.dataPath icall registration");
    for (index, method, entry) in [
        (2713, "GetDefaultPlayerLoopInternal", 0x72620),
        (2714, "GetCurrentPlayerLoopInternal", 0x76490),
        (2715, "SetPlayerLoopInternal", 0x76600),
    ] {
        let name = format!("UnityEngine.LowLevel.PlayerLoop::{method}\0");
        let target = rva(pe, word(pe, 0x1a63000 + 8 * index)?)?;
        ensure!(
            pe.rva_slice(target, name.len())? == name.as_bytes()
                && rva(pe, word(pe, 0x1a69830 + 8 * index)?)? == entry,
            "UnityPlayer PlayerLoop icall table mismatch"
        );
    }
    Ok(())
}

fn top(types: &RegisteredTypes<'_, '_>, namespace: &str, name: &str) -> Result<LoopType> {
    let (definition, by_value) = types.metadata.by_value_type_index(CORE, namespace, name)?;
    Ok(LoopType {
        definition,
        by_value,
    })
}

fn nested(types: &RegisteredTypes<'_, '_>, parent: LoopType, name: &str) -> Result<LoopType> {
    let (definition, by_value) =
        types
            .metadata
            .named_nested_type_v29(CORE, parent.by_value, name)?;
    Ok(LoopType {
        definition,
        by_value,
    })
}

fn require_identity(types: &RegisteredTypes<'_, '_>, ty: LoopType, tag: u32) -> Result<()> {
    let (target, flags) = crate::types::type_row(&types.pe, types.table, ty.by_value)?;
    ensure!(
        target == u64::from(ty.definition) && flags >> 16 == tag,
        "PlayerLoop nominal by-value descriptor changed for {ty:?}: {target} {flags:#x}"
    );
    Ok(())
}

fn require_layout(
    types: &RegisteredTypes<'_, '_>,
    owner: LoopType,
    expected: &[(&str, u8, u32, Option<u32>)],
) -> Result<()> {
    require_identity(types, owner, 0x8011)?;
    let layout = types.class_layout(owner.definition)?;
    ensure!(
        layout.instance_size == 56 && layout.fields.len() == expected.len(),
        "PlayerLoop boxed layout changed: {} bytes / {} fields",
        layout.instance_size,
        layout.fields.len()
    );
    for (field, &(name, tag, bytes, identity)) in layout.fields.iter().zip(expected) {
        let offset = 0x10 + field.index * 8;
        ensure!(
            field.name == name
                && field.type_tag == tag
                && field.type_modifiers == 0
                && field.storage == FieldStorage::Instance { offset }
                && field.width == Some(bytes),
            "PlayerLoop field layout changed: {field:?}"
        );
        if let Some(definition) = identity {
            if tag == 0x1d {
                let (element, _) =
                    crate::types::type_row(&types.pe, types.table, field.type_index)?;
                ensure!(
                    Some(element)
                        == types
                            .table
                            .get(types.metadata.definition_byval(definition)? as usize),
                    "PlayerLoop vector field nominal element type changed: {field:?}"
                );
            } else {
                ensure!(
                    types.class_definition(field.type_index)? == definition,
                    "PlayerLoop field nominal type changed: {field:?}"
                );
            }
        }
    }
    Ok(())
}

/// Each row's count includes all descendants, not just immediate children.
fn validate_tree(rows: &[DefaultLoopRecord]) -> Result<()> {
    ensure!(
        !rows.is_empty() && rows.len() <= 1024,
        "invalid PlayerLoop row count"
    );
    ensure!(
        usize::from(rows[0].descendants) + 1 == rows.len() && rows[0].type_id.is_none(),
        "invalid PlayerLoop root"
    );
    let mut ends = Vec::new();
    for (i, row) in rows.iter().enumerate() {
        while ends.last() == Some(&i) {
            ends.pop();
        }
        let end = i + usize::from(row.descendants) + 1;
        ensure!(
            end <= ends.last().copied().unwrap_or(rows.len()),
            "PlayerLoop subtree at {i} escapes its parent"
        );
        if row.descendants != 0 {
            ends.push(end);
        }
    }
    Ok(())
}

/// Nominal-only admission of the canonical public 40-byte value in
/// closed metadata such as Enumerable.ToArray<PlayerLoopSystem>. The
/// managed bridge, not the generic scalar lowerer, stores its references.
pub(crate) fn verify_public_value_layout(types: &RegisteredTypes, def: u32) -> Result<bool> {
    if types.metadata.version() != 29 || types.arch != Architecture::Amd64 {
        return Ok(false);
    }
    let (image, namespace, name, _) = types.metadata.layout_owner(def)?;
    if (image, namespace, name) != (CORE, LOW_LEVEL, "PlayerLoopSystem") {
        return Ok(false);
    }
    let public = top(types, LOW_LEVEL, "PlayerLoopSystem")?;
    let update = nested(types, public, "UpdateFunction")?;
    let sys_type = types.metadata.named_type("mscorlib", "System", "Type")?;
    ensure!(def == public.definition);
    require_identity(types, update, 0x12)?;
    require_layout(
        types,
        public,
        &[
            ("type", 0x12, 8, Some(sys_type)),
            ("subSystemList", 0x1d, 8, Some(public.definition)),
            ("updateDelegate", 0x12, 8, Some(update.definition)),
            ("updateFunction", 0x18, 8, None),
            ("loopConditionFunction", 0x18, 8, None),
        ],
    )?;
    Ok(true)
}

impl VerifiedPlayerLoopV29 {
    pub(crate) fn from_original(types: &RegisteredTypes<'_, '_>, player: &[u8]) -> Result<Self> {
        ensure!(
            types.metadata.version() == 29 && types.arch == Architecture::Amd64,
            "unsupported PlayerLoop metadata ABI"
        );
        ensure!(
            Architecture::from_pe(player)? == Architecture::Amd64,
            "wrong UnityPlayer architecture"
        );
        let pe = PeData::parse(player)?;
        match_engine(&pe)?;
        let internal = top(types, LOW_LEVEL, "PlayerLoopSystemInternal")?;
        let public = top(types, LOW_LEVEL, "PlayerLoopSystem")?;
        let update_delegate = nested(types, public, "UpdateFunction")?;
        require_identity(types, update_delegate, 0x12)?;
        let sys_type = types.metadata.named_type("mscorlib", "System", "Type")?;
        require_layout(
            types,
            internal,
            &[
                ("type", 0x12, 8, Some(sys_type)),
                ("updateDelegate", 0x12, 8, Some(update_delegate.definition)),
                ("updateFunction", 0x18, 8, None),
                ("loopConditionFunction", 0x18, 8, None),
                ("numSubSystems", 0x08, 4, None),
            ],
        )?;
        ensure!(verify_public_value_layout(types, public.definition)?);
        let mut seen = HashSet::new();
        let mut row_types = std::collections::HashMap::new();
        let mut default = Vec::with_capacity(ORIGINAL_ROWS.len());
        let in_section = |rva: u32, bytes: u32, required: u32, excluded: u32| {
            pe.sections().iter().any(|s| {
                s.characteristics & required == required
                    && s.characteristics & excluded == 0
                    && rva
                        .checked_sub(s.rva)
                        .and_then(|n| n.checked_add(bytes))
                        .is_some_and(|end| end <= s.virtual_size)
            })
        };
        for (name, descendants, update, condition) in ORIGINAL_ROWS {
            let type_id = if let Some(name) = name {
                let ty = if let Some((parent, leaf)) = name.split_once('/') {
                    let parent = *row_types
                        .get(parent)
                        .context("missing original preceding phase")?;
                    nested(types, parent, leaf)?
                } else {
                    let phase = top(types, LOOP_NS, name)?;
                    row_types.insert(name, phase);
                    phase
                };
                require_identity(types, ty, 0x8011)?;
                ensure!(
                    seen.insert(ty),
                    "duplicate nominal default PlayerLoop type {name}"
                );
                Some(ty)
            } else {
                None
            };
            ensure!(
                update == 0 || (update % 8 == 0 && in_section(update, 8, 0xc0000000, 0x20000000)),
                "update pointer cell outside UnityPlayer writable data"
            );
            ensure!(
                condition == 0 || in_section(condition, 1, 0x20000000, 0x80000000),
                "condition entry outside UnityPlayer executable code"
            );
            default.push(DefaultLoopRecord {
                type_id,
                descendants,
                update_cell: (update != 0).then_some(UpdateCellRva(update)),
                condition_entry: (condition != 0).then_some(ConditionEntryRva(condition)),
            });
        }
        validate_tree(&default)?;
        Ok(Self {
            internal,
            public,
            update_delegate,
            default: default.into_boxed_slice(),
        })
    }

    pub fn internal_type(&self) -> LoopType {
        self.internal
    }
    pub fn public_type(&self) -> LoopType {
        self.public
    }
    pub fn update_delegate_type(&self) -> LoopType {
        self.update_delegate
    }
    pub fn default_records(&self) -> &[DefaultLoopRecord] {
        &self.default
    }

    /// The public value shape as produced by the original registered
    /// InternalToPlayerLoopSystem converter, starting at the root.
    pub fn project_default_system(&self) -> DefaultLoopSystem {
        self.project_node(0)
    }

    fn project_node(&self, index: usize) -> DefaultLoopSystem {
        let row = &self.default[index];
        let subsystems = (row.descendants != 0).then(|| {
            self.children_of(index + 1..index + 1 + usize::from(row.descendants))
                .map(|child| self.project_node(child))
                .collect()
        });
        DefaultLoopSystem {
            type_id: row.type_id,
            subsystems,
            update_cell: row.update_cell,
            condition_entry: row.condition_entry,
        }
    }

    /// Indices suitable for preorder projection into a nested representation.
    /// Skips whole descendant ranges; preserves original sibling order.
    pub fn direct_children(&self, parent: usize) -> Option<impl Iterator<Item = usize> + '_> {
        let count = usize::from(self.default.get(parent)?.descendants);
        Some(self.children_of(parent + 1..parent + count + 1))
    }

    fn children_of(&self, range: Range<usize>) -> impl Iterator<Item = usize> + '_ {
        let mut next = range.start;
        std::iter::from_fn(move || {
            if next == range.end {
                return None;
            }
            let node = next;
            next += usize::from(self.default[node].descendants) + 1;
            Some(node)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tree_counts_are_transitive_and_may_not_cross_sibling_boundaries() -> Result<()> {
        let row = |descendants| DefaultLoopRecord {
            type_id: None,
            descendants,
            update_cell: None,
            condition_entry: None,
        };
        validate_tree(&[row(4), row(2), row(0), row(0), row(0)])?;
        assert!(validate_tree(&[row(4), row(2), row(2), row(0), row(0)]).is_err());
        assert!(validate_tree(&[row(3), row(2), row(0), row(0), row(0)]).is_err());
        assert!(validate_tree(&[]).is_err());
        Ok(())
    }

    #[test]
    #[ignore = "requires installed SAMABAKE_ROOT Win64 player"]
    fn installed_v29_typed_playerloop_original_topology() -> Result<()> {
        let root =
            std::path::PathBuf::from(std::env::var_os("SAMABAKE_ROOT").context("SAMABAKE_ROOT")?);
        let native = std::fs::read(root.join("GameAssembly.dll"))?;
        let metadata = std::fs::read(
            root.join("SamabakeScramble_Data/il2cpp_data/Metadata/global-metadata.dat"),
        )?;
        let loaded = crate::LoadedModule::load(metadata, native)?;
        let mut player = std::fs::read(root.join("UnityPlayer.dll"))?;
        let loop_ = loaded.verified_default_player_loop_v29(&player)?;
        let nodes = loop_.default_records();
        assert_eq!(
            loop_.internal_type(),
            LoopType {
                definition: 9847,
                by_value: 32593
            }
        );
        assert_eq!(
            loop_.public_type(),
            LoopType {
                definition: 9849,
                by_value: 32592
            }
        );
        assert_eq!(loop_.update_delegate_type().definition, 9848);
        assert_eq!(nodes.len(), 127);
        assert_eq!(
            nodes[1].type_id,
            Some(LoopType {
                definition: 9852,
                by_value: 36817
            })
        );
        let phases = loop_
            .direct_children(0)
            .context("original root")?
            .collect::<Vec<_>>();
        assert_eq!(phases, [1, 3, 11, 41, 55, 65, 70, 82]);
        for (&i, expected) in phases.iter().zip([1, 7, 29, 13, 9, 4, 11, 44]) {
            assert_eq!(loop_.direct_children(i).unwrap().count(), expected);
        }
        assert_eq!(
            nodes.iter().filter(|row| row.update_cell.is_some()).count(),
            118
        );
        assert_eq!(nodes[2].update_cell, Some(UpdateCellRva(0x1b25420)));
        let conditions = nodes
            .iter()
            .filter_map(|row| row.condition_entry)
            .collect::<Vec<_>>();
        assert_eq!(conditions, [ConditionEntryRva(0x4a2780)]);
        assert_eq!(nodes[41].condition_entry, conditions.first().copied());
        assert!(loop_.direct_children(nodes.len()).is_none());
        let public_root = loop_.project_default_system();
        fn check_projection(
            rows: &[DefaultLoopRecord],
            out: &DefaultLoopSystem,
            index: &mut usize,
        ) {
            let row = &rows[*index];
            *index += 1;
            let end = *index + usize::from(row.descendants);
            assert_eq!(row.type_id, out.type_id);
            assert_eq!(row.update_cell, out.update_cell);
            assert_eq!(row.condition_entry, out.condition_entry);
            match &out.subsystems {
                None => assert_eq!(row.descendants, 0),
                Some(children) => {
                    assert_ne!(row.descendants, 0);
                    assert!(!children.is_empty());
                    for child in children {
                        check_projection(rows, child, index);
                    }
                }
            }
            assert_eq!(*index, end);
        }
        let children = public_root
            .subsystems
            .as_ref()
            .context("missing projected phases")?;
        assert_eq!(children.len(), 8);
        assert_eq!(
            children
                .iter()
                .map(|n| n.subsystems.as_ref().unwrap().len())
                .collect::<Vec<_>>(),
            [1, 7, 29, 13, 9, 4, 11, 44]
        );
        let mut cursor = 0;
        check_projection(nodes, &public_root, &mut cursor);
        assert_eq!(cursor, nodes.len());

        // Changed input cannot inherit otherwise valid scopes/types.
        let last = player.last_mut().context("empty UnityPlayer")?;
        *last ^= 0xff;
        let err = loaded
            .verified_default_player_loop_v29(&player)
            .unwrap_err();
        assert!(err.to_string().contains("unverified UnityPlayer build"));
        Ok(())
    }
}
