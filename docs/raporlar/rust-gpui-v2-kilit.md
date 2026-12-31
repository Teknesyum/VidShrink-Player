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

## Dördüncü tur: üç kişilik ekip (2026-12-28)

Lider Claude: işi böler, dalları denetler, `rust/v2`'ye yalnız o birleştirir. Antigravity arayüzü ve oynatıcıyı, Codex kaydedici çekirdeğini taşır.

### İş bölümü

| | Claude | Antigravity | Codex |
|---|---|---|---|
| **Dal** | `claude/<iş>` | `ag/<iş>` | `codex/<iş>` |
| **Dosyalar** | `vidshrink-core`, `vidshrink-ffmpeg`, `vidshrink-cli`, `tools/`, CI, bu belge | `vidshrink-mpv`, `vidshrink-ui`, `vidshrink-app`, `docs/olcumler/rust-gpui-*` | yeni `vidshrink-recorder`, `tools/VidShrink.CevapAnahtari/Kaydedici*.cs`, `docs/olcumler/rust-kaydedici-*` |
| **1. iş** | `ag/tema-olcum` denetimi ve birleştirmesi | `app.rs`'i sekme dosyalarına böl, davranış değişmez | Kayıt komutları ve ses yakalama argümanları, C# cevap anahtarıyla |
| **2. iş** | Kuyruk ve ön ayar dosyaları (Aşama 4) | Dönüştür sekmesi | Aygıt listesi ve kayıt oturumu: başlat, duraklat, bitir, iptal |
| **3. iş** | Düzenleyici çekirdeği (Aşama 5) | Düzenleyici sekmesi, hazır olan zaman çizelgesiyle | Anında tekrar ve kayıt bölümleri |
| **Sonra** | Aşama 7'nin bölünmesi | Kaydedici sekmesi, Codex'in sandığı girince | Kurulum ve güncelleme çekirdeği (Aşama 7) |

### Ortak kurallar

- Herkes kendi worktree'sinde ve kendi dalında çalışır, başkasının dosyasını düzenlemez. Eksik bir şey olursa istenir, isteği kullanıcı taşır.
- Codex'in iki istisnası var: `rust/Cargo.toml`'a sandık satırı ve `CevapAnahtari/Program.cs`'e tür satırı. İkisi ayrı küçük commit olur. `Cargo.lock` çakışırsa Claude birleştirirken yeniden üretir.
- `vidshrink-recorder`, `core` ve `ffmpeg`'e bağlanabilir; tersi yasak. Komut üreten kısım dosya, süreç ve saat okumaz.
- Teslim: `rust/AGENTS.md`'deki üç denetim yeşil, dal itilmiş, Rust CI yeşil. Rapor ne yapıldığını, neyin denenmediğini ve son commit'i yazar.
- Kimse kendi işini onaylamaz: Antigravity ve Codex'in dallarını Claude, Claude'un çekirdek dallarını sırası gelince Codex okur.
- Bu makinede stres testi, sürücü sıfırlaması ve tam C# süiti koşulmaz.

### `app.rs` neden önce bölünüyor

`ag/tema-olcum`'da 6458 satır ve bütün sekmeler aynı dosyada. Üç sekme daha gelecek. Oynatıcı, Küçült, Düzenleyici ve Ayarlar ayrı dosyaya çıkar; `app.rs` pencere, sekme seçimi ve ortak durumla kalır. Bu commit yalnız taşımadır, davranış değişikliği içermez.

### `ag/tema-olcum` ön denetimi

Dal henüz birleşmedi. Kodda bakılanlar:

- Komut satırı eşliği testi gerçek ölçüm yapıyor ve planın tamamını karşılaştırıyor. Eşlik 6 saniyelik üretilmiş tek klipte sınandı.
- Sayaç yalnız yeni kareyi sayıyor, sıfıra çekme kalktı.
- Raporun özetindeki "60 sn" yanlış: klip 35 saniye sürüyor, ölçülen 2101 kare. Kayıp %0,0952, eşik %0,1; bir kare daha kaybolsa kapı geçilmezdi. Hüküm için 60 saniyeyi dolduran bir klip gerekir.

## Beşinci tur (2026-12-29)

### Biten

- `ag/tema-olcum` ve `codex/kaydedici` denetlendi, `claude/tur4` üstünde çakışmasız birleşti. Birleşmiş ağaçta fmt, clippy ve bütün Rust testleri yeşil.
- Kaydedicinin cevap anahtarını Claude C#'tan yeniden üretti: 970 satır, depodakiyle aynı. Koddaki iki `expect`in önünde denetim var.
- Claude'un tekrar koşmadıkları: Anlatıcı denemesi, 1080p60 ölçümü, masaüstü kısayolu.

### İş bölümü

| | Claude | Antigravity | Codex |
|---|---|---|---|
| **Dal** | `claude/tur4` ve sonrası | `ag/sekmeler` | `codex/oturum` |
| **1. iş** | Kuyruk ve ön ayar dosyaları | `app.rs`'i sekme dosyalarına böl | Aygıt listesi |
| **2. iş** | Düzenleyici çekirdeği | Dönüştür sekmesi | Kayıt oturumu |
| **3. iş** | Aşama 7'nin bölünmesi | Küçük düzeltmeler ve 1080p60 ölçümünün yinelenmesi | Anında tekrar ve kayıt bölümleri |

### Antigravity: `ag/sekmeler`

1. **Bölme.** Oynatıcı, Küçült, Düzenleyici ve Ayarlar kendi dosyasına çıkar; `app.rs` pencere, sekme seçimi ve ortak durumla kalır. Ayrı commit, yalnız taşıma, davranış değişikliği yok.
2. **Dönüştür sekmesi.** Çağrı sırası `vidshrink-cli/src/main.rs` içindeki dönüştürme komutuyla aynıdır; arayüz ffmpeg argümanı üretmez. İlk sürüm tek dosya: seç, kap ve kodek, başlat, ilerleme, iptal, sonuç. Kuyruk ve ön ayar bu turda eklenmez; çekirdekleri hazır, arayüzü sonraki turda. Bitti ölçüsü: aynı seçeneklerle arayüzün planı komut satırınınkiyle aynı, iptal yarım dosya bırakmıyor.
3. **Küçük düzeltmeler.** `−`, `+`, `◀|`, `|▶` düğmelerine açıklayıcı ad; `trim_output_manual` için iptal.
4. **Ölçüm.** 1080p60 kapısı en az 70 saniyelik kliple yinelenir. Rapor klibin süresini ve üretilen kare sayısını yazar.

Üst çubuğa iğne düğmesi ve hızlı araç eklenmez. Düzenleyici ve Kaydedici sekmesi bu turda değil.

### Codex: `codex/oturum`

1. **Aygıt listesi.** `CaptureDevices.cs`: ffmpeg çıktısını ayrıştıran kısım süreçten ayrı durur ve cevap anahtarıyla karşılaştırılır.
2. **Kayıt oturumu.** `RecorderSession.cs`: başlat, duraklat, sürdür, bitir, iptal, yarım kalan kaydı kurtar. Duraklatma parçayı düzgün kapatır, sürdürme yeni parça açar, bitirme yeniden kodlamadan birleştirir. Hiçbir çağrı süresiz beklemez, ffmpeg'in hata çıktısı sürekli boşaltılır, uygulama kapanınca arkada ffmpeg kalmaz.
3. **Anında tekrar ve bölümler.** `ReplayBuffer.cs`, `ReplayRecorder.cs`, `RecorderChapters.cs`. İlk iki iş itildikten sonra.

