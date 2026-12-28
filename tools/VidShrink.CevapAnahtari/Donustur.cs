using System.Text.Json;
using System.Text.Json.Nodes;
using System.Text.Json.Serialization;
using VidShrink.Core;

namespace VidShrink.CevapAnahtari;

internal static partial class Program
{
    private const int DonusturSayisi = 7000;
    private const int MetinSayisi = 400;

    private sealed class Tik : JsonConverter<TimeSpan>
    {
        public override TimeSpan Read(ref Utf8JsonReader r, Type t, JsonSerializerOptions o) => new(r.GetInt64());
        public override void Write(Utf8JsonWriter y, TimeSpan v, JsonSerializerOptions o) => y.WriteNumberValue(v.Ticks);
    }

    private static JsonSerializerOptions? tikJson;

    private static JsonSerializerOptions TikJson => tikJson ??= new JsonSerializerOptions(Json) { Converters = { new Tik() } };

    private static readonly string[] Kaplar =
    {
        "mp4", "mkv", "mov", "webm", "avi", "mxf", "mp3", "m4a", "wav", "flac", "opus", "ogg", "aiff", "ac3", "gif", "webp", "avif", "apng", "png", "jpg"
    };

    private static SourceStream Akis(int sira, StreamKind tur, string kodek, string? dil = null, bool varsayilan = false, bool zorunlu = false, int kanal = 0, bool kapak = false, string? ad = null, int hiz = 0)
        => new(sira, tur, kodek, dil, varsayilan, zorunlu, kanal, 0, 0, kapak, ad, hiz);

    private static MediaInfo SesKaynagi(string yol, string kodek, bool kapak) => new()
    {
        FilePath = yol, FileSizeBytes = 6_000_000, DurationSeconds = 187.4, Width = 0, Height = 0, Fps = 0, VideoCodec = "",
        TotalBitrateBps = 256_000, AudioCodec = kodek, AudioBitrateBps = 256_000, AudioChannels = 2, IsAudioOnly = true,
        Streams = kapak
            ? new[] { Akis(0, StreamKind.Audio, kodek, "tur", true, kanal: 2, hiz: 44100), Akis(1, StreamKind.Video, "mjpeg", kapak: true) }
            : new[] { Akis(0, StreamKind.Audio, kodek, kanal: 2, hiz: 48000) }
    };

    private static (string Ad, MediaInfo Bilgi)[] DonusturKaynaklari()
    {
        var taban = Kaynak(1920, 1080, 29.97, 180);
        MediaInfo Ile(MediaInfo m, params SourceStream[] s) => m with { Streams = s };
        var video = Akis(0, StreamKind.Video, "h264");
        return Kaynaklar.Concat(EkKaynaklar).Concat(new[]
        {
            ("mp3-kapakli", SesKaynagi("C:/muzik/şarkı.mp3", "mp3", true)),
            ("flac-kapaksiz", SesKaynagi("C:/muzik/parca.flac", "flac", false)),
            ("alac", SesKaynagi("C:/muzik/parca.m4a", "alac", false)),
            ("cok-iz", Ile(taban, video, Akis(1, StreamKind.Audio, "aac", "tur", kanal: 2, hiz: 44100), Akis(2, StreamKind.Audio, "ac3", "eng", true, kanal: 6, hiz: 48000), Akis(3, StreamKind.Audio, "opus", kanal: 8, hiz: 48000), Akis(4, StreamKind.Subtitle, "subrip", "tur", true, ad: "Türkçe"), Akis(5, StreamKind.Subtitle, "ass", "eng", false, true), Akis(6, StreamKind.Subtitle, "hdmv_pgs_subtitle", "deu"))),
            ("tek-altyazi", Ile(taban, video, Akis(1, StreamKind.Audio, "aac", "eng", true, kanal: 2, hiz: 48000), Akis(2, StreamKind.Subtitle, "mov_text", "tur", ad: "Alt"))),
            ("kapak-once", Ile(taban, Akis(0, StreamKind.Video, "png", kapak: true), Akis(1, StreamKind.Video, "h264"), Akis(2, StreamKind.Audio, "vorbis", kanal: 2, hiz: 96000))),
            ("bolumlu", taban with { StartSeconds = 0.08, Chapters = new[] { new ChapterMark(1, 0, 30.5, "Giriş; bir"), new ChapterMark(2, 30.5, 31, null), new ChapterMark(3, 31, 120, "a=b#c\\d"), new ChapterMark(4, 120, 180, " Son ") } }),
            ("bolumlu-duz", taban with { Chapters = new[] { new ChapterMark(1, 0, 90, "Bir"), new ChapterMark(2, 90, 180, "İki") } }),
            ("vp9-webm", taban with { VideoCodec = "vp9", AudioCodec = "opus", FilePath = "C:/film/web.webm" }),
            ("prores", taban with { VideoCodec = "PRORES", AudioCodec = "pcm_s16le" }),
            ("dnxhd", taban with { VideoCodec = "dnxhd", AudioCodec = "pcm_s24le" }),
            ("gif", Kaynak(480, 270, 12.5, 6) with { VideoCodec = "gif", AudioCodec = null, FilePath = "C:/film/kisa.gif", Streams = Array.Empty<SourceStream>() }),
            ("dizi", Kaynak(1280, 720, 25, 4) with { FilePath = "kareler/%d_01.png", VideoCodec = "png", AudioCodec = null, Streams = Array.Empty<SourceStream>(), Sequence = new ImageSequence { Folder = "kareler/", Prefix = "%k_", Suffix = ".png", Digits = 2, Padded = true, StartNumber = 1, Count = 100, Files = Array.Empty<string>() } }),
            ("akissiz", taban with { Streams = Array.Empty<SourceStream>() })
        }).ToArray();
    }

