# Rust paylaşım yüklemesi

| İşlem | Çağrı | Girdi ve sonuç |
| --- | --- | --- |
| Hedefi seç | `vidshrink_core::share_targets::ShareTargetTable` | Yapılandırma metninden hedefleri çözümle. Boyuta göre `vidshrink_share::check_size` uygun alternatif varsa kimliğini verir. |
| Sağlayıcı oluştur | `vidshrink_share::Provider::{presigned, multipart}`, `transport::HttpTransport::default` | Hedefi, varsa tabloyu ve uygulama sürümünü ver. Ön imzalı sağlayıcıya ziyaretçi belirteci verilmezse kriptografik rastgelelikten oluşturulur. Aynı sağlayıcıyı oturum boyunca kullanabilirsin. |
| Dosya yükle | `Provider::upload(path, retention_days, progress, cancel)` | Sonuç `ShareLink` veya `Diagnosis`. İşlem engelleyici çalışır. Bir işçi iş parçacığında çalıştır ve ilerleme geri çağrısını arayüzün iş parçacığına ilet. |
| Yüklemeyi iptal et | `transport::Cancel::clone`, `Cancel::cancel` | Aynı belirtecin klonunu arayüzde tut. İptal bekleyen aktarımı da keser. |
| Bağlantı denetle | `Provider::check_health` | Paylaşım istendiğinde hedefin uç noktasına HEAD gönderir. C# ile aynı erişilebilirlik durumları kullanılır. |
| Paylaşımı kaldır | `Provider::can_delete`, `ShareLink::can_delete`, `Provider::delete` | Ön imzalı sağlayıcı silme isteğinde bağlantının sahiplik belirtecini kullanır. Çok parçalı sağlayıcı silmeyi desteklemiyor. |
| Hatayı göster | `Diagnosis::{key, args, retry_after, suggested_target_id}`, `Diagnosis::retryable` | Anahtarı parametreleriyle yerelleştir. Yeniden deneme işlenmiş olabilecek yükleri otomatik olarak tekrar göndermez. |

Paylaşım için `ShareLink.url` kullanılır. Sahiplik belirteci yalnız silme yetkisi içindir. `ShareLink` hata ayıklama çıktısında bağlantı, dosya adı ve belirteç alanlarını yazmaz. Taşıyıcı ham yerel istemci hatalarını veya sunucu gövdesini tanıya eklemez.

Varsayılan taşıyıcı HTTPS kullanır ve yönlendirme izlemez. Sahte yerel hizmet için `HttpTransport::loopback` yalnız sayısal loopback adreslerine izin verir. Gerçek hizmete dosya yüklenmeden `cargo test --locked --manifest-path rust/Cargo.toml -p vidshrink-share` ile tüm yerel senaryolar koşulabilir.
