//! Random menu music from the PC mission streams and, optionally, the PlayStation FE.MIS.
//! The Audio dialog selects tracks; choices are saved in the game's registry. Videos pause
//! playback and returning from a mission starts a new track. In a browser the tracks are listed
//! without reading the missions (the US version's), and each is read when it first plays.

use super::{advapi32, dsound, mem};
use crate::ver::Us;
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use crate::host::time::{SystemTime, UNIX_EPOCH};

const MENU_UP: Us = Us(0x499a9c);
const VIDEO: Us = Us(0x499740);
const VIDEO_FLAGS: Us = Us(0x499750);
const GAME_STATE: Us = Us(0x511fb8);
const MUSIC_VOLUME: Us = Us(0x4a1d34);
const PC_RATE: u32 = 14260;

type Frames = Arc<Vec<[i16; 2]>>;

struct Track {
    name: String,
    rate: u32,
    default_enabled: bool,
    /// its samples: read as the tracks are found, or (`from`) when it first plays
    frames: OnceLock<Frames>,
    from: Option<PathBuf>,
    loading: AtomicBool,
}

impl Track {
    fn loaded(name: String, frames: Vec<[i16; 2]>, rate: u32, default_enabled: bool) -> Track {
        Track { name, rate, default_enabled, frames: OnceLock::from(Arc::new(frames)), from: None, loading: AtomicBool::new(false) }
    }

    fn later(name: String, from: PathBuf, rate: u32, default_enabled: bool) -> Track {
        Track { name, rate, default_enabled, frames: OnceLock::new(), from: Some(from), loading: AtomicBool::new(false) }
    }

    /// Its samples, if they are there; else they are read in the background (empty: it has
    /// none that can be read).
    fn frames(&'static self) -> Option<Frames> {
        if let Some(frames) = self.frames.get() {
            return Some(frames.clone());
        }
        if !self.loading.swap(true, Ordering::Relaxed) {
            crate::host::thread::spawn_named("menu music", move || {
                let _ = self.frames.set(Arc::new(self.read()));
            });
        }
        None
    }

    /// Its samples out of its file: the PlayStation's FE.MIS, or a mission's music.
    fn read(&self) -> Vec<[i16; 2]> {
        let Some(from) = &self.from else { return Vec::new() };
        let Ok(data) = crate::host::fs::read(from) else { return Vec::new() };
        if from.file_name().is_some_and(|n| n.eq_ignore_ascii_case(crate::ps1::FILE)) {
            return crate::ps1::menu_music(&data).unwrap_or_default();
        }
        crate::mission::streams(&data).music.first().map_or_else(Vec::new, |samples| stereo(samples))
    }
}

/// A mission's music (8-bit stereo) as the mixer takes it.
fn stereo(samples: &[u8]) -> Vec<[i16; 2]> {
    samples.chunks_exact(2).map(|s| [((s[0] as i16) - 128) * 256, ((s[1] as i16) - 128) * 256]).collect()
}

fn missions_folder(game: &Path) -> Option<PathBuf> {
    crate::host::fs::read_dir(game).ok().and_then(|entries| {
        entries.flatten().map(|e| e.path()).find(|p| crate::host::fs::is_dir(p) && p.file_name().is_some_and(|n| n.eq_ignore_ascii_case("missions")))
    })
}

fn mission_files(game: &Path) -> Vec<PathBuf> {
    let Some(missions) = missions_folder(game) else { return Vec::new() };
    crate::host::fs::read_dir(missions).into_iter().flatten().flatten().map(|e| e.path())
        .filter(|p| crate::host::fs::is_file(p) && p.extension().is_none()).collect()
}

fn ps1_file(game: &Path) -> PathBuf {
    game.parent().unwrap_or(game).join(crate::setup::PS1).join(crate::ps1::FILE)
}

