using System.Globalization;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using VidShrink.Core;
using VidShrink.Ffmpeg;

namespace VidShrink.CevapAnahtari;

internal static partial class Program
{
    private const int YoklamaSayisi = 400;
    private const int ProgramSayisi = 80;
    private const int KirpmaSayisi = 600;
    private const int Hdr10ArtiSayisi = 200;

    private static bool SahteYoklayici(string[] args, out int kod)
    {
        kod = 0;
        var ad = Path.GetFileNameWithoutExtension(Environment.ProcessPath) ?? "";
        if (!ad.Equals("ffprobe", StringComparison.OrdinalIgnoreCase)) return false;
        var girdi = JsonNode.Parse(File.ReadAllText(args[^1]))!;
        var alan = args.Contains("-show_format") ? "ana"
            : args.Contains("-show_frames") ? "kare"
            : args.Contains("-read_intervals") ? "kapak" : "altyazi";
        if (girdi[alan]?.GetValue<string>() is not { } cevap)
        {
            Console.Error.WriteLine("  sahte hata  ");
            kod = 3;
            return true;
        }
        using var cikis = Console.OpenStandardOutput();
        cikis.Write(new UTF8Encoding(false).GetBytes(cevap));
        return true;
    }

    private static T Sec<T>(Random r, params T[] secenekler) => secenekler[r.Next(secenekler.Length)];

    private static void Belki(Random r, JsonObject o, string ad, double olasilik, params JsonNode?[] secenekler)
    {
        if (r.NextDouble() < olasilik) o[ad] = Sec(r, secenekler)?.DeepClone();
    }

