using System.Text.Json;
using System.Text.Json.Serialization;
using VidShrink.Core;

namespace VidShrink.CevapAnahtari;

internal static partial class Program
{
    private static readonly (string Ad, MediaInfo Bilgi)[] EkKaynaklar =
    {
        ("hdr10plus", Hdr("smpte2084") with { HasHdr10Plus = true, MasteringDisplayMetadata = "G(13250,34500)B(7500,3000)R(34000,16000)WP(15635,16450)L(10000000,1)", ContentLightLevel = "1000,400" }),
        ("dolby-81", Hdr("smpte2084") with { DolbyVisionProfile = 8, DolbyVisionCompatibilityId = 1 }),
        ("dolby-5", Hdr("smpte2084") with { DolbyVisionProfile = 5, DolbyVisionCompatibilityId = 0 }),
        ("hevc-kaynak", Kaynak(1920, 1080, 30, 240) with { VideoCodec = "hevc" }),
        ("bol-butce", Kaynak(1280, 720, 30, 12))
    };

    private static readonly Yetenek[] EkYetenekler =
    {
        new("mf", new[] { "h264_mf", "hevc_mf" }, false, null),
        new("mac", new[] { "libx264", "h264_videotoolbox", "hevc_videotoolbox" }, false, null),
        new("vp9", new[] { "libvpx-vp9", "libx264" }, true, null)
    };

