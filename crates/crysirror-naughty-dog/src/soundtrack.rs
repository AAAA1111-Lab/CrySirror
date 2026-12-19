// SPDX-License-Identifier: MPL-2.0
//! Movie companions and the music-settings DC playlist used by the menu.
use crate::dc::Dc;
use anyhow::{Context, Result, ensure};
use crysirror_core::{
    path::{Mount, VfsPath},
    service::{AudioAsset, AudioParameters, EncodedAudio, AudioPlaybackInfo, AudioPreparePhase, AudioRequest, HostServices, PcmBus},
    state::ClientId,
};

const MOVIE: u32 = 0x30;
const MUSIC: u32 = 0x31;
const STINGER: u32 = 0x32;
const UC1_MUSIC_ARCHIVE: &str = "sound1/music.psarc";
const UC1_MUSIC_ENTRY_LIMIT: u64 = 16 << 20;

#[derive(Clone, Debug)]
struct Cue {
    name: String,
    gain: f32,
}

// BCAS20097 music-settings record. The array at +0xa8 has 8-byte entries:
// relocated filename, binary16 dB, two control bytes.
fn cues(dc: &Dc, id: u32) -> Result<(u8, Vec<Cue>)> {
    let &at = dc
        .symbols
        .get(&id)
        .context("unresolved music-settings playlist")?;
    ensure!(
        dc.mem.type_of(at)? == 0x40a4_3830,
        "music-settings playlist type"
    );
    let count = dc.mem.u32(at + 0xa8)?;
    ensure!(count <= 1024, "music playlist size");
    let entries = dc.mem.u32(at + 0xac)?;
    let mode = dc.mem.bytes(at, 1)?[0];
    let cues = (0..count)
        .map(|i| {
            let entry = entries + 8 * i;
            let name = dc.mem.cstr(dc.mem.u32(entry)?)?;
            let db = crate::anim::half((dc.mem.u32(entry + 4)? >> 16) as u16);
            ensure!(db.is_finite(), "invalid music gain");
            Ok(Cue {
                name,
                gain: 10f32.powf(db / 20.).min(4.),
            })
        })
        .collect::<Result<Vec<_>>>()?;
    Ok((mode, cues))
}

/// The UC1 music manager calls the active task settings helper (0x1db988)
/// which reads subnode +0x34 (0x51e024). The default background selection
/// loads the record's +0x1c StringId at 0x1db9b0..0x1db9c4. This differs
/// from the task entry stinger at +0x0c (0x52680c) and from the UC2 shadow.
fn uc1_menu_cues(dc: &Dc, subnode: u32) -> Result<Option<(u8, Vec<Cue>)>> {
    let mem = &dc.mem;
    let settings = mem.u32(subnode + 0x34)?;
    if settings == 0 { return Ok(None); }
    let id = mem.u32(settings + 0x1c)?;
    if id == 0 || id == crate::dc::sid("none") { return Ok(None); }
    let (mode, list) = uc1_playlist(dc, id)?;
    // Menu uses sequential mode with initial history -1.
    ensure!(mode == 1, "unverified UC1 menu music selection mode {mode}");
    Ok(Some((mode, list)))
}

fn uc1_playlist(dc: &Dc, id: u32) -> Result<(u8, Vec<Cue>)> {
    let mem = &dc.mem;
    let &at = dc.symbols.get(&id).context("unresolved UC1 task music playlist")?;
    ensure!(mem.type_of(at)? == 0x40a4_3830, "UC1 music playlist type");
    // 0x1dc580 reads the full word. Only the modes used by the
    // admitted sequential menu and single-entry stinger are accepted.
    let mode = mem.u32(at)?;
    ensure!(mode <= 1, "unverified UC1 playlist selection mode {mode}");
    let count = mem.u32(at + 0xd4)?;
    ensure!(count <= 1024, "UC1 music playlist size");
    let entries = mem.u32(at + 0xd8)?;
    let list = (0..count).map(|i| {
        // 0x1dc774..0x1dc798 uses stride 16, filename and f32 dB.
        let entry = entries + 16 * i;
        let name = mem.cstr(mem.u32(entry)?)?;
        ensure!(!name.is_empty() && !name.contains(['/', '\\'])
            && crate::dc::sid(&name) == mem.u32(entry + 4)?, "UC1 music filename/StringId");
        let db = mem.f32(entry + 8)?;
        ensure!(db.is_finite(), "UC1 music dB");
        // 0x1dcb8c..0x1dcbac caps at 0 dB and converts 10^(dB * .05).
        Ok(Cue { name, gain: 10f32.powf(db.min(0.) * 0.05) })
    }).collect::<Result<_>>()?;
    Ok((mode as u8, list))
}

