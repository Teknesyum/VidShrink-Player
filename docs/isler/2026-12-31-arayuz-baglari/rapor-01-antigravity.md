Durum: BİTTİ

# Arayüz Bağları Raporu (`2026-12-31-arayuz-baglari`)

Taban commit: `4a2401876`  
Çalışma klasörü: `C:\Users\Administrator\Desktop\Projeler\VidShrink\.claude\worktrees\ag-duzenleyici`  
Commit durumu: Commit atılmadı (işçi kuralı gereği).

## Özet

1. **Linux ortam tuşları (`vidshrink-mpris`):** `vidshrink-app/Cargo.toml` içine yalnızca `[target.'cfg(target_os = "linux")'.dependencies]` altında `vidshrink-mpris`, `async-trait` ve `tokio` eklendi. `mpris_bridge.rs` modülünde ayrı iş parçacığında tek iş parçacıklı Tokio çalışma zamanı açan, `vidshrink_mpris::server::Player` üzerinden `execute`'u mevcut `vidshrink-instance` denetim yoluna (`AppControlHost`) ve `raise`'i arayüz iş parçacığında `window.activate_window()` çağrısına ileten, ikinci pencerede `secondary = true` geçiren ve çıkışta süreli `shutdown()` çağıran köprü yazıldı. `media_controls` ayarı açılıp kapatıldığında köprü de eşgüdümlü başlatılıp kapatılıyor.
2. **macOS kendini güncelleme (`vidshrink-update` `bundle.rs` ve `mac.rs`):** `update_ui.rs` içinde platformdan bağımsız saf karar işlevleri (`decide_mac_startup_discard`, `decide_mac_update`, `decide_mac_manual_stage`, `mac_lock_and_health_paths`) ve `#[cfg(target_os = "macos")]` altında başlangıçta (`auto_update` kapalı olsa bile) `bundle.discard()`, arka planda ayar klasöründeki `UpdateLock` ile `mac::prepare(...)`, çıkışta `mac::commit(...)` akışı bağlandı. `Bundle::running()` boşsa veya `!bundle.can_swap()` ise `UpdatePhase::ManualDownload` durumuna düşülerek kullanıcı bilgilendiriliyor ve düğme `RELEASES_PAGE_URL` indirme sayfasını açıyor. Ek pencerede (`is_extra_window`) veya `VIDSHRINK_UPDATE_DISABLED=1` iken hiçbir güncelleme/temizlik işlemi yapılmıyor; tüm kilit/uygulama hataları `UpdateHealth`'e yazılıyor.
3. **Küçült kuyruğu ilk öğe silme (`shrink_tab.rs`):** `remove_shrink_queue_entry` ve `should_apply_probe_result` yardımcıları eklendi. İlk öğe (`idx == 0`) silinip kuyrukta başka öğe kaldığında eski ölçüm/önizleme/AI planı temizlenip yeni ilk öğe için `probe_shrink_preview` yeniden başlatılıyor; ayrıca silinen eski öğenin arka planda devam eden `ProbeCache::load` görevi sonradan dönse bile kuyruk başıyla uyuşmadığı için uygulanmıyor.
4. **Ölçüm kaydı:** `docs/olcumler/rust-gpui-arayuz-baglari.md` yazıldı.

## Madde Tablosu