Süreç yardımcıları `vidshrink-ffmpeg/src/tools.rs` içinde (`Tools`, `Cancel`, `spawn`, `run`, `stop`). Eksik olan orada düzenlenmez, istenir. Bitti ölçüsü: birkaç saniyelik gerçek kayıtta başlat, duraklat, sürdür, bitir oynayan bir dosya veriyor, iptal arkada dosya ve süreç bırakmıyor.

### Claude: kuyruk ve ön ayarlar

Çekirdek `engine/presets` ve `engine/queue`; dosya ve iş parçacığı tarafı `vidshrink-ffmpeg` içinde `preset_files`, `queue`, `journal`. Cevap anahtarı `onayar.jsonl`, 3446 satır, hepsi C# ile aynı.

- `JobPump` hem küçültme hem dönüştürme kuyruğunu taşır; sıralı kuyruk sınırı 1 olan pompadır. Olaylar iş parçacığından gelir, arayüz kendi iş parçacığına aktarır.
- `EncoderSlots::shared()` donanım kodlayıcısını aynı anda iki işle sınırlar.
- `QueueJournal` açık işleri `<klasör>/<süreç no>.json` dosyasına yazar; `take_orphans` ölmüş sürecin işlerini bir kez verir.
- `core::sayi::bicim` sonsuz ve NaN için artık C# ile aynı yazıyı verir (Codex'in isteği).

C#'tan bilerek ayrılan yerler, cevap anahtarının dışında:

- C#'ın çöktüğü girdiler (`source: null`, yazı tipinde `PictureWidth` ya da `AudioBitrate`, defterde yinelenen anahtar) burada olağan hata ya da boş sonuçtur.
- Tanımsız sayısal seçenek ve sonlu olmayan kare hızı reddedilir.
- Boş (`null`) çözünürlük ve kare hızı "kaynakla aynı", boş ses kodeği "yok" sayılır.
- Ön ayar adındaki boyut yalnız ASCII rakamla okunur.
- Sıradaki iş sıra numarasıyla değil kendisiyle taşınır ve silinir; arada başlayan iş yanlış satırı vurdurmaz.
- Pompa bırakılınca koşan işler iptal edilir.
- Ön ayar dosyası geçici adla yazılıp yerine konur; yarım dosya kalmaz.

İzlenen klasör (`WatchFolder.cs`) bu aşamada taşınmadı.

### Claude: çıktı adları ve düzenleyici ön ayarları

Çekirdek `naming` ve `engine/presets/editing`. Cevap anahtarı `adlar.jsonl`, 2748 satır, hepsi C# ile aynı.

- `naming` üç desen taşır: `SHRINK` (küçültme), `PART` (düzenleyici parçaları), `RECORDING` (kayıt). Kayıt adını `naming::recording` verir; kaydedici kendi adlandırmasını yazmaz.
- Dosyanın var olup olmadığı ve tarih dışarıdan verilir, çekirdek diske ve saate bakmaz.
- `parse_editing`, `serialize_editing`, `save_editing` ve `built_in_editing` ön ayarları verir; dosya adı `EDITING_USER_FILE`.
- C#'tan bilerek ayrılan yerler: kontrol karakteri her sistemde yasaktır, sıfır parça istenince boş liste döner.

### Claude: düzenleyici çekirdeği

Zaman çizelgesi, efektler, önizleme, dışa aktarma ve proje dosyası `vidshrink-core::edit` altında. Diske yazma ve otomatik kayıt `vidshrink-ffmpeg::edit_projects` içinde. Proje dosyası C# sürümüyle aynı biçimde: 160 proje aynı metinle yazılıyor, 5376 bozulmuş dosya aynı biçimde okunuyor ya da reddediliyor.

**Arayüz için.** `EditProject::from_timeline` projeyi kurar, `EditProjectStore::save` ve `load` kaynağa göre kaydeder ve açar, `to_job` dışa aktarmaya hazır işi verir. Kaynak dosya değiştiyse `ProjectJobError::Stale` hangi dosya olduğunu söyler. Otomatik kayıt son değişiklikten `AUTOSAVE_DELAY` (1 sn) sonra yapılır.

**Eski `src/timeline.rs`** kaldırıldı (`claude/tur15`). `ClipSpeed` ve `TICKS_PER_SECOND` artık `edit::speed` içinde; eski dosyayı sınayan 2500 karşılaştırma satırı `edit::EditTimeline` üstünde koşuyor.

**C#'tan bilerek ayrılanlar:**

- Hız `ClipSpeed` ile yüzde bir adımlıdır; dosyaya `1.50` değil `1.5` yazılır, değer aynıdır.
- `kind` ve `exportMode` alanında sayı ya da virgüllü ad bilinmeyen sayılır. C# bunları kabul ediyordu, kendisi hiç yazmıyordu.
- Yapıştırma ve yerleştirme başarısızlıkta -1 yerine `None` döner; ses izi ve zorunlu tam kip nedenleri ayrı türdür.
- Dosyanın satır sonu her sistemde `\n`. C# Windows'ta `\r\n` yazar, ikisi de okunur.
- Otomatik kaydın dosya adı büyük harfe çevrilmiş yoldan çıkar. Eski Yunancanın alt-iotalı harflerinde (`ᾳ`) ad C#'takinden farklıdır; böyle bir kaynağın eski otomatik kaydı bulunmaz.
- Kaydederken bir saatten eski ve hiçbir projede geçmeyen ara klipler silinir; okunamayan bir proje varsa hiçbiri silinmez.
- Kesim listesi ve altyazı zamanlarında yalnız 0-9 rakamları okunur; C# başka alfabelerin rakamında hata veriyordu. Sonsuz ya da `NaN` hız taşıyan EDL satırı reddedilir.
- C#'ın OTIO okuyucusu bazı bozuk dosyalarda istisna fırlatır; Rust çökmez, değer ya da boş sonuç döner.

**Dosya biçimleri.** `edit::cut_list` CSV, EDL, YouTube bölümü ve FCPXML yazar; CSV, EDL ve CUE okur. `edit::subtitle` SRT, VTT ve ASS okur, SRT ve ASS yazar. `edit::timecode` kare zaman kodunu yazar ve okur. Karşılaştırma verisi `veri/bicim.jsonl`.

**OTIO.** `edit::project::otio` düzenleme programları arasında taşınan OpenTimelineIO dosyasını yazar ve okur; okunan dosya doğrudan projeye döner. Karşılaştırma verisi `veri/otio.jsonl`.

**Çekirdekte kalan:** kayıt bölümlerinin dosyaya yazılması ile anlatım kaydı, ikisi de kaydediciye bağlı. Dışa aktarma `edit_export`, toplu teslim `edit_batch`, komut satırı `teslim`, ses dalgası, sessizlik, vekil ve ara klipler `edit_media`, küçük görüntüler `thumbnails` içinde. Sıradaki iş arayüzün bunlara bağlanması.

