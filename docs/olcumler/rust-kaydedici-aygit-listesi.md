# Rust kaydedici aygıt listesi

`vidshrink-recorder::devices`, DirectShow, AVFoundation ve PulseAudio listelerini metinden ayrıştırır. DirectShow kamera kiplerini çözünürlük ve kare hızına göre sıralar. Windows listesine WASAPI loopback eklenir. Linux kamera listesinde kararlı V4L2 bağlantıları, yoksa yakalama dizini 0 olan düğümler kullanılır.

`CaptureDevices` liste ve kip önbelleğini tutar. `DeviceProbe`, çalıştırıcıya FFmpeg veya pactl seçimini, argümanları, okunacak kanalı ve zaman sınırını geçirir. DirectShow ve AVFoundation tanımları stderr, PulseAudio kaynakları stdout kullanır. Ayrıştırıcı testleri süreç başlatmaz.

## Doğrulama

- C# üreteci `kaydedici-aygit.jsonl` için 14 satır yazdı. Rust 14 satırın tamamında aygıt sırası, rol, adres, alternatif ad, FFmpeg referansı ve kamera kipleriyle eşleşti. Önceki `kaydedici.jsonl` dosyasının üretilen baytları Git nesnesiyle aynı.
- Önbellek testi ilk hatadaki yedek listeyi, beş saniyelik pencere içinde yeniden sorgulamamayı, başarılı listeyi ve kamera kiplerini önbelleğe almayı, listeyi geçersiz kılmayı sınar.
- `OluUyeTests.OluOzellikYuzeyiPimlenenKume` yerelde geçti.
- `cargo fmt --all --check`, `cargo clippy --locked --workspace --all-targets -- -D warnings` ve `cargo test --locked --workspace` geçti.
- AVFoundation sıra numaraları normal FFmpeg çıktısındaki biçimde okunur. Gerçek aygıt donanımı ve Linux V4L2 dizini bu Windows koşusunda sınanmadı.

## Oturum için beklenen süreç API’si

`vidshrink-ffmpeg/src/tools.rs` içindeki `spawn`, stdin’i `null` açıyor. `RecorderSession.cs` duraklatma ve bitirmede parçayı kapatmak için FFmpeg’e stdin üzerinden `q` gönderiyor. Süreç katmanında borulu stdin destekleyen bir başlatıcı gerekiyor.

Mevcut `stop` sınırlandırılmamış `Child::wait`, mevcut `run` ise süreç çıktıktan sonra sınırlandırılmamış okuyucu `join` çağırıyor. Durdurma ve tek seferlik komutlarda mutlak süre sonunu, stderr boşaltmayı ve süreç sahipliğini güvenceye alan bir yol gerekiyor. Uygulama çıkışında temizliğin platformlar arasında nasıl sağlanacağı da süreç katmanında belirlenmeli. Kaydedicinin süreç katmanını çağırması için `vidshrink-ffmpeg` bağımlılığının `rust/Cargo.lock` kaydı gerekiyor.

Canlı aygıt sorgusunun ortak çalıştırıcıya bağlanması, kayıt oturumu ve gerçek kayıt testi bu API’leri bekliyor. Anında tekrar ve bölüm işine ilk iki işin tesliminden sonra başlanacak.
