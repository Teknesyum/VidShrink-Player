# Rust kaydedici komut eşliği

`codex/kaydedici` dalı, `origin/claude/ekip` üzerindeki `01f122796` commit'inden ayrıldı. Kaynak ve cevap anahtarı commit'i `b32fadf59`, üreteç kaydı `4fdddc9db`, CI'a gönderilen kod commit'i `49580ef79`.

## Taşınan hesaplar

`vidshrink-recorder`, `RecorderArguments`, `AudioCaptureArguments` ve `RecorderAutoPlan` davranışlarını taşır. Ekran, pencere, bölge ve kamera girdileri, yalnız ses, HDR ve ton eşleme, gizlilik maskeleri, kamera bindirmesi, önizleme, tek kare ve remux komutları, kayıt limitleri ve otomatik aday sırası dahildir. Bölme limitleri işaretli 100 ns tick ile hesaplanır. Dizin ve dosya adı hesabı girdilerini ve çakışma sonucunu çağırandan alır.

Platform türü, kodlayıcı argümanları, GIF kare hızı sınırı, SVT-AV1 HDR metadata dönüşümü ve sayı yardımcıları `vidshrink-core` üzerinden kullanılır. Kaydedici sandığının `vidshrink-ffmpeg` bağımlılığı yoktur.

## Cevap anahtarı

`kaydedici.jsonl` içindeki **970/970** satır eşleşti. 508 satır komut ve doğrulamayı, 216 satır ses seçimini ve filtre grafiğini, 120 satır otomatik adayları, 49 satır bölme hesabını karşılaştırır. Kalan 77 satır kodlayıcı sözlüklerini, bütçeyi, yol ve görüntü geometrisini, piksel biçimini, ton eşleme ve bayt sınırlarını karşılaştırır. Komut ve filtre dizileri öğe ve sıra bazında, JSON nesneleri alan bazında ve sayılar toleranssız karşılaştırılır. Windows, macOS ve Linux dalları aynı C# üretecine platform girdisi olarak verildi.

Windows üzerinde .NET 8 ile anahtarı yeniden üretmek için aşağıdaki komut depo kökünde çalıştırılır.

```powershell
dotnet run --project tools/VidShrink.CevapAnahtari --artifacts-path .calisma/codex-kaydedici/dotnet -- rust/crates/vidshrink-recorder/tests/veri kaydedici
```

İkinci üretim aynı UTF-8 baytlarını verdi. Windows .NET 8'de `Megabayt.Tavan(1e13)` işaretli 64 bit sınırını aştığında `long.MinValue` üretiyor. Rust'ta bu sınır da cevap anahtarına uyuyor.

## Kasıtlı bozmalar

Her satır tek geçici kaynak değişikliğiyle ölçüldü. Değişiklikler özgün dosya baytları geri yazılarak kaldırıldı. Altı koşunun tamamı eşlik testiyle yakalandı.

| Değişiklik | Farklı satır |
| --- | ---: |
| `FpsFor` yenileme toleransı 0,5 yerine 0 | 15 |
| Matroska küme süresi 500 yerine 501 | 124 |
| `amix` geçiş değeri 0 yerine 1 | 40 |
| macOS bölge yerelleştirmesinde ekranın x konumunu çıkarma yerine toplama | 1 |
| HDR koordinat çarpanı 50.000 yerine 49.999 | 13 |
| Geçerli en yüksek kayıt hızı 240 yerine 239 | 6 |

## C# cevap anahtarında kapsanmayan dallar

