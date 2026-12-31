# Rust GPUI Destek ve Canlı Ekran Denemesi (2026-12-31)

## Ana Pencere Canlı Başlatma

- Komut: `rust/target/debug/vidshrink-player.exe --yeni-pencere` (yalıtılmış oturum; kullanıcının gerçek ayar ve geçmiş dosyalarına dokunulmadı).
- Görülen: `ALIVE=True`, `HWND=592182`, `TITLE=VidShrink Player`, `RESPONDING=True`. `CloseMainWindow()` sonrası `CLOSED=True` ile temiz kapandı.

## Etkileşimli Alt Pencereler ve Sekme İçi Akışlar

Bu ortamda otomatik fare/GUI sürücüsü bulunmadığı için aşağıdaki etkileşimli alt pencere ve tıklama akışları ekranda tek tek tıklanarak doğrulanmadı:

- Kaydedici — bölge tutamaçları: **denenmedi**
- Kaydedici — ekrana çizim ve araç çubuğu: **denenmedi**
- Kaydedici — büyüteç: **denenmedi**
- Kaydedici — mini şerit: **denenmedi**
- Kaydedici — prompter: **denenmedi**
- Küçült — canlı kısa önizleme (A/B): **denenmedi**
- Küçült — kalite ölçümü (VMAF/SSIM/PSNR): **denenmedi**
- Küçült — yapay zekâ pano kopyala/yapıştır: **denenmedi**
- Düzenleyici — kap değiştirme / iz çıkarma: **denenmedi**