## Altıncı tur (2026-12-29)

### Biten

- `ag/sekmeler` denetlendi. Bölme commit'i yalnız taşıma; Dönüştür sekmesi doğrulamayı ve ffmpeg argümanını çekirdekten alıyor.
- `codex/oturum`un ilk işi (aygıt listesi) denetlendi ve birleştirildi. Kayıt oturumu, anında tekrar ve bölümler henüz itilmedi.
- Düzenleyicinin çekirdeği, dışa aktarması ve dosya işleri tamamlandı.

### İş bölümü

| | Claude | Antigravity | Codex |
|---|---|---|---|
| **Dal** | `claude/tur6` | `ag/duzenleyici` | `codex/oturum` (sürüyor) |
| **1. iş** | Aşama 7'nin bölünmesi | Düzenleyici sekmesi gerçek çekirdekle | Kayıt oturumu |
| **2. iş** | Güncelleme çekirdeği | Dönüştür'e kuyruk ve ön ayar | Anında tekrar ve bölümler |

### Antigravity: `ag/duzenleyici`

1. **Düzenleyici sekmesi.** Uygulama eski `timeline::Timeline` yerine `edit::EditTimeline` kullanır. İlk sürüm:
   - Dosya aç. Kaynağın otomatik kaydı varsa `EditProjectStore::load` ile sürdürülür.
   - Önizleme libmpv'de `edit::preview`in verdiği `edl://` adresiyle oynar. Çizelge ile önizleme zamanı `to_edl` ve `to_timeline` ile çevrilir.
   - Şerit: böl, sil, kırp, taşı, geri al, yinele. Küçük görüntüler `thumbnails::ThumbnailQueue`, ses dalgası `edit_media::load_peaks` ile gelir; ikisi de arayüz iş parçacığını bekletmez.
   - Dışa aktar: `Runner::prepare_edit` ve `export_edit`, ilerleme ve iptalle. Çağrı sırası `vidshrink-cli`nin `teslim` komutundakiyle aynıdır.
   - Son değişiklikten `AUTOSAVE_DELAY` sonra otomatik kayıt.
   - Efekt, geçiş, metin ve müzik bu sürümde yok.
   - Bitti ölçüsü: gerçek dosya açılır, iki yerden bölünür, ortası silinir, önizlemede kesim yeri doğru oynar, dışa aktarılan dosyanın süresi çizelgeyle bir kare içinde aynıdır. İptal yarım dosya bırakmaz. Uygulama yeniden açılınca kesimler yerindedir.
2. **Dönüştür'e kuyruk ve ön ayar.** `JobPump`, `EncoderSlots::shared()`, `QueueJournal` ve `preset_files`. Birinci iş itildikten sonra, ayrı commit.

`vidshrink-core/src/timeline.rs` dosyasını Claude siler. Çekirdekte eksik görülen şey orada düzenlenmez, istenir. Üst çubuğa iğne düğmesi ve hızlı araç eklenmez.

### Codex: `codex/oturum`

Beşinci turdaki 2. ve 3. iş aynen geçerli. Aygıt listesi `rust/v2`'de; dal önce `rust/v2` ile birleştirilir, sonra sürdürülür. `CaptureDevices::list` ve `modes_of` komutu dışarıdan alıyor; oturum işi bunu `vidshrink_ffmpeg::tools::run` ile gerçek ffmpeg'e bağlar ve bu makinedeki aygıtları bir kez listeler.

### Aşama 7'nin bölünmesi

Rust sürümü 0.0.3'ün güncelleyicisiyle kurulacak. Bu yüzden 0.0.3'ün okuduğu her ad ve biçim sabittir: `manifest-<rid>.json` alanları, `checksums-<rid>.txt`, `vidshrink-update-<rid>.zip` içindeki `app/` ve `launcher/`, `VidShrinkPlayer.exe`, `VidShrinkPlayer.App.exe`, `.update-version`, `.launcher-version`.

| # | Parça | Sahip | C# kaynağı | Bitti ölçütü |
|---|---|---|---|---|
| 7.1 | Sürüm karşılaştırma, manifest, fark listesi, ayar ve sağlık kaydı | Claude | `UpdateCheck`, `UpdateHealth`, `UpdateBadge` | Cevap anahtarıyla birebir |
| 7.2 | Paketi indirme, sahneleme, yerinde takas, geri alma | Claude | `UpdateStaging`, `InPlaceUpdate` | Yarıda kesilen her adımdan sonra klasör ya eski ya yeni sürümde |
| 7.3 | Başlatıcı | Claude | `VidShrink.Launcher` | Rust başlatıcısı C# uygulamasını, C# başlatıcısı Rust uygulamasını açıyor |
| 7.4 | Kurucu, kaldırıcı, kısayol, dosya ilişkisi, sağ tık menüsü | Claude | `Core/Setup`, `VidShrink.Setup`, `ShellIntegration` | Temiz makinede kur, aç, kaldır |
| 7.5 | 42 dilin okuyucusu | Claude | `Localization`, `Locales` | Her anahtar her dilde C# ile aynı metni veriyor |
| 7.6 | Arayüz metinlerinin anahtarlara bağlanması, dil seçici, güncelleme bildirimi | Antigravity | `MainWindow.Guncelleme` | Kodda gömülü arayüz metni kalmıyor |
| 7.7 | Yayın hattı ve 0.0.3'ten geçiş denemesi | Claude | `release.yml` | Deneme yayınıyla gerçek kurulum 0.0.3'ten Rust sürümüne geçiyor |

7.1 bitti: hesap `vidshrink-core::update`, dosya tarafı `vidshrink-update`. C#'tan bilerek ayrılan iki yer: manifestteki kurulum klasörü dışına çıkan yol reddedilir; ayar dosyasında yanlış türdeki alan yalnız kendisi varsayılana döner (C# bütün okumayı düşürür). Eski `VidShrink` klasöründen `VidShrink Player` klasörüne veri göçü (`LegacyMigration`) 7.4'ün işidir.

7.2 bitti: `vidshrink-update` içinde `stage` (indir ve hazırla), `Install::apply` (takas) ve `recover` (yarım kalanı geri al). Uygulama, başlatıcı ve sürüm işaretleri tek takasın adımlarıdır; günlük dosyası silinince yeni sürüm kesinleşir, daha önce kesilirse eski sürüme dönülür. `recover` hem başlatıcının ilk işi olmalı (7.3) hem her `stage` çağrısının başında koşar. Kesinti, süreç ölümü olarak denendi; elektrik kesintisi denenmedi.

C#'tan bilerek ayrılan yerler: paket yayında yoksa dosya dosya indirme yoluna düşülmez, hata sayılır; ulaşılamayan manifest de sağlık kaydına düşüş yazılır; başlatıcı ayrı günlükle değil aynı takasla değişir; sağ tık menüsü dosyası kullanımdaysa yana alınıp yenilenir, o da olmazsa kurulum düşmez ve dosya `shell_pending` ile bildirilir. Koşan süreçleri bekleme ve C# kurulumunun kilidiyle anlaşma 7.3'ün işidir.

