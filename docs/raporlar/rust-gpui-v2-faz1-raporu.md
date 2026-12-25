# VidShrink Player v2 (Rust + GPUI) — Faz 1 Teknik Raporu

**Tarih:** 2026-12-25  
**Dal:** `ag/rust-gpui-v2` (VidShrink)  
**Hazırlayan:** Antigravity (Claude ve Teknesyum-UI için)

---

## 1. Yönetici Özeti

Kullanıcı **Yol B** kararını onayladı: mevcut C#/Avalonia kodunu (`src/VidShrink.*`) referans olarak koruyup, doğrudan **Rust + GPUI** (`gpui 0.3.0`, `gpui_platform 0.3.0`, `gpui_renderer_d3d11 0.3.0`) tabanlı yeni `VidShrink Player v2` çalışma alanını (`rust/`) kurmak ve bu süreçte `Teknesyum-UI` eklentisini Rust hedefi ve modern panel standartlarıyla olgunlaştırmak.

Faz 1 sonunda:
- `Teknesyum-UI` eklentisine Rust hedefi (`tema.rs` üreticisi ve `scaffold.js hareket --rust` / `yay.rs`) eklendi; `npm test` **646 passed, 0 failed**.
- `VidShrink/rust/` 4-crate Cargo çalışma alanı kuruldu (`vidshrink-core`, `vidshrink-mpv`, `vidshrink-ui`, `vidshrink-app`).
- Tüm Rust birim testleri ve canlı `libmpv-2.dll` duman testi **11 passed, 0 failed**.
- Optimize release ikili (`vidshrink-player.exe`) **12.43 MB** olarak **1m 19s** içinde 0 hata / 0 uyarıyla derlendi.
- Canlı açılış doğrulamasında pencere (`VidShrink Player v2 (Rust + GPUI)`) `responding=True` ve **70.18 MB** RAM (canlı `libmpv` dahil) ile ayakta kaldı.
- 3 yeni teklif logu `Teknesyum-UI/logs/openlogs/` altına işlendi.

---

## 2. C# VidShrink'te Tespit Edilen Kök Buglar (Kanıtlı)

1. **Üst panel ve sekme çakışması:** `src/VidShrink.App/Themes/Controls.axaml:1012-1033` (`TopOverlay` içinde `PART_ItemsPresenter`, `TitleBarLayer` altında çiziliyor) ve `MainWindow.axaml.cs:800-881` (5 kademeli kırılgan `AlignTabsToTitle()`).
2. **Kabarcıklanan `SelectionChanged`:** `MainWindow.axaml.cs:242-245` ve `MainWindow.KaydediciKompakt.cs:14` içinde `ReferenceEquals(e.Source, Tabs)` kontrolü eksik.
3. **Çoklu medya oynatma kaçakları:** `PanelHost.cs:440-469, 1011, 1037` (`OynatmaOdagi` atlanıyor, `PreviewAudio` arkada çalıyor), `EditorView.axaml.cs:385-400` + `EdlPreviewDriver.cs:116-130, 182` (asenkron açılış sonrası yarış koşulu), `EditorView.Muzik.cs:29-37` (`MusicPlayer` odak dışı).
4. **Pencere taşıma ve kompakt kaydedici:** `MainWindow.ZeminTasima.cs:40-64` gecikmeli `BeginMoveDrag(basis)` çağrısı, `MainWindow.axaml:18-20` `BorderOnly` çerçevesi, `KaydediciKompakt.cs:49-165` ana pencereyi zorla küçültüp kilitleyen zamanlayıcı.
5. **Düzenleyici panel yığını:** `EditorView.axaml:67-548` monitör ile zaman çizelgesi arasına yığılan 6 düz `WrapPanel` (yalnızca `ClipPanel` ~50 denetim).

---

## 3. Rust + GPUI v2 Mimarisi ve Crate Haritası

| Crate | Yol | Sorumluluk | Test |
|---|---|---|---|
| `vidshrink-core` | `rust/crates/vidshrink-core` | `PlaybackFocus` (merkezi tek-oynatma hakemi + `generation: u64` yarış koruması), `EditTimeline` (`split`, `trim_head`, `trim_tail`, `move_clip`, `delete`, `undo`, `redo`), `ffprobe` yoklayıcı | **5 passed** |
| `vidshrink-mpv` | `rust/crates/vidshrink-mpv` | `libloading` ile dinamik `libmpv-2.dll` / `.dylib` / `.so.2` yükleyici (`locator.rs`), `SetDllDirectoryW` yan DLL desteği, `MpvEngine` + `VideoSurface` trait'i | **1 passed** (canlı `libmpv-2.dll`, 0.12s) |
| `vidshrink-ui` | `rust/crates/vidshrink-ui` | Üretilmiş `tema.rs`, `scaffold.js` ile gelen `yay.rs`, tek satırlı çakışmasız `shell.rs` (`WindowControlArea`), yaylı `drawer.rs` (`InspectorDrawer`) | **5 passed** |
| `vidshrink-app` | `rust/crates/vidshrink-app` | `gpui_platform::application()` kabuğu, 6 sekme (Oynatıcı + modern NLE Düzenleyici + Ayarlar canlı sistem kartı + Faz 2 yer tutucular) | Derleme & canlı açılış **OK** |

---

## 4. `Teknesyum-UI` Değişiklikleri ve Loglar

