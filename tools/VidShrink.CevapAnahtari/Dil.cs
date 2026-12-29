using System.Globalization;
using System.Text;
using System.Text.Json;
using VidShrink.App;
using VidShrink.App.Localization;
using VidShrink.Core;

namespace VidShrink.CevapAnahtari;

internal static partial class Program
{
    private static readonly string DilKoku = Path.Combine("src", "VidShrink.App", "Locales");

    private static string[] Diller()
    {
        Strings.UseRoot(Path.GetFullPath(DilKoku));
        Strings.AssertOnMissingKey = false;
        var diller = Strings.Languages.OrderBy(d => d, StringComparer.Ordinal).ToArray();
        return diller.Length == 42 ? diller : throw new InvalidOperationException($"{diller.Length} dil bulundu; depo kökünden koşun");
    }

    private static int Kulturler(string yol)
    {
        using var yazici = new StreamWriter(yol, false, new UTF8Encoding(false)) { NewLine = "\n" };
        var diller = Diller();
        foreach (var dil in diller)
        {
            var k = Strings.CultureOf(dil);
            var (s, t) = (k.NumberFormat, k.DateTimeFormat);
            yazici.WriteLine(JsonSerializer.Serialize(new
            {
                Language = dil,
                Decimal = s.NumberDecimalSeparator,
                Group = s.NumberGroupSeparator,
                GroupSizes = s.NumberGroupSizes,
                Negative = s.NegativeSign,
                Percent = s.PercentSymbol,
                PercentPattern = s.PercentPositivePattern,
                Calendar = t.Calendar.GetType().Name.Replace("Calendar", ""),
                Months = t.MonthGenitiveNames[..12],
                Days = t.AbbreviatedDayNames,
                Halves = new[] { t.AMDesignator, t.PMDesignator },
                ShortDate = t.ShortDatePattern,
                ShortTime = t.ShortTimePattern,
                DateSeparator = t.DateSeparator,
                TimeSeparator = t.TimeSeparator
            }, Json));
        }
        return diller.Length;
    }

    private static readonly string[] DilParcalari =
    {
        "video", "ve", "of", "için", "indir", "ısı", "istanbul", "iPhone", "mp4", "MP4,", "ffmpeg'i", "libx264", "h264_nvenc:", "12", "3.5", "1,25", "{0}", "{10}", "mb", "MB", "kbps", "fps,", "s", "(mb)", "(kb/s)", "(kısa)",
        "(çok uzun bir parantez içi)", "×", "1920×1080", "–", "a–b", "ses/görüntü", "ses/altyazı/uzunbirparça", "→", "•", "\n", "\n• ", "\t", "\u00a0", "dosya.", "dosya:", "neden?", "bitti!", "a;b", "“tırnak”", "'tek", "-5", "4k", "(4k)", "ß", "ŉ", "ǆ",
        "ı", "ά", "σ", "και", "и", "для", "файл", "हिन्दी", "में", "ไทย", "ฟรี", "বাংলা", "日本語", "動画/音声", "한국어", "ملف", "الفيديو،", "קובץ", "וידאו", "فایل", "(ملف", "MP4)", "٣", "Ⅷ", "ª", "²", "\u200e", "hqdn3d", "storage", "av1/hevc", "vp9.", "crf=23", "__", "...", "10%", "5x", "2×", "✓", "e\u0301", "w", "z", "y"
    };

    private static readonly string[] DogrulamaCumleleri =
    {
        "Trim times must use HH:MM:SS format.", "Start time cannot be negative.", "End time must be greater than zero.", "End time must be after start time.", "Start time must be before the end of the source.", "Resolution dimensions must be positive.",
        "Resolution dimensions must be even for the selected pixel format.", "Frame rate must be greater than zero.", "Stream copy cannot change resolution or frame rate.", "GIF requires video encoding and cannot use stream copy.",
        "Image sequence output requires video encoding and cannot use stream copy.", "Burning subtitles requires video encoding.", "The source has no audio stream to copy.", "The source has no video stream; choose an audio container.", "The source has no audio stream to extract.",
        "The trim end must come after the trim start.", "No audio track is selected.", "Audio channel count must be positive.", "The MXF container carries only 48000 Hz audio.", "GIF palette colors must be between 2 and 256.", "GIF loop count must be between -1 and 65535.",
        "The GIF dither mode is not supported.", "Cover art must be a PNG or JPEG image.", "Cover art can be written only to MP4 or MKV.", "Cover art in MP4 requires video stream copy.", "Making video from audio needs an H.264, H.265, VP9 or AV1 encoder.", "The audio file has no embedded cover; pick a cover image.",
        "The WebM container does not support the selected H.264 video encoder.", "The MP4 container does not support the selected PCM audio encoder.", "The AVI container does not support copying the source vp9 video stream.", "The AVI container does not support copying the source  video stream.",
        "The MP4 container does not support copying the source truehd audio stream.", "The WAV container carries only one audio track.", "The Opus audio encoder does not support 44100 Hz.", "The libx264 encoder does not support the tune setting.",
        "The a container does not support the selected b container does not support the selected c video encoder.", "The  container carries only one audio track.", "The container carries only one audio track.", "Bilinmeyen bir hata {0}.", ""
    };

