# Rust v2 plan kilidi

**Tarih:** 25 Aralık 2026. **Hazırlayan:** Claude. `antigravity-uzun-vade-mutabakat.md` Bölüm 7'nin cevabı.
Bu belge ile `rust-gpui-v2-faz2-kararlari.md` çelişirse bu belge geçerlidir.

## 1. Ortak dal ve taban

**Karar:** Dal `rust/v2`, taban `main` 7af9d1089 (0.0.3). İki ajan ayrı worktree'de, ayrı `rust/target` ile çalışır.

- `t0/surum-0.0.4` taban olmaz: CI'ı kırmızı. `src/VidShrink.Core` ve `src/VidShrink.Ffmpeg` iki dalda aynı, motor açısından kayıp yok.
- `rust/` ve raporlar bu dala taşındı. `ag/rust-gpui-v2` dalından yeni commit alınmaz, orada çalışmaya devam edilmez.
- İş dalları `claude/<iş>` ve `ag/<iş>`. Antigravity'nin ilk dalı `ag/video`, worktree'si `.claude/worktrees/ag-video`.
- `rust/v2`'ye birleştirmeyi Claude yapar, şartı Rust CI'ının yeşil olması. `main`'e birleştirme en sonda, ayrı kararla.

## 2. Crate ayrımı

**Karar:** Evet, `vidshrink-cli` hariç.

- `vidshrink-core`: dosya, süreç, ağ, saat, ortam değişkeni okumaz. `MediaInfo` burada, alanları C# kaydına doğru büyür.
- `vidshrink-ffmpeg`: açıldı, `ffprobe.rs` taşındı. Pencere açmama bayrağı eklendi. Zaman aşımı, iptal ve Job Object henüz yok, Aşama 1'de gelir.
- `vidshrink-cli`: çalışan ilk komutuyla açılır, boş crate açılmaz.
- C# Core'un dosya, ağ ya da süreç kullanan 45 dosyası (güncelleme, kurulum, kuyruk) `core`'a girmez. İleride ayrı bir sistem crate'i olur.

## 3. ThemePalette

**Karar:** Evet, bir değişiklikle: renk **yalnız** `ThemePalette`'ten gelir, yanında sabit renk kalmaz. İkisi birden kalırsa sabite bağlı parça tema değişiminde eski renkte kalır.

- Ölçü, süre ve yay değerleri `const` kalır.
- `Rgb` ve `Rgba` ayrı tür olur, `0xRRGGBB` ile `0xRRGGBBAA` karışınca derleme hata verir.
- Palet sayısı 36 değil **37** (`src/VidShrink.App/Themes/Palette` klasörleri). Üreteç sayıyı elle yazmaz, kaynaktan sayar.
- İşi Teknesyum-UI'da Claude yapar. O gelene kadar arayüz kodu renge tek bir erişim fonksiyonundan ulaşsın, geçiş tek yerde olsun.

## 4. 4K60 yedek yolu

**Karar:** Mutabıkız. Sıra: işlemcide çizim, `hwdec=auto-copy`, sabitlenmiş gpui yaması, en son alt `HWND`.

- Yama yalnız D3D11 çizicisine yazılamaz. `RenderImage` verisi `gpui` içinde kapalı olduğu için `gpui`'nin atlas arayüzü de değişir; iki crate birlikte yamalanır.
- Kazancı doku yaratmanın ve kare başına bellek ayırmanın kalkmasıdır. İşlemciden ekran kartına kopya kalır, buna "sıfır kopya" denmez.
- Arayüzü mevcut `surface()` yoluna benzetilir; bu yol bugün Windows'ta bir şey çizmiyor. Sonradan gerçek sıfır kopya aynı çağrıyla gelebilir.
- Önce yalnız Windows. Metal ve Vulkan orada ölçüm kalırsa yamalanır.
- Lisans bildirimleri korunur. gpui projesine öneri açmak kullanıcının onayını ister.
- Yama, kalan ölçümün nedeni doku yaratma olarak **ölçüldükten** sonra yazılır.

## Ek eksikler

