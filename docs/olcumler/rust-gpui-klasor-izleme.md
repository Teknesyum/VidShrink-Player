# Rust GPUI Klasör İzleme, Ön Ayarlar ve Ekran Denemeleri (Windows)

Tarih: 2027-01-01  
Ortam: Windows (2576×1416 tam ekran pencere, `vidshrink-player.exe` debug derlemesi, kısa test klipleri `klip1.mp4` ve `klip2.mp4` — her biri 640×360, 30 fps, 4 sn, ~1.29 MB).

## 1. %150 Arayüz Ölçeği

- **Ne yapıldı:** `vidshrink-player.exe --new-window` açılıp `Ctrl+3` ile Küçült sekmesine geçildi. Önce %100 ölçekte, ardından `Ctrl++` (10 adım, `%150`) ile %150 ölçekte ekran görüntüsü alındı.
- **İlk gözlem (bulunan hata):** %150 ölçekte Küçült kartının üst başlık satırında (`Videoyu Hedef Boyuta Küçült`) sarma (`flex_wrap`) olmadığı için başlık metni `Dosya Ekle` düğmesine değiyordu.
- **Düzeltme ve yeniden deneme:** `shrink_tab.rs` kart başlığı satırına ve düğme grubuna `flex_wrap` + `gap` eklendi, yeniden derlenip %150 ölçekte tekrar görüntülendi.
- **Sonuç:** Alt durum çubuğunda `Arayüz Ölçeği Kaydedildi: %150` görüldü; başlık kendi satırında, `[Dosya Ekle] [Klasör İzle] [Kuyruğu Temizle]` düğmeleri altında taşma ve üst üste binme olmadan yerleşti.

## 2. Ön Ayar Kaydetme (Ekranda + Birim Testi)

- **Ne yapıldı (ekranda):** Küçült sekmesinde `Ön ayar adı...` girişine tıklandı, `Deneme16` yazılıp `Enter` basıldı.
- **Ne görüldü:** `Kayıtlı Ön Ayarlar` satırının altında `[Deneme16 ×]` yongası çıktı; bildirim kutusunda ve alt durum çubuğunda `Deneme16 ön ayarı kaydedildi.` yazdı. Diskte `%APPDATA%\VidShrink\presets.json` dosyasında `Deneme16` kaydı doğrulandı (test sonrası eski dosya geri yüklendi).
- **Silme, geri alma, dışa/içe aktarma, HandBrake ve bozuk dosya:** Birim testi (`shrink::tests::user_presets_save_apply_export_import_handbrake_and_preserve_on_corrupt`) ile gerçek dosya sisteminde doğrulandı: kaydetme, uygulama, dışa aktarma, bozuk JSON reddedilip mevcut ön ayarların korunması, HandBrake JSON çevirisinde aktarılan/yaklaşık/düşen alanların raporlanması ve silme. Ekranda dosya seçiciyle içe/dışa aktarma etkileşimi: **denenmedi**.

## 3. Klasör İzleme (Ekranda + Birim Testi)

- **Ne yapıldı (ekranda):** Küçült başlığındaki `Klasör İzle` düğmesinin %100 ve %150 ölçekte yerleşimi doğrulandı.
- **Birim testi:** `shrink::tests::queue_watch_finds_new_file_skips_own_output_and_reports_lost_folder` ile gerçek geçici klasörde izleme başlatıldı; önceden var olan dosya (`old.mp4`) ve `mark_own` ile işaretlenen kendi çıktısı (`video_kucult.mp4`) atlandı, yeni gelen dosya (`incoming.mp4`) kuyruğa bildirildi, izlenen klasör silinince `WatchNotice::Lost` üretildi.
- **Ekranda klasör seçici ile canlı klasör izleme ve silme etkileşimi:** **denenmedi**.

## 4. Küçült Kuyruğu: İki Klip Yükleme, İlk Öğeyi Silme ve Kalite Arama

- **Ne yapıldı (ekranda):** `Dosya Ekle` ile `klip1.mp4` ve `klip2.mp4` kuyruğa eklendi.
- **Ne görüldü:** İki klip de kuyrukta `klip1.mp4 (1.29 MB) — Bekliyor` ve `klip2.mp4 (1.29 MB) — Bekliyor` satırlarıyla göründü; `klip1.mp4` için yoklama + ölçüm tamamlanıp `Canlı Plan (Hafif · Örneklenmiş · 1 Sahne)` özeti, `Hızlı Düşür (GPU)` (`h264_nvenc` yoklaması 204 ms) ve `Ölçerek Kalite Ara` düğmesi ekranda belirdi.
- **İlk öğeyi silme ve kalite aramayı başlatıp iptal etme (ekranda):** Otomatik tıklama denemesinde sekme odağı `Oynatıcı`'da kaldığı için bu iki etkileşim ekranda doğrulanamadı (**denenmedi**). Kuyrukta ilk öğeyi silme ve eski yoklamayı reddetme davranışı `app::shrink_tab::tests::removing_first_shrink_queue_item_reprobes_new_head_and_rejects_stale_probe` birim testiyle, kalite arama mantığı çekirdek testleriyle doğrulandı.

## 5. macOS "Şimdi Kur" Sonrası Yeniden Açılış

- **macOS gerçek paket takası ve yeniden açılış:** Bu makine Windows olduğu için **denenmedi**.
- **Karar mantığı:** `update_ui::tests::macos_relaunch_decision_opens_bundle_after_pid_exit_only_for_apply_now` birim testi her işletim sisteminde koşarak `apply_now` + başarılı takasta PID çıkışını bekleyip `/usr/bin/open -n <bundle>` planladığını, `install_on_exit` ve hatalı takasta yeniden açmadığını doğruladı.
