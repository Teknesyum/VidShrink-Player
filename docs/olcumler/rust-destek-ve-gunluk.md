# Rust destek ve günlük çağrıları

| Arayüzdeki işlem | Rust çağrısı | Kullanım |
| --- | --- | --- |
| Küçültmeyi başlat | `vidshrink_ffmpeg::runner::Runner::encode_with_options` | `RunOptions.keep_source_dates` tarih seçimini taşır. `RunOptions.log_folder` verildiğinde her FFmpeg geçişi günlük yazar. Mevcut `encode` çağrısı varsayılan seçeneklerle çalışır. |
| Günlüğü göster veya kopyala | `vidshrink_ffmpeg::diagnostic_log::{folder, read}` | `folder` ayar dosyasının yanındaki `gunluk` yolunu döndürür. `read` dosya bulunmadığında ya da okunamadığında boş metin verir. Komut satırında karşılığı `vidshrink --gunluk`. |
| Son kayıt tanısını oluştur | `vidshrink_core::diagnostics::recording_text`, `vidshrink_ffmpeg::diagnostic_log::write_recording` | `RecordingDiagnostic` hesaplanmış yakalama ve HDR kararlarını alır. Yazıcı `recorder-last.log` dosyasını yeniler. |
| Sürüm notları ve hata bildirimi | `vidshrink_core::support::{release_notes, hide_home, issue_url}` | Verilen sürüm ve sistem metninden adres üretir. Günlük konumunu `hide_home` ile kısaltıp `issue_url` işlevine geçir. |
| Sistem özetini göster veya kopyala | `vidshrink_update::support::current_system_info` | Verilen ayar dosyasının yanındaki güncelleme sağlığını okur. Sabit girdilerle özet üretmek için `vidshrink_core::support::system_info` kullanılabilir. |
| Destek paketi kaydet | `vidshrink_core::support::package_name`, `vidshrink_update::support::write_package` | Hedef ZIP, günlük klasörü ve sistem özeti verilir. ZIP, `sistem.txt` ile mevcut günlük ve tek yedeği içerir. |
| Şimdi güncelleme denetle | `vidshrink_update::manual_check::{manifest_url, check}` | `manifest_url` adresi verir. `check` çağıranın manifest sağlayıcısını, güncel sürümü, varsa sağlık dosyasını ve zamanı alır. İptal ayrı sonuçtur. |
| Kurulan sürüm bildirimini göster | `vidshrink_update::applied_notice::AppliedUpdateNotice` | `new` uygulama klasörünü alır. `load` ardından `version` okunur. Bildirim gösterildiğinde `shown` işareti tüketir. |
| Kabuktan küçültme isteği al | `vidshrink_core::shrink_request::{resolve, check, shell_arguments}` | Hızlı hedefler ve dosya varlığı sınaması çağırandan gelir. Sonuç geçerli istek veya adlandırılmış hatadır. |
| Başlıkları tara veya seç | `vidshrink_cli::source_titles::Options::{inventory, apply}` | Yoklama sonucu, başlık seçimi ve süre sınırları kullanılır. `--tarama --json` envanteri JSON yazdırır. |
