Durum: BİTTİ

## Yapılanlar

1. **Otomatik güncelleme koruması ve Ayarlar düğmesi (`update_ui.rs`, `storage.rs`, `app.rs`, `app/settings_tab.rs`):**
   - `AppSettings` içine `auto_update: bool` eklendi (varsayılan `vidshrink_core::update::Settings::defaults(HostPlatform::current()).auto_update`, 0.0.3 `settings.json` göçünde `Settings::read(...)` ile okunuyor).
   - `UpdateController::start_silent_auto_update(&self, auto_update: bool) -> bool` artık hem `auto_update == false`, hem `VIDSHRINK_UPDATE_DISABLED=1`, hem de kurulu `settings.json` içindeki `autoUpdate: false` durumunda başlamıyor.
   - Ayarlar sekmesine `set-auto-update` aç/kapat düğmesi eklendi; değişim hem `settings-v2.json`a hem kuruluysa `settings.json` (`autoUpdate`) dosyasına yazılıyor.
   - `update_ui::tests::silent_auto_update_respects_setting_and_env_guard` testi eklendi.

2. **Gömülü metin tarama testi ve Türkçe harf taşımayan metinler (`i18n.rs`, `app.rs`, `shrink.rs`, `convert.rs`, `editor.rs`, `app/*.rs`):**
   - `i18n::tests::no_hardcoded_turkish_ui_strings_outside_locales` artık ilk `#[cfg(test)]` satırında dosyayı kesmek yerine yalnızca `#[cfg(test)]` kapsamının süslü parantez bloğunu atlıyor.
   - `app.rs` ve `shrink.rs` içinde atlanmış olan tüm gömülü Türkçe metinler ile Türkçe harf taşımayan gömülü arayüz metinleri (`"Tam"`, `"Ses Yok"`, `"Kapat"`, `"Hedef: Doldur"`, `"Hedef: Tavan"`, `"Otomatik kaydedildi."`, `"Kopyala"`, `"Otomatik"`, `"Otomatik Kopya"`, `"Var"`, `"Yok"`, `"Sistem Dili"`, `"Koyu Temalar"`, `"Denetle"`, `"libmpv Durumu"`, `"Kontrol ediliyor..."`, `"Dosya inceleniyor..."`, `"Hafif"`, `"Dengeli"`, `"Agresif"`, `"Bekliyor"`, `"Hata"`, `"Ses"`) anahtarlara bağlandı.

3. **Yerel kataloglar ve `i18n_fallback.rs` temizliği (`vidshrink-locales/metinler/{tr,en}.json`, `docs/olcumler/rust-gpui-eksik-dil-anahtarlari.md`):**
   - Yeni anahtarların tamamı hem `tr.json` hem `en.json` içine birebir aynı anahtar adlarıyla eklendi (toplam 497 `rust.ui.*` anahtarı); `docs/olcumler/rust-gpui-eksik-dil-anahtarlari.md` güncellendi.
   - `rust/crates/vidshrink-app/src/i18n_fallback.rs` silindi, `i18n.rs` ve `main.rs` doğrudan `vidshrink-locales` üzerinden çalışıyor.

4. **Dönüştürme kuyruğu ayarları `JournalJob.options` içinde (`convert.rs`):**
   - Ortak `convert-queue-options.json` yan dosyası tamamen kaldırıldı.
   - `sync_journal` her aktif işin `ConvertUiOptions` bilgisini `JournalJob.options` (`Option<vidshrink_core::json::Json>`) içine yazıyor; `restore_orphans` bu alandan okuyor (alan yoksa `needs_options = true` ile duraklatılmış olarak geri yüklüyor).
   - `convert::tests::restored_orphan_queue_starts_paused_with_saved_options` yeni yapıya göre güncellendi.

5. **Disk ölçümü, duraklat/sürdür ve başlangıç temizliği (`shrink.rs`, `app/shrink_tab.rs`, `main.rs`):**
   - `shrink.rs` içindeki yerel `GetDiskFreeSpaceExW` / `available_space_mb` ve `SPACE_MULTIPLIER` / `SPACE_BUFFER_MB` sabitleri kaldırıldı; yerine `vidshrink_ffmpeg::disk::{free_bytes, has_enough_space, required_bytes}` kullanıldı.
   - `ShrinkBatchHandle` üzerine `pause()`, `resume()`, `is_paused()` eklendi (`Cancel::pause/resume`); `shrink_tab.rs` içine çalışan iş varken görünen `btn-shrink-pause` ("Duraklat" / "Sürdür") düğmesi bağlandı.
   - `main.rs` açılışında (bench değilken) `vidshrink_ffmpeg::leftovers::cleanup()` çağrılıyor.

