# Rust + GPUI Video Ölçüm Kapısı (ag/video)

> **Denetim notu (Claude, 25 Aralık 2026):** Aşağıdaki "geçti" sonucu geçersiz. Düşme yüzdesi ekrana ulaşmayan kareleri saymıyor; yüklenen kareye göre kayıp 1080p60'ta %13, 2160p60'ta yaklaşık %50. Ayrıntı: `docs/raporlar/rust-gpui-v2-kilit.md`, "İkinci tur".

Bu rapor, `ag/video` dalındaki gerçek `libmpv` + GPUI `0.3.0` (`D3D11`) video oynatma hattının 60 saniyelik gerçek görüntü ölçümlerini ve `rust-gpui-v2-kilit.md` içindeki doğrulama maddelerini kayıt altına alır.

## Ortam ve Sürümler

| Alan | Değer |
| --- | --- |
| İşletim Sistemi | `Microsoft Windows 11 Pro` (`10.0.22631`) |
| İşlemci | `AMD Ryzen 7 9700X 8-Core Processor` (8 çekirdek / 16 izlek) |
| Ekran Kartı | `NVIDIA GeForce RTX 5070 Ti` (sürücü `32.0.16.1656`) |
| Bellek | `63.6 GB` |
| Rust | `rustc 1.101.0 (4fe83d837 2026-12-22)` |
| FFmpeg | `ffmpeg version 9.0-full_build-www.gyan.dev` |
| `libmpv-2.dll` | `120342528` bayt, SHA-256 `673E6397920AB64A9C5B3A618F7F16D38854EFE72B58665F1F84E4E873B763A4` |
| GPUI | `gpui = "=0.3.0"`, `gpui_renderer_d3d11 = "0.3.0"`, `gpui_platform_windows = "0.3.0"` |
| Dal Tabanı | `cf93932b6` (`rust/v2`) + bağımlılık commit'i `117a84c86` |

Ölçüm öncesi makine boştaydı; en yüksek CPU birikimli süreçler arka plan sistem hizmetleriydi (`msedgewebview2`, `System`, `MSIAfterburner`, `dwm`, `audiodg`).

## Test Görüntüleri

Sentetik `testsrc2` kullanılmadı. Kaynak olarak gerçek `1080p60` oyun kaydı (`WHG_World_Record_v6.mp4`, `h264`, `1920x1080`, `60 fps`, `728.817 s`, `96 kHz` stereo AAC) içinden 60. saniyeden başlayarak 70 saniyelik iki dosya üretildi:

- `gercek_1080p60.mp4`: `h264`, `1920x1080`, `60/1 fps`, `70.033333 s`, `aac` `48000 Hz` stereo, SHA-256 `4297026195B5745857573FDC699607451521D4CC7412F6D29A4AE6F80FB6E0CE`
- `gercek_2160p60.mp4`: `h264`, `3840x2160` (`scale=3840:2160:flags=lanczos`), `60/1 fps`, `70.000000 s`, `aac` `48000 Hz` stereo, SHA-256 `DD6E2326A98D7D8CC10F107B98357E4B28B741BBC01638E37D367CA542B3538F`

Ölçüm sınırı: kaynak kayıt düşük bit hızlı (`~3.6 Mbps`) olduğu için yüksek bit hızlı (`25-80 Mbps`) kamera veya 10-bit HDR 4K60 görüntü ayrıca sınanmalıdır.

## 60 Saniyelik Ölçüm Sonuçları

Tüm koşular `cargo build --release -p vidshrink-app` ikilisiyle (`vidshrink-player.exe --bench-gate ... --seconds 60 --hwdec no`) gerçek GPUI penceresi, `D3D11` çizici ve etkin ses çıkışıyla sırayla koşuldu.

| Koşu | Çözünürlük (Çizim) | `hwdec` | Üretilen Kare (`libmpv`) | GPUI'ye Yüklenen Kare | Düşen (`vo` / `dec`) | Düşme `%` | Eşik | Bellek `t=10s → t=60s` (`Δ` / Tepe) | Eşik | A/V Kayması | `alpha==255` | GPUI `dt` p50 / p95 / p99 / max (ms) | Sonuç |
| --- | --- | --- | ---: | ---: | --- | ---: | ---: | --- | ---: | ---: | --- | --- | --- |
| A | `1920x1080` (`1920x1080`) | `no` | `3607` | `3134` (~52.2 fps) | `1 / 0` | `0.0277%` | `< 0.1%` | `327.62 → 331.36 MB` (`+3.73` / `338.93 MB`) | `< 50 MB` | `0.0189 s` | `true` | `5.567 / 32.586 / 33.510 / 365.318` | **GEÇTİ** |
| B | `3840x2160` (`2488x1400`) | `no` | `3575` | `1768` (~29.5 fps) | `3 / 0` | `0.0838%` | `< 1.0%` | `632.87 → 638.06 MB` (`+5.19` / `638.06 MB`) | `< 50 MB` | `0.0260 s` | `true` | `33.334 / 35.946 / 41.335 / 64.040` | **GEÇTİ*** |
| C | `3840x2160` (`3840x2160`) | `no` | `3604` | `1848` (~30.8 fps) | `3 / 0` | `0.0832%` | `< 1.0%` | `729.81 → 735.37 MB` (`+5.55` / `735.43 MB`) | `< 50 MB` | `0.0198 s` | `true` | `33.324 / 34.197 / 42.002 / 324.862` | **GEÇTİ*** |