fn open_uc1_music(host: &mut dyn HostServices, client: ClientId) -> Result<crysirror_resource::ArchiveMount> {
    use crysirror_resource::{DecodeContext, FormatRegistry};
    let mut registry = FormatRegistry::default();
    crysirror_formats_arc::register(&mut registry)?;
    let path = VfsPath::new(Mount::Asset, &format!("{}/{}", super::adapter::MAIN, UC1_MUSIC_ARCHIVE))?;
    let archive = host.storage(client)?.open_asset(&path)?;
    let mut context = DecodeContext::new(client);
    context.limits.max_entry_size = UC1_MUSIC_ENTRY_LIMIT;
    let (_, archive) = registry.open(archive, Some("sony/psarc"), &context)?;
    crysirror_resource::ArchiveMount::new(archive, context)
}

fn asset(directory: &str, name: &str) -> Result<VfsPath> {
    ensure!(
        !name.is_empty() && !name.contains(['/', '\\']),
        "invalid soundtrack name"
    );
    Ok(VfsPath::new(
        Mount::Asset,
        &format!("{}/sound1/{directory}/{name}.xvag", super::adapter::MAIN),
    )?)
}

struct Voice {
    channel: u32,
    path: VfsPath,
    ticket: Option<u64>,
    peak: f32,
}

impl Voice {
    fn start(
        host: &mut dyn HostServices,
        client: ClientId,
        channel: u32,
        path: VfsPath,
        bus: PcmBus,
        gain: f32,
    ) -> Result<Self> {
        let ticket = host.begin_audio(
            client,
            AudioRequest::PlayAsset {
                channel,
                source: AudioAsset {
                    path: path.clone(),
                    frame_limit: None,
                },
                intro: None,
                parameters: AudioParameters {
                    bus,
                    gain,
                    retain_on_finish: channel == MOVIE,
                    ..Default::default()
                },
            },
        )?;
        Ok(Self {
            channel,
            path,
            ticket: Some(ticket),
            peak: 0.,
        })
    }

    /// A voice from bytes already read out of an archive (UC3 keeps the
    /// film mixes inside `speech/english-sp.psarc`). `path` only names it.
    fn start_bytes(
        host: &mut dyn HostServices,
        client: ClientId,
        channel: u32,
        path: VfsPath,
        bytes: Vec<u8>,
        bus: PcmBus,
        gain: f32,
    ) -> Result<Self> {
        let ticket = host.begin_audio(
            client,
            AudioRequest::Play {
                channel,
                source: EncodedAudio { bytes: bytes.into(), frame_limit: None },
                intro: None,
                parameters: AudioParameters { bus, gain, retain_on_finish: channel == MOVIE, ..Default::default() },
            },
        )?;
        Ok(Self { channel, path, ticket: Some(ticket), peak: 0. })
    }

    fn stop(mut self, host: &mut dyn HostServices, client: ClientId) -> Result<()> {
        self.stop_live(host, client)
    }

    fn stop_live(&mut self, host: &mut dyn HostServices, client: ClientId) -> Result<()> {
        if let Some(ticket) = self.ticket {
            host.release_audio(client, ticket)?;
            self.ticket = None;
        }
        host.submit_audio(
            client,
            AudioRequest::Stop {
                channel: self.channel,
                fade_ms: 0.,
            },
        )?;
        Ok(())
    }

    fn finished(&mut self, host: &mut dyn HostServices, client: ClientId) -> Result<bool> {
        if let Some(ticket) = self.ticket {
            let prep = host.audio_preparation(client, ticket)?;
            if prep.phase == AudioPreparePhase::Pending {
                return Ok(false);
            }
            host.release_audio(client, ticket)?;
            self.ticket = None;
            ensure!(
                prep.phase == AudioPreparePhase::Ready,
                "audio preparation: {}",
                prep.error.unwrap_or_default()
            );
        }
        let Some(info) = host.audio_info(client, self.channel)? else {
            return Ok(true);
        };
        self.peak = self.peak.max(info.source_peak);
        Ok(!info.source_playing)
    }
}