    private static readonly string[] Kodekler =
    {
        "libx264", "libx265", "libvpx-vp9", "libsvtav1", "h264_nvenc", "hevc_nvenc", "av1_nvenc", "h264_qsv", "hevc_qsv", "av1_qsv", "h264_amf", "hevc_amf", "av1_amf", "prores_ks", "dnxhd", "ffv1", "cfhd", "copy"
    };

    private static TimeSpan An(Random r) => r.Next(6) switch
    {
        0 => TimeSpan.FromSeconds(Sec(r, -1.0, 0.0, 0.5, 179.0, 179.5, 180.0, 400.0)),
        1 => TimeSpan.FromSeconds(r.Next(0, 180)),
        _ => TimeSpan.FromSeconds(r.NextDouble() * 180)
    };

    private static ConversionPlan Uydur(Random r, MediaInfo bilgi)
    {
        var kap = r.Next(3) == 0 ? Sec(r, "mp4", "mkv", "mov", "webm") : Sec(r, Kaplar);
        if (bilgi.IsAudioOnly && r.Next(2) == 0) kap = Sec(r, "mp4", "mkv", "mov", "webm", "mp3", "m4a", "flac");
        var kodek = r.Next(8) == 0 ? Sec(r, Kodekler) : kap switch
        {
            "webm" => Sec(r, "libvpx-vp9", "libsvtav1", "copy"),
            "avi" => Sec(r, "libx264", "ffv1", "cfhd", "copy"),
            "mxf" => Sec(r, "dnxhd", "dnxhd", "copy"),
            "mov" => Sec(r, "libx264", "libx265", "prores_ks", "dnxhd", "ffv1", "cfhd", "h264_nvenc", "hevc_qsv", "copy"),
            _ => Sec(r, Kodekler.Where(k => k is not ("prores_ks" or "dnxhd")).ToArray())
        };
        var ses = r.Next(8) == 0 ? Sec(r, null, "aac", "libopus", "flac", "eac3", "pcm_s16le", "libmp3lame") : r.Next(4) == 0 ? "copy" : ConversionPresetPlan.AudioCodecForAudioContainer(kap);
        if (kap is "webm") ses = r.Next(6) == 0 ? "aac" : Sec(r, "libopus", "copy", null);
        if (kap is "mxf" or "avi") ses = Sec(r, "pcm_s16le", "pcm_s16le", "libmp3lame", "copy", null);
        var profiller = IntermediateCodecs.All.Where(p => p.Encoder == kodek).Select(p => p.Profile).ToArray();
        var p = new ConversionPlan
        {
            Container = kap, VideoCodec = kodek, AudioCodec = ses,
            VideoProfile = profiller.Length > 0 && r.Next(12) > 0 ? Sec(r, profiller) : r.Next(20) == 0 ? "yok" : null
        };
        for (var i = r.Next(7); i > 0; i--) p = Degistir(r, p, bilgi);
        return p;
    }

