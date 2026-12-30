# Rust kalite ölçümü ve başarım yoklaması

| Arayüz işi | Rust çağrısı |
| --- | --- |
| Ölçerek hedef boyutu ara | `engine::quality_search::should_run` ve `measured_search`. Örnekleme, model, ilerleme ve iptal çağrılarını dışarıdan ver. Örnekleme sırasında aynı iptal belirtecini FFmpeg’e ilet. |
| Çıkışa tek kalite puanı ver | `quality::pick` ölçeri seçer. `quality::measure_output` kaynak ve çıktı yollarını alır, ilerlemeyi kesir olarak bildirir ve `OutputQuality::band()` görünür fark bandını verir. |
| Pencere veya tam klip kalite ölçümü | `quality::Meter::measure_window` örnek dosyasını referansta seçilen süreyle eşler. `Meter::measure` tam ölçümü, ayrı zaman aralıklarını, sahne listesini ve isteğe bağlı referans tonemap işlemini destekler. `QualityError::Failed` varsa kısmi puanları taşıyabilir. |
| Tavanı aşan son deneme | `engine::ceiling_guard::plan` var olan `engine::retry::ceiling_guard` hesabıdır. Koşucunun ölçümden sonra denediği yol `vidshrink-ffmpeg/src/attempts.rs` içindedir. |
| Hızlı donanım ayarına karar ver | Kodlayıcı yoklamasını `EncoderProbeResult` ile `HardwareVerdict::decide` çağrısına ver. `apply_to(&mut settings.fast_gpu)` ilk kararı yazar. İsteğe bağlı yeniden yoklama işaretini ortamdan arayüz okuyup `reprobe_requested` çağrısına verir. |
| Başarım yoklaması | `performance_probe::run` işçide çağrılır. `BUDGET_MS`, `Cancel` ve sahip olunan geçici klasörü ver. Sonucun `FindingCode` değerleri yerelleştirilir. İşlemci zamanı okunamadığında `CpuAccountingUnreliable` bulgusu taşınır. |

Ölçer işlemleri eşzamanlıdır. Arka plan işçisine ver ve çıktı ilerlemesi kapanışında yalnız kısa bildirim kuyruğu kullan. VMAF ve başarım geçicileri sırasıyla `vidshrink_vmaf_` ve `vidshrink_perfcheck_` ön eklerini kullanır. Çağıran geçici üst klasörü oluşturur. Ölçüm kendi dosyalarını kaldırır.

## C# karşılaştırması

```powershell
New-Item -ItemType Directory -Force .calisma/codex-kalite-olcumu
$env:VIDSHRINK_KALITE_SCRATCH = (Resolve-Path '.calisma/codex-kalite-olcumu').Path
dotnet run --project tools/VidShrink.CevapAnahtari --artifacts-path .calisma/codex-kalite-olcumu/dotnet -- rust/crates/vidshrink-core/tests/veri kalite
cargo test --locked --manifest-path rust/Cargo.toml -p vidshrink-core -p vidshrink-ffmpeg --test kalite
```

Bir saniyelik sentetik görüntüyle gerçek kalite ölçümü ayrı ve varsayılan olarak atlanan `tiny_live_quality_and_cleanup` testidir. VMAF puanları başka FFmpeg sürümlerinden alınan puanlarla karşılaştırılmaz. Başarım testinde kodlayıcılar ve süreler sahte süreç çıktısından gelir.
