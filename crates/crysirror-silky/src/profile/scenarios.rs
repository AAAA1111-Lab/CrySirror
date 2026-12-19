//! Story modules reviewed for the installed Kimaten profile. A name seen in
//! another script is not sufficient to bind executable scenario data.
use super::{read, verify_bytes};
use crate::mes::Module;
use anyhow::{Context, Result};
use crysirror_core::service::ClientStorage;

pub(crate) const OPENING: &str = "01.MES";

struct Scenario {
    name: &'static str,
    sha256: &'static str,
}

const SCENARIOS: &[Scenario] = &[
    Scenario {
        name: OPENING,
        sha256: "e86a6c1cbc081bf19ccf8092970409b545402b9e17ee0607546fc74906cd6696",
    },
    Scenario {
        name: "01_02.MES",
        sha256: "f59a46dfb45072fca36d5acd0804080c7e42790817307fcde437e232e5a21175",
    },
    Scenario {
        name: "02.MES",
        sha256: "5b0d4607ab44f9f4b67fd55f27304d55e0a813c9bee357dc65936dcc1358a232",
    },
    Scenario {
        name: "02_02.MES",
        sha256: "3b10da4fcfed0dac06d1f070d673d748ebcfb118e967d2c8e702a2d87a21ef36",
    },
    Scenario { name: "02_A-2.MES", sha256: "a02f7ad68e5454e7a43e53d0af55f5c6c7fa58e33e10e2e06c37eb1f1b1032ea" },
    Scenario { name: "02_B-2.MES", sha256: "0cb0108225b169e503b51bfdcb190c5439d01dcd0c9b121b4981492818e758c2" },
    Scenario { name: "02_03.MES", sha256: "c64b93b7c990b3ec13c3412ec655984c57e7f7bf10cfb38abaf5cf8010c94bb7" },
    Scenario { name: "02_04.MES", sha256: "43f250d30951cee67ea4b3128b663fd35bed73f287e7a4537ebdbbf28290a2e7" },
    Scenario { name: "02_05.MES", sha256: "53d94a3963cee4d897701743f392d0660d42e37be96d59187db11bff4cefdceb" },
    Scenario { name: "02_06.MES", sha256: "74ec69acb493084c7d241af96f2754412a7a0ac7e19a9f899bbcdfd8c14dca51" },
    Scenario { name: "02_07.MES", sha256: "57569f80e942a873ba938872a1b49cf48409f4335a45a5b00b1c8eacc1b582b1" },
    Scenario { name: "02_07_Q2.MES", sha256: "3e7be6708c570965b94953ea7591b1ee7c5330062c31134784a536532b807479" },
    Scenario { name: "02_08.MES", sha256: "2a27ba9b6284ad5b5b326346bd88ab83479d3484317f8c3e787b92f754be13e2" },
    Scenario { name: "03.MES", sha256: "b564352d2601993fef65b0045eff9316d59fbd6af09e9a76223bacd5e0705414" },
    Scenario { name: "03_02.MES", sha256: "2e74a3d910d82e6247aa5bcc7450cbb59e6a47fc594dace700ca0a5129582823" },
    Scenario { name: "03_03.MES", sha256: "b2cba792f67540cbd10fc81ec99e5263e003c49afcebc64c61021001097545e0" },
    Scenario { name: "03_03_103.MES", sha256: "cd4d4dbcac2863cf8252250b43c62973c6bd596063ecdce0a8027d2e0afa4f42" },
    Scenario { name: "03_03_A-3.MES", sha256: "ce2b67fe725948f4498e3ef293571ff26953149f395ac7fa741c4b11ca5d1d9a" },
    Scenario { name: "03_03_B-3.MES", sha256: "bca0e9b5800d19a460d825dbefd8ee4319fcb85080358afd60d902d45fb35a91" },
    Scenario { name: "03_03_C-3.MES", sha256: "b5bad1afb793f20cdbe99df7ec9575450bb060e396721648f9a366e46996141b" },
    Scenario { name: "03_03_D-3.MES", sha256: "4c3439fd6b19ea7050d5973fe9fe3d5e78aa6712acb8cc1dde3050ce3b56c56c" },
    Scenario { name: "03_04.MES", sha256: "0401a89c00d66f31c46cbfe446e1d08447e3120ea5c11a9d80ad0ab1aae3424c" },
    Scenario { name: "04.MES", sha256: "00f525c46638cf4e210a70f0b5a8d49c42f6b0776e6b972c0d572e3bad4ea183" },
    Scenario { name: "04_02.MES", sha256: "1d026d7c1454c11f3da5de9ba77531103b29e2c2b37c4a7cf0593534b3d3321f" },
    Scenario { name: "04_03.MES", sha256: "4b977706ce9aece061c1e6bac83acd17415d26e5a928eb47fb2d4b28c33a7a1d" },
    Scenario { name: "04_03_A-4.MES", sha256: "374fff0ed00decfc2879070d971d9bdd7a17141ca791abf86fe53e270f08a29f" },
    Scenario { name: "04_03_B-4.MES", sha256: "3672cf25a66490ef3066c15fd3c60604bdb50269ba739f232b152428a2149e46" },
    Scenario { name: "04_03_E-4.MES", sha256: "31b626628bfa8a895d55a7b186c09447440568a9d90a956788d7c427ac80e440" },
    Scenario { name: "04_103.MES", sha256: "fb8b4a90bed115bb4af7ebfdca9c4433b9b22f6b3cd672c2600b3966d1082b70" },
    Scenario { name: "04_04.MES", sha256: "9a0ba2177fc96062ff7dfaca59939553a0a6fcde37b780f8b0b8fbabc94bbde0" },
    Scenario { name: "04_05.MES", sha256: "500851c70b7dd1414e3250c3bb17bacdcc0dea9d172c1412510ba8b752b97b85" },
    Scenario { name: "05_BAD1.MES", sha256: "0471fe678f0d97ea8ad9ce421d9bcd2460de4130730573386e83d14cdd2614bd" },
    Scenario { name: "05.MES", sha256: "48cc0c861cab51db52d2da6b21c6a150572c16d01b2a7e5d57dc5af23c88bbe7" },
    Scenario { name: "05_01_103.MES", sha256: "0f100fe332a705a2f29b0d4b7ef1a6958e9d98ffc89c205d9e86e4307740b480" },
    Scenario { name: "05_01_103_A.MES", sha256: "352edb3b79e380bdf3bfbf08ae8a2bc5f9abed2a6388000e7b1673fd69a3cf44" },
    Scenario { name: "05_01_201.MES", sha256: "d69ea6991ba95912c7cc4af8d15dd652fcdac5113777a777b1de12d21606b78a" },
    Scenario { name: "05_01_201_A.MES", sha256: "44c3a5da6d3f7162fba1b76792f1021fbdd81c5fd9d2ba02c8900f1b076b0b85" },
    Scenario { name: "05_01_202.MES", sha256: "d496173ac6cecdbe70c05dcb565a75a8aa02f73f12559a9572f089d35b8bd1a3" },
    Scenario { name: "05_01_202_A.MES", sha256: "e9e0d93cecce0a5ff1ac2ca6087a3bcfa8f67881e0ddacca8cc23a2b4da01d52" },
    Scenario { name: "05_01_A.MES", sha256: "55380a367e847d48b468d304d35e0886ad47257eb87b4507a61f4337846cc8bf" },
    Scenario { name: "05_02.MES", sha256: "539f647a9d97959c6c68636b2bd85361b813326453f0581c6e4adabd189109fd" },
    Scenario { name: "05_03_1.MES", sha256: "320e05d1671844f39876d1beed84f7014c112e91892b110a8e6750f2c692a525" },
    Scenario { name: "05_03_2.MES", sha256: "d24871a62d4fd258f233f0b034085584b6cde7765e3209b5fb48414ac2773466" },
    Scenario { name: "05_03_3.MES", sha256: "a5765816d541308cd1597507294b680b39ee52a5212dea54d09ebdfa1eace139" },
    Scenario { name: "05_03_4.MES", sha256: "ff44fc2577082cb505b88c5936f2375ae736bd3b4c855844064dc97b6faa41ee" },
    Scenario { name: "05_03_5.MES", sha256: "d93254d4b79ecbcc78570d0cb319795aa7f5f988b8bfdd535884fdca8172d64a" },
    Scenario { name: "05_04.MES", sha256: "66238c89c1daa11ebcae47c3cdf7952aad7ddadd2c504084b0993b1a55309d94" },
    Scenario { name: "05_BAD2.MES", sha256: "99e559659604395a6f935e6e5378cbb333444eec93b601dcdaf90d6182eb24a4" },
    Scenario { name: "06_1.MES", sha256: "b756e92dfc68601891f58b72afa8cd388cd5b794189a56994db0aa39f11827e9" },
    Scenario { name: "06_2.MES", sha256: "dd7703c0d7d805d42c140af41bddef15d63a1c8d8cdf303cb3200051c86bc5a2" },
    Scenario { name: "06_BAD3.MES", sha256: "16a53a8ad584a42cef7cc32044e3783256d1b432c4666dca4b62c1ee19ce86fa" },
    Scenario { name: "06_TRUE.MES", sha256: "9050f50e6599be28bf5f0b33095c1adbe3882620205f944ebeaeeafeb6a54121" },
];