/// The missions whose music a browser lists: what `discover` finds in the US version's data,
/// the one the site is built from (the others repeat these). A page does not fetch every mission
/// file to look.
const PAGE_TRACKS: [&str; 11] = ["ConFt", "HK", "LAX2", "M1A1", "M2C", "M3A", "M3B", "Mp", "OVMP", "Slim", "JOKE"];

/// The browser's tracks: those of `PAGE_TRACKS` the data has, none of them read yet.
fn listed(game: &Path, ps1_enabled: bool) -> Vec<Track> {
    let files = mission_files(game);
    let mut tracks: Vec<Track> = PAGE_TRACKS
        .iter()
        .filter_map(|mission| {
            let file = files.iter().find(|p| p.file_name().is_some_and(|n| n.eq_ignore_ascii_case(mission)))?;
            let name = format!("{}_music", file.file_name()?.to_string_lossy());
            Some(Track::later(name, file.clone(), PC_RATE, *mission != "JOKE"))
        })
        .collect();
    let ps1 = ps1_file(game);
    if ps1_enabled && crate::host::fs::is_file(&ps1) {
        tracks.push(Track::later("PlayStation menu".into(), ps1, crate::ps1::RATE, true));
    }
    tracks
}

fn log() -> bool {
    static L: OnceLock<bool> = OnceLock::new();
    *L.get_or_init(|| std::env::var_os("FCOP_MUSIC_LOG").is_some_and(|v| v != "0"))
}

fn discover(game: &Path, ps1_enabled: bool) -> Vec<Track> {
    let mut tracks = Vec::new();
    let mut seen = HashSet::new();
    let mut files = mission_files(game);
    files.sort_by_key(|p| {
        let name = p.file_name().unwrap_or_default().to_string_lossy().to_ascii_lowercase();
        (name.contains("joke"), name)
    });
    for path in files {
        let Ok(data) = crate::host::fs::read(&path) else { continue };
        let mission = path.file_name().unwrap_or_default().to_string_lossy();
        for (i, samples) in crate::mission::streams(&data).music.into_iter().enumerate() {
            if samples.len() < 2 || !seen.insert(Sha256::digest(&samples)) {
                continue;
            }
            let name = if i == 0 { format!("{mission}_music") } else { format!("{mission}_music{}", i + 1) };
            tracks.push(Track::loaded(name, stereo(&samples), PC_RATE, !mission.to_ascii_lowercase().contains("joke")));
        }
    }
    if ps1_enabled {
        if let Some(frames) = crate::host::fs::read(ps1_file(game)).ok().and_then(|file| crate::ps1::menu_music(&file)).filter(|f| !f.is_empty()) {
            tracks.push(Track::loaded("PlayStation menu".into(), frames, crate::ps1::RATE, true));
        }
    }
    tracks
}

fn tracks() -> &'static [Track] {
    static TRACKS: OnceLock<Vec<Track>> = OnceLock::new();
    TRACKS.get_or_init(|| {
        let Some(game) = super::game_dir_set() else { return Vec::new() };
        let ps1_enabled = !std::env::var_os("FCOP_MUSIC").is_some_and(|v| v == "0");
        // (a page does not fetch every mission file to find them)
        let tracks = if cfg!(target_arch = "wasm32") { listed(game, ps1_enabled) } else { discover(game, ps1_enabled) };
        if log() {
            eprintln!("menu music: discovered {} tracks", tracks.len());
        }
        tracks
    })
}

/// Track names and defaults for external settings editors such as the launcher.
pub fn catalog(game: &Path) -> Vec<(String, bool)> {
    discover(game, true).into_iter().map(|track| (track.name, track.default_enabled)).collect()
}

/// Registry name shared by the game and launcher.
pub fn key(name: &str) -> String {
    format!("MenuMusic_{name}")
}

fn saved(track: &Track) -> bool {
    advapi32::value("", &key(&track.name))
        .and_then(|(kind, bytes)| (kind == 4).then(|| bytes.get(..4)?.try_into().ok().map(u32::from_le_bytes)).flatten())
        .map_or(track.default_enabled, |v| v != 0)
}

