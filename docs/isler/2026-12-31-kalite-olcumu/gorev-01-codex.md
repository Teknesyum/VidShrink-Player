Kök: C:\Users\Administrator\Desktop\Projeler\VidShrink\.claude\worktrees\codex-kayit-ses
Plan: yok
Taban: ef7e5e3f3
Yazılacak: rust/crates/vidshrink-core, rust/crates/vidshrink-ffmpeg, rust/Cargo.lock, tools/VidShrink.CevapAnahtari/Kalite.cs, tools/VidShrink.CevapAnahtari/Program.cs, docs/olcumler/rust-kalite-olcumu.md
Kabul: cargo test --locked --manifest-path rust/Cargo.toml -p vidshrink-core -p vidshrink-ffmpeg -p vidshrink-cli
Boy: büyük
Rapor: C:\Users\Administrator\Desktop\Projeler\VidShrink\.claude\worktrees\codex-kayit-ses\docs\isler\2026-12-31-kalite-olcumu\rapor-01-codex.md

## Görev

Amaç: kalite ölçümünü ve başarım yoklamasını C#'tan Rust'a taşımak. Bu iş için `vidshrink-core` ve `vidshrink-ffmpeg` içinde yalnız aşağıdaki yeni dosyalar senin; var olan dosyalarda yalnız `mod`/`pub use` satırı ekle. Var olan bir dosyada davranış değişikliği gerekiyorsa yapma, raporda iste.

Önce Rust'ta karşılığı var mı ara; varsa yeniden yazma, raporda söyle. Sırayla yap. Her maddeden sonra limitine bak; azaldıysa bitirdiğin maddede dur, kalanı raporda söyle.

1. **Arama.** `src/VidShrink.Core/BracketSearch.cs`, `MeasuredQualitySearch.cs` → `vidshrink-core/src/engine/quality_search.rs`.
2. **Kalite ölçer.** `src/VidShrink.Ffmpeg/QualityMeter.cs`, `OutputQualityCheck.cs` → `vidshrink-ffmpeg/src/quality.rs`. Argüman üretimi ve çıktı okuma saf işlev olsun; süreç çağrısı iptal edilebilsin, stderr sürekli boşaltılsın.
3. **Tavan koruması.** `src/VidShrink.Core/CeilingGuard.cs` → `vidshrink-core/src/engine/ceiling_guard.rs`. Koşucuya bağlama, bağlanacak yeri raporda söyle.
4. **Donanım hükmü.** `src/VidShrink.Core/HardwareVerdict.cs` → `vidshrink-core/src/engine/hardware_verdict.rs`.
5. **Başarım yoklaması.** `src/VidShrink.Core/PerformanceCheck.cs` → `vidshrink-core/src/engine/performance.rs`; `src/VidShrink.Ffmpeg/PerformanceProbe.cs` → `vidshrink-ffmpeg/src/performance_probe.rs`.

Karşılaştırma: `tools/VidShrink.CevapAnahtari/Kalite.cs` ile C#'tan satır üret, Rust testi birebir eşlesin. İlgili C# testlerindeki durumları da taşı: `OlcerekAramaTests`, `QualityMeterTests`, `VmafPoolingTests`, `OutputQualityCheckTests`, `CeilingGuardTests`, `HardwareVerdictTests`, `PerformanceCheckTests`.

Bu makinede gerçek başarım yoklamasını ve stres testini koşma; sahte süreç çıktısıyla sına. Kalite ölçümünü gerçek ffmpeg ile en çok birkaç saniyelik bir klipte dene, `#[ignore]` ile işaretle. VMAF sürümünün sabit puan farkı var; değişik ffmpeg sürümlerinin puanlarını karşılaştırma. Geçici dosya adları C#'takiyle aynı ön ekte kalsın ve iş bitince silinsin.

Raporda her madde için C# dosya:satır, Rust dosya:satır, onu sınayan test ve denenmeyen tablosu olsun. Arayüzün çağıracağı işlevleri `docs/olcumler/rust-kalite-olcumu.md` içine kısa bir tabloyla yaz. Teslimden önce değişikliğini bir kez baştan oku. `cargo fmt --all --check` ve `cargo clippy --locked --workspace --all-targets -- -D warnings` temiz olsun, sonucunu yaz.

### Önceki işte denetimin değiştirdikleri

Koduna dokunulmadı, `rust/v2`'ye birleşti. Arayüzdeki boş ekran listesi artık senin `enumerate_dda_outputs` çağrını kullanıyor.

## Kurallar

1. Plan "yok" değilse önce özeti sına: `node "C:/Users/Administrator/.claude/plugins/cache/teknesyum/teknesyum-core/0.98.1/scripts/is.js" ozet "C:\Users\Administrator\Desktop\Projeler\VidShrink\.claude\worktrees\codex-kayit-ses\docs\isler\2026-12-31-kalite-olcumu\plan.md"`. Yukarıdakiyle aynı değilse işe başlama.
2. `git status` çıktısında Yazılacak alanında senin yapmadığın değişiklik varsa işe başlama.
3. Yalnız Yazılacak alanına ve rapora yaz. Commit atma.
4. Raporun ilk satırı `Durum: BİTTİ` ya da `Durum: TAKILDI` olsun. Altına kabul komutunun ham çıktısını, plandan sapmaları ve açık soruları yaz.