/// Client-local identity of the exclusive movie channel publication. A
/// script preroll may be adopted; an old voice with the same name may not
/// be reused after the associated task has been abandoned.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CompanionId(pub(crate) u64);

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Companion {
    Pending,
    Live,
    Eof,
    Failed(String),
}

struct MovieVoice {
    id: CompanionId,
    voice: Voice,
    failure: Option<String>,
}

fn observed_companion(info: Option<AudioPlaybackInfo>) -> Companion {
    let Some(info) = info else {
        return Companion::Failed("owned movie audio channel disappeared".into());
    };
    if !info.retain_on_finish || info.looping || info.stopping {
        return Companion::Failed("owned movie audio channel changed transport".into());
    }
    if info.first_pass_complete && !info.source_playing {
        return Companion::Eof;
    }
    Companion::Live
}

// Selection branches in sub_319598: 1 walks the list, 2 opens on track
// zero, 3 uses the invocation counter. Random picks exclude recent tracks.
#[derive(Default)]
struct Selection {
    history: std::collections::VecDeque<usize>,
    calls: usize,
}
impl Selection {
    fn pick(&mut self, mode: u8, count: usize, random: &mut u32) -> Option<usize> {
        if count == 0 {
            return None;
        }
        let index = match mode {
            1 => self.history.front().map_or(0, |i| (i + 1) % count),
            2 if self.history.is_empty() => 0,
            3 => self.calls % count,
            _ if count == 1 => 0,
            _ => {
                let avoid = count.saturating_sub(2).min(4);
                let mut candidates: Vec<_> = (0..count).collect();
                for old in self.history.iter().take(avoid) {
                    candidates[*old] = usize::MAX;
                }
                let mut i = 0;
                while i < candidates.len() {
                    if candidates[i] == usize::MAX {
                        candidates.swap_remove(i);
                    } else {
                        i += 1;
                    }
                }
                *random = random.wrapping_mul(1664525).wrapping_add(1013904223);
                // 31978c takes the remainder against remaining - 1 for
                // lists over two entries. Two entries draw against count.
                let range = if count > 2 {
                    candidates.len().saturating_sub(1).max(1)
                } else {
                    candidates.len()
                };
                candidates[*random as usize % range]
            }
        };
        self.calls = self.calls.wrapping_add(1);
        self.history.retain(|&old| old != index);
        self.history.push_front(index);
        self.history.truncate(4);
        Some(index)
    }
}

#[derive(Default)]
pub(crate) struct Soundtrack {
    movie: Option<MovieVoice>,
    uc1_speech_directory: Option<&'static str>,
    companion_serial: u64,
    last_companion_retired: u64,
    preroll_seconds: i32,
    music: Option<Voice>,
    stinger: Option<Voice>,
    menu_list: Option<(u8, Vec<Cue>)>,
    menu_uc1: bool,
    uc1_music_archive: Option<crysirror_resource::ArchiveMount>,
    menu_selection: Selection,
    stinger_selections: std::collections::HashMap<u32, Selection>,
    random: u32,
}

impl Soundtrack {
    pub(crate) fn owns_movie_voice(&self) -> bool {
        self.movie.is_some()
    }

    pub(crate) fn set_uc1_speech_archive(&mut self, archive: &'static str) {
        self.uc1_speech_directory = archive.strip_prefix("sound1/").and_then(|path| path.strip_suffix(".psarc"));
    }