6. **Tek örnek, yeni pencere, dış komut kanalı, pencere başına ayar ve `media_address` (`instance.rs`, `main.rs`, `app.rs`, `storage.rs`, `app/player_tab.rs`, `app/settings_tab.rs`):**
   - `vidshrink-app/Cargo.toml` ve `rust/Cargo.lock` içine `vidshrink-instance` eklendi.
   - `instance.rs` ile `SingleInstance` (tek örnek ve ikinci örneğin argümanları yönlendirmesi), `--yeni-pencere` / `--new-window` için `WindowSession::enter` + `WindowSession::settings_file()` ile pencere başına ayrık ayar dosyası ve `ControlDispatcher` / `ControlHost` dış komut kanalı bağlandı.
   - Ayarlar sekmesine `set-new-window` ("Yeni Pencere") düğmesi eklendi.
   - `player_tab.rs` içindeki akış adresi denetimi ve adı `vidshrink_core::media_address::{is_address, name, without_query}` ile değiştirildi.
   - `instance::tests::window_session_isolates_settings_file_per_window` ve `instance::tests::single_instance_forwards_paths_and_handles_control_status` testleri eklendi.

## Doğrulama Çıktıları

### Biçim ve Clippy

- `cargo fmt --manifest-path rust/Cargo.toml --all --check`: **GEÇTİ (çıkış kodu 0)**
- `cargo clippy --locked --manifest-path rust/Cargo.toml --workspace --all-targets -- -D warnings`: **GEÇTİ (çıkış kodu 0, 0 uyarı)**

### Kabul Komutu Ham Çıktısı

Komut: `cargo test --locked --manifest-path rust/Cargo.toml -p vidshrink-app -p vidshrink-ui -p vidshrink-mpv -p vidshrink-locales -p vidshrink-cli`

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.33s
     Running unittests src\main.rs (rust\target\debug\build\vidshrink-app/574aa08ed3ab560b\out\vidshrink_player-574aa08ed3ab560b.exe)

running 38 tests
test app::tests::simulated_device_loss_resets_surface_without_losing_upload_counter ... ok
test bench::tests::undelivered_percent_is_not_clamped_at_zero ... ok
test editor::tests::editor_export_handle_drop_cancels_flag ... ok
test convert::tests::unique_convert_output_never_matches_input ... ok
test gestures::tests::left_click_gesture_handles_single_double_drag_and_hold ... ok
test gestures::tests::parses_goto_timestamps_like_csharp ... ok
test gestures::tests::sleep_blocker_reference_counts_multiple_owners ... ok
test i18n::tests::app_version_reads_real_version_not_hardcoded_v2 ... ok
test shrink::tests::parse_size_mb_matches_cli_formats ... ok
test editor::tests::edl_preview_open_at_seeks_to_exact_position ... ok
test convert::tests::restored_orphan_queue_starts_paused_with_saved_options ... ok
test playlist::tests::finds_sorted_previous_and_next_media_files ... ok
test instance::tests::window_session_isolates_settings_file_per_window ... ok
test shrink::tests::ui_options_map_to_plan_options_with_trim ... ok
test shrink::tests::unique_output_path_never_matches_input ... ok
test storage::tests::queue_parses_m3u8_and_pls_and_serializes ... ok
test storage::tests::settings_loads_language_and_theme_from_legacy_003_file_when_v2_missing ... ok
test storage::tests::history_resume_bookmarks_and_clear_keep_pins ... ok
test storage::tests::turkish_search_treats_all_four_i_variants_as_equal ... ok
test storage::tests::settings_roundtrip_atomically ... ok
test shrink::tests::trim_output_manual_respects_cancel ... ok
test update_ui::tests::silent_auto_update_respects_setting_and_env_guard ... ok
test i18n::tests::no_hardcoded_turkish_ui_strings_outside_locales ... ok
test instance::tests::single_instance_forwards_paths_and_handles_control_status ... ok
test i18n::tests::locales_load_tr_en_and_rtl_arabic_with_nonempty_keys ... ok
test update_ui::tests::hand_over_redirects_to_launcher_when_pending_in_installed_copy ... ok
test update_ui::tests::failed_apply_keeps_staged_package_for_retry ... ok
test update_ui::tests::uninstalled_check_does_not_report_up_to_date_or_offline ... ok
test shrink::tests::shrink_cancel_leaves_no_partial_files ... ok
test convert::tests::convert_plan_and_ffmpeg_args_match_cli_exactly ... ok
test shrink::tests::preview_computes_live_plan_for_real_clip ... ok
test convert::tests::real_file_converts_and_keeps_source_intact ... ok
test convert::tests::convert_cancel_leaves_no_partial_files ... ok
test editor::tests::editor_export_cancel_leaves_no_partial_files ... ok
test convert::tests::convert_queue_pump_journal_and_presets_roundtrip ... ok
test editor::tests::editor_split_delete_edl_autosave_and_export_roundtrip ... ok
test shrink::tests::measured_plan_matches_cli_exactly ... ok
test shrink::tests::shrink_real_clip_lands_under_target ... ok

