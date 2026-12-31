Durum: BİTTİ

# Çekirdek Bağlama Raporu

## Özet

Rust çekirdeğinde hazır olan beş iş (`VidShrink.portable`, kısa önizleme, kalite puanı + hızlı donanım kararı + başarım yoklaması, yapay zekâ planı ve kap işlemleri) `vidshrink-app` arayüzüne arka plan iş parçacıkları ve iptal belirteçleriyle bağlandı. Üst çubuğa yeni düğme eklenmedi; yeni `unsafe` bloğu yazılmadı.

## Madde Bazlı Eşleştirme Tablosu

| Madde | C# dosya:satır | Rust dosya:satır | Sınayan Test | Denenmeyen |
|---|---|---|---|---|
| 1. Taşınabilir kip dosyası (`VidShrink.portable`) | `src/VidShrink.App/Update/AppPaths.cs` (`VidShrink.portable`) | `rust/crates/vidshrink-app/src/storage.rs:23-62` (`resolve_app_data_dir`, `vidshrink_update::paths::is_portable`) | `storage::tests::portable_mode_uses_vidshrink_portable_marker_not_portable_flag` | Paketlenmiş `.exe` yanında `VidShrink.portable` ile canlı başlatma |
| 2. Kısa önizleme (`preview::encode`, `cancel`, `was_clamped`, `is_approximate`) | `src/VidShrink.App/MainWindow.axaml.cs` (kısa önizleme ve A/B karşılaştırma) | `rust/crates/vidshrink-app/src/core_bridges.rs:31-169` (`ShortPreviewHandle`), `app/shrink_tab.rs:44-100`, `app/shrink_tab.rs:256-318`, `app/shrink_tab.rs:1553-1657` | `core_bridges::tests::short_preview_notices_report_clamped_and_approximate` | GPUI A/B karşılaştırma panelinde gerçek 5 sn FFmpeg klibiyle etkileşimli oynatma |
| 3. Kalite puanı, hızlı donanım kararı ve başarım yoklaması | `KaliteSatiri.cs`, `MainWindow.OlcerekArama.cs`, `MainWindow.Yoklama.cs:344-430`, `MainWindow.axaml.cs:1362-1385`, `MainWindow.axaml.cs:4455` | `rust/crates/vidshrink-app/src/core_bridges.rs:171-434` (`QualityMeasureHandle`, `decide_hardware_fast_gpu`, `PerformanceProbeHandle`), `app/shrink_tab.rs:320-405`, `app/shrink_tab.rs:1487-1551`, `app/shrink_tab.rs:1659-1715`, `app/settings_tab.rs:648-845` | `core_bridges::tests::quality_format_and_hardware_verdict_flow`, `core_bridges::tests::fake_performance_probe_localizes_findings_without_running_ffmpeg` | Bu makinede gerçek `performance_probe::run` koşumu (görev gereği atlandı) ve gerçek FFmpeg VMAF ölçümü |
| 4. Yapay zekâ planı (yalnız pano: `prompt`, `parse`, `differences`) | `src/VidShrink.App/MainWindow.axaml.cs:3854`, `4554-4600` | `rust/crates/vidshrink-app/src/core_bridges.rs:436-530` (`AiPlanSession`), `shrink.rs:541-555`, `shrink.rs:790-810`, `app/shrink_tab.rs:373-412`, `app/shrink_tab.rs:1717-1792` | `core_bridges::tests::ai_plan_session_parses_diffs_accepts_reverts_and_invalidates_stale` | Gerçek işletim sistemi panosuyla kopyala/yapıştır döngüsü |
| 5. Kap işlemleri (`remux::run`, `remux::extract`) | `src/VidShrink.App/Editing/EditorView.Kap.cs` | `rust/crates/vidshrink-app/src/core_bridges.rs:532-741` (`RemuxHandle`, `remux_rows_from_info`, `build_remux_request`, `default_extract_path`), `app/editor_tab.rs:66-74`, `app/editor_tab.rs:990-1350` | `core_bridges::tests::remux_rows_request_and_extract_paths_work` | Canlı GPUI düzenleyicide gerçek dosya yeniden paketleme ve iz çıkarma |

