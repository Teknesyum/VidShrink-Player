# Küçült Tamamlama ve Kullanıcı Verisi — Ölçüm ve Doğrulama Kaydı

Tarih: 2027-01-01  
Taban commit: `72510d44e`  
Ortam: Windows (x64), Rust workspace (`rust/Cargo.toml`)

## Doğrulama Tablosu

| Madde | Rust Dosya:Satır | Sınayan Test | Ekranda Görülen | Denenmeyen |
| --- | --- | --- | --- | --- |
| 1. İzlenen klasörde kendiliğinden kodlama ve kalıcılık | `rust/crates/vidshrink-app/src/shrink.rs:552-665,1870-1910`, `rust/crates/vidshrink-app/src/app/shrink_tab.rs:97-280`, `rust/crates/vidshrink-app/src/storage.rs:130-210`, `rust/crates/vidshrink-app/src/app.rs:253,755` | `shrink::tests::watched_enqueue_appends_during_run_skips_duplicates_and_completed`, `shrink::tests::queue_watch_finds_new_file_skips_own_output_and_reports_lost_folder`, `storage::tests::settings_roundtrip_atomically` | denenmedi | Kısa kliplerle canlı pencerede izlenen klasöre dosya bırakıp koşu sırasında ikinci dosya ekleme ve klasör silinince uyarının ekranda gözlenmesi |
| 2. Ön ayar `audio_kbps`, `max_short_edge` ve hedef boyutsuz uyarı | `rust/crates/vidshrink-app/src/shrink.rs:70-185,840-905,1912-1948`, `rust/crates/vidshrink-app/src/app/shrink_tab.rs:415-435,1445-1495`, `rust/crates/vidshrink-app/src/storage.rs:125-175`, `rust/crates/vidshrink-app/src/app.rs:480` | `shrink::tests::preset_applies_audio_kbps_max_short_edge_and_warns_on_uncapped`, `shrink::tests::user_presets_save_apply_export_import_handbrake_and_preserve_on_corrupt` | denenmedi | Canlı pencerede ses hızı / kısa kenar düğmelerine tıklayıp hedef boyutsuz HandBrake ön ayarı uygulayarak uyarının ekranda gözlenmesi |
| 3. Kullanıcı verisi (`vidshrink-userdata`: kurtarma, yedek/geri yükle/sıfırla, son kayıtlar, çıktı adı şablonu) | `rust/crates/vidshrink-app/src/core_bridges.rs:1217-1340,1725-1790`, `rust/crates/vidshrink-app/src/app/settings_tab.rs:1145-1495`, `rust/crates/vidshrink-app/src/app/recorder_tab.rs:56-60,2115-2235`, `rust/crates/vidshrink-app/src/shrink.rs:1100-1160,1268-1280,1950-1985`, `rust/crates/vidshrink-app/src/app.rs:400-415,730-758,900-920` | `core_bridges::tests::userdata_recovery_backup_restore_and_reset_roundtrip`, `core_bridges::tests::output_name_pattern_preview_validates_and_rejects_invalid`, `core_bridges::tests::recent_recordings_lists_only_prefixed_video_files`, `shrink::tests::shrink_output_path_uses_naming_pattern_and_avoids_overwrite` | denenmedi | Taşınabilir/geçici klasörde canlı pencerede yedek al / onayla geri yükle / onayla sıfırla, son kayıtları aç / klasörde göster ve çıktı adı şablonuyla gerçek klip kodlama |
| 4. Geçen görevde denenmeyenler (ilk öğeyi silme, kalite arama başlat/iptal) | `rust/crates/vidshrink-app/src/app/shrink_tab.rs` | `app::shrink_tab::tests::removing_first_shrink_queue_item_reprobes_new_head_and_rejects_stale_probe` | denenmedi | Canlı pencerede iki klip ekleyip ilk öğeyi `×` ile silme ve kalite aramayı başlatıp iptal etme |

## Notlar

- `Cargo.toml` ve `Cargo.lock` değiştirilmedi.
- `app/editor_tab.rs`, `app/editor/` ve `editor.rs` dosyalarına dokunulmadı.
- `cargo fmt --manifest-path rust/Cargo.toml --all --check` ve `cargo clippy --locked --manifest-path rust/Cargo.toml --workspace --all-targets -- -D warnings` sıfır uyarı ve sıfır hatayla geçti.
- `cargo test --locked --manifest-path rust/Cargo.toml -p vidshrink-app` sonucu: `99 passed; 0 failed; 1 ignored` (`real_screen_5s_capture_probe_and_cleanup`).
