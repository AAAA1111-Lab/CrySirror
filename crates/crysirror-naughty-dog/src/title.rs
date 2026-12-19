// SPDX-License-Identifier: MPL-2.0
//! Per-disc layout of the PS3 Naughty Dog titles sharing this adapter.
//!
//! Uncharted 1–3 keep `PS3_GAME/USRDIR/build/main` but number their level,
//! actor and module archives per build. Only the layout lives here; each
//! title's native semantics stay in the modules that implement them.

/// The disc layout of one title.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Title {
    /// Config and detection key (`uc1`, `uc2`, `uc3`).
    pub id: &'static str,
    pub name: &'static str,
    /// Level manifest and package archive stem (`pakNN.txt`, `pakNN.psarc`).
    pub levels: &'static str,
    /// Actor package archive.
    pub actors: &'static str,
    /// DC modules: a `.psarc` archive, or a directory of `.bin` files.
    pub modules: &'static str,
    /// Text catalogues: a `.psarc` archive, or a directory.
    pub text: &'static str,
    /// The DC VM, state scripts and task graph of `crate::game` run this
    /// title's modules. Without them only the level viewer runs.
    pub scripts: bool,
    /// Packages use the UC1/UC2 item directory (`crate::package`).
    pub packages: bool,
    /// The BCAS20097 01.00 EBOOT addresses (rain curve, SPU jobs) apply.
    pub uc2_eboot: bool,
}

pub const UC1: Title = Title {
    id: "uc1",
    name: "Naughty Dog (Uncharted)",
    levels: "pak19",
    actors: "actor20.psarc",
    modules: "dc1",
    text: "text1",
    // UC1 DC modules (`ScriptFile` roots, class-tagged values) run in the
    // shared VM; behaviour is `igc`, state objects and task managers
    // instead of state scripts (`crate::ss_uc1`).
    scripts: true,
    packages: true,
    uc2_eboot: false,
};

pub const UC2: Title = Title {
    id: "uc2",
    name: "Naughty Dog (Uncharted 2)",
    levels: "pak22",
    actors: "actor27.psarc",
    modules: "dc1.psarc",
    text: "text1.psarc",
    scripts: true,
    packages: true,
    uc2_eboot: true,
};

pub const UC3: Title = Title {
    id: "uc3",
    name: "Naughty Dog (Uncharted 3)",
    levels: "pak23",
    actors: "actor33.psarc",
    modules: "bin.psarc",
    text: "text1.psarc",
    // The DC VM is shared (two added opcodes); state scripts are copied
    // into the UC2 layout at load (`Dc::uc3_state_script`).
    scripts: true,
    // Story level packages (`airport-1.pak`) carry the UC2 item kinds
    // (PM_COLLECTION_2, VRAM_DESC, LIGHT_TABLE_1, ...); `-ingame` packages
    // are numbered (`airport-1-ingame12.pak`).
    packages: true,
    uc2_eboot: false,
};

pub const TITLES: [Title; 3] = [UC2, UC1, UC3];

impl Title {
    pub fn by_id(id: &str) -> Option<Self> {
        TITLES.into_iter().find(|t| t.id == id)
    }
    pub fn manifest(&self) -> String {
        format!("{}.txt", self.levels)
    }
    pub fn package_archive(&self) -> String {
        format!("{}.psarc", self.levels)
    }
}

impl Default for Title {
    fn default() -> Self {
        UC2
    }
}
