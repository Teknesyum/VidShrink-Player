# Rust + GPUI Video Ölçüm Kapısı (İkinci Tur — ag/kucult)

Bu rapor, `ag/kucult` dalında (`0ce946007` tabanı) kare yolundaki darboğazın ölçülüp düzeltilmesinden sonraki 60 saniyelik gerçek görüntü sonuçlarını içerir. Yeni kapı ölçütü `rust-gpui-v2-kilit.md` İkinci Tur kararıyla **`1 - yüklenen / üretilen`** olarak uygulanmış ve her iki sayaç da ölçüm başlangıcında sıfırlanmıştır.

## Ortam ve Ekran

| Alan | Değer |
| --- | --- |
| İşletim Sistemi | `Microsoft Windows 11 Pro` (`10.0.22631`) |
| İşlemci | `AMD Ryzen 7 9700X 8-Core Processor` (8 çekirdek / 16 izlek) |
| Ekran Kartı | `NVIDIA GeForce RTX 5070 Ti` (sürücü `32.0.16.1656`) |
| Ekran Modu | `2560x1440 @ 180 Hz` |
| Bellek | `63.6 GB` |
| Rust | `rustc 1.101.0 (4fe83d837 2026-12-22)` |
| `libmpv-2.dll` | `120342528` bayt, SHA-256 `673E6397920AB64A9C5B3A618F7F16D38854EFE72B58665F1F84E4E873B763A4` |
| GPUI | `gpui = "=0.3.0"`, `gpui_renderer_d3d11 = "0.3.0"`, `gpui_platform_windows = "0.3.0"` |

## Ne Değişti?

İlk turdaki `%13.1` (`1080p60`) ve `%48.7–50.5` (`2160p60`) ulaşmayan kare kaybı için **`gpui` yaması yazılmadı**. İki temel hata doğrudan kendi kodumuzda düzeltildi:

1. `vidshrink-mpv/src/engine.rs`: `frame_gate` kilidi altında yapılan `front.as_slice().to_vec()` kopyası kaldırıldı. `take_frame_if_newer` artık `guard.front.take()` ile **O(1) sıfır kopyalı** tampon devri yapıyor; `mpv-render` iş parçacığı kilit beklemeden doğrudan `Vec<u8>` içine çiziyor.
2. `vidshrink-mpv/src/engine.rs`: Her `render()` karesinde `set_viewport_size` çağrısının boyut değişmediği halde `update_signal.notify()` tetiklemesi engellendi.
3. `vidshrink-app/src/bench.rs` ve `app.rs`: Başlangıçta hem `frames_rendered` hem `ui_frames_uploaded` sayaçları sıfırlandı; `frame_take`, `image_wrap`, `drop_image`, `render_fn`, `frame_dt`, `mpv_render` ve `mpv_alpha` süreleri ayrı ayrı ölçüldü.

## Test Görüntüleri

Kaynak: `WHG_World_Record_v6.mp4` (`60. saniye`den `70 saniye`, `48 kHz` stereo AAC):

- `gercek_1080p60.mp4`: `h264`, `yuv444p`, `1920x1080`, `60/1 fps`, `70.033333 s`, `bit_rate=2249635` (mpv `video-bitrate`: `3.61 Mb/s`), SHA-256 `4297026195B5745857573FDC699607451521D4CC7412F6D29A4AE6F80FB6E0CE`
- `gercek_2160p60_yuksek_bit.mp4`: `h264`, `yuv420p`, `3840x2160`, `60/1 fps`, `70.000000 s`, `bit_rate=31249436` (mpv `video-bitrate`: `45.27 Mb/s`), SHA-256 `E1D1F5D0D455372D2C8AFF0F1D7F8BBC7762673F1113BAECEB1D945A75CBECF6`
- `gercek_2160p60_hdr.mp4`: `hevc`, `yuv420p10le`, `bt2020nc` / `smpte2084` / `bt2020`, `3840x2160`, `60/1 fps`, `70.000000 s`, `bit_rate=1023350`, SHA-256 `72C5AA30CA1939EC84FE9930F1852185FB40AC245BD796D4EC52E9726C7D86F9`

## 60 Saniyelik Ölçüm Sonuçları

