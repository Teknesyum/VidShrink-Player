Durum: BİTTİ

## Yapılanlar

1. **Tek arka plan işçisi (`rust/crates/vidshrink-app/src/recorder.rs`):**
   - `RecorderWorker` oturum (`RecorderSession`), anında tekrar (`ReplayRecorder`), aygıt yoklama (`CaptureDevices::list` / `modes_of`), ekran görüntüsü (`snapshot`), bölüm işareti (`mark`), bas-konuş (`set_microphone`) ve yetim kayıt kurtarma (`find_orphan_captures` / `recover_with_cancel`) işlemlerinin tamamını tek arka plan iş parçacığında yürütüyor; arayüz iş parçacığı `Arc<Mutex<RecorderSnapshot>>` okuyarak hiç beklemiyor.
   - Uzun teslimler `finish_with_cancel`, `save_with_cancel` ve `recover_with_cancel` ile iptal edilebilir (`Cancel`).
   - `Drop for VidShrinkApp` kapanışta `self.recorder_worker.shutdown()` çağırıyor; işçi aktif kaydı düzgün bitirip teslim ediyor (teslim düşerse temiz iptal ediyor), tekrar tamponunu durduruyor ve kapanana kadar bekliyor.

2. **Hedefler ve seçiciler (`rust/crates/vidshrink-app/src/recorder_targets.rs`, `app/recorder_tab.rs`):**
   - Ekran (`Screen`), Tek pencere (`Window`), Bölge (`Region`), Yalnız ses (`AudioOnly`), Kamera/yakalama kartı (`Device` + `CameraMode` listesi).
   - Windows için `EnumDisplayMonitors` + `GetMonitorInfoW` ile ekran listesi (`enumerate_screens`), `EnumWindows` + `DwmGetWindowAttribute(DWMWA_CLOAKED)` + `WS_EX_TOOLWINDOW` + `IsIconic` ile C# `RecorderWindows.cs` eşdeğeri açık pencere listesi (`enumerate_window_titles`).
   - Bölge hedefi için ekranı kaplayan yarı saydam GPUI seçim penceresi (`RegionPickerOverlay`): sürükleyip bırakınca çift sayıya yuvarlanmış (`normalize_even_region`) bölgeyi kaydedip kapanıyor, `Esc` iptal ediyor.

3. **Ayarlar ve doğrulama (`recorder.rs`, `app/recorder_tab.rs`):**
   - `RecorderSettings`, C# `RecorderSettings.cs` alan adları (`camelCase`) ve varsayılanlarıyla `window_dir/recorder-settings.json` dosyasına atomik kaydediliyor; eski `containerChoice` (`Mkv -> Mp4`) ve `hdrToSdrDefaultOn` göçleri destekleniyor.
   - `build_recorder_request`, `audio::build` ile ses planını, `vidshrink_core::naming::recording` ile çıktı adını ve `arguments::validate` ile doğrulamayı çalıştırıyor; doğrulama hataları kullanıcının dilinde gösteriliyor ve geçersiz istekte Başlat düğmesi kapalı duruyor.

4. **Kayıt akışı (`app/recorder_tab.rs`):**
   - Geri sayım (`0/3/5/10` sn), Başlat, Duraklat, Sürdür, Durdur/Bitir, İptal, Teslimi iptal et; geçen süre (`MM:SS`), kare sayısı, düşen kare, boyut (MB); bölüm işaretle (`mark`); ekran görüntüsü (`snapshot`); bas-konuş düğmesi (`set_microphone`).
   - `system_audio_state()` (`Switched` / `Unavailable`), `RecordOutcome::Partial` uyarısı ve açılışta `find_orphan_captures` ile yarım kalmış kayıt bulunduysa silmeden kurtarma önerisi (`recover_with_cancel`).
   - Metinler öncelikle 42 dildeki hazır `recorder.*` anahtarlarından kullanıldı; eksik kalan 12 yeni etiket hem `tr.json` hem `en.json`'a eklendi.

5. **Anında tekrar (`app/recorder_tab.rs`, `recorder.rs`):**
   - `replay::SECONDS_CHOICES` (`15/30/60/120` sn), tamponu aç/kapat (`ReplayRecorder::start`/`stop`), son N saniyeyi kaydet (`save_with_cancel`).

6. **Bitince sonuç kartı (`app/recorder_tab.rs`):**
   - Oynatıcıda aç, Küçült'e gönder, Düzenleyici'de aç, Klasörde göster.

7. **Dış komut ve uyku engeli (`app.rs`, `gestures.rs`):**
   - `AppControlHost::start_recording`, `stop_recording` ve `status()` (`RecorderState`, `last_recording_path`) gerçek kaydediciye bağlandı, `RecorderNotWired` kaldırıldı.
   - `SleepOwner::Recorder` eklendi; geri sayım, aktif kayıt, teslim veya tekrar tamponu sürerken uyku engeli açık.

## Gerçek 5 Saniyelik Ekran Kaydı Ölçümü (`ffprobe`)

Ayrıntılı ölçüm notu: `docs/olcumler/rust-gpui-kaydedici.md`

Komut: `cargo test --locked --manifest-path rust/Cargo.toml -p vidshrink-app real_screen_5s_capture_probe_and_cleanup -- --ignored --nocapture`

```text
width=2560
height=1440
r_frame_rate=30/1
duration=6.333000
nb_read_frames=180
duration=6.333000
size=622719
```

- Çıktı dosyası `ffprobe` ölçümü sonrası silindi (`!output.exists()` doğrulandı).

## Doğrulama Çıktıları

### Biçim ve Clippy