    pub(crate) fn start_movie(
        &mut self,
        host: &mut dyn HostServices,
        client: ClientId,
        name: &str,
        archived: Option<Vec<u8>>,
    ) -> Result<CompanionId> {
        // The logo is an unlocalized stream. Story film mixes live beside the
        // dialogue of the active speech language. Keep UC1's archive identity
        // in the path so selecting a different dub is not reported as English.
        let directory = if name == "sce-ndi-logos" {
            "streams"
        } else if archived.is_some() {
            self.uc1_speech_directory.unwrap_or("speech/english")
        } else {
            "speech/english"
        };
        let path = asset(directory, name)?;
        if let Some(v) = self.movie.as_ref().filter(|v| v.voice.path == path) {
            return Ok(v.id);
        }
        self.stop_movie(host, client)?;
        let serial = self.companion_serial.checked_add(1).context("movie voice identity")?;
        let voice = match archived {
            Some(bytes) => Voice::start_bytes(host, client, MOVIE, path, bytes, PcmBus::Sfx, 1.)?,
            None => Voice::start(host, client, MOVIE, path, PcmBus::Sfx, 1.)?,
        };
        let id = CompanionId(serial);
        self.companion_serial = serial;
        self.movie = Some(MovieVoice { id, voice, failure: None });
        Ok(id)
    }

    /// Preparation/EOF receipts belong to that voice, not this channel's
    /// most recent preparation. MOVIE is a reserved, non-looping channel
    /// written only by this owner; retirement invalidates its id first.
    pub(crate) fn companion(
        &mut self,
        host: &mut dyn HostServices,
        client: ClientId,
        id: CompanionId,
    ) -> Result<Companion> {
        let Some(movie) = self.movie.as_mut().filter(|v| v.id == id) else {
            return Ok(Companion::Failed("movie audio ownership changed".into()));
        };
        if let Some(message) = &movie.failure {
            return Ok(Companion::Failed(message.clone()));
        }
        let voice = &mut movie.voice;
        if let Some(ticket) = voice.ticket {
            let prep = host.audio_preparation(client, ticket)?;
            ensure!(prep.channel == MOVIE, "movie companion preparation channel");
            if prep.phase == AudioPreparePhase::Pending {
                return Ok(Companion::Pending);
            }
            host.release_audio(client, ticket)?;
            voice.ticket = None;
            if prep.phase != AudioPreparePhase::Ready {
                let message = format!("{}: {}", voice.path.relative(),
                    prep.error.unwrap_or_else(|| "movie audio preparation failed".into()));
                movie.failure = Some(message.clone());
                return Ok(Companion::Failed(message));
            }
        }
        let info = host.audio_info(client, MOVIE)?;
        if let Some(info) = info {
            voice.peak = voice.peak.max(info.source_peak);
        }
        Ok(observed_companion(info))
    }

    /// A zero-fade Stop invalidates the shared mixer handle immediately.
    /// Cancel its unpublished preparation first. Missing before this command
    /// is not EOF; after a successful stop it is proof of teardown only.
    pub(crate) fn stop_companion(
        &mut self,
        host: &mut dyn HostServices,
        client: ClientId,
        id: CompanionId,
    ) -> Result<()> {
        if id.0 <= self.last_companion_retired {
            return Ok(()); // Explicit retirement already occurred; do not cut a new voice.
        }
        ensure!(self.movie.as_ref().is_some_and(|v| v.id == id), "unowned movie audio retirement");
        self.stop_movie(host, client)
    }

    pub(crate) fn preroll(
        &mut self,
        host: &mut dyn HostServices,
        client: ClientId,
        name: &str,
        offset: i32,
        archived: Option<Vec<u8>>,
    ) -> Result<()> {
        // Native D919C ignores a start while the movie channel is occupied.
        if self.movie.is_none() {
            self.start_movie(host, client, name, archived)?;
            self.preroll_seconds = offset;
        }
        Ok(())
    }

    pub(crate) fn keep_movie(
        &mut self,
        host: &mut dyn HostServices,
        client: ClientId,
        next: Option<&str>,
    ) -> Result<()> {
        if self.movie.as_ref().is_some_and(|v| {
            let stem = v.voice
                .path
                .relative()
                .rsplit('/')
                .next()
                .and_then(|s| s.strip_suffix(".xvag"));
            stem != next
        }) {
            self.stop_movie(host, client)?;
        }
        Ok(())
    }

    // DACB4: video presentation follows elapsed audio time minus the
    // signed offset from start-movie-audio. A negative value holds frame 0.
    pub(crate) fn picture_time(&self, host: &dyn HostServices, client: ClientId) -> Result<i64> {
        if self.preroll_seconds == 0 {
            return Ok(0);
        }
        let elapsed = host.audio_info(client, MOVIE)?.map_or(0, |v| {
            v.position_frames.saturating_mul(1000) / u64::from(v.source_rate.max(1))
        });
        Ok(elapsed as i64 - 1000 * i64::from(self.preroll_seconds))
    }