    private static JsonObject Akis(Random r, int sira)
    {
        var tur = sira == 0 && r.Next(12) > 0 ? "video" : Sec(r, "video", "audio", "audio", "audio", "subtitle", "subtitle", "attachment", "data", "garip");
        var s = new JsonObject();
        if (r.Next(25) > 0) s["index"] = sira;
        Belki(r, s, "codec_name", 0.93, tur switch
        {
            "video" => new JsonNode?[] { "h264", "hevc", "mjpeg", "png" },
            "audio" => new JsonNode?[] { "aac", "ac3", "opus" },
            _ => new JsonNode?[] { "subrip", "ass", "hdmv_pgs_subtitle" }
        });
        if (r.Next(40) > 0) s["codec_type"] = tur;
        var d = new JsonObject
        {
            ["default"] = r.Next(2), ["forced"] = r.Next(5) == 0 ? 1 : 0,
            ["attached_pic"] = tur == "video" && sira > 0 && r.Next(3) > 0 ? 1 : 0
        };
        if (r.Next(12) > 0) s["disposition"] = d;
        Belki(r, s, "bit_rate", 0.5, "128000", "4500123", "0", "N/A", 96000, " 777 ");
        var etiket = new JsonObject();
        Belki(r, etiket, "BPS", 0.25, "640000", "abc", 12);
        Belki(r, etiket, "BPS-eng", 0.25, "320000", "0");
        Belki(r, etiket, "BPSX", 0.1, "999");
        Belki(r, etiket, "number_of_bytes", 0.2, "1234567", "x");
        Belki(r, etiket, "NUMBER_OF_BYTES-tur", 0.2, "7654321");
        Belki(r, etiket, "language", 0.6, "tur", "eng", "und", 5);
        Belki(r, etiket, "title", 0.4, "Yorum", "Şarkı ığ", "");
        Belki(r, etiket, "rotate", tur == "video" ? 0.2 : 0, "90", "-90", "180", "270", "45", "x");
        if (etiket.Count > 0 || r.Next(2) == 0) s["tags"] = etiket;
        if (tur == "audio")
        {
            Belki(r, s, "channels", 0.9, 1, 2, 6, 8, "2");
            Belki(r, s, "sample_rate", 0.9, "48000", "44100", 96000, "x");
        }
        if (tur == "attachment") Belki(r, s, "extradata_size", 0.7, 5000, 0, "42");
        if (tur != "video") return s;
        Belki(r, s, "width", 0.97, 1920, 3840, 853, "640");
        Belki(r, s, "height", 0.97, 1080, 2160, 479);
        Belki(r, s, "avg_frame_rate", 0.95, "30000/1001", "25/1", "0/0", "60", "1/0", "2000/1", "1/20", "a/b", "1/2/3", "24000/1001");
        Belki(r, s, "r_frame_rate", 0.95, "30/1", "90000/1", "50/1", "0/0");
        Belki(r, s, "pix_fmt", 0.95, "yuv420p", "yuv420p10le", "yuv422p12le", "p010be", "yuv444p12be", "p010le");
        Belki(r, s, "bits_per_raw_sample", 0.4, "8", "10", "12", "N/A");
        Belki(r, s, "color_primaries", 0.6, "bt709", "bt2020");
        Belki(r, s, "color_transfer", 0.6, "bt709", "smpte2084", "arib-std-b67", "bt2020-10");
        Belki(r, s, "color_space", 0.6, "bt709", "bt2020nc");
        Belki(r, s, "color_range", 0.6, "tv", "pc");
        Belki(r, s, "field_order", 0.7, "progressive", "tt", "bb", "tb", "unknown", "");
        Belki(r, s, "profile", 0.8, "High", "Main 10");
        Belki(r, s, "codec_tag_string", 0.9, "avc1", "hvc1", "[0][0][0][0]");
        Belki(r, s, "time_base", 0.9, "1/90000", "1/1000");
        Belki(r, s, "extradata_hash", 0.8, "CRC32:abcdef01");
        Belki(r, s, "has_b_frames", 0.9, 0, 2, 4, "1");
        Belki(r, s, "sample_aspect_ratio", 0.7, "1:1", "64:45", "0:1", "4:3", "8", "a:b", "1:2:3");
        Belki(r, s, "duration", 0.4, "61.5", "N/A", "0");
        var yan = new JsonArray();
        if (r.Next(5) == 0) yan.Add(new JsonObject { ["side_data_type"] = "Display Matrix", ["rotation"] = Sec<JsonNode>(r, 90, -90, 180, "270", 0) });
        if (r.Next(3) == 0)
        {
            var m = new JsonObject { ["side_data_type"] = Sec(r, "Mastering display metadata", "Mastering display metadata", "Baska") };
            foreach (var ad in new[] { "red_x", "red_y", "green_x", "green_y", "blue_x", "blue_y", "white_point_x", "white_point_y" })
                if (r.Next(60) > 0) m[ad] = Sec(r, $"{r.Next(50001)}/50000", $"{r.Next(100001)}/100000", $"{r.Next(65537)}/65536");
            m["min_luminance"] = Sec(r, "1/10000", "50/10000", $"{r.Next(2001)}/20000", "0/0");
            m["max_luminance"] = Sec(r, "10000000/10000", "1000/1", "40000000/10000");
            yan.Add(m);
        }
        if (r.Next(3) == 0)
        {
            var c = new JsonObject { ["side_data_type"] = "Content light level metadata" };
            Belki(r, c, "max_content", 0.95, 1000, 0, "400");
            Belki(r, c, "max_average", 0.95, 400, 0);
            yan.Add(c);
        }
        if (r.Next(4) == 0)
        {
            var c = new JsonObject { ["side_data_type"] = "DOVI configuration record" };
            Belki(r, c, "dv_profile", 0.95, 5, 7, 8);
            Belki(r, c, "dv_bl_signal_compatibility_id", 0.9, 0, 1, 4);
            yan.Add(c);
        }
        if (yan.Count > 0 || r.Next(4) == 0) s["side_data_list"] = yan;
        return s;
    }

