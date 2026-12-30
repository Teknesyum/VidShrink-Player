using System.Text.Json.Nodes;
using VidShrink.App.Localization;
using VidShrink.Core;

namespace VidShrink.CevapAnahtari;

internal static partial class Program
{
    private static int KaynakParcalari(string yol)
    {
        using var y = Yazar(yol);
        var adet = 0;
        void Yaz(object deger) { Satir(y, deger); adet++; }
        var r = new Random(20261230);

        const string k = @"C:\Kareler\";
        var diziler = new List<string[]>
        {
            Array.Empty<string>(), new[] { k + "a1.png" }, new[] { k + "a1.png", k + "a2.png" }, new[] { k + "a1.txt", k + "a2.txt" },
            new[] { k + "kare_0003.PNG", k + "kare_0001.PNG", k + "kare_0002.PNG", k + "kare_0005.PNG" },
            new[] { k + "a9.jpg", k + "a10.jpg", k + "a11.jpg" }, new[] { k + "a09.jpg", k + "a10.jpg", k + "a011.jpg" },
            new[] { k + "a98.jpg", k + "a99.jpg", k + "a100.jpg" }, new[] { k + "a098.jpg", k + "a099.jpg", k + "a100.jpg", k + "a0101.jpg" },
            new[] { k + "a1.png", k + "a01.png", k + "a2.png", k + "a02.png" }, new[] { k + "a01.png", k + "a1.png", k + "a2.png", k + "a02.png" },
            new[] { k + "0001.png", k + "0002.png" }, new[] { k + "_-. 1.png", k + "_-. 2.png" }, new[] { k + "0.bmp", k + "1.bmp", k + "2.bmp" },
            new[] { k + "b1.png", k + "b2.png", k + "a1.png", k + "a2.png" }, new[] { k + "b1.png", k + "b2.png", k + "b3.png", k + "A1.png", k + "A2.png" },
            new[] { k + "I1.png", k + "I2.png", k + "ı1.png", k + "ı2.png", k + "İ1.png", k + "İ2.png", k + "i1.png", k + "i2.png" },
            new[] { @"D:\b\x1.png", @"D:\b\x2.png", @"D:\B\w1.png", @"D:\B\w2.png", @"D:\a\z1.png", @"D:\a\z2.png" },
            new[] { k + "a1b.png", k + "a2b.png", k + "a3c.png" }, new[] { k + "v2_01 (kopya).webp", k + "v2_02 (kopya).webp" },
            new[] { k + "x123456789012345678.png", k + "x123456789012345679.png" }, new[] { k + "x1234567890123456789.png", k + "x1234567890123456790.png" },
            new[] { k + "x000000000000000001.tif", k + "x000000000000000002.tif" }, new[] { k + "a5.png", k + "a7.png", k + "a8.png" },
            new[] { @"C:\1.png", @"C:\2.png" }, new[] { @"C:\ç%d şarkı\Ö1.jpeg", @"C:\ç%d şarkı\Ö2.jpeg" }, new[] { k + "isimsiz.png", k + "baska.png" },
            new[] { "a1.png", "a2.png" },
        };
        for (var i = 0; i < 60; i++)
            diziler.Add(Enumerable.Range(0, r.Next(2, 14)).Select(_ =>
                Sec(r, k, k, @"C:\kareler\", @"D:\x\") + Sec(r, "a", "A", "b_", "") + r.Next(12).ToString(Sec(r, "0", "0", "00", "000")) + Sec(r, ".png", ".png", ".PNG", "_s.jpg")).ToArray());
        foreach (var dosyalar in diziler)
        {
            var d = ImageSequence.Detect(dosyalar);
            Yaz(new { tur = "dizi", dosyalar, sonuc = d, ad = d?.DisplayName });
        }

        foreach (var (boyutlar, fps, kare) in new (int[] Boyutlar, double Fps, ImageSequenceFrame Kare)[]
        {
            (new[] { 100, 250, 1000 }, 25, new(1920, 1080, "png", "rgb24")), (new[] { 7, 9 }, 29.97, new(853, 479, "mjpeg", null)), (new[] { 0, 0 }, 1, new(1, 1, "", "gray")),
        })
        {
            var klasor = Directory.CreateTempSubdirectory("vidshrink_dizi_").FullName;
            try
            {
                var dosyalar = boyutlar.Select((b, i) => { var f = Path.Combine(klasor, $"kare_{i + 1:000}.png"); File.WriteAllBytes(f, new byte[b]); return f; }).ToArray();
                var bilgi = ImageSequence.Detect(dosyalar)!.ToMediaInfo(kare, fps);
                Yaz(new { tur = "dizibilgi", boyut = boyutlar.Sum(), adet = boyutlar.Length, fps, kare, ad = Path.GetFileName(bilgi.FilePath), sonuc = bilgi with { FilePath = "", Sequence = null } });
            }
            finally { Directory.Delete(klasor, true); }
        }

        var olculer = new (int, int)[] { (1920, 1080), (853, 479), (2, 2), (3, 3), (1, 10), (720, 576), (0, 0), (7680, 4321) };
        for (var i = 0; i < 160; i++)
        {
            double S() => r.Next(5) == 0 ? Sec(r, -0.2, 0.0, 1.0, 1.3, 0.5) : Math.Round(r.NextDouble(), r.Next(1, 7));
            var (gen, yuk) = Sec(r, olculer);
            double[] p = { S(), S(), S(), S() };
            var f = i % 4 == 3 ? new CropFraction(p[0], p[1], p[2], p[3]) : ManualCrop.FromPoints(p[0], p[1], p[2], p[3]);
            if (i % 40 == 0) f = ManualCrop.Full;
            double dx = Math.Round(r.NextDouble() * 2 - 1, 3), dy = Math.Round(r.NextDouble() * 2 - 1, 3);
            Yaz(new { tur = "kirp", f, gen, yuk, dx, dy, sonuc = ManualCrop.ToSource(f, gen, yuk), tasinan = Tasi(f, dx, dy) });
        }
        for (var i = 0; i < 30; i++)
        {
            var n = Enumerable.Range(0, 4).Select(_ => Math.Round(r.NextDouble() * 900 - 100, 2)).ToArray();
            double[] alan = { r.Next(200), r.Next(200), Sec(r, 640.5, 0, -3, 333), Sec(r, 360, 0, 200.25, 400) };
            Yaz(new { tur = "ekran", n, alan, sonuc = ManualCrop.FromScreen(n[0], n[1], n[2], n[3], alan[0], alan[1], alan[2], alan[3]) });
        }

        for (var i = 0; i < 120; i++)
        {
            var basliklar = Enumerable.Range(0, r.Next(6)).Select(n => new SourceTitle(Sec(r, n + 1, n + 1, r.Next(1, 5)), Sec(r, 10.5, 60, 60, 5400, 0), Sec(r, 0, 720, 1920), Sec(r, 0, 576, 1080), r.Next(3), 0, Sec(r, null, "TRT 1"))
            {
                StreamIndexes = Enumerable.Range(0, 4).Where(_ => r.Next(3) == 0).Append(9).Skip(r.Next(2)).ToArray()
            }).ToArray();
            int? numara = r.Next(3) == 0 ? r.Next(1, 7) : null;
            var ana = r.Next(2) == 0;
            double? asgari = Sec<double?>(r, null, null, 0, -5, 30, 60, 9999), azami = Sec<double?>(r, null, null, null, 0, 60, 100);
            var hata = SourceTitles.Sec(basliklar, numara, ana, asgari, out var secilen, azami);
            var kaynak = i % Kaynaklar.Length;
            var bilgi = secilen is null ? null : SourceTitles.Uygula(Kaynaklar[kaynak].Bilgi, secilen);
            Yaz(new { tur = "baslik", basliklar, numara, ana, asgari, azami, hata, secilen, bilgi = Kaynaklar[kaynak].Bilgi, sonuc = bilgi });
        }

        const string ozet = "[Parsed_ebur128_0 @ 0x1] Summary:\n\n  Integrated loudness:\n    I:         {0} LUFS\n    Threshold: -33.9 LUFS\n\n  Loudness range:\n    LRA:         7.1 LU\n\n  True peak:\n    Peak:       {1} dBFS\n";
        foreach (var metin in new[]
        {
            "", "I: -23.0 LUFS", string.Format(ozet, "-23.0", "-1.2"), string.Format(ozet, "-70.0", "-inf"), string.Format(ozet, "-9", "inf"), string.Format(ozet, "nan", "-1.0"),
            string.Format(ozet, "-23.0", "nan"), string.Format(ozet, "-23.", "-1."), string.Format(ozet, "+3.0", "+0.4"), string.Format(ozet, "3.25", "0.4").Replace("\n", "\r\n"),
            string.Format(ozet, "-1.0", "-1.0") + string.Format(ozet, "-2.0", "-2.0"), string.Format(ozet, "-1.0", "-1.0") + "Summary: yok", "Summary:\nI:-5 LUFS\nI: -6LUFS\nI: -7 LUFS",
            "Summary: I: -8\n LUFS Peak:\n-3\tdBFS", "Summary: I: -8 LU I: -9 LUFS Peak: x Peak: 2 dBFS", "Summary: I: 1.2.3 LUFS",
        })
            Yaz(new { tur = "ses", metin, sonuc = LoudnessReport.Parse(metin) });
        Yaz(new { tur = "sesarg", sonuc = LoudnessReport.Arguments("a b.mkv") });

        var zengin = Hdr("smpte2084") with
        {
            FilePath = @"C:\Film\Uzun ad.mkv", FileSizeBytes = 73_123_456_789, DurationSeconds = 90061.0375, Fps = 24000.0 / 1001, FormatName = "matroska,webm", VideoProfile = "Main 10", VideoCodecTag = "hvc1",
            DolbyVisionProfile = 8, HasHdr10Plus = true, IsInterlaced = true, FieldOrder = null, ParNum = 64, ParDen = 45, ColorRange = "", TotalBitrateBps = 12_345_678_500,
            Streams = new SourceStream[]
            {
                new(0, StreamKind.Video, "mjpeg", IsAttachedPicture: true, Bytes: 1023), new(1, StreamKind.Video, "hevc", "eng", true, BitrateBps: 9_876_500, Title: "Ana"),
                new(2, StreamKind.Audio, "truehd", "tur", true, true, 8, 4_500_500, 1_234_567_890, SampleRate: 48000), new(3, StreamKind.Audio, "aac"), new(4, StreamKind.Video, "h264"),
                new(5, StreamKind.Subtitle, "subrip", "", false, true, Title: "Zorunlu"), new(6, StreamKind.Attachment, "ttf", Bytes: 5242880), new(7, StreamKind.Data, "bin_data"),
            },
            Chapters = new ChapterMark[] { new(1, 0, 61.5, "Giriş"), new(2, 61.5, 86400.9996, null), new(3, -2, 1e5, "") },
            Titles = new SourceTitle[] { new(1, 1, 1, 1, 1, 0, null), new(2, 1, 1, 1, 1, 0, null) },
        };
        var bilgiler = Kaynaklar.Select(x => x.Bilgi).Append(zengin).Append(zengin with { FieldOrder = "tb", Fps = 1000, FileSizeBytes = 0, DurationSeconds = 0 }).Append(Kaynak(0, 0, 0, 1) with { FilePath = "", FileSizeBytes = 0, TotalBitrateBps = 0, Streams = Array.Empty<SourceStream>() }).ToArray();
        var yarimlar = new long[] { 1, 499, 500, 501, 1500, 2500, 3500, 4500, 5500, 6500, 7500, 8500, 9500, 10500, 11500, 99500, 100500, 999500, 1000500, 1234500, 1235500, 12345677500, 12345678500 };
        Rapor(zengin with { Streams = yarimlar.Select((b, i) => new SourceStream(i, StreamKind.Audio, "aac", BitrateBps: b)).ToArray() }, "en");
        foreach (var bilgi in bilgiler)
            foreach (var dil in new[] { "en", "tr" })
                Rapor(bilgi, dil);
        foreach (var dil in Diller().Except(new[] { "en", "tr" })) Rapor(zengin, dil);
        return adet;

        static CropFraction? Tasi(CropFraction f, double dx, double dy)
        {
            try { return ManualCrop.Move(f, dx, dy); }
            catch (ArgumentException) { return null; }
        }

        void Rapor(MediaInfo bilgi, string dil)
        {
            var bolumler = MediaReport.Build(bilgi, Strings.CultureOf(dil));
            Yaz(new { tur = "rapor", dil, bilgi, bolumler, metin = MediaReport.Text(bolumler, b => $"[{b.Key} {b.Number}]", a => "<" + a + ">").Replace("\r\n", "\n") });
        }
    }

    private static JsonObject ProgramGirdisi(Random r)
    {
        var girdi = YoklamaGirdisi(r);
        if (girdi["ana"] is null) return girdi;
        var kok = JsonNode.Parse(girdi["ana"]!.GetValue<string>())!;
        var akislar = kok["streams"]!.AsArray();
        var programlar = new JsonArray();
        for (int i = 0, n = r.Next(5); i < n; i++)
        {
            var p = new JsonObject();
            Belki(r, p, "program_id", 0.92, i + 1, (i + 1) * 100, "7");
            if (r.Next(12) > 0) p["streams"] = new JsonArray(akislar.Where(_ => r.Next(2) == 0).Select(a => a!.DeepClone()).ToArray());
            if (r.Next(4) > 0)
            {
                var e = new JsonObject();
                Belki(r, e, "service_name", 0.7, "TRT 1", "", 5);
                p["tags"] = e;
            }
            programlar.Add(p);
        }
        kok["programs"] = programlar;
        girdi["ana"] = kok.ToJsonString(Json);
        return girdi;
    }
}
