Durum: BİTTİ

# Oynatıcı Kayıtlı Listeler ve Altyazı Raporu (`2027-01-01-oynatici-liste-altyazi`)

Taban commit: `3d1ca3424`  
Çalışma klasörü: `C:\Users\Administrator\Desktop\Projeler\VidShrink\.claude\worktrees\ag-duzenleyici`  
Commit durumu: Commit atılmadı (işçi kuralı gereği).

## Özet

1. **Kayıtlı oynatma listeleri (`playlists_ui.rs`, `player_tab.rs`, `app.rs`):**
   - `vidshrink_ffmpeg::playlists::NamedPlaylists::in_settings` bağlandı: şimdiki kuyruğu adla kaydetme (`save`), listeleri listeleme (`list`), öğelerini gösterme (`entries`), açma (eksik dosyaları `playable_targets` ile atlayarak oynatma), yeniden adlandırma (`rename`), onaylı silme (`delete`), içe aktarma (`import`) ve dışa aktarma (`export`).
   - Eksik dosyalar listede `player.playlists.missing` ve `danger_text` rengiyle belli ediliyor; sonraki/önceki parça geçişinde (`open_folder_neighbor`) de oynatılamayan eksik girdiler atlanıyor.
   - Uzun dosya işlemleri arka iş parçacığında çalışıyor.
2. **Gömülü altyazıyı dosyaya çıkarma (`subtitles_ui.rs`, `player_tab.rs`):**
   - `vidshrink_core::subtitles::extraction` (`track`, `extension`, `build`) ile argümanlar kurulup `vidshrink_ffmpeg::tools::run` ile arka iş parçacığında çalıştırılıyor (`SubtitleExtractHandle`).
   - Çıktı önce geçici dosyaya yazılıyor, başarıda benzersiz ada (`unique_subtitle_output`, var olanın üstüne yazmaz) taşınıyor; iptal veya hata durumunda geçici dosya silinerek yarım dosya bırakılmıyor.
   - Gerçek `ffmpeg` ile sentetik MKV+SRT üzerinde çıkarım, ikinci çıkarımda ezmeme ve iptalde artık dosya kalmaması birim testiyle doğrulandı.
3. **Altyazı arama ve indirme (`subtitles_ui.rs`, `settings_tab.rs`, `player_tab.rs`, `storage.rs`):**
   - `vidshrink-subtitles` (`OpenSubtitles`, `FileSessionStore::beside`, `WebTransport`, `KEY_PAGE_URL`) bağlandı.
   - Gömülü API anahtarı yok (`opensubtitles_api_key` varsayılan boş); anahtar yoksa `player.subtitle.download.nokey` ve `KEY_PAGE_URL` açan düğme gösteriliyor.
   - Parola `AppSettings`'e kaydedilmiyor, giriş çağrısında bellekten `std::mem::take` ile alınıp temizleniyor, ekranda maskeli (`•`) gösteriliyor ve hiçbir hata/günlük metnine düşmüyor (`OpenSubtitles::login` maskelemesi + sabit yerelleştirilmiş hata metinleri).
   - İndirilen altyazı videonun yanına ezmeden yazılıyor (`sidecar::write`) ve `MpvEngine::add_subtitle` ile oynatıcıya yükleniyor.
4. **Ekranda deneme (Windows):**
   - Etkileşimli pencere tıklamaları yapılmadığı için Madde 4 ve geçen görevdeki canlı pencere gözlemleri `docs/olcumler/rust-gpui-liste-altyazi.md` içinde dürüstçe `"denenmedi"` olarak yazıldı.

## Plandan Sapmalar ve Açık Sorular

- Ekranda canlı pencere tıklamaları yapılmadı (`"denenmedi"`).
- `extract_embedded_subtitle` şu an oynatıcı çekmecesinde ilk gömülü altyazı izini (`ordinal = 0`) çıkarıyor; çoklu gömülü altyazı izi seçimi için mpv aktif iz eşlemesi istenirse sonraki turda eklenebilir.

## Değişen Dosyalar

- `rust/crates/vidshrink-app/src/app.rs`
- `rust/crates/vidshrink-app/src/main.rs`
- `rust/crates/vidshrink-app/src/app/player_tab.rs`
- `rust/crates/vidshrink-app/src/app/settings_tab.rs`
- `rust/crates/vidshrink-app/src/storage.rs`
- `rust/crates/vidshrink-app/src/playlists_ui.rs` (yeni)
- `rust/crates/vidshrink-app/src/subtitles_ui.rs` (yeni)
- `rust/crates/vidshrink-locales/metinler/tr.json`
- `rust/crates/vidshrink-locales/metinler/en.json`
- `docs/olcumler/rust-gpui-liste-altyazi.md` (yeni)

(`Cargo.toml`, `Cargo.lock`, `app/editor_tab.rs`, `app/editor/` ve `editor.rs` değiştirilmedi.)

## Doğrulama Çıktıları