test result: ok. 38 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 3.53s

     Running unittests src\lib.rs (rust\target\debug\build\vidshrink-cli/9b4be5ec9b76d466\out\vidshrink_cli-9b4be5ec9b76d466.exe)

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running unittests src\main.rs (rust\target\debug\build\vidshrink-cli/2f6f80cec966003d\out\vidshrink-2f6f80cec966003d.exe)

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\donustur.rs (rust\target\debug\build\vidshrink-cli/a5f07a8e53b4884f\out\donustur-a5f07a8e53b4884f.exe)

running 11 tests
test gif_hedefe_iner ... ignored, ffmpeg ister
test iptal_ve_hata_iz_birakmaz ... ignored, ffmpeg ister
test kaplar_ve_kare_dizisi ... ignored, ffmpeg ister
test kesit_boyut_bolum_ve_etiket ... ignored, ffmpeg ister
test aralik ... ok
test boyut_ve_kare_hizi ... ok
test kap_ciktidan_okunur ... ok
test varsayilan_secim ... ok
test kare_klasoru_bos_ad_secer ... ok
test bolum_ve_ek_arguman ... ok
test kodek_ve_kalite ... ok

test result: ok. 7 passed; 0 failed; 4 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\izle.rs (rust\target\debug\build\vidshrink-cli/8e1d9f523d402982\out\izle-8e1d9f523d402982.exe)

running 3 tests
test klasordeki_video_kucultulur_bozuk_olan_not_edilir ... ignored, ffmpeg ister
test izle_istegi_okunur ... ok
test klasor_sorunlari_ayri_kodla_biter ... ok

test result: ok. 2 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.01s

     Running tests\kaynak.rs (rust\target\debug\build\vidshrink-cli/391a0ab41a211f56\out\kaynak-391a0ab41a211f56.exe)

running 1 test
test kaynaklarda_cift_kodlanmis_harf_yok ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.06s

     Running tests\komut.rs (rust\target\debug\build\vidshrink-cli/c642a9b642330673\out\komut-c642a9b642330673.exe)

running 8 tests
test gercek_dosya_hedef_banda_girer ... ignored, ffmpeg ister
test kaynagin_ustune_yazmaz ... ignored, ffmpeg ister
test boyut_birimleri ... ok
test webm_tasiyamadigi_kodegi_adlandirmaz ... ok
test istek_iki_dilde_okunur ... ok
test cikti_adi_kimseyi_ezmez ... ok
test olcum_ve_kirpma_secenekleri ... ok
test eksik_ya_da_yanlis_istek_reddedilir ... ok

test result: ok. 6 passed; 0 failed; 2 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\kurgu_ortami.rs (rust\target\debug\build\vidshrink-cli/84a8b1e4b056b3f5\out\kurgu_ortami-84a8b1e4b056b3f5.exe)

running 2 tests
test ses_dalgasi_ve_sessizlik_okunur ... ignored, ffmpeg ister
test vekil_ve_kucuk_resim_uretilir ... ignored, ffmpeg ister