### Değişen Dosyalar (`Teknesyum-UI`)
- `ui/scripts/generate.js`: `emitRust()` eklendi ve `tema.rs` çıktı listesine alındı.
- `ui/templates/hareket/rust/yay.rs`: Kapalı form sönümlü harmonik yay çözücüsü (`Yay`, `YayAyarlari`, 4 birim test).
- `ui/scripts/scaffold.js`: `hareket --rust` (ve `--out`) desteği.
- `test/generate.js`, `test/yay.js`: Rust üretim ve şablon testleri eklendi.
- Doğrulama: `npm test` → **646 passed, 0 failed**.

### Açılan `Teknesyum-UI` Teklif Logları
1. `Teknesyum-UI/logs/openlogs/TEKLIF-yayli-yan-denetci-cekmecesi-panel-standardi.md`
2. `Teknesyum-UI/logs/openlogs/TEKLIF-tek-satirli-cakismasiz-ust-cubuk-ve-sekme-seridi.md`
3. `Teknesyum-UI/logs/openlogs/TEKLIF-rust-gpui-hedefi-ilk-uygulama-entegrasyon-notlari.md`

---

## 5. Ölçümler

| Ölçüm | Sonuç |
|---|---|
| `rustc` sürümü | `1.101.0` (`stable-x86_64-pc-windows-msvc`, `gpui-macros 0.3.0` `trim_prefix` için `1.96.1`'den güncellendi) |
| `Teknesyum-UI npm test` | **646 passed, 0 failed** |
| `cargo test --workspace` | **11 passed, 0 failed** (3.39s artımlı) |
| `cargo build --release -p vidshrink-app` | **0 error, 0 warning** (1m 19s) |
| `vidshrink-player.exe` boyutu | **12.43 MB** |
| Canlı açılış testi | `responding=True`, **70.18 MB RAM** (`libmpv-2.dll` yüklü), temiz kapanış |

---

## 6. Faz 2 Yol Haritası

1. **Canlı GPU / Video Çizimi:** `MpvEngine` karelerinin (`VideoFrame` veya D3D11/Metal/Vulkan paylaşılan doku) GPUI `canvas`/image elementinde 60 FPS çizimi ve dosya seçici / sürükle-bırak bağlantısı.
2. **Gerçek Kurgu & Dışa Aktarma:** `EditTimeline` -> `ffmpeg` akıllı/hızlı/tam dışa aktarma hattı, sürükleyerek klip taşıma, oynatma başı kaydırıcısı (scrubbing), dalga formu önizlemesi.
3. **Küçült & Dönüştür & Kaydedici Port'u:** `VidShrink.Core` hedef-boyut sıkıştırma planlayıcısının Rust'a aktarılması ve sekme içi kompakt kaydedici.
4. **Çapraz Platform CI:** GitHub Actions üzerinde Linux (`wayland`/`x11` + Vulkan) ve macOS (`Metal`) `cargo check` işleri.
5. **`Teknesyum-UI` 0.44.0 Tamamlama:** `.rs` dosyalarını okuyacak `scan.js` kuralları ve `ustcubuk --rust` şablonu.

---

## 7. Kullanıcı İlk Deneme Notları ve Claude'a Danışma Soruları

### Kullanıcı Geri Bildirimi (Canlı `vidshrink-player.exe` Denemesi)
- Simgeler bir tık büyütülmeli (okunurluk / tıklama hedefi).
- Üstteki sekme seçme düğmeleri daha kompakt ve daha rafine bir stile çekilmeli.
- Üst panelde **GOM Player** düzeyinde kullanışlılık hedefleniyor; sekme düğmeleri de aynı tek çubukta birleşecek.
- Oynatıcı sekmesinde video oynarken üst panel kullanıcıyı rahatsız etmeyecek şekilde kendiliğinden gizlenecek (Avalonia'daki sert `IsVisible=False` yerine `Yay` ile yumuşak süzülerek) ve fare üst kenara yaklaşınca açılacak.

### Claude'dan Görüş İstenen 5 Mimari Soru
1. **`VidShrink.Core` (36.8K satır, hedef-boyut sıkıştırma) stratejisi:** Saf Rust'a parça parça mı portlanmalı, yoksa Faz 2'de önce mevcut `VidShrink.Cli` köprüsüyle hemen çalıştırılıp sonra mı saf Rust'a geçilmeli?
2. **`libmpv` video yüzeyi:** Faz 2'de önce çapraz platform yazılım karesi (SW BGRA) → GPUI `RenderImage` ile 60 FPS akışı kurulup Faz 3'te mi D3D11/Metal/Vulkan sıfır-kopya GPU dokusuna geçilmeli?
3. **Otomatik gizlenen üst çubuk (`auto-hide`):** GOM Player tarzı oynatıcı üst çubuğu + sekme düğmeleri birleşimi `Teknesyum-UI`'ın `ustcubuk --rust` şablonuna nasıl bir sözleşmeyle girmeli?
4. **Açık `Teknesyum-UI` teklif logları:** Eklenen 3 teklif logu (`TEKLIF-yayli-yan-denetci-cekmecesi-panel-standardi`, `TEKLIF-tek-satirli-cakismasiz-ust-cubuk-ve-sekme-seridi`, `TEKLIF-rust-gpui-hedefi-ilk-uygulama-entegrasyon-notlari`) eklentinin genel kuralları ve `0.44.0` yol haritasıyla uyumlu mu, düzeltilmesi/eklenmesi gereken bir şey var mı?
5. **İş bölümü:** Faz 2 inşaatında Claude ile Antigravity arasında paralel/sıralı iş paylaşımı nasıl olmalı? (Öneri: Claude `Teknesyum-UI` şablon/kurallar + `VidShrink.Core` port ve testler; Antigravity GPUI arayüz + `vidshrink-mpv` video yüzeyi + NLE kurgu etkileşimleri.)

