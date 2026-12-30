Durum: BİTTİ

## Teslim

`codex/kayit-ekranlar` dalında, `8bb8c847a` tabanı üzerinde beş madde tamamlandı. Yeni çağrıların kullanım sırası `docs/olcumler/rust-kaydedici-arayuz.md` tablosunda ve C# üretim komutu `docs/olcumler/rust-kaydedici-ekranlar.md` dosyasında. Commit ve itme yapılmadı.

| Madde | C# dosya:satır | Rust dosya:satır | Sınayan test | Denenmeyen |
| --- | --- | --- | --- | --- |
| Doğrulama hata türleri ve kamera eşitliği | `src/VidShrink.Core/RecorderArguments.cs:934`, `src/VidShrink.Core/CameraMode.cs:5` | `src/arguments/validation.rs:156`, `src/request.rs:298` | `ekranlar.rs:182` hata türü, İngilizce metin ve kamera eşitliği. `kaydedici_cevap_anahtari` mevcut doğrulama satırlarını korudu. Rust uygulamasının derlemesi geçti. | Arayüzde yeni türlerle yerelleştirme, sonraki arayüz işinde. |
| DXGI bağdaştırıcısı ve çıkışlar | `src/VidShrink.App/Recorder/DdaOutputs.cs:33` | `src/displays.rs:10`, `src/displays/windows.rs:16` | `ekranlar.rs:268` yerel DXGI çıkış sırasını ve GDI ekran tanıtıcısını doğruladı. | İkinci bağdaştırıcı ve döndürülmüş fiziksel ekran. |
| Bölge seçimi, tutamaçlar ve yapışma | `RegionEdit.cs:59`, `RegionDraw.cs:37`, `RegionSnap.cs:73` | `src/region.rs:79`, `src/region.rs:385`, `src/region/snap.rs:76` | `ekranlar.rs:55` C# satırları. | Pencere çizimi ve gerçek sürükleme etkileşimi. |
| SDR beyaz düzeyi | `SdrWhiteLevel.cs:22`, `SdrWhiteLevel.cs:35` | `src/displays.rs:31`, `src/displays/sdr.rs:12` | C# ile sekiz ham değer ve yerel DXGI testi. | SKIPPED — Okunabilir HDR beyaz düzeyi olan ekran yoktu. |
| Zamanlanmış kayıt | `RecorderSchedule.cs:23`, `RecorderSchedule.cs:35`, `RecorderSchedule.cs:44`, `RecorderSchedule.cs:52` | `src/schedule.rs:36` | `ekranlar.rs:55` C# ile aynı duvar saati hesabı, `ekranlar.rs:247` tarih üst ve alt sınırı. | Uygulama zamanlayıcısı ve canlı yaz saati geçişi. |

Kısa C# yolları `src/VidShrink.App/Recorder/`, Rust yolları `rust/crates/vidshrink-recorder/` altında.

## Son okuma ve kapsam

- Veri kaybı denetiminde yeni kodun ayar, kayıt ve çıktı dosyası yazmadığını doğruladım. Hesaplanan tarih taşarsa `None` dönüyor. Doğrulama mesajı gereken eski çağrı yolları `validate_messages` üzerinden aynı metni alıyor. Uygulamanın mevcut `&str` kullanan çağrısı derleniyor.
- Sürükleme ve zamanlama girdiyle hesaplanıyor. DXGI ve DisplayConfig sorguları eşzamanlı olduğundan çağrı tablosunda arka plan işçisi belirtildi. Ekran düzeni sorgu sırasında değişirse DisplayConfig tamponu en fazla üç kez yeniden boyutlandırılıyor.
- DXGI arayüzleri COM sahipleriyle kapsam sonunda bırakılıyor. İşlem, pencere ve kalıcı sorgu işçisi açılmıyor. Yeni `unsafe` bloklarında Türkçe `SAFETY` açıklaması var.
- Arayüz bağlantısı görev kapsamı dışında. Ekran çözünürlüğü, HDR ayarı ve sürücüye değişiklik uygulanmadı. Stres testi ve tam C# süiti çalıştırılmadı.

## Plandan sapmalar ve açık sorular

Görev sırası tamamlandı. Arayüzün bağlayacağı çağrılar hazır. Yerel saat değerini arayüz sağlayacak ve zamanlanan oluşumun işlendiğini arayüz kaydedecek.

## Doğrulama

