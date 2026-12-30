# Rust kayıt oturumu

`RecorderSession` başlatma, ilerleme, duraklatma, sürdürme, bitirme ve iptal durumlarını yönetir. Geçici Matroska parçaları hedef dizinin altındaki kilitli oturum dizininde durur. Duraklatma parçayı kapatır, sürdürme yeni bir parça açar. Bitirme parçaları akış kopyalayarak birleştirir ve hedef kaba yazar. Var olan bir hedef dosya korunur. İptal çalıştırıcıdan süreci durdurmasını ister ve oturumun açtığı dosyaları siler. Düşen oturumun parçaları `find_orphan_captures` ile bulunur ve `recover` ile ayrı bir dosyaya aktarılır.

`RecordingBackend` süreç başlatma ve tek komut çalıştırma işlemlerini, `RecordingProcess` ise ilerleme, düzgün kapanış ve zorla durdurmayı taşır. Oturum başlatmaya 15, kapanışa 10, teslim komutuna 60 saniye verir. Arayüz bu çağrıları kendi iş parçacığı dışında çalıştırmalı. `poll` ilerlemeyi ve doğal çıkışı işler, bölme sınırı uygunsa yeni parçayı açar.

## Deneme

Windows'ta `oturum` testinin isteğe bağlı gerçek FFmpeg koşusu, 128×96 piksel masaüstü bölgesini `gdigrab` ile 15 fps'de yakaladı. İki parça 80 karelik ve ffprobe'a göre 5,333 saniyelik bir MP4 verdi. FFmpeg dosyanın tamamını hata vermeden çözdü. İptalde test çalıştırıcısı çocuk süreci sonlandırdı ve oturum dizini ile hedef dosyanın bulunmadığı doğrulandı. Video ve günlük çalışma klasöründe kaldı ve temizlendi.

Süreçten bağımsız test duraklama ve sürdürme durumlarını, var olan hedefin korunmasını, önizleme dosyasının iptalde silinmesini ve bırakılmış kaydın kurtarılmasını doğruladı.

## Ortak süreç katmanı için açık iş

Masaüstü koşusu test çalıştırıcısını kullandı. Üretim için `vidshrink_ffmpeg::tools::run` ile aygıt bağdaştırıcısı ve `RecordingBackend` uygulaması bekliyor. Birleştirilen tabanda `tools::spawn` stdin'i kapalı açıyor, `stop` ve `run` çağrıları süresiz bekleyebiliyor ve `rust/Cargo.lock` kaydediciden `vidshrink-ffmpeg`e bağımlılık içermiyor. Borulu stdin, süre sınırlı bekleme ve iki çıktı kanalını düzenli boşaltan ortak süreç sahipliği istendi. Bu nedenle uygulama kapanışında üretim FFmpeg sürecinin de kapandığı ve canlı aygıt listesinin ortak süreç yolundan geldiği doğrulanmadı.

Bu koşuda ses, fiziksel kamera, Linux, macOS ve HDR yakalama denenmedi.

`a61930d0c` için Windows ve Linux Rust CI işleri geçti. [Oturum CI](https://github.com/Teknesyum/VidShrink-Player/actions/runs/52741870695)