- `cargo fmt --manifest-path rust/Cargo.toml --all --check`: **GEÇTİ (çıkış kodu 0)**
- `cargo clippy --locked --manifest-path rust/Cargo.toml --workspace --all-targets -- -D warnings`: **GEÇTİ (çıkış kodu 0, 0 uyarı)**

### Kabul Komutu Ham Çıktısı

Komut: `cargo test --locked --manifest-path rust/Cargo.toml -p vidshrink-app -p vidshrink-ui -p vidshrink-mpv -p vidshrink-locales -p vidshrink-cli`

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.36s
     Running unittests src\main.rs (rust\target\debug\build\vidshrink-app/a120316020162339\out\vidshrink_player-a120316020162339.exe)

running 47 tests
test app::tests::simulated_device_loss_resets_surface_without_losing_upload_counter ... ok
test convert::tests::unique_convert_output_never_matches_input ... ok
test gestures::tests::sleep_blocker_reference_counts_multiple_owners ... ok
test bench::tests::undelivered_percent_is_not_clamped_at_zero ... ok
test editor::tests::editor_export_handle_drop_cancels_flag ... ok
test gestures::tests::left_click_gesture_handles_single_double_drag_and_hold ... ok
test gestures::tests::parses_goto_timestamps_like_csharp ... ok
test i18n::tests::app_version_reads_real_version_not_hardcoded_v2 ... ok
test recorder::tests::real_screen_5s_capture_probe_and_cleanup ... ignored, gercek ekran kaydi (5 sn)
test editor::tests::edl_preview_open_at_seeks_to_exact_position ... ok
test recorder::tests::recorder_settings_migrates_legacy_csharp_fields ... ok
test instance::tests::extra_window_keeps_projects_and_presets_in_the_shared_folder ... ok
test convert::tests::restored_orphan_queue_starts_paused_with_saved_options ... ok
test recorder_targets::tests::pick_window_titles_filters_like_csharp ... ok
test instance::tests::window_session_isolates_settings_file_per_window ... ok
test playlist::tests::finds_sorted_previous_and_next_media_files ... ok
test recorder_targets::tests::screens_and_windows_non_empty_on_interactive_desktop ... ok
test shrink::tests::parse_size_mb_matches_cli_formats ... ok
test i18n::tests::no_hardcoded_turkish_ui_strings_outside_locales ... ok
test instance::tests::single_instance_forwards_paths_and_handles_control_status ... ok
test i18n::tests::locales_load_tr_en_and_rtl_arabic_with_nonempty_keys ... ok
test shrink::tests::ui_options_map_to_plan_options_with_trim ... ok
test shrink::tests::unique_output_path_never_matches_input ... ok
test storage::tests::history_resume_bookmarks_and_clear_keep_pins ... ok
test storage::tests::queue_parses_m3u8_and_pls_and_serializes ... ok
test storage::tests::settings_loads_language_and_theme_from_legacy_003_file_when_v2_missing ... ok
test recorder::tests::worker_shutdown_finishes_active_recording_cleanly ... ok
test storage::tests::settings_roundtrip_atomically ... ok
test shrink::tests::trim_output_manual_respects_cancel ... ok
test storage::tests::turkish_search_treats_all_four_i_variants_as_equal ... ok
test update_ui::tests::silent_auto_update_respects_setting_and_env_guard ... ok
test update_ui::tests::hand_over_redirects_to_launcher_when_pending_in_installed_copy ... ok
test recorder::tests::worker_fake_backend_cancel_leaves_no_output ... ok
test update_ui::tests::failed_apply_keeps_staged_package_for_retry ... ok
test update_ui::tests::uninstalled_check_does_not_report_up_to_date_or_offline ... ok
test recorder::tests::worker_fake_backend_crashed_capture_delivers_partial ... ok
test recorder::tests::worker_fake_backend_start_pause_resume_finish ... ok
test shrink::tests::shrink_cancel_leaves_no_partial_files ... ok
test convert::tests::convert_plan_and_ffmpeg_args_match_cli_exactly ... ok
test shrink::tests::preview_computes_live_plan_for_real_clip ... ok
test convert::tests::real_file_converts_and_keeps_source_intact ... ok
test editor::tests::editor_export_cancel_leaves_no_partial_files ... ok
test convert::tests::convert_cancel_leaves_no_partial_files ... ok
test convert::tests::convert_queue_pump_journal_and_presets_roundtrip ... ok
test editor::tests::editor_split_delete_edl_autosave_and_export_roundtrip ... ok
test shrink::tests::measured_plan_matches_cli_exactly ... ok
test shrink::tests::shrink_real_clip_lands_under_target ... ok

test result: ok. 46 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 3.63s

vidshrink-cli: donustur (7 ok, 4 ignored), izle (2 ok, 1 ignored), kaynak (1 ok), komut (6 ok, 2 ignored), kurgu_ortami (0 ok, 2 ignored), teslim (5 ok, 4 ignored) — 0 failed.
vidshrink-locales: kataloglar (4 ok, 0 failed).
vidshrink-mpv: 8 ok, 0 failed.
vidshrink-ui: 9 ok + paletler 3 ok, 0 failed.
```

## Plandan Sapmalar ve Açık Sorular

- **DXGI `DdaOutputs` notu:** `recorder_targets::enumerate_dda_outputs()` şimdilik boş liste döndürüyor (motor güvenli şekilde `gdigrab` yolunu kullanıyor; çok monitörlü / HDR 60+ fps DDA yakalama için Windows DXGI COM (`IDXGIFactory1` / `IDXGIOutput6`) taraması sonraki adımda eklenebilir).
- **`vidshrink-recorder` isteği:** `CameraMode` üzerine `PartialEq` derive eklenmesi uygulama tarafında ayar karşılaştırmasını sadeleştirir (zorunlu değil, çalışma engeli yok).
- **Commit:** Atılmadı (kural 3).
