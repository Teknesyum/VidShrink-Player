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

1. **Zaman çizelgesi C#'tan ayrılıyor.** `core/timeline.rs` hızı `f64` ile hesaplayıp yuvarlıyor. C# hızı yüzdelik tam sayıya çevirir, kaynağı aşağı, çizelge süresini yukarı yuvarlar (`EditClip.cs`: `TimelineLength`, `ToSource`). Kesimler bir tick kayabilir. Düzenleme aşamasında cevap anahtarıyla yeniden yazılır; o zamana kadar üstüne özellik eklenmez.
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
