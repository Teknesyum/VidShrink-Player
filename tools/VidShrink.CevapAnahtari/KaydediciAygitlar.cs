using System.Reflection;
using VidShrink.Core;
using VidShrink.Ffmpeg;

namespace VidShrink.CevapAnahtari;

internal static partial class Program
{
    private static void KaydediciAygitlar(string yol)
    {
        using var y = Yazar(yol);
        foreach (var (ad, metin) in new[]
        {
            ("eski", "[dshow @ 001] DirectShow video devices\r\n[dshow @ 001]  \"Kamera\"\r\n[dshow @ 001] Alternative name \"@video\"\r\n" +
                "[dshow @ 001] DirectShow audio devices\r\n[dshow @ 001] \"Mikrofon Örnek\"\r\n[dshow @ 001] Alternative name \"@device_cm_mic\"\r\n" +
                "[dshow @ 001] \"Stereo Mix\"\r\n"),
            ("yeni", "[dshow @ 001] \"Kamera\" (video)\n[dshow @ 001] \"Mikrofon\"(audio)\n[dshow @ 001] a warning\n" +
                "[dshow @ 001] Alternative name \"@device_cm_one\"\n[dshow @ 001] \"Mikrofon\" (audio)\n" +
                "[dshow @ 001] Alternative name \"@device_cm_two\"\n[dshow @ 001] \"Wave Out Mix\" (audio)\n"),
            ("etiket", "\"yok\"\n\"Yok\" (AUDIO)\n\"\" (audio)\nAlternative name \"@nothing\"\n" +
                "\"Camera (USB)\" (video)\n\"What U Hear\" (audio)\nDirectShow video devices (some may be both)\n" +
                "\"Geri Dongu\" (audio)\n\"Kamera iki\"\nAlternative name \"@camera\"\n"),
            ("gecersiz", "[dshow @ 001] Could not enumerate\n DirectShow   audio devices\n\"girdi yok\"\n"),
            ("bos", "")
        })
        {
            var liste = AygitAyrisimi<CaptureDeviceList>("ParseDirectShow", metin);
            Satir(y, new { tur = "dshow", ad, metin, sonuc = liste,
                loopback = AygitAyrisimi<CaptureDeviceList>("WithLoopback", liste) });
        }

        foreach (var (ad, metin) in new[]
        {
            ("kamera-ekran", "[AVFoundation @ 01] AVFoundation video devices:\r\n[AVFoundation @ 01] [0] FaceTime HD Camera\r\n" +
                "[AVFoundation @ 01] [1] Capture screen 0\r\n[AVFoundation @ 01] [2] Capture screen 1\r\n" +
                "[AVFoundation @ 01] [3] Yakalama Kartı\r\n[AVFoundation @ 01] AVFoundation audio devices:\r\n" +
                "[AVFoundation @ 01] [0] Mikrofon\r\n[AVFoundation @ 01] [04] BlackHole 2ch\r\n"),
            ("sinir", "[prefix] [0] ignored\n[0] no-prefix ignored\nAvFoundation VIDEO devices\n[prefix] [01] capture screen 0\n" +
                "[prefix] [02] Cam\tInternal  \n[prefix] [bad] ignore\n[prefix] [03]ignore\n[prefix] [04] \n" +
                "[prefix] AVFoundation Audio devices\n[prefix] [7]\tMonitor Of Output  \n"),
            ("bos", "")
        })
            Satir(y, new { tur = "avfoundation", ad, metin, sonuc = AygitAyrisimi<CaptureDeviceList>("ParseAvFoundation", metin) });

        foreach (var (ad, metin) in new[]
        {
            ("pulse", "4\talsa_input.device\tPipeWire\ts16le 2ch 48000Hz\tRUNNING\r\n" +
                "8\t alsa_output.device.monitor \tPipeWire\tfloat32le 2ch 48000Hz\tIDLE\r\n"),
            ("sinir", "ignored\n1\t\tjunk\n\tloopback\t\n3\tMonitor Of Stereo\t\n4\tstereo miks\t\n5\tMikrofon\t\n6\taudiosource\t\n"),
            ("bos", "")
        })
            Satir(y, new { tur = "pulse", ad, metin, sonuc = AygitAyrisimi<CaptureDeviceList>("ParsePulse", metin) });

        foreach (var (ad, metin) in new[]
        {
            ("araliklar", "[dshow @ 1] DirectShow video device options (from video devices)\n" +
                "[dshow @ 1] pixel_format=yuyv422 min s=1920x1080 fps=15 max s=1920x1080 fps=60\n" +
                "[dshow @ 1] vcodec=mjpeg min s=1280x720 fps=35 max s=1280x720 fps=120\n" +
                "[dshow @ 1] vcodec=mjpeg min s=1280x700 fps=30 max s=1280x720 fps=29.97003\n" +
                "[dshow @ 1] vcodec=mjpeg min s=1280x720 fps=24 max s=1280x720 fps=30\n" +
                "[dshow @ 1] vcodec=h264 min s=1080x1920 fps=30\tmax s=1080x1920 fps=30\r\n" +
                "[dshow @ 1] DirectShow audio device options\n[dshow @ 1] min s=3840x2160 fps=30 max s=3840x2160 fps=60"),
            ("sinir", "min s=320x240 fps=10 max s=320x240 fps=60\nDirectShow video device options\n" +
                "min s=0x0 fps=0...1 max s=640x480 fps=60\nmin s=0x0 fps=10 max s=0x480 fps=60\n" +
                "min s=0x0 fps=0 max s=640x480 fps=0\nmin s=0x0 fps=70 max s=640x480 fps=60\n" +
                "min s=0x0 fps=1 max s=2147483648x480 fps=60\nmin s=0x0 fps=1 max s=320x240 fps=29.97"),
            ("bos", "")
        })
        {
            var modes = AygitAyrisimi<IReadOnlyList<CameraMode>>("ParseDirectShowModes", metin);
            Satir(y, new { tur = "mod", ad, metin, sonuc = modes.Select(m => new { m.Width, m.Height, m.Fps }) });
        }
    }

    private static T AygitAyrisimi<T>(string ad, object girdi) =>
        (T)typeof(CaptureDevices).GetMethod(ad, BindingFlags.Static | BindingFlags.NonPublic)!.Invoke(null, [girdi])!;
}