| Madde | Rust Dosya:Satır | Sınayan Test | Ekranda Görülen | Denenmeyen |
| --- | --- | --- | --- | --- |
| 1. Linux MPRIS köprüsü | `rust/crates/vidshrink-app/Cargo.toml:29-33`, `rust/crates/vidshrink-app/src/mpris_bridge.rs:1-193`, `rust/crates/vidshrink-app/src/app.rs:514-521,750-776,1586-1588`, `rust/crates/vidshrink-app/src/app/settings_tab.rs:22-41` | `mpris_bridge::tests::should_start_mpris_respects_bench_setting_and_env`, `mpris_bridge::tests::mpris_command_channel_roundtrips_control_and_raise` | denenmedi | Linux üzerinde canlı D-Bus oturum testi ve ortam tuşlarıyla oynatma/öne getirme |
| 2. macOS kendini güncelleme | `rust/crates/vidshrink-app/src/update_ui.rs:19-67,154-275,380-520,620-765`, `rust/crates/vidshrink-app/src/app.rs:503-513,1590`, `rust/crates/vidshrink-app/src/app/settings_tab.rs:155-184,598-668`, `rust/crates/vidshrink-locales/metinler/tr.json:564-565`, `en.json:564-565` | `update_ui::tests::macos_startup_discard_runs_even_when_auto_update_off_but_skips_extra_window_and_env`, `update_ui::tests::macos_update_decision_falls_back_to_manual_download_when_bundle_missing_or_unswappable`, `update_ui::tests::macos_lock_and_health_live_in_settings_folder_and_record_failures` | denenmedi | macOS `.app` paketi içinde canlı `bundle.discard()`, `mac::prepare()`, `mac::commit()` ve `AppTranslocation` testi |
| 3. Küçült kuyruğu ilk öğe silme | `rust/crates/vidshrink-app/src/app/shrink_tab.rs:3-35,96-146,1542-1544` | `app::shrink_tab::tests::removing_first_shrink_queue_item_reprobes_new_head_and_rejects_stale_probe` | denenmedi | Canlı pencerede iki klip ekleyip ilk öğeyi `×` ile silme gözlemi |
| 4. Ölçüm dosyası | `docs/olcumler/rust-gpui-arayuz-baglari.md` | — | Dosya yazıldı | — |

## Değişen Dosyalar

- `rust/Cargo.lock`
- `rust/crates/vidshrink-app/Cargo.toml`
- `rust/crates/vidshrink-app/src/main.rs`
- `rust/crates/vidshrink-app/src/mpris_bridge.rs` (yeni)
- `rust/crates/vidshrink-app/src/app.rs`
- `rust/crates/vidshrink-app/src/app/settings_tab.rs`
- `rust/crates/vidshrink-app/src/app/shrink_tab.rs`
- `rust/crates/vidshrink-app/src/update_ui.rs`
- `rust/crates/vidshrink-locales/metinler/tr.json`
- `rust/crates/vidshrink-locales/metinler/en.json`
- `docs/olcumler/rust-gpui-arayuz-baglari.md` (yeni)

## Doğrulama Çıktıları

### Biçim ve Clippy

- `cargo fmt --manifest-path rust/Cargo.toml --all --check`: **0 hata (geçti)**
- `cargo clippy --locked --manifest-path rust/Cargo.toml --workspace --all-targets -- -D warnings`: **0 uyarı, 0 hata (geçti)**

### Kabul Komutu Ham Çıktısı

Komut: `cargo test --locked --manifest-path rust/Cargo.toml -p vidshrink-app -p vidshrink-ui`

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 11.02s
     Running unittests src\main.rs (rust\target\debug\build\vidshrink-app/901a3b9fb8be16d6\out\vidshrink_player-901a3b9fb8be16d6.exe)

