# Kaydedici sekmesinin çağrıları

| Arayüz işi | Rust çağrısı |
| --- | --- |
| Aygıtları yükle veya yenile | `CaptureDevices::list(platform, run)`. Yenilemeden önce `invalidate()`, Windows kamera seçilince `modes_of(platform, device, run)`. |
| İsteği denetle | `audio::build` ile seçili ses girdilerini hazırla, ardından `arguments::validate(&request, output)`. Varsayılan çıktı adını `vidshrink_core::naming::recording` üretir. |
| Başlat ve ilerle | `RecorderSession::start(backend, request, output)`, sonra `poll()` ve `state()`. İlerleme kare, düşen kare, bayt ve 100 ns tick verir. `poll()` doğal çıkışı işler ve varsa sıradaki bölünmüş kaydı açar. |
| Duraklat, sürdür, bitir, iptal et | Sırasıyla `pause()`, `resume()`, `finish()`, `cancel()`. `finish()` teslim edilen yolları, ilerlemeyi ve yazılamayan işaret sayısını verir. |
| Bölüm işaretle | `title_chapters(format)` ile `{0}` içeren yerelleştirilmiş adı ver, `mark()` ile işaretle, `clear_marks()` ile sil. `Ok(None)` bir işaretin eklenmediğini bildirir. |
| Sistem sesi ve bas-konuş | WASAPI için aygıt listesindeki loopback girdisini seç. Tek uygulama için uygulama sesi seçeneklerinden aygıtı seç. Durum için `system_audio_state()`, tuş olayları için `set_microphone(open)`. |
| Ekran görüntüsü | Oturumda `snapshot(output, &cancel)`, oturum dışında `snapshot::capture(backend, request, output, &cancel)`. Kamera kaydında istek hazırlanırken `frame_path` verilir. |
| Yarım kaydı kurtar | `session::find_orphan_captures(folder)`, kullanıcı hedefi seçince `session::recover(backend, source, target)`. |
| Anında tekrar | `ReplayRecorder::start(backend, &request, folder, seconds)`, `running()`, `save(output)`, `stop()`. `save` tamponu açık tutar. Süre seçenekleri `replay::SECONDS_CHOICES`. |
| Uygulama sesi seçenekleri | İşçide `app_audio::supported()` ve `app_audio::list()`. `app_audio::compose(&devices, supported, &sessions, std::process::id() as i32, remembered_name)` eski uygulama öğelerini yeniler ve hatırlanan adı tutar. Destek yoksa yer tutucu görünür. `app_audio::PLACEHOLDER_NAME` satırını seçilebilir aygıt olarak bağlama. |
| Ses seviyesi | Her seçili aygıt için işçide `level::LevelSource::open(&tools, &device)`. `poll()` son ölçümü ve bütün örnek pencerelerinden hesaplanmış `Hold` değerini veya bir kez `Ended` döndürür. Hedef `level::fraction(hold.db)`. Karede `level::smooth(shown, target, elapsed)` ve `SETTLED_FRACTION` kullan. Kayıt aygıtı açmadan önce okuyucuyu bırak, kayıt aygıtı açıldıktan sonra yeniden dene. |
| Genel kısayollar | `hotkeys::defaults()`, `read(text)`, `write(&bindings)`, `Binding::bind(action, virtual_key, modifiers)`, `Binding::conflicts(other)`. `GlobalHotkeys::register(&bindings)` işçiyi ve kaydolamayan bağları verir. `try_event()` ile basış ve bırakışı al. İşçiyi bırakınca bağlar kaldırılır. Bas-konuş açıksa işçi bırakılırken mikrofonu da kapat. |
| Tıklama, imleç ve tuş başlığı | `input::InputHooks::start(options)` sonrasında `try_event()` tıklamayı veya tuş başlığını verir, `take_move()` son imleç konumunu verir. Ekran koordinatları fiziksel pikseldir. Tuş başlığı açıldığında varsayılan `Keys::ShortcutsOnly`. İşçiyi bırakınca kancalar kaldırılır. |
| Pencereyi yakalamadan çıkar | `desktop::capture_affinity_supported()` ile desteği sorgula, pencere açıldığında `desktop::exclude_from_capture(hwnd)` çağır. Win32 sonucunu pencerenin durumuna yaz. |
| Masaüstü simgeleri | Başlangıçta ayar dosyasından `desktop::icon_state_path(settings_path)` üret ve `desktop::recover_icons(&state)` çağır. Kayıt başlarken `desktop::DesktopIconGuard::hide(&state)` ile alınan koruyucuyu oturumla birlikte tut. Bitir, iptal ve kapatma yollarında `restore()` çağır veya koruyucuyu bırak. Uygulama çökerse başlangıç çağrısı işaretten geri yükler. |

Oturum, tekrar ve aygıt sorgularını tek bir arka plan işçisi üzerinden çağır. Arayüz durumunu `State` ve hatalarla güncelle. Normal çıkışta işçiye iptal veya bitir komutunu verip sürecin kapanmasını bekle. Bitmeden kapanmış oturumun parçaları kurtarma için kalır.

`ffmpeg::FfmpegBackend::new(Tools::locate(...)?)` kaydedici ve tekrar oturumlarının süreç bağdaştırıcısıdır. Aygıt yoklamasında `|probe| backend.probe(probe, &cancel)` kapanışını ver. FFmpeg listesi stderr, pactl listesi stdout üzerinden okunur.

Uzun teslimi arayüz işçisi `finish_with_cancel(&cancel)`, `save_with_cancel(output, &cancel)` veya `recover_with_cancel(...)` ile başlatır. İptal düğmesi başka iş parçacığındaki klonundan `cancel.cancel()` çağırabilir. Teslim iptalinden sonra aynı oturumda yeni bir belirteçle yeniden dene. `RecordOutcome::Partial(exit)` oynatılabilir kısmın teslim edildiğini ve yakalamanın hangi hatayla kesildiğini bildirir.
