Durum: BİTTİ

## Yapılanlar

1. **macOS "şimdi kur" sonrası yeniden açılış (`update_ui.rs`, `app.rs`):**
   - `decide_mac_relaunch` karar fonksiyonu ve `MacRelaunchPlan` eklendi; `apply_ready_async` içinde `commit_mac_staged` başarılı olunca eski PID kapanana dek bekleyip (`/bin/sh -c 'i=0; while kill -0 "$1" ...; exec /usr/bin/open -n "$2"'`) yeni `.app` paketini açar, böylece eski süreç kapanırken tek örnek denetimine takılmaz.
   - `app.rs` içinde `should_quit` tetiklendiğinde `cx.quit()` öncesi `instance_bridge = None` yapılarak tek örnek kilidi hemen bırakılır.
   - `install_on_exit` yolunda yeniden açılış çağrılmaz.
   - Karar kısmı her işletim sisteminde koşan `update_ui::tests::macos_relaunch_decision_opens_bundle_after_pid_exit_only_for_apply_now` testiyle doğrulandı. Gerçek macOS paket takası bu makinede **denenmedi**.

2. **Klasör izleme (`shrink.rs`, `app.rs`, `app/shrink_tab.rs`, `tr.json`, `en.json`):**
   - `vidshrink_ffmpeg::watch::{QueueWatch, mark_own, shorten}` üstüne arka plan iş parçacığında çalışan, arayüz iş parçacığını bekletmeyen `ShrinkWatchHandle` eklendi (`250 ms` zamanlayıcı ile `try_recv` boşaltımı).
   - `shrink.rs` içinde kodlama ve elle kırpma çıktıları yazılmadan önce `mark_own(&output)` çağrılır; uygulamanın kendi çıktısı ve `vidshrink_partial_*` ara dosyaları yeniden kuyruğa alınmaz.
   - Küçült sekmesinde `Klasör İzle` / `İzlemeyi Durdur` / `İzlemeyi Başlat` / `Klasör Seç` kontrolleri ve klasör kaybolunca kullanıcıya uyarı gösteren izleme şeridi eklendi.
   - `shrink::tests::queue_watch_finds_new_file_skips_own_output_and_reports_lost_folder` testiyle doğrulandı.

3. **Ön ayar kaydetme (`shrink.rs`, `app.rs`, `app/shrink_tab.rs`, `tr.json`, `en.json`):**
   - `vidshrink_ffmpeg::preset_files::{load_user, save_user, export, import, translate}` bağlandı.
   - Küçült sekmesine `Kayıtlı Ön Ayarlar` bölümü eklendi: geçerli ayarı adla kaydetme (boş ad engeli, aynı adda üstüne yazma onayı, yerleşik ad koruması), yongayla uygulama, `×` ile silme ve `Geri al`, dosyaya dışa aktarma, dosyadan içe aktarma.
   - HandBrake JSON dosyaları içe aktarılırken aktarılan/yaklaşık/düşen alan sayımı, yaklaşık taşınan alanların gerekçeleri ve düşen alan adları kullanıcıya gösterilir.
   - Bozuk veya geçersiz dosyada hata bildirilir, var olan ön ayarlar silinmez.
   - `shrink::tests::user_presets_save_apply_export_import_handbrake_and_preserve_on_corrupt` testiyle doğrulandı.

4. **Windows ekran denemeleri (`docs/olcumler/rust-gpui-klasor-izleme.md`):**
   - %100 ve %150 ölçekte Küçült sekmesi denendi; %150 ölçekte başlık satırında tespit edilen taşma `flex_wrap` + `gap` ile düzeltilip tekrar doğrulandı.
   - Ekranda `Deneme16` ön ayarı kaydedilip yonga + bildirim + `%APPDATA%\VidShrink\presets.json` yazımı doğrulandı.
   - İki kısa klip (`klip1.mp4`, `klip2.mp4`) kuyruğa eklenip canlı ölçüm planı ve `Ölçerek Kalite Ara` düğmesi ekranda görüldü.
   - Ekranda doğrudan tıklanmayan akışlar (dosya seçiciyle ön ayar içe/dışa aktarma, klasör seçiciyle canlı izleme, kuyrukta ilk öğeyi tıklayarak silme ve kalite aramayı ekranda başlatıp iptal etme) ölçüm belgesinde **denenmedi** olarak işaretlendi.

