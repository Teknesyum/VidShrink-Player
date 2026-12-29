using System.Text;
using System.Text.Json;
using VidShrink.Core;

namespace VidShrink.CevapAnahtari;

internal static partial class Program
{
    private const int OnAyarBozukSayisi = 900;
    private const int OnAyarElFreniSayisi = 500;
    private const int OnAyarPlanSayisi = 700;
    private const int ZamanlamaSayisi = 600;

    private static object OnAyarDene(Func<object> kur, out bool yazilir)
    {
        yazilir = true;
        try { return kur(); }
        catch (PresetFileException e) { return new { hata = e.Error, ayrinti = e.Detail, anahtar = e.LocaleKey, ileti = e.Message }; }
        catch (Exception e) when (e is InvalidOperationException or NullReferenceException or ArgumentException) { yazilir = false; return e.GetType().Name; }
    }

    private static string Satirli(string s) => s.Replace("\r\n", "\n");

    private static object ProfilYaz(IReadOnlyList<PresetProfile> p) => new
    {
        yazi = Satirli(PresetLibrary.Serialize(p)),
        secenekler = p.Select(x => x.ToPlanOptions()).Select(o => new object?[]
        {
            o.TargetMb, o.Intent, o.Codec, o.FillPolicy, o.FixedResolution, o.LockedAudioKbps, o.LockedCodec, o.DropMetadata
        }).ToArray(),
        uzantilar = p.Select(x => PresetLibrary.DeliveredExtension(x.Container)).ToArray()
    };

    private static readonly (string Alan, string[] Degerler)[] KucultAlanlari =
    {
        ("id", new[] { "\"a\"", "\"  \"", "\"\"", "null", "5", "\"SIZE-8\"", "\"tur\\u0131\"", "\"b c\"" }),
        ("name", new[] { "\"Ad\"", "null", "\"İğne <b> & 'x' + `y` \\\"z\\\" \\\\ \\n\\t\\u0001\\u007f\"", "7", "\"😀\"" }),
        ("kind", new[] { "\"General\"", "\"platform\"", "\"User\"", "\"yok\"", "1", "null", "\"1\"", "\" Device \"", "\"\"" }),
        ("chip", new[] { "\"Chip8\"", "null", "true" }),
        ("targetMb", new[] { "8", "8.50", "0", "-1", "1e3", "1e20", "1e-7", "1e999", "null", "\"8\"", "0.1", "123456789012345678", "0.00001", "0.0001", "999999999999999.9", "1E15" }),
        ("sizeCapped", new[] { "true", "false", "null", "0", "\"true\"" }),
        ("intent", new[] { "\"Archive\"", "\"socialmedia\"", "\"x\"", "2" }),
        ("codec", new[] { "\"MaxCompression\"", "\"AUTO\"", "\"h264\"" }),
        ("fill", new[] { "\"QualityCeiling\"", "\"filltarget\"", "null" }),
        ("maxShortEdge", new[] { "720", "721", "1", "0", "-2", "2", "720.0", "7.2e2", "99999999999", "null", "\"720\"" }),
        ("audioKbps", new[] { "128", "0", "-5", "null", "96.5" }),
        ("container", new[] { "\"Mkv\"", "\"webm\"", "\"Mov\"", "null", "\"avi\"", "\"mp4\"" }),
        ("lockedCodec", new[] { "\"libx264\"", "\" LIBX265 \"", "\"yok\"", "\"\"", "null", "\"libvpx-vp9\"", "\"h264_nvenc\"", "\"h264_vaapi\"", "\"libsvtav1\"" }),
        ("dropMetadata", new[] { "true", "null", "1" }),
        ("source", new[] { "{}", "{\"status\":\"Official\",\"url\":\"https://ornek.org/a\"}", "{\"status\":\"Official\"}", "{\"status\":\"Official\",\"url\":\"ornek\"}", "{\"status\":\"Official\",\"url\":\"\"}", "{\"status\":\"Official\",\"url\":\"http://\"}", "{\"status\":\"Official\",\"url\":\"mailto:a@b.c\"}", "{\"STATUS\":\"yok\"}", "{\"url\":4}", "{\"checked\":\"2026-01-02\",\"fazla\":[1,{}]}", "[]", "\"x\"", "3" }),
        ("bilinmeyen", new[] { "1", "{\"a\":[1,2,{\"b\":null}]}", "\"x\"" })
    };

