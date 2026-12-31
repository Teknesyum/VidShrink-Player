Kök: C:\Users\Administrator\Desktop\Projeler\VidShrink\.claude\worktrees\codex-kayit-ses
Plan: yok
Taban: 465cc72f7
Yazılacak: rust/crates/vidshrink-core, rust/crates/vidshrink-ffmpeg, rust/Cargo.lock, tools/VidShrink.CevapAnahtari/Renk.cs, tools/VidShrink.CevapAnahtari/Program.cs, docs/olcumler/rust-renk-paylasim.md
Kabul: cargo test --locked --manifest-path rust/Cargo.toml -p vidshrink-core -p vidshrink-ffmpeg
Boy: orta
Limit: okundu 2026-12-31 13:10
Rapor: C:\Users\Administrator\Desktop\Projeler\VidShrink\.claude\worktrees\codex-kayit-ses\docs\isler\2026-12-31-renk-paylasim\rapor-01-codex.md

## Görev

Amaç: Rust'ta karşılığı olmayan son dört C# parçasını taşımak. Önce Rust'ta ara; varsa yeniden yazma, raporda dosya:satır ver. Arayüze dokunma. Sırayla yap; her maddeden sonra limitine bak, azaldıysa bitirdiğin maddede dur ve kalanı yaz.

1. **Doygunluk.** `src/VidShrink.Core/Saturation.cs` → `vidshrink-core`. Çağıranlar: `PlanCalculator.cs`, `EncodeRunner.cs`. Rust'ta aynı yerlere bağla, bağlıysa göster.
2. **Ölçerek arama örnekleyicisi.** `src/VidShrink.Ffmpeg/QualitySearchSampler.cs` → `vidshrink-ffmpeg`. Kararı Rust'taki mevcut kalite araması versin, ikinci bir arama yazma. Çağıran örneği: `src/VidShrink.App/MainWindow.OlcerekArama.cs`.
3. **Renk yoklaması.** `src/VidShrink.Ffmpeg/ColorProbe.cs` ve onu kullanan `EditorView.Eslesme.cs` içindeki arayüzsüz hesap.
4. **Paylaşım hedefleri.** `src/VidShrink.Core/Share/ShareTargets.cs` → `vidshrink-core`. Ağ isteği atma, dosya gönderme; yalnız kararlar ve metin.

`vidshrink-core` dosya ve süreç açmaz. Karşılaştırma satırlarını `tools/VidShrink.CevapAnahtari/Renk.cs` C#'tan üretsin, Rust testi birebir eşlesin. `SaturationTests`, `RenkEslemeTests`, `OlcerekAramaTests` içindeki arayüzsüz durumları da taşı.

Raporda her madde için C# dosya:satır, Rust dosya:satır, sınayan test ve denenmeyen tablosu olsun. Arayüzün çağıracağı işlevleri `docs/olcumler/rust-renk-paylasim.md` içine kısa tabloyla yaz. `cargo fmt --all --check` ve `cargo clippy --locked --workspace --all-targets -- -D warnings` temiz olsun.

Derleme çıktısını yalnız `rust/target` içine yaz, ikinci bir target klasörü açma: geçen iş 10 GB bıraktı.

### Önceki işte denetimin değiştirdikleri

İşin `rust/v2`'ye birleşti. Destek özetindeki kültür Windows'ta boş çıkıyordu, sistemden okunuyor. Komut satırı başlık hataları ham `error.*` anahtarı yazıyordu, Türkçe cümle oldu. Bildirdiğin OS 32 kilidi birleştirmeyi engellemedi; ayrı test klasörü yeterli bulundu.

## Kurallar

1. Plan "yok" değilse önce özeti sına: `node "C:/Users/Administrator/.claude/plugins/cache/teknesyum/teknesyum-core/0.98.2/scripts/is.js" ozet "C:\Users\Administrator\Desktop\Projeler\VidShrink\.claude\worktrees\codex-kayit-ses\docs\isler\2026-12-31-renk-paylasim\plan.md"`. Yukarıdakiyle aynı değilse işe başlama.
2. `git status` çıktısında Yazılacak alanında senin yapmadığın değişiklik varsa işe başlama.
3. Yalnız Yazılacak alanına ve rapora yaz. Commit atma.
4. Raporun ilk satırı `Durum: BİTTİ` ya da `Durum: TAKILDI` olsun. Altına kabul komutunun ham çıktısını, plandan sapmaları ve açık soruları yaz.
