# Kaydedici sekmesinin çağrıları

| Arayüz işi | Rust çağrısı |
| --- | --- |
| Aygıtları yükle veya yenile | `CaptureDevices::list(platform, run)`. Yenilemeden önce `invalidate()`, Windows kamera seçilince `modes_of(platform, device, run)`. |
| İsteği denetle | `audio::build` ile seçili ses girdilerini hazırla, ardından `arguments::validate(&request, output)`. Varsayılan çıktı adını `vidshrink_core::naming::recording` üretir. |
| Başlat ve ilerle | `RecorderSession::start(backend, request, output)`, sonra `poll()` ve `state()`. İlerleme kare, düşen kare, bayt ve 100 ns tick verir. `poll()` doğal çıkışı işler ve varsa sıradaki bölünmüş kaydı açar. |
| Duraklat, sürdür, bitir, iptal et | Sırasıyla `pause()`, `resume()`, `finish()`, `cancel()`. `finish()` teslim edilen yolları, ilerlemeyi ve yazılamayan işaret sayısını verir. |
| Bölüm işaretle | `title_chapters(format)` ile `{0}` içeren yerelleştirilmiş adı ver, `mark()` ile işaretle, `clear_marks()` ile sil. `Ok(None)` bir işaretin eklenmediğini bildirir. |
| Sistem sesi ve bas-konuş | WASAPI için aygıt listesindeki loopback girdisini seç. Uygulama adı biliniyorsa boru belirtecine `-app-<ad>` eklenir. Durum için `system_audio_state()`, tuş olayları için `set_microphone(open)`. |
| Ekran görüntüsü | Oturumda `snapshot(output, &cancel)`, oturum dışında `snapshot::capture(backend, request, output, &cancel)`. Kamera kaydında istek hazırlanırken `frame_path` verilir. |
| Yarım kaydı kurtar | `session::find_orphan_captures(folder)`, kullanıcı hedefi seçince `session::recover(backend, source, target)`. |
| Anında tekrar | `ReplayRecorder::start(backend, &request, folder, seconds)`, `running()`, `save(output)`, `stop()`. `save` tamponu açık tutar. Süre seçenekleri `replay::SECONDS_CHOICES`. |

Oturum, tekrar ve aygıt sorgularını tek bir arka plan işçisi üzerinden çağır. Arayüz durumunu `State` ve hatalarla güncelle. Normal çıkışta işçiye iptal veya bitir komutunu verip sürecin kapanmasını bekle. Bitmeden kapanmış oturumun parçaları kurtarma için kalır.

`ffmpeg::FfmpegBackend::new(Tools::locate(...)?)` kaydedici ve tekrar oturumlarının süreç bağdaştırıcısıdır. Aygıt yoklamasında `|probe| backend.probe(probe, &cancel)` kapanışını ver. FFmpeg listesi stderr, pactl listesi stdout üzerinden okunur.

Uzun teslimi arayüz işçisi `finish_with_cancel(&cancel)`, `save_with_cancel(output, &cancel)` veya `recover_with_cancel(...)` ile başlatır. İptal düğmesi başka iş parçacığındaki klonundan `cancel.cancel()` çağırabilir. Teslim iptalinden sonra aynı oturumda yeni bir belirteçle yeniden dene. `RecordOutcome::Partial(exit)` oynatılabilir kısmın teslim edildiğini ve yakalamanın hangi hatayla kesildiğini bildirir.