    private static readonly (string Alan, string[] Degerler)[] DonusturAlanlari =
    {
        ("id", new[] { "\"a\"", "\" \"", "null", "4" }),
        ("name", new[] { "\"Ad\"", "null", "{}" }),
        ("container", new[] { "\"mkv\"", "\"\"", "null", "\"mp3\"" }),
        ("videoCodec", new[] { "\"libx265\"", "\" \"", "3" }),
        ("qualityMode", new[] { "\"Bitrate\"", "\"crf\"", "\"vbr\"", "0" }),
        ("quality", new[] { "20", "0", "-1", "null", "2.5" }),
        ("resolution", new[] { "\"720\"", "\"custom\"", "\"source\"", "1" }),
        ("customResolution", new[] { "\"640x360\"", "null", "\"a\"" }),
        ("fps", new[] { "\"24\"", "\"custom\"", "false" }),
        ("customFps", new[] { "\"23.976\"", "null" }),
        ("audioCodec", new[] { "\"none\"", "\"libopus\"" }),
        ("audioBitrateK", new[] { "96", "0", "\"96\"" }),
        ("dropMetadata", new[] { "true", "\"x\"" })
    };

    private static readonly string[] Zarflar =
    {
        "", "   ", "null", "[]", "{}", "5", "\"x\"", "{", "[1,", "{\"presets\":[]}", "{\"presets\":{}}", "{\"presets\":null}",
        "{\"schema\":1,\"presets\":[]}", "{\"schema\":2,\"presets\":[]}", "{\"schema\":0,\"presets\":[]}", "{\"schema\":-3,\"presets\":[]}",
        "{\"schema\":\"1\",\"presets\":[]}", "{\"schema\":1.0,\"presets\":[]}", "{\"schema\":99999999999,\"presets\":[]}", "{\"schema\":null,\"presets\":[]}",
        "{\"schema\":1,\"kind\":\"vidshrink-presets\",\"presets\":[]}", "{\"schema\":1,\"kind\":\"vidshrink-convert-presets\",\"presets\":[]}",
        "{\"schema\":1,\"kind\":\"Vidshrink-Presets\",\"presets\":[]}", "{\"schema\":1,\"kind\":5,\"presets\":[]}", "{\"schema\":1,\"kind\":null,\"presets\":[]}",
        "{\"schema\":1,\"kind\":\"vidshrink-convert-presets\",\"presets\":[null]}", "{\"schema\":1,\"presets\":[null]}", "{\"schema\":1,\"presets\":[5]}", "{\"schema\":1,\"presets\":[[]]}",
        "{\"schema\":1,\"presets\":[\"a\"]}", "{\"schema\":1,\"presets\":[{}]}", "{\"schema\":1,\"schema\":1,\"presets\":[]}", "{\"Schema\":1,\"presets\":[]}", "{\"schema\":1,\"PRESETS\":[]}",
        "{\"PresetList\":1}", "{\"PresetName\":\"a\"}", "[{\"PresetName\":\"a\"}]", "[1,{\"PresetName\":\"a\"}]", "[[{\"PresetName\":\"a\"}]]", "{\"presetlist\":[]}",
        "// not\n{\"schema\":1,/* a\nb */\"presets\":[],}", "{\"schema\":1,\"presets\":[],,}", "{\n\"schema\":1,\n\"presets\":[\n{\"id\":\"a\",\n\"targetMb\":tru}]}", "{\"schema\":1,\"presets\":[]} x", "{\"schema\":1,\"presets\":[]}\n\n]",
        "{\n\"a\": 01}", "{\n\"a\": 1.}", "{\n\"a\": -}", "{\n\"a\": +1}", "{\n\"a\": .5}", "{\n\"a\": 1e}", "{\n\"a\": \"x\ny\"}", "{\n\"a\": \"\\q\"}", "{\n\"a\": \"\\u12g4\"}", "{\n\"a\": \"bitmez\n\n", "{\n\"a\" 1}", "{\n\"a\": nul}", "{\n\"a\": TRUE}", "{\n\"a\": 1 \"b\": 2}", "{\na: 1}", "[\n,]", "[1\n2]", "{,}", "/* bitmez", "/", "// yalniz", "{\"schema\":1,\"presets\":[],\"x\":[1,]}", "{'a':1}", "\n\n\n", "{\"a\":1}}", "{\n\"a\": [1}\n", "NaN",
        "{\"schema\":1,\"presets\":[{\"id\":\"a\",\"id\":\"b\"}]}", "{\"schema\":1,\"presets\":[{\"id\":\"a\",\"ID\":\"b\",\"targetMb\":3,\"TARGETMB\":4}]}"
    };