    private static readonly (string Ad, Action<PlanOptions> Kur)[] EkSecenekler =
    {
        ("vp9", o => { o.LockedCodec = "libvpx-vp9"; o.DeliveredContainer = OutputContainer.WebM; }),
        ("kilit-x264", o => o.LockedCodec = "libx264"),
        ("vp9-tavan", o => { o.LockedCodec = "libvpx-vp9"; o.FillPolicy = FillPolicy.QualityCeiling; }),
        ("tabanlar", o => { o.MinResolutionHeight = 1080; o.MinFps = 48; o.EncoderPath = EncoderPathOverride.Hardware; }),
        ("oto-preset", o => { o.Codec = CodecPreference.Auto; o.LockedPreset = "slow"; }),
        ("vp9-crf", o => { o.LockedCodec = "libvpx-vp9"; o.LockedMode = EncodeMode.Crf; o.LockedCrf = 31; }),
        ("mf", o => o.LockedCodec = "h264_mf"),
        ("mf-crf", o => { o.LockedCodec = "h264_mf"; o.LockedMode = EncodeMode.Crf; }),
        ("videotoolbox", o => { o.LockedCodec = "hevc_videotoolbox"; o.FillPolicy = FillPolicy.QualityCeiling; }),
        ("kilit-iki-gecis", o => o.LockedMode = EncodeMode.TwoPass),
        ("kilit-iki-gecis-crf", o => { o.LockedMode = EncodeMode.TwoPass; o.LockedCrf = 20; }),
        ("crf-yuksek", o => { o.LockedCodec = "libx264"; o.LockedMode = EncodeMode.Crf; o.LockedCrf = 70; }),
        ("crf-eksi", o => { o.LockedCodec = "libsvtav1"; o.LockedMode = EncodeMode.Crf; o.LockedCrf = -4; }),
        ("tune-film", o => { o.LockedCodec = "libx264"; o.LockedTune = "film"; }),
        ("tune-gecersiz", o => { o.LockedCodec = "libx265"; o.LockedTune = "film"; }),
        ("tune-svt", o => { o.LockedCodec = "libsvtav1"; o.LockedTune = "2"; o.LockedPreset = "5"; }),
        ("hizli-kilit-preset", o => { o.SpeedMode = SpeedMode.Fast; o.LockedCodec = "libx265"; o.LockedPreset = "slow"; }),
        ("hizli-x264-preset", o => { o.SpeedMode = SpeedMode.Fast; o.LockedCodec = "libx264"; o.LockedPreset = "veryslow"; }),
        ("preset-gecersiz", o => { o.LockedCodec = "libx264"; o.LockedPreset = "olmayan"; }),
        ("en-az-720", o => o.MinResolutionHeight = 720),
        ("en-az-2160", o => o.MinResolutionHeight = 2160),
        ("en-az-60-kare", o => o.MinFps = 60),
        ("en-az-24-kare", o => o.MinFps = 24),
        ("yol-donanim", o => o.EncoderPath = EncoderPathOverride.Hardware),
        ("yol-yazilim", o => { o.Codec = CodecPreference.Auto; o.EncoderPath = EncoderPathOverride.Software; }),
        ("yol-kodekle", o => { o.LockedCodec = "libx264"; o.EncoderPath = EncoderPathOverride.Hardware; }),
        ("ses-512", o => { o.LockedAudioKbps = 512; o.AudioChannels = AudioChannelOverride.Stereo; }),
        ("ses-mono-kbps", o => { o.LockedAudioKbps = 192; o.AudioChannels = AudioChannelOverride.Mono; }),
        ("ses-yok-kbps", o => { o.LockedAudioKbps = 192; o.AudioChannels = AudioChannelOverride.None; }),
        ("ses-flac", o => { o.AudioCodec = AudioCodecChoice.Flac; o.DeliveredContainer = OutputContainer.Mkv; }),
        ("ses-eac3", o => { o.AudioCodec = AudioCodecChoice.Eac3; o.AudioSampleRate = 48000; o.AudioDrcScale = 1.5; }),
        ("ses-ac3-izler", o => { o.AudioCodec = AudioCodecChoice.Ac3; o.KeepAllTracks = true; o.PreferredLanguage = "eng"; }),
        ("ses-suzgec", o => { o.AudioLoudnorm = true; o.AudioDenoise = true; o.AudioGainDb = -3.5; o.AudioSampleRate = 22050; }),
        ("platform", o => { o.PlatformDelivery = true; o.DeliveredContainer = OutputContainer.Mp4; }),
        ("mov", o => { o.DeliveredContainer = OutputContainer.Mov; o.KeepAllTracks = true; }),
        ("webm", o => { o.Codec = CodecPreference.MaxCompression; o.DeliveredContainer = OutputContainer.WebM; o.KeepAllTracks = true; }),
        ("metasiz", o => { o.DropMetadata = true; o.FrameRate = FrameRateMode.Constant; o.Priority = EncodePriority.Low; }),
        ("dis-altyazi", o => { o.ExternalSubtitles = new[] { new ExternalSubtitle("alt tur.srt", "subrip", "tur", 40_000), new ExternalSubtitle("alt.ass", "ass", null, 90_000) }; o.SubtitleLanguages = new[] { "tur" }; }),
        ("dis-ses", o => o.ExternalAudio = new ExternalAudio("yorum.m4a", "eng")),
        ("dis-ses-yerine", o => { o.ExternalAudio = new ExternalAudio("muzik.flac", null, true); o.FirstSubtitleOnly = true; }),
        ("kirpma-hdr", o => { o.Codec = CodecPreference.MaxCompression; o.Trim = new TrimWindow(2, 11.5); }),
        ("algilanan-serit", o => o.DetectedCrop = new CropRect(1920, 800, 0, 140)),
        ("suzgec-gurultu", o => o.Filters = new VideoFilterOptions { Denoise = DenoiseFilter.NlMeans, DenoiseStrength = FilterStrength.Strong, Sharpen = SharpenMode.Medium, ChromaSmooth = ChromaSmoothMode.Light, Deblock = true, Deband = true }),
        ("suzgec-hqdn", o => o.Filters = new VideoFilterOptions { Denoise = DenoiseFilter.Hqdn3d, DenoiseStrength = FilterStrength.Light, Sharpen = SharpenMode.Strong, ChromaSmooth = ChromaSmoothMode.Strong, Scaler = ScaleAlgorithm.Spline }),
        ("suzgec-don", o => o.Filters = new VideoFilterOptions { Transpose = TransposeMode.Clockwise, Grayscale = true, Deinterlace = DeinterlaceMode.On, Scaler = ScaleAlgorithm.Bicubic }),
        ("suzgec-cevir", o => o.Filters = new VideoFilterOptions { Transpose = TransposeMode.FlipVertical, Deinterlace = DeinterlaceMode.Off, Scaler = ScaleAlgorithm.Neighbor }),
        ("suzgec-kes", o => o.Filters = new VideoFilterOptions { Crop = new CropRect(640, 360, 20, 40), Pad = new PadBorders(20, 20, 0, 0) }),
        ("suzgec-film", o => { o.Codec = CodecPreference.MaxCompression; o.Filters = new VideoFilterOptions { Detelecine = true }; }),
        ("suzgec-renk", o => o.Filters = new VideoFilterOptions { ColorMatrix = ColorMatrixTarget.Bt601 }),
        ("altyazi-yak", o => o.Filters = new VideoFilterOptions { BurnSubtitle = 0, BurnFontSize = 28, BurnBox = true, BurnFont = "Arial", BurnColor = "FFCC00" }),
        ("altyazi-dosya", o => o.Filters = new VideoFilterOptions { BurnFile = "C:\\film\\alt'yazi, 1.srt" })
    };