/// Names and selected state, in stable order, for the Audio dialog.
pub fn choices() -> Vec<(String, bool)> {
    let tracks = tracks();
    let mut state = STATE.lock().unwrap();
    state.init(tracks);
    tracks.iter().zip(&state.enabled).map(|(t, &on)| (t.name.clone(), on)).collect()
}

/// Save all selections when the Audio dialog is confirmed.
pub fn set_choices(enabled: &[bool]) {
    let tracks = tracks();
    let mut state = STATE.lock().unwrap();
    state.init(tracks);
    for (i, (&on, track)) in enabled.iter().zip(tracks).enumerate() {
        state.enabled[i] = on;
        advapi32::set_value("", &key(&track.name), 4, &(on as u32).to_le_bytes());
    }
    if state.pending.is_some_and(|i| !state.enabled[i]) {
        state.pending = None;
    }
    if state.current.is_some_and(|i| !state.enabled[i]) {
        state.current = None;
        dsound::music_volume(0.0, false);
    }
    state.last = None;
}

struct State {
    enabled: Vec<bool>,
    initialized: bool,
    current: Option<usize>,
    /// chosen, its samples still being read
    pending: Option<usize>,
    last_track: Option<usize>,
    last: Option<(f32, bool, bool, u32)>,
    mission: bool,
    rng: u64,
}

impl State {
    fn init(&mut self, tracks: &[Track]) {
        if !self.initialized {
            self.enabled = tracks.iter().map(saved).collect();
            self.initialized = true;
            self.rng = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos() as u64 | 1;
        }
    }

    fn next(&mut self) -> Option<usize> {
        let candidates: Vec<_> = self.enabled.iter().enumerate().filter_map(|(i, &on)| on.then_some(i)).collect();
        if candidates.is_empty() {
            return None;
        }
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        let previous = self.last_track.filter(|i| candidates.contains(i) && candidates.len() > 1);
        let count = candidates.len() - usize::from(previous.is_some());
        let mut pick = (self.rng as usize) % count;
        for i in candidates {
            if previous == Some(i) {
                continue;
            }
            if pick == 0 {
                return Some(i);
            }
            pick -= 1;
        }
        None
    }
}

static STATE: Mutex<State> = Mutex::new(State {
    enabled: Vec::new(), initialized: false, current: None, pending: None, last_track: None,
    last: None, mission: false, rng: 1,
});

