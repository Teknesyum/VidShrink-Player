Durum: BİTTİ

## Denetim Tablosu (1–10 Maddeler)

| # | Madde | C# Referansı | Rust Dosya:Satır | Sınayan Test | Denenmeyen |
|---|---|---|---|---|---|
| 1 | Uygulama sesi (`app_audio::compose`, işçide listeleme, hatırlanan uygulama) | `src/VidShrink.App/Recorder/RecorderView.Devices.cs` | `rust/crates/vidshrink-app/src/recorder.rs:1010-1055`, `recorder.rs:510-522`, `app/recorder_tab.rs:1555-1595` | `vidshrink-recorder` `app_audio` testleri + `recorder_settings_migrates_legacy_csharp_fields` | Gerçek çalışan uygulamadan canlı WASAPI uygulama sesi yakalama (elle arayüzde denenmedi) |
| 2 | Ses seviyesi (`level::LevelSource`, yalnız Kaydedici sekmesinde, sekmeden çıkınca bırakma) | `src/VidShrink.App/Recorder/RecorderView.AudioLevel.cs` | `rust/crates/vidshrink-app/src/recorder_helpers.rs:265-395`, `recorder.rs:1245-1260`, `app/recorder_tab.rs:335-380` | `recorder_helpers::tests::level_monitor_closes_sources_when_leaving_tab` | Gerçek mikrofon/loopback canlı seviye çubuğu görsel gözlemi |
| 3 | Genel kısayollar (`GlobalHotkeys`, Ayarlar'da değiştirme, çakışma/kaydolamayan, gerçek basılı tutma Bas-Konuş + odak kaybı) | `src/VidShrink.App/Recorder/RecorderHotkeys.cs`, `RecorderView.Hotkeys.cs` | `rust/crates/vidshrink-app/src/recorder_helpers.rs:11-263`, `app/settings_tab.rs:670-765`, `app.rs:780-816`, `app.rs:1460-1467`, `app/recorder_tab.rs:382-442`, `app/recorder_tab.rs:695-745` | `recorder_helpers::tests::push_to_talk_press_release_and_focus_loss`, `recorder_helpers::tests::hotkeys_settings_roundtrip_and_conflict_detection` | Gerçek Windows genel kısayol kancası (testte bilinçli olarak açılmadı) |
| 4 | Tıklama, imleç vurgusu, tuş başlığı (`InputHooks`, tıklamayı geçiren pencere, uyarı metni, yalnız kayıt sürerken) | `src/VidShrink.App/Recorder/RecorderOverlay.axaml.cs`, `RecorderSettings.cs:96-116` | `rust/crates/vidshrink-app/src/recorder_helpers.rs:397-498`, `app/recorder_windows.rs:435-530`, `app/recorder_tab.rs:300-325`, `app/recorder_tab.rs:1485-1535` | Derleme + clippy + `no_hardcoded_turkish_ui_strings_outside_locales` | Gerçek Windows düşük seviye girdi kancası (testte bilinçli olarak açılmadı) |
| 5 | Yakalamadan gizleme (`desktop::exclude_from_capture`, destek yoksa uyarı, tıklama/tuş penceresine uygulanmaz) | `src/VidShrink.App/Recorder/CaptureAffinity.cs`, `RecorderPrompter.axaml.cs:54-57` | `rust/crates/vidshrink-app/src/recorder_helpers.rs:500-530`, `app/recorder_windows.rs:85-92`, `app/recorder_windows.rs:290-296` | Derleme + clippy | Canlı ekran kaydında `SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE)` görsel doğrulaması |
| 6 | Masaüstü simgeleri (`DesktopIconGuard` oturumla yaşar, açılışta `recover_icons`) | `src/VidShrink.App/Recorder/DesktopIcons.cs` | `rust/crates/vidshrink-app/src/recorder.rs:669-684`, `recorder.rs:1085-1155`, `app.rs:402-406` | `recorder::tests::icon_guard_restored_on_finish_cancel_crash_and_shutdown` | Gerçek Windows masaüstü simgelerini gizleme (testte bilinçli olarak açılmadı) |
| 7 | Çalma listesi (`vidshrink_core::playlist`, ikinci çözücü kaldırıldı) | `src/VidShrink.Core/Playlist.cs` | `rust/crates/vidshrink-app/src/playlist.rs:58-98`, `storage.rs:530-548`, `app/player_tab.rs:495-525` | `playlist::tests::playlist_roundtrip_uses_core_parser_and_formatter`, `storage::tests::queue_parses_m3u8_and_pls_and_serializes` | WPL/ASX dosyalarının canlı dosya seçiciden açılması |
| 8 | Kaydedicideki küçük eksikler (aygıt/kamera yoklama işçiyi bekletmez, iptal edilebilir ekran görüntüsü, çıktı adı geri sayım bitince, aynı `poll` hatası tekrar yazılmaz, sonuç kartında çizimde `fs::metadata` yok, kapanış teslim zaman aşımı) | `src/VidShrink.App/Recorder/RecorderView*.cs` | `rust/crates/vidshrink-app/src/recorder.rs:1010-1080`, `recorder.rs:1185-1230`, `recorder.rs:1280-1375`, `app/recorder_tab.rs:265-285`, `app/recorder_tab.rs:510-535`, `app/recorder_tab.rs:1695-1705` | `recorder::tests::shutdown_delivery_timeout_leaves_orphan_recoverable`, `recorder::tests::failed_delivery_at_shutdown_leaves_a_recoverable_capture` | Gerçek yavaş disk üzerinde canlı kapanış |
| 9 | Mini şerit (küçük, taşınabilir, üstte duran, süre/duraklat/bitir/bas-konuş, kayda girmez) | `src/VidShrink.App/Recorder/RecorderMini.axaml`, `RecorderView.Mini.cs` | `rust/crates/vidshrink-app/src/app/recorder_windows.rs:12-232`, `app/recorder_tab.rs:460-505` | Derleme + clippy + `no_hardcoded_turkish_ui_strings_outside_locales` | Çoklu monitörde sürükleme ve görsel yerleşim |
| 10 | Prompter (metin, hız, yazı boyu, okuma çizgisi, kayda girmeme) | `src/VidShrink.App/Recorder/RecorderPrompter.axaml.cs`, `RecorderView.Prompter.cs` | `rust/crates/vidshrink-app/src/app/recorder_windows.rs:234-433`, `app.rs:1330-1345` | Derleme + clippy + `no_hardcoded_turkish_ui_strings_outside_locales` | Canlı okuma akışı görsel doğrulaması |

## Öz-Denetim Bulguları ve Düzeltmeleri

Teslim öncesi tüm diff baştan okunup veri kaybı, arayüzü bekletme ve açık kalan kaynak açısından incelendi; iki gerçek bulgu yakalanıp düzeltildi:

1. **Veri kaybı (Prompter kapanışında son düzenleme):** Prompter penceresinde yapılan metin/hız/boyut değişiklikleri `watch_recorder` 150 ms döngüsünde `recorder-settings.json`a yazılıyordu; kullanıcı değişiklik yapıp 150 ms dolmadan ana pencereyi kapatırsa son düzenleme kaybolabilirdi. `Drop for VidShrinkApp` içine bekleyen `prompter.dirty` kontrolü ve `persist_recorder_settings()` eklendi (`app.rs`).
2. **Aygıt listesi geç yüklenince ses seviyesi açılmama:** Açılışta aygıt listesi henüz arka planda yüklenirken `sync_recorder_level_monitor` boş liste ile çalışıp `recorder_level_key`'i önbelleğe alıyordu; aygıtlar geldikten sonra anahtar değişmediği için seviye ölçer otomatik başlamayabilirdi. `recorder_level_key` içine `snap.devices.audio.len()` eklendi (`app/recorder_tab.rs`).

## Doğrulama Çıktıları

### Biçim ve Clippy

- `cargo fmt --manifest-path rust/Cargo.toml --all --check`: **GEÇTİ (çıkış kodu 0)**
- `cargo clippy --locked --manifest-path rust/Cargo.toml --workspace --all-targets -- -D warnings`: **GEÇTİ (çıkış kodu 0, 0 uyarı)**

### Kabul Komutu Ham Çıktısı

Komut: `cargo test --locked --manifest-path rust/Cargo.toml -p vidshrink-app -p vidshrink-ui -p vidshrink-mpv -p vidshrink-locales -p vidshrink-cli`

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 3.82s
     Running unittests src\main.rs (rust\target\debug\build\vidshrink-app/b83704c81f72dcae\out\vidshrink_player-b83704c81f72dcae.exe)

running 57 tests
test app::tests::simulated_device_loss_resets_surface_without_losing_upload_counter ... ok
test bench::tests::undelivered_percent_is_not_clamped_at_zero ... ok
test i18n::tests::app_version_reads_real_version_not_hardcoded_v2 ... ok
test gestures::tests::parses_goto_timestamps_like_csharp ... ok
test gestures::tests::left_click_gesture_handles_single_double_drag_and_hold ... ok
test editor::tests::editor_export_handle_drop_cancels_flag ... ok
test convert::tests::unique_convert_output_never_matches_input ... ok
test gestures::tests::sleep_blocker_reference_counts_multiple_owners ... ok
test playlist::tests::playlist_roundtrip_uses_core_parser_and_formatter ... ok
test editor::tests::edl_preview_open_at_seeks_to_exact_position ... ok
test instance::tests::extra_window_keeps_projects_and_presets_in_the_shared_folder ... ok
test convert::tests::restored_orphan_queue_starts_paused_with_saved_options ... ok
test recorder::tests::real_screen_5s_capture_probe_and_cleanup ... ignored, gercek ekran kaydi (5 sn)
test instance::tests::window_session_isolates_settings_file_per_window ... ok
test playlist::tests::finds_sorted_previous_and_next_media_files ... ok
test recorder::tests::recorder_settings_migrates_legacy_csharp_fields ... ok
test i18n::tests::no_hardcoded_turkish_ui_strings_outside_locales ... ok
test instance::tests::single_instance_forwards_paths_and_handles_control_status ... ok
test i18n::tests::locales_load_tr_en_and_rtl_arabic_with_nonempty_keys ... ok
test recorder_helpers::tests::hotkeys_settings_roundtrip_and_conflict_detection ... ok
test recorder_helpers::tests::level_monitor_closes_sources_when_leaving_tab ... ok
test recorder_helpers::tests::push_to_talk_press_release_and_focus_loss ... ok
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
test recorder::tests::worker_fake_backend_crashed_capture_delivers_partial ... ok
test shrink::tests::unique_output_path_never_matches_input ... ok
test storage::tests::queue_parses_m3u8_and_pls_and_serializes ... ok
test storage::tests::history_resume_bookmarks_and_clear_keep_pins ... ok
test storage::tests::settings_loads_language_and_theme_from_legacy_003_file_when_v2_missing ... ok
test storage::tests::turkish_search_treats_all_four_i_variants_as_equal ... ok
test storage::tests::settings_roundtrip_atomically ... ok
test recorder::tests::worker_fake_backend_start_pause_resume_finish ... ok
test update_ui::tests::silent_auto_update_respects_setting_and_env_guard ... ok
test update_ui::tests::hand_over_redirects_to_launcher_when_pending_in_installed_copy ... ok
test update_ui::tests::failed_apply_keeps_staged_package_for_retry ... ok
test update_ui::tests::uninstalled_check_does_not_report_up_to_date_or_offline ... ok
test recorder::tests::shutdown_delivery_timeout_leaves_orphan_recoverable ... ok
test shrink::tests::shrink_cancel_leaves_no_partial_files ... ok
test recorder::tests::icon_guard_restored_on_finish_cancel_crash_and_shutdown ... ok
test editor::tests::editor_export_cancel_leaves_no_partial_files ... ok
test convert::tests::convert_plan_and_ffmpeg_args_match_cli_exactly ... ok
test shrink::tests::preview_computes_live_plan_for_real_clip ... ok
test convert::tests::real_file_converts_and_keeps_source_intact ... ok
test convert::tests::convert_cancel_leaves_no_partial_files ... ok
test recorder::tests::canceled_delivery_waits_for_the_user ... ok
test convert::tests::convert_queue_pump_journal_and_presets_roundtrip ... ok
test editor::tests::editor_split_delete_edl_autosave_and_export_roundtrip ... ok
test shrink::tests::measured_plan_matches_cli_exactly ... ok
test shrink::tests::shrink_real_clip_lands_under_target ... ok

test result: ok. 56 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 3.60s

vidshrink-cli: donustur (7 ok, 4 ignored), izle (2 ok, 1 ignored), kaynak (1 ok), komut (6 ok, 2 ignored), kurgu_ortami (0 ok, 2 ignored), teslim (5 ok, 4 ignored) — 0 failed.
vidshrink-locales: kataloglar (4 ok, 0 failed).
vidshrink-mpv: 8 ok, 0 failed.
vidshrink-ui: 9 ok + paletler 3 ok, 0 failed.
```

## Plandan Sapmalar ve Açık Sorular

- **Plandan sapma:** Yok. 1–10 arasındaki tüm maddeler tamamlandı, yalnız `Yazılacak` alanına ve bu rapora yazıldı, `vidshrink-recorder` sandığına dokunulmadı, commit atılmadı.
- **Bağımlılık notu:** `vidshrink-app/Cargo.toml` içine `raw-window-handle = "0.6"` eklendi (zaten `gpui` tarafından kullanılan ve `Cargo.lock`'ta kilitli 0.6.2 sürümü) — `desktop::exclude_from_capture(hwnd)` ve tıklamayı geçiren/üstte duran pencere bayrakları için GPUI penceresinin gerçek `HWND`'sini almak amacıyla.
- **Açık soru:** Yok.
