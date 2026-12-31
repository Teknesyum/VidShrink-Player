Durum: BİTTİ

# Destek Arayüzü, Güncelleme, Kabuk Küçültme İsteği ve Ekran Denemesi Raporu

## Özet

`docs/isler/2026-12-31-destek-arayuz/gorev-01-antigravity.md` içindeki 6 madde uygulandı: Ayarlar > Destek bölümü, `manual_check` + `AppliedUpdateNotice` sol üst tek seferlik bildirimi, Küçült `keep_source_dates` (varsayılan `false`, C# `src/VidShrink.Ffmpeg/ShrinkEngine.cs:138` ve `EncodeRunner.cs:923` ile aynı) + `log_folder` aktarımı, kabuktan gelen `--kucult` isteğinin `shrink_request::resolve` ile çözümlenmesi, simgeli düğmelerin ekran okuyucu adlarının yerelleştirilmesi ve yalıtılmış GPUI penceresinin canlı başlatma denemesi.

## Madde Bazlı Tablo

| Madde | Rust dosya:satır | Sınayan Test | Ekranda Görülen | Denenmeyen |
|---|---|---|---|---|
| 1. Ayarlar > Destek (günlük, sistem özeti, paket, sürüm notları, sorun bildir) | `rust/crates/vidshrink-app/src/core_bridges.rs:804-872`, `app/settings_tab.rs:648-840` | `core_bridges::tests::support_urls_and_package_roundtrip_use_core_and_update` | Ana pencere açılıp temiz kapandı (`HWND=592182`, `RESPONDING=True`) | Ayarlar > Destek düğmelerinin etkileşimli tıklanması ve tarayıcı açılışı |
| 2. Güncelleme (`manual_check` + sol üstte tek seferlik `AppliedUpdateNotice`) | `rust/crates/vidshrink-app/src/update_ui.rs:146-218`, `update_ui.rs:475-525`, `app/settings_tab.rs:143-163`, `app.rs:444-453`, `app.rs:2125-2180` | `update_ui::tests::manual_check_reports_current_new_version_and_cancel`, `update_ui::tests::applied_update_notice_loads_once_and_consumes_on_shown` | Ana pencere açılışı temiz | Gerçek kurulu kopyada uzak manifest ile ağ üzerinden canlı `manual_check` ve sol üst bildirim banner'ı görsel denetimi |
| 3. Küçült (`keep_source_dates` + `log_folder`; C# varsayılanı `false`: `ShrinkEngine.cs:138`, `EncodeRunner.cs:923`, `MainWindow.axaml.cs:1669,1743,4642`) | `rust/crates/vidshrink-app/src/storage.rs:116-143`, `shrink.rs:94-126`, `shrink.rs:541-584`, `shrink.rs:765-918`, `app/shrink_tab.rs:265-275`, `app/shrink_tab.rs:1555-1575` | `storage::tests::settings_roundtrip_atomically`, `shrink::tests::shrink_real_clip_lands_under_target` | Ana pencere açılışı temiz | Küçült sekmesinde tarih koruma düğmesine tıklayıp çıktı dosya zaman damgasının elle incelenmesi |
| 4. Kabuktan gelen küçültme isteği (`shrink_request::resolve`) | `rust/crates/vidshrink-app/src/instance.rs:12-35`, `instance.rs:60-66`, `app.rs:395-413`, `app.rs:682-686`, `app.rs:716-736` | `instance::tests::shell_shrink_request_resolves_valid_and_explains_invalid` | Ana pencere `--yeni-pencere` ile açılıp kapandı | Sağ tık kabuk menüsünden gerçek `--kucult 25 <dosya>` çağrısı |
| 5. Ekranda deneme (Kaydedici + Küçült + Düzenleyici) | `docs/olcumler/rust-gpui-destek-ve-ekran.md` | `app::recorder_windows::tests::*`, `core_bridges::tests::*` | Yalnız yalıtılmış ana pencere (`--yeni-pencere`): `ALIVE=True HWND=592182 TITLE=VidShrink Player RESPONDING=True CLOSED=True` | Kaydedici (bölge tutamaçları, çizim, büyüteç, mini şerit, prompter) ve Küçült/Düzenleyici (canlı önizleme, kalite ölçümü, pano, kap değiştirme) etkileşimli tıklama denemeleri: **denenmedi** |
| 6. Ekran okuyucu adları (`−`, `+`, `◀|`, `|▶`) | `rust/crates/vidshrink-app/src/app/player_tab.rs:1040-1062`, `player_tab.rs:1230-1255`, `app/convert_tab.rs:571-592`, `convert_tab.rs:817-835`, `app/shrink_tab.rs:2216-2235`, `vidshrink-locales/metinler/{tr,en}.json` | `i18n::tests::no_hardcoded_turkish_ui_strings_outside_locales`, `kataloglar::yeni_arayuz_metinleri_iki_dilde_de_tam` | Ana pencere açılışı temiz | NVDA / Anlatıcı ile canlı seslendirme denetimi |

## Öz-Denetim, Sapmalar ve Açık Sorular

- **Kapsam:** `git status --short` yalnızca `Yazılacak` alanındaki dosyaları (`vidshrink-app`, `vidshrink-locales/metinler/{tr,en}.json`, `docs/olcumler/rust-gpui-destek-ve-ekran.md`) ve bu raporu gösteriyor. Çekirdek crate'lerine dokunulmadı; commit atılmadı; üst çubuğa düğme eklenmedi; yeni `unsafe` bloğu yazılmadı; sabit sahte ölçüm değeri yazılmadı.
- **Plandan sapma / açık soru:** Etkileşimli alt pencere tıklamaları bu ortamda otomatik GUI sürücüsü olmadığı için gerçekleştirilemedi ve `docs/olcumler/rust-gpui-destek-ve-ekran.md` içinde "denenmedi" olarak işlendi.

## Biçim ve Clippy Sonuçları

- `cargo fmt --manifest-path rust/Cargo.toml --all --check`: **GEÇTİ** (`FMT_OK`)
- `cargo clippy --locked --manifest-path rust/Cargo.toml --workspace --all-targets -- -D warnings`: **GEÇTİ** (`CLIPPY_OK`)

## Kabul Komutu Ham Çıktısı

Komut: `cargo test --locked --manifest-path rust/Cargo.toml -p vidshrink-app -p vidshrink-ui -p vidshrink-mpv -p vidshrink-locales`

```text
     Running unittests src\main.rs (rust\target\debug\build\vidshrink-app/901a3b9fb8be16d6\out\vidshrink_player-901a3b9fb8be16d6.exe)

running 78 tests
test app::recorder_tab::tests::ptt_resets_when_idle_even_without_input_hooks ... ok
test app::recorder_windows::tests::region_editor_nudge_handles_move_and_resize_within_bounds ... ok
test bench::tests::undelivered_percent_is_not_clamped_at_zero ... ok
test app::recorder_tab::tests::scheduled_recording_triggers_within_late_limit_and_disarms_once ... ok
test app::recorder_windows::tests::prompter_mirror_writes_back_to_recorder_settings ... ok
test core_bridges::tests::ai_fingerprint_follows_every_planning_option_but_not_the_destination ... ok
test app::recorder_windows::tests::sketch_state_cycles_ink_undo_clear_and_close ... ok
test app::tests::simulated_device_loss_resets_surface_without_losing_upload_counter ... ok
test convert::tests::unique_convert_output_never_matches_input ... ok
test editor::tests::editor_export_handle_drop_cancels_flag ... ok
test gestures::tests::left_click_gesture_handles_single_double_drag_and_hold ... ok
test gestures::tests::parses_goto_timestamps_like_csharp ... ok
test gestures::tests::sleep_blocker_reference_counts_multiple_owners ... ok
test i18n::tests::app_version_reads_real_version_not_hardcoded_v2 ... ok
test editor::tests::edl_preview_open_at_seeks_to_exact_position ... ok
test convert::tests::restored_orphan_queue_starts_paused_with_saved_options ... ok
test instance::tests::extra_window_keeps_projects_and_presets_in_the_shared_folder ... ok
test core_bridges::tests::support_urls_and_package_roundtrip_use_core_and_update ... ok
test instance::tests::window_session_isolates_settings_file_per_window ... ok
test core_bridges::tests::remux_rows_request_and_extract_paths_work ... ok
test core_bridges::tests::short_preview_notices_report_clamped_and_approximate ... ok
test core_bridges::tests::quality_format_and_hardware_verdict_flow ... ok
test core_bridges::tests::ai_plan_session_parses_diffs_accepts_reverts_and_invalidates_stale ... ok
test instance::tests::shell_shrink_request_resolves_valid_and_explains_invalid ... ok
test core_bridges::tests::fake_performance_probe_localizes_findings_without_running_ffmpeg ... ok
test recorder::tests::hdr_dda_output_selects_ddagrab_and_carries_sdr_white_nits ... ok
test recorder::tests::real_screen_5s_capture_probe_and_cleanup ... ignored, gercek ekran kaydi (5 sn)
test playlist::tests::playlist_roundtrip_uses_core_parser_and_formatter ... ok
test recorder::tests::schedule_wall_clock_and_repeat_roundtrip ... ok
test playlist::tests::finds_sorted_previous_and_next_media_files ... ok
test recorder::tests::unusable_desktop_duplication_falls_back_before_recording ... ok
test recorder::tests::validation_errors_translate_by_kind_not_message ... ok
test recorder::tests::recorder_settings_migrates_legacy_csharp_fields ... ok
test i18n::tests::no_hardcoded_turkish_ui_strings_outside_locales ... ok
test instance::tests::single_instance_forwards_paths_and_handles_control_status ... ok
test i18n::tests::locales_load_tr_en_and_rtl_arabic_with_nonempty_keys ... ok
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
test recorder::tests::worker_fake_backend_start_pause_resume_finish ... ok
test recorder::tests::failed_delivery_keeps_the_capture_and_can_be_retried ... ok
test shrink::tests::ui_options_map_to_plan_options_with_trim ... ok
test shrink::tests::unique_output_path_never_matches_input ... ok
test storage::tests::history_resume_bookmarks_and_clear_keep_pins ... ok
test storage::tests::portable_mode_uses_vidshrink_portable_marker_not_portable_flag ... ok
test storage::tests::queue_parses_m3u8_and_pls_and_serializes ... ok
test storage::tests::settings_loads_language_and_theme_from_legacy_003_file_when_v2_missing ... ok
test storage::tests::settings_roundtrip_atomically ... ok
test storage::tests::turkish_search_treats_all_four_i_variants_as_equal ... ok
test update_ui::tests::applied_update_notice_loads_once_and_consumes_on_shown ... ok
test recorder::tests::worker_fake_backend_crashed_capture_delivers_partial ... ok
test update_ui::tests::failed_apply_keeps_staged_package_for_retry ... ok
test update_ui::tests::manual_check_reports_current_new_version_and_cancel ... ok
test shrink::tests::trim_output_manual_respects_cancel ... ok
test update_ui::tests::silent_auto_update_respects_setting_and_env_guard ... ok
test update_ui::tests::hand_over_redirects_to_launcher_when_pending_in_installed_copy ... ok
test update_ui::tests::uninstalled_check_does_not_report_up_to_date_or_offline ... ok
test shrink::tests::shrink_cancel_leaves_no_partial_files ... ok
test recorder::tests::shutdown_delivery_timeout_leaves_orphan_recoverable ... ok
test recorder::tests::icon_guard_restored_on_finish_cancel_crash_and_shutdown ... ok
test convert::tests::convert_cancel_leaves_no_partial_files ... ok
test convert::tests::convert_plan_and_ffmpeg_args_match_cli_exactly ... ok
test shrink::tests::preview_computes_live_plan_for_real_clip ... ok
test convert::tests::real_file_converts_and_keeps_source_intact ... ok
test editor::tests::editor_export_cancel_leaves_no_partial_files ... ok
test convert::tests::convert_queue_pump_journal_and_presets_roundtrip ... ok
test editor::tests::editor_split_delete_edl_autosave_and_export_roundtrip ... ok
test recorder::tests::canceled_delivery_waits_for_the_user ... ok
test shrink::tests::measured_plan_matches_cli_exactly ... ok
test shrink::tests::shrink_real_clip_lands_under_target ... ok

test result: ok. 77 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 3.50s

     Running tests\kataloglar.rs (vidshrink-locales): ok. 4 passed; 0 failed; 0 ignored
     Running unittests (vidshrink-mpv): ok. 8 passed; 0 failed; 0 ignored
     Running unittests (vidshrink-ui): ok. 9 passed; 0 failed; 0 ignored
     Running tests\paletler.rs (vidshrink-ui): ok. 3 passed; 0 failed; 0 ignored
```