    /// Synchronous channel controls cannot be sent until asynchronous
    /// preparation resolves. The paused owner retries, without advancing VM
    /// time or turning a paused source into a false end-of-movie event.
    pub(crate) fn pause_movie(
        &self,
        host: &mut dyn HostServices,
        client: ClientId,
        paused: bool,
    ) -> Result<bool> {
        let Some(voice) = self.movie.as_ref().map(|v| &v.voice) else { return Ok(true) };
        if let Some(ticket) = voice.ticket
            && host.audio_preparation(client, ticket)?.phase == AudioPreparePhase::Pending
        {
            return Ok(false);
        }
        if host.audio_info(client, voice.channel)?.is_some() {
            host.submit_audio(client, AudioRequest::Pause {
                channel: voice.channel,
                paused,
                fade_ms: 0.,
            })?;
        }
        Ok(true)
    }

    pub(crate) fn stop_movie(
        &mut self,
        host: &mut dyn HostServices,
        client: ClientId,
    ) -> Result<()> {
        self.preroll_seconds = 0;
        if let Some(voice) = self.movie.as_mut() {
            voice.voice.stop_live(host, client)?;
            ensure!(host.audio_info(client, MOVIE)?.is_none(), "movie audio lease not retired");
            self.last_companion_retired = voice.id.0;
            self.movie = None;
        }
        Ok(())
    }

    pub(crate) fn start_menu(&mut self, dc: &Dc, subnode: u32) -> Result<()> {
        self.menu_uc1 = dc.uc1;
        if self.menu_uc1 {
            self.menu_list = uc1_menu_cues(dc, subnode)?;
            self.menu_selection = Selection::default();
        } else {
            let settings = dc.mem.u32(subnode + 0x2c)?;
            if settings != 0 {
                self.menu_list = Some(cues(dc, dc.mem.u32(settings + 0x0c)?)?);
                self.menu_selection = Selection::default();
            }
        }
        Ok(())
    }

    pub(crate) fn stop_menu(
        &mut self,
        host: &mut dyn HostServices,
        client: ClientId,
    ) -> Result<()> {
        self.menu_list = None;
        self.menu_uc1 = false;
        self.uc1_music_archive = None;
        if let Some(voice) = self.music.take() {
            voice.stop(host, client)?;
        }
        Ok(())
    }

    pub(crate) fn stinger(
        &mut self,
        host: &mut dyn HostServices,
        client: ClientId,
        dc: &Dc,
        id: u32,
    ) -> Result<()> {
        if id == 0 || id == crate::dc::sid("none") {
            return Ok(());
        }
        let (index, tracks) = if dc.uc1 {
            // Timer child from retail Dive Boat, not a claim that every
            // UC1 stinger/sound variant follows this single-cue branch.
            ensure!(id == crate::dc::sid("*music-playlist-dive-boat-plane*"),
                "unverified UC1 stinger playlist {id:#010x}");
            let (mode, tracks) = uc1_playlist(dc, id)?;
            ensure!(mode == 0 && tracks.len() == 1, "unexpected UC1 Dive Boat stinger selection");
            (0, tracks)
        } else {
            let (mode, tracks) = cues(dc, id)?;
            let Some(index) = self.stinger_selections.entry(id).or_default().pick(
                mode, tracks.len(), &mut self.random,
            ) else { return Ok(()); };
            (index, tracks)
        };
        if let Some(old) = self.stinger.take() {
            old.stop(host, client)?;
        }
        let cue = &tracks[index];
        let path = asset("music", &cue.name)?;
        self.stinger = Some(if dc.uc1 {
            if self.uc1_music_archive.is_none() {
                self.uc1_music_archive = Some(open_uc1_music(host, client)?);
            }
            let archive = self.uc1_music_archive.as_ref().expect("opened UC1 music archive");
            let entry = archive.open_entry(&format!("{}.xvag", cue.name))?;
            let bytes = crysirror_resource::read_all(entry.as_ref(), UC1_MUSIC_ENTRY_LIMIT)?;
            Voice::start_bytes(host, client, STINGER, path, bytes, PcmBus::Music, cue.gain)?
        } else {
            Voice::start(host, client, STINGER, path, PcmBus::Music, cue.gain)?
        });
        Ok(())
    }

