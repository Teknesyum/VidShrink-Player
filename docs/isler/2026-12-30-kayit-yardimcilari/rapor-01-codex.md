Durum: BİTTİ

## Teslim

- Uygulama sesi listesi etkin WASAPI çıkışlarındaki oturumları sorguluyor. Destek bilgisi Windows yapı sürümünden geliyor. Birleşim yer tutucuyu, hatırlanan uygulamayı ve kendi sürecimizin elenmesini C# ile aynı biçimde işliyor.
- Seviye okuyucu FFmpeg'in PCM akışını 25 ms pencerelerde hesaplıyor. Tepe tutma her pencere için ilerliyor ve arayüz son ölçümü alıyor.
- Genel kısayollar varsayılanları, eski ayar biçimini ve çakışmaları işliyor. Windows işçisi kaydolamayan bağları bildiriyor, basış ve bırakış olayları veriyor, bırakıldığında kayıtları kaldırıyor.
- Giriş kancaları tıklamayı, son imleç konumunu ve C# ile aynı kuralları kullanan tuş başlıklarını bellekten veriyor. Yalnız kısayollar kipinde düz girdi başlığa dönüşmüyor.
- Yakalamadan pencere çıkarma ve masaüstü simgesi koruyucusu eklendi. Koruyucu bırakıldığında simgeleri geri getiriyor. C#'taki çökme kurtarmasına uygun olarak arayüz bir sonraki açılışta işaret dosyasını kullanacak.

Arayüz çağrıları `docs/olcumler/rust-kaydedici-arayuz.md` dosyasında, cevap anahtarı üretimi `docs/olcumler/rust-kaydedici-yardimcilar.md` dosyasında. C# üreticisinin 494 satırı ikinci üretimde bayt bayt aynı çıktı. Her yeni `unsafe` bloğunun hemen üzerinde Türkçe `// SAFETY:` açıklaması doğrulandı. 3ac5e730f tabanı üzerinde commit ve itme yapılmadı.

## Doğrulama

- `cargo fmt --all --check` ve `cargo clippy --locked --workspace --all-targets -- -D warnings` geçti.
- `cargo test --locked --workspace` geçti. 398 test başarılı, 20 test yok sayıldı.
- Linux `x86_64-unknown-linux-gnu` hedefinde `cargo check --locked --target x86_64-unknown-linux-gnu -p vidshrink-recorder --all-targets` geçti.
- `OluUyeTests.OluOzellikYuzeyiPimlenenKume` geçti.
- Gerçek Windows oturumunda kısayol çakışması ve işçi bırakılınca yeniden kayıt, fare ve klavye kancalarının kurulup tekrar açılması, WASAPI oturum listesi ve deneme penceresinde yakalama dışlama bayrağı doğrulandı.
- Gerçek FFmpeg ve WASAPI ile varsayılan ve süreç bazlı sistem sesinin kayda paket yazdığı doğrulandı. Seviye okuyucu sentetik sinüs ile ayrıca sınandı.

## Plandan sapmalar ve açık sorular

Beş madde tamamlandı. Arayüz bağlantısı görev dosyasındaki sıraya göre Antigravity'ye bırakıldı. Masaüstü simgelerinin geri gelmesi için normal bitiş ve iptal yollarında koruyucu bırakılmalı, uygulama yeniden açıldığında kurtarma çağrısı yapılmalı. Explorer kapalıysa işaret yeniden deneme için kalır.

- SKIPPED — Kullanıcının gerçek masaüstü simgeleri değiştirilmedi. Gizleme, sahiplik ve çökme sonrası kurtarma sahte Explorer ile sınandı.
- SKIPPED — Fiziksel tuş ve fare olaylarının arayüzdeki çizimi, canlı mikrofon aygıtının seviye çubuğu, 19041 öncesi gerçek Windows ve Linux'ta çalışma zamanı sınanmadı. Tuş gizliliği ve sürüm eşiği cevap anahtarında, PCM ve seviye hesabı sentetik akışta sınandı.
- Stres testi ve tam C# süiti çalıştırılmadı.

## Kabul komutunun ham çıktısı

Konsol komutu `cargo test --locked --manifest-path rust/Cargo.toml -p vidshrink-recorder`. Masaüstü testlerini çalıştırmak için `VIDSHRINK_RECORDER_DESKTOP=1` kullanıldı. Çıkış kodu 0.

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.13s
     Running unittests src\lib.rs (.calisma\codex-kayit-yardimcilari\target\debug\build\vidshrink-recorder/1550e462d29ce203\out\vidshrink_recorder-1550e462d29ce203.exe)

running 5 tests
test system_audio::tests::ffmpeg_anchor_and_audio_clock_tolerances ... ok
test desktop::tests::hidden_before_capture_and_crash_recovery ... ok
test desktop::platform::capture_affinity_round_trip ... ok
test system_audio::windows_audio::process::tests::silent_process_stays_selected_until_it_exits ... ok
test level::tests::synthetic_pcm_source ... ok

test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.04s

     Running tests\aygitlar.rs (.calisma\codex-kayit-yardimcilari\target\debug\build\vidshrink-recorder/b4072df27d004957\out\aygitlar-b4072df27d004957.exe)

running 3 tests
test live_probe_lists_direct_show_devices ... ignored, requires ffmpeg, ffprobe and local capture devices
test device_discovery_caches_lists_and_modes_until_invalidated ... ok
test aygit_cevap_anahtari ... ok

test result: ok. 2 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\bolumler.rs (.calisma\codex-kayit-yardimcilari\target\debug\build\vidshrink-recorder/9dfead0f9f5bddb9\out\bolumler-9dfead0f9f5bddb9.exe)

running 2 tests
test chapter_marks_use_part_position_and_one_second_minimum ... ok
test replay_picks_only_nonempty_parts_in_chronological_order ... ok

test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\kaydedici.rs (.calisma\codex-kayit-yardimcilari\target\debug\build\vidshrink-recorder/5741786ba5470511\out\kaydedici-5741786ba5470511.exe)

running 1 test
test kaydedici_cevap_anahtari ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.10s

     Running tests\oturum.rs (.calisma\codex-kayit-yardimcilari\target\debug\build\vidshrink-recorder/851d7591713e3c28\out\oturum-851d7591713e3c28.exe)

running 7 tests
test live_push_to_talk_gates_microphone_and_cancel_interrupts_running_command ... ignored, requires FFmpeg and ffprobe on PATH
test live_system_audio_records_default_and_per_application_wasapi ... ignored, requires FFmpeg and a Windows audio endpoint
test real_ffmpeg_pause_resume_delivery_and_cancel ... ignored, requires ffmpeg and ffprobe on PATH
test real_ffmpeg_replay_save_leaves_the_buffer_recording ... ignored, requires ffmpeg on PATH
test cached_camera_png_is_published_and_preserves_existing_target ... ok
test crashed_capture_is_partial_and_canceled_delivery_can_retry ... ok
test session_transitions_and_orphan_recovery ... ok

test result: ok. 3 passed; 0 failed; 4 ignored; 0 measured; 0 filtered out; finished in 0.01s

     Running tests\yardimcilar.rs (.calisma\codex-kayit-yardimcilari\target\debug\build\vidshrink-recorder/02e47ead84284a8b\out\yardimcilar-02e47ead84284a8b.exe)

running 2 tests
test csharp_recorder_helpers ... ok
test windows_desktop_worker_lifetimes ... ok

test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s

   Doc-tests vidshrink_recorder

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```
