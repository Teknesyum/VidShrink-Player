Durum: BİTTİ

# Kaydedici Çizim, Bölge Düzenleyici, Zamanlama, Büyüteç ve Denetim Düzeltmeleri Raporu

## Özet

`docs/isler/2026-12-31-kaydedici-cizim/gorev-01-antigravity.md` içindeki 7 madde ve arka plan DDA taraması tamamlandı. Testler sırasında `recorder.rs` içindeki `next_recording_path` ve `next_snapshot_path` fonksiyonlarının `vidshrink_core::naming::recording` çağrısına noktasız uzantı (`"mp4"`, `"png"`) verip doğrulamayı düşürdüğü de yakalanıp düzeltildi.

## Madde Bazlı Eşleştirme Tablosu

| Madde | C# dosya:satır | Rust dosya:satır | Sınayan Test | Denenmeyen |
|---|---|---|---|---|
| 1a. Bas-konuş sıfırlama (girdi kancaları kapalıyken) | `src/VidShrink.App/Recorder/RecorderView.cs` (kayıt bitişinde PTT sıfırlama) | `rust/crates/vidshrink-app/src/app/recorder_tab.rs:19-25`, `recorder_tab.rs:289-292` (`reset_ptt_when_idle`) | `app::recorder_tab::tests::ptt_resets_when_idle_even_without_input_hooks` | Gerçek donanım mikrofonuyla canlı PTT tuşu basılıyken kayıt bitişi |
| 1b. Okuma metni `prompter_mirror` geri yazımı | `src/VidShrink.App/Recorder/RecorderPrompterWindow.axaml.cs` (ayna düğmesi ve ayar kaydı) | `rust/crates/vidshrink-app/src/app/recorder_windows.rs:259-290`, `recorder_windows.rs:463-474`, `recorder_windows.rs:549-555`, `app.rs:1322-1324` (`sync_prompter_to_settings`) | `app::recorder_windows::tests::prompter_mirror_writes_back_to_recorder_settings` | GPUI okuma metni penceresinin etkileşimli tıklanması |
| 2. Hata türleri (`ValidationKind` & `DimensionTarget`) | `src/VidShrink.App/Recorder/RecorderView.cs` (doğrulama hata çevirisi) | `rust/crates/vidshrink-app/src/recorder.rs:762-783` (`localize_validation_error`) | `recorder::tests::validation_errors_translate_by_kind_not_message` | Tüm 70+ `ValidationKind` dalının ayrı ayrı çeviri metni (geri kalanlar `recorder.error.invalid` ile sarılır) |
| 3. Bölge düzenleyici (tutamak, yapışma, oran, hazır boyut, dondurulmuş ekran, klavye ince ayarı) | `src/VidShrink.App/Recorder/RecorderRegionEditor.axaml.cs`, `RecorderRegionPicker.cs` | `rust/crates/vidshrink-app/src/app/recorder_windows.rs:791-1255` (`open_region_editor_window`, `apply_region_key_nudge`, `RegionEditorWindow`), `recorder_targets.rs:101-145` (`enumerate_window_frames`, `capture_screen_bgra`) | `app::recorder_windows::tests::region_editor_nudge_handles_move_and_resize_within_bounds` | Çok monitörlü canlı masaüstünde etkileşimli fare sürüklemesi ve görsel yapışma çizgileri |
| 4. Zamanlanmış kayıt (`schedule` modülü, `Once`/`Daily`/`Weekly`, geç kalma sınırı) | `src/VidShrink.App/Recorder/RecorderSchedule.cs` | `rust/crates/vidshrink-app/src/recorder.rs:94-98`, `recorder.rs:450-496`, `app/recorder_tab.rs:27-53`, `recorder_tab.rs:384-399`, `recorder_tab.rs:1659-1815` | `recorder::tests::schedule_wall_clock_and_repeat_roundtrip`, `app::recorder_tab::tests::scheduled_recording_triggers_within_late_limit_and_disarms_once` | Gerçek sistem saatinin hedef dakikaya geçişini bekleyerek canlı kayıt başlatma |
| 5. SDR beyaz düzeyi ve HDR `ddagrab` akışı | `src/VidShrink.App/Recorder/RecorderView.cs` (`ChooseCapture` / `sdr_white_level`) | `rust/crates/vidshrink-app/src/recorder.rs:740-743` (`hdr::choose_capture` -> `RecorderCapture::Ddagrab`, `DdaOutput.sdr_white_nits`) | `recorder::tests::hdr_dda_output_selects_ddagrab_and_carries_sdr_white_nits` | Gerçek HDR monitörde canlı `ddagrab` + `zscale` FFmpeg kaydı |
| 6. Ekrana çizim (kayıt içine giren katman + kayıttan dışlanan araç çubuğu) | `src/VidShrink.App/Recorder/RecorderSketch*.cs`, `SketchArea.cs`, `RecorderView.Cizim.cs` | `rust/crates/vidshrink-app/src/app/recorder_windows.rs:869-951`, `recorder_windows.rs:1257-1776` (`SketchOverlayWindow`, `SketchToolbarWindow`, `SketchSharedState`), `app/recorder_tab.rs:271-279` | `app::recorder_windows::tests::sketch_state_cycles_ink_undo_clear_and_close` | Gerçek ekran kaydında çizim katmanının videoya girmesi ve araç çubuğunun dışlanması |
| 7. İmleç büyüteci | `src/VidShrink.App/Recorder/RecorderMagnifier.cs` | `rust/crates/vidshrink-app/src/recorder_targets.rs:73-138` (`magnifier_source_rect`, `magnifier_window_pos`, `capture_screen_bgra`), `app/recorder_windows.rs:953-996`, `recorder_windows.rs:1778-1935` (`MagnifierWindow`) | `recorder_targets::tests::magnifier_placement_matches_csharp` | Canlı masaüstünde imleci takip eden GPUI büyüteç penceresinin görsel denetimi |
| Ek: DDA taramasını arka plan iş parçacığına taşıma | — | `rust/crates/vidshrink-app/src/recorder.rs:802`, `recorder.rs:1066-1071`, `app.rs:429-439`, `app/recorder_tab.rs:76-87`, `recorder_tab.rs:146-157` | `recorder::tests::*`, `vidshrink-app` tüm birim testleri | Gerçek çoklu DXGI bağdaştırıcı altında başlangıç süresi ölçümü |

