using System.Globalization;
using System.Text;
using System.Text.Encodings.Web;
using System.Text.Json;
using System.Text.Json.Serialization;
using VidShrink.Core;

namespace VidShrink.CevapAnahtari;

internal sealed class Yetenek(string ad, string[] kodekler, bool secenekler, string? hdr10) : IEncoderAvailability, IEncoderOptionAvailability, IHdr10EncoderAvailability
{
    public string Ad => ad;
    public string[] Kodekler => kodekler;
    public bool Secenekler => secenekler;
    public string? Hdr10 => hdr10;
    public bool HasEncoder(string name) => kodekler.Contains(name, StringComparer.OrdinalIgnoreCase);
    public bool WorksAsEncoder(string codec) => HasEncoder(codec);
    public EncoderProbeState EncoderState(string codec) => HasEncoder(codec) ? EncoderProbeState.Working : EncoderProbeState.NotWorking;
    public bool SupportsEncoderOption(string codec, string option, string value) => secenekler;
    public string? Hdr10PixelFormat(string codec) => HasEncoder(codec) ? hdr10 : null;
}

internal static partial class Program
{
    private static readonly JsonSerializerOptions Json = new()
    {
        Encoder = JavaScriptEncoder.UnsafeRelaxedJsonEscaping,
        PropertyNamingPolicy = JsonNamingPolicy.CamelCase,
        Converters = { new JsonStringEnumConverter() }
    };

    private static readonly (string Ad, MediaInfo Bilgi)[] Kaynaklar =
    {
        ("1080p30", Kaynak(1920, 1080, 30, 120)),
        ("1080p60-uzun", Kaynak(1920, 1080, 60, 3600)),
        ("1080p2997", Kaynak(1920, 1080, 30000.0 / 1001, 600)),
        ("720p24", Kaynak(1280, 720, 24, 300)),
        ("2160p60", Kaynak(3840, 2160, 60, 45)),
        ("dikey", Kaynak(1080, 1920, 30, 58.5)),
        ("tek-sayili", Kaynak(853, 479, 25, 91.37)),
        ("sessiz", Kaynak(1920, 1080, 30, 120) with { AudioCodec = null, AudioBitrateBps = 0, AudioChannels = 0, Streams = Akislar(false) }),
        ("51-ses", Kaynak(1920, 1080, 23.976, 5400) with { AudioCodec = "ac3", AudioBitrateBps = 640_000, AudioChannels = 6 }),
        ("anamorfik", Kaynak(720, 576, 25, 1200) with { VideoCodec = "mpeg2video", ParNum = 64, ParDen = 45, IsInterlaced = true, FieldOrder = "tt" }),
        ("hdr10", Hdr("smpte2084") with { MasteringDisplayMetadata = "G(13250,34500)B(7500,3000)R(34000,16000)WP(15635,16450)L(10000000,1)", ContentLightLevel = "1000,400" }),
        ("hlg", Hdr("arib-std-b67")),
        ("kucuk-dosya", Kaynak(1280, 720, 30, 20) with { FileSizeBytes = 6L * 1024 * 1024, TotalBitrateBps = 2_516_582 })
    };

    private static readonly Yetenek[] Yetenekler =
    {
        new("hepsi", new[] { "libx264", "libx265", "libsvtav1", "libvpx-vp9", "h264_nvenc", "hevc_nvenc", "av1_nvenc" }, true, "p010le"),
        new("yazilim", new[] { "libx264", "libx265", "libsvtav1" }, true, null),
        new("yalniz-x264", new[] { "libx264" }, false, null),
        new("intel", new[] { "libx264", "libx265", "h264_qsv", "hevc_qsv", "av1_qsv" }, false, "p010le"),
        new("amd", new[] { "libx264", "libx265", "h264_amf", "hevc_amf" }, false, null)
    };

    private static readonly (string Ad, Action<PlanOptions> Kur)[] Secenekler =
    {
        ("varsayilan", _ => { }),
        ("oto", o => o.Codec = CodecPreference.Auto),
        ("en-kucuk", o => o.Codec = CodecPreference.MaxCompression),
        ("hizli", o => { o.Codec = CodecPreference.Auto; o.SpeedMode = SpeedMode.Fast; }),
        ("hizli-uyumlu", o => o.SpeedMode = SpeedMode.Fast),
        ("arsiv", o => { o.Codec = CodecPreference.Auto; o.Intent = Intent.Archive; }),
        ("sosyal", o => { o.Codec = CodecPreference.Auto; o.Intent = Intent.SocialMedia; }),
        ("kalite-tavani", o => { o.Codec = CodecPreference.Auto; o.FillPolicy = FillPolicy.QualityCeiling; }),
        ("yerlesim-sabit", o => { o.AllowResolutionDrop = false; o.AllowFpsDrop = false; }),
        ("sdr", o => { o.Codec = CodecPreference.Auto; o.HdrPolicy = HdrPolicy.TonemapToSdr; }),
        ("kirpma", o => o.Trim = new TrimWindow(12.345, 19.876)),
        ("ses-mono", o => o.AudioChannels = AudioChannelOverride.Mono),
        ("ses-yok", o => o.AudioChannels = AudioChannelOverride.None),
        ("kilit-x265-crf", o => { o.LockedCodec = "libx265"; o.LockedMode = EncodeMode.Crf; o.LockedCrf = 22.5; o.LockedPreset = "medium"; }),
        ("kilit-svt", o => { o.LockedCodec = "libsvtav1"; o.LockedAudioKbps = 96; }),
        ("sabit-720", o => { o.FixedResolution = 720; o.MaxFps = 24; }),
        ("modul-16", o => o.ScaleModulus = 16),
        ("azami-kare", o => { o.FrameRate = FrameRateMode.Peak; o.MaxFps = 30; o.EncoderThreads = 4; }),
        ("mkv-tum-izler", o => { o.KeepAllTracks = true; o.DeliveredContainer = OutputContainer.Mkv; o.Codec = CodecPreference.Auto; })
    };

