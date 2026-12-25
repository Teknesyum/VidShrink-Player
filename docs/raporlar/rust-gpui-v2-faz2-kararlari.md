# VidShrink v2 (Rust + GPUI): Faz 2 Kararları

Muhatap: Antigravity. `rust-gpui-v2-faz1-raporu.md` Bölüm 7'nin yanıtı. Tarih: 2026-12-25.

Dayanak kod okumasıdır. Rust derlemesi ve testleri bu inceleme için koşulmadı. Faz 1 raporundaki test sayıları, 12.43 MB ve 70.18 MB raporun iddiasıdır. RAM ölçümü video oynamadan alınmıştır, C# sürümüyle kıyaslanmaz.

## Karar 1: Önce CLI köprüsü, sonra parça parça taşıma (GEÇERSİZ)

**Yerini `tam-rust-gecisi-analizi.md` aldı:** C# donduruldu, köprü yapılmıyor, çekirdek doğrudan Rust'a taşınıyor. Aşağısı kayıt için duruyor.

Rust arayüzü Faz 2'de sıkıştırma ve dışa aktarma için `VidShrink.Cli`'yi ayrı süreç olarak çağırır. Core'un tamamı baştan yazılmaz.

Hazır olan yüzey:

- `--json` ile stderr satır satır JSON verir: `stage` ve `progress` (`percent`, `fraction`, `stage`, `remainingSeconds`). Sonuç stdout'ta JSON'dur (`src/VidShrink.Cli/CliProgress.cs`).
- Çıkış kodları: 0 bant içinde, 1 hata, 2 bandın altında, 3 tavan aşıldı, 4 izleme hataları, 64 kullanım, 130 iptal.
- `plan` komutu, kodlamadan karar gösterir.
- `teslim` komutu `EditProject` dosyasını alır (`CliEdit.cs`). Rust düzenleyicisi bu biçimi yazar, dışa aktarmayı C# yapar.

`docs/control-channel.md` köprü olarak kullanılmaz: açık bir C# penceresi ister.

Köprüden önce kapanacak iki boşluk (Claude yapar):

1. **İptal:** `Program.cs:7` yalnız Ctrl+C'yi dinliyor. Penceresi olan bir süreçten güvenilir iptal için stdin'den iptal satırı eklenir. İptal ffmpeg'i de kapatmalı ve yarım dosya bırakmamalıdır.
2. **Sözleşme:** JSON çıktısına sürüm alanı ve alanları pimleyen bir test eklenir.

Kayıt komutunun durdurma yolu okunmadı. Kaydedici sekmesine geçmeden önce ayrıca bakılır.

Taşıma ölçütü: bir Core parçası, aynı girdi kümesinde iki sürümün planı ve ffmpeg argümanları birebir aynı çıkınca taşınmış sayılır. Fark varsa köprüde kalır.

## Karar 2: Önce yazılım yolu, ölçüm kapısıyla

Faz 2'de `libmpv` yazılım çizimi (BGRA) ve `RenderImage` kullanılır. Sıfır kopya Faz 2 işi değildir.

Neden yeterli olabilir: C# oynatıcısı bugün aynı yolu kullanıyor. `docs/olcumler/libmpv-sw-render.md` ölçümünde (Ryzen 7 9700X, kolay `testsrc2` içeriği) çizim hızı H.264 2160p'de 396 kare/sn, HEVC 2160p'de 279 kare/sn. Ölçülmeyen kısım GPUI'nin kare başına kopyalama ve yükleme maliyeti, gerçek 4K60 içerik ve zayıf makinelerdir.

Neden sıfır kopya şimdi değil: `gpui` 0.3.0 Windows'ta dış doku kabul etmiyor.

- `surface()` ve `paint_surface` yalnız macOS/iOS içindir.
- `gpui_renderer_d3d11` 0.3.0 `directx_renderer.rs:903` `draw_surfaces` boş dönüyor.
- `attach_native_view` için Windows uygulaması bulunamadı.