pub(crate) fn admitted(name: &str) -> bool {
    SCENARIOS.iter().any(|entry| entry.name == name)
}

fn lookup(path: &str) -> Result<&'static Scenario> {
    let name = path
        .strip_prefix("silky/script/")
        .context("invalid Silky scenario mount")?;
    SCENARIOS
        .iter()
        .find(|m| m.name == name)
        .with_context(|| format!("unreviewed Kimaten transfer target {path}"))
}

impl Scenario {
    fn parse(&self, bytes: Vec<u8>) -> Result<Module> {
        verify_bytes(&bytes, self.sha256, self.name)?;
        Module::parse(self.name, bytes)
    }
}

pub(crate) fn load(storage: &dyn ClientStorage, path: &str) -> Result<Module> {
    let module = lookup(path)?;
    module.parse(read(storage, path, 2 << 20)?)
}

#[cfg(test)]
pub(crate) fn installed(name: &str, directory: &std::path::Path) -> Result<Module> {
    lookup(&format!("silky/script/{name}"))?.parse(std::fs::read(directory.join(name))?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires the installed Kimaten scenario catalogue"]
    fn installed_story_catalogue_decodes_all_numbered_modules() -> Result<()> {
        let directory = std::env::var_os("KIMATEN_SCENE_SCRIPTS")
            .context("missing KIMATEN_SCENE_SCRIPTS")?;
        let mut seen = std::collections::BTreeSet::new();
        for scenario in SCENARIOS {
            assert!(seen.insert(scenario.name));
            let module = installed(scenario.name, std::path::Path::new(&directory))?;
            assert_eq!(module.name(), scenario.name);
        }
        assert_eq!(seen.len(), 52);
        Ok(())
    }

    #[test]
    fn scenario_admission_requires_the_reviewed_mount_name_and_bytes() {
        let next = lookup("silky/script/02_02.MES").unwrap();
        assert_eq!(next.name, "02_02.MES");
        assert!(next.parse(vec![0; 9]).is_err());
        for path in [
            "02_02.MES",
            "silky/data/02.MES",
            "silky/script/../script/02.MES",
            "silky/script/02.MES/extra",
            "silky/script/_SAMPLE.MES",
        ] {
            assert!(lookup(path).is_err(), "{path}");
        }
    }
}