    private static string Derin(int n) => new string('[', n) + new string(']', n);

    private static string AlanliOnAyar(Random r, (string Alan, string[] Degerler)[] alanlar)
    {
        var s = new StringBuilder("{");
        var hata = r.Next(3) == 0;
        var ilk = true;
        foreach (var (alan, degerler) in alanlar.OrderBy(_ => r.Next()).ToArray())
        {
            if (alan != "id" && r.Next(3) == 0) continue;
            if (!ilk) s.Append(r.Next(4) == 0 ? ",\n " : ", ");
            ilk = false;
            var ad = r.Next(6) switch { 0 => alan.ToUpperInvariant(), 1 => char.ToUpperInvariant(alan[0]) + alan[1..], _ => alan };
            s.Append('"').Append(ad).Append("\": ").Append(hata ? Sec(r, degerler) : degerler[0]);
        }
        return s.Append(r.Next(5) == 0 ? ",}" : "}").ToString();
    }

    private static readonly string[] ElFreniAdlari =
    {
        "Discord 25 MB", "Email 10MB 720p", "12.5 MB x", "0 MB", "0 MB 8 MB", "1.2.3 MB", "9 MBit", "9 MB_", "9 MB-", "9 mb", "Çok İyi  Ayar!", "--", "", "K 1080p", "٣ MB", "5  \t MB", "10 MiB", "7.MB", "x99999999999999999999 MB", "8 MBé"
    };

    private static readonly (string Alan, string[] Degerler)[] ElFreniAlanlari =
    {
        ("VideoEncoder", new[] { "\"x264\"", "\"x265\"", "\"nvenc_av1\"", "\"VP9\"", "\"VP9_10bit\"", "\"theora\"", "null", "264", "[1]", "\"nvenc_HEVC\"", "\"mpeg4\"" }),
        ("PictureWidth", new[] { "1920", "0", "1281", "1.5", "-4" }),
        ("PictureHeight", new[] { "1080", "0", "721", "99999999999" }),
        ("FileFormat", new[] { "\"av_mp4\"", "\"av_webm\"", "\"WEBM\"", "\"mkv\"", "\"mov\"", "\"avi\"", "null", "{}" }),
        ("AudioList", new[] { "[{\"AudioBitrate\":160}]", "[]", "[{\"AudioBitrate\":0}]", "[{\"AudioBitrate\":1.5}]", "[5]", "null", "{}", "[{},{\"AudioBitrate\":96}]" }),
        ("VideoQualityType", new[] { "2", "1", "2.0" }),
        ("VideoAvgBitrate", new[] { "6000", "null" }),
        ("VideoQualitySlider", new[] { "22.0", "1E1" }),
        ("VideoMultiPass", new[] { "true", "false" }),
        ("VideoTurboMultiPass", new[] { "false" }),
        ("VideoPreset", new[] { "\"slow\"" }),
        ("VideoFramerate", new[] { "\"30\"" }),
        ("VideoFramerateMode", new[] { "\"pfr\"" }),
        ("Default", new[] { "false" }),
        ("Type", new[] { "1" }),
        ("FolderOpen", new[] { "false" }),
        ("SubtitleList", new[] { "[]" }),
        ("ChapterMarkers", new[] { "true" })
    };

