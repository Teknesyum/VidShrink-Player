# Rust GPUI Kaydedici Sekmesi — Doğrulama ve 5 Saniyelik Gerçek Ekran Kaydı

Tarih: 2026-12-30  
Taban: `3ac5e730f`

## Gerçek Ekran Kaydı (5 Saniye)

Komut: `cargo test --locked --manifest-path rust/Cargo.toml -p vidshrink-app real_screen_5s_capture_probe_and_cleanup -- --ignored --nocapture`

- **Yöntem:** `RecorderWorker::spawn_ffmpeg()` + `RecorderTargetKind::Screen` + `RecorderContainer::Mp4` + `libx264` (`veryfast`, 30 fps)
- **Çözünürlük:** `2560 × 1440`
- **Kare hızı (`r_frame_rate`):** `30/1`
- **Süre (`duration`):** `6.333000` sn
- **Kare sayısı (`nb_read_frames`):** `180`
- **Dosya boyutu (`size`):** `622719` bayt (~0,62 MB)
- **Temizlik:** `ffprobe` ölçümü sonrası geçici kayıt klasörü ve MP4 dosyası silindi (`!output.exists()` doğrulandı).

```text
width=2560
height=1440
r_frame_rate=30/1
duration=6.333000
nb_read_frames=180
duration=6.333000
size=622719
```