    private static readonly double[] Hedefler = { 8, 25, 100, 512.5 };

    private static IReadOnlyList<SourceStream> Akislar(bool ses) => ses
        ? new[]
        {
            new SourceStream(0, StreamKind.Video, "h264"),
            new SourceStream(1, StreamKind.Audio, "aac", "tur", true, false, 2, 128_000, 0, false, null, 48000),
            new SourceStream(2, StreamKind.Audio, "ac3", "eng", false, false, 6, 448_000, 0, false, "Yorum", 48000),
            new SourceStream(3, StreamKind.Subtitle, "subrip", "tur")
        }
        : new[] { new SourceStream(0, StreamKind.Video, "h264") };

    private static MediaInfo Kaynak(int w, int h, double fps, double sure) => new()
    {
        FilePath = "kaynak.mp4", FileSizeBytes = 500L * 1024 * 1024, DurationSeconds = sure, Width = w, Height = h, Fps = fps,
        VideoCodec = "h264", TotalBitrateBps = (long)(500.0 * 1024 * 1024 * 8 / sure), AudioCodec = "aac",
        AudioBitrateBps = 128_000, AudioChannels = 2, PixelFormat = "yuv420p", Streams = Akislar(true)
    };

    private static MediaInfo Hdr(string transfer) => Kaynak(3840, 2160, 24, 180) with
    {
        VideoCodec = "hevc", IsHdr = true, BitDepth = 10, PixelFormat = "yuv420p10le",
        ColorPrimaries = "bt2020", ColorTransfer = transfer, ColorSpace = "bt2020nc", ColorRange = "tv"
    };

    private static int Main(string[] args)
    {
        CultureInfo.DefaultThreadCurrentCulture = CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        if (SahteYoklayici(args, out var kod)) return kod;
        if (args.Length == 3 && args[0] == "olc") return OlcAsync(args[1], double.Parse(args[2])).GetAwaiter().GetResult();
        if (args.Length is not (1 or 2)) { Console.Error.WriteLine("kullanim: CevapAnahtari <klasor> [kume]"); return 64; }
        Directory.CreateDirectory(args[0]);
        var kumeler = new (string Ad, Func<string, int> Uret)[]
        {
            ("plan", Planlar), ("sayi", Sayilar), ("genis", Genis), ("kosu", Kosular),
            ("yoklama", Yoklamalar), ("kirpma", Kirpmalar), ("hdr10arti", Hdr10Artilar),
            ("pencere", Pencere), ("sahne", Sahne), ("siyahkenar", SiyahKenar), ("kalibrasyon", Kalibrasyon), ("donustur", Donustur), ("cizelge", Cizelge), ("kaydedici", Kaydedici), ("kalite", Kalite), ("destek", DestekSatirlari), ("renk", RenkSatirlari), ("mpris", MprisSatirlari), ("yukleme", YuklemeSatirlari), ("kullanici-verisi", KullaniciVerisiSatirlari), ("kaydedici-yardimcilari", KaydediciYardimcilari), ("kaydedici-ekranlar", KaydediciEkranlar), ("onayar", OnAyar), ("izleme", Izleme), ("efekt", DuzenleyiciEfekt), ("kurgu", DuzenleyiciKurgu), ("onizleme", DuzenleyiciOnizleme), ("aktarma", DuzenleyiciAktarma), ("adlar", DuzenleyiciAdlar), ("proje", DuzenleyiciProje), ("bicim", DuzenleyiciBicim), ("otio", DuzenleyiciOtio), ("yardimci", DuzenleyiciYardimci), ("guncelleme", Guncelleme), ("dil", Dil), ("kultur", Kulturler), ("kurulum", Kurulum), ("kurulummetin", KurulumMetinleri), ("altyazikodlama", AltyaziKodlama), ("altyaziag", AltyaziAg), ("liste", Liste), ("kaynak", KaynakParcalari), ("parca", Parca), ("yapayzeka", YapayZeka)
        };
        foreach (var (ad, uret) in kumeler)
            if (args.Length == 1 && ad is not ("kultur" or "kurulummetin" or "kaydedici-yardimcilari" or "kaydedici-ekranlar" or "destek" or "kullanici-verisi") || args.Length == 2 && args[1].Split(',').Contains(ad))
                Console.WriteLine($"{ad} {uret(Path.Combine(args[0], (ad == "kultur" ? "cultures" : ad == "kurulummetin" ? "texts" : ad) + ".jsonl"))}");
        return 0;
    }

