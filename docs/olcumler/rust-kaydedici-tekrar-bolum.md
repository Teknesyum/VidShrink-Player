# Rust anında tekrar ve kayıt bölümleri

`ReplayRecorder` FFmpeg'in segment çoklayıcısıyla iki saniyelik Matroska parçalarını halkalı bir dizine yazar. `save` sırasında açık parça bekletilir, kopyalanan parçaların boyut ve değişiklik zamanı denetlenir. Hazır parçalar akış kopyasıyla tek MP4, MOV veya MKV dosyasına yazılırken yakalama sürer. `stop` yakalamayı kapatır ve yalnız kendi tampon dizinini siler.

`RecorderSession::mark` kayıt zamanını kullanır. İşaretler arasında en az bir saniye bırakılır. Bölünmüş kayıtta zaman parça içindedir, birleşik kayıtta duraklamalar çıkarılmış toplam kayıt süresidir. Bölüm adı `title_chapters` ile verilir. Bölümler MP4, MOV ve MKV'ye akış kopyası sırasında yazılır. Bölüm yazımı düşerse video teslimi sürer ve `RecordResult::marks_lost` kaybı bildirir.

## Doğrulama

- Gerçek Windows masaüstü yakalamasında iki parçalı oturumdan 80 kareli, 5,333 saniyelik MP4 çıktı. ffprobe iki bölüm başlığını okudu. FFmpeg dosyayı tamamıyla çözdü. İptal süreci ve geçici çıktıları temizledi.
- Gerçek Windows masaüstüyle anında tekrarda **3 tamamlanmış parça** tek MP4'e yazıldı. FFmpeg çıktıyı baştan sona çözdü. Kaydetme sırasında tamponun süreci canlıydı. Durdurmadan sonra yalnız teslim edilen MP4 kaldı.
- Birim testleri bir saniyelik işaret sınırını, parça zamanını, FFmetadata kaçışını, milisaniye yuvarlamasını ve kronolojik tampon seçimini kapsar.
- Gerçek koşular test çalıştırıcısıyla yapıldı. Üretim süreç bağdaştırıcısı, sesli tekrar, donanım kodlayıcıları, başka işletim sistemleri ve uzun süreli tampon sarımı denenmedi.

## Yerel denetimler

- `cargo fmt --all --check` ve `cargo clippy --locked --workspace --all-targets -- -D warnings` geçti.
- Tam Rust testinde dokunulmayan `vidshrink-update` sandığındaki `geri_alma_da_yarida_kesilse_sonraki_acilis_tamamlar` testi düştü. Aynı test yalnız koşulduğunda da düştü. İlk tekrar o test hariç geçti. En son tam yerel koşuda aynı sandıkta `yarim_kalan_takasin_ustune_yeni_takas_once_geri_alir` testi de `Stuck` ile düştü. Kaydedici testleri geçti.
- FFmpeg ile doğrudan DirectShow yoklaması 2 ses ve 2 video aygıtı bildirdi. Bu yoklama henüz ortak Rust süreç bağdaştırıcısından geçmiyor.

`175a855a9` commit’inin Rust denetimleri GitHub Actions’ta izlenebilir. [Tekrar ve bölüm CI](https://github.com/Teknesyum/VidShrink-Player/actions/runs/52744113404)