    private static string ElFreni(Random r, int derinlik)
    {
        var alanlar = new List<string>();
        foreach (var (alan, degerler) in ElFreniAlanlari)
        {
            if (r.Next(2) == 0) continue;
            alanlar.Add($"\"{alan}\": {(r.Next(2) == 0 ? degerler[0] : Sec(r, degerler))}");
            if (r.Next(25) == 0) alanlar.Add($"\"{alan}\": {Sec(r, degerler)}");
        }
        if (r.Next(12) != 0) alanlar.Add($"\"PresetName\": {JsonSerializer.Serialize(Sec(r, ElFreniAdlari))}");
        if (derinlik > 0 && r.Next(2) == 0) alanlar.Add($"\"ChildrenArray\": [{string.Join(",", Enumerable.Range(0, r.Next(0, 3)).Select(_ => ElFreni(r, derinlik - 1)))}]");
        if (r.Next(4) == 0) alanlar.Add($"\"Folder\": {Sec(r, "true", "false")}");
        return "{" + string.Join(", ", alanlar.OrderBy(_ => r.Next())) + "}";
    }

    private static int OnAyar(string yol)
    {
        using var y = Yazar(yol);
        var r = new Random(431);
        var n = 0;
        void Yaz(object o) { Satir(y, o); n++; }

        void Kucult(string metin)
        {
            var sonuc = OnAyarDene(() => ProfilYaz(PresetLibrary.Parse(metin)), out var yazilir);
            if (yazilir) Yaz(new { tur = "kucult", metin, sonuc });
        }

        void Cevir(string metin)
        {
            var sonuc = OnAyarDene(() => Satirli(ConversionPresetLibrary.Serialize(ConversionPresetLibrary.Parse(metin))), out var yazilir);
            if (yazilir) Yaz(new { tur = "donustur", metin, sonuc });
        }

        void ElFreniYaz(string metin)
        {
            var sonuc = OnAyarDene(() => HandBrakePresetImport.Translate(metin).Select(t => new
            {
                ad = t.PresetName,
                yazi = Satirli(PresetLibrary.Serialize(new[] { t.Profile })),
                notlar = t.Notes.Select(k => new object?[] { k.Field, k.Outcome, k.Reason, k.Value, k.LocaleKey })
            }).ToArray(), out var yazilir);
            if (yazilir) Yaz(new { tur = "elfreni", metin, sonuc });
        }

        Yaz(new { tur = "gomulu", sonuc = ProfilYaz(PresetLibrary.BuiltIn.Profiles) });
        foreach (var z in Zarflar.Append(Derin(64)).Append(Derin(65)))
        {
            Kucult(z);
            Cevir(z);
            ElFreniYaz(z);
        }

        foreach (var (alan, degerler) in KucultAlanlari)
            foreach (var d in degerler)
                Kucult($"{{\"schema\":1,\"presets\":[{{\"id\":\"ilk\"}},{{{(alan == "id" ? "" : "\"id\":\"a\",")}\"{alan}\":{d}}}]}}");
        foreach (var (alan, degerler) in DonusturAlanlari)
            foreach (var d in degerler)
                Cevir($"{{\"schema\":1,\"kind\":\"{ConversionPresetLibrary.FileKind}\",\"presets\":[{{{(alan == "id" ? "" : "\"id\":\"a\",")}\"{alan}\":{d}}}]}}");

        for (var i = 0; i < OnAyarBozukSayisi; i++)
        {
            var cevir = i % 3 == 0;
            var alanlar = cevir ? DonusturAlanlari : KucultAlanlari;
            var metin = $"{{\"schema\": 1, \"kind\": \"{(cevir ? ConversionPresetLibrary.FileKind : PresetLibrary.FileKind)}\",\n\"presets\": [{string.Join(",\n", Enumerable.Range(0, r.Next(1, 3)).Select(_ => AlanliOnAyar(r, alanlar)))}]}}";
            if (r.Next(6) == 0) metin = metin.Remove(r.Next(metin.Length), 1);
            if (cevir) Cevir(metin); else Kucult(metin);
        }

        foreach (var ad in ElFreniAdlari) ElFreniYaz($"{{\"PresetName\": {JsonSerializer.Serialize(ad)}, \"VideoEncoder\": \"x264\"}}");
        for (var i = 0; i < OnAyarElFreniSayisi; i++)
        {
            var icerik = string.Join(",", Enumerable.Range(0, r.Next(1, 4)).Select(_ => ElFreni(r, 2)));
            ElFreniYaz(r.Next(3) switch { 0 => $"[{icerik}]", 1 => $"{{\"PresetList\": [{icerik}], \"VersionMajor\": 40}}", _ => ElFreni(r, 2) });
        }

        var varsayilan = new ConversionPlan();
        for (var i = 0; i < OnAyarPlanSayisi; i++)
        {
            var p = new ConversionPreset
            {
                Id = "a",
                Container = Sec(r, "mp4", "mkv", "webm", "mov", "gif", "mp3", "m4a", "wav", "flac", "opus", "ogg", "aiff", "ac3", "avi"),
                VideoCodec = Sec(r, "libx264", "libx265", "prores_ks:hq", "PRORES_KS:4444", "dnxhd:dnxhr_sq", "copy", "prores_ks:yok"),
                QualityMode = Sec(r, ConversionQualityMode.Crf, ConversionQualityMode.Bitrate),
                Quality = Sec(r, 23, 18, 4000, 0, -2),
                Resolution = Sec(r, "source", "custom", "720", "1080", " 480 ", "+360", "-1", "x", "99999999999", "", "7 20"),
                CustomResolution = Sec(r, null, "640x360", "640X360", " 640 x 360 ", "640", "640x360x2", "ax360", "x", "-2x480"),
                Fps = Sec(r, "source", "custom", "24", "23.976", " 30 ", "1e2", "abc", "", ".5", "5.", "-24", "1,000", "."),
                CustomFps = Sec(r, null, "59.94", "x", "+12.5", "1e1"),
                AudioCodec = Sec(r, "aac", "none", "copy", "libopus", "None"),
                AudioBitrateK = Sec(r, 128, 96, 0, -1),
                DropMetadata = r.Next(2) == 0
            };
            var hdr = Sec(r, Enum.GetValues<HdrPolicy>());
            Yaz(new { tur = "plan", onayar = p, hdr, plan = Farki(p.ToPlan(hdr), varsayilan) });
        }

        var metinler = new[] { "8:30", "08.30", "23:59", "24:00", "0:00", "00:00", "12:5", "12:60", "12:05", ":30", "9999:59", "10000:00", "90", "0", "0:01", " 15 ", "-5", "+5", "", "  ", "1:2:30", "a:30", "1.5", "2147483647", "2147483648", "١٢:30", "0008:30", "8 :30", "12:30\n", "99:99" };
        for (var i = 0; i < ZamanlamaSayisi; i++)
        {
            var metin = Sec(r, metinler);
            var kip = Sec(r, QueueStartMode.At, QueueStartMode.After);
            var gun = r.Next(5) == 0 ? new TimeSpan(Sec(r, 8, 12, 0, 23), Sec(r, 30, 5, 0, 59), 0) : new TimeSpan(r.NextInt64(0, TimeSpan.TicksPerDay));
            var simdi = new DateTimeOffset(2026, 3, 29, 0, 0, 0, TimeSpan.FromHours(3)) + gun;
            Yaz(new { tur = "zaman", kip, metin, gun = gun.Ticks, bekle = (QueueSchedule.Resolve(kip, metin, simdi) - simdi)?.Ticks });
        }

        for (var i = 0; i < 300; i++)
        {
            int bekleyen = r.Next(-1, 7), kosan = r.Next(0, 5), sinir = r.Next(-1, 6), biten = r.Next(0, 3), islemci = r.Next(0, 20), istek = r.Next(-1, 7);
            var dur = r.Next(3) == 0;
            Yaz(new { tur = "yuva", bekleyen, kosan, sinir, biten, islemci, istek, dur, baslar = ParallelJobs.StartCount(bekleyen, kosan, sinir, dur), bosaldi = ParallelJobs.Drained(bekleyen, kosan, dur, biten), azami = ParallelJobs.Max(islemci), kisik = ParallelJobs.Clamp(istek, islemci) });
        }

        var dosya = Path.Combine(Path.GetDirectoryName(Path.GetFullPath(yol))!, "defter-gecici.json");
        string[] satirlar =
        {
            "{\"path\":\"C:\\\\a.mp4\",\"targetMb\":25,\"ceiling\":false}", "{\"path\":\"b\",\"targetMb\":0,\"ceiling\":true}", "{\"path\":\"b\",\"targetMb\":0,\"ceiling\":false}", "{\"path\":\" \",\"targetMb\":5}", "{\"path\":5,\"targetMb\":5}", "{\"targetMb\":5}",
            "{\"path\":\"İş <1>.mkv\",\"targetMb\":-4,\"ceiling\":true}", "{\"path\":\"c\",\"targetMb\":\"5\"}", "{\"path\":\"c\",\"targetMb\":1e999}", "{\"path\":\"c\",\"targetMb\":0.1}", "5", "null", "{\"path\":\"d\",\"targetMb\":7,\"ceiling\":\"true\"}", "{\"Path\":\"d\",\"targetMb\":7}", "{\"path\":\"d\",\"targetMb\":1e16}"
        };
        var defterler = satirlar.Select(s => $"{{\"version\":1,\"jobs\":[{s}]}}")
            .Concat(new[] { "", "{", "[]", "{}", "{\"jobs\":{}}", "{\"jobs\":[]}", $"{{\"jobs\":[{string.Join(",", satirlar)}]}}", $"{{\"version\":9,\"jobs\":[{satirlar[0]},]}}", $"/**/{{\"jobs\":[{satirlar[0]}]}}", $"{{\"jobs\":[{satirlar[0]}]}} x" });
        foreach (var metin in defterler)
        {
            File.WriteAllText(dosya, metin);
            Yaz(new { tur = "defter", metin, yazi = Satirli(QueueJournal.Serialize(QueueJournal.Read(dosya))) });
        }
        File.Delete(dosya);

        foreach (var x in new[] { 0, -0.0, 1, 25, 0.1, 1e15, 1e14, 1e16, 12345678901234568, 99999999999999984, 1e17, 123456789012345680, 999999999999999.9, 1e-4, 1e-5, 1.5e-7, -2.25, 1e20, 1e100, 5e-324, double.MaxValue, double.NaN, double.PositiveInfinity, double.NegativeInfinity })
            Yaz(new { tur = "genel", x = BitConverter.DoubleToInt64Bits(x).ToString(), genel = x.ToString(System.Globalization.CultureInfo.InvariantCulture), kalip = double.IsFinite(x) ? null : x.ToString("0.##", System.Globalization.CultureInfo.InvariantCulture) });
        return n;
    }
}
