// SPDX-License-Identifier: MPL-2.0
//! The installed PC game: archive lookup, game detection and decoding.

use crate::{
    cps, lnd, lnk,
    machine::Scripts,
    profile::{PROFILES, Profile},
    prt, waf,
};
use anyhow::{Context, Result, bail, ensure};
use std::{
    collections::HashMap,
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::PathBuf,
};

/// Read access to the game folder. Names compare without ASCII case.
pub trait Files {
    /// Size of a file in the game folder, or nothing when it does not exist.
    fn size(&self, name: &str) -> Result<Option<u64>>;
    fn read(&self, name: &str, offset: u64, length: usize) -> Result<Vec<u8>>;
}

/// A folder on disk, with the files of its folders as `folder/name`.
pub struct Folder(HashMap<String, PathBuf>);

impl Folder {
    pub fn open(path: impl Into<PathBuf>) -> Result<Self> {
        let path = path.into();
        let mut files = HashMap::new();
        let mut folders = vec![(String::new(), path)];
        while let Some((prefix, path)) = folders.pop() {
            for entry in std::fs::read_dir(&path).with_context(|| path.display().to_string())? {
                let entry = entry?;
                let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
                if prefix.is_empty() && entry.file_type()?.is_dir() {
                    folders.push((format!("{name}/"), entry.path()));
                } else {
                    files.insert(format!("{prefix}{name}"), entry.path());
                }
            }
        }
        Ok(Self(files))
    }
}

impl Files for Folder {
    fn size(&self, name: &str) -> Result<Option<u64>> {
        let path = self.0.get(&name.to_ascii_lowercase());
        path.map(|path| Ok(std::fs::metadata(path)?.len()))
            .transpose()
    }

    fn read(&self, name: &str, offset: u64, length: usize) -> Result<Vec<u8>> {
        let path = self
            .0
            .get(&name.to_ascii_lowercase())
            .with_context(|| format!("{name} is missing"))?;
        let mut file = File::open(path)?;
        file.seek(SeekFrom::Start(offset))?;
        let mut data = vec![0; length];
        file.read_exact(&mut data)?;
        Ok(data)
    }
}

struct Archive {
    file: &'static str,
    entries: HashMap<String, lnk::Entry>,
}

impl Archive {
    fn open(files: &dyn Files, file: &'static str) -> Result<Option<Self>> {
        let Some(size) = files.size(file)? else {
            return Ok(None);
        };
        let head = files.read(file, 0, lnk::HEADER)?;
        let length = lnk::index_len(&head)?;
        ensure!(length as u64 <= size, "{file} is shorter than its index");
        let index = lnk::index(&files.read(file, 0, length)?, size).context(file)?;
        let entries = index
            .into_iter()
            .map(|entry| (entry.name.to_ascii_lowercase(), entry));
        Ok(Some(Self {
            file,
            entries: entries.collect(),
        }))
    }

    fn read(&self, files: &dyn Files, name: &str) -> Result<Vec<u8>> {
        let entry = self
            .entries
            .get(&name.to_ascii_lowercase())
            .with_context(|| format!("{} has no {name}", self.file))?;
        let raw = files.read(self.file, entry.offset as u64, entry.size)?;
        if entry.packed {
            lnd::unpack_file(&raw).with_context(|| name.to_owned())
        } else {
            Ok(raw)
        }
    }
}

/// The profile whose archives and start scenario are there. Archives of the same names
/// that belong to other engines do not count.
pub fn detect(files: &dyn Files) -> Result<Option<&'static Profile>> {
    for profile in PROFILES {
        let names = &profile.archives;
        let size = files.size(names.scripts)?;
        if size.is_none_or(|size| size < lnk::HEADER as u64)
            || !files.read(names.scripts, 0, 4)?.starts_with(b"LNK\0")
        {
            continue;
        }
        let scripts = Archive::open(files, names.scripts)?;
        let start = format!("{}.scr", profile.start);
        if scripts.is_some_and(|scripts| scripts.entries.contains_key(&start))
            && files.size(names.voices)?.is_some()
        {
            return Ok(Some(profile));
        }
    }
    Ok(None)
}

pub struct Game {
    pub profile: &'static Profile,
    files: Box<dyn Files + Send + Sync>,
    scripts: Archive,
    backgrounds: Archive,
    characters: Archive,
    voices: Archive,
    sounds: Option<Archive>,
    music: Option<Archive>,
    system: Option<Archive>,
}

impl Game {
    /// Other games of the engine are refused, since their instruction layouts are
    /// unknown.
    pub fn open(files: Box<dyn Files + Send + Sync>) -> Result<Self> {
        let profile = detect(&*files)?.context("not a KID game with a known profile")?;
        let scripts = Archive::open(&*files, profile.archives.scripts)?.context("scripts")?;
        Self::with(profile, scripts, files)
    }

    fn with(
        profile: &'static Profile,
        scripts: Archive,
        files: Box<dyn Files + Send + Sync>,
    ) -> Result<Self> {
        let need =
            |name| Archive::open(&*files, name)?.with_context(|| format!("{name} is missing"));
        let names = &profile.archives;
        let backgrounds = need(names.backgrounds)?;
        let (characters, voices) = (need(names.characters)?, need(names.voices)?);
        let sounds = Archive::open(&*files, names.sounds)?;
        let music = Archive::open(&*files, names.music)?;
        let system = Archive::open(&*files, names.system)?;
        Ok(Self {
            profile,
            scripts,
            backgrounds,
            characters,
            voices,
            sounds,
            music,
            system,
            files,
        })
    }

