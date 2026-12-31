Kök: C:\Users\Administrator\Desktop\Projeler\VidShrink\.claude\worktrees\codex-kayit-ses
Plan: yok
Taban: ae843e985
Yazılacak: rust/crates/vidshrink-core, rust/crates/vidshrink-ffmpeg, rust/crates/vidshrink-update, rust/crates/vidshrink-cli, rust/Cargo.lock, tools/VidShrink.CevapAnahtari/Destek.cs, tools/VidShrink.CevapAnahtari/Program.cs, docs/olcumler/rust-destek-ve-gunluk.md
Kabul: cargo test --locked --manifest-path rust/Cargo.toml -p vidshrink-core -p vidshrink-ffmpeg -p vidshrink-update -p vidshrink-cli
Boy: büyük
Rapor: C:\Users\Administrator\Desktop\Projeler\VidShrink\.claude\worktrees\codex-kayit-ses\docs\isler\2026-12-31-destek-gunluk\rapor-01-codex.md

## Görev

Amaç: günlük, destek paketi, çıktı tarihi ve komut satırı başlıklarını C#'tan Rust'a taşımak. Arayüze dokunma. Önce Rust'ta karşılığı var mı ara; varsa yeniden yazma, raporda söyle. Sırayla yap. Her maddeden sonra limitine bak; azaldıysa bitirdiğin maddede dur, kalanı raporda söyle.

`vidshrink-core` dosya okuyup yazmaz: saf metin ve kararlar orada, diske dokunan kısım `vidshrink-ffmpeg` ya da `vidshrink-update` içinde olsun.

1. **Çıktı tarihi.** `src/VidShrink.Core/CiktiDogrulama.cs:39` `KaynakTarihi.Tasi`: kaynağın tarihini çıktıya taşı ve C# `EncodeRunner` ile aynı yerde koşucuya bağla. Aynı dosyadaki süre denetiminin karşılığı `engine/retry.rs:484` çevresinde; yeniden yazma.
2. **Günlük.** `src/VidShrink.Core/Gunluk.cs` ve `KayitTanisi.cs`. Yol indirgeme, blok biçimi, yedek döndürme aynı kalsın. Kullanıcı adı ve tam yol günlüğe sızmasın; bunu ayrı testle göster. Koşucuya ve komut satırına C#'taki yerlerden bağla.
3. **Destek.** `src/VidShrink.Core/Destek.cs`: sürüm notu ve hata bildirme adresi, sistem bilgisi, destek paketi. Hiçbir ağ isteği atma; adres yalnız metin olarak dönsün.
4. **Elle denetim ve güncelleme bildirimi.** `ElleDenetim.cs`, `AppliedUpdateNotice.cs` → `vidshrink-update`. Bildirimi yazan ve okuyan dosya biçimi 0.0.3 ile aynı olsun.
5. **Küçültme isteği.** `ShrinkRequest.cs` içindeki `ShrinkRequestResolver` → `vidshrink-core`.
6. **Komut satırı başlık seçenekleri.** `src/VidShrink.Cli/CliRequest.cs:554-571, 742` ve `CliApp.cs:279-290, 396-417` → `vidshrink-cli`.

7. **Güncelleme testindeki OS 32 düşüşü.** Kalite işinde `vidshrink-update` testleri dosya kilidiyle (OS 32) düşüp yeniden koşmanı gerektirmişti. Kökünü bul: testler aynı dosyayı mı paylaşıyor, ürün mü tutamacı geç bırakıyor? Tekrar denemeyle örtme; ürün kusuruysa düzelt.

Karşılaştırma: `tools/VidShrink.CevapAnahtari/Destek.cs` ile C#'tan satır üret (makineye bağlı değerleri sabit girdiyle ver), Rust testi birebir eşlesin. C# testlerindeki durumları da taşı: `DestekTests`, `TanilamaTests`, `ElleDenetimTests`, `CiktiDogrulamaTests`, `ShrinkRequestTests`. Testler gerçek `%APPDATA%`'ya yazmasın.

Raporda her madde için C# dosya:satır, Rust dosya:satır, onu sınayan test ve denenmeyen tablosu olsun. Arayüzün çağıracağı işlevleri `docs/olcumler/rust-destek-ve-gunluk.md` içine kısa bir tabloyla yaz. Teslimden önce değişikliğini bir kez baştan oku. `cargo fmt --all --check` ve `cargo clippy --locked --workspace --all-targets -- -D warnings` temiz olsun, sonucunu yaz.

### Önceki işte denetimin değiştirdikleri

Koduna dokunulmadı, `rust/v2`'ye birleşti. 200 satır C# ile yeniden karşılaştırıldı, `#[ignore]`'lu gerçek ffmpeg testi bu makinede geçti.

## Kurallar

1. Plan "yok" değilse önce özeti sına: `node "C:/Users/Administrator/.claude/plugins/cache/teknesyum/teknesyum-core/0.98.1/scripts/is.js" ozet "C:\Users\Administrator\Desktop\Projeler\VidShrink\.claude\worktrees\codex-kayit-ses\docs\isler\2026-12-31-destek-gunluk\plan.md"`. Yukarıdakiyle aynı değilse işe başlama.
2. `git status` çıktısında Yazılacak alanında senin yapmadığın değişiklik varsa işe başlama.
3. Yalnız Yazılacak alanına ve rapora yaz. Commit atma.
4. Raporun ilk satırı `Durum: BİTTİ` ya da `Durum: TAKILDI` olsun. Altına kabul komutunun ham çıktısını, plandan sapmaları ve açık soruları yaz.