    private static readonly (string Ad, ComplexityProfile Profil)[] Profiller =
    {
        ("kolay", new ComplexityProfile { ReferenceBppf = 0.018, Measured = true, SampledSeconds = 12, SampledFrames = 360, MeanLuma = 118 }),
        ("zor", new ComplexityProfile { ReferenceBppf = 0.21, Measured = true, DetailExponent = 0.8, MotionExponent = 0.6, MotionMeasured = true, SampledSeconds = 12, SampledFrames = 360, WindowBias = 1.12, BiasSource = WindowBiasSource.Packets, MeanLuma = 140 }),
        ("karanlik", new ComplexityProfile { ReferenceBppf = 0.045, Measured = true, SampledSeconds = 12, SampledFrames = 360, MeanLuma = 31.5, SampleContainerBiasRemoved = true }),
        ("capali", new ComplexityProfile { ReferenceBppf = 0.06, Measured = true, SampledSeconds = 12, SampledFrames = 360, MeanLuma = 110, WindowBias = 0.93, BiasSource = WindowBiasSource.Scan, QualityAnchor = new QualityAnchor { Bppf = 0.055, VmafNeg = 96.4, Points = 3, SpreadHalvings = 1.4, PerHalving = 4.2 } }),
        ("kalibre", new ComplexityProfile { ReferenceBppf = 0.02, Measured = true, SampledSeconds = 12, SampledFrames = 360, MeanLuma = 118 }
            .Calibrate(new CalibrationSignature { Codec = "libx264", Width = 1280, Height = 720, Fps = 30, Scale = 1.0 }, 18, 0.06, 30, 0.03, 30)),
        ("dusuk-capa", new ComplexityProfile { ReferenceBppf = 0.09, Measured = true, SampledSeconds = 6, SampledFrames = 180, LevelFactor = 1.15, HalvingStep = 5.1, QualityAnchor = new QualityAnchor { Bppf = 0.08, VmafNeg = 82, Points = 1 } })
    };