    private static ConversionPlan Degistir(Random r, ConversionPlan p, MediaInfo bilgi)
    {
        var s = p.Filters;
        return r.Next(44) switch
        {
            0 => p with { Crf = r.Next(0, 64) },
            1 or 2 => p with { QualityMode = ConversionQualityMode.Bitrate, VideoBitrateK = r.Next(200, 20000), TwoPass = r.Next(3) > 0 },
            3 => p with { Height = Sec(r, 720, 480, 1080, 361, 0, 1440) },
            4 => p with { Width = Sec(r, 1280, 640, 1079, -2), Height = Sec(r, 720, 480, 360) },
            5 => p with { Width = 1280, Height = Sec(r, 720, 1280), Letterbox = true },
            6 => p with { Fps = Sec(r, 24.0, 23.976, 29.97, 60.0, 0.0, 12.3456, 30000 / 1001.0), Interpolate = r.Next(3) == 0 },
            7 => p with { AudioBitrateK = r.Next(8, 640) },
            8 => p with { AudioLoudnorm = true },
            9 => p with { AudioChannels = Sec(r, 1, 2, 6, 0) },
            10 => p with { AudioSampleRate = Sec(r, 44100, 48000, 22050, 96000, 8000) },
            11 => p with { Start = An(r) },
            12 => p with { End = An(r) },
            13 => p with { Start = TimeSpan.FromSeconds(r.NextDouble() * 60), End = TimeSpan.FromSeconds(60 + r.NextDouble() * 150) },
            14 => p with { HdrPolicy = Sec(r, Enum.GetValues<HdrPolicy>()) },
            15 => p with { EncoderPreset = Sec(r, "slow", "medium", "FAST", "6", "p5", "veryslow", "olmayan") },
            16 => p with { Tune = Sec(r, "film", "grain", "Animation", "olmayan") },
            17 => p with { CodecProfile = Sec(r, "main", "High", "baseline", "main10"), Level = Sec(r, null, "4.1", "5.2", "9") },
            18 => p with { ColorRange = Sec(r, Enum.GetValues<ColorRangeTarget>()) },
            19 or 20 => p with { DropMetadata = true },
            21 => p with { Title = Sec(r, " Başlık ", "a=b", ""), Artist = Sec(r, null, "Biri"), Year = Sec(r, null, "2026"), Comment = Sec(r, null, "  ", "not") },
            22 => p with { CoverPath = Sec(r, "C:/kapak.png", "C:/kapak.JPG", "C:/kapak.jpeg", "C:/kapak.gif", " ", "C:/nokta.li/kapak") },
            23 => p with { Repair = true },
            24 => p with { SubtitleTracks = Enumerable.Range(0, 4).Where(_ => r.Next(2) == 0).ToArray() },
            25 or 26 => p with { AudioTracks = Enumerable.Range(0, 4).Where(_ => r.Next(2) == 0).ToArray() },
            27 or 28 => p with { ExternalAudio = new ExternalAudio("C:/ses/dis" + Sec(r, ".mp3", ".AAC", ".flac", ".wav", ".mka", ".m4a", ".ogg", ".opus", ".ac3", ".wma", ""), Sec(r, null, "tur"), r.Next(2) == 0), EndAtShortest = r.Next(2) == 0 },
            29 => p with { ExternalSubtitles = Enumerable.Range(0, r.Next(1, 3)).Select(i => new ExternalSubtitle($"C:/alt{i}.srt", Sec(r, "subrip", "ass", "webvtt"), Sec(r, null, "eng"), 4000)).ToArray() },
            30 or 31 => p with { BurnSubtitle = r.Next(4), BurnFont = Sec(r, null, "Arial", "Bozuk'Ad"), BurnFontSize = Sec(r, (int?)null, 28, 500), BurnColor = Sec(r, null, "FFCC00", "zz"), BurnBox = r.Next(2) == 0 },
            32 => p with { Filters = s with { Deinterlace = Sec(r, Enum.GetValues<DeinterlaceMode>()), Detelecine = r.Next(3) == 0 } },
            33 => p with { Filters = s with { Denoise = Sec(r, Enum.GetValues<DenoiseFilter>()), Sharpen = Sec(r, Enum.GetValues<SharpenMode>()), Deblock = r.Next(2) == 0, Deband = r.Next(2) == 0 } },
            34 => p with { Filters = s with { Transpose = Sec(r, Enum.GetValues<TransposeMode>()), Scaler = Sec(r, Enum.GetValues<ScaleAlgorithm>()) } },
            35 => p with { Filters = s with { Crop = Sec(r, new CropRect(640, 360, 20, 40), new CropRect(5000, 100, 0, 0)), Pad = r.Next(2) == 0 ? new PadBorders(20, 20, 0, 0) : null } },
            36 => p with { Filters = s with { ColorMatrix = Sec(r, Enum.GetValues<ColorMatrixTarget>()), Grayscale = r.Next(3) == 0 } },
            37 => p with { FrameRate = Sec(r, Enum.GetValues<FrameRateMode>()) },
            38 => p with { SingleFrame = true },
            39 => p with { Chapters = Enumerable.Range(0, r.Next(6)).Select(i => new ChapterEntry(r.Next(5) == 0 ? TimeSpan.FromSeconds(30) : An(r), Sec(r, " Bölüm ", "a;b", "x\r\ny", "") + i)).ToArray() },
            40 => p with { GifColors = Sec(r, 2, 64, 256, 1, 300), GifLoop = Sec(r, (int?)null, 0, -1, 3, -2), GifDither = Sec(r, null, "bayer", "none", "yok"), TargetBytes = Sec(r, (long?)null, 0L, 2_000_000L) },
            41 => p with { ExtraArgs = Sec(r, new[] { "-ar", "44100" }, new[] { "-threads", "2" }, new[] { "-y" }, new[] { "deger" }, new[] { "-an", "-vf", "-3" }, new[] { "--i" }) },
            42 => p with { AudioVisual = Sec(r, Enum.GetValues<AudioVisual>()) },
            _ => bilgi.IsAudioOnly ? p with { AudioVisual = Sec(r, AudioVisual.Cover, AudioVisual.Waveform) } : p with { AudioCodec = "copy" }
        };
    }