7.3 bitti: başlatıcı `vidshrink-launcher` (`VidShrinkPlayer.exe`), kilit ve koşu tarafı `vidshrink-update` (`gate`, `lock`, `handover`, `launch`, `run`). Klasör kapısı, bekleyen yuvası ve güncelleme kilidi C# ile aynı adları kullanır. 0.0.3 kurulumunun kopyasında denendi: Rust başlatıcısı C# uygulamasını, C# başlatıcısı Rust uygulamasını verilen dosyayla açtı; biri kapıyı 5 saniye tutarken ötekinin açılışı kapı boşalana kadar bekledi (iki yönde, ayrıca doğrudan açılan C# uygulaması Rust başlatıcısına devretti).

C#'tan bilerek ayrılan yerler: açılış izi (`VIDSHRINK_ACILIS_IZI`) taşınmadı; uygulama hiç başlayamazsa hata kutusu çıkar; yarım kalan takasın ve `--update-now`ın her düşüşü `.bakim-hatasi` dosyasına yazılır, güncelleme düşüşleri sağlık kaydına da sayılır. Klasör kapısının adında çok yeni birkaç Latin harfi (`ƛ`, `ꟁ` gibi) .NET'ten farklı büyür; o harfleri taşıyan bir kurulum yolunda iki sürüm birbirini beklemez. Uygulama tarafının devri (`launch::hand_over`) yazıldı, uygulamaya bağlanmadı ve denenmedi: Antigravity'nin 7.6 işinde bağlanır. Kısayol simgesi 7.4'te; başlatıcının simgesi, sürüm bilgisi ve `VIDSHRINK_RELEASE_VERSION` 7.7'de.

7.5 bitti: başlık, satır bağlama, sayı ve tarih biçimi `vidshrink-core::locale`, 42 dilin gömülü metinleri `vidshrink-locales`. 2.220 anahtar 42 dilde beş ayrı işlemden geçirilip C# ile karşılaştırıldı, fark yok. Dil dosyalarının kaynağı hâlâ `src/VidShrink.App/Locales`; ikinci kopya açılmaz.

Arayüz (7.6) şunları kullanır: `vidshrink_locales::languages()` seçici listesi, `choose(kayıtlı, sistem)` açılış dili, `load(dil)` metinler; metinde `display` ve `display_format`, sayıda `culture()`. `load` bir dili ve İngilizceyi okur, bu yüzden her çizimde değil dil değişince çağrılır.

7.4'ün kodu bitti: kurallar `vidshrink-core::setup`, kurucu, kaldırıcı, grafik panel ve eski addan göç `vidshrink-setup`. Ölçüm `docs/olcumler/rust-kurucu-esligi.md`. Kabul ölçüsü olan temiz makine denemesi yapılmadı, 7.7 ile birlikte koşulur.

C#'tan bilerek ayrılan yerler: düşen kurulum, çalışan eski kurulumu libmpv'siyle geri getirir (kenardaki dosya taşınmaz, kopyalanır); kısayol silme ve açık süreç arama klasör adının tamamına bakar; metin olmayan kullanıcı `PATH` değerine dokunulmaz; kurulum düşünce süren indirmeler durur; göçte okunamayan kısayol düşüş sayılmaz.

Arayüz (7.6) açılışta bir kez `vidshrink_setup::legacy::on_start(uygulama klasörü)` çağırır; eski `VidShrink` verisi böyle taşınır. Henüz bağlı değildir.

7.7'nin paket tarafı bitti: `tools/rust-paket` 0.0.3 güncelleyicisinin okuduğu adlarla paketi üretir, exe'ler simge ve sürüm bilgisini `vidshrink-resource`tan alır, VC çalışma zamanı exe'lerin içindedir. Güncelleme arşivi 9,5 MB (0.0.3: 83,2 MB), kurucu 2,1 MB (0.0.3: 11,8 MB).

Kurulum kopyasında denendi: 0.0.3'ün başlatıcısı Rust paketini kurdu, Rust başlatıcısı bir sonraki Rust paketini kurdu; exe'ler paketle bayt bayt aynı, ayarlar yerinde.

C#'tan bilerek ayrılan yer: başlatıcı, yeni paketin listesinde (`app/package-files.json`) olmayan eski paket dosyalarını siler. Yalnız eski manifestin ya da önceki listenin tanıdığı dosya silinir; kullanıcının koyduğu dosya kalır. `.old` yedekleri de aynı bakımda silinir. Kopyada klasör 654 dosyadan 14'e indi.

`rust-paket.yml` paketi GitHub'da derler; x64 ve ARM64 Windows'ta temiz kurulumu ve yayındaki C# sürümünden geçişi dener. Çevrimdışı arşiv için yeni kod gerekmez: `release.yml` içindeki `offline` işi yalnız yayın dosyalarını okur, adlar aynı olduğu için Rust paketiyle de aynen kullanılır (Rust paketiyle henüz koşulmadı).

Bu denemenin yakaladığı iki kurucu hatası düzeltildi: GitHub'ın yayın deposu `bytes=-N` aralığına 501 döndüğü için FFmpeg inmiyordu (artık önce boy okunur, sonra kesin aralık istenir); ARM64 Windows'ta öykünmeyle koşan kurucu makineyi x64 sanıyordu (artık `IsWow64Process2`ye sorar). Yayındaki 0.0.3'ten geçiş Windows Server 2022, 2025 ve Windows 11 ARM64'te geçti: 651 dosya ve 177 MB, 9 dosya ve 21,5 MB'a indi (x64, `tools` hariç).

Sıra 7.1, 7.2, 7.3, 7.5, 7.4, 7.7. 7.6, 7.5 bitince başlar. 7.7'den önce sürüm yayımlanmaz.

## Yedinci tur (2026-12-30)

### Biten

- Aşama 7'nin çekirdeği bitti: 7.1, 7.2, 7.3, 7.4, 7.5 ve 7.7 `rust/v2`'de. Kalan tek parça arayüz tarafı (7.6).
- `ag/duzenleyici` ve `codex/oturum` dallarında altıncı turdan beri yeni commit yok; işleri aynen geçerli.

### İş bölümü

| | Claude | Antigravity | Codex |
|---|---|---|---|
| **Dal** | `claude/tur11` ve sonrası | `ag/duzenleyici`, sonra `ag/arayuz-dili` | `codex/oturum` |
| **1. iş** | Gelen dalların denetimi | Düzenleyici sekmesi | Kayıt oturumu |
| **2. iş** | Klasör izleme (`WatchFolder.cs`) | Dönüştür'e kuyruk ve ön ayar | Anında tekrar ve bölümler |
| **3. iş** | Yayın hattının Rust'a çevrilmesi | 7.6 | Kayıt çekirdeğinin arayüze açılan yüzü |

Antigravity ve Codex işe başlamadan dallarını `origin/rust/v2` ile birleştirir. Düzenleyici sekmesinin ve kayıt oturumunun ölçütleri altıncı ve beşinci turda yazıldığı gibidir.

### Antigravity: 7.6