running 91 tests
test app::recorder_tab::tests::ptt_resets_when_idle_even_without_input_hooks ... ok
test app::recorder_windows::tests::region_editor_nudge_handles_move_and_resize_within_bounds ... ok
test app::shrink_tab::tests::removing_first_shrink_queue_item_reprobes_new_head_and_rejects_stale_probe ... ok
test bench::tests::undelivered_percent_is_not_clamped_at_zero ... ok
test app::recorder_tab::tests::scheduled_recording_triggers_within_late_limit_and_disarms_once ... ok
test convert::tests::unique_convert_output_never_matches_input ... ok
test app::recorder_windows::tests::shared_ui_scale_clamps_to_supported_range ... ok
test app::recorder_windows::tests::sketch_state_cycles_ink_undo_clear_and_close ... ok
test app::recorder_windows::tests::prompter_mirror_writes_back_to_recorder_settings ... ok
test app::tests::simulated_device_loss_resets_surface_without_losing_upload_counter ... ok
test core_bridges::tests::ai_fingerprint_follows_every_planning_option_but_not_the_destination ... ok
test core_bridges::tests::measured_clip_is_found_after_the_timeline_changes ... ok
test core_bridges::tests::search_without_a_measurement_keeps_the_original_target ... ok
test core_bridges::tests::share_table_prefers_the_users_copy_then_the_exe_folder ... ok
test editor::tests::editor_export_handle_drop_cancels_flag ... ok
test convert::tests::restored_orphan_queue_starts_paused_with_saved_options ... ok
test editor::tests::edl_preview_open_at_seeks_to_exact_position ... ok
test gestures::tests::left_click_gesture_handles_single_double_drag_and_hold ... ok
test gestures::tests::parses_goto_timestamps_like_csharp ... ok
test gestures::tests::sleep_blocker_reference_counts_multiple_owners ... ok
test i18n::tests::app_version_reads_real_version_not_hardcoded_v2 ... ok
test core_bridges::tests::support_urls_and_package_roundtrip_use_core_and_update ... ok
test core_bridges::tests::short_preview_notices_report_clamped_and_approximate ... ok
test core_bridges::tests::only_targets_without_deletion_carry_a_note ... ok
test core_bridges::tests::remux_rows_request_and_extract_paths_work ... ok
test core_bridges::tests::quality_format_and_hardware_verdict_flow ... ok
test core_bridges::tests::ai_plan_session_parses_diffs_accepts_reverts_and_invalidates_stale ... ok
test core_bridges::tests::share_targets_and_color_match_helpers_work_offline ... ok
test mpris_bridge::tests::mpris_command_channel_roundtrips_control_and_raise ... ok
test core_bridges::tests::fake_performance_probe_localizes_findings_without_running_ffmpeg ... ok
test mpris_bridge::tests::should_start_mpris_respects_bench_setting_and_env ... ok
test instance::tests::shell_shrink_request_resolves_valid_and_explains_invalid ... ok
test playlist::tests::playlist_roundtrip_uses_core_parser_and_formatter ... ok
test instance::tests::extra_window_keeps_projects_and_presets_in_the_shared_folder ... ok
test recorder::tests::hdr_dda_output_selects_ddagrab_and_carries_sdr_white_nits ... ok
test instance::tests::window_session_isolates_settings_file_per_window ... ok
test recorder::tests::real_screen_5s_capture_probe_and_cleanup ... ignored, gercek ekran kaydi (5 sn)
test playlist::tests::finds_sorted_previous_and_next_media_files ... ok
test recorder::tests::schedule_wall_clock_and_repeat_roundtrip ... ok
test recorder::tests::recorder_settings_migrates_legacy_csharp_fields ... ok
test recorder::tests::unusable_desktop_duplication_falls_back_before_recording ... ok
test recorder::tests::validation_errors_translate_by_kind_not_message ... ok
test app::tests::rtl_arabic_german_and_light_dark_themes_switch_cleanly ... ok
test instance::tests::single_instance_forwards_paths_and_handles_control_status ... ok
test i18n::tests::no_hardcoded_turkish_ui_strings_outside_locales ... ok
test i18n::tests::locales_load_tr_en_and_rtl_arabic_with_nonempty_keys ... ok
test recorder_helpers::tests::hotkeys_settings_roundtrip_and_conflict_detection ... ok
test recorder::tests::failed_delivery_at_shutdown_leaves_a_recoverable_capture ... ok
test recorder_helpers::tests::level_monitor_closes_sources_when_leaving_tab ... ok
test recorder_helpers::tests::push_to_talk_press_release_and_focus_loss ... ok
test recorder_targets::tests::magnifier_placement_matches_csharp ... ok
test recorder_targets::tests::pick_window_titles_filters_like_csharp ... ok
test recorder_targets::tests::region_stays_on_its_screen_with_even_sides ... ok
test recorder_targets::tests::screens_and_windows_non_empty_on_interactive_desktop ... ok
test shrink::tests::parse_size_mb_matches_cli_formats ... ok
test recorder::tests::worker_fake_backend_cancel_leaves_no_output ... ok
test recorder::tests::worker_shutdown_finishes_active_recording_cleanly ... ok
test recorder::tests::failed_delivery_keeps_the_capture_and_can_be_retried ... ok
test recorder::tests::worker_fake_backend_start_pause_resume_finish ... ok
test shrink::tests::ui_options_map_to_plan_options_with_trim ... ok
test shrink::tests::unique_output_path_never_matches_input ... ok
test storage::tests::history_resume_bookmarks_and_clear_keep_pins ... ok
test storage::tests::portable_mode_uses_vidshrink_portable_marker_not_portable_flag ... ok
test storage::tests::queue_parses_m3u8_and_pls_and_serializes ... ok
test storage::tests::settings_loads_language_and_theme_from_legacy_003_file_when_v2_missing ... ok
test storage::tests::settings_roundtrip_atomically ... ok
test storage::tests::turkish_search_treats_all_four_i_variants_as_equal ... ok
test update_ui::tests::applied_update_notice_loads_once_and_consumes_on_shown ... ok
test shrink::tests::trim_output_manual_respects_cancel ... ok
test update_ui::tests::hand_over_redirects_to_launcher_when_pending_in_installed_copy ... ok
test recorder::tests::worker_fake_backend_crashed_capture_delivers_partial ... ok
test update_ui::tests::macos_lock_and_health_live_in_settings_folder_and_record_failures ... ok
test update_ui::tests::failed_apply_keeps_staged_package_for_retry ... ok
test update_ui::tests::macos_startup_discard_runs_even_when_auto_update_off_but_skips_extra_window_and_env ... ok
test update_ui::tests::macos_update_decision_falls_back_to_manual_download_when_bundle_missing_or_unswappable ... ok
test update_ui::tests::manual_check_reports_current_new_version_and_cancel ... ok
test update_ui::tests::silent_auto_update_respects_setting_and_env_guard ... ok
test update_ui::tests::uninstalled_check_does_not_report_up_to_date_or_offline ... ok
test recorder::tests::shutdown_delivery_timeout_leaves_orphan_recoverable ... ok
test shrink::tests::shrink_cancel_leaves_no_partial_files ... ok
test recorder::tests::icon_guard_restored_on_finish_cancel_crash_and_shutdown ... ok
test convert::tests::convert_plan_and_ffmpeg_args_match_cli_exactly ... ok
test shrink::tests::preview_computes_live_plan_for_real_clip ... ok
test convert::tests::convert_cancel_leaves_no_partial_files ... ok
test convert::tests::real_file_converts_and_keeps_source_intact ... ok
test editor::tests::editor_export_cancel_leaves_no_partial_files ... ok
test convert::tests::convert_queue_pump_journal_and_presets_roundtrip ... ok
test recorder::tests::canceled_delivery_waits_for_the_user ... ok
test editor::tests::editor_split_delete_edl_autosave_and_export_roundtrip ... ok
test shrink::tests::measured_plan_matches_cli_exactly ... ok
test shrink::tests::shrink_real_clip_lands_under_target ... ok

test result: ok. 90 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 3.94s

     Running unittests src\lib.rs (rust\target\debug\build\vidshrink-ui/669dd26bb58f1f04\out\vidshrink_ui-669dd26bb58f1f04.exe)

running 9 tests
test shell::tests::chrome_hides_only_while_playing_in_player_tab ... ok
test tests::palettes_contain_all_37_and_pick_matches_csharp_rule ... ok
test yay::tests::reduced_motion_snaps ... ok
test yay::tests::control_spring_does_not_overshoot ... ok
test yay::tests::reverse_mid_flight_keeps_velocity ... ok
test yay::tests::frame_rate_independent ... ok
test drawer::tests::opens_and_closes_with_normalized_spring ... ok
test shell::tests::chrome_disables_interaction_when_hiding_starts ... ok
test drawer::tests::reduced_motion_snaps_immediately ... ok

test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\paletler.rs (rust\target\debug\build\vidshrink-ui/442cda43d18a484d\out\paletler-442cda43d18a484d.exe)

running 3 tests
test secim_degisir_ve_taninmayan_ad_varsayilana_duser ... ok
test yazi_renkleri_her_palette_okunur ... ok
test her_kaynak_klasoru_bir_palettir ... ok

test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```
