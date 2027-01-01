# Oynatıcı Kayıtlı Listeler ve Altyazı — Ölçüm ve Doğrulama Kaydı

Tarih: 2027-01-01  
Taban commit: `3d1ca3424`  
Ortam: Windows (x64), Rust workspace (`rust/Cargo.toml`)

## Doğrulama Tablosu

| Madde | Rust Dosya:Satır | Sınayan Test | Ekranda Görülen | Denenmeyen |
| --- | --- | --- | --- | --- |
| 1. Kayıtlı oynatma listeleri (`vidshrink_ffmpeg::playlists`) | `rust/crates/vidshrink-app/src/playlists_ui.rs:1-130`, `rust/crates/vidshrink-app/src/app/player_tab.rs:545-575,2320-2830`, `rust/crates/vidshrink-app/src/app.rs:345,745,768,1035-1105,1235-1255` | `playlists_ui::tests::named_playlists_save_list_entries_rename_import_export_delete_and_skip_missing` | denenmedi | Kısa kliplerle canlı pencerede kuyruğu adla kaydedip açma, yeniden adlandırma, onaylı silme, içe/dışa aktarma ve eksik dosyanın atlanmasının ekranda gözlenmesi |
| 2. Gömülü altyazıyı dosyaya çıkarma (`vidshrink_core::subtitles::extraction` + `vidshrink_ffmpeg::tools::run`) | `rust/crates/vidshrink-app/src/subtitles_ui.rs:18-178,315-405`, `rust/crates/vidshrink-app/src/app/player_tab.rs:1995-2000,2835-2960` | `subtitles_ui::tests::unique_subtitle_output_never_overwrites_existing`, `subtitles_ui::tests::extract_embedded_subtitle_creates_srt_avoids_overwrite_and_cancel_leaves_no_partial` (gerçek `ffmpeg` ile sentetik MKV+SRT) | denenmedi | Canlı oynatıcıda gömülü altyazılı video açıp "Dosyaya Çıkar" ve "İptal" düğmelerini ekranda tıklama |
| 3. Altyazı arama ve indirme (`vidshrink-subtitles`: `OpenSubtitles`, `FileSessionStore::beside`) | `rust/crates/vidshrink-app/src/subtitles_ui.rs:181-280,407-500`, `rust/crates/vidshrink-app/src/app/player_tab.rs:2962-3175`, `rust/crates/vidshrink-app/src/app/settings_tab.rs:695,1498-1815`, `rust/crates/vidshrink-app/src/storage.rs:135-180` | `subtitles_ui::tests::opensubtitles_without_key_and_password_masking_and_non_overwriting_download`, `storage::tests::settings_roundtrip_atomically` | denenmedi | Canlı pencerede anahtarsız / ağsız OpenSubtitles durumunun ve Ayarlar kartının tıklanarak gözlenmesi |
| 4. Geçen görevde denenmeyenler (izlenen klasöre dosya bırakma, geri yükleme ve sıfırlama) | `rust/crates/vidshrink-app/src/shrink.rs`, `rust/crates/vidshrink-app/src/core_bridges.rs` | `shrink::tests::queue_watch_finds_new_file_skips_own_output_and_reports_lost_folder`, `core_bridges::tests::userdata_recovery_backup_restore_and_reset_roundtrip` | denenmedi | Taşınabilir/geçici klasörde canlı pencerede izlenen klasöre dosya bırakma, geri yükleme ve sıfırlama tıklamaları |

## Notlar

- `Cargo.toml` ve `Cargo.lock` değiştirilmedi.
- `app/editor_tab.rs`, `app/editor/` ve `editor.rs` dosyalarına dokunulmadı.
- `cargo fmt --manifest-path rust/Cargo.toml --all --check` ve `cargo clippy --locked --manifest-path rust/Cargo.toml --workspace --all-targets -- -D warnings` sıfır uyarı ve sıfır hatayla geçti.
- `cargo test --locked --manifest-path rust/Cargo.toml -p vidshrink-app` sonucu: `103 passed; 0 failed; 1 ignored` (`real_screen_5s_capture_probe_and_cleanup`).