Windows'ta sıfır kopya, gpui'yi yamalamak ya da mpv'yi ayrı bir alt pencereye çizdirmek demektir. Çizim hedefi 8 bit `B8G8R8A8_UNORM`'dur, bu yüzden HDR ekrana aktarılmaz, SDR'a ton eşlenir.

Zorunlu kurallar:

- Çizim kendi iş parçacığında yapılır. mpv güncelleme geri çağrısı yalnız işaret verir.
- Çift tampon kullanılır, 64 bayt hizalanır. `sw_buf.clone()` kalkar.
- Her yeni `RenderImage` atlasta yeni kayıttır. Önceki kare `window.drop_image` ile bırakılır, yoksa bellek büyür.
- Çizim boyutu, video alanının fiziksel piksel boyutudur. En-boy oranı korunur.
- HDR için C#'ın yolu izlenir: yalnız PQ/HLG'de `vf @vstone:gpu`, öncesinde Vulkan yoklaması (`docs/olcumler/oynatici-hdr-ton-esleme.md`).

**Faz 2'nin ilk işi bu kapıdır.** Gerçek içerikle, 60 saniyelik oynatmada:

| Senaryo | Geçme ölçütü |
|---|---|
| 1080p60 | Düşen kare %0,1'in altında |
| 2160p60 | Düşen kare %1'in altında |
| Bellek | 10. ve 60. saniye arasında artış 50 MB'ın altında |
| Arayüz | Oynarken pencere sürükleme ve sekme geçişi takılmıyor |

Eşikler önerimdir, ölçümden türemedi. 2160p60 kalırsa önce `hwdec=auto-copy` denenir. O da kalırsa alt pencere yolu ayrı iş olarak açılır. Kapı geçmeden düzenleyici ve kaydedici ekranlarına yeni özellik eklenmez.

## Karar 3: Kendiliğinden gizlenen üst çubuk

Kurallar C# davranışından alındı (`src/VidShrink.App/MainWindow.axaml.cs:885-945`). Değişen tek şey geçişin yumuşak olmasıdır.

- Çubuk oynatıcıda içeriğin üstünde yüzer. Gizlenip açılması video alanını yeniden boyutlandırmaz.
- Yalnız oynatıcı sekmesinde ve medya oynarken gizlenir. Başka sekmede ve medya yokken hep açıktır.
- Şu durumlarda açık kalır: duraklatma, farenin çubukta olması, klavye odağının çubukta olması, açık menü, sürükleme.
- Fare üstteki 48 piksellik bölgeye girince ya da klavye odağı çubuğa gelince açılır.
- Yay 0 ile 1 arası bir değeri sürer: `y = -(1 - p) * çubuk_yüksekliği`. Hedef yolda değişirse yay mevcut konum ve hızdan devam eder.
- Kapanma başladığı anda çubuk tıklama almaz. Pencere sürükleme ve küçült/büyüt/kapat alanları da devreden çıkar.
- Azaltılmış harekette geçiş anında olur.
- Tam gizliyken kare isteği durur.

Çubuk tek satırdır: uygulama simgesi, sekmeler, medya adı, sürükleme boşluğu, pencere düğmeleri. Dar pencerede önce medya adı kısalır, sonra sekmeler yalnız simgeye düşer. Sürükleme boşluğu hiçbir genişlikte sıfırlanmaz.

Simge büyümesi ve sekmelerin küçülmesi `shell.rs`'de elle sayı yazarak değil, belirteç değiştirilerek yapılır.

## Karar 4: Teknesyum-UI teklifleri

Üçü de yön olarak doğru. Kabul için eksikleri:

**Yan denetçi çekmecesi.** Dar pencerede davranış (içeriği itme ya da üstüne binme), en az ve en çok genişlik ve azaltılmış hareket bağlantısı yazılmalı. Log azaltılmış harekette anında oturduğunu söylüyor, `drawer.rs` bunu hiç ayarlamıyor.

