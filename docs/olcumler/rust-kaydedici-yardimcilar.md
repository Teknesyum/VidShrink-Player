# Kaydedici yardımcıları

Uygulama sesi seçicisi, etkin çıkış aygıtlarının WASAPI oturumlarını sorgular. Sistem sesleri ve süreci kapanmış oturumlar elenir. Arayüz listesi kendi sürecini çıkarır, etkin olmayan uygulama oturumlarını ve hatırlanan seçimi korur. Windows 10 yapı 19041 öncesinde yer tutucu ve destek bilgisi gösterilebilir.

Windows dışındaki sistemlerde uygulama oturumu sorgusu boş liste verir. Windows masaüstü işlemleri ve canlı seviye okuyucusu `Unsupported` döndürür.

Seviye okuyucu ayrı bir FFmpeg sürecinde 8 kHz, mono s16le üretir. Her 200 örnekte tepe ölçülür ve tutma hesabı ilerletilir. Arayüz en yeni ölçümü alır ve yumuşatmayı kendi kare zamanıyla uygular.

Windows kısayol işçisi kaydedilemeyen bağları döndürür ve kapanışta kayıtları kaldırır. Giriş işçisi tıklama, son imleç konumu ve tuş başlığı sağlar. `ShortcutsOnly` kipinde düz yazı ve yalnız Shift ile yazılan metin başlığa dönüşmez. `All` kipi C#'taki gibi düz tuşları da gösterebilir. Gizli alanı Win32 üzerinden tanıyan ayrı bir algılayıcı yoktur. Tuş başlıkları ve tıklamalar bellek içindeki sınırlı kuyrukta kalır.

Masaüstü simgeleri için işaret dosyası gizleme çağrısından önce oluşturulur. Normal bitişte veya iptalde koruyucu simgeleri geri getirir. Uygulama aniden kapanırsa işaret sonraki açılışta `recover_icons` tarafından işlenir. Explorer geçici olarak yoksa, işaret geri yükleme yeniden denenebilsin diye kalır. Başlangıç kurtarmasını tek uygulama örneği kesinleştikten sonra çalıştır.

## C# karşılaştırması

`kaydedici-yardimcilari.jsonl` C# uygulaması ve çekirdeğiyle üretilir. Küme, WASAPI liste birleşimini, kısayol varsayılanlarını, ayar okumasını, tuş başlığını ve ses seviyesinin saf hesaplarını içerir. Uygulama türleri iç erişimli olduğu için üretici derlenmiş uygulamayı yansıma ile çağırır. Üretim çalışma ağacının kökünden yapılır.

```powershell
dotnet build src/VidShrink.App/VidShrink.App.csproj --artifacts-path .calisma/codex-kayit-yardimcilari/dotnet
$env:VIDSHRINK_ORACLE_APP = (Resolve-Path '.calisma/codex-kayit-yardimcilari/dotnet/bin/VidShrink.App/debug/VidShrinkPlayer.App.dll').Path
dotnet run --project tools/VidShrink.CevapAnahtari --artifacts-path .calisma/codex-kayit-yardimcilari/dotnet -- rust/crates/vidshrink-recorder/tests/veri kaydedici-yardimcilari
```

Windows işçi ömrü ve gerçek WASAPI sorgusu için etkileşimli bir masaüstünde `VIDSHRINK_RECORDER_DESKTOP=1` ile `windows_desktop_worker_lifetimes` testini çalıştır. Bu değişken yoksa test `SKIPPED` yazar. Masaüstü simgelerinin sahiplik ve çökmeden sonra geri yükleme hesabı sahte Explorer ile sınanır.