    private static JsonObject YoklamaGirdisi(Random r)
    {
        var akislar = new JsonArray();
        for (int i = 0, n = r.Next(1, 8); i < n; i++) akislar.Add(Akis(r, i));
        var bicim = new JsonObject();
        Belki(r, bicim, "duration", 0.93, "120.5", "3600.123456", "0.04", "N/A", 45.25, "-3", "0", "1e2", " 12.5 ", "7");
        Belki(r, bicim, "bit_rate", 0.7, "5000000", "N/A", 123456);
        Belki(r, bicim, "format_name", 0.9, "mov,mp4,m4a,3gp,3g2,mj2", "matroska,webm");
        Belki(r, bicim, "start_time", 0.8, "0.000000", "1.4", "-0.021", "N/A");
        var kok = new JsonObject { ["streams"] = akislar, ["format"] = bicim };
        if (r.Next(2) == 0)
        {
            var bolumler = new JsonArray();
            for (int i = 0, n = r.Next(5); i < n; i++)
            {
                var b = new JsonObject();
                Belki(r, b, "start_time", 0.92, $"{i * 10}.5", "x");
                Belki(r, b, "end_time", 0.92, $"{i * 10 + 10}.5");
                if (r.Next(3) > 0) b["tags"] = new JsonObject { ["title"] = $"Bölüm {i}" };
                bolumler.Add(b);
            }
            kok["chapters"] = bolumler;
        }
        string? Satirlar() => r.Next(6) == 0 ? null : string.Concat(Enumerable.Range(0, r.Next(12)).Select(_ =>
            Sec(r, $"{r.Next(8)},{r.Next(9000)}\n", $"{r.Next(8)},{r.Next(9000)},\r\n", $"{r.Next(8)}\n", "x,5\n", $" {r.Next(8)} , {r.Next(90)} \n", "\n")));
        return new JsonObject
        {
            ["ana"] = r.Next(40) == 0 ? null : kok.ToJsonString(Json),
            ["kare"] = Sec(r, null, "bozuk", "{\"frames\":[]}", "{\"frames\":[{}]}",
                "{\"frames\":[{\"side_data_list\":[{\"side_data_type\":\"Baska\"},{\"side_data_type\":\"HDR Dynamic Metadata SMPTE2094-40 (HDR10+)\"}]}]}"),
            ["kapak"] = Satirlar(),
            ["altyazi"] = Satirlar()
        };
    }

    private static int Yoklamalar(string yol)
    {
        var ek = OperatingSystem.IsWindows() ? ".exe" : "";
        var sahteler = new[] { "ffprobe", "ffmpeg" }.Select(a => Path.Combine(AppContext.BaseDirectory, a + ek)).ToArray();
        var klasor = Directory.CreateTempSubdirectory("vidshrink_yoklama_").FullName;
        try
        {
            foreach (var s in sahteler) File.Copy(Environment.ProcessPath!, s, true);
            if (!Path.GetFullPath(ToolLocator.Ffprobe).Equals(Path.GetFullPath(sahteler[0]), StringComparison.OrdinalIgnoreCase))
                throw new InvalidOperationException($"sahte ffprobe secilmedi: {ToolLocator.Ffprobe}");
            var r = new Random(20261225);
            var girdiler = Enumerable.Range(0, YoklamaSayisi).Select(_ => (Girdi: YoklamaGirdisi(r), Ses: r.Next(2) == 0))
                .Concat(Enumerable.Range(0, ProgramSayisi).Select(_ => (Girdi: ProgramGirdisi(r), Ses: r.Next(2) == 0))).ToArray();
            var satirlar = new object[girdiler.Length];
            Parallel.For(0, girdiler.Length, new ParallelOptions { MaxDegreeOfParallelism = 4 }, i =>
            {
                CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
                var dosya = Path.Combine(klasor, i + ".json");
                File.WriteAllText(dosya, girdiler[i].Girdi.ToJsonString());
                var boyut = new FileInfo(dosya).Length;
                object? beklenen = null;
                string? hata = null;
                try { beklenen = FfprobeClient.ProbeAsync(dosya, girdiler[i].Ses).GetAwaiter().GetResult() with { FilePath = "girdi" }; }
                catch (Exception e) { hata = e.Message; }
                satirlar[i] = new { boyut, ses = girdiler[i].Ses, girdi = girdiler[i].Girdi, beklenen, hata };
            });
            using var y = Yazar(yol);
            foreach (var s in satirlar) Satir(y, s);
            return satirlar.Length;
        }
        finally
        {
            Directory.Delete(klasor, true);
            foreach (var s in sahteler) File.Delete(s);
        }
    }