/// At every pump, play or pause the music as the game is.
pub fn poll() {
    if super::game_dir_set().is_none() {
        return;
    }
    let tracks = tracks();
    let m = mem();
    let menu = m.rd32(MENU_UP.at()) != 0;
    let video = m.rd32(VIDEO.at()) != 0 && m.rd32(VIDEO_FLAGS.at()) & 1 != 0;
    let game = m.rd32(GAME_STATE.at());
    let on = menu && !video && game == 0;
    let gain = if on { m.rd32(MUSIC_VOLUME.at()).min(127) as f32 / 127.0 } else { 0.0 };
    let mut state = STATE.lock().unwrap();
    state.init(tracks);
    if game != 0 {
        state.mission = true;
    }
    let restart = on && std::mem::take(&mut state.mission);
    let next = on && state.pending.is_none() && state.enabled.iter().any(|&enabled| enabled)
        && (restart || state.current.is_none() || dsound::music_finished());
    if next {
        state.pending = state.next();
        if state.pending.is_none() {
            state.current = None;
        }
        state.last = None;
    }
    // the chosen track starts once its samples are there
    if let Some(i) = state.pending {
        if let Some(frames) = tracks[i].frames() {
            state.pending = None;
            if frames.is_empty() {
                state.enabled[i] = false;
            } else {
                if log() {
                    eprintln!("menu music: playing {}", tracks[i].name);
                }
                dsound::music_set(frames, tracks[i].rate);
                state.current = Some(i);
                state.last_track = Some(i);
                state.last = None;
            }
        }
    }
    let now = (gain, menu, video, game);
    if state.last != Some(now) {
        dsound::music_volume(if state.current.is_some() { gain } else { 0.0 }, false);
        state.last = Some(now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(enabled: Vec<bool>) -> State {
        State { enabled, initialized: true, current: None, pending: None, last_track: None, last: None, mission: false, rng: 12345 }
    }

    #[test]
    fn selection_handles_empty_single_and_multiple_tracks() {
        let mut s = state(vec![false, false, false]);
        assert_eq!(s.next(), None);
        s.enabled[1] = true;
        s.last_track = Some(1);
        assert_eq!(s.next(), Some(1));
        s.enabled[2] = true;
        for _ in 0..100 {
            let next = s.next().unwrap();
            assert_ne!(Some(next), s.last_track);
            assert!(s.enabled[next]);
            s.last_track = Some(next);
        }
    }

    fn chunk(samples: &[u8]) -> Vec<u8> {
        let mut bytes = vec![0; 28 + samples.len()];
        bytes[..4].copy_from_slice(b"CISM");
        let len = bytes.len() as u32;
        bytes[4..8].copy_from_slice(&len.to_le_bytes());
        bytes[24..28].copy_from_slice(&((samples.len() / 2) as u32).to_le_bytes());
        bytes[28..].copy_from_slice(samples);
        bytes
    }

    #[test]
    fn a_page_lists_the_tracks_without_reading_them() {
        let root = std::env::temp_dir().join(format!("fcop-menumusic-page-{}", std::process::id()));
        let missions = root.join("missions");
        std::fs::create_dir_all(&missions).unwrap();
        // empty files: nothing is read to list them
        for name in ["GlblData", "JOKE", "LAX1", "M2C", "ConFt", "LdJk.BMP"] {
            std::fs::write(missions.join(name), []).unwrap();
        }
        let tracks = listed(&root, false);
        let names: Vec<_> = tracks.iter().map(|t| (t.name.as_str(), t.default_enabled)).collect();
        assert_eq!(names, [("ConFt_music", true), ("M2C_music", true), ("JOKE_music", false)]);
        assert!(tracks.iter().all(|t| t.frames.get().is_none()));
        std::fs::remove_dir_all(root).unwrap();
    }

    /// The browser's fixed list against what is found in the game's own data.
    #[test]
    #[ignore = "needs the US game data: FCOP_DATA=<folder holding FCopLAPD>"]
    fn page_tracks_are_the_us_datas() {
        let data = std::env::var("FCOP_DATA").expect("FCOP_DATA");
        let game = Path::new(&data).join("FCopLAPD");
        let names = |tracks: Vec<Track>| tracks.into_iter().map(|t| t.name).collect::<Vec<_>>();
        assert_eq!(names(listed(&game, false)), names(discover(&game, false)));
    }

    #[test]
    fn discovers_deduplicated_tracks_and_disables_jokes() {
        let root = std::env::temp_dir().join(format!("fcop-menumusic-{}", std::process::id()));
        let missions = root.join("MiSsIoNs");
        std::fs::create_dir_all(&missions).unwrap();
        let mut regular = chunk(&[0, 255]);
        regular.extend(chunk(&[128, 129]));
        std::fs::write(missions.join("LEVEL"), regular).unwrap();
        std::fs::write(missions.join("JOKE"), chunk(&[4, 5])).unwrap();
        std::fs::write(missions.join("JOKE2"), chunk(&[0, 255])).unwrap();
        let tracks = discover(&root, false);
        assert_eq!(tracks.len(), 3);
        assert_eq!(tracks[0].name, "LEVEL_music");
        assert_eq!(tracks[1].name, "LEVEL_music2");
        assert_eq!(tracks[0].frames.get().unwrap()[0], [-32768, 32512]);
        assert!(tracks[0].default_enabled && tracks[1].default_enabled);
        assert_eq!(tracks[2].name, "JOKE_music");
        assert!(!tracks[2].default_enabled);
        std::fs::remove_dir_all(root).unwrap();
    }
}