1. **Açılış.** `vidshrink_update::launch::hand_over` pencere açılmadan önce çağrılır; `true` dönerse uygulama kapanır. Ardından `vidshrink_setup::legacy::on_start(uygulama klasörü)` bir kez çağrılır.
2. **Sürüm.** Başlıktaki sabit `v2.0` (`app.rs`, `TitleBarProps`) yerine paketin gerçek sürümü yazar.
3. **Metinler ve dil seçici.** Metinler `vidshrink-locales`ten gelir. `load` yalnız dil değişince çağrılır. Seçim yeniden açılışta korunur.
4. **Güncelleme bildirimi.** Kaynak `MainWindow.Guncelleme.cs`; hesap ve indirme `vidshrink-core::update` ve `vidshrink-update`ten gelir, arayüz kendi indirmesini yazmaz.

Bitti ölçüsü: kodda gömülü arayüz metni kalmaz, Türkçe ve İngilizce ile birlikte sağdan sola bir dil denenir, kurulu bir kopyada başlatıcısız açılan uygulama başlatıcıya devreder.

`vidshrink-app` içindeki `Cargo.toml` ve `build.rs` dosyalarına Claude bir commit attı (`9fb0f769d`): exe simgesi ve sürüm bilgisi `vidshrink-resource`tan gelir. Dosyaların sahibi yine Antigravity'dir.


### `ag/duzenleyici` denetimi (`fde1529cb`)

Kod okundu, 2. madde ölçüldü. Üç düzeltme birleşmeden önce gerekir:

1. **Yarım kalan kuyruk kendiliğinden kodlamaya başlıyor.** `app.rs:346-350` önceki oturumdan kalan işleri `ConvertUiOptions::default()` ile ekliyor. Uygulama açılır açılmaz, kullanıcının seçmediği ayarlarla kodlama başlar. C# tarafında kuyruk duraklatılmış döner (`ShrinkJobWindow.Restore`, `SetPaused(true, ...)`). Beklenen: kuyruk duraklatılmış gelir, iş kendi ayarlarıyla döner; ayar saklanamıyorsa iş "ayarı seçilmeli" diye bekler. Ayar için `JournalJob`a alan gerekiyorsa Claude ekler.
2. **Düzenlemeden sonra önizleme başa atlıyor.** `editor.rs`, `rebuild_preview`: `open_async`in hemen ardından gelen `seek` kayboluyor. Ölçüm: 20 saniyelik klipte 12. saniyeye gitme, düz dosyada ve `edl://` adresinde üçer denemenin altısında da 0,000'da kaldı; dosya açıldıktan sonra gönderilen aynı komut altısında da 12,000 verdi. `seek` `Ok` döndüğü için hata görünmüyor. Beklenen: hedef saklanır, `MPV_EVENT_FILE_LOADED` gelince uygulanır (ya da `loadfile` `start` seçeneğiyle açılır); testi gerçek bir EDL ile konumu ölçer.
3. **Kapanırken son düzenleme kayboluyor.** Otomatik kayıt `AUTOSAVE_DELAY` bekliyor, kapanışta bekleyen kayıt yazılmıyor. Beklenen: pencere kapanırken ve kaynak değişirken bekleyen proje yazılır.

Küçükler: `EditorExportHandle` düşünce iş iptal olmuyor; ffmpeg yokken testler sessizce geçiyor, `SKIPPED` yazmalı.

### `codex/oturum` denetimi (`7b5fd03a1`)

Kod C# karşılığıyla satır satır okundu. Hiçbir arayüz henüz kullanmadığı için birleştirildi; düzeltmeler üstüne gelir. Raporda düştüğü yazılan iki `vidshrink-update` testi bu makinede geçiyor.

1. **Uzun kayıt teslim edilemiyor.** `session.rs`, `DELIVER` = 60 saniye. Bütün teslim komutları (parça birleştirme, `+faststart` ile taşıma, bölüm yazımı, GIF çevirisi, kurtarma) bu sınıra bağlı. Onlarca GB'lık kayıt ya da birkaç dakikalık GIF bu sürede bitmeyebilir; yeniden denemek ve `recover` da aynı sınıra takılır. C# tarafında sınır yok. Beklenen: teslimde toplam süre sınırı olmaz, iptal edilebilir.
2. **Anında tekrar son saniyeleri kaybediyor.** `ReplayRecorder::save` süren parçayı dışarıda bırakıyor; olaydan hemen sonra basılınca son 0-2 saniye dosyada yok, ilk iki saniyede de hata dönüyor. C# süren parçayı da kopyalar. Beklenen: süren parçanın o ana kadar yazılan kısmı da eklenir, boyu ve zamanı değişti diye reddedilmez.
3. **İşaret numarası farklı.** `mark()` toplam işaret sayısını döndürüyor (ilk işarette 1); C# o parçadaki bölüm numarasını döndürüyor (ilk işarette 2).
4. **Çöken kayıtta teslim yok.** `finish` ffmpeg hata koduyla kapandıysa yalnız hata veriyor; C# izlenebilir kısmı `Partial` olarak teslim ediyor. Oturum yaşadığı sürece kilidi tuttuğundan aynı süreçten `recover` da çalışmaz. Beklenen: `finish` kısmi sonucu teslim eder ve bunu sonuçta bildirir.
5. **Boş klasör kalıyor.** `recover` son parçayı da alınca `.vidshrink-record-*` klasörü kullanıcının klasöründe duruyor.

Taşınmamış olanlar: Windows sistem sesi (`LoopbackFeed.cs`, `SystemAudioCapture`), bas-konuş (`SetMicrophone`), ekran görüntüsü (`CaptureAsync`, `DeviceFrame`).

Codex'in beklediği süreç katmanı `vidshrink_ffmpeg::live::Live`: borulu stdin (`write`), sürekli boşaltılan iki çıktı, `q` ile kapanış (`finish`), süre sınırlı `wait` ve `abort`, Windows'ta uygulamayla birlikte kapanma. `finish` süre dolunca `None` döner, süreci kendisi öldürmez; ardından `abort` çağrılır.

### Sıradaki işler

