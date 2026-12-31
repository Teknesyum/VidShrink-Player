Kök: C:\Users\Administrator\Desktop\Projeler\VidShrink\.claude\worktrees\ag-duzenleyici
Plan: yok
Taban: ae843e985
Yazılacak: rust/crates/vidshrink-app, rust/crates/vidshrink-ui, rust/crates/vidshrink-mpv, rust/crates/vidshrink-locales/metinler, rust/Cargo.lock
Kabul: cargo test --locked --manifest-path rust/Cargo.toml -p vidshrink-app -p vidshrink-ui -p vidshrink-mpv -p vidshrink-locales
Boy: büyük
Rapor: C:\Users\Administrator\Desktop\Projeler\VidShrink\.claude\worktrees\ag-duzenleyici\docs\isler\2026-12-31-cekirdek-baglama\rapor-01-antigravity.md

## Görev

Amaç: Rust çekirdeğinde hazır olan ama arayüzde hiç çağrılmayan beş işi bağlamak. Çekirdekte eksik ya da hata görürsen o dosyaya dokunma, raporda iste. Sırayla yap. Her maddeden sonra limitine bak; azaldıysa bitirdiğin maddede dur, kalanı raporda söyle. Ağır çağrıların hepsi arka iş parçacığında koşsun ve iptal edilebilsin.

1. **Taşınabilir kip dosyası.** `vidshrink-app/src/storage.rs:27` `portable.flag` arıyor, 0.0.3 ise `VidShrink.portable` kullanıyor (`vidshrink-update/src/paths.rs:8`, `PORTABLE_MARKER` ve `is_portable`). Kendi denetimini kaldır, bu işlevi kullan; testini yaz.
2. **Kısa önizleme.** Küçült sekmesinde seçilen andan birkaç saniyeyi gerçek ayarla kodlayıp A/B karşılaştırmada aç: `vidshrink_ffmpeg::preview` (`encode`, `cancel`) ve `engine::preview` (`was_clamped`, `is_approximate`). Yaklaşık sonuç ve kısaltılmış süre kullanıcıya yazılsın. Ayar ya da kaynak değişince eski önizleme iptal olsun.
3. **Kalite puanı ve hızlı donanım kararı.** Çağrılar `docs/olcumler/rust-kalite-olcumu.md` tablosunda. C# karşılıkları: `KaliteSatiri.cs`, `MainWindow.OlcerekArama.cs`, `MainWindow.Yoklama.cs:344-430`, `MainWindow.axaml.cs:1362-1385`. Başarım yoklaması (`performance_probe::run`, C# `MainWindow.axaml.cs:4455`) yalnız kullanıcı düğmeye basınca koşsun; işlemci ölçümü çağıran iş parçacığında döndüğü için arayüz iş parçacığından asla çağırma. Bu makinede gerçek yoklamayı koşma, sahte sonuçla sına.
4. **Yapay zekâ planı.** İstemi panoya kopyala, yapıştırılan yanıtı oku, farkları göster, kabul edilince planı uygula: `engine::ai_plan::{prompt, parse, differences}`. C# karşılığı `MainWindow.axaml.cs:3854` ve `4554-4600`. Uygulama hiçbir yere istek göndermez; yalnız pano.
5. **Kap işlemleri.** Düzenleyicide yeniden kodlamadan izleri düzenleme ve iz çıkarma: `vidshrink_ffmpeg::remux::{run, extract}`. C# karşılığı `Editing/EditorView.Kap.cs`.

Her maddenin durum geçişlerini testle sına. Metinler önce `vidshrink-locales`'taki var olan anahtarlardan gelsin; yoksa `metinler/tr.json` ve `en.json`'a birlikte ekle. Üst çubuğa yeni düğme ekleme.

Raporda her madde için C# dosya:satır, Rust dosya:satır, onu sınayan test ve denenmeyen tablosu olsun. Kaydedici pencerelerini (bölge, çizim, araç çubuğu, büyüteç) ekranda açıp denediysen gördüğünü yaz; denemediysen "denenmedi" de. Teslimden önce değişikliğini bir kez baştan oku. `cargo fmt --all --check` ve `cargo clippy --locked --workspace --all-targets -- -D warnings` temiz olsun, sonucunu yaz.

### Önceki işte denetimin değiştirdikleri

Kaydedici işin `rust/v2`'ye birleşti; üç davranış kusuru düzeltildi, aynısını tekrarlama:

- `recorder.rs`: ekran yakalama (`ddagrab`) denenmeden çalışıyor sayılıyordu. Artık kayıt ve anında tekrar başlamadan `settle_capture` tek karelik deneme yapıyor, düşerse `gdigrab`'e dönüp durum satırına yazıyor.
- `recorder_helpers.rs`, `set_window_topmost`: tıklama geçirgenliği bir kez açılınca kapanmıyordu, çizim geri gelmiyordu.
- `recorder_windows.rs`: çizim katmanı araç çubuğunun üstüne çıkabiliyordu; çubuk her çizimde öne alınıyor.

Yeni `unsafe` bloklarının üstüne Türkçe `// SAFETY:` satırı yaz; bu işte bazıları eksikti.

## Kurallar

1. Plan "yok" değilse önce özeti sına: `node "C:/Users/Administrator/.claude/plugins/cache/teknesyum/teknesyum-core/0.98.1/scripts/is.js" ozet "C:\Users\Administrator\Desktop\Projeler\VidShrink\.claude\worktrees\ag-duzenleyici\docs\isler\2026-12-31-cekirdek-baglama\plan.md"`. Yukarıdakiyle aynı değilse işe başlama.
2. `git status` çıktısında Yazılacak alanında senin yapmadığın değişiklik varsa işe başlama.
3. Yalnız Yazılacak alanına ve rapora yaz. Commit atma.
4. Raporun ilk satırı `Durum: BİTTİ` ya da `Durum: TAKILDI` olsun. Altına kabul komutunun ham çıktısını, plandan sapmaları ve açık soruları yaz.
