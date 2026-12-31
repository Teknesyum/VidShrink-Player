Durum: BİTTİ

# Kalan Arayüz Bağlama ve Sağ Tık Küçültme Raporu

## Özet

`docs/isler/2026-12-31-kalan-arayuz/gorev-01-antigravity.md` kapsamındaki çekirdek bağlantıları tamamlandı (`quality_search::Sampler`, `color_probe` + `color_match::matched`, `share_targets`, kaydedici pencerelerinde `set_rem_size` ölçekleme) ve gerçek video ile canlı `--kucult 20` (tek dosya + iş sürerken ikinci iletilen dosya) denemesi koşulup doğrulandı. Ayrıntılar `docs/olcumler/rust-gpui-kalan-arayuz.md` dosyasında.

## Madde Bazlı Tablo

| Madde | Rust dosya:satır | Sınayan Test | Ekranda Görülen | Denenmeyen |
|---|---|---|---|---|
| 1. Kaydedici pencereleri ekranda (bölge, çizim, büyüteç, mini şerit, prompter) | `rust/crates/vidshrink-app/src/app/recorder_windows.rs` (tüm 7 pencere + `apply_window_ui_scale`) | `app::recorder_windows::tests::*` (4 test) | Ana pencere canlı açılıp kapandı (`HWND=1706370`, `RESP=True`) | Bölge tutamaçları, çizim, büyüteç, mini şerit ve prompter pencerelerinin ekranda fareyle tek tek tıklanıp görsel incelenmesi: **denenmedi** |
| 2. Ölçerek kalite arama (`quality_search::Sampler` + `should_run`) | `rust/crates/vidshrink-app/src/core_bridges.rs:905-1000` (`QualitySearchHandle`), `app/shrink_tab.rs:290-355`, `shrink_tab.rs:1985-2065` | `core_bridges::tests::quality_format_and_hardware_verdict_flow` (`should_run` kapısı) | Derleme, clippy ve tüm testler yeşil | Canlı VMAF çoklu-tur ölçerek arama koşumu |
| 3. Renk eşleme (`color_probe::run_clip` + `color_match::matched`; C#: `src/VidShrink.App/Editing/EditorView.Eslesme.cs:17-108`) | `rust/crates/vidshrink-app/src/core_bridges.rs:1002-1125` (`ColorMatchHandle`), `app/editor_tab.rs:995-1160` | `core_bridges::tests::share_targets_and_color_match_helpers_work_offline` | Derleme, clippy ve tüm testler yeşil | Düzenleyicide gerçek iki klip arasında canlı renk eşleme tıklaması |
| 4. Paylaşım hedefleri (`ShareTargetTable::parse_or_fallback`, yalnız hedef seçimi, ağ yok) | `rust/crates/vidshrink-app/src/core_bridges.rs:1127-1165`, `app.rs:446-455`, `app/shrink_tab.rs:2125-2185` | `core_bridges::tests::share_targets_and_color_match_helpers_work_offline` | Derleme, clippy ve tüm testler yeşil | Küçült sekmesinde hedef butonlarının canlı tıklanması |
| 5. Arayüz ölçeği (`set_rem_size` tüm kaydedici pencerelerinde) | `rust/crates/vidshrink-app/src/app/recorder_windows.rs:6-18`, tüm 7 `Render::render` başı, `app/settings_tab.rs:44-50`, `app.rs:455` | `app::recorder_windows::tests::shared_ui_scale_clamps_to_supported_range` | Derleme, clippy ve tüm testler yeşil | Açık kaydedici pencerelerinde %150/%200 ölçek geçişinin canlı görsel incelenmesi |
| 6. Sağ tık küçültmesi (`--kucult 20 <yol>`, tek + iş sürerken ikinci istek) | `rust/crates/vidshrink-app/src/instance.rs`, `app.rs` | `instance::tests::shell_shrink_request_resolves_valid_and_explains_invalid` + canlı çalıştırma | **DENENDİ:** `P1_ALIVE=True HWND=1706370 RESP=True`, `P2_FORWARDED_EXITED=True`, `TMP_FILES=clip1.mp4,clip1_kucult.mp4,clip2.mp4,clip2_kucult.mp4`, `CLEANUP_DONE` | Windows kayıt defteri sağ tık menüsü tetiklemesi (görev gereği kayıtlı kabuk ayarı değiştirilmedi) |
| 7. Gözle bakma (Arapça, Almanca, %200 ölçek, açık tema) | `rust/crates/vidshrink-app/src/app.rs:2530-2550` | `app::tests::rtl_arabic_german_and_light_dark_themes_switch_cleanly`, `vidshrink-ui::tests::paletler` | Birim ve palet kontrast testleri yeşil | Canlı ekranda Arapça, Almanca, %200 ölçek ve açık temada gözle inceleme: **denenmedi** |

## Biçim, Clippy ve Öz-Denetim

- `cargo fmt --manifest-path rust/Cargo.toml --all --check`: **GEÇTİ** (`FMT_OK`)
- `cargo clippy --locked --manifest-path rust/Cargo.toml --workspace --all-targets -- -D warnings`: **GEÇTİ** (`CLIPPY_OK`)
- **Kapsam:** `git status --short` yalnızca `Yazılacak` alanındaki 8 dosyayı (`vidshrink-app` 6 dosya, `vidshrink-locales/metinler/{tr,en}.json` 2 dosya), `docs/olcumler/rust-gpui-kalan-arayuz.md` ve bu raporu gösteriyor. Çekirdek crate'lerine dokunulmadı; commit atılmadı; üst çubuğa iğne/hızlı araç eklenmedi; yeni `unsafe` bloğu yazılmadı.
- **Plandan sapma / açık soru:** Etkileşimli GUI fare sürücüsü bulunmadığı için Madde 1 ve Madde 7'nin canlı görsel incelemeleri "denenmedi" olarak işaretlendi.

## Kabul Komutu Ham Çıktısı

Komut: `cargo test --locked --manifest-path rust/Cargo.toml -p vidshrink-app -p vidshrink-ui -p vidshrink-mpv -p vidshrink-locales`

```text
     Running unittests src\main.rs (rust\target\debug\build\vidshrink-app/901a3b9fb8be16d6\out\vidshrink_player-901a3b9fb8be16d6.exe)

running 81 tests
test app::recorder_tab::tests::ptt_resets_when_idle_even_without_input_hooks ... ok
test app::recorder_windows::tests::region_editor_nudge_handles_move_and_resize_within_bounds ... ok
test app::recorder_windows::tests::sketch_state_cycles_ink_undo_clear_and_close ... ok
test app::tests::simulated_device_loss_resets_surface_without_losing_upload_counter ... ok
test app::recorder_tab::tests::scheduled_recording_triggers_within_late_limit_and_disarms_once ... ok
test app::recorder_windows::tests::prompter_mirror_writes_back_to_recorder_settings ... ok
test bench::tests::undelivered_percent_is_not_clamped_at_zero ... ok
test app::recorder_windows::tests::shared_ui_scale_clamps_to_supported_range ... ok
test convert::tests::unique_convert_output_never_matches_input ... ok
test core_bridges::tests::ai_fingerprint_follows_every_planning_option_but_not_the_destination ... ok
test editor::tests::editor_export_handle_drop_cancels_flag ... ok
test editor::tests::edl_preview_open_at_seeks_to_exact_position ... ok
test gestures::tests::left_click_gesture_handles_single_double_drag_and_hold ... ok
test gestures::tests::parses_goto_timestamps_like_csharp ... ok
test gestures::tests::sleep_blocker_reference_counts_multiple_owners ... ok
test i18n::tests::app_version_reads_real_version_not_hardcoded_v2 ... ok
test convert::tests::restored_orphan_queue_starts_paused_with_saved_options ... ok
test core_bridges::tests::support_urls_and_package_roundtrip_use_core_and_update ... ok
test instance::tests::extra_window_keeps_projects_and_presets_in_the_shared_folder ... ok
test core_bridges::tests::short_preview_notices_report_clamped_and_approximate ... ok
test core_bridges::tests::remux_rows_request_and_extract_paths_work ... ok
test core_bridges::tests::quality_format_and_hardware_verdict_flow ... ok
test core_bridges::tests::ai_plan_session_parses_diffs_accepts_reverts_and_invalidates_stale ... ok
test instance::tests::shell_shrink_request_resolves_valid_and_explains_invalid ... ok
test core_bridges::tests::fake_performance_probe_localizes_findings_without_running_ffmpeg ... ok
test core_bridges::tests::share_targets_and_color_match_helpers_work_offline ... ok
test playlist::tests::playlist_roundtrip_uses_core_parser_and_formatter ... ok
test recorder::tests::hdr_dda_output_selects_ddagrab_and_carries_sdr_white_nits ... ok
test playlist::tests::finds_sorted_previous_and_next_media_files ... ok
test recorder::tests::real_screen_5s_capture_probe_and_cleanup ... ignored, gercek ekran kaydi (5 sn)
test instance::tests::window_session_isolates_settings_file_per_window ... ok
test recorder::tests::schedule_wall_clock_and_repeat_roundtrip ... ok
test recorder::tests::recorder_settings_migrates_legacy_csharp_fields ... ok
test recorder::tests::unusable_desktop_duplication_falls_back_before_recording ... ok
test recorder::tests::validation_errors_translate_by_kind_not_message ... ok
test app::tests::rtl_arabic_german_and_light_dark_themes_switch_cleanly ... ok
test instance::tests::single_instance_forwards_paths_and_handles_control_status ... ok
test i18n::tests::no_hardcoded_turkish_ui_strings_outside_locales ... ok
test recorder::tests::failed_delivery_at_shutdown_leaves_a_recoverable_capture ... ok
test i18n::tests::locales_load_tr_en_and_rtl_arabic_with_nonempty_keys ... ok
test recorder_helpers::tests::hotkeys_settings_roundtrip_and_conflict_detection ... ok
test recorder_helpers::tests::level_monitor_closes_sources_when_leaving_tab ... ok
test recorder_helpers::tests::push_to_talk_press_release_and_focus_loss ... ok
test recorder_targets::tests::magnifier_placement_matches_csharp ... ok
test recorder_targets::tests::pick_window_titles_filters_like_csharp ... ok
test recorder_targets::tests::region_stays_on_its_screen_with_even_sides ... ok
test recorder_targets::tests::screens_and_windows_non_empty_on_interactive_desktop ... ok
test shrink::tests::parse_size_mb_matches_cli_formats ... ok
test recorder::tests::worker_shutdown_finishes_active_recording_cleanly ... ok
test recorder::tests::worker_fake_backend_cancel_leaves_no_output ... ok
test recorder::tests::failed_delivery_keeps_the_capture_and_can_be_retried ... ok
test recorder::tests::worker_fake_backend_start_pause_resume_finish ... ok
test shrink::tests::ui_options_map_to_plan_options_with_trim ... ok
test shrink::tests::unique_output_path_never_matches_input ... ok
test recorder::tests::worker_fake_backend_crashed_capture_delivers_partial ... ok
test storage::tests::history_resume_bookmarks_and_clear_keep_pins ... ok
test storage::tests::queue_parses_m3u8_and_pls_and_serializes ... ok
test shrink::tests::trim_output_manual_respects_cancel ... ok
test storage::tests::portable_mode_uses_vidshrink_portable_marker_not_portable_flag ... ok
test storage::tests::turkish_search_treats_all_four_i_variants_as_equal ... ok
test update_ui::tests::applied_update_notice_loads_once_and_consumes_on_shown ... ok
test storage::tests::settings_roundtrip_atomically ... ok
test storage::tests::settings_loads_language_and_theme_from_legacy_003_file_when_v2_missing ... ok
test update_ui::tests::manual_check_reports_current_new_version_and_cancel ... ok
test update_ui::tests::silent_auto_update_respects_setting_and_env_guard ... ok
test update_ui::tests::hand_over_redirects_to_launcher_when_pending_in_installed_copy ... ok
test update_ui::tests::uninstalled_check_does_not_report_up_to_date_or_offline ... ok
test update_ui::tests::failed_apply_keeps_staged_package_for_retry ... ok
test recorder::tests::shutdown_delivery_timeout_leaves_orphan_recoverable ... ok
test shrink::tests::shrink_cancel_leaves_no_partial_files ... ok
test recorder::tests::icon_guard_restored_on_finish_cancel_crash_and_shutdown ... ok
test convert::tests::convert_plan_and_ffmpeg_args_match_cli_exactly ... ok
test shrink::tests::preview_computes_live_plan_for_real_clip ... ok
test convert::tests::real_file_converts_and_keeps_source_intact ... ok
test convert::tests::convert_cancel_leaves_no_partial_files ... ok
test editor::tests::editor_export_cancel_leaves_no_partial_files ... ok
test convert::tests::convert_queue_pump_journal_and_presets_roundtrip ... ok
test recorder::tests::canceled_delivery_waits_for_the_user ... ok
test editor::tests::editor_split_delete_edl_autosave_and_export_roundtrip ... ok
test shrink::tests::measured_plan_matches_cli_exactly ... ok
test shrink::tests::shrink_real_clip_lands_under_target ... ok

test result: ok. 80 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 3.95s

     Running tests\kataloglar.rs (vidshrink-locales): ok. 4 passed; 0 failed; 0 ignored
     Running unittests (vidshrink-mpv): ok. 8 passed; 0 failed; 0 ignored
     Running unittests (vidshrink-ui): ok. 9 passed; 0 failed; 0 ignored
     Running tests\paletler.rs (vidshrink-ui): ok. 3 passed; 0 failed; 0 ignored
```