## Kaydedici Pencereleri Durumu

Kaydedici pencereleri (bölge, çizim, araç çubuğu, büyüteç) ekranda açılıp denenmedi: **denenmedi**.

## Öz-Denetim, Sapmalar ve Açık Sorular

- **Kapsam:** `git status --short` yalnızca `Yazılacak` alanındaki dosyaları (`rust/crates/vidshrink-app/*`, `rust/crates/vidshrink-locales/metinler/{tr,en}.json`) ve bu raporu gösteriyor. Çekirdek paketlerine (`vidshrink-core`, `vidshrink-ffmpeg`, `vidshrink-update`, `vidshrink-recorder`) dokunulmadı; commit atılmadı.
- **Arka plan & iptal:** `ShortPreviewHandle`, `QualityMeasureHandle`, `PerformanceProbeHandle` ve `RemuxHandle` arka plan iş parçacığında çalışır, `Drop` içinde iptal edilir ve `Drop for VidShrinkApp` kapanışta hepsini iptal eder.
- **Güvenlik / `unsafe`:** Yeni `unsafe` bloğu eklenmedi.
- **Plandan sapma / açık soru:** Yok.

## Biçim ve Clippy Sonuçları

- `cargo fmt --manifest-path rust/Cargo.toml --all --check`: **GEÇTİ** (`FMT_OK`)
- `cargo clippy --locked --manifest-path rust/Cargo.toml --workspace --all-targets -- -D warnings`: **GEÇTİ** (`CLIPPY_OK`)

## Kabul Komutu Ham Çıktısı

Komut: `cargo test --locked --manifest-path rust/Cargo.toml -p vidshrink-app -p vidshrink-ui -p vidshrink-mpv -p vidshrink-locales`

