Kök: C:\Users\Administrator\Desktop\Projeler\VidShrink\.claude\worktrees\codex-kayit-ses
Plan: yok
Taban: 8bb8c847a
Yazılacak: rust/crates/vidshrink-recorder, rust/Cargo.lock, rust/Cargo.toml, tools/VidShrink.CevapAnahtari/Kaydedici*.cs, tools/VidShrink.CevapAnahtari/Program.cs, docs/olcumler/rust-kaydedici-*
Kabul: cargo test --locked --manifest-path rust/Cargo.toml -p vidshrink-recorder
Boy: orta
Rapor: C:\Users\Administrator\Desktop\Projeler\VidShrink\.claude\worktrees\codex-kayit-ses\docs\isler\2026-12-30-kayit-ekranlar\rapor-01-codex.md

## Görev

Yardımcı parçaların denetlendi, işlendi ve Kaydedici sekmesiyle birleşti. Bu dal o birleşimin üstünde. Denetimde değişen sonda.

Amaç: kaydedicinin kalan ekran mantığını `vidshrink-recorder` içine taşımak. Pencere çizimi yok, yalnız hesap ve Win32. Cevap anahtarı C#: `src/VidShrink.App/Recorder`.

Sırayla yap; limitin azalırsa bitirdiğin maddede dur, kalanı raporda söyle. İlk iki madde önce bitsin, Antigravity'nin sonraki işi onları bekliyor.

1. **Hata türü.** `arguments::validate` hatası arayüzün metne bakmadan ayırabileceği bir tür döndürsün; görünen İngilizce metin değişmesin. `CameraMode` için `PartialEq` ekle.
2. **DXGI çıkış listesi.** `DdaOutputs.cs`: ekran tanıtıcısından bağdaştırıcı ve çıkış sırası. Uygulamadaki `enumerate_dda_outputs()` bugün boş dönüyor, onun yerine geçecek çağrıyı ver.
3. **Bölge düzenleme ve yapışma.** `RegionEdit.cs`, `RegionDraw.cs`, `RegionSnap.cs`: tutamaç, taşıma, oran kilidi, kenara ve pencereye yapışma. Saf hesap, C# ile satır satır karşılaştırma verisi üret.
4. **SDR beyaz düzeyi.** `SdrWhiteLevel.cs`; HDR kayıt yolunun beklediği değer.
5. **Zamanlanmış kayıt.** `RecorderSchedule.cs`. Saat dışarıdan verilsin.

`docs/olcumler/rust-kaydedici-arayuz.md` tablosunu yeni çağrılarla güncelle.

Bu görevde yok: uygulama sandığı, pencereler, mini şerit, çizim. `vidshrink-app` içine yazma, Antigravity orada çalışıyor. 1. madde uygulamanın derlenmesini bozmasın; bozacaksa eski çağrıyı da koru.

Testler: C# ile karşılaştırma verisi (3 ve 5), ekran yoksa atlanan yerel DXGI listesi, hata türleri. Ekran çözünürlüğünü, HDR ayarını ya da ekran kartı sürücüsünü değiştiren test yok. Stres testi yok.

Raporda denetimi kısaltan bir tablo olsun: her madde için C# dosya:satır, Rust dosya:satır, onu sınayan test, denenmeyen. Tesliminden önce kendi değişikliğini bir kez baştan oku; veri kaybı, arayüzü bekletme ve kapanışta açık kalan kaynak ara, bulduğunu düzelt ve rapora yaz.

Teslimden önce `cargo fmt --all --check` ve `cargo clippy --locked --workspace --all-targets -- -D warnings` temiz olsun, sonucunu rapora yaz.

### Önceki işte denetimin değiştirdikleri

- `message_worker::pump` 10 ms uyuyup iletilere bakıyordu. Düşük seviye fare kancasında bu, kayıt sürerken farenin bütün sistemde gecikmesi demek. Artık `MsgWaitForMultipleObjectsEx` ile girdi gelince hemen uyanıyor.

## Kurallar

1. Plan "yok" değilse önce özeti sına: `node "C:/Users/Administrator/.claude/plugins/cache/teknesyum/teknesyum-core/0.97.0/scripts/is.js" ozet "C:\Users\Administrator\Desktop\Projeler\VidShrink\.claude\worktrees\codex-kayit-ses\docs\isler\2026-12-30-kayit-ekranlar\plan.md"`. Yukarıdakiyle aynı değilse işe başlama.
2. `git status` çıktısında Yazılacak alanında senin yapmadığın değişiklik varsa işe başlama.
3. Yalnız Yazılacak alanına ve rapora yaz. Commit atma.
4. Raporun ilk satırı `Durum: BİTTİ` ya da `Durum: TAKILDI` olsun. Altına kabul komutunun ham çıktısını, plandan sapmaları ve açık soruları yaz.
