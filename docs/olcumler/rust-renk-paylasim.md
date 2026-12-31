# Rust ölçerek arama, renk eşleme ve paylaşım çağrıları

| İşlem | Çağrı | Girdi ve sonuç |
| --- | --- | --- |
| Kodlayıcı tabanını ele al | `vidshrink_core::engine::retry` | Kodlayıcı tabanı, ölü verim ve alt bant kararlarını FFmpeg deneme koşucusu uygular. |
| Ölçerek aramayı çalıştır | `vidshrink_core::engine::quality_search::should_run`, `vidshrink_ffmpeg::quality_search::Sampler::run` | Önce kalite denetiminin hedefi sürüp sürmediğini ve ölçer kullanılabilirliğini sınar. Kaynak, plan seçenekleri, profil, kodlayıcı yetenekleri ve iş parçacığı sınırı örnekleyiciye verilir. Yazılabilir geçici klasör, filtre yetenekleri ve iptal belirteci `quality::Meter` üzerinden gelir. Arama ilerlemeyi ve sonuç hedefini döndürür. |
| Tek hedefte ölç | `vidshrink_ffmpeg::quality_search::Sampler::sample` | MB hedefi ve pencerelerden karşılaştırılabilen VMAF NEG ortalamalarını ağırlıklandırır. Ölçülebilen pencere yoksa boş değer döndürür. |
| Klip rengini ölç | `vidshrink_ffmpeg::color_probe::{run, run_clip}` | Kaynak yolu, kaynak zamanı, uzunluk ve renk zinciri verilir. Klip sürümü kaynak indeksi ve zamanını klipten alır. Referans için `vidshrink_core::edit::filters::color_parts` parçalarını virgülle birleştir. Hedefi boş zincirle ölç. |
| Renk ayarını hesapla | `vidshrink_core::edit::color_match::matched` | Klip efektleri, referans istatistikleri ve hedef istatistiklerinden normalize edilmiş efektleri döndürür. Birden çok hedefte, ölçümler tamamlandıktan sonra değişikliği uygula. |
| Hedef tablosunu aç | `vidshrink_core::share_targets::ShareTargetTable::{parse, parse_or_fallback}` | Çağıran `paylasim-hedefleri.json` metnini sağlar. `parse_or_fallback` eksik, bozuk veya boş liste için adressiz yedeği verir. |
| Paylaşım hedefini seç | `ShareTargetTable::{find, default_target, accepting, smallest_accepting}`, `ShareTarget::endpoint` | Bayt tavanı, ömür, silme ve tarayıcıda oynatma bilgilerini tablodan alır. Uç nokta dizge olarak döner. |