    private static int Genis(string yol)
    {
        using var y = Yazar(yol);
        var kaynaklar = Kaynaklar.Concat(EkKaynaklar).ToArray();
        var yetenekler = Yetenekler.Concat(EkYetenekler).ToDictionary(v => v.Ad);
        var secenekler = Secenekler.Concat(EkSecenekler).ToDictionary(s => s.Ad, s => s.Kur);
        foreach (var (ad, bilgi) in kaynaklar) Satir(y, new { tur = "kaynak", ad, bilgi });
        foreach (var v in yetenekler.Values) Satir(y, new { tur = "yetenek", v.Ad, v.Kodekler, v.Secenekler, v.Hdr10 });
        foreach (var (ad, kur) in secenekler)
        {
            var o = new PlanOptions();
            kur(o);
            Satir(y, new { tur = "secenek", ad, secenek = o });
        }
        foreach (var (ad, profil) in Profiller) Satir(y, new { tur = "profil", ad, profil });

        var adet = 0;
        void Yaz(string kaynak, string secenek, string yetenek, string? profil, double hedef)
        {
            var o = new PlanOptions();
            secenekler[secenek](o);
            o.TargetMb = hedef;
            var bilgi = kaynaklar.First(k => k.Ad == kaynak).Bilgi;
            var p = profil is null ? null : Profiller.First(x => x.Ad == profil).Profil;
            Satir(y, GenisDurum(kaynak, bilgi, secenek, o, yetenekler[yetenek], profil, p, hedef));
            adet++;
        }

        string[] secenekKaynaklari = { "1080p60-uzun", "51-ses", "anamorfik", "hdr10plus", "sessiz", "bol-butce" };
        foreach (var kaynak in secenekKaynaklari)
        foreach (var (secenek, _) in EkSecenekler)
        foreach (var hedef in new[] { 25.0, 180 })
        {
            Yaz(kaynak, secenek, "hepsi", null, hedef);
            if (secenek is "yol-donanim" or "yol-yazilim" or "vp9" or "kilit-iki-gecis") Yaz(kaynak, secenek, "yalniz-x264", null, hedef);
            if (secenek is "mf" or "mf-crf") Yaz(kaynak, secenek, "mf", null, hedef);
            if (secenek is "videotoolbox" or "yol-donanim") Yaz(kaynak, secenek, "mac", null, hedef);
            if (secenek is "webm" or "vp9") Yaz(kaynak, secenek, "vp9", null, hedef);
        }

        foreach (var (kaynak, _) in kaynaklar)
        foreach (var secenek in new[] { "varsayilan", "oto", "hizli", "kalite-tavani" })
        foreach (var (profil, _) in Profiller)
        foreach (var hedef in new[] { 12.0, 90, 400 })
            Yaz(kaynak, secenek, "hepsi", profil, hedef);

        foreach (var (kaynak, _) in kaynaklar)
        foreach (var hedef in new[] { 60.0, 600, 2000 })
            Yaz(kaynak, "tabanlar", "hepsi", null, hedef);

        foreach (var (kaynak, _) in kaynaklar)
        foreach (var profil in new[] { "karanlik", "zor" })
        foreach (var hedef in new[] { 25.0, 100 })
            Yaz(kaynak, "oto-preset", "yazilim", profil, hedef);

        foreach (var kaynak in new[] { "720p24", "bol-butce", "tek-sayili", "sessiz" })
        foreach (var secenek in new[] { "varsayilan", "kilit-svt", "tune-gecersiz", "oto" })
        foreach (var hedef in new[] { 1.0, 2, 3.5, 5 })
            Yaz(kaynak, secenek, "hepsi", "kolay", hedef);

        foreach (var kaynak in new[] { "bol-butce", "720p24", "1080p30" })
        foreach (var (secenek, profil) in new[] { ("vp9", "kolay"), ("vp9", "karanlik"), ("kilit-x264", "kalibre"), ("vp9", "kalibre") })
        foreach (var hedef in new[] { 1.5, 3, 5, 7, 9, 9.9 })
            Yaz(kaynak, secenek, "hepsi", profil, hedef);

        foreach (var (kaynak, _) in EkKaynaklar)
        foreach (var secenek in new[] { "varsayilan", "oto", "en-kucuk", "sdr", "kirpma", "kilit-svt" })
        foreach (var yetenek in new[] { "hepsi", "yazilim", "intel" })
        foreach (var hedef in new[] { 25.0, 200 })
            Yaz(kaynak, secenek, yetenek, null, hedef);

        foreach (var kaynak in new[] { "1080p30", "1080p60-uzun", "2160p60", "kucuk-dosya", "hdr10" })
        foreach (var secenek in new[] { "varsayilan", "oto", "kalite-tavani" })
        foreach (var profil in new[] { null, "capali", "zor" })
        foreach (var kalite in new[] { 40.0, 72.5, 88, 95, 99.9 })
        {
            var o = new PlanOptions();
            secenekler[secenek](o);
            var bilgi = kaynaklar.First(k => k.Ad == kaynak).Bilgi;
            var p = profil is null ? null : Profiller.First(x => x.Ad == profil).Profil;
            var r = PlanCalculator.TargetMbForQuality(bilgi, o, kalite, p, yetenekler["hepsi"]);
            Satir(y, new { tur = "kalite", kaynak, secenek, yetenek = "hepsi", profil, kaliteIstegi = kalite, sonuc = new { r.TargetMb, r.PredictedQuality, r.RequestedQuality, r.Bound, r.Evaluations, r.Plan.Plan.Codec, r.Plan.Plan.VideoBitrateK } });
            adet++;
        }
        return adet;
    }