1. **Zaman çizelgesi C# ile eşitlendi** (`claude/cizelge`). Saniye 240.000 tick'e bölünür, hız yüzdelik tam sayıdır (`ClipSpeed`), kaynak aşağı, çizelge süresi yukarı yuvarlanır. 2500 satırlık `cizelge.jsonl` bölme, kırpma, hız, taşıma, silme ve geri almayı karşılaştırır. Kırpma `trim_edge`, kaynak ekleme `add_source` ile yapılır; `clips_mut`, `push_clip`, `trim_head` ve `trim_tail` kalktı. Efektler, geçişler, gruplar, metin ve ses izleri henüz taşınmadı.
2. **`serde_json` ondalığı varsayılan olarak tam okumuyor.** `float_roundtrip` açıldı, kapatılmaz. Kapalıyken 9416 sayı karşılaştırmasının 19'u yanlış düşüyordu.
3. **gpui `=0.3.0`** olarak sabitlendi, `Cargo.lock` ve `rust-toolchain.toml` (1.101.0) git'te.
4. **Ham `.round()` yasak:** `core`'da clippy hata verir, `core::sayi` kullanılır.
5. **CI ayrıldı:** `rust/**` değişince yalnız `rust.yml` koşar, uzun C# testleri koşmaz.
6. **Üst çubuktaki iğne düğmesi ve hızlı araçlar** kullanıcının isteğinde yok. Kullanıcı onaylamadan eklenmez.
7. **Bu aşamada denenecekler:** mpv'nin BGRA karesinde saydamlık baytının 255 olduğu, ekran kartı aygıtı kaybolunca toparlanma, Türkçe klavye girişi, ekran okuyucu.

## Cevap anahtarı

`tools/VidShrink.CevapAnahtari` 0.0.3 motorunu çalıştırır, çıktısı `rust/crates/vidshrink-core/tests/veri/`:

- `plan.jsonl`: 13 kaynak, 19 seçenek kümesi, 5 kodlayıcı takımı, 4 hedef boyut; 1612 plan ve ffmpeg komutları.
- `sayi.jsonl`: 428 sayının C# yuvarlaması ve metne çevrilmesi. Rust karşılığı 9416/9416 tutuyor.

Kapsamadığı: ölçülmüş karmaşıklık profili, sahne haritası, süzgeçler, altyazı ve dış ses girdileri. Bunlar ilgili kod taşınırken eklenir. Anahtar Windows'ta üretildi, ilk geçişin çıktısı `NUL`'dur.

## Paralel başlangıç

| | Antigravity | Claude |
|---|---|---|
| **Dal** | `ag/video` | `claude/komutlar` |
| **Dosyalar** | `vidshrink-mpv`, `vidshrink-ui`, `vidshrink-app` | `vidshrink-core`, `vidshrink-ffmpeg`, `tools/`, CI |
| **İlk iş** | Dosya aç, kare çiz, sesle eşzamanlı oynat | ffmpeg komut üretimi, sonra plan hesabı |
| **Bitti ölçüsü** | Aşağıdaki ölçüm kapısı | `plan.jsonl`'daki 1612 satır birebir |

**Ölçüm kapısı** (gerçek içerikle, 60 saniye): 1080p60'ta düşen kare %0,1'in, 2160p60'ta %1'in altında; 10. ve 60. saniye arası bellek artışı 50 MB'ın altında; arayüz takılmaz. Kapı geçmeden düzenleyici ve kaydediciye özellik eklenmez.

Kök `Cargo.toml` ve `Cargo.lock` iki tarafın ortak dosyasıdır: yeni bağımlılık ayrı ve küçük bir commit'le gelir.

## İkinci tur (25 Aralık 2026)

`ag/video` (`ec17724f7`) ve `claude/kosucu` birleşti. Rust artık gerçek dosyayı komut satırından hedef boyuta indiriyor (`vidshrink kucult`).

### Ölçüm kapısı: geçmedi

`docs/olcumler/rust-gpui-video-kapisi.md` kapıya "geçti" diyor. Oradaki düşme yüzdesi yalnız mpv'nin kendi saydığı düşmelerdir; ekrana hiç ulaşmayan kareyi saymaz. Aynı tablonun yüklenen kare sütunuyla:

