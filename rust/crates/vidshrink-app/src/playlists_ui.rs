use std::path::{Path, PathBuf};

use vidshrink_core::playlist::{self, PlaylistEntry};
use vidshrink_ffmpeg::playlists::{
    NamedPlaylist, NamedPlaylistEntry, NamedPlaylistError, NamedPlaylists,
};

const DEFAULT_ANSI_CODE_PAGE: i32 = 1254;

#[derive(Debug, Default)]
pub struct NamedPlaylistsState {
    pub lists: Vec<NamedPlaylist>,
    pub selected: Option<String>,
    pub selected_entries: Vec<NamedPlaylistEntry>,
    pub name_input: String,
    pub name_editing: bool,
    pub confirm_delete: Option<String>,
    pub notice: Option<String>,
}

pub fn store_for(storage_dir: &Path) -> NamedPlaylists {
    NamedPlaylists::in_settings(storage_dir, DEFAULT_ANSI_CODE_PAGE)
}

pub fn queue_to_playlist_entries(items: &[PathBuf]) -> Vec<PlaylistEntry> {
    items
        .iter()
        .map(|p| PlaylistEntry::new(p.to_string_lossy().into_owned()))
        .collect()
}

pub fn playable_targets(entries: &[NamedPlaylistEntry]) -> Vec<String> {
    entries
        .iter()
        .filter(|e| !e.missing)
        .map(|e| e.path.clone())
        .collect()
}

pub fn entry_display_name(entry: &NamedPlaylistEntry) -> String {
    let base = Path::new(&entry.path)
        .file_name()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| entry.path.clone());
    if entry.missing {
        crate::i18n::tr_fmt("player.playlists.missing", &[&base])
    } else {
        base
    }
}

pub fn is_entry_playable(path: &Path) -> bool {
    let text = path.to_string_lossy();
    playlist::is_remote(&text) || path.is_file()
}

pub fn localize_playlist_error(err: &NamedPlaylistError) -> String {
    match err {
        NamedPlaylistError::BadName => crate::i18n::tr("rust.ui.playlists.err_bad_name"),
        NamedPlaylistError::Empty => crate::i18n::tr("rust.ui.playlists.err_empty"),
        NamedPlaylistError::Taken => crate::i18n::tr("rust.ui.playlists.err_taken"),
        NamedPlaylistError::NotFound => crate::i18n::tr("rust.ui.playlists.err_not_found"),
        NamedPlaylistError::Io(io_err) => io_err.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn named_playlists_save_list_entries_rename_import_export_delete_and_skip_missing() {
        crate::i18n::set_active(&crate::i18n::UiStrings::load_for(Some("tr")));
        let dir = std::env::temp_dir().join(format!(
            "vidshrink-named-pl-{}-{}",
            std::process::id(),
            crate::storage::now_unix_ms()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("mkdir");

        let real_clip = dir.join("clip-real.mp4");
        let missing_clip = dir.join("clip-gone.mp4");
        std::fs::write(&real_clip, b"video").expect("write real");

        let store = store_for(&dir);
        let entries = queue_to_playlist_entries(&[real_clip.clone(), missing_clip.clone()]);
        let saved_name = store.save("Aksam", &entries).expect("save");
        assert_eq!(saved_name, "Aksam");

        let lists = store.list();
        assert_eq!(lists.len(), 1);
        assert_eq!(lists[0].name, "Aksam");
        assert_eq!(lists[0].count, 2);
        assert_eq!(lists[0].missing, 1);

        let loaded = store.entries(&lists[0].file).expect("entries");
        assert_eq!(loaded.len(), 2);
        assert!(!loaded[0].missing);
        assert!(loaded[1].missing);
        let disp = entry_display_name(&loaded[1]);
        assert!(
            disp.to_ascii_lowercase().contains("clip-gone.mp4"),
            "disp={disp:?}, entry={:?}",
            loaded[1]
        );

        let playable = playable_targets(&loaded);
        assert_eq!(playable.len(), 1);
        assert!(playable[0].ends_with("clip-real.mp4"));

        let renamed = store.rename("Aksam", "Gece").expect("rename");
        assert_eq!(renamed, "Gece");
        assert_eq!(store.list().len(), 1);
        assert_eq!(store.list()[0].name, "Gece");

        let export_file = dir.join("exported.m3u8");
        store.export("Gece", &export_file).expect("export");
        assert!(export_file.is_file());

        store.delete("Gece").expect("delete");
        assert!(store.list().is_empty());

        let imported = store.import(&export_file).expect("import");
        assert_eq!(imported, "exported");
        assert_eq!(store.list().len(), 1);

        assert!(is_entry_playable(&real_clip));
        assert!(!is_entry_playable(&missing_clip));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