- Yeni 1.643 C# satırı ve önceki 494 yardımcı satırı yeniden üretimde bayt bayt aynı çıktı.
- `cargo fmt --all --check` ve `cargo clippy --locked --workspace --all-targets -- -D warnings` geçti. `cargo check --locked --target x86_64-unknown-linux-gnu -p vidshrink-recorder --all-targets` geçti.
- `OluUyeTests.OluOzellikYuzeyiPimlenenKume` geçti.
- `cargo test --locked --workspace` geçti. 447 test başarılı, 21 test yok sayıldı.
- Kabul komutunda 19 test geçti, beş donanım ve gerçek kayıt testi yok sayıldı.

## Kabul komutunun ham çıktısı

`cargo test --locked --manifest-path rust/Cargo.toml -p vidshrink-recorder` çıkış kodu 0.

```text
    Blocking waiting for file lock on package cache
    Blocking waiting for file lock on package cache
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.26s
     Running unittests src\lib.rs (.calisma\codex-kayit-ekranlar\target\debug\build\vidshrink-recorder/5aeb4681b67cb86a\out\vidshrink_recorder-5aeb4681b67cb86a.exe)

running 5 tests
test desktop::platform::capture_affinity_round_trip ... ok
test system_audio::tests::ffmpeg_anchor_and_audio_clock_tolerances ... ok
test desktop::tests::hidden_before_capture_and_crash_recovery ... ok
test system_audio::windows_audio::process::tests::silent_process_stays_selected_until_it_exits ... ok
test level::tests::synthetic_pcm_source ... ok

test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.04s

     Running tests\aygitlar.rs (.calisma\codex-kayit-ekranlar\target\debug\build\vidshrink-recorder/6c6d2b224c3bfdaa\out\aygitlar-6c6d2b224c3bfdaa.exe)

running 3 tests
test live_probe_lists_direct_show_devices ... ignored, requires ffmpeg, ffprobe and local capture devices
test device_discovery_caches_lists_and_modes_until_invalidated ... ok
test aygit_cevap_anahtari ... ok

test result: ok. 2 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\bolumler.rs (.calisma\codex-kayit-ekranlar\target\debug\build\vidshrink-recorder/a8a952643d9137b0\out\bolumler-a8a952643d9137b0.exe)

running 2 tests
test chapter_marks_use_part_position_and_one_second_minimum ... ok
test replay_picks_only_nonempty_parts_in_chronological_order ... ok

test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\ekranlar.rs (.calisma\codex-kayit-ekranlar\target\debug\build\vidshrink-recorder/6cce4cf432368d9b\out\ekranlar-6cce4cf432368d9b.exe)

running 4 tests
test wall_clock_rejects_out_of_range_dates ... ok
test validation_types_and_legacy_messages ... ok
test native_dda_outputs ... ok
test csharp_screen_helpers ... ok

test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s

     Running tests\kaydedici.rs (.calisma\codex-kayit-ekranlar\target\debug\build\vidshrink-recorder/40a32d25ac7a009e\out\kaydedici-40a32d25ac7a009e.exe)

running 1 test
test kaydedici_cevap_anahtari ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.11s

     Running tests\oturum.rs (.calisma\codex-kayit-ekranlar\target\debug\build\vidshrink-recorder/324e54be17e20518\out\oturum-324e54be17e20518.exe)

running 7 tests
test live_push_to_talk_gates_microphone_and_cancel_interrupts_running_command ... ignored, requires FFmpeg and ffprobe on PATH
test live_system_audio_records_default_and_per_application_wasapi ... ignored, requires FFmpeg and a Windows audio endpoint
test real_ffmpeg_pause_resume_delivery_and_cancel ... ignored, requires ffmpeg and ffprobe on PATH
test real_ffmpeg_replay_save_leaves_the_buffer_recording ... ignored, requires ffmpeg on PATH
test cached_camera_png_is_published_and_preserves_existing_target ... ok
test crashed_capture_is_partial_and_canceled_delivery_can_retry ... ok
test session_transitions_and_orphan_recovery ... ok

test result: ok. 3 passed; 0 failed; 4 ignored; 0 measured; 0 filtered out; finished in 0.01s

     Running tests\yardimcilar.rs (.calisma\codex-kayit-ekranlar\target\debug\build\vidshrink-recorder/6c2da4acab5747ae\out\yardimcilar-6c2da4acab5747ae.exe)

running 2 tests
test windows_desktop_worker_lifetimes ... ok
test csharp_recorder_helpers ... ok

test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

   Doc-tests vidshrink_recorder

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```
