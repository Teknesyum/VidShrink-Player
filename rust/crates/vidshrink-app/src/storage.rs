use crate::playlist::{collect_media_paths, is_media_file};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const MIN_RESUME_SEC: f64 = 1.0;
pub const END_MARGIN_SEC: f64 = 1.5;
pub const BOOKMARK_MERGE_SEC: f64 = 0.5;

pub const SETTINGS_FILE: &str = "settings-v2.json";
const HISTORY_FILE: &str = "playback-history-v2.json";
pub const QUEUE_FILE: &str = "player-queue-v2.json";

pub fn now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn resolve_app_data_dir(app_folder: Option<&Path>) -> PathBuf {
    if let Some(dir) = app_folder
        && vidshrink_update::paths::is_portable(dir)
    {
        return dir.join(vidshrink_update::paths::PORTABLE_FOLDER);
    }
    #[cfg(target_os = "windows")]
    {
        if let Some(appdata) = std::env::var_os("APPDATA") {
            return PathBuf::from(appdata).join("VidShrink");
        }
    }
    #[cfg(target_os = "macos")]
    {
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home)
                .join("Library")
                .join("Application Support")
                .join("VidShrink");
        }
    }
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME") {
            return PathBuf::from(xdg).join("vidshrink");
        }
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home).join(".config").join("vidshrink");
        }
    }
    std::env::current_dir()
        .unwrap_or_else(|_| PathBuf::from("."))
        .join("vidshrink-data")
}

pub fn app_data_dir() -> PathBuf {
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf));
    resolve_app_data_dir(exe_dir.as_deref())
}

pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, bytes)?;
    fs::rename(&tmp, path)
}

fn read_json_or_default<T: for<'de> Deserialize<'de> + Default>(path: &Path) -> T {
    let Ok(text) = fs::read_to_string(path) else {
        return T::default();
    };
    serde_json::from_str(&text).unwrap_or_default()
}

pub fn fold_search_tr(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            'I' | 'İ' | 'ı' | 'i' => out.push('i'),
            'Ğ' | 'ğ' => out.push('ğ'),
            'Ü' | 'ü' => out.push('ü'),
            'Ş' | 'ş' => out.push('ş'),
            'Ö' | 'ö' => out.push('ö'),
            'Ç' | 'ç' => out.push('ç'),
            other => {
                for lower in other.to_lowercase() {
                    out.push(lower);
                }
            }
        }
    }
    out
}

fn normalize_key(path: &Path) -> String {
    let text = path.to_string_lossy().into_owned();
    if cfg!(target_os = "windows") {
        text.to_ascii_lowercase()
    } else {
        text
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub hwdec_auto_copy: bool,
    pub hdr_tone_mapping: bool,
    pub reduced_motion: Option<bool>,
    pub media_controls: bool,
    pub auto_resume: bool,
    pub volume: f64,
    pub muted: bool,
    pub stereo_downmix: bool,
    pub silence_skip: bool,
    pub sub_scale: f64,
    pub ui_scale: f32,
    pub shrink_target_mb: f64,
    pub shrink_codec: String,
    pub shrink_audio_kbps: Option<i32>,
    pub theme_name: String,
    pub theme_chosen_by_user: bool,
    pub theme_follow_system: bool,
    pub language: Option<String>,
    pub auto_update: bool,
    pub fast_gpu: Option<bool>,
    pub keep_source_dates: bool,
    pub share_target: Option<String>,
    pub watch_enabled: bool,
    pub watch_directory: Option<String>,
    pub output_name_pattern: String,
    pub opensubtitles_api_key: String,
    pub opensubtitles_username: String,
    pub subtitle_search_languages: String,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            hwdec_auto_copy: false,
            hdr_tone_mapping: true,
            reduced_motion: None,
            media_controls: true,
            auto_resume: true,
            volume: 100.0,
            muted: false,
            stereo_downmix: false,
            silence_skip: false,
            sub_scale: 1.0,
            ui_scale: 1.0,
            shrink_target_mb: 25.0,
            shrink_codec: "Auto".to_string(),
            shrink_audio_kbps: None,
            theme_name: "Teknesyum".to_string(),
            theme_chosen_by_user: false,
            theme_follow_system: false,
            language: None,
            auto_update: vidshrink_core::update::Settings::defaults(
                vidshrink_core::engine::codec::HostPlatform::current(),
            )
            .auto_update,
            fast_gpu: None,
            keep_source_dates: false,
            share_target: None,
            watch_enabled: false,
            watch_directory: None,
            output_name_pattern: vidshrink_core::naming::SHRINK.default.to_string(),
            opensubtitles_api_key: String::new(),
            opensubtitles_username: String::new(),
            subtitle_search_languages: "tr,en".to_string(),
        }
    }
}