- **Codex, `codex/kayit-ses` (`origin/rust/v2` üstünden):** yukarıdaki beş düzeltme; `Live` ile üretim `RecordingBackend` ve `DeviceProbe` bağdaştırıcısı; sonra sistem sesi, bas-konuş ve ekran görüntüsü.
- **Antigravity:** `ag/duzenleyici` düzeltmeleri, 7.6, ardından Kaydedici sekmesi (`docs/olcumler/rust-kaydedici-arayuz.md`; bağdaştırıcı birleşince başlar).
- **Claude (`claude/tur13`):** kuyruk kaydında iş ayarları (`JournalJob.options`), kodlamayı duraklatma (`Cancel::pause/resume`), disk alanı (`vidshrink_ffmpeg::disk`), geçici dosya temizliği (`leftovers::cleanup`), tek örnek, yeni pencere ve dış komut kanalı (`vidshrink-instance`), yayın adresi (`core::media_address`).
- **Claude, sırada (C#'ta var, Rust'ta karşılığı yok):** altyazı (`SubtitleCharset`, `SubtitleExtraction`, `SubtitleSession`, `MovieHash`, `OpenSubtitlesProvider`), `ForeignAudioSearch`, `SourceTitles`, `NamedPlaylists`, `LoudnessReport`, `MediaReport`, `HlsVariants`, `DroppedMedia` ve `ImageSequence`, `PerformanceCheck`, `ManualCrop`, `PreviewSegment`, `HardwareVerdict`, `ColorProbe`, `OutputReservations`, `CiktiDogrulama`, `ShrinkRequestResolver`, `PlanParser`, `PromptBuilder`.

### `ag/arayuz-dili` denetimi (`35cae6a76`)

Açılış devri, eski veri göçü çağrısı, gerçek sürüm, dil seçici, sekme ve pencere düğmesi metinleri yerinde. 7.6 bitmedi ve dal birleştirilmedi; `ag/duzenleyici` üstünde durduğu için oradaki üç düzeltmeyi de bekliyor.

1. **Metinlerin çoğu hâlâ gömülü.** Anahtardan gelen 20 çağrı var. Türkçe harfli gömülü metin taşıyan satır sayısı: `player_tab` 134, `shrink_tab` 101, `convert_tab` 58, `editor_tab` 53, `settings_tab` 37, `shrink.rs` 29. Dil seçici bu metinleri değiştirmiyor. Beklenen: hepsi anahtardan; kaynak okuyan bir test yeni gömülü metni yakalar. Karşılığı olmayan anahtarların listesi Claude'a yazılır.
2. **Kurulum düşünce güncelleme kilitleniyor.** `apply_ready` (`update_ui.rs`) hazırlanan paketi baştan alıyor. Kilit alınamazsa ya da takas düşerse paket kayboluyor ama `ready` açık kalıyor; sonraki her basış "Hazır güncelleme yok" veriyor, yeni denetim başlamıyor.
3. **Kurulumdan sonra yeniden açılmıyor.** Takas bitince eski sürüm koşmaya devam ediyor, rozet "Kuruluyor"da kalıyor. Beklenen: C#'taki gibi son durum yazılır, başlatıcı açılır, uygulama kapanır. Takas ayrıca arayüz iş parçacığında koşuyor (yalnız kilit beklemesi 5 saniyeye kadar); arka plana alınır.
4. **Kendiliğinden güncelleme yok.** C#'ta Windows'ta açık gelir: açılıştan sonra sessizce iner, çıkışta kurulur (`MainWindow.KapanistaGuncelleme.cs`). Yeni kodda denetim yalnız düğmeyle başlıyor. Çıkışta takas düşerse başlatıcı `launch::INSTALL_ON_EXIT_ARGUMENT` ile çağrılır.
5. **0.0.3'ten gelenin dili ve teması kayboluyor.** Dil ve tema yalnız `settings-v2.json`da. 0.0.3 bunları `Folders::settings_file()` dosyasında `language`, `theme`, `themeChosen` olarak tutuyor. Beklenen: v2 dosyası yokken bu üç değer oradan okunur.
6. **Yanlış durum metni.** Kilit doluyken "çevrimdışı", kurulu olmayan kopyada "güncel" yazıyor; ikisi de denetlenmemiş bir şeyi söylüyor. Denetim sürerken de "indiriliyor %0" görünüyor.

### Yayın hattı (7.7)

`rust-yayin.yml` elle, sürüm numarasıyla başlatılır: Rust CI'ı yeşil olmayan kodu reddeder, paketi `rust-paket.yml` ile derleyip dener, çevrimdışı arşivi `tools/rust-paket/Cevrimdisi.sh` ile kurar, arşivi internetsiz makinede kurmayı dener ve **taslak** sürüm açar. Yayımlamaz: Rust'ın macOS ve Linux paketi yok, "en son" sürüm yapılırsa o kullanıcıların güncelleyicisi ve kurucusu paket bulamaz.

## Sekizinci tur (2026-12-30)

### `codex/kayit-ses` denetimi (`42a897f7e`)

Beş düzeltme ve `Live` üstündeki üretim bağdaştırıcısı kodda yerinde. Kalan: sistem sesi, bas-konuş, ekran görüntüsü.

### `ag/arayuz-dili` denetimi (`8ec5e1d0c`)

Önceki denetimin düzeltmeleri yerinde: önizleme konumu, otomatik kayıt (kapanışta ve kaynak değişince), duraklatılmış kuyruk, düşen kurulumun yeniden denenmesi, yeniden açılış, çıkışta kurulum, 0.0.3 ayar göçü, durum metinleri. Yeni bulgular:

1. **Kapatılmış otomatik güncelleme dinlenmiyor.** `update_ui.rs`, `start_silent_auto_update` ne `autoUpdate` ayarına ne `VIDSHRINK_UPDATE_DISABLED` değişkenine bakıyor. Kullanıcı kapatmış olsa da paket iner ve çıkışta kurulur. Beklenen: `Settings::read(...).auto_update` kapalıysa ya da değişken `1` ise başlamaz; Ayarlar'da aç/kapat düğmesi olur. Rust sürümü yayınlanmadan önce şart.
2. **Koruma testi dosyaların çoğunu taramıyor.** Tarama ilk `#[cfg(test)]` satırında duruyor. `app.rs`'te o satır 120, `shrink.rs`'te 414; Türkçe harfli 56 ve 15 gömülü metin bu yüzden görünmüyor. Beklenen: tarama yalnız test modülünü atlar. Türkçe harf taşımayan metinler de ("Tam", "Ses Yok", "Otomatik kaydedildi.", "Kapat", "Hedef: Doldur") anahtara bağlanır.
3. **Kuyruk ayarı ortak dosyada.** `convert-queue-options.json` açık bütün pencerelerin ortak dosyası, biri ötekininkini siler. Beklenen: `JournalJob.options` kullanılır, dosya kalkar. Birleştirmede alan `None` olarak eklendi.

378 `rust.ui.*` anahtarının yalnız Türkçesi var; başka dilde Türkçe görünüyor. Metinler `vidshrink-locales`e Claude tarafından eklenir.

### Sıradaki işler

- **Antigravity, `ag/ayar-ve-pencere`:** yukarıdaki üç madde; `shrink.rs` içindeki disk ölçümü yerine `vidshrink_ffmpeg::disk`; duraklat/sürdür düğmesi (`Cancel::pause/resume`); açılışta `leftovers::cleanup`; tek örnek ve yeni pencere (`vidshrink-instance`); ardından Kaydedici sekmesi (`docs/olcumler/rust-kaydedici-arayuz.md`).
- **Codex, `codex/sistem-sesi`:** Windows sistem sesi, bas-konuş, ekran görüntüsü.
- **Claude, `claude/tur14`:** yeni metinlerin İngilizcesi, eski `core/timeline.rs`in kaldırılması, sonra altyazı ailesi (yedinci turdaki eksik listesi).

### Düzeltme: limit ve rapor düzeni

- İş bölümü limitlere bakılmadan yapılmıştı. 17.20 ölçümü (5 saatlik kalan): Codex %0, açılış 19.25; Antigravity %63; Claude %24, açılış 18.50.
- Antigravity orta boy tek görev alır, Kaydedici sekmesi sonraki göreve kaldı. Codex 19.25'ten sonra `codex/kayit-ses` dalındaki yarım işinden devam eder; `codex/sistem-sesi` dalı açılmadı.
- 378 metnin Türkçesi ve İngilizcesi `vidshrink-locales/metinler` altında, `claude/tur14` dalında.
- Görev ve raporlar bundan sonra `docs/isler/` altındaki dosyalarda.

### Altyazı çekirdeği, ilk parça (`claude/tur15`)

`vidshrink_core::subtitles` altında: `movie_hash` (altyazı aramasında kullanılan dosya özeti), `extraction` (altyazı izini dosyaya çıkarma komutu), `foreign_audio` (filmin yalnız yabancı konuşulan yerlerini çeviren izi bulma). C# testlerindeki durumlar Rust'ta aynı sonucu veriyor.

Kalan altyazı parçaları: `SubtitleCharset`, `SubtitleSession`, `OpenSubtitlesProvider`. `foreign_audio` için ffprobe paket sayımı ve komut satırı bayrağı henüz bağlı değil.

## Dokuzuncu tur (2026-12-30)

### `ag/ayar-ve-pencere` denetimi (`a9aacc24f`)

Altı madde yerinde: güncelleme ayarı, gömülü metinler, anahtarlar, kuyruk ayarı, disk ve duraklatma, tek örnek ve yeni pencere. Denetimde düzeltilenler: ikinci kopya açılınca pencere öne gelmiyordu; dış komutla küçültme kullanıcının kuyruğunu eziyordu; yeni pencerenin veri klasörü kapanışta siliniyordu; dil değiştiren test başka testle yarışıyordu.

### `codex/kayit-ses` denetimi (`3ac5e730f`)

Sistem sesi (genel ve uygulama başına), bas-konuş ve ekran görüntüsü C# ile karşılaştırıldı. Düzeltilen tek sapma: seçilen uygulama susunca ses kaydı yeniden açılıyor ve "değişti" durumu veriyordu; artık süreç kapanana kadar açık kalıyor. Dört canlı test geçti (masaüstü, tekrar, bas-konuş, sistem sesi). Denenmedi: kayıt sürerken aygıt çıkarma, uzun süreli ses-görüntü eşzamanı, gerçek kamera karesi, macOS ve Linux.

İki dal `3ac5e730f` içinde birleşik: fmt ve clippy temiz, 393 test yeşil.

### Sıradaki işler

- **Antigravity, `ag/kaydedici-sekmesi`** (büyük): Kaydedici sekmesi. Görev: `docs/isler/2026-12-30-kaydedici-sekmesi/`.
- **Codex, `codex/kayit-yardimcilari`** (orta): ses çalan uygulamalar, ses seviyesi, genel kısayollar, tıklama ve tuş olayları, yakalamadan gizleme. Görev: `docs/isler/2026-12-30-kayit-yardimcilari/`.
- **Claude, `claude/tur16`:** `SubtitleCharset`, `SubtitleSession`, `OpenSubtitlesProvider`, `foreign_audio` bağlantısı.

Bölüşme 5 saatlik kalan limite göre: Antigravity %100, Claude %84, Codex %67.

### Altyazı, ikinci parça (`claude/tur16`)

- `vidshrink_core::subtitles::charset`: altyazı dosyasının karakter kodlaması. 282 dosya örneği ve 42 dil C# ile aynı sonucu veriyor.
- `vidshrink-subtitles` (yeni sandık): OpenSubtitles oturumu, araması ve indirmesi. 73 örnekte giden istekler, sonuç ve kasada kalan oturum C# ile aynı. Oturum dosyası 0.0.3 ile ortak.
- `vidshrink_ffmpeg::ffprobe::find_foreign_audio`: işaretli iz varsa dosyayı taramaz, yoksa altyazı paketlerini sayar.

C#'tan bilerek ayrılan yer: altyazının dil kodu dosya adına yalnız harf, rakam, `-` ve `_` ile girer; var olan dosyanın üstüne yarışta da yazılmaz.

Denenmeyen: gerçek OpenSubtitles hesabı ve sunucusu, macOS. Bağlı olmayan: `--altyazi-tara` bayrağı (Rust komut satırında altyazı gömme seçeneği yok) ve arayüz.

### Çalma listesi ailesi (`claude/tur17`)

- `vidshrink_core::playlist`: M3U, PLS, WPL, ZPL ve ASX okuma, M3U8 yazma, istasyon başlığı, liste adı temizleme.
- `vidshrink_core::hls_variants`: HLS yayınının kalite seçenekleri.
- `vidshrink_ffmpeg::playlists`: dosya okuma ve yazma, adlı listeler (kaydet, yeniden adlandır, sil, içe ve dışa aktar), bırakılan dosya ve klasörlerden video toplama.

91 örnek C# ile aynı sonucu veriyor. Adlı listelerin klasörü ve dosya biçimi 0.0.3 ile ortak.

C#'tan bilerek ayrılan yer: adlı liste işlemleri boş dönmek yerine nedenini söylüyor (ad geçersiz, liste boş, ad dolu, bulunamadı).

Arayüzde bağlı değil: `vidshrink-app` içindeki `playlist.rs` kendi kısa listesini kullanıyor, bu modüle geçmeli. Dosya işlemleri testi Linux'ta CI'da koşuyor; macOS denenmedi.

### Kaynak parçaları (`claude/tur18`)

- `vidshrink_core::titles`: DVD, Blu-ray ve TS başlıkları, ana içerik ve süre süzgeci. `ffprobe` yoklaması başlıkları artık `MediaInfo.titles` içinde veriyor.
- `vidshrink_core::image_sequence` ve `vidshrink_ffmpeg::sources`: resim dizisini tanıma, klasör bırakma, diziyi video gibi açma.
- `vidshrink_core::manual_crop`: ekranda çizilen kırpma çerçevesi, taşıma, kaynak pikseline çevirme.
- `vidshrink_core::loudness` ve `sources::measure_loudness`: ses yüksekliği ölçümü.
- `vidshrink_core::media_report`: dosya bilgisi penceresinin metni, 42 dilin sayı biçimiyle.
- `vidshrink_core::reservations`: aynı anda koşan iki işin aynı çıktı adını almaması.

491 yeni örnek ve 80 başlıklı yoklama örneği C# ile aynı sonucu veriyor; önceki 400 yoklama satırı değişmedi.

C#'tan bilerek ayrılan yer: C#'ın istisna fırlattığı iki girdide Rust çökmüyor (Latin dışı rakamlı dosya adı, çerçevenin dışına taşan kırpmayı taşıma).

Bağlı olmayan: arayüz, komut satırındaki `--title` ailesi, çıktıya kaynağın tarihini taşıma (`KaynakTarihi`).

## Onuncu tur

Birleşen: Codex'in kalite ölçümü (200 satır C# ile aynı, kodu değişmedi) ve Antigravity'nin kaydedici bölge, çizim, büyüteç işi. Denetim üç kusur düzeltti: ekran yakalama kayıttan önce deneniyor, çizim yeniden açılabiliyor, araç çubuğu çizim katmanının üstünde kalıyor. Kaydedici pencereleri ekranda henüz denenmedi. Önizleme, yapay zekâ planı ve kap işlemlerinin çekirdeği de (`claude/tur19`) `rust/v2`'de.

### CI

Üç görüş birleştirildi, karar:

- C# süiti yalnız C# kaynağı `main`'e girince ya da elle koşar. Gece koşumu yok; C# donduruldu.
- Rust kapısı `rust.yml`. Windows işi üç koşucuya bölündü (denetim, test, release).
- Önbellek kaldırıldı: `rust/v2`'de indirmesi 142-241 sn, derlemeden kazandırdığı bundan az.
- `rust/v2`'ye alınan commit iş dalında yeşilse yeniden sınanmaz. Birleştirme commit'i yeni olduğu için sınanır.
- İtmeden önce yerel `fmt`, `clippy` ve dokunulan paketlerin testi zorunlu. CI beklenmeden sıradaki işe geçilir; `rust/v2`'ye almak için o commit'in yeşili şarttır.
- Ortak `CARGO_TARGET_DIR` alınmadı: aynı anda derleyen üç ajan birbirinin kilidini bekler.

### Dağıtılan

- Antigravity `ag/cekirdek-baglama`: önizleme, kalite, yapay zekâ planı, kap işlemleri arayüzde.
- Codex `codex/destek-gunluk`: günlük, destek, çıktı tarihi, komut satırı başlıkları.

## On birinci tur

Birleşen: Antigravity'nin `ag/cekirdek-baglama` (önizleme, kalite, yapay zekâ planı, kap işlemleri arayüzde) ve Codex'in `codex/destek-gunluk` (günlük, destek paketi, çıktı tarihi, komut satırı başlıkları) dalları.

Denetimin düzelttikleri:

- Donanım kodlayıcısı ölçülmeden seçiliyordu: `--fast`, NVIDIA olmayan Linux'ta `av1_nvenc` seçip düşüyordu. Çekirdeğe verilen yetenek artık sorulunca ölçüyor (`Capabilities::probe`).
- Arayüz donanım hükmünü uydurma bir ölçümle veriyordu (başarılı, 120 ms). Artık arka planda gerçek yoklama koşuyor ve C#'taki sabit kaynakla karar veriliyor.
- Hızlı GPU ayarı kodlama yolunu değiştiriyordu; C#'taki gibi hız kipini değiştiriyor.
- Kabul edilen yapay zekâ planı başka dosyaya da uygulanabiliyordu. Artık dosya ve planı etkileyen bütün ayarlar aynıysa geçerli; dışarıdan gelen küçültme isteği planı hiç almıyor.
- Komut satırı başlık hataları ham anahtar yazıyordu, Türkçe cümle oldu. Destek özetindeki kültür Windows'ta boştu, dolduruldu.

Codex'in takıldığı OS 32 kilidi birleştirmeyi engellemiyor: test klasörleri artık koşum başına ayrı, kilitli dosyada takasın geri alınması testle ölçülü. O günkü kilidin sahibi bilinmiyor.

Linux ve macOS paketi `rust-yayin` akışına girdi; `rust-paket-unix` dört hedefi derleyip kurar, bir dosya küçültür, uygulamayı açar ve kaldırır. macOS Intel denemesi Apple işlemcili koşucuda Rosetta ile yapılır: Intel koşucuda Homebrew ffmpeg'i kaynaktan derlediği için süre yetmiyordu.

### Dağıtılan (on birinci tur)

- Antigravity `ag/destek-arayuz`: destek ve güncelleme arayüzü, kaydedici ile küçültme pencerelerinin ekranda denenmesi.
- Codex `codex/renk-paylasim`: doygunluk, ölçerek arama örnekleyicisi, renk yoklaması, paylaşım hedefleri.

## On ikinci tur

Birleşen: Antigravity'nin `ag/destek-arayuz` (destek ve güncelleme arayüzü, ekran okuyucu adları, uçtan uca denemeler) ve Codex'in `codex/renk-paylasim` (doygunluk, ölçerek arama örnekleyicisi, renk yoklaması, paylaşım hedefleri) dalları. Codex'in kodunda kusur bulunmadı.

Denetimin düzelttikleri:

- Kabuktan gelen küçültme isteği kullanıcının listesini siliyor, işi başlatmıyor ve yalnız son dosyayı tutuyordu. Artık C#'taki gibi hemen başlar, bütün dosyalar sıraya girer. Hedefler `accepted_shrink_targets` listesinden gelir; menüdeki 20 MB reddediliyordu.
- Hata bildirme adresi `cmd /C start` ile açılıyordu; adresteki `&` komut ayırıcı sayılabilirdi. Yerine `ShellExecuteW`.
- Kurulan sürüm bildirimi 5 saniye sonra kapanır, fare üstündeyken bekler. Günlük önizlemesi sondan gösterir. Tanı paketinin adı yerel saatle yazılır.
- `rust-paket-unix` denemeleri artık dört paketin hepsini beklemez: Apple işlemcili makine bulunamayınca Linux denemeleri de atlanıyordu.

Ekranda denenmeyenler: kaydedici pencereleri, Anlatıcı, sağ tık küçültmesi, Arapça ve Almanca düzen.

### Dağıtılan (on ikinci tur)

- Antigravity `ag/kalan-arayuz`: kaydedici pencerelerinin ekranda denenmesi, kalite arama, renk eşleme ve paylaşım hedeflerinin bağlanması, pencere ölçeği.
- Codex `codex/linux-ortam`: Linux'ta ortam tuşları ve oynatma denetimi (`vidshrink-mpris`).
- Claude: macOS'ta uygulamanın kendini güncellemesi (`vidshrink-update` içinde `bundle.rs`, `mac.rs`), denetim ve birleştirme.

### `ag/kalan-arayuz` denetimi (`claude/tur24`)

Birleşti. Düzeltilenler:

- Kalite arama dosya ya da seçenek değişince iptal oluyor; ölçüm çıkmazsa eski hedef korunuyor. İstenen kalite artık ayarlanabiliyor (varsayılan tahmini kalite); arama ölçülen profili, sahneleri ve kırpmayı kullanıyor, kabul edilmiş yapay zekâ planı varken çalışmıyor.
- Renk eşleme sonucu sıra numarasına değil ölçülen klibe uygulanıyor ve klibin o anki efektlerini koruyor. Başka video açılınca referans siliniyor.
- Paylaşım hedefi seçimi kaydediliyor, tablo C#'taki gibi program klasöründe de aranıyor, silinemeyen hedefte not çıkıyor.
- %200 arayüz ölçeği yeniden açılışta %150'ye düşüyordu.

Kalan: yükleme akışı Rust'ta yok, saklama süresi seçimi onunla gelecek. macOS güncellemesi arayüze bağlanmadı.

### `codex/linux-ortam` denetimi (`claude/tur25`)

Birleşti, düzeltme gerekmedi. Eşleme C#'ın 121 satırıyla aynı. Canlı oturum testi CI'da `dbus-run-session` altında geçti (koşum 53021985776).

Bilinen fark: salt okunur özelliğe yazma denemesinde C# `PropertyReadOnly`, zbus `UnknownProperty` döndürür. Kalan: sunucunun arayüze bağlanması.

### Dağıtılan (on üçüncü tur, taban `4a2401876`)

- Antigravity `ag/arayuz-baglari`: MPRIS ve macOS güncellemesinin uygulamaya bağlanması, kuyruk düzeltmesi, ekran denemeleri.
- Codex `codex/yukleme`: dosya yükleme ve bağlantı alma (`vidshrink-share`).
- Claude: C# uygulamasının Rust'ta karşılığı olmayan özelliklerinin dökümü, eksik çekirdek parçaları, denetim ve birleştirme.