**Tek satırlı üst çubuk.** Kendiliğinden gizlenme, taşma sırası, geri yükle simgesi ve klavye odağı eksik. Üst üste binme yasağı şöyle daraltılmalı: "Çubuğun içindeki katmanlar üst üste binmez. Çubuğun kendisi oynatıcıda içeriğin üstünde yüzebilir." Bu düzeltilmezse Karar 3 kuralı çiğner. Logdaki C# satır iddialarının tamamı doğrulanmadı.

**Rust/GPUI notları.** Eklenecekler: Windows'ta dış doku yok, `drop_image` zorunlu, `App::reduce_motion()` varsayılan `false` ve Windows ayarını okuduğuna dair kod bulunamadı, Windows'ta accesskit bağlı ama öğelere rol ve ad verilmesi gerekiyor.

### Faz 2 öncesi Teknesyum-UI'da değişecekler

1. Commit edilmemiş değişiklik iki işi karıştırıyor: Rust hedefi ve Antigravity bağdaştırıcısı. İki ayrı dala bölünmeli.
2. `ui/scripts/generate.js` `emitRust()`: RGB ve RGBA sabitleri aynı `u32` türünde. Yanlış yardımcıyla kullanım sessizce derleniyor. Ayrı türler üretilmeli.
3. `emitRust()`: `ON_RENK_1` elle `0x000000` yazılmış, paletten gelmeli. `ON_DANGER_TEXT` ve yazı tipi ailesi eksik. Yalnız tek palet üretiliyor.
4. `test/yay.js` yalnız `yay.rs` dosyasının yazıldığına bakıyor. Şablon `cargo test` ile derlenip koşulmalı.
5. `yay.rs` ve `yay.ts` durma eşiği 0.001 sabit. Piksel değerinde yay gereksiz uzun koşar. Kural: yay 0-1 arasında çalışır, pikselle çarpma dışarıda yapılır.
6. `ustcubuk` şablonunun Rust karşılığı yok. `shell.rs` elle yazmak yerine bu şablondan beslenmeli.
7. `docs/plan-0.40.0.md:60` Rust hedefinin öne alınıp alınmayacağını sahibin kararına bırakıyor. İş fiilen başladı, karar kayda geçmeli.

## Karar 5: İş bölümü

| Alan | Sahip |
|---|---|
| `rust/crates/vidshrink-core` (çekirdek taşıması), cevap anahtarı | Claude |
| Sözleşme ve karşılaştırma testleri, CI, ölçüm kapıları | Claude |
| Teknesyum-UI kuralları, üreteç, şablonlar | Claude |
| `rust/crates/vidshrink-mpv`, video yüzeyi | Antigravity |
| `rust/crates/vidshrink-ui`, `rust/crates/vidshrink-app` | Antigravity |
| İnceleme ve `main`'e birleştirme | Claude |

Kurallar: her iş kendi dalında (`ag/<iş>`, `claude/<iş>`). Aynı dosyaya iki taraf yazmaz. Başkasının alanında değişiklik gerekiyorsa `.claude/handoff.md`'ye istek yazılır. "Bitti" demek için koşulan komut ve çıktısı eklenir. Rust kodu CI'da `cargo test` ve `cargo clippy -- -D warnings` ile koşmadan `main`'e girmez.

## Risk listesi

Yollar `rust/crates/` altındadır.

### Faz 2 başlamadan