- `cargo fmt --manifest-path rust/Cargo.toml --all --check`: **0 hata (geçti)**
- `cargo clippy --locked --manifest-path rust/Cargo.toml --workspace --all-targets -- -D warnings`: **0 uyarı, 0 hata (geçti)**

### Kabul Komutu Ham Çıktısı

Komut: `cargo test --locked --manifest-path rust/Cargo.toml -p vidshrink-app`

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 7.15s
     Running unittests src\main.rs (rust\target\debug\build\vidshrink-app/0a8f472912f25616\out\vidshrink_player-0a8f472912f25616.exe)

running 104 tests
test app::recorder_tab::tests::ptt_resets_when_idle_even_without_input_hooks ... ok
test app::shrink_tab::tests::removing_first_shrink_queue_item_reprobes_new_head_and_rejects_stale_probe ... ok
test app::recorder_windows::tests::sketch_state_cycles_ink_undo_clear_and_close ... ok
test app::tests::simulated_device_loss_resets_surface_without_losing_upload_counter ... ok
test bench::tests::undelivered_percent_is_not_clamped_at_zero ... ok
test app::recorder_windows::tests::region_editor_nudge_handles_move_and_resize_within_bounds ... ok
test app::recorder_tab::tests::scheduled_recording_triggers_within_late_limit_and_disarms_once ... ok
test app::recorder_windows::tests::prompter_mirror_writes_back_to_recorder_settings ... ok
test app::recorder_windows::tests::shared_ui_scale_clamps_to_supported_range ... ok
test convert::tests::unique_convert_output_never_matches_input ... ok
test core_bridges::tests::measured_clip_is_found_after_the_timeline_changes ... ok
test core_bridges::tests::ai_fingerprint_follows_every_planning_option_but_not_the_destination ... ok
test core_bridges::tests::search_without_a_measurement_keeps_the_original_target ... ok
test core_bridges::tests::share_table_prefers_the_users_copy_then_the_exe_folder ... ok
test core_bridges::tests::recent_recordings_lists_only_prefixed_video_files ... ok
test convert::tests::restored_orphan_queue_starts_paused_with_saved_options ... ok
test core_bridges::tests::short_preview_notices_report_clamped_and_approximate ... ok
test core_bridges::tests::only_targets_without_deletion_carry_a_note ... ok
test core_bridges::tests::quality_format_and_hardware_verdict_flow ... ok
test core_bridges::tests::output_name_pattern_preview_validates_and_rejects_invalid ... ok
test core_bridges::tests::ai_plan_session_parses_diffs_accepts_reverts_and_invalidates_stale ... ok
test editor::tests::editor_export_handle_drop_cancels_flag ... ok
test gestures::tests::left_click_gesture_handles_single_double_drag_and_hold ... ok
test gestures::tests::parses_goto_timestamps_like_csharp ... ok
test gestures::tests::sleep_blocker_reference_counts_multiple_owners ... ok
test core_bridges::tests::fake_performance_probe_localizes_findings_without_running_ffmpeg ... ok
test core_bridges::tests::remux_rows_request_and_extract_paths_work ... ok
test i18n::tests::app_version_reads_real_version_not_hardcoded_v2 ... ok
test editor::tests::edl_preview_open_at_seeks_to_exact_position ... ok
test app::tests::rtl_arabic_german_and_light_dark_themes_switch_cleanly ... ok
test mpris_bridge::tests::mpris_command_channel_roundtrips_control_and_raise ... ok
test mpris_bridge::tests::should_start_mpris_respects_bench_setting_and_env ... ok
test core_bridges::tests::share_targets_and_color_match_helpers_work_offline ... ok
test instance::tests::single_instance_forwards_paths_and_handles_control_status ... ok
test i18n::tests::locales_load_tr_en_and_rtl_arabic_with_nonempty_keys ... ok
test core_bridges::tests::support_urls_and_package_roundtrip_use_core_and_update ... ok
test playlist::tests::playlist_roundtrip_uses_core_parser_and_formatter ... ok
test instance::tests::shell_shrink_request_resolves_valid_and_explains_invalid ... ok
test recorder::tests::hdr_dda_output_selects_ddagrab_and_carries_sdr_white_nits ... ok
test instance::tests::extra_window_keeps_projects_and_presets_in_the_shared_folder ... ok
test recorder::tests::real_screen_5s_capture_probe_and_cleanup ... ignored, gercek ekran kaydi (5 sn)
test instance::tests::window_session_isolates_settings_file_per_window ... ok
test recorder::tests::schedule_wall_clock_and_repeat_roundtrip ... ok
test playlist::tests::finds_sorted_previous_and_next_media_files ... ok
test recorder::tests::unusable_desktop_duplication_falls_back_before_recording ... ok
test recorder::tests::recorder_settings_migrates_legacy_csharp_fields ... ok
test recorder::tests::validation_errors_translate_by_kind_not_message ... ok
test i18n::tests::no_hardcoded_turkish_ui_strings_outside_locales ... ok
test recorder::tests::failed_delivery_at_shutdown_leaves_a_recoverable_capture ... ok
test recorder::tests::worker_shutdown_finishes_active_recording_cleanly ... ok
test recorder_helpers::tests::hotkeys_settings_roundtrip_and_conflict_detection ... ok
test recorder_helpers::tests::level_monitor_closes_sources_when_leaving_tab ... ok
test recorder::tests::worker_fake_backend_cancel_leaves_no_output ... ok
test recorder_helpers::tests::push_to_talk_press_release_and_focus_loss ... ok
test recorder_targets::tests::magnifier_placement_matches_csharp ... ok
test recorder_targets::tests::pick_window_titles_filters_like_csharp ... ok
test recorder::tests::worker_fake_backend_crashed_capture_delivers_partial ... ok
test recorder_targets::tests::region_stays_on_its_screen_with_even_sides ... ok
test shrink::tests::parse_size_mb_matches_cli_formats ... ok
test shrink::tests::preset_applies_audio_kbps_max_short_edge_and_warns_on_uncapped ... ok
test recorder_targets::tests::screens_and_windows_non_empty_on_interactive_desktop ... ok
test playlists_ui::tests::named_playlists_save_list_entries_rename_import_export_delete_and_skip_missing ... ok
test recorder::tests::shutdown_delivery_timeout_leaves_orphan_recoverable ... ok
test shrink::tests::shrink_output_path_uses_naming_pattern_and_avoids_overwrite ... ok
test recorder::tests::failed_delivery_keeps_the_capture_and_can_be_retried ... ok
test core_bridges::tests::userdata_recovery_backup_restore_and_reset_roundtrip ... ok
test shrink::tests::ui_options_map_to_plan_options_with_trim ... ok
test shrink::tests::unique_output_path_never_matches_input ... ok
test shrink::tests::trim_output_manual_respects_cancel ... ok
test shrink::tests::watched_enqueue_appends_during_run_skips_duplicates_and_completed ... ok
test recorder::tests::worker_fake_backend_start_pause_resume_finish ... ok
test shrink::tests::user_presets_save_apply_export_import_handbrake_and_preserve_on_corrupt ... ok
test storage::tests::queue_parses_m3u8_and_pls_and_serializes ... ok
test storage::tests::history_resume_bookmarks_and_clear_keep_pins ... ok
test storage::tests::portable_mode_uses_vidshrink_portable_marker_not_portable_flag ... ok
test storage::tests::turkish_search_treats_all_four_i_variants_as_equal ... ok
test storage::tests::settings_loads_language_and_theme_from_legacy_003_file_when_v2_missing ... ok
test storage::tests::settings_roundtrip_atomically ... ok
test subtitles_ui::tests::unique_subtitle_output_never_overwrites_existing ... ok
test subtitles_ui::tests::opensubtitles_without_key_and_password_masking_and_non_overwriting_download ... ok
test update_ui::tests::applied_update_notice_loads_once_and_consumes_on_shown ... ok
test convert::tests::convert_cancel_leaves_no_partial_files ... ok
test update_ui::tests::macos_lock_and_health_live_in_settings_folder_and_record_failures ... ok
test update_ui::tests::macos_relaunch_decision_opens_bundle_after_pid_exit_only_for_apply_now ... ok
test update_ui::tests::macos_startup_discard_runs_even_when_auto_update_off_but_skips_extra_window_and_env ... ok
test update_ui::tests::macos_update_decision_falls_back_to_manual_download_when_bundle_missing_or_unswappable ... ok
test update_ui::tests::manual_check_reports_current_new_version_and_cancel ... ok
test update_ui::tests::silent_auto_update_respects_setting_and_env_guard ... ok
test editor::tests::editor_export_cancel_leaves_no_partial_files ... ok
test update_ui::tests::hand_over_redirects_to_launcher_when_pending_in_installed_copy ... ok
test update_ui::tests::failed_apply_keeps_staged_package_for_retry ... ok
test update_ui::tests::uninstalled_check_does_not_report_up_to_date_or_offline ... ok
test shrink::tests::shrink_cancel_leaves_no_partial_files ... ok
test convert::tests::convert_plan_and_ffmpeg_args_match_cli_exactly ... ok
test convert::tests::real_file_converts_and_keeps_source_intact ... ok
test recorder::tests::icon_guard_restored_on_finish_cancel_crash_and_shutdown ... ok
test shrink::tests::preview_computes_live_plan_for_real_clip ... ok
test shrink::tests::queue_watch_finds_new_file_skips_own_output_and_reports_lost_folder ... ok
test subtitles_ui::tests::extract_embedded_subtitle_creates_srt_avoids_overwrite_and_cancel_leaves_no_partial ... ok
test convert::tests::convert_queue_pump_journal_and_presets_roundtrip ... ok
test recorder::tests::canceled_delivery_waits_for_the_user ... ok
test editor::tests::editor_split_delete_edl_autosave_and_export_roundtrip ... ok
test shrink::tests::measured_plan_matches_cli_exactly ... ok
test shrink::tests::shrink_real_clip_lands_under_target ... ok

test result: ok. 103 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 4.18s
```