    pub fn script_names(&self) -> Vec<String> {
        let mut names: Vec<_> = self
            .scripts
            .entries
            .keys()
            .filter_map(|name| Some(name.strip_suffix(".scr")?.to_owned()))
            .collect();
        names.sort_unstable();
        names
    }

    fn image(&self, archive: &Archive, name: &str) -> Result<prt::Image> {
        let data = archive.read(&*self.files, &format!("{name}.cps"))?;
        prt::decode(&cps::unpack(&data)?).with_context(|| name.to_owned())
    }

    /// A picture by the program's archive number: 0 `chara`, 1 `bg`, 3 `system`.
    /// Names may end in `.cps`; `0x42c060` also reads `.bmp`, which no script names.
    pub fn picture(&self, archive: i32, name: &str) -> Result<prt::Image> {
        let lower = name.to_ascii_lowercase();
        let name = match lower.rsplit_once('.') {
            None => name,
            Some((stem, "cps")) => &name[..stem.len()],
            Some((_, extension)) => bail!("KID picture {name}: .{extension} is not read"),
        };
        match archive {
            0 => self.character(name),
            1 => self.background(name),
            3 => self.image(self.system.as_ref().context("system.dat is missing")?, name),
            _ => bail!("KID archive {archive} has no pictures"),
        }
    }

    /// The `PRT` file of a picture as the program finds it (`0x40d860`): by its exact
    /// name in archive 0 `chara`, 1 `bg` or 3 `system`, `.cps` optional.
    pub fn picture_file(&self, archive: i32, name: &str) -> Result<Vec<u8>> {
        let lower = name.to_ascii_lowercase();
        let name = match lower.rsplit_once('.') {
            None => name,
            Some((stem, "cps")) => &name[..stem.len()],
            Some((_, extension)) => bail!("KID picture {name}: .{extension} is not read"),
        };
        let found = match archive {
            0 => &self.characters,
            1 => &self.backgrounds,
            3 => self.system.as_ref().context("system.dat is missing")?,
            _ => bail!("KID archive {archive} has no pictures"),
        };
        let data = found.read(&*self.files, &format!("{name}.cps"))?;
        cps::unpack(&data).with_context(|| name.to_owned())
    }

    pub fn background(&self, name: &str) -> Result<prt::Image> {
        self.image(&self.backgrounds, name)
    }

    pub fn character(&self, name: &str) -> Result<prt::Image> {
        let lower = name.to_ascii_lowercase();
        let exists = |name: &str| self.characters.entries.contains_key(&format!("{name}.cps"));
        let shorter = || {
            let endings = self.profile.endings.iter();
            let mut names =
                endings.filter_map(|ending| lower.strip_suffix(&ending.to_ascii_lowercase()));
            names.find(|name| exists(name))
        };
        let found = if exists(&lower) { None } else { shorter() };
        self.image(&self.characters, found.unwrap_or(&lower))
    }

    fn sound_in(&self, archive: Option<&Archive>, name: &str) -> Result<waf::Sound> {
        let archive = archive.context("the game has no archive for this sound")?;
        waf::decode(&archive.read(&*self.files, &format!("{name}.waf"))?)
            .with_context(|| name.to_owned())
    }

    pub fn voice(&self, name: &str) -> Result<waf::Sound> {
        self.sound_in(Some(&self.voices), name)
    }

    pub fn sound(&self, name: &str) -> Result<waf::Sound> {
        self.sound_in(self.sounds.as_ref(), name)
    }

    /// The music file of a track number, where the profile knows the names.
    pub fn track(&self, number: i32) -> Option<String> {
        Some(format!("{}{number:02}", self.profile.track_prefix?))
    }

    /// The file of a movie, if the game has it: an MPEG-1 program stream whose first
    /// byte is 0xff.
    pub fn movie(&self, name: &str) -> Result<Option<String>> {
        let Some([folder, extension]) = self.profile.movies else {
            return Ok(None);
        };
        let file = format!("{folder}/{}.{extension}", name.to_ascii_lowercase());
        if self.files.size(&file)?.is_none() {
            return Ok(None);
        }
        let head = self.files.read(&file, 0, 4)?;
        ensure!(
            matches!(head[..], [0 | 0xff, 0, 1, 0xba]),
            "{file} is not an MPEG stream"
        );
        Ok(Some(file))
    }

    /// Music by file name.
    pub fn music(&self, name: &str) -> Result<waf::Sound> {
        self.sound_in(self.music.as_ref(), name)
    }

    pub fn music_names(&self) -> Vec<String> {
        let mut names: Vec<_> = self
            .music
            .iter()
            .flat_map(|a| a.entries.keys().cloned())
            .collect();
        names.sort_unstable();
        names
    }
}

impl Scripts for Game {
    fn script(&self, name: &str) -> Result<Vec<u8>> {
        self.scripts.read(&*self.files, &format!("{name}.scr"))
    }

    fn picture_file(&self, archive: i32, name: &str) -> Result<Vec<u8>> {
        Game::picture_file(self, archive, name)
    }
}