| Koşu | Medya (Çizim) | `hwdec` | Üretilen (`libmpv`) | GPUI'ye Yüklenen | Üzerine Yazılan | **Ulaşmayan (`1 - yük./ür.`)** | `mpv` Düşme (`vo/dec`) | Bellek `t=10→60s` (`Δ` / Tepe) | A/V Kayması | `alpha==255` | Sonuç |
| --- | --- | --- | ---: | ---: | ---: | ---: | --- | --- | ---: | --- | --- |
| Eski A (`ag/video`) | `1080p60` (`1920x1080`) | `no` | `3607` | `3134` | — | `%13.11` | `1 / 0` (`%0.0277`) | `327.62→331.36` (`+3.73` / `338.93 MB`) | `0.0189 s` | `true` | GEÇMEDİ |
| **Yeni A** | `1080p60` (`1920x1080`) | `no` | `3580` | `3579` | `1` | **`%0.0279`** (`< %0.1`) | `1 / 0` (`%0.0279`) | `306.04→309.23` (`+3.19` / `309.36 MB`) | `0.0264 s` | `true` | **GEÇTİ** |
| **Yeni B** | `4K60 45.3 Mb/s` (`2488x1400`) | `no` | `3589` | `3586` | `3` | **`%0.0836`** (`< %1.0`) | `1 / 0` (`%0.0279`) | `625.48→638.19` (`+12.71` / `640.84 MB`) | `0.0293 s` | `true` | **GEÇTİ** |
| **Yeni C** | `4K60 45.3 Mb/s` (`3840x2160`) | `no` | `3589` | `3589` | `0` | **`%0.0000`** (`< %1.0`) | `1 / 0` (`%0.0279`) | `705.11→715.29` (`+10.18` / `719.37 MB`) | `0.0286 s` | `true` | **GEÇTİ** |
| **Yeni D** | `4K60 HDR10` (`2488x1400`) | `no` | `3501` | `3498` | `3` | `%0.0857` (`< %1.0`) | **`88 / 0`** (`%2.4519`) | `1334.43→1315.03` (`-19.40` / `1360.77 MB`) | `0.0303 s` | `true` | Ulaşım GEÇTİ / `mpv vo` %2.45 |
| **Yeni E** | `4K60 HDR10` (`2488x1400`) | `auto-copy` (`d3d11va-copy`) | `3431` | `3429` | `2` | `%0.0583` (`< %1.0`) | **`170 / 0`** (`%4.7209`) | `809.71→811.76` (`+2.05` / `843.12 MB`) | `0.0183 s` | `true` | Ulaşım GEÇTİ / `mpv vo` %4.72 |
| **Yeni F** | `4K60 HDR10` `vf pre` (`2488x1400`, önbellekli UI) | `no` | `3554` | `3553` | `2` | **`%0.0281`** (`< %1.0`) | **`43` (`0..10s`: `43`, `10..60s`: `0`)** / `0` | `1340.58→1320.36` (`-20.22` / `1349.54 MB`) | `0.0230 s` | `true` | **GEÇTİ** (kararlı durum `0` düşme) |

Tüm koşularda `ui_probes` (`["15s:sekme-ayarlar-oynatici", "30s:ust-cubuk-ac", "45s:ust-cubuk-gizle"]`) hatasız tamamlandı ve `last_error: null` döndü.

## Ayrı Ayrı Ölçülen Aşama Süreleri (ms)

| Koşu | `frame_dt` p50 / p95 / p99 / max | `mpv_render` avg / max | `mpv_alpha` avg / max | `frame_take` p50 / max | `image_wrap` p50 / max | `drop_image` p50 / p95 / max | `render_fn` p50 / p95 / max |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Yeni A (`1080p60`) | `5.551 / 5.823 / 5.949 / 7.577` | `16.498 / 18.948` | `0.000 / 0.001` | `0.000 / 0.084` | `0.000 / 0.108` | `0.005 / 0.008 / 0.169` | `0.026 / 0.118 / 0.399` |
| Yeni B (`4K60 vp`) | `5.513 / 6.008 / 6.178 / 6.965` | `16.578 / 41.786` | `0.000 / 0.007` | `0.000 / 0.001` | `0.000 / 0.104` | `0.937 / 1.126 / 2.301` | `0.035 / 1.078 / 2.381` |
| Yeni C (`4K60 native`) | `5.587 / 6.053 / 6.172 / 10.004` | `16.568 / 18.829` | `0.000 / 0.009` | `0.000 / 0.088` | `0.000 / 0.226` | `2.202 / 2.632 / 5.739` | `0.032 / 2.480 / 5.811` |
| Yeni D (`HDR10 sw`) | `5.555 / 6.069 / 6.365 / 13.780` | `16.510 / 39.783` | `0.000 / 0.005` | `0.000 / 0.015` | `0.000 / 0.100` | `1.339 / 1.646 / 2.624` | `0.042 / 1.593 / 2.688` |
| Yeni E (`HDR10 auto-copy`) | `5.546 / 6.013 / 6.266 / 23.373` | `16.416 / 36.476` | `0.000 / 0.017` | `0.000 / 0.007` | `0.000 / 0.186` | `1.223 / 1.708 / 2.668` | `0.037 / 1.567 / 2.741` |
| Yeni F (`HDR10 vf pre`, önbellekli UI) | `5.553 / 5.960 / 6.188 / 44.581` | `16.525 / 38.973` | `0.000 / 0.001` | `0.000 / 0.002` | `0.000 / 0.267` | `1.298 / 1.599 / 2.215` | `0.048 / 1.550 / 19.868` |