    private static string Ozet(string metin)
    {
        var h = 0xcbf29ce484222325UL;
        foreach (var b in Encoding.UTF8.GetBytes(metin)) h = (h ^ b) * 0x100000001b3UL;
        return h.ToString("x16");
    }

    private static int Dil(string yol)
    {
        using var yazici = new StreamWriter(yol, false, new UTF8Encoding(false)) { NewLine = "\n" };
        var sayi = 0;
        void Yaz(object o) { yazici.WriteLine(JsonSerializer.Serialize(o, Json)); sayi++; }
        var diller = Diller();
        var anahtarlar = Strings.KeysOf("en").OrderBy(a => a, StringComparer.Ordinal).ToArray();
        foreach (var dil in diller)
        {
            Strings.Use(dil);
            Yaz(new
            {
                Tur = "katalog",
                Dil = dil,
                Etiket = Strings.LanguageLabel(dil),
                Sagdan = Strings.IsRightToLeft,
                Araliksiz = Strings.IsUntrackedLanguage(dil),
                Sayi = anahtarlar.Length,
                Ozetler = string.Concat(anahtarlar.Select(a => Ozet(string.Join("\u0001",
                    Strings.Get(a), Strings.Get(a, "12,5", "mp4", "ملف", "x", "y"), LanguageCatalog.Display(Strings.Get(a)),
                    Bicim.Satir.SonuBagla(LanguageCatalog.Display(Strings.Get(a))), Bicim.Satir.Yalit(Strings.Get(a))))))
            });
            Yaz(new { Tur = "dogrulama", Dil = dil, Sonuclar = DogrulamaCumleleri.Select(c => new[] { c, LanguageCatalog.Validation(c) }) });
            Yaz(new { Tur = "isaret", Dil = dil, Sonuc = LanguageCatalog.EncodeMarker(dil, 1, 2, 3) });
        }

        var r = new Random(20261229);
        for (var i = 0; i < 6000; i++)
        {
            var dil = diller[r.Next(diller.Length)];
            var b = new StringBuilder();
            for (var n = r.Next(1, 9); n > 0; n--) b.Append(DilParcalari[r.Next(DilParcalari.Length)]).Append(r.Next(12) == 0 ? "" : " ");
            var metin = r.Next(3) == 0 ? b.ToString() : b.ToString().Trim();
            var baslik = LanguageCatalog.Title(metin, dil);
            Yaz(new { Tur = "metin", Dil = dil, Metin = metin, Baslik = baslik, Bagli = Bicim.Satir.Bagla(metin), Sonu = Bicim.Satir.SonuBagla(metin), Yalitik = Bicim.Satir.Yalit(metin) });
        }

        double[] sabit = { 0, -0.0, 0.004, -0.004, 0.05, 0.5, 1.5, 2.5, -2.5, 0.125, 0.145, 0.375, 0.995, 1, 99.95, 999.5, 1000, 1234.5, 99999.5, 100000, 1234567.891, -9876543.21, 12345678901, 1e15, 2.4999999999999996 };
        foreach (var dil in diller)
        {
            var k = Strings.CultureOf(dil);
            foreach (var x in sabit.Concat(Enumerable.Range(0, 15).Select(_ => (r.NextDouble() - 0.2) * Math.Pow(10, r.Next(-2, 9)))))
                Yaz(new
                {
                    Tur = "sayi", Dil = dil, X = x,
                    Kaliplar = new[] { "0", "0.0", "0.00", "0.#", "0.##", "0.###", "00" }.Select(p => x.ToString(p, k)),
                    Binlik = x.ToString("N0", k), Yuzde = x.ToString("P0", k), Isaretli = Bicim.Yuzde.Isaretli(x, k),
                    Bayt = Bicim.Boyut.Bayt((long)x, k)
                });
            for (var i = 0; i < 60; i++)
            {
                var an = new DateTime(1990, 1, 1).AddMinutes(r.NextInt64(70L * 366 * 24 * 60));
                if (i < 24) an = new DateTime(2020 + i, 3, 19 + i % 4, i, 5, 0);
                Yaz(new { Tur = "tarih", Dil = dil, An = new[] { an.Year, an.Month, an.Day, an.Hour, an.Minute }, Damga = an.ToString("d MMMM HH:mm", k), Gun = an.ToString("ddd HH:mm", k), Kisa = an.ToString("g", k) });
            }
        }
        var nevruz = new PersianCalendar();
        for (var yil = 1300; yil <= 1500; yil++)
        {
            var an = nevruz.ToDateTime(yil, 1, 1, 0, 0, 0, 0);
            Yaz(new { Tur = "nevruz", Yil = yil, An = new[] { an.Year, an.Month, an.Day } });
        }
        return sayi;
    }
}