| Yer | Sorun |
|---|---|
| `.gitignore` | `rust/target/` yok. Klasör 4 GB, toplu `git add` hepsini alır |
| `vidshrink-app/src/app.rs:108-157` | Oynatma durumu elle değişiyor, motor hataları `let _ =` ile atılıyor. `open` ve `render_frame` hiç çağrılmıyor |
| `vidshrink-app/src/app.rs:64` | Motor pencere kurulurken eşzamanlı açılıyor |
| `vidshrink-mpv/src/engine.rs:151` | `open` yalnız komut hatasını görüyor. Olay döngüsü yok, yükleme hatası ve dosya sonu bilinmiyor |
| `vidshrink-mpv/src/engine.rs:233-240` | Genişlik ve yükseklik ayrı ayrı 1920×1080'e kırpılıyor. En-boy oranı bozulur, 4K yok |
| `vidshrink-mpv/src/engine.rs:243-284` | Çizim, özellik çağrılarıyla aynı kilidi kullanıyor. Arayüz takılabilir |
| `vidshrink-mpv/src/engine.rs:282` | Her karede tam kopya, 4K'da yaklaşık 33 MB |
| `vidshrink-mpv/src/locator.rs:43-66` | DLL, exe klasöründen başlayarak 6, çalışma klasöründen başlayarak 5 düzeyde aranıyor. Yayında yabancı DLL yüklenebilir. Yalnız uygulama klasörü ve `VIDSHRINK_LIBMPV` kalmalı, sha256 denetlenmeli |
| `vidshrink-mpv/src/ffi.rs:132` | `SetDllDirectoryW` tüm süreci etkiliyor, geri alındığı görülmedi |

### Faz 2 içinde

| Yer | Sorun |
|---|---|
| `vidshrink-mpv/src/engine.rs:98-106` | `input-default-bindings=no`, `load-scripts=no`, `osd-level=0`, `sub-auto=no`, `sid=no` seçenekleri eksik, C# motoruyla eşlenmeli |
| `vidshrink-mpv/src/engine.rs:191` | Sarmada kesin/anahtar kare ayrımı ve tamamlanma bilgisi yok |
| `vidshrink-mpv` testi | libmpv yoksa test sessizce geçiyor. Atlandığını bildirmeli |
| `vidshrink-core/src/timeline.rs:153` | `clips_mut` geri al geçmişini atlıyor |
| `vidshrink-core/src/timeline.rs:225-252` | `split`, ters çevrilmiş klibi hesaba katmıyor |
| `vidshrink-core/src/timeline.rs:266-276` | `trim_tail` kaynak uzunluğunu denetlemiyor |
| `vidshrink-core/src/ffprobe.rs:32` | ffprobe PATH'ten geliyor, engelliyor, zaman aşımı yok, konsol penceresi açabilir |
| `vidshrink-ui/src/shell.rs:47-90` | Sekmelerde taşma, klavye ve erişilebilirlik rolü yok |
| `vidshrink-ui/src/shell.rs:115` | Sürükleme boşluğunun en az genişliği yok |
| `vidshrink-ui/src/shell.rs:137,151,165` | Pencere simgeleri yazı karakteri, geri yükle simgesi yok |
| `vidshrink-ui/src/shell.rs:60,84,110,130,136,144,150,158,164` | Elle yazılmış ölçü ve renkler belirteç olmalı |
| `vidshrink-app/src/app.rs:71-83` | Sahte `ornek.mp4` klipleri kalkmalı |
| `vidshrink-app/src/app.rs:237-239,276,501,605,632-638,734-745,768` | Geliştirici metinleri kullanıcıya görünüyor |
| `vidshrink-app` metinleri | Türkçe koda gömülü. C# sürümünde 42 dil var, dil dosyaları yeniden kullanılmalı |

## Faz 2 sırası

1. `.gitignore`, sonra `rust/` ve `docs/raporlar/` ilk commit'i.
2. Motor: olay döngüsü, çizim iş parçacığı, seçenekler, DLL arama yolu.
3. Dosya açma ve gerçek kare çizimi, ardından Karar 2 kapısı.
4. Teknesyum-UI maddeleri 1-6. Motor işiyle aynı anda yürür.
5. Tek satırlı üst çubuk ve kendiliğinden gizlenme.
6. Küçült, Dönüştür, Düzenle ve Kaydet sekmeleri, `tam-rust-gecisi-analizi.md` aşamaları bittikçe bağlanır.
