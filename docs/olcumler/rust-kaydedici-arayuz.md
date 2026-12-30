# Kaydedici sekmesinin çağrıları

| Arayüz işi | Rust çağrısı |
| --- | --- |
| Aygıtları yükle veya yenile | `CaptureDevices::list(platform, run)`. Yenilemeden önce `invalidate()`, Windows kamera seçilince `modes_of(platform, device, run)`. |
| İsteği denetle | `audio::build` ile seçili ses girdilerini hazırla, ardından `arguments::validate(&request, output)`. Varsayılan çıktı adını `vidshrink_core::naming::recording` üretir. |
| Başlat ve ilerle | `RecorderSession::start(backend, request, output)`, sonra `poll()` ve `state()`. İlerleme kare, düşen kare, bayt ve 100 ns tick verir. `poll()` doğal çıkışı işler ve varsa sıradaki bölünmüş kaydı açar. |
| Duraklat, sürdür, bitir, iptal et | Sırasıyla `pause()`, `resume()`, `finish()`, `cancel()`. `finish()` teslim edilen yolları, ilerlemeyi ve yazılamayan işaret sayısını verir. |
| Bölüm işaretle | `title_chapters(format)` ile `{0}` içeren yerelleştirilmiş adı ver, `mark()` ile işaretle, `clear_marks()` ile sil. `Ok(None)` bir işaretin eklenmediğini bildirir. |
| Yarım kaydı kurtar | `session::find_orphan_captures(folder)`, kullanıcı hedefi seçince `session::recover(backend, source, target)`. |
| Anında tekrar | `ReplayRecorder::start(backend, &request, folder, seconds)`, `running()`, `save(output)`, `stop()`. `save` tamponu açık tutar. Süre seçenekleri `replay::SECONDS_CHOICES`. |

Oturum, tekrar ve aygıt sorgularını tek bir arka plan işçisi üzerinden çağır. Arayüz durumunu `State` ve hatalarla güncelle. Normal çıkışta işçiye iptal veya bitir komutunu verip sürecin kapanmasını bekle. Bitmeden kapanmış oturumun parçaları kurtarma için kalır.

`DeviceProbe` ve `RecordingBackend` süreç katmanına bağlanır. Aygıt yoklamasında `Ffmpeg` için `Tools::ffmpeg`, `Pactl` için `pactl` seçilir. `tools::run` çağrısına argümanlar, yoklamanın zaman sınırı ve iptal belirteci verilir. Dönüşten FFmpeg için stderr, pactl için stdout ayrıştırılır. Windows FFmpeg, aygıt listesini yazdıktan sonra sahte girdi için hata kodu da döndürebilir.

Ortak kaydedici bağdaştırıcısı için borulu stdin ve süre sınırlı süreç sahipliği bekleniyor. Bu gelene kadar gerçek kayıt denemeleri yalnız test çalıştırıcısından geçiyor. [Oturum denemesi](rust-kaydedici-oturum.md) · [Tekrar ve bölüm denemesi](rust-kaydedici-tekrar-bolum.md)