## Öz-Denetim Bulguları

1. **Veri kaybı / yanlış uzantı düzeltmesi:** `recorder.rs::next_recording_path` ve `next_snapshot_path`, `naming::recording` fonksiyonuna başında nokta olmayan uzantı geçiyordu (`kayit_...mp4`); nokta eklenerek (`.mp4`, `.png`) doğrulama hatası giderildi. `prompter_mirror` ve zamanlama ayarları hem değişiklikte hem de `Drop for VidShrinkApp` içinde kalıcı kaydediliyor. `Once` zamanlaması tetiklendikten sonra `Off` durumuna alınıp diske yazılıyor.
2. **Arayüz iş parçacığı kilitleme:** `displays::enumerate_dda_outputs()` çağrısı `VidShrinkApp::new` ve `refresh_recorder_targets` içinden kaldırılıp `RecorderWorker`'ın arka plan `vidshrink-recorder-probe` iş parçacığına taşındı. Büyüteç ekran yaması yakalaması (`capture_screen_bgra`) `cx.background_executor().spawn(...)` üzerinde koşuyor.
3. **Kapanışta pencere ve kaynak temizliği:** `Drop for VidShrinkApp` içinde Mini, Okuma Metni, Çizim (`close_and_clear`), Büyüteç (`should_close = true`) ve Girdi Katmanı kapatılıyor; kancalar durduruluyor, genel kısayollar çözülüyor, `RecorderWorker::shutdown()` çağrılıyor. `MagnifierWindow` eski `RenderImage` nesnelerini `window.drop_image` ile serbest bırakıyor.
4. **Kapsam kontrolü:** `git status --short` yalnızca `Yazılacak` alanındaki 7 dosyayı (`vidshrink-app` 5 dosya, `vidshrink-locales/metinler/{tr,en}.json` 2 dosya) ve rapor klasörünü gösteriyor. `vidshrink-recorder`, `vidshrink-core`, `vidshrink-ffmpeg` değiştirilmedi; yeni dış bağımlılık eklenmedi; commit atılmadı.

