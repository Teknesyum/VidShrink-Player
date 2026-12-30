# Kaydedici ekran hesapları

DXGI listesi FFmpeg'in varsayılan D3D11 aygıtıyla aynı bağdaştırıcının bağlı ve döndürülmemiş çıkışlarını taşır. Liste elenen çıkışlardan sonraki sıra numaralarını korur. Windows masaüstü değiştiğinde sorguyu yeniden çalıştır. HDR10 renk uzayında taranan çıkışta Windows'un SDR içerik beyazı okunur. Okunamadığında HDR kaydının hesap tarafı 203 nit varsayımını kullanır.

Bölge düzenleme fiziksel piksel kullanır. Ekran ve pencere dikdörtgenlerini arayüz hazırlar. Yapışma, en yakın kenarda eşit uzaklık varsa ilk hedefi ve taşıma ekseninde ilk kenarı seçer. Çift boyuta indirme ve oran kilidi C#'taki sırada uygulanır.

Zamanlama, yerel duvar saatinin 100 ns biriminde 0001-01-01'den sayılan değerleriyle çalışır. Zamanlayıcı, uyku ve yaz saati geçişinde geri/ileri hareket eden saati kendisi okumaz. Arayüz tekrar sorgularken aynı duvar saati biçimini kullanır ve işlenmiş oluşumu ayarlar. Tarih aralığı dışına taşan sonuç `None` olur.

## C# karşılaştırması

`kaydedici-ekranlar.jsonl` derlenmiş C# uygulamasındaki hesaplardan üretilir.

```powershell
dotnet build src/VidShrink.App/VidShrink.App.csproj --artifacts-path .calisma/codex-kayit-ekranlar/dotnet
$env:VIDSHRINK_ORACLE_APP = (Resolve-Path '.calisma/codex-kayit-ekranlar/dotnet/bin/VidShrink.App/debug/VidShrinkPlayer.App.dll').Path
dotnet run --project tools/VidShrink.CevapAnahtari --artifacts-path .calisma/codex-kayit-ekranlar/dotnet -- rust/crates/vidshrink-recorder/tests/veri kaydedici-ekranlar
cargo test --locked --manifest-path rust/Cargo.toml -p vidshrink-recorder --test ekranlar -- --nocapture
```

Win32 denemesi mevcut masaüstüne salt okunur sorgu yapar. Uygun DXGI çıkışı veya okunabilen HDR beyaz düzeyi bulunamazsa ilgili deneme `SKIPPED` bildirir.
