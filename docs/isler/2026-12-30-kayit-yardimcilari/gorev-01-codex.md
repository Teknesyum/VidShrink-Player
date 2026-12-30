Kök: C:\Users\Administrator\Desktop\Projeler\VidShrink\.claude\worktrees\codex-kayit-ses
Plan: yok
Taban: 3ac5e730f
Yazılacak: rust/crates/vidshrink-recorder, rust/Cargo.lock, tools/VidShrink.CevapAnahtari/KaydediciYardimcilari.cs, tools/VidShrink.CevapAnahtari/Program.cs, docs/olcumler/rust-kaydedici-arayuz.md, docs/olcumler/rust-kaydedici-yardimcilar.md
Kabul: cargo test --locked --manifest-path rust/Cargo.toml -p vidshrink-recorder
Boy: orta
Rapor: C:\Users\Administrator\Desktop\Projeler\VidShrink\.claude\worktrees\codex-kayit-ses\docs\isler\2026-12-30-kayit-yardimcilari\rapor-01-codex.md

## Görev

Önceki işin denetlendi, düzeltildi ve itildi. Bu dal, Antigravity'nin son işiyle birleşik kodun üstünde. Denetimde değişen tek davranış: seçilen uygulama susunca ses kaydı yeniden açılmıyor ve "değişti" durumu vermiyor (`is_current`, `is_running`).

Amaç: Kaydedici sekmesinin hâlâ C#'ta kalan Windows parçalarını `vidshrink-recorder` içinde hazırlamak. Antigravity sekmeyi şimdi yazıyor, bunları sonraki görevde bağlayacak. Her maddenin cevap anahtarı yanındaki C# dosyası (`src/VidShrink.App/Recorder/`, `src/VidShrink.Core/`, `src/VidShrink.Ffmpeg/`).

Sırayla yap; limitin azalırsa bitirdiğin maddede dur ve kalanı raporda söyle.

1. **Ses çalan uygulamaların listesi.** `AppAudio.cs`, `AppAudioSessions.cs`: yer tutucu, `compose`, hatırlanan uygulama, 19041 altı Windows'ta destek yok bilgisi, kendi sürecimizin elenmesi.
2. **Ses seviyesi göstergesi.** `RecorderView.SesSeviyesi.cs`'in çekirdek kısmı.
3. **Genel kısayollar.** `RecorderHotkeys.cs`: ayrıştırma, varsayılanlar, çakışma denetimi, Windows kaydı ve kaldırılması. Kayıt düşerse hangi kısayolun düştüğü döner. Kısayol iş parçacığı bırakılınca kapanır.
4. **Tıklama ve tuş olayları.** `RecorderInput.cs`: yalnız olay kaynağı; çizim arayüzün işi. Parola alanı gibi gizli girdide C# ne yapıyorsa aynısı. Olaylar diske ya da günlüğe yazılmaz.
5. **Yakalamadan gizleme ve masaüstü simgeleri.** `CaptureAffinity.cs`, `DesktopIcons.cs`: simgeler kayıt bitince, iptalde ve çökmede geri gelir.

Saf hesaplar (ayrıştırma, `compose`, çakışma) için C#'tan karşılaştırma satırı üret: `tools/VidShrink.CevapAnahtari/Kaydedici*.cs`. Aygıt ya da masaüstü isteyen test yoksa `SKIPPED` yazsın. Her `unsafe` bloğunun üstünde Türkçe `// SAFETY:` satırı olsun. Windows dışında derlenmeli, çağrı `Unsupported` ya da boş liste dönmeli. Stres testi yok.

Arayüzün çağıracağı işlevleri `docs/olcumler/rust-kaydedici-arayuz.md` tablosuna ekle. `vidshrink-app` ve `vidshrink-ui` klasörlerine yazma, Antigravity orada çalışıyor.

Teslimden önce `cargo fmt --all --check` ve `cargo clippy --locked --workspace --all-targets -- -D warnings` temiz olsun, sonucunu rapora yaz.

## Kurallar

1. Plan "yok" değilse önce özeti sına: `node "C:/Users/Administrator/.claude/plugins/cache/teknesyum/teknesyum-core/0.97.0/scripts/is.js" ozet "C:\Users\Administrator\Desktop\Projeler\VidShrink\.claude\worktrees\codex-kayit-ses\docs\isler\2026-12-30-kayit-yardimcilari\plan.md"`. Yukarıdakiyle aynı değilse işe başlama.
2. `git status` çıktısında Yazılacak alanında senin yapmadığın değişiklik varsa işe başlama.
3. Yalnız Yazılacak alanına ve rapora yaz. Commit atma.
4. Raporun ilk satırı `Durum: BİTTİ` ya da `Durum: TAKILDI` olsun. Altına kabul komutunun ham çıktısını, plandan sapmaları ve açık soruları yaz.
