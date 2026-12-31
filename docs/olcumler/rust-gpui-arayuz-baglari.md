# Rust GPUI Arayüz Bağları — Doğrulama ve Ölçüm Kaydı

Tarih: 2026-12-31  
Taban commit: `4a2401876`  
Ortam: Windows (x64), Rust workspace (`rust/Cargo.toml`)

## Kapsam ve Doğrulama Tablosu

| Madde | Rust Dosya:Satır | Sınayan Test | Ekranda Görülen | Denenmeyen |
| --- | --- | --- | --- | --- |
| 1. Linux ortam tuşları (`vidshrink-mpris`) | `rust/crates/vidshrink-app/Cargo.toml:29-33`, `rust/crates/vidshrink-app/src/mpris_bridge.rs:1-193`, `rust/crates/vidshrink-app/src/app.rs:514-521,750-776,1586-1588`, `rust/crates/vidshrink-app/src/app/settings_tab.rs:22-41` | `mpris_bridge::tests::should_start_mpris_respects_bench_setting_and_env`, `mpris_bridge::tests::mpris_command_channel_roundtrips_control_and_raise` | denenmedi (Windows konağı) | Linux oturum D-Bus'ı üstünde canlı `Server::start`, ortam tuşu çağrıları ve `Raise` pencere öne getirme testi (CI Linux derlemesinde sınanır) |
| 2. macOS kendini güncelleme (`vidshrink-update` `bundle.rs` & `mac.rs`) | `rust/crates/vidshrink-app/src/update_ui.rs:19-67,154-275,380-520,620-765`, `rust/crates/vidshrink-app/src/app.rs:503-513,1590`, `rust/crates/vidshrink-app/src/app/settings_tab.rs:155-184,598-668`, `rust/crates/vidshrink-locales/metinler/tr.json:564-565`, `en.json:564-565` | `update_ui::tests::macos_startup_discard_runs_even_when_auto_update_off_but_skips_extra_window_and_env`, `update_ui::tests::macos_update_decision_falls_back_to_manual_download_when_bundle_missing_or_unswappable`, `update_ui::tests::macos_lock_and_health_live_in_settings_folder_and_record_failures`, `update_ui::tests::silent_auto_update_respects_setting_and_env_guard`, `update_ui::tests::uninstalled_check_does_not_report_up_to_date_or_offline` | denenmedi (Windows konağı) | macOS `.app` paketi içinde canlı `Bundle::running()`, `bundle.discard()`, `mac::prepare()`, `mac::commit()` (`renamex_np`) ve `AppTranslocation` altında elle indirme sayfasına düşme testi |
| 3. Küçült kuyruğu ilk öğe silinince yeniden ölçüm | `rust/crates/vidshrink-app/src/app/shrink_tab.rs:3-35,96-146,1542-1544` | `app::shrink_tab::tests::removing_first_shrink_queue_item_reprobes_new_head_and_rejects_stale_probe` | denenmedi (otomatik birim testi ile doğrulandı; etkileşimli pencere tıklaması yapılmadı) | Gerçek iki video eklenip ekranda `×` düğmesine tıklayarak canlı arayüz güncellemesinin gözlenmesi |
| 4. Biçim, Clippy ve Kabul Testleri | Workspace geneli | `cargo fmt --all --check`, `cargo clippy --locked --workspace --all-targets -- -D warnings`, `cargo test --locked --manifest-path rust/Cargo.toml -p vidshrink-app -p vidshrink-ui` | `vidshrink-app`: 90 passed, 0 failed, 1 ignored (`real_screen_5s_capture_probe_and_cleanup`); `vidshrink-ui`: 9+3 passed, 0 failed | Linux ve macOS hedeflerinde derleme/çalıştırma (bu makine Windows) |

## Notlar

- `rust/crates/vidshrink-app/Cargo.toml` içinde `vidshrink-mpris`, `tokio` ve `async-trait` yalnızca `[target.'cfg(target_os = "linux")'.dependencies]` altına eklendi; Windows ve macOS bağımlılık grafiği değişmedi.
- Çekirdek paketlere (`vidshrink-core`, `vidshrink-ffmpeg`, `vidshrink-mpris`, `vidshrink-update`) dokunulmadı.
- Üst çubuğa iğne düğmesi veya hızlı araç eklenmedi.
