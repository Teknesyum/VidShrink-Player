# Rust GPUI Kalan Arayüz ve Sağ Tık Küçültme Ölçümü (2026-12-31)

## Sağ Tık Küçültmesi (`--kucult 20 <yol>`) Canlı Denemesi

Gerçek 3 saniyelik 640×360 H.264 MP4 test dosyalarıyla (`clip1.mp4`, `clip2.mp4`) proje içi geçici klasörde elle çalıştırıldı:

1. `vidshrink-player.exe --kucult 20 <clip1.mp4>` başlatıldı -> `P1_ALIVE=True`, `HWND=1706370`, `RESP=True`.
2. İş sürerken ikinci istek `vidshrink-player.exe --kucult 20 <clip2.mp4>` gönderildi -> `P2_FORWARDED_EXITED=True` (tek örnek köprüsüyle ilk pencereye iletildi).
3. Sonuç klasörü: `TMP_FILES=clip1.mp4,clip1_kucult.mp4,clip2.mp4,clip2_kucult.mp4` (her iki dosya da eksiksiz küçültüldü, kaynaklar korundu).
4. `CloseMainWindow()` ile pencere temiz kapandı ve geçici klasör silindi (`CLEANUP_DONE`).

## Etkileşimli Görsel Deneme Durumu

Bu ortamda otomatik GUI fare sürücüsü ve ekran görüntüsü incelemesi bulunmadığı için aşağıdaki etkileşimli alt pencere ve görsel incelemeler elle **denenmedi**:

- Kaydedici pencereleri (bölge tutamaçları, çizim, büyüteç, mini şerit, prompter) ekranda tıklanarak görsel denetim: **denenmedi** (tüm 7 pencereye `apply_window_ui_scale` eklendi, birim testleri yeşil).
- Arapça, Almanca, %200 ölçek ve açık tema altında her sekmenin canlı gözle taşma/kesilme kontrolü: **denenmedi**.