    private static JsonObject Farki(object deger, object taban)
    {
        var gelen = JsonSerializer.SerializeToNode(deger, TikJson)!.AsObject();
        var eski = JsonSerializer.SerializeToNode(taban, TikJson)!.AsObject();
        foreach (var ad in eski.Where(e => JsonNode.DeepEquals(e.Value, gelen[e.Key])).Select(e => e.Key).ToArray()) gelen.Remove(ad);
        return gelen;
    }

    private static object Dene(Func<IReadOnlyList<string>> kur)
    {
        try { return kur(); }
        catch (Exception e) when (e is ArgumentException or InvalidOperationException) { return e.Message.Replace(" (Parameter 'plan')", "").Replace("\r\n", "\n"); }
    }

    private static int Donustur(string yol)
    {
        using var y = Yazar(yol);
        var r = new Random(97);
        var n = 0;
        void Yaz(object o) { y.WriteLine(JsonSerializer.Serialize(o, TikJson)); n++; }

        var kaynaklar = DonusturKaynaklari();
        var yetenekler = Yetenekler.Concat(EkYetenekler).ToArray();
        foreach (var (ad, bilgi) in kaynaklar) Yaz(new { tur = "kaynak", ad, bilgi });
        foreach (var t in yetenekler) Yaz(new { tur = "yetenek", t.Ad, yetenek = t });

        var varsayilan = new ConversionPlan();
        void PlanYaz(string ad, MediaInfo bilgi, ConversionPlan p, Yetenek t)
        {
            var cikti = ConversionChapters.Carries(p.Container) ? "C:/cikti/son." + p.Container : "son." + p.Container;
            var iki = ConversionArguments.UsesTwoPass(bilgi, p);
            var hatalar = ConversionArguments.Validate(bilgi, p);
            var komutlar = new List<object> { Dene(() => ConversionArguments.Build(bilgi, p, cikti, null, t)) };
            if (hatalar.Count == 0 && p.Gif) komutlar.Add(Dene(() => ConversionArguments.Build(bilgi, p, cikti, "palet.png", t)));
            if (hatalar.Count == 0 && iki)
                foreach (var gecis in new[] { 1, 2 }) komutlar.Add(Dene(() => ConversionArguments.Build(bilgi, p, cikti, null, t, gecis, "gecis")));
            Yaz(new
            {
                tur = "plan", kaynak = ad, yetenek = t.Ad, plan = Farki(p, varsayilan), cikti, hatalar, komutlar, iki,
                notlar = ConversionArguments.Notes(p, bilgi), bolumler = ConversionChapters.Metadata(bilgi, p),
                sesten = ConversionArguments.MakesVideoFromAudio(bilgi, p), sigar = ConversionArguments.ContainerFitsSource(p.Container, bilgi, p.AudioVisual),
                sesSaniye = ConversionArguments.AudioVideoSeconds(bilgi, p), acilir = ConversionArguments.ContainerAvailable(p.Container, t)
            });
        }

        for (var i = 0; i < DonusturSayisi; i++)
        {
            var (ad, bilgi) = Sec(r, kaynaklar);
            var p = Uydur(r, bilgi);
            var t = Sec(r, yetenekler);
            PlanYaz(ad, bilgi, p, t);
        }

        var parcalar = new[] { "-vf", "-b:v", "2M", "\"a b\"", "'c \"d'", "\"e\\\"f\"", "-3", "-.5", "-1e3", "-inf", "-nan", "-Infinity", "--y", "---i", "-", "-f", "-x264-params", "\"acik", "\t", "x'y z'w", "\"\"", "\\", "-0x5", "-1,5", "- 5" };
        for (var i = 0; i < MetinSayisi; i++)
        {
            var metin = string.Join(Sec(r, " ", "  "), Enumerable.Range(0, r.Next(6)).Select(_ => Sec(r, parcalar)));
            var c = CustomArguments.Parse(metin);
            Yaz(new { tur = "metin", metin, c.Arguments, c.Problem, c.Offender });
        }
        for (var i = 0; i < MetinSayisi; i++)
        {
            var (ad, bilgi) = Sec(r, kaynaklar.Where(k => !k.Bilgi.IsAudioOnly).ToArray());
            var p = new ConversionPlan { Container = "gif", Fps = Sec(r, (double?)null, 10.0, 23.976, 60.0, r.NextDouble() * 60), Width = r.Next(3) == 0 ? r.Next(20, 1900) : null, Height = r.Next(3) == 0 ? null : r.Next(20, 1100), GifColors = Sec(r, (int?)null, 32, 200) };
            var basamaklar = GifPalette.Ladder(bilgi, p);
            var su = r.Next(basamaklar.Count);
            long olculen = r.Next(1, 90_000_000), hedef = r.Next(1, 30_000_000);
            var mb = Math.Round(r.NextDouble() * 20 - 1, 3);
            Yaz(new { tur = "gif", kaynak = ad, plan = Farki(p, varsayilan), basamaklar = basamaklar.Select(b => new[] { b.Fps, b.Width, b.Height, b.Colors }), su, olculen, hedef, sonraki = GifPalette.NextStep(basamaklar, su, olculen, hedef), mb, tavan = GifPalette.TargetFor(bilgi, "gif", mb) });
        }
        foreach (var k in Kodekler.Append("LIBX264").Append("bilinmeyen"))
            Yaz(new { tur = "secenek", kodek = k, hazir = ConversionArguments.PresetOptions(k), ayar = ConversionArguments.TuneOptions(k), profil = ConversionArguments.ProfileOptions(k), duzey = ConversionArguments.LevelOptions(k), iki = ConversionArguments.TwoPassAvailable(k) });
        foreach (var a in IntermediateCodecs.All)
            Yaz(new { tur = "ara", a.Encoder, a.Profile, a.PixelFormat, a.Id });
        foreach (var ad in new[] { "tek-altyazi", "vp9-webm", "bolumlu" })
            foreach (var kap in new[] { "mp4", "mkv", "mov", "webm" })
                foreach (var kodek in new[] { kap == "webm" ? "libvpx-vp9" : "libx264", "copy" })
                    PlanYaz(ad, kaynaklar.First(k => k.Ad == ad).Bilgi, varsayilan with { Container = kap, VideoCodec = kodek, AudioCodec = kap == "webm" ? "libopus" : "aac", CoverPath = "C:/kapak.png" }, yetenekler[0]);
        foreach (var metin in new[] { "-i a", "-y", "-n", "-f mp4", "-progress x", "-an -", "-an --", "-I a", "-progres x" })
        {
            var c = CustomArguments.Parse(metin);
            Yaz(new { tur = "metin", metin, c.Arguments, c.Problem, c.Offender });
        }
        foreach (var mb in new[] { -1.0, 0.0, 0.0004, 0.5, 1.0, 1.0000019 })
        {
            var gif = kaynaklar.First(k => k.Ad == "gif").Bilgi;
            var basamaklar = GifPalette.Ladder(gif, varsayilan with { Container = "gif" });
            Yaz(new { tur = "gif", kaynak = "gif", plan = Farki(varsayilan with { Container = "gif" }, varsayilan), basamaklar = basamaklar.Select(b => new[] { b.Fps, b.Width, b.Height, b.Colors }), su = 0, olculen = 9L, hedef = 5L, sonraki = GifPalette.NextStep(basamaklar, 0, 9, 5), mb, tavan = GifPalette.TargetFor(gif, "gif", mb) });
        }
        return n;
    }
}