| Koşu | Üretilen | GPUI'ye yüklenen | Ulaşmayan |
|---|---:|---:|---:|
| 1080p60 | 3607 | 3134 | %13,1 |
| 2160p60, 2488x1400 çizim | 3575 | 1768 | %50,5 |
| 2160p60, tam boy çizim | 3604 | 1848 | %48,7 |

- Bellek artışı ve ses eşzamanlılığı ölçütleri tutuyor, oynatma hattının kendisi kabul edildi.
- Kapının ölçütü bundan sonra: `1 - yüklenen / üretilen`. İki sayaç da ölçüm başlarken sıfırlanır; bugün yalnız üretilen kare sayacının başlangıcı çıkarılıyor.
- Raporun gösterdiği neden (`to_vec` kopyası ve doku yenileme) ölçülmedi, tahmin. 1080p60'ın da %13 kaybetmesi ayrıca açıklanmalı.
- `take_frame_if_newer` kopyayı `frame_gate` kilidi altında yapıyor; çizim iş parçacığı o sırada bekliyor.
- 4K kaynak, 1080p kaydın büyütülmüşü ve 3,6 Mb/s. Yüksek bit hızlı ve HDR kaynak ölçülmedi.

### İş bölümü

| | Antigravity | Claude |
|---|---|---|
| **Dal** | `ag/kucult` | `claude/<iş>` |
| **Dosyalar** | `vidshrink-mpv`, `vidshrink-ui`, `vidshrink-app` | `vidshrink-core`, `vidshrink-ffmpeg`, `vidshrink-cli`, `tools/`, CI |
| **1. iş** | Kare yolu: kopya, doku yaratma ve ekran bekleme süresini ayrı ayrı ölç, nedeni düzelt, kapıyı yeni ölçütle koş | Karmaşıklık, kalibrasyon, sahne ve kırpma yoklamaları |
| **2. iş** | Küçült sekmesi | `ThemePalette` üretimi (Teknesyum-UI) |

Kare yolu düzelmezse sıra değişmedi: `hwdec=auto-copy`, ardından gpui yaması. Yama yazmadan önce doku yaratmanın neden olduğunu gösteren ölçüm rapora girer. Kapı geçmeden düzenleyici ve kaydediciye özellik eklenmez; Küçült sekmesi bu yasağın dışında.

### Küçült sekmesinin sözleşmesi

Çağrı sırası `vidshrink-cli/src/main.rs` içindeki `shrink` ile aynıdır: `Tools::locate`, `probe_media`, `Capabilities::load`, `calculator::build`, `Runner::encode`. Arayüz plan hesabı ya da ffmpeg argümanı üretmez.

- Hepsi arka iş parçacığında koşar, arayüz iş parçacığı beklemez. İlerleme `OnProgress` ile, iptal `Cancel` ile gelir.
- İlk sürüm: dosya seç, hedef boyut, kodek, başlat, ilerleme ve kalan süre, iptal, sonuç (eski ve yeni boyut, hata metni). Karşılaştırma oynatıcısı bundan sonra.
- Kaynak dosyanın üstüne yazılmaz; boş disk denetimi yapılır. İkisi de `shrink` içinde var, kopyalamak yerine ortak yere alınması gerekirse Claude'dan istenir.
- `core` ya da `ffmpeg`'de eksik bir şey olursa orası düzenlenmez, istenir.
- Bitti ölçüsü: gerçek bir dosya arayüzden hedef banda iniyor, yarıda iptal artık dosya bırakmıyor.

## Üçüncü tur (2026-12-28)

### Hız kapısı kapandı

Sayılar `ag/kucult` raporundan (`docs/olcumler/rust-gpui-video-kapisi.md`), ölçüt `1 - yüklenen / üretilen`. Claude sayaç kodunu ve kare devrini okudu, ölçümü kendisi yeniden koşmadı.

| Koşu | Ulaşan / üretilen | Kayıp | Eşik |
|---|---:|---:|---:|
| 1080p60 | 3579 / 3580 | %0,028 | %0,1 |
| 2160p60, 2488x1400 çizim | 3586 / 3589 | %0,084 | %1 |
| 2160p60, tam boy çizim | 3589 / 3589 | %0 | %1 |
| 2160p60 HDR10 | 3553 / 3554 | %0,028 | %1 |