```text
     Running unittests src\main.rs (rust\target\debug\build\vidshrink-app/a751af46dc905c7e\out\vidshrink_player-a751af46dc905c7e.exe)

running 73 tests
test app::recorder_tab::tests::ptt_resets_when_idle_even_without_input_hooks ... ok
test app::tests::simulated_device_loss_resets_surface_without_losing_upload_counter ... ok
test bench::tests::undelivered_percent_is_not_clamped_at_zero ... ok
test app::recorder_tab::tests::scheduled_recording_triggers_within_late_limit_and_disarms_once ... ok
test app::recorder_windows::tests::sketch_state_cycles_ink_undo_clear_and_close ... ok
test app::recorder_windows::tests::region_editor_nudge_handles_move_and_resize_within_bounds ... ok
test app::recorder_windows::tests::prompter_mirror_writes_back_to_recorder_settings ... ok
test convert::tests::unique_convert_output_never_matches_input ... ok
test editor::tests::editor_export_handle_drop_cancels_flag ... ok
test gestures::tests::left_click_gesture_handles_single_double_drag_and_hold ... ok
test gestures::tests::parses_goto_timestamps_like_csharp ... ok
test gestures::tests::sleep_blocker_reference_counts_multiple_owners ... ok
test i18n::tests::app_version_reads_real_version_not_hardcoded_v2 ... ok
test editor::tests::edl_preview_open_at_seeks_to_exact_position ... ok
test instance::tests::extra_window_keeps_projects_and_presets_in_the_shared_folder ... ok
test convert::tests::restored_orphan_queue_starts_paused_with_saved_options ... ok
test playlist::tests::finds_sorted_previous_and_next_media_files ... ok
test instance::tests::window_session_isolates_settings_file_per_window ... ok
test core_bridges::tests::short_preview_notices_report_clamped_and_approximate ... ok
test core_bridges::tests::remux_rows_request_and_extract_paths_work ... ok
test core_bridges::tests::quality_format_and_hardware_verdict_flow ... ok
test core_bridges::tests::ai_plan_session_parses_diffs_accepts_reverts_and_invalidates_stale ... ok
test core_bridges::tests::fake_performance_probe_localizes_findings_without_running_ffmpeg ... ok
test recorder::tests::real_screen_5s_capture_probe_and_cleanup ... ignored, gercek ekran kaydi (5 sn)
test playlist::tests::playlist_roundtrip_uses_core_parser_and_formatter ... ok
test recorder::tests::schedule_wall_clock_and_repeat_roundtrip ... ok
test recorder::tests::hdr_dda_output_selects_ddagrab_and_carries_sdr_white_nits ... ok
test recorder::tests::unusable_desktop_duplication_falls_back_before_recording ... ok
test recorder::tests::validation_errors_translate_by_kind_not_message ... ok
test recorder::tests::recorder_settings_migrates_legacy_csharp_fields ... ok
test i18n::tests::locales_load_tr_en_and_rtl_arabic_with_nonempty_keys ... ok
test i18n::tests::no_hardcoded_turkish_ui_strings_outside_locales ... ok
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
test recorder::tests::worker_shutdown_finishes_active_recording_cleanly ... ok
test recorder::tests::worker_fake_backend_cancel_leaves_no_output ... ok
test recorder::tests::failed_delivery_keeps_the_capture_and_can_be_retried ... ok
test shrink::tests::trim_output_manual_respects_cancel ... ok
test shrink::tests::ui_options_map_to_plan_options_with_trim ... ok
test shrink::tests::unique_output_path_never_matches_input ... ok
test storage::tests::history_resume_bookmarks_and_clear_keep_pins ... ok
test storage::tests::portable_mode_uses_vidshrink_portable_marker_not_portable_flag ... ok
test storage::tests::queue_parses_m3u8_and_pls_and_serializes ... ok
test storage::tests::settings_loads_language_and_theme_from_legacy_003_file_when_v2_missing ... ok
test storage::tests::settings_roundtrip_atomically ... ok
test storage::tests::turkish_search_treats_all_four_i_variants_as_equal ... ok
test recorder::tests::worker_fake_backend_start_pause_resume_finish ... ok
test update_ui::tests::hand_over_redirects_to_launcher_when_pending_in_installed_copy ... ok
test update_ui::tests::silent_auto_update_respects_setting_and_env_guard ... ok
test update_ui::tests::failed_apply_keeps_staged_package_for_retry ... ok
test recorder::tests::worker_fake_backend_crashed_capture_delivers_partial ... ok
test update_ui::tests::uninstalled_check_does_not_report_up_to_date_or_offline ... ok
test recorder::tests::shutdown_delivery_timeout_leaves_orphan_recoverable ... ok
test recorder::tests::icon_guard_restored_on_finish_cancel_crash_and_shutdown ... ok
test shrink::tests::shrink_cancel_leaves_no_partial_files ... ok
test convert::tests::convert_cancel_leaves_no_partial_files ... ok
test convert::tests::convert_plan_and_ffmpeg_args_match_cli_exactly ... ok
test shrink::tests::preview_computes_live_plan_for_real_clip ... ok
test convert::tests::real_file_converts_and_keeps_source_intact ... ok
test editor::tests::editor_export_cancel_leaves_no_partial_files ... ok
test convert::tests::convert_queue_pump_journal_and_presets_roundtrip ... ok
test recorder::tests::canceled_delivery_waits_for_the_user ... ok
test editor::tests::editor_split_delete_edl_autosave_and_export_roundtrip ... ok
test shrink::tests::measured_plan_matches_cli_exactly ... ok
test shrink::tests::shrink_real_clip_lands_under_target ... ok

test result: ok. 72 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 3.69s

     Running tests\kataloglar.rs (vidshrink-locales): ok. 4 passed; 0 failed; 0 ignored
     Running unittests (vidshrink-mpv): ok. 8 passed; 0 failed; 0 ignored
     Running unittests (vidshrink-ui): ok. 9 passed; 0 failed; 0 ignored
     Running tests\paletler.rs (vidshrink-ui): ok. 3 passed; 0 failed; 0 ignored
```