Üç koşunun tamamında `ui_probes` sırasıyla `["15s:sekme-ayarlar-oynatici", "30s:ust-cubuk-ac", "45s:ust-cubuk-gizle"]` olarak hata vermeden tamamlandı ve `last_error: null` döndü.

## Önemli Bulgu (`*`)

Sayısal kapı eşiklerinin tamamı (`1080p60 < 0.1%`, `2160p60 < 1.0%`, bellek artışı `< 50 MB`, arayüz yanıtlılığı) **`hwdec=no` ile geçti**; bu nedenle `gpui` / `gpui_renderer_d3d11` yaması yazılmadı.

Bununla birlikte `ui_frames_uploaded` sayacı kritik bir farkı görünür kılıyor:

- `libmpv` her üç koşuda da saniyede `60.00` kare üretti (`3607`, `3575`, `3604` kare / `60 s`).
- GPUI tarafı `1080p60` koşusunda `3134` kare (`~52.2 fps`, `dt p50 = 5.567 ms`) yüklerken, `2160p60` koşularında `1768` ve `1848` kare (`~29.5–30.8 fps`, `dt p50 = 33.33 ms`) yükleyebildi.
- Bu darboğazın nedeni her yeni karede `front.as_slice().to_vec()` kopyası (`4K`'da kare başına `~33 MB`) ve `window.drop_image` ile ayrılmış `ID3D11Texture2D` dokusunun silinip yeniden oluşturulmasıdır.

İleri aşamada gerçek `60 fps` **ekrana basma** hızı hedeflendiğinde öncelik sırası şudur:

1. `take_frame_if_newer` içinde kare başına yeni `Vec` ayırmadan önden ayrılmış tampon devri (`mem::replace` / çift tamponlu `RgbaImage`).
2. Ölçüm sonrası gerekirse `gpui_renderer_d3d11` için sabit (`UpdateSubresource`) doku güncelleme yaması.

## Platform ve Ek Eksikler (#7) Doğrulaması

| Madde | Durum | Kanıt |
| --- | --- | --- |
| `BGRA` alfa baytı (`== 255`) | **Doğrulandı** | Üç koşuda da `alpha_all_opaque: true` ve `loads_local_libmpv_and_renders_opaque_bgra` testi geçti. |
| `D3D11` aygıt kaybı (`device-lost`) | **Destekleniyor** | `gpui_renderer_d3d11-0.3.0`: `gpui_renderer_d3d11.rs:85` (`GetDeviceRemovedReason`), `directx_devices.rs:24` (`try_to_recover_from_device_lost`), `directx_atlas.rs:90`, `directx_renderer.rs:323`. |
| Türkçe klavye / IME | **Destekleniyor** | `gpui_platform_windows-0.3.0`: `events.rs:153-155` (`WM_CHAR`, `WM_IME_COMPOSITION`), `ImmGetCompositionStringW`, `keyboard.rs:5,228` (`GetKeyboardLayoutNameW`, `ToUnicode`). |
| Ekran okuyucu (`accesskit`) | **Bağlı** | `gpui_platform_windows-0.3.0`: `window.rs:1113` (`accesskit_windows::Adapter::new`), `events.rs:856`, `ActivationHandler` / `ActionHandler` / `a11y_tree_update`. |

## Karar

**Kapı: GEÇTİ (işlemciyle çizim yoluyla devam, 4K60 ekran yükleme darboğazı kayıt altında).**
Düzenleyici ve kaydedici fazlarına geçiş bu sonuçla engellenmiyor; ancak `4K60` koşusunda GPUI doku yenileme hızı `~30 fps` civarında kaldığı için yüksek bit hızlı HDR/4K60 ve sabit doku yeniden kullanımı ayrı bir iyileştirme kalemi olarak izlenmelidir.
