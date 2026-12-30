# Rust kaydedicide sistem sesi ve ekran görüntüsü

`FfmpegBackend`, kayıt sürecini `vidshrink_ffmpeg::live::Live` ile açar. DirectShow ve AVFoundation aygıt yoklaması FFmpeg'in stderr çıktısını, PulseAudio yoklaması pactl stdout çıktısını kullanır. Yerel DirectShow denemesi WASAPI dahil üç ses girdisi ve iki video aygıtı bildirdi.

- Uzun teslim, tekrar kaydetme ve kurtarma bir toplam süre sınırı kullanmaz. `Cancel` FFmpeg beklerken veya dosya kopyalanırken denetlenir. İptalden sonra ham parçalar başka bir teslim denemesi için kalır.
- Tekrar, düğmeye basıldığında açık parçanın diske yazılmış baytlarını da alır. Segment çoklayıcısı Matroska kümelerini sık boşaltır. Tampon açıkken ilk parçadan kayıt, ardından çok parçalı kayıt gerçek masaüstü yakalamasıyla denendi.
- İlk bölüm işareti 2 döndürür. Çöken kayıtta ffprobe paket görebildiği parçalar seçilir ve `RecordOutcome::Partial` ile teslim edilir. Son parça kurtarıldığında kaydedicinin oturum klasörü temizlenir.
- Windows sistem sesi için varsayılan çıkış aygıtı ve seçilen uygulamanın süreç ağacı WASAPI ile okunur. Her kayıt ayrı, yerel ve sahibine açık bir boru kullanır. Aygıt veya uygulama açılmazsa durum `Unavailable` olur ve boru zaman çizelgesini sessizlikle sürdürür. Seçilen uygulama susarsa kayıt açık kalır; süreci kapanırsa aynı adlı yeni süreç aranır. Seçilen uygulama yerine genel sistem sesi kullanılmaz.
- FFmpeg'in `volume@ptt` filtresi, `set_microphone` ile stdin'den açılır veya kapatılır. Bas-konuş açıkken duraklatılıp sürdürülürse yeni parçaya açık durum gönderilir.
- `snapshot::capture` tek kareyi ayrı FFmpeg çağrısıyla üretir. Kamera kaydı sırasında `RecorderSession::snapshot` oturumun son tam PNG karesini kopyalar. Hedefte var olan dosya korunur.

## Deneme

Windows'ta varsayılan ve uygulamaya özel WASAPI istemcileri açıldı, iki Matroska çıktısında da ffprobe ses paketi buldu. Bas-konuş denemesi sentetik 440 Hz girdide açma ve kapatma komutlarını gönderdi. FFmpeg tepeyi açık kısımda −18 dB, kapandıktan sonra −91 dB ölçtü. İptal belirteci koşan bir FFmpeg komutunu sonlandırdı. Masaüstü koşusunda kayıt sürerken PNG alındı, kayıt duraklatılıp sürdürüldü ve MP4 baştan sona çözüldü.

Fiziksel kamera karesinin kopyalanması, aygıtın kayıt sırasında çıkarılması, WASAPI'nin yakalanan ses seviyesini kaynakla karşılaştırma ve macOS/Linux ses yakalaması bu koşuda denenmedi.