test result: ok. 0 passed; 0 failed; 2 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\teslim.rs (rust\target\debug\build\vidshrink-cli/695e3cbf4e80a205\out\teslim-695e3cbf4e80a205.exe)

running 9 tests
test parcalar_ayri_dosyalara_yazilir_ve_iptal_iz_birakmaz ... ignored, ffmpeg ister
test proje_uc_kipte_teslim_edilir ... ignored, ffmpeg ister
test toplu_teslim_bozuk_projeyi_atlayip_surer ... ignored, ffmpeg ister
test varsayilan_cikti_kaynagin_yanina_yazilir ... ignored, ffmpeg ister
test istek_iki_dilde_okunur ... ok
test sure_yazimi ... ok
test yanlis_istek_geri_cevrilir ... ok
test okunmayan_ve_olmayan_proje_hata_verir ... ok
test degisen_kaynak_ve_kaynagin_ustu_reddedilir ... ok

test result: ok. 5 passed; 0 failed; 4 ignored; 0 measured; 0 filtered out; finished in 0.01s

     Running unittests src\lib.rs (rust\target\debug\build\vidshrink-locales/7f6b5996406f6829\out\vidshrink_locales-7f6b5996406f6829.exe)

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\kataloglar.rs (rust\target\debug\build\vidshrink-locales/a734e9e2f9d59e9e\out\kataloglar-a734e9e2f9d59e9e.exe)

running 4 tests
test eksik_anahtar_ve_bilinmeyen_dil ... ok
test yeni_arayuz_metinleri_iki_dilde_de_tam ... ok
test dogrulama_cumleleri_ve_kodlama_isareti_ayni ... ok
test kirk_iki_dilin_butun_metinleri_ayni ... ok

test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.87s

     Running unittests src\lib.rs (rust\target\debug\build\vidshrink-mpv/7ca2d22aed412c0f\out\vidshrink_mpv-7ca2d22aed412c0f.exe)

running 8 tests
test engine::tests::compute_render_size_preserves_aspect_without_upscaling ... ok
test engine::tests::aspect_override_and_mpv_options_behave_as_expected ... ok
test engine::tests::picture_adjust_clamps_ranges ... ok
test engine::tests::hdr_transfer_and_bit_depth_match_csharp ... ok
test engine::tests::request_redraw_reemits_paused_frame_as_non_new_redraw ... ok
test engine::tests::loads_local_libmpv_and_renders_opaque_bgra ... ok
test locator::tests::check_candidate_accepts_direct_file_only_when_present ... ok
test locator::tests::sha256_matches_known_digest ... ok

test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running unittests src\lib.rs (rust\target\debug\build\vidshrink-ui/0602329ca28f4bd2\out\vidshrink_ui-0602329ca28f4bd2.exe)

running 9 tests
test shell::tests::chrome_hides_only_while_playing_in_player_tab ... ok
test tests::palettes_contain_all_37_and_pick_matches_csharp_rule ... ok
test yay::tests::control_spring_does_not_overshoot ... ok
test yay::tests::frame_rate_independent ... ok
test yay::tests::reduced_motion_snaps ... ok
test yay::tests::reverse_mid_flight_keeps_velocity ... ok
test drawer::tests::opens_and_closes_with_normalized_spring ... ok
test shell::tests::chrome_disables_interaction_when_hiding_starts ... ok
test drawer::tests::reduced_motion_snaps_immediately ... ok

test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\paletler.rs (rust\target\debug\build\vidshrink-ui/8f0cebdfb8a1c70b\out\paletler-8f0cebdfb8a1c70b.exe)

running 3 tests
test secim_degisir_ve_taninmayan_ad_varsayilana_duser ... ok
test yazi_renkleri_her_palette_okunur ... ok
test her_kaynak_klasoru_bir_palettir ... ok

test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

## Plandan Sapmalar ve Açık Sorular

- **Plandan sapma:** Yok. 1–6 arasındaki tüm maddeler tamamlandı, yalnız `Yazılacak` alanına ve bu rapora yazıldı, commit atılmadı.
- **Not (kayıt komutları):** `AppControlHost` içinde `record-start` ve `record-stop` komutları Kaydedici sekmesi bu görev kapsamı dışında olduğundan `unsupported` (`RecorderNotWired`) dönüyor; Kaydedici sekmesi bağlandığında doldurulacak.
- **Açık soru:** Yok.