- C# null korumaları ve bilinmeyen enum değerleri için `Input`, `CameraInput`, `WebcamErrors`, `AudioCaptureArguments.Build` ve `InputArguments` dalları. Rust'ta istek referansları ve enum değerleri türle sınırlandırılır. `RecorderAutoPlan.CodecFor(null)` karşılığı boş dilimdir.
- `BuildSnapshot` içindeki boş resim yolu ve `BuildFrameGrab` içindeki boş ham kare yolu. `SiblingTarget`, `RecoveryTarget` ve `ContainerOf` için sürücü kökü, UNC ve çoklu ayırıcı içeren yollar.
- `RegionForScreen` içinde yinelenen indis, `ClippedWindow` içinde tek piksele düşen kesişim, `MaskSpan` içinde iki pikselin altındaki kare ve `RecorderLayout.Union` içinde geçerli ekran bulunmaması.
- `HdrStatic` içinde NaN veya sonsuz koordinat ve parlaklık, `ReadSdrWhite` içinde bildirilen 80 nit altı değer, `HdrProfile` içinde zaten `high422` veya `high444` olan profil, `HdrSdrChain` içinde sonsuz beyaz seviyesi veya tepe parlaklığı. `SdrWhiteAssumedLogLine` sabit metni ayrıca karşılaştırılmadı.
- `AudioCaptureArguments.FilterChain` ve `Build` içinde sonlu olmayan kazanç, `Verify` içinde Unicode cihaz adlarının tüm büyük/küçük harf eşlemeleri, `LoopbackAudio.Uses` içinde boş uygulama son ekli boru belirteci.
- `RecorderArguments.RateControlArgs` içinde NaN ve sonsuz kalite, `LimitErrors` içinde NaN ve sonsuz boyut sınırı, `ForSegment` ve `NaturalExitContinues` içinde `TimeSpan` çıkarma taşması. `RecorderBudget.From` için NaN, sonsuz değer ve 32 bit taşma.
- `CameraMode` türünden komut üretiminde kullanılan `IsValid`, `Size` ve `FrameRateArgument` taşındı. `Rate`, `ToString` ve `Parse` kamera modu metnini gösterme veya okuma işlemleridir.

Claude tarafındaki çekirdekte `sayi::bicim` ile `codec::quality_args` sonlu olmayan değerlerde .NET'in `NaN` ve `Infinity` metinlerini üretebilmeli. Sınır dışı ses kazancı hata metninin bütün `double` değerlerinde birebir eşliği için .NET invariant genel sayı biçimi de ortak yardımcıya eklenmeli. Kaydedici bu turda sabit nokta biçimleri için mevcut `sayi` işlevlerini kullanıyor.

## Doğrulama ve sınırlar

- Yerelde `cargo fmt --all --check`, `cargo clippy --locked --workspace --all-targets -- -D warnings` ve `cargo test --locked --workspace` geçti.
- İyileştirilmiş derlemede `cargo test --locked --release -p vidshrink-recorder` da geçti.
- `49580ef79` için Rust CI yeşil. `windows` ve `core-linux` işleri geçti. [Rust CI](https://github.com/Teknesyum/VidShrink-Player/actions/runs/52301251044)
- İlk C# CI koşusunda `OluUyeTests.OluOzellikYuzeyiPimlenenKume` düştü. Üretecin `RecorderMachine.CpuCores` alanını okuması testteki kullanım sınıflandırmasını değiştirdi. Üreteç aynı sabit girdiyi doğrudan yazacak şekilde düzeltildi. JSONL baytları aynı kaldı. Düzeltme `b1dfa8bd2` commit'inde. İlgili iki C# testi yerelde geçti ve `ana-o2` CI işi yeşile döndü. [İlk C# CI işi](https://github.com/Teknesyum/VidShrink-Player/actions/runs/52301251053/job/161748429246)
- Son kod commit’i `b1dfa8bd2` için C# CI’ın 17 işinin tamamı geçti. Bu commit’in Rust ağacı, Rust CI’ın doğruladığı `49580ef79` ile aynı. [C# CI](https://github.com/Teknesyum/VidShrink-Player/actions/runs/52303504332)
- Gerçek kayıt oturumu, aygıt listeleme, anında tekrar, gerçek HDR yakalama, sürücü sıfırlama, tam C# süiti ve stres testi yerelde denenmedi. Kaydedici testi ffmpeg çalıştırmadan komut dizilerini karşılaştırır.