## Biçim ve Clippy Sonuçları

- `cargo fmt --manifest-path rust/Cargo.toml --all --check`: **GEÇTİ** (`FMT_OK`)
- `cargo clippy --locked --manifest-path rust/Cargo.toml --workspace --all-targets -- -D warnings`: **GEÇTİ** (`CLIPPY_OK`)

## Kabul Testi Ham Çıktısı

Komut: `cargo test --locked --manifest-path rust/Cargo.toml -p vidshrink-app -p vidshrink-ui -p vidshrink-mpv -p vidshrink-locales -p vidshrink-cli`

```text
     Running unittests src\main.rs (rust\target\debug\build\vidshrink-app/a751af46dc905c7e\out\vidshrink_player-a751af46dc905c7e.exe)

running 66 tests
test app::recorder_tab::tests::ptt_resets_when_idle_even_without_input_hooks ... ok
test app::recorder_tab::tests::scheduled_recording_triggers_within_late_limit_and_disarms_once ... ok
test app::tests::simulated_device_loss_resets_surface_without_losing_upload_counter ... ok
test app::recorder_windows::tests::sketch_state_cycles_ink_undo_clear_and_close ... ok
test bench::tests::undelivered_percent_is_not_clamped_at_zero ... ok
test app::recorder_windows::tests::prompter_mirror_writes_back_to_recorder_settings ... ok
test app::recorder_windows::tests::region_editor_nudge_handles_move_and_resize_within_bounds ... ok
test convert::tests::unique_convert_output_never_matches_input ... ok
test editor::tests::editor_export_handle_drop_cancels_flag ... ok
test gestures::tests::left_click_gesture_handles_single_double_drag_and_hold ... ok
test gestures::tests::parses_goto_timestamps_like_csharp ... ok
test gestures::tests::sleep_blocker_reference_counts_multiple_owners ... ok
test i18n::tests::app_version_reads_real_version_not_hardcoded_v2 ... ok
test editor::tests::edl_preview_open_at_seeks_to_exact_position ... ok
test playlist::tests::playlist_roundtrip_uses_core_parser_and_formatter ... ok
test instance::tests::extra_window_keeps_projects_and_presets_in_the_shared_folder ... ok
test convert::tests::restored_orphan_queue_starts_paused_with_saved_options ... ok
test recorder::tests::hdr_dda_output_selects_ddagrab_and_carries_sdr_white_nits ... ok
test recorder::tests::real_screen_5s_capture_probe_and_cleanup ... ignored, gercek ekran kaydi (5 sn)
test playlist::tests::finds_sorted_previous_and_next_media_files ... ok
test recorder::tests::schedule_wall_clock_and_repeat_roundtrip ... ok
test instance::tests::window_session_isolates_settings_file_per_window ... ok
test recorder::tests::recorder_settings_migrates_legacy_csharp_fields ... ok
test recorder::tests::validation_errors_translate_by_kind_not_message ... ok
test i18n::tests::no_hardcoded_turkish_ui_strings_outside_locales ... ok
test i18n::tests::locales_load_tr_en_and_rtl_arabic_with_nonempty_keys ... ok
test instance::tests::single_instance_forwards_paths_and_handles_control_status ... ok
test recorder_helpers::tests::hotkeys_settings_roundtrip_and_conflict_detection ... ok
test recorder_helpers::tests::level_monitor_closes_sources_when_leaving_tab ... ok
test recorder_helpers::tests::push_to_talk_press_release_and_focus_loss ... ok
test recorder_targets::tests::magnifier_placement_matches_csharp ... ok
test recorder_targets::tests::pick_window_titles_filters_like_csharp ... ok
test recorder_targets::tests::region_stays_on_its_screen_with_even_sides ... ok
test recorder_targets::tests::screens_and_windows_non_empty_on_interactive_desktop ... ok
test recorder::tests::failed_delivery_at_shutdown_leaves_a_recoverable_capture ... ok
test shrink::tests::parse_size_mb_matches_cli_formats ... ok
test recorder::tests::worker_fake_backend_cancel_leaves_no_output ... ok
test recorder::tests::worker_shutdown_finishes_active_recording_cleanly ... ok
test recorder::tests::failed_delivery_keeps_the_capture_and_can_be_retried ... ok
test recorder::tests::worker_fake_backend_start_pause_resume_finish ... ok
test shrink::tests::ui_options_map_to_plan_options_with_trim ... ok
test shrink::tests::unique_output_path_never_matches_input ... ok
test storage::tests::history_resume_bookmarks_and_clear_keep_pins ... ok
test storage::tests::queue_parses_m3u8_and_pls_and_serializes ... ok
test storage::tests::settings_loads_language_and_theme_from_legacy_003_file_when_v2_missing ... ok
test recorder::tests::worker_fake_backend_crashed_capture_delivers_partial ... ok
test storage::tests::turkish_search_treats_all_four_i_variants_as_equal ... ok
test storage::tests::settings_roundtrip_atomically ... ok
test shrink::tests::trim_output_manual_respects_cancel ... ok
test update_ui::tests::silent_auto_update_respects_setting_and_env_guard ... ok
test update_ui::tests::hand_over_redirects_to_launcher_when_pending_in_installed_copy ... ok
test update_ui::tests::failed_apply_keeps_staged_package_for_retry ... ok
test update_ui::tests::uninstalled_check_does_not_report_up_to_date_or_offline ... ok
test recorder::tests::shutdown_delivery_timeout_leaves_orphan_recoverable ... ok
test shrink::tests::shrink_cancel_leaves_no_partial_files ... ok
test recorder::tests::icon_guard_restored_on_finish_cancel_crash_and_shutdown ... ok
test convert::tests::convert_cancel_leaves_no_partial_files ... ok
test editor::tests::editor_export_cancel_leaves_no_partial_files ... ok
test convert::tests::convert_plan_and_ffmpeg_args_match_cli_exactly ... ok
test shrink::tests::preview_computes_live_plan_for_real_clip ... ok
test convert::tests::real_file_converts_and_keeps_source_intact ... ok
test recorder::tests::canceled_delivery_waits_for_the_user ... ok
test editor::tests::editor_split_delete_edl_autosave_and_export_roundtrip ... ok
test convert::tests::convert_queue_pump_journal_and_presets_roundtrip ... ok
test shrink::tests::measured_plan_matches_cli_exactly ... ok
test shrink::tests::shrink_real_clip_lands_under_target ... ok

test result: ok. 65 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 3.69s

     Running tests\donustur.rs: ok. 7 passed; 0 failed; 4 ignored
     Running tests\izle.rs: ok. 2 passed; 0 failed; 1 ignored
     Running tests\kaynak.rs: ok. 1 passed; 0 failed; 0 ignored
     Running tests\komut.rs: ok. 6 passed; 0 failed; 2 ignored
     Running tests\kurgu_ortami.rs: ok. 0 passed; 0 failed; 2 ignored
     Running tests\teslim.rs: ok. 5 passed; 0 failed; 4 ignored
     Running tests\kataloglar.rs (vidshrink-locales): ok. 4 passed; 0 failed; 0 ignored
     Running unittests (vidshrink-mpv): ok. 8 passed; 0 failed; 0 ignored
     Running unittests (vidshrink-ui): ok. 9 passed; 0 failed; 0 ignored
     Running tests\paletler.rs (vidshrink-ui): ok. 3 passed; 0 failed; 0 ignored
```