    private static JsonSerializerOptions? notJson;

    private static JsonSerializerOptions NotJson => notJson ??= new JsonSerializerOptions(Json!) { DefaultIgnoreCondition = JsonIgnoreCondition.WhenWritingDefault };

    private static object Notlar(EncodePlan p) => p.ReasonCodes.Select(n =>
    {
        var d = JsonSerializer.SerializeToNode(n, NotJson)!.AsObject();
        d["code"] = n.Code.ToString();
        d["fallbackCause"] = n.FallbackCause.ToString();
        return d;
    }).ToArray();

    private static object GenisDurum(string kaynak, MediaInfo bilgi, string secenek, PlanOptions o, Yetenek yetenek, string? profilAdi, ComplexityProfile? profil, double hedef)
    {
        PlanResult r;
        try { r = PlanCalculator.BuildDetailed(bilgi, o, profil, yetenek); }
        catch (ArgumentException) { return new { tur = "durum", kaynak, secenek, yetenek = yetenek.Ad, profil = profilAdi, hedef, hata = true }; }
        var p = r.Plan;
        var uzanti = o.DeliveredContainer switch { OutputContainer.Mkv => "mkv", OutputContainer.WebM => "webm", OutputContainer.Mov => "mov", _ => "mp4" };
        var cikti = "cikti." + uzanti;
        var gecisler = p.ModeEnum == EncodeMode.PassThrough ? Array.Empty<IReadOnlyList<string>>()
            : p.ModeEnum == EncodeMode.TwoPass && !CodecModel.IsHardware(p.Codec) && FfmpegArguments.NeedsTwoPasses(p.Codec)
                ? new[] { FfmpegArguments.Build(bilgi, p, cikti, 1, "gecis", yetenek), FfmpegArguments.Build(bilgi, p, cikti, 2, "gecis", yetenek) }
                : new[] { FfmpegArguments.Build(bilgi, p, cikti, 0, null, yetenek) };
        var tekrar = p.ModeEnum == EncodeMode.PassThrough ? Array.Empty<object>() : new[] { 0.3, 0.8, 0.96, 1.07, 1.6 }.Select(kat =>
        {
            var c = PlanCalculator.Correct(p, hedef * kat, hedef, bilgi.DurationSeconds);
            return (object)new { gercek = hedef * kat, c.Mode, c.VideoBitrateK, c.BitrateBias, c.Crf, notlar = Notlar(c) };
        }).ToArray();
        return new
        {
            tur = "durum", kaynak, secenek, yetenek = yetenek.Ad, profil = profilAdi, hedef,
            plan = new
            {
                p.Codec, p.Mode, p.VideoBitrateK, p.Crf, p.AudioCodec, p.AudioBitrateK, p.AudioChannels, p.Width, p.Height, p.Fps,
                p.Preset, p.Tune, p.PixelFormat, p.ExtraArgs, p.PeakEqualsRate, p.TurboFirstPass, p.BitrateBias, p.NonVideoK, p.Hdr10PlusBridge
            },
            notlar = Notlar(p),
            oneri = r.Advice,
            olculmedi = r.HardwareNotMeasured,
            tahmin = new { r.Estimate.ExpectedMb, r.Estimate.LowMb, r.Estimate.HighMb, r.Estimate.Measured, r.Estimate.Enforced },
            kalite = r.PredictedQuality,
            gecisler,
            tekrar
        };
    }
}