`mpv_render_avg_ms ≈ 16.5 ms`, `BLOCK_FOR_TARGET_TIME = 1` nedeniyle `60 fps` kare zamanlama beklemesini içerir. Arayüz tarafındaki en büyük tek maliyet **`drop_image`**'dır (`1080p`: `0.005 ms`, `2488x1400`: `0.937 ms`, `3840x2160`: `2.202 ms`). `frame_take` ve `image_wrap` sıfıra yakındır (`p50 = 0.000 ms`).

## Platform ve Ek Eksikler (#7) Doğrulaması

| Madde | Durum | Kanıt |
| --- | --- | --- |
| `BGRA` alfa baytı (`== 255`) | **Doğrulandı** | Beş koşunun tamamında `alpha_all_opaque: true` ve `mpv_alpha_avg_ms = 0.000`. |
| `D3D11` aygıt kaybı (`device-lost`) | **Destekleniyor** | `gpui_renderer_d3d11-0.3.0`: `gpui_renderer_d3d11.rs:85` (`GetDeviceRemovedReason`), `directx_devices.rs:24`, `directx_atlas.rs:90`, `directx_renderer.rs:323`. |
| Türkçe klavye / IME | **Destekleniyor** | `gpui_platform_windows-0.3.0`: `events.rs:153-155` (`WM_CHAR`, `WM_IME_COMPOSITION`), `ImmGetCompositionStringW`, `keyboard.rs:5,228` (`GetKeyboardLayoutNameW`, `ToUnicode`). |
| Ekran okuyucu (`accesskit`) | **Bağlı** | `gpui_platform_windows-0.3.0`: `window.rs:1113` (`accesskit_windows::Adapter::new`), `events.rs:856`. |

## Karar

- **SDR `1080p60` ve yüksek bit hızlı `45.3 Mb/s` `4K60`: GEÇTİ** (`gpui` yaması gerekmedi). Ulaşmayan kare oranları `%0.0279` (`1080p60`), `%0.0836` (`4K60 viewport`) ve `%0.0000` (`4K60 native`).
- **`10-bit HDR10` `4K60` + C# birebir `target-prim=bt.709`, `target-trc=bt.1886`, `vf pre @vstone:gpu`: GEÇTİ (kararlı durum).** İlk önbelleksiz UI koşusunda `render_player_tab` içinde her karede `mpv_get_property_string` çağrıldığı için `render_fn p95` `23.376 ms`'ye çıkmıştı. `speed`, `repeat_file`, `rotation` ve `tone_mapping` durumları önbelleğe alınınca (Yeni F): `3553/3554` yüklendi (`%0.0281` ulaşmayan), `render_fn p50 = 0.048 ms` / `p95 = 1.550 ms`, `vo_dropped_startup_0_to_10 = 43` (yalnız ilk Vulkan bağlam açılışı), **`vo_dropped_t10_to_end = 0`**, bellek `Δ = -20.22 MB`.

## Üçüncü Tur Güncellemesi — Yalnız Yeni Kare Sayacı ve Yüksek Bit Hızlı HDR Kaynak Durumu

Üçüncü turda `ReadyFrame` ve `VideoFrame` yapısına `is_new_frame: bool` alanı eklendi (`vidshrink-mpv/src/engine.rs`). Yeniden çizim kareleri `redraws_uploaded` sayacına ayrıldı (`app.rs`), `frames_overwritten` yalnız yeni bir karenin tüketilmeden başka bir yeni kareyle ezilmesinde artacak şekilde düzeltildi ve `bench.rs` içindeki `.max(0.0)` kıstırması kaldırıldı (`undelivered_percent`).

