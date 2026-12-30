Kök: C:\Users\Administrator\Desktop\Projeler\VidShrink\.claude\worktrees\ag-duzenleyici
Plan: yok
Taban: ef7e5e3f3
Yazılacak: rust/crates/vidshrink-app, rust/crates/vidshrink-ui, rust/crates/vidshrink-locales/metinler, rust/Cargo.lock, docs/olcumler/rust-gpui-kaydedici.md
Kabul: cargo test --locked --manifest-path rust/Cargo.toml -p vidshrink-app -p vidshrink-ui -p vidshrink-mpv -p vidshrink-locales -p vidshrink-cli
Boy: büyük
Rapor: C:\Users\Administrator\Desktop\Projeler\VidShrink\.claude\worktrees\ag-duzenleyici\docs\isler\2026-12-31-kaydedici-cizim\rapor-01-antigravity.md

## Görev

Amaç: Kaydedici sekmesinin kalan parçalarını bitirmek. Cevap anahtarı `src/VidShrink.App/Recorder`, çağrı tabloları `docs/olcumler/rust-kaydedici-arayuz.md` ve `docs/olcumler/rust-kaydedici-ekranlar.md`. Karşılığı olan metin için yeni anahtar açma.

Sırayla yap. Her maddeden sonra limitine bak; azaldıysa bitirdiğin maddede dur, kalanı raporda söyle.

1. **Denetimden kalan iki şüphe.** Önce doğrula, doğruysa testle düzelt. (a) Bas-konuş `reset()` yalnız girdi kancası açıkken koşuyor (`app/recorder_tab.rs`, `poll_recorder_auxiliary_windows`); tıklama ve tuş gösterimi kapalıyken kayıt bitince durum açık kalabilir. (b) `prompter_mirror` ayarı okunuyor, prompter penceresinden geri yazılmıyor olabilir.
2. **Hata türleri.** `validation::validate` artık `ValidationKind` ve `DimensionTarget` veriyor; arayüz metne göre değil türe göre çevirsin.
3. **Bölge düzenleyici.** `RecorderRegionEditor.axaml.cs` ve `RecorderRegionPicker*.cs`: tutamaçla boyutlandırma, taşıma, klavyeyle ince ayar, pencereye yapışma, dondurulmuş görüntü. Hesap `vidshrink_recorder::region` ve `region::snap` içinde hazır, yeniden yazma.
4. **Zamanlanmış kayıt.** `RecorderSchedule.cs`; hesap `vidshrink_recorder::schedule`.
5. **SDR beyaz düzeyi.** HDR ekranda `displays::sdr_white_level` değeri kayda gitsin.
6. **Ekrana çizim.** `RecorderSketch*.cs`, `SketchArea.cs`, `RecorderView.Cizim.cs`. Çizim kayda girer, araç çubuğu girmez.
7. **Büyüteç.** `RecorderMagnifier.cs`.

`displays::enumerate_dda_outputs()` arayüz iş parçacığında çağrılıyor (`app/recorder_tab.rs` ve `app.rs`); aygıt listesi gibi arka planda koşsun.

`vidshrink-recorder`, `-core` ve `-ffmpeg` sandıklarına yazma; eksik çağrıyı raporda iste. Yeni bağımlılık ekleme, gerekiyorsa raporda sor. Gerçek kancayı, gerçek simge gizlemeyi testte açma. Stres testi yok.

Raporda her madde için C# dosya:satır, Rust dosya:satır, onu sınayan test ve denenmeyen tablosu olsun. Teslimden önce değişikliğini bir kez baştan oku: veri kaybı, arayüzü bekletme, kapanışta açık kalan pencere ya da kaynak. `cargo fmt --all --check` ve `cargo clippy --locked --workspace --all-targets -- -D warnings` temiz olsun, sonucunu yaz.

### Önceki işte denetimin değiştirdikleri

- `RecorderWorker::start` durumu hemen değiştirmediği için girdi katmanı ilk turda kapanabiliyor, kayıt iki kez başlatılabiliyordu. `RecorderSnapshot::starting` eklendi; boşta mı diye bakan her yer onu da saymalı.
- Kısayolla başlatma hatası yutuluyordu, artık `show_osd` ile görünüyor.
- `recorder_targets::enumerate_dda_outputs` boş liste dönüyordu, artık Codex'in gerçek taraması.

## Kurallar

1. Plan "yok" değilse önce özeti sına: `node "C:/Users/Administrator/.claude/plugins/cache/teknesyum/teknesyum-core/0.98.1/scripts/is.js" ozet "C:\Users\Administrator\Desktop\Projeler\VidShrink\.claude\worktrees\ag-duzenleyici\docs\isler\2026-12-31-kaydedici-cizim\plan.md"`. Yukarıdakiyle aynı değilse işe başlama.
2. `git status` çıktısında Yazılacak alanında senin yapmadığın değişiklik varsa işe başlama.
3. Yalnız Yazılacak alanına ve rapora yaz. Commit atma.
4. Raporun ilk satırı `Durum: BİTTİ` ya da `Durum: TAKILDI` olsun. Altına kabul komutunun ham çıktısını, plandan sapmaları ve açık soruları yaz.