impl AppSettings {
    #[cfg(test)]
    pub fn load_from(dir: &Path) -> Self {
        Self::load_from_file(&dir.join(SETTINGS_FILE))
    }

    pub fn load_from_file(settings_path: &Path) -> Self {
        let legacy = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(Path::to_path_buf))
            .and_then(|app_dir| vidshrink_update::Folders::locate(&app_dir))
            .map(|f| f.settings_file());
        Self::load_file_with_legacy(settings_path, legacy.as_deref())
    }

    #[cfg(test)]
    pub fn load_with_legacy(dir: &Path, legacy_file: Option<&Path>) -> Self {
        Self::load_file_with_legacy(&dir.join(SETTINGS_FILE), legacy_file)
    }

    pub fn load_file_with_legacy(v2_path: &Path, legacy_file: Option<&Path>) -> Self {
        let mut s: Self = if v2_path.is_file() {
            read_json_or_default(v2_path)
        } else {
            let mut migrated = Self::default();
            if let Some(path) = legacy_file
                && let Ok(text) = fs::read_to_string(path)
                && let Ok(val) = serde_json::from_str::<serde_json::Value>(&text)
            {
                if let Some(lang) = val
                    .get("language")
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .filter(|v| !v.is_empty())
                {
                    migrated.language = Some(lang.to_string());
                }
                if let Some(theme) = val
                    .get("theme")
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .filter(|v| !v.is_empty())
                {
                    migrated.theme_name = theme.to_string();
                }
                if let Some(chosen) = val.get("themeChosen").and_then(|v| v.as_bool()) {
                    migrated.theme_chosen_by_user = chosen;
                    migrated.theme_follow_system = !chosen;
                }
                let legacy_update = vidshrink_core::update::Settings::read(
                    &text,
                    vidshrink_core::engine::codec::HostPlatform::current(),
                );
                migrated.auto_update = legacy_update.auto_update;
                if let Some(on) = val.get("watchEnabled").and_then(|v| v.as_bool()) {
                    migrated.watch_enabled = on;
                }
                if let Some(dir) = val
                    .get("watchDirectory")
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .filter(|v| !v.is_empty())
                {
                    migrated.watch_directory = Some(dir.to_string());
                }
                let legacy_pattern = vidshrink_userdata::naming::read(&val);
                if vidshrink_core::naming::SHRINK.check(legacy_pattern).is_ok() {
                    migrated.output_name_pattern = legacy_pattern.to_string();
                }
            }
            migrated
        };
        s.volume = s.volume.clamp(0.0, 200.0);
        s.sub_scale = s.sub_scale.clamp(0.4, 3.0);
        s.ui_scale = s.ui_scale.clamp(0.85, 2.00);
        s.shrink_target_mb = s.shrink_target_mb.clamp(1.0, 4096.0);
        s
    }

    #[cfg(test)]
    pub fn save_to(&self, dir: &Path) -> io::Result<()> {
        self.save_to_file(&dir.join(SETTINGS_FILE))
    }

    pub fn save_to_file(&self, path: &Path) -> io::Result<()> {
        let bytes = serde_json::to_vec_pretty(self).map_err(io::Error::other)?;
        write_atomic(path, &bytes)
    }

    pub fn sync_update_auto_setting(auto_update: bool) {
        if let Ok(exe) = std::env::current_exe()
            && let Some(app_dir) = exe.parent()
            && let Some(folders) = vidshrink_update::Folders::locate(app_dir)
        {
            let path = folders.settings_file();
            let mut upd = vidshrink_update::store::load_settings(&path);
            upd.auto_update = auto_update;
            let _ = vidshrink_update::store::save_settings(&path, &upd);
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Bookmark {
    pub seconds: f64,
    #[serde(default)]
    pub label: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TrackMemory {
    pub audio_id: i64,
    pub sub_id: i64,
    pub sub2_id: i64,
    pub sub_delay: f64,
    pub audio_delay: f64,
    pub speed: f64,
}

impl Default for TrackMemory {
    fn default() -> Self {
        Self {
            audio_id: 0,
            sub_id: 0,
            sub2_id: 0,
            sub_delay: 0.0,
            audio_delay: 0.0,
            speed: 1.0,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct HistoryEntry {
    path: String,
    position: f64,
    duration: f64,
    seen_unix_ms: u64,
    favorite: bool,
    bookmarks: Vec<Bookmark>,
    tracks: Option<TrackMemory>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct HistoryRow {
    pub path: PathBuf,
    pub position: f64,
    pub duration: f64,
    pub seen_unix_ms: u64,
    pub favorite: bool,
    pub bookmark_count: usize,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PlaybackHistory {
    entries: BTreeMap<String, HistoryEntry>,
}

impl PlaybackHistory {
    pub fn load_from(dir: &Path) -> Self {
        read_json_or_default(&dir.join(HISTORY_FILE))
    }

    pub fn save_to(&self, dir: &Path) -> io::Result<()> {
        let bytes = serde_json::to_vec_pretty(self).map_err(io::Error::other)?;
        write_atomic(&dir.join(HISTORY_FILE), &bytes)
    }

    pub fn record_progress(&mut self, path: &Path, pos: f64, dur: f64, now_ms: u64) {
        if !pos.is_finite() || pos < 0.0 {
            return;
        }
        let key = normalize_key(path);
        let entry = self.entries.entry(key).or_default();
        entry.path = path.to_string_lossy().into_owned();
        entry.position = pos;
        if dur.is_finite() && dur > 0.0 {
            entry.duration = dur;
        }
        entry.seen_unix_ms = now_ms;
    }

    pub fn resume_position(&self, path: &Path, dur: f64) -> Option<f64> {
        let entry = self.entries.get(&normalize_key(path))?;
        let pos = entry.position;
        if !pos.is_finite() || pos < MIN_RESUME_SEC {
            return None;
        }
        let effective_dur = if dur.is_finite() && dur > 0.0 {
            dur
        } else {
            entry.duration
        };
        if effective_dur > 0.0 && pos >= effective_dur - END_MARGIN_SEC {
            return None;
        }
        Some(pos)
    }

    pub fn toggle_bookmark(&mut self, path: &Path, seconds: f64) -> bool {
        if !seconds.is_finite() || seconds < 0.0 {
            return false;
        }
        let key = normalize_key(path);
        let entry = self.entries.entry(key).or_default();
        if entry.path.is_empty() {
            entry.path = path.to_string_lossy().into_owned();
        }
        if let Some(pos) = entry
            .bookmarks
            .iter()
            .position(|b| (b.seconds - seconds).abs() <= BOOKMARK_MERGE_SEC)
        {
            entry.bookmarks.remove(pos);
            false
        } else {
            entry.bookmarks.push(Bookmark {
                seconds,
                label: None,
            });
            entry.bookmarks.sort_by(|a, b| {
                a.seconds
                    .partial_cmp(&b.seconds)
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
            true
        }
    }

    pub fn bookmarks_for(&self, path: &Path) -> Vec<Bookmark> {
        self.entries
            .get(&normalize_key(path))
            .map(|e| e.bookmarks.clone())
            .unwrap_or_default()
    }

    pub fn neighbor_bookmark(&self, path: &Path, current_sec: f64, backward: bool) -> Option<f64> {
        let entry = self.entries.get(&normalize_key(path))?;
        if backward {
            entry
                .bookmarks
                .iter()
                .rev()
                .map(|b| b.seconds)
                .find(|s| *s < current_sec - 0.35)
        } else {
            entry
                .bookmarks
                .iter()
                .map(|b| b.seconds)
                .find(|s| *s > current_sec + 0.35)
        }
    }

    pub fn toggle_favorite(&mut self, path: &Path) -> bool {
        let key = normalize_key(path);
        let entry = self.entries.entry(key).or_default();
        if entry.path.is_empty() {
            entry.path = path.to_string_lossy().into_owned();
        }
        entry.favorite = !entry.favorite;
        entry.favorite
    }

    pub fn is_favorite(&self, path: &Path) -> bool {
        self.entries
            .get(&normalize_key(path))
            .is_some_and(|e| e.favorite)
    }

    pub fn recent_entries(&self, query: &str, limit: usize) -> Vec<HistoryRow> {
        let q = fold_search_tr(query.trim());
        let mut rows: Vec<HistoryRow> = self
            .entries
            .values()
            .filter(|e| e.seen_unix_ms > 0 && !e.path.is_empty())
            .filter(|e| q.is_empty() || fold_search_tr(&e.path).contains(&q))
            .map(|e| HistoryRow {
                path: PathBuf::from(&e.path),
                position: e.position,
                duration: e.duration,
                seen_unix_ms: e.seen_unix_ms,
                favorite: e.favorite,
                bookmark_count: e.bookmarks.len(),
            })
            .collect();
        rows.sort_by_key(|a| std::cmp::Reverse(a.seen_unix_ms));
        rows.truncate(limit);
        rows
    }

    pub fn clear_history_keep_pins(&mut self) {
        self.entries
            .retain(|_, e| e.favorite || !e.bookmarks.is_empty());
        for entry in self.entries.values_mut() {
            entry.seen_unix_ms = 0;
            entry.position = 0.0;
            entry.tracks = None;
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PlayerQueueStore {
    pub items: Vec<PathBuf>,
    pub current_index: Option<usize>,
    pub loop_queue: bool,
}

impl PlayerQueueStore {
    pub fn load_from(dir: &Path) -> Self {
        let mut store: Self = read_json_or_default(&dir.join(QUEUE_FILE));
        if let Some(idx) = store.current_index
            && idx >= store.items.len()
        {
            store.current_index = None;
        }
        store
    }

    pub fn save_to(&self, dir: &Path) -> io::Result<()> {
        let bytes = serde_json::to_vec_pretty(self).map_err(io::Error::other)?;
        write_atomic(&dir.join(QUEUE_FILE), &bytes)
    }

    pub fn add_paths(&mut self, paths: &[PathBuf]) -> usize {
        let expanded = collect_media_paths(paths);
        let mut added = 0;
        for p in expanded {
            let key = normalize_key(&p);
            if !self
                .items
                .iter()
                .any(|existing| normalize_key(existing) == key)
            {
                self.items.push(p);
                added += 1;
            }
        }
        added
    }

    pub fn remove_at(&mut self, idx: usize) {
        if idx >= self.items.len() {
            return;
        }
        self.items.remove(idx);
        self.current_index = match self.current_index {
            Some(_) if self.items.is_empty() => None,
            Some(cur) if cur == idx => Some(idx.min(self.items.len() - 1)),
            Some(cur) if cur > idx => Some(cur - 1),
            other => other,
        };
    }

    pub fn clear(&mut self) {
        self.items.clear();
        self.current_index = None;
    }

    pub fn select_path(&mut self, path: &Path) {
        let key = normalize_key(path);
        if let Some(idx) = self.items.iter().position(|p| normalize_key(p) == key) {
            self.current_index = Some(idx);
        } else if is_media_file(path) {
            self.items.push(path.to_path_buf());
            self.current_index = Some(self.items.len() - 1);
        }
    }

    pub fn advance(&mut self, backward: bool) -> Option<PathBuf> {
        if self.items.is_empty() {
            return None;
        }
        let next = match (self.current_index, backward) {
            (None, false) => 0,
            (None, true) => self.items.len() - 1,
            (Some(i), false) if i + 1 < self.items.len() => i + 1,
            (Some(_), false) if self.loop_queue => 0,
            (Some(_), false) => return None,
            (Some(0), true) if self.loop_queue => self.items.len() - 1,
            (Some(0), true) => return None,
            (Some(i), true) => i - 1,
        };
        self.current_index = Some(next);
        self.items.get(next).cloned()
    }

    #[cfg(test)]
    pub fn parse_playlist_text(text: &str, base_dir: &Path) -> Vec<PathBuf> {
        let ext = if text.contains("[playlist]") {
            "pls"
        } else {
            "m3u8"
        };
        crate::playlist::parse_playlist_text(text, ext, base_dir)
    }

    #[cfg(test)]
    pub fn to_m3u8(&self) -> String {
        crate::playlist::format_m3u8(&self.items, None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "vidshrink-storage-{tag}-{}-{}",
            std::process::id(),
            now_unix_ms()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("mkdir");
        dir
    }

    #[test]
    fn settings_roundtrip_atomically() {
        let dir = temp_dir("settings");
        let s = AppSettings {
            hwdec_auto_copy: true,
            hdr_tone_mapping: false,
            reduced_motion: Some(true),
            media_controls: false,
            auto_resume: false,
            volume: 135.0,
            muted: true,
            stereo_downmix: true,
            silence_skip: true,
            sub_scale: 1.4,
            ui_scale: 2.0,
            shrink_target_mb: 16.0,
            shrink_codec: "Hevc".to_string(),
            shrink_audio_kbps: Some(128),
            theme_name: "Nord".to_string(),
            theme_chosen_by_user: true,
            theme_follow_system: false,
            language: Some("tr".to_string()),
            auto_update: false,
            fast_gpu: Some(true),
            keep_source_dates: true,
            share_target: Some("uguu.se".to_string()),
            watch_enabled: true,
            watch_directory: Some("C:\\Watch".to_string()),
            output_name_pattern: "{ad}_{hedef}_{kodek}".to_string(),
            opensubtitles_api_key: String::new(),
            opensubtitles_username: "alice".to_string(),
            subtitle_search_languages: "tr,en".to_string(),
        };
        s.save_to(&dir).expect("save");
        let loaded = AppSettings::load_from(&dir);
        assert_eq!(loaded, s);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn settings_loads_language_and_theme_from_legacy_003_file_when_v2_missing() {
        let dir = temp_dir("legacy-settings");
        let legacy = dir.join("settings.json");
        fs::write(
            &legacy,
            r#"{"language":"ar","theme":"Nord","themeChosen":true}"#,
        )
        .expect("write legacy");
        let loaded = AppSettings::load_with_legacy(&dir, Some(&legacy));
        assert_eq!(loaded.language.as_deref(), Some("ar"));
        assert_eq!(loaded.theme_name, "Nord");
        assert!(loaded.theme_chosen_by_user);
        assert!(!loaded.theme_follow_system);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn history_resume_bookmarks_and_clear_keep_pins() {
        let dir = temp_dir("history");
        let a = Path::new("C:\\Videos\\a.mp4");
        let b = Path::new("C:\\Videos\\b.mp4");
        let mut h = PlaybackHistory::default();
        h.record_progress(a, 120.0, 300.0, 1000);
        h.record_progress(b, 299.5, 300.0, 2000);
        assert_eq!(h.resume_position(a, 300.0), Some(120.0));
        assert_eq!(h.resume_position(b, 300.0), None);

        assert!(h.toggle_bookmark(a, 45.0));
        assert!(h.toggle_bookmark(a, 150.0));
        assert_eq!(h.neighbor_bookmark(a, 50.0, false), Some(150.0));
        assert_eq!(h.neighbor_bookmark(a, 50.0, true), Some(45.0));
        assert!(!h.toggle_bookmark(a, 45.2));
        assert_eq!(h.bookmarks_for(a).len(), 1);

        assert!(h.toggle_favorite(a));
        h.save_to(&dir).expect("save");
        let mut loaded = PlaybackHistory::load_from(&dir);
        assert!(loaded.is_favorite(a));
        assert_eq!(loaded.recent_entries("", 10).len(), 2);

        loaded.clear_history_keep_pins();
        assert_eq!(loaded.recent_entries("", 10).len(), 0);
        assert!(loaded.is_favorite(a));
        assert_eq!(loaded.bookmarks_for(a).len(), 1);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn queue_parses_m3u8_and_pls_and_serializes() {
        let base = Path::new("C:\\Media");
        let m3u = "#EXTM3U\n#EXTINF:12,One\none.mp4\n\nC:\\Other\\two.mkv\n";
        let parsed = PlayerQueueStore::parse_playlist_text(m3u, base);
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0], base.join("one.mp4"));
        assert_eq!(parsed[1], PathBuf::from("C:\\Other\\two.mkv"));

        let pls = "[playlist]\nFile1=clip1.webm\nTitle1=Clip\nFile2=clip2.mp4\nNumberOfEntries=2\n";
        let parsed_pls = PlayerQueueStore::parse_playlist_text(pls, base);
        assert_eq!(parsed_pls.len(), 2);
        assert_eq!(parsed_pls[0], base.join("clip1.webm"));

        let store = PlayerQueueStore {
            items: parsed,
            current_index: Some(0),
            loop_queue: false,
        };
        let exported = store.to_m3u8();
        assert!(exported.starts_with("#EXTM3U\n"));
        assert!(exported.contains("one.mp4"));
    }

    #[test]
    fn turkish_search_treats_all_four_i_variants_as_equal() {
        let mut h = PlaybackHistory::default();
        h.record_progress(Path::new("C:\\Videos\\INTRO_DÜĞÜN.mp4"), 10.0, 60.0, 100);
        h.record_progress(Path::new("C:\\Videos\\IŞIK_GÖRÜNTÜ.mkv"), 10.0, 60.0, 200);
        h.record_progress(Path::new("C:\\Videos\\İstanbul_Çay.webm"), 10.0, 60.0, 300);

        assert_eq!(h.recent_entries("intro", 10).len(), 1);
        assert_eq!(h.recent_entries("ıntro", 10).len(), 1);
        assert_eq!(h.recent_entries("İNTRO", 10).len(), 1);
        assert_eq!(h.recent_entries("düğün", 10).len(), 1);
        assert_eq!(h.recent_entries("ışık", 10).len(), 1);
        assert_eq!(
            h.recent_entries("ISIK".replace('S', "Ş").as_str(), 10)
                .len(),
            1
        );
        assert_eq!(h.recent_entries("istanbul", 10).len(), 1);
        assert_eq!(h.recent_entries("ıstanbul_çay", 10).len(), 1);
        assert_eq!(fold_search_tr("Iİıi"), "iiii");
    }

    #[test]
    fn portable_mode_uses_vidshrink_portable_marker_not_portable_flag() {
        let dir = std::env::temp_dir().join(format!(
            "vidshrink-portable-test-{}-{}",
            std::process::id(),
            now_unix_ms()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("mkdir");

        fs::write(dir.join("portable.flag"), b"").expect("write legacy flag");
        assert_ne!(
            resolve_app_data_dir(Some(&dir)),
            dir.join(vidshrink_update::paths::PORTABLE_FOLDER)
        );
        assert_ne!(resolve_app_data_dir(Some(&dir)), dir.join("userdata"));

        fs::write(dir.join(vidshrink_update::paths::PORTABLE_MARKER), b"")
            .expect("write portable marker");
        assert_eq!(
            resolve_app_data_dir(Some(&dir)),
            dir.join(vidshrink_update::paths::PORTABLE_FOLDER)
        );

        let _ = fs::remove_dir_all(&dir);
    }
}
