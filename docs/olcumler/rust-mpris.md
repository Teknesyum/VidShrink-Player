# Rust MPRIS oynatma denetimi

| Çağrı | Kullanım |
| --- | --- |
| `vidshrink_mpris::server::Player` | Linux oynatıcısı `execute(Command)` ile mevcut denetim yoluna bağlanır. `Status` çağrısı oynatıcı yolunu, başlığı, konumu, süreyi ve oynatma durumunu döndürür. `raise` pencereyi etkinleştirme isteğini arayüzün iş parçacığına iletir. |
| `Server::start(player, secondary).await` | Süren bir Tokio çalışma zamanında çağrılır. Zamanlayıcı ve G/Ç etkin olmalıdır. Etkinleştirme anahtarı, oturum adresi, bağlantı ve ad edinme denetlenir. `None` dönerse uygulama yerel oynatma denetimleriyle devam eder. |
| `Server::bus_name()` | İlk örneğin kısa adını veya `.instance<PID>` ekli adı verir. Durum saniyede bir yoklanır. |
| `Server::shutdown().await` | Yoklamayı iptal eder ve bağlantıyı kapatır. Bağlantı kapatma bekleyişi bir saniye ile sınırlıdır. |
| `vidshrink_mpris::{command, metadata, changed, seeked}` | Eşleme işlevlerine durum, süre ve gerekirse mutlak çalışma klasörü parametreyle verilir. Bu bölüm her hedef işletim sisteminde derlenir. |

`VIDSHRINK_MPRIS=0` yayını kapatır. `DBUS_SESSION_BUS_ADDRESS` kullanılabilir bir Linux oturum veri yolunu göstermelidir. `Rate` ve `Volume` değerleri C# davranışına uygun olarak 1.0 kalır. `Position` düzenli özellik değişikliğine girmez. Konum atlaması ayrı `Seeked` sinyalidir.

Linux CI'da çalışma alanı kökünden:

```sh
dbus-run-session -- cargo test --locked --manifest-path rust/Cargo.toml -p vidshrink-mpris --test session -- --include-ignored --nocapture
```

Canlı sınama geçici oturum veri yolunda yapılır. Yerel oturum adresi yoksa sınama atlama gerekçesini yazar.