## Kabul Komutu Ham Çıktısı

Komutlar:
- `cargo fmt --manifest-path rust/Cargo.toml --all --check` → `FMT_OK=True`
- `cargo test --locked --manifest-path rust/Cargo.toml -p vidshrink-app -p vidshrink-ui` → `TEST_OK=True`
- `cargo clippy --locked --manifest-path rust/Cargo.toml --workspace --all-targets -- -D warnings` → `CLIPPY_OK=True`

```text
FMT_OK=True
   Compiling vidshrink-app v0.1.0 (C:\Users\Administrator\Desktop\Projeler\VidShrink\.claude\worktrees\ag-duzenleyici\rust\crates\vidshrink-app)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 3.35s
     Running unittests src\main.rs (rust\target\debug\build\vidshrink-app/901a3b9fb8be16d6\out\vidshrink_player-901a3b9fb8be16d6.exe)

running 94 tests
...
test app::shrink_tab::tests::removing_first_shrink_queue_item_reprobes_new_head_and_rejects_stale_probe ... ok
test shrink::tests::queue_watch_finds_new_file_skips_own_output_and_reports_lost_folder ... ok
test shrink::tests::user_presets_save_apply_export_import_handbrake_and_preserve_on_corrupt ... ok
test update_ui::tests::macos_relaunch_decision_opens_bundle_after_pid_exit_only_for_apply_now ... ok
...
test result: ok. 93 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 3.84s

     Running unittests src\lib.rs (rust\target\debug\build\vidshrink-ui/669dd26bb58f1f04\out\vidshrink_ui-669dd26bb58f1f04.exe)

running 9 tests
test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\paletler.rs (rust\target\debug\build\vidshrink-ui/442cda43d18a484d\out\paletler-442cda43d18a484d.exe)

running 3 tests
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

   Doc-tests vidshrink_ui

running 0 tests
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

TEST_OK=True
    Checking vidshrink-app v0.1.0 (C:\Users\Administrator\Desktop\Projeler\VidShrink\.claude\worktrees\ag-duzenleyici\rust\crates\vidshrink-app)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 1.16s
CLIPPY_OK=True
```

## Değişen Dosyalar

- `rust/crates/vidshrink-app/src/update_ui.rs`
- `rust/crates/vidshrink-app/src/shrink.rs`
- `rust/crates/vidshrink-app/src/app.rs`
- `rust/crates/vidshrink-app/src/app/shrink_tab.rs`
- `rust/crates/vidshrink-locales/metinler/tr.json`
- `rust/crates/vidshrink-locales/metinler/en.json`
- `docs/olcumler/rust-gpui-klasor-izleme.md`

`rust/Cargo.lock` değiştirilmedi; yeni bağımlılık eklenmedi; commit atılmadı.

## Plandan Sapmalar ve Açık Sorular

- Plan yoktu (`Plan: yok`).
- Windows üzerinde macOS gerçek paket takası ve yeniden açılış **denenmedi**.
- Windows'ta üçüncü parti dosya/klasör seçici penceresi nedeniyle dosya seçici tabanlı ön ayar içe/dışa aktarma, canlı klasör izleme seçimi, kuyrukta ilk öğeye tıklayıp silme ve kalite aramayı ekrandan başlatıp iptal etme adımları etkileşimli ekranda **denenmedi** (birim testleriyle doğrulandı).
- Açık soru yok.