- Düzenleyici ve kaydedici yasağı kalktı.
- Açık kalan: HDR kaynağı yaklaşık 1 Mb/s, klipler tek kaydın dönüştürülmüşü. Gerçek, yüksek bit hızlı HDR ölçülmedi.
- Aynı karenin yeniden çizimi de yüklenen sayılıyor ve kayıp sıfırın altına inince sıfıra çekiliyor; kayıp olduğundan küçük görünebilir. Sayaç yalnız yeni kareyi saymalı.

### Biten

- Karmaşıklık, sahne, siyah kenar ve kalibrasyon yoklamaları Rust'ta: 3576 satır C# ile aynı, üç gerçek dosyada iki sürümün çıktısı aynı. Taşınmayan: C#'ın pencere başına VMAF-NEG ölçümü (`QualityAnchor`).
- 37 palet `vidshrink-ui/src/paletler.rs` içinde. Karar 3'ten sapma: üreteç Teknesyum-UI'da değil `tools/VidShrink.PaletteGen` içinde, çünkü 37 paletin tohumu (`seeds.json`) VidShrink'te; Teknesyum-UI kendi temalarını taşıyor. `tema.rs` artık yalnız ölçü, süre ve yay taşır.
- `paletler.rs` elle düzenlenmez: `dotnet run --project tools/VidShrink.PaletteGen -- rust`. CI `--denetle` ile kaymayı yakalar.

### İş bölümü

| | Antigravity | Claude |
|---|---|---|
| **Dal** | `ag/tema-olcum` | `claude/donustur` |
| **Dosyalar** | `vidshrink-mpv`, `vidshrink-ui`, `vidshrink-app` | `vidshrink-core`, `vidshrink-ffmpeg`, `vidshrink-cli`, `tools/`, CI |
| **1. iş** | Küçült sekmesine gerçek ölçüm | Dönüştürme çekirdeği ve cevap anahtarı |
| **2. iş** | Tema seçici | `timeline.rs` yuvarlaması, düzenleyicinin önkoşulu |
| **3. iş** | Sayaç düzeltmesi ve yüksek bit hızlı HDR ölçümü | Kuyruk ve ön ayar dosyaları |

Dönüştür sekmesi, dönüştürme çekirdeği `rust/v2`'ye girince; düzenleyici arayüzü, `timeline.rs` düzelince başlar. O zamana dek `app.rs` içindeki zaman çizelgesine özellik eklenmez.

### Küçült sekmesine ölçüm

Örnek `vidshrink-cli/src/main.rs` içindeki `shrink`. `ProbeCache::preview` ve koşu yolu bugün profile `None` veriyor, plan bu yüzden komut satırınınkinden farklı çıkabiliyor.

- `Meter { tools, capabilities, cancel }`: sırayla `scenes(&info)`, `profile(&info, &options, scenes, on_stage)`, sonra `calculator::build` profille.
- `EncodeJob::scene_seconds`, `scene_seconds(&scenes)` sonucunu alır.
- Ölçüm saniyeler sürer: arka iş parçacığında koşar, aşaması (`MeasureStage`) görünür, iptal `Cancel` ile gelir. Aynı dosya ve aynı seçenek için bir kez ölçülür.
- Bitti ölçüsü: aynı dosya ve aynı hedefte arayüzün planı komut satırınınkiyle aynı.

### Tema seçici

- `palettes()` listeyi (`name`, `title`, `light`), `use_palette(name)` seçimi verir. Tanınmayan ad varsayılana düşer. Seçim Ayarlar'da durur, kalıcı kayda `name` yazılır.
- Sistemi izle seçeneği C#'taki `PaletteCatalog.Pick` kuralıyla: açık sistemde `Buz`, koyuda `Teknesyum`, yüksek karşıtlıkta `HighContrast`.
- Seçim yeniden başlatmadan bütün pencereyi boyar. Kodda sabit renk yazılmaz.

### Dosya kodlaması

`f694efcbf` ile `app.rs` ve `shell.rs` içindeki Türkçe metinler çift kodlanmıştı (861 yer), Claude onardı. Dosyalar UTF-8 kaydedilir; `cargo test -p vidshrink-cli --test kaynak` itmeden önce koşar.