    private static int Planlar(string yol)
    {
        using var y = Yazar(yol);
        Satir(y, new { tur = "baslik", surum = 1, taban = "0.0.3", isletim = "windows", hedefler = Hedefler });
        foreach (var (ad, bilgi) in Kaynaklar) Satir(y, new { tur = "kaynak", ad, bilgi });
        foreach (var v in Yetenekler) Satir(y, new { tur = "yetenek", v.Ad, v.Kodekler, v.Secenekler, v.Hdr10 });
        foreach (var (ad, kur) in Secenekler)
        {
            var o = new PlanOptions();
            kur(o);
            Satir(y, new { tur = "secenek", ad, secenek = o });
        }

        var adet = 0;
        foreach (var (kaynak, bilgi) in Kaynaklar)
        foreach (var (secenek, kur) in Secenekler)
        foreach (var yetenek in Yetenekler)
        {
            if (yetenek.Ad != "hepsi" && secenek is not ("varsayilan" or "oto" or "hizli")) continue;
            foreach (var hedef in Hedefler)
            {
                var o = new PlanOptions();
                kur(o);
                o.TargetMb = hedef;
                Satir(y, Durum(kaynak, bilgi, secenek, o, yetenek, hedef));
                adet++;
            }
        }
        return adet;
    }

    private static object Durum(string kaynak, MediaInfo bilgi, string secenek, PlanOptions o, Yetenek yetenek, double hedef)
    {
        var r = PlanCalculator.BuildDetailed(bilgi, o, null, yetenek);
        var p = r.Plan;
        var cikti = o.DeliveredContainer == OutputContainer.Mkv ? "cikti.mkv" : "cikti.mp4";
        var gecisler = p.ModeEnum == EncodeMode.PassThrough ? Array.Empty<IReadOnlyList<string>>()
            : p.ModeEnum == EncodeMode.TwoPass && !CodecModel.IsHardware(p.Codec) && FfmpegArguments.NeedsTwoPasses(p.Codec)
                ? new[] { FfmpegArguments.Build(bilgi, p, cikti, 1, "gecis", yetenek), FfmpegArguments.Build(bilgi, p, cikti, 2, "gecis", yetenek) }
                : new[] { FfmpegArguments.Build(bilgi, p, cikti, 0, null, yetenek) };
        return new
        {
            tur = "durum", kaynak, secenek, yetenek = yetenek.Ad, hedef,
            plan = new
            {
                p.Codec, p.Mode, p.VideoBitrateK, p.Crf, p.AudioCodec, p.AudioBitrateK, p.AudioChannels, p.Width, p.Height, p.Fps,
                p.Preset, p.Tune, p.PixelFormat, p.ExtraArgs, p.PeakEqualsRate, p.TurboFirstPass, nedenler = p.ReasonCodes.Select(n => n.Code)
            },
            tahmin = new[] { r.Estimate.ExpectedMb, r.Estimate.LowMb, r.Estimate.HighMb },
            kalite = r.PredictedQuality,
            gecisler
        };
    }

    private static int Sayilar(string yol)
    {
        using var y = Yazar(yol);
        var girdiler = new List<double>
        {
            0, -0.0, 0.5, 1.5, 2.5, -0.5, -1.5, -2.5, 0.05, 0.15, 0.25, 0.35, 1.005, 2.675, 1.0005, 1.0015, 0.0005, 0.00049999,
            0.1 + 0.2, 29.97, 30000.0 / 1001, 24000.0 / 1001, 59.94, 1e-7, 999.9995, 123456.7895, 1234567.125, 4503599627370495.5
        };
        for (var i = 1; i <= 200; i++) girdiler.Add(i * 0.125 + (i % 7) * 0.0005);
        for (var i = 1; i <= 100; i++) girdiler.Add(i / 3.0);
        for (var i = 1; i <= 100; i++) girdiler.Add(i * 1.2345);
        string[] bicimler = { "0", "0.#", "0.##", "0.###", "0.####", "0.#####", "0.######", "0.0", "0.00", "0.0000", "00", "000" };
        foreach (var x in girdiler)
            Satir(y, new
            {
                x,
                cift = Enumerable.Range(0, 5).Select(d => Math.Round(x, d)),
                uzak = Enumerable.Range(0, 5).Select(d => Math.Round(x, d, MidpointRounding.AwayFromZero)),
                bicim = bicimler.ToDictionary(b => b, b => x.ToString(b, CultureInfo.InvariantCulture))
            });
        return girdiler.Count;
    }

    private static StreamWriter Yazar(string yol) => new(yol, false, new UTF8Encoding(false)) { NewLine = "\n" };

    private static void Satir(StreamWriter y, object deger) => y.WriteLine(JsonSerializer.Serialize(deger, Json));
}