    private static int Kirpmalar(string yol)
    {
        using var y = Yazar(yol);
        var r = new Random(4242);
        for (var i = 0; i < KirpmaSayisi; i++)
        {
            var sesli = r.Next(8) == 0;
            var baslangic = Sec(r, 0.0, 0.0, 1.4, -0.021);
            var paketler = Enumerable.Range(0, r.Next(0, 60))
                .Select(n => new MediaPacket(!sesli && r.Next(3) > 0, Math.Round(baslangic + n * 0.04 + r.Next(4) * 0.04, 6), r.Next(0, 9000), r.Next(6) == 0 || n == 0))
                .ToArray();
            var toplam = paketler.Sum(p => p.Size);
            var dosya = toplam + r.Next(-200, 4000);
            if (dosya < 0) dosya = 0;
            var hedef = (long)(dosya * Sec(r, 0.0, 0.3, 0.7, 0.9, 0.97, 0.999, 1.1));
            var sure = Sec(r, 0.0, 1.0, paketler.Length * 0.04 + 0.1, 5.0);
            var fazla = Sec(r, 0L, 0L, 500L, 100000L);
            Satir(y, new
            {
                paketler = paketler.Select(p => new object[] { p.IsVideo, p.Pts, p.Size, p.Keyframe }),
                dosya, hedef, sure, fazla,
                planlar = new[] { TrimSide.End, TrimSide.Start, TrimSide.Both }.Select(s => OvershootTrim.Plan(paketler, dosya, hedef, sure, s, fazla))
            });
        }
        return KirpmaSayisi;
    }

    private static string Oran(Random r, int payda) => Sec(r, $"{r.Next(payda + 1)}/{payda}", $"{r.Next(1001)}/1000", $"{r.Next(77)}/77", $"{r.Next(9)}/16");

    private static int Hdr10Artilar(string yol)
    {
        using var y = Yazar(yol);
        var r = new Random(2094);
        for (var i = 0; i < Hdr10ArtiSayisi; i++)
        {
            var bozuk = r.Next(3) == 0;
            var metin = new StringBuilder("{\n    \"frames\": [\n");
            for (int k = 0, n = r.Next(0, 6); k < n; k++)
            {
                metin.Append($"        {{ \"key_frame\": {(k == 0 ? 1 : 0)}, \"pts\": {k},\n            \"side_data_list\": [\n");
                for (int t = 0, tn = bozuk && r.Next(3) == 0 ? r.Next(0, 3) : 1; t < tn; t++)
                {
                    var alan = new List<string>
                    {
                        "\"side_data_type\": \"HDR Dynamic Metadata SMPTE2094-40 (HDR10+)\"", "\"application version\": 1",
                        $"\"num_windows\": {(bozuk && r.Next(6) == 0 ? 2 : 1)}",
                        $"\"targeted_system_display_maximum_luminance\": \"{Sec(r, "400/1", "1000/1", "4000/10")}\""
                    };
                    for (int m = 0, mn = bozuk && r.Next(6) == 0 ? 2 : 3; m < mn; m++) alan.Add($"\"maxscl\": \"{Oran(r, 100000)}\"");
                    alan.Add($"\"average_maxrgb\": \"{Oran(r, 100000)}\"");
                    var yuzde = r.Next(1, 10);
                    alan.Add($"\"num_distribution_maxrgb_percentiles\": {yuzde + (bozuk && r.Next(6) == 0 ? 1 : 0)}");
                    for (var p = 0; p < yuzde; p++)
                    {
                        alan.Add($"\"distribution_maxrgb_percentage\": {p * 10 + 1}");
                        alan.Add($"\"distribution_maxrgb_percentile\": \"{Oran(r, 100000)}\"");
                    }
                    alan.Add($"\"fraction_bright_pixels\": \"{(bozuk && r.Next(6) == 0 ? 5 : 0)}/1000\"");
                    if (r.Next(2) == 0)
                    {
                        alan.Add($"\"knee_point_x\": \"{Oran(r, 4095)}\"");
                        alan.Add($"\"knee_point_y\": \"{Oran(r, 4095)}\"");
                        var kanca = r.Next(0, 10);
                        alan.Add($"\"num_bezier_curve_anchors\": {kanca}");
                        for (var a = 0; a < kanca; a++) alan.Add($"\"bezier_curve_anchors\": \"{Oran(r, 1023)}\"");
                    }
                    if (bozuk && r.Next(8) == 0) alan.Add("\"bilinmeyen\": 1");
                    metin.Append($"                {{ {string.Join(", ", alan)} }}{(t + 1 < tn ? "," : "")}\n");
                }
                metin.Append($"            ]\n        }}{(k + 1 < n ? "," : "")}\n");
            }
            metin.Append("    ]\n}\n");
            var sonuc = Hdr10PlusJson.FromFfprobe(metin.ToString());
            Satir(y, new { girdi = metin.ToString(), sonuc.Json, sonuc.Frames, sonuc.Hdr10PlusFrames });
        }
        return Hdr10ArtiSayisi;
    }
}