    pub(crate) fn diagnostics(&self) -> serde_json::Value {
        let voice = |v: Option<&Voice>| {
            v.map(|v| {
                serde_json::json!({
                    "asset": v.path.relative(), "ready": v.ticket.is_none(), "peak": v.peak
                })
            })
        };
        serde_json::json!({"movie":voice(self.movie.as_ref().map(|v| &v.voice)), "music":voice(self.music.as_ref()), "stinger":voice(self.stinger.as_ref())})
    }

    pub(crate) fn update(&mut self, host: &mut dyn HostServices, client: ClientId) -> Result<()> {
        if let Some(stinger) = &mut self.stinger {
            if stinger
                .finished(host, client)
                .with_context(|| stinger.path.relative().to_owned())?
            {
                self.stinger = None;
            }
        }
        if let Some(music) = &mut self.music {
            if !music
                .finished(host, client)
                .with_context(|| music.path.relative().to_owned())?
            {
                return Ok(());
            }
            self.music = None;
        }
        if let Some((mode, list)) = &self.menu_list {
            let Some(index) = self
                .menu_selection
                .pick(*mode, list.len(), &mut self.random)
            else {
                return Ok(());
            };
            let cue = &list[index];
            let path = asset("music", &cue.name)?;
            self.music = Some(if self.menu_uc1 {
                if self.uc1_music_archive.is_none() {
                    self.uc1_music_archive = Some(open_uc1_music(host, client)?);
                }
                let archive = self.uc1_music_archive.as_ref().expect("opened UC1 music archive");
                // The archive is seekable; read only the currently selected
                // track, never the entire 1.1 GiB archive.
                let entry = archive.open_entry(&format!("{}.xvag", cue.name))?;
                let bytes = crysirror_resource::read_all(entry.as_ref(), UC1_MUSIC_ENTRY_LIMIT)?;
                Voice::start_bytes(host, client, MUSIC, path, bytes, PcmBus::Music, cue.gain)?
            } else {
                Voice::start(host, client, MUSIC, path, PcmBus::Music, cue.gain)?
            });
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires original UC1 tasks and music-settings DC data"]
    fn uc1_retail_menu_has_four_ordered_stock_music_cues() -> Result<()> {
        use crate::dc::sid;
        let dir = std::path::PathBuf::from(std::env::var_os("ND_UC1_MAIN").context("set ND_UC1_MAIN")?);
        let mut dc = Dc::default();
        let tasks = dc.load(sid("tasks"), &std::fs::read(dir.join("dc1/tasks.bin"))?)?.clone();
        dc.load(sid("music-settings"), &std::fs::read(dir.join("dc1/music-settings.bin"))?)?;
        // Authentic GameTaskSubnode for main-menu/menu. The native value is
        // checked explicitly to keep this fixture distinct from a shadow.
        let addr = tasks.base + 0x11e2c;
        assert_eq!(dc.mem.type_of(addr)?, sid("game-task-subnode"));
        assert_eq!(dc.mem.u32(addr + 0x0c)?, sid("main-menu-menu"));
        let (mode, cues) = uc1_menu_cues(&dc, addr)?.context("retail menu playlist")?;
        assert_eq!(mode, 1);
        assert_eq!(cues.iter().map(|cue| cue.name.as_str()).collect::<Vec<_>>(),
            ["129_NatesTheme", "342_Pause_LOOP2", "52_SirFrancisDrakeTheme", "126_UnchartedMainTitles"]);
        assert!(cues.iter().all(|cue| (cue.gain - 0.7079458).abs() < 1e-6));
        let mut selection = Selection::default();
        assert_eq!((0..6).map(|_| selection.pick(mode, cues.len(), &mut 0))
            .collect::<Vec<_>>(), [Some(0), Some(1), Some(2), Some(3), Some(0), Some(1)]);
        Ok(())
    }

    #[test]
    fn movie_companion_reads_preparation_and_exact_retained_mixer_endpoint() -> Result<()> {
        use crysirror_core::{service::{AudioPreparation, FileSystem}, state::Command, Error};
        const CLIENT: ClientId = ClientId(1);
        struct ControlHost {
            ticket: u64,
            phase: AudioPreparePhase,
            begun: Vec<String>,
            released: Vec<u64>,
            stopped: u8,
            info: Option<AudioPlaybackInfo>,
        }
        impl FileSystem for ControlHost {
            fn read(&mut self, _: ClientId, _: &VfsPath) -> crysirror_core::Result<Vec<u8>> {
                unreachable!("no asset bytes")
            }
            fn write_atomic(&mut self, _: ClientId, _: &VfsPath, _: &[u8]) -> crysirror_core::Result<()> {
                unreachable!("no writes")
            }
        }
        impl HostServices for ControlHost {
            fn now_ms(&self) -> u64 { u64::MAX } // deliberately irrelevant
            fn submit(&mut self, _: ClientId, _: &[Command]) -> crysirror_core::Result<()> { Ok(()) }
            fn begin_audio(&mut self, _: ClientId, request: AudioRequest) -> crysirror_core::Result<u64> {
                let AudioRequest::PlayAsset { channel, source, parameters, .. } = request else {
                    panic!("movie companion must submit its exact source");
                };
                assert_eq!(channel, MOVIE);
                assert!(parameters.retain_on_finish && !parameters.looping);
                self.begun.push(source.path.relative().into());
                self.ticket += 1;
                self.phase = AudioPreparePhase::Pending;
                Ok(self.ticket)
            }
            fn audio_preparation(&mut self, _: ClientId, ticket: u64) -> crysirror_core::Result<AudioPreparation> {
                if ticket != self.ticket || self.released.contains(&ticket) { return Err(Error::NotFound); }
                Ok(AudioPreparation { channel: MOVIE, phase: self.phase,
                    error: (self.phase == AudioPreparePhase::Failed).then(|| "disabled decoder".into()) })
            }
            fn release_audio(&mut self, _: ClientId, ticket: u64) -> crysirror_core::Result<()> {
                assert_eq!(self.ticket, ticket);
                assert!(!self.released.contains(&ticket));
                self.released.push(ticket);
                Ok(())
            }
            fn audio_info(&self, _: ClientId, channel: u32) -> crysirror_core::Result<Option<AudioPlaybackInfo>> {
                assert_eq!(channel, MOVIE);
                Ok(self.info)
            }
            fn submit_audio(&mut self, _: ClientId, request: AudioRequest) -> crysirror_core::Result<()> {
                match request {
                    AudioRequest::Stop { channel: MOVIE, fade_ms: 0. } => {
                        self.info = None;
                        self.stopped += 1;
                    }
                    AudioRequest::Pause { channel: MOVIE, paused, fade_ms: 0. } => {
                        if let Some(info) = self.info.as_mut() { info.paused = paused; }
                    }
                    _ => panic!("unexpected movie audio command"),
                }
                Ok(())
            }
        }
        let mut host = ControlHost {
            ticket: 10, phase: AudioPreparePhase::Pending, begun: vec![],
            released: vec![], stopped: 0, info: None,
        };
        let mut soundtrack = Soundtrack::default();
        soundtrack.preroll(&mut host, CLIENT, "intro-cliffhanger", 0, None)?;
        let intro = soundtrack.start_movie(&mut host, CLIENT, "intro-cliffhanger", None)?;
        assert_eq!(host.begun, ["PS3_GAME/USRDIR/build/main/sound1/speech/english/intro-cliffhanger.xvag"]);
        assert_eq!(soundtrack.companion(&mut host, CLIENT, intro)?, Companion::Pending);
        assert!(!soundtrack.pause_movie(&mut host, CLIENT, true)?);
        host.info = Some(AudioPlaybackInfo {
            source_peak: 0., source_taps: [0.; 4], balance: Default::default(),
            source_playing: true, first_pass_complete: false, paused: false,
            retain_on_finish: true, transport_active: true, looping: false,
            loop_passes: None, swap_channels: false, age_frames: 10_000_000,
            transport_frames: 10_000_000, stopping: false, pausing: false,
            position_frames: 3_913_840, source_rate: 48000, source_frames: Some(3_913_840),
            output_rate: 48000, fade_out_frames: 0, resume_delay_frames: 0, gain: 1.,
            gain_target: 1., gain_fade_frames: 0, gain_stop_after_fade: false,
        });
        host.phase = AudioPreparePhase::Ready;
        assert!(soundtrack.pause_movie(&mut host, CLIENT, true)?);
        assert_eq!(soundtrack.companion(&mut host, CLIENT, intro)?, Companion::Live, "pause/position alone are not EOF");
        assert!(soundtrack.pause_movie(&mut host, CLIENT, false)?);
        host.info.as_mut().unwrap().source_playing = false;
        assert_eq!(soundtrack.companion(&mut host, CLIENT, intro)?, Companion::Live, "inactive alone is not EOF");
        host.info.as_mut().unwrap().first_pass_complete = true;
        assert_eq!(soundtrack.companion(&mut host, CLIENT, intro)?, Companion::Eof);
        assert!(host.info.is_some(), "held mixer endpoint has not yet been retired");
        soundtrack.stop_companion(&mut host, CLIENT, intro)?;
        assert_eq!(host.stopped, 1);

        let next = soundtrack.start_movie(&mut host, CLIENT, "intro-cliffhanger", None)?;
        assert_ne!(next, intro);
        assert_eq!(host.begun.len(), 2);
        assert!(matches!(soundtrack.companion(&mut host, CLIENT, intro)?, Companion::Failed(_)));
        soundtrack.stop_companion(&mut host, CLIENT, intro)?;
        assert_eq!(host.stopped, 1, "old retirement must not stop a new same-name voice");
        host.phase = AudioPreparePhase::Ready;
        assert!(matches!(soundtrack.companion(&mut host, CLIENT, next)?, Companion::Failed(_)), "Ready with an absent voice is not EOF");
        soundtrack.stop_companion(&mut host, CLIENT, next)?;

        let dagger = soundtrack.start_movie(&mut host, CLIENT, "wrk-find-dagger", None)?;
        host.phase = AudioPreparePhase::Failed;
        assert!(matches!(soundtrack.companion(&mut host, CLIENT, dagger)?,
            Companion::Failed(reason) if reason.contains("disabled decoder")));
        soundtrack.stop_companion(&mut host, CLIENT, dagger)?;
        let pending = soundtrack.start_movie(&mut host, CLIENT, "wrk-find-dagger", None)?;
        assert_eq!(soundtrack.companion(&mut host, CLIENT, pending)?, Companion::Pending);
        soundtrack.stop_companion(&mut host, CLIENT, pending)?;
        assert_eq!(host.released, [11, 12, 13, 14]);
        assert_eq!(host.stopped, 4);
        Ok(())
    }

    #[cfg(feature = "runtime")]
    #[test]
    #[ignore = "requires installed BCAS20097 english.psarc; only metadata, no decoder/audio device"]
    fn installed_movie_companion_tasks_have_both_original_six_channel_assets() -> Result<()> {
        let english = crate::adapter::tests::installed_archive("p604-movie-audio", "sound1/speech/english.psarc")?;
        for (name, frames) in [("intro-cliffhanger", 3_913_840), ("wrk-find-dagger", 8_859_872)] {
            let source = english.open_entry(&format!("{name}.xvag"))?;
            let mut bytes = [0; 0x50];
            crysirror_resource::read_exact_at(source.as_ref(), 0, &mut bytes)?;
            let be = |at: usize| u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap());
            assert_eq!(&bytes[..4], b"XVAG");
            assert_eq!(&bytes[0x20..0x24], b"fmat");
            assert_eq!((be(0x28), be(0x2c), be(0x30), be(0x3c)), (6, 6, frames, 48000));
        }
        Ok(())
    }

    #[test]
    fn menu_opens_with_first_cue_and_avoids_recent_cues() {
        let mut menu = Selection::default();
        let mut rng = 42;
        assert_eq!(menu.pick(2, 11, &mut rng), Some(0));
        for _ in 0..50 {
            let previous = menu.history.clone();
            let cue = menu.pick(2, 11, &mut rng).unwrap();
            assert!(!previous.contains(&cue));
        }
        let mut ordered = Selection::default();
        assert_eq!(
            (0..5)
                .map(|_| ordered.pick(1, 3, &mut rng).unwrap())
                .collect::<Vec<_>>(),
            [0, 1, 2, 0, 1]
        );
    }
}