### Gerçek `h264_1080p60.mp4` (`12.76 Mb/s`, 35 sn klip / 60 sn pencere)

| Alan | Değer |
| --- | ---: |
| `frames_rendered` (`libmpv`, yeni kare) | `2101` |
| `ui_frames_uploaded` (yalnız yeni kare) | `2099` |
| `ui_redraws_uploaded` (yeniden çizim) | `0` |
| `overwritten_frames` | `2` (`2099 + 2 = 2101`) |
| `undelivered_percent` (kıstırmasız) | `%0.0952` (`< %0.1`) |
| `vo_dropped_frames` (`0..10s` / `10..60s`) | `1` (`1` / `0`) |
| `alpha_all_opaque` | `true` |
| `render_fn` p50 / p95 / max | `0.036` / `0.081` / `0.486 ms` |
| `memory_t10 → end` (`Δ`) | `250.59 → 188.34 MB` (`-62.25 MB`) |
| `ui_probes` | `["15s:sekme-ayarlar-oynatici", "30s:ust-cubuk-ac", "45s:ust-cubuk-gizle"]` |

### Gerçek Yüksek Bit Hızlı HDR `4K60` Kaynak Taraması

`%USERPROFILE%\Videos` ve `%USERPROFILE%\Downloads` klasörlerinde `ffprobe` ile `3840x2160`, `smpte2084` / `arib-std-b67` taraması yapıldı; sonuç **`0` dosya**. Bu makinede dönüştürülmemiş gerçek yüksek bit hızlı HDR `4K60` kaynak bulunmuyor; kural gereği dönüştürülmüş klip kullanılmadı.

## Beşinci Tur Güncellemesi — 72 Saniyelik `1080p60` Klip ile Tam 60 Saniye Ölçümü (`ag/sekmeler`)

Üçüncü turdaki `h264_1080p60.mp4` klibi `35.0 sn` sürdüğü için 60 saniyelik ölçüm penceresini doldurmuyordu (`2101` kare). Beşinci turda aynı kaynak dosya (`VidShrink/.calisma/oynatici-motor/h264_1080p60.mp4`, `1920x1080`, `60/1 fps`, `h264`, `13.22 Mb/s`) yeniden kodlama yapılmadan kayıpsız akış kopyasıyla (`ffmpeg -y -stream_loop 2 -i h264_1080p60.mp4 -t 72 -c copy`) `72.042708 sn` uzunluğa getirildi (`SHA-256: 0F82189CA18BC966728B886A1199D71D0331CA8BDDAD3E77CB46A09757F23701`) ve `ag/sekmeler` yayın ikilisiyle (`--seconds 60 --hwdec no`) ölçüldü.

| Alan | Değer |
| --- | ---: |
| Klip süresi / ölçüm penceresi | `72.04 sn` / `60.00 sn` |
| Çözünürlük / kare hızı / bit hızı | `1920x1080` / `60/1 fps` (`59.96` ölç.) / `13.19 Mb/s` |
| `frames_rendered` (`libmpv`, yalnız yeni kare) | `3578` |
| `ui_frames_uploaded` (yalnız yeni kare) | `3578` |
| `ui_redraws_uploaded` (yeniden çizim) | `0` |
| `overwritten_frames` | `0` |
| `undelivered_percent` (`1 - yüklenen / üretilen`) | **`%0.0000`** (`< %0.1`, **GEÇTİ**) |
| `vo_dropped_frames` (`0..10s` / `10..60s`) | `1` (`1` / `0`), `decoder_dropped_frames = 0` |
| `av_offset_seconds` | `0.0293 s` |
| `alpha_all_opaque` | `true` |
| `memory_t10 → end` (`Δ` / Tepe) | `259.07 → 252.02 MB` (`-7.06 MB` / `260.09 MB`) |
| `frame_dt` p50 / p95 / p99 / max | `5.550` / `5.787` / `5.881` / `7.486 ms` |
| `render_fn` p50 / p95 / p99 / max | `0.023` / `0.068` / `0.142` / `0.890 ms` |
| `ui_probes` | `["15s:sekme-ayarlar-oynatici", "30s:ust-cubuk-ac", "45s:ust-cubuk-gizle"]` |
| `last_error` | `null` |
