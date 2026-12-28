using System.Globalization;
using System.Reflection;
using VidShrink.Core;
using VidShrink.Ffmpeg;

namespace VidShrink.CevapAnahtari;

internal static partial class Program
{
    private const int PencereSayisi = 500;
    private const int SahneSayisi = 120;
    private const int SiyahKenarSayisi = 500;
    private const int KalibrasyonSayisi = 400;

    private static object? Gizli(Type tur, string ad, params object?[] a)
    {
        var yontem = tur.GetMethods(BindingFlags.Static | BindingFlags.NonPublic | BindingFlags.Public)
            .Single(m => m.Name == ad && m.GetParameters().Length == a.Length);
        return yontem.Invoke(null, a);
    }

    private static double Sure(Random r) => r.Next(10) switch
    {
        0 => Sec(r, 0.0, -1.0, 0.4, 2.0, 3.0, 3.001, 4.0, 12.0, 180.0, 180.5),
        1 => r.NextDouble() * 4,
        2 or 3 => 180 + r.NextDouble() * 7200,
        4 => r.Next(1, 200),
        _ => 4 + r.NextDouble() * 176
    };

    private static double[] Saniyeler(Random r, int adet)
    {
        var tur = r.Next(5);
        var taban = 1e5 + r.NextDouble() * 1e7;
        return Enumerable.Range(0, Math.Max(0, adet)).Select(i => tur switch
        {
            0 => taban,
            1 => Math.Floor(taban * (0.1 + r.NextDouble() * 3)),
            2 => r.Next(4) == 0 ? 0.0 : Math.Floor(taban * r.NextDouble()),
            3 => i % 17 < 5 ? taban * 4 : taban,
            _ => taban * (0.2 + r.NextDouble())
        }).ToArray();
    }

    private static double[][] Pencereler(IEnumerable<SampleWindow> w) => w.Select(x => new[] { x.Start, x.Length, x.Weight }).ToArray();

    private static long[][] Ornekler((long Bytes, long Frames)[] o) => o.Select(x => new[] { x.Bytes, x.Frames }).ToArray();

    private static (long, long)[] OrnekUret(Random r, int adet) => Enumerable.Range(0, adet)
        .Select(_ => r.Next(9) == 0 ? (0L, (long)r.Next(2)) : ((long)r.Next(500, 5_000_000), (long)r.Next(1, 121))).ToArray();

    private static int Pencere(string yol)
    {
        using var y = Yazar(yol);
        var r = new Random(71);
        var p = typeof(ComplexityProbe);
        var n = 0;
        void Yaz(object o) { Satir(y, o); n++; }

        for (var i = 0; i < PencereSayisi; i++)
        {
            var sure = Sure(r);
            Yaz(new { tur = "sure", sure, pencereler = ComplexityProbe.Windows(sure).ToArray(), tarama = ComplexityProbe.ScanPoints(sure), taramaPencere = ComplexityProbe.WindowScanPoints(sure), araliklar = ComplexityProbe.PacketIntervals(sure).Select(x => new[] { x.Start, x.Length }).ToArray() });

            var bitler = Saniyeler(r, r.Next(6) == 0 ? r.Next(5) : (int)Math.Clamp(sure, 0, 400));
            var kesimler = Enumerable.Range(0, r.Next(12)).Select(_ => Math.Round(r.NextDouble() * Math.Max(1, sure) * 1.1, 3)).ToArray();
            var plan = Sec(r, Enum.GetValues<SamplingPlan>());
            var adet = r.Next(3) == 0 ? r.Next(1, 9) : 0;
            var pencereBoyu = r.Next(5) == 0 ? Sec(r, 1.0, 1.5, 3.0) : 2.0;
            var duzensizlik = ComplexityProbe.Heterogeneity(bitler);
            var w = ComplexityProbe.PlanWindows(plan, sure, bitler, kesimler, adet, pencereBoyu);
            Yaz(new { tur = "plan", plan, sure, bitler, kesimler, adet, pencereBoyu, duzensizlik, sayi = ComplexityProbe.PlanWindowCount(sure, duzensizlik, pencereBoyu), pencereler = Pencereler(w), sapma = ComplexityProbe.PlanBias(w, bitler) });

            var ornekler = OrnekUret(r, r.Next(15) == 0 ? w.Count + 1 : w.Count);
            var (en, boy) = Sec(r, (1920, 1080), (640, 360), (3840, 2160), (0, 10));
            Yaz(new { tur = "bppf", pencereler = Pencereler(w), ornekler = Ornekler(ornekler), en, boy, deger = ComplexityProbe.WeightedBppf(w, ornekler, en, boy) });

            var noktalar = ComplexityProbe.ScanPoints(sure);
            var pNoktalar = ComplexityProbe.WindowScanPoints(sure);
            var taramalar = OrnekUret(r, noktalar.Count);
            Yaz(new { tur = "tarama", sure, ornekler = Ornekler(taramalar), deger = ComplexityProbe.ComputeScanBias(noktalar, pNoktalar, taramalar, sure) });

            if (i % 4 == 0)
            {
                var kisa = Math.Min(sure, 260);
                var paketler = Enumerable.Range(0, r.Next(8) == 0 ? 0 : (int)(Math.Max(0, kisa) * 4))
                    .Select(k => new PacketSample(k / 4.0 + (r.Next(30) == 0 ? -1 : 0), r.Next(40) == 0 ? 0 : r.Next(200, 90_000))).ToArray();
                var araliklar = ComplexityProbe.PacketIntervals(kisa);
                Yaz(new
                {
                    tur = "paket", sure = kisa, paketler = paketler.Select(x => new[] { x.PtsSeconds, x.Size }).ToArray(),
                    profil = ComplexityProbe.SecondBitProfile(paketler, kisa),
                    tam = ComplexityProbe.ComputeWindowBias(paketler, kisa), aralikli = ComplexityProbe.ComputeWindowBias(paketler, kisa, araliklar)
                });
            }
        }

        foreach (var m in new[]
        {
            "", "0.0,100\n0.5,200\r\n", "N/A,55\n1.0,7,\n1.5, 9 \n,5\n2,x\n", " 3.25,12 \n-0.04,8\n1e1,5\n+1,6\n", "1.0\n2.0,-5\n.5,3\n5.,3\nnan,3\n1,1.5\n1,+4\n"
        })
            Yaz(new { tur = "paketMetni", metin = m, paketler = ComplexityProbe.ParsePackets(m).Where(x => double.IsFinite(x.PtsSeconds)).Select(x => new[] { x.PtsSeconds, x.Size }).ToArray() });

        foreach (var m in new[]
        {
            "", "frame=    1 q= 20.0 f_size=   5000 s_size=        5kB time= 0.040 br= 1000.0kbits/s avg_br= 1000.0kbits/s type= I\nframe=   30 q= 20.0 f_size=   700 s_size= 9kB time= 0.750 br= 1\nframe=   31 f_size=900 time=0.79 x\n",
            "f_size= 12\nf_size= 40 time= 1.2.3\nf_size= 50 time= .9\nxtime= 4 f_size= 60\ntime= 0.9 f_size= 70\r\nf_size=80 time=\n", "f_size= 5 f_size= 6 time= 0.1 time= 9\n"
        })
        foreach (var isinma in new[] { 0.0, 0.75 })
        {
            var (b, k) = ComplexityProbe.ParseVstats(m, isinma);
            Yaz(new { tur = "vstats", metin = m, isinma, bayt = b, kare = k });
        }

        foreach (var m in new[]
        {
            "", "frame=   12 fps=0\rframe=   48 fps= 20\n", "frame=x\nframe=7", "lavfi.signalstats.YAVG=12.5\n[x] lavfi.signalstats.YAVG=30\nlavfi.signalstats.YAVG=.5\nlavfi.signalstats.YAVG=41.\n",
            "video:12kB audio:0kB\nvideo: 3.5MiB x", "video:900B", "video:1.25 KiB", "video:7GB video:2 MB", "video:kB", "video:12", "video:1.2.3kB", "video:0kB", "video:33KiB audio:0KiB subtitle:0KiB"
        })
            Yaz(new
            {
                tur = "gunluk", metin = m, kare = Gizli(p, "ParseFrames", m), parlaklik = ComplexityProbe.ParseMeanLuma(m),
                kalibreKare = Gizli(typeof(CalibrationProbe), "ParseFrames", m), video = m.Contains("1.2.3") ? null : Gizli(typeof(CalibrationProbe), "ParseVideoBytes", m)
            });

        foreach (var hiz in Enum.GetValues<SpeedMode>())
        foreach (var (bas, boy) in new[] { (0.0, 2.0), (12.3456, 1.5), (3725.0005, 2.0) })
        {
            const string K = "C:\\a b\\kaynak.mp4";
            Yaz(new
            {
                tur = "komut", hiz, bas, boy, kaynak = K,
                sade = Gizli(p, "SampleArgs", K, bas, boy, null, "medium", hiz, "h.mkv"),
                suzgecli = Gizli(p, "SampleArgs", K, bas, boy, "scale=960:540", "veryfast", hiz, "h.mkv"),
                bolunmus = Gizli(p, "SplitArgs", K, bas, (960, 540), "medium", hiz, "t.mkv", "y.mkv"),
                parlaklik = Gizli(p, "LumaArgs", K, bas, boy)
            });
        }
        return n;
    }

    private static int Sahne(string yol)
    {
        using var y = Yazar(yol);
        var r = new Random(72);
        for (var i = 0; i < SahneSayisi; i++)
        {
            var sure = i % 25 == 0 ? Sec(r, 0.0, -3.0, 0.8) : 2 + r.NextDouble() * (r.Next(3) == 0 ? 600 : 60);
            var fps = Sec(r, 24.0, 25.0, 30.0, 60.0);
            var kareSayisi = i % 30 == 1 ? 0 : Math.Min(500, (int)(Math.Max(0, sure) * fps));
            var kareler = Enumerable.Range(0, kareSayisi).Select(k => new ProbeFrame(Math.Round(k / fps, 3) - (r.Next(60) == 0 ? 0.1 : 0), r.Next(100, 60_000))).ToArray();
            var yogun = Sec(r, 0.002, 0.02, 0.3);
            var adaylar = Enumerable.Range(0, kareSayisi).Where(_ => r.NextDouble() < yogun)
                .Select(k => new SceneScore(Math.Round(k / fps, 6), Math.Round(0.012 + Math.Pow(r.NextDouble(), 3) * 0.7, 6))).ToList();
            if (r.Next(4) == 0) adaylar = adaylar.OrderBy(_ => r.Next()).ToList();
            SceneMap? harita = null;
            try { harita = SceneMap.BuildDerived(sure, adaylar, kareler, ThresholdRule.Measured); }
            catch (ArgumentException) { }
            Satir(y, new
            {
                tur = "harita", sure, adaylar = adaylar.Select(a => new[] { a.Time, a.Score }).ToArray(), kareler = kareler.Select(k => new[] { k.Time, k.Size }).ToArray(),
                sahneler = harita?.Scenes.Select(s => new[] { s.Start, s.End, s.Bits, s.Complexity }).ToArray()
            });
        }
        var metinler = new[]
        {
            "", "[p @ 0] frame:0    pts:1024    pts_time:0.04\n[p @ 0] lavfi.scene_score=0.512000\nframe:1 pts:9 pts_time:1.5 x\r\nlavfi.scene_score=0.013\r\nlavfi.scene_score=0.9\n",
            "pts_time:abc\nlavfi.scene_score=0.5\npts_time:2\nlavfi.scene_score=x\nlavfi.scene_score=0.4\npts_time: 3.5\nlavfi.scene_score= 0.25 z\n"
        };
        foreach (var m in metinler) Satir(y, new { tur = "puan", metin = m, sonuc = SceneDetector.ParseScores(m).Select(s => new[] { s.Time, s.Score }).ToArray() });
        var istatistikler = new[]
        {
            "", "out= 1 st= 0 frame= 3 q= 20.0 f_size= 5000 s_size= 5kB time= 0.040 br= 1\nout= 0 st= 0 f_size= 9 time= 1\nout=1 f_size=77 time=0.08\r\n",
            "f_size= 5 time= 1\nout= 1 f_size= 5.5 time= 1\nout= 1 f_size= 8 time= N/A\nout= 1 f_size= 8\nout= 1 time= 2.5 f_size= 8"
        };
        foreach (var m in istatistikler) Satir(y, new { tur = "istatistik", metin = m, sonuc = SceneDetector.ParseVstats(m).Select(s => new[] { s.Time, s.Size }).ToArray() });
        Satir(y, new { tur = "komut", args = SceneDetector.ScanArgs("C:\\a b\\k.mp4", "C:\\t\\v.log") });
        return SahneSayisi + metinler.Length + istatistikler.Length + 1;
    }

    private static int SiyahKenar(string yol)
    {
        using var y = Yazar(yol);
        var r = new Random(73);
        var n = 0;
        void Yaz(object o) { Satir(y, o); n++; }
        for (var i = 0; i < SiyahKenarSayisi; i++)
        {
            var (en, boy) = Sec(r, (1920, 1080), (1280, 720), (853, 481), (3840, 2160));
            var havuz = Enumerable.Range(0, r.Next(1, 4)).Select(_ =>
            {
                var sol = r.Next(3) == 0 ? r.Next(0, 200) : 0;
                var ust = r.Next(0, 160);
                return r.Next(12) == 0 ? new CropRect(en, boy, 0, 0) : r.Next(12) == 0 ? new CropRect(0, r.Next(-4, 5), 0, 0)
                    : new CropRect(en - sol - r.Next(0, 60), boy - ust - r.Next(0, 160), sol, ust);
            }).ToArray();
            var ornekler = Enumerable.Range(0, r.Next(0, 11)).Select(_ => Sec(r, havuz)).ToArray();
            Yaz(new { tur = "karar", en, boy, ornekler, karar = CropProbe.Decide(ornekler, en, boy), temkinli = CropProbe.DecideConservative(ornekler, en, boy) });
        }
        for (var i = 0; i < 60; i++)
        {
            var sure = Sure(r);
            Yaz(new { tur = "zaman", sure, zamanlar = CropProbe.SampleTimes(sure) });
        }
        foreach (var m in new[] { "", "crop=1920:800:0:140\nx crop=1920:804:0:138 y", "crop=-16:800:0:1\n", "crop=1:2:3\ncrop=10:20:30:40:50", "crop=1:2:3:4 crop=5:6:7:x" })
            Yaz(new { tur = "metin", metin = m, sonuc = CropProbe.ParseLast(m) });
        foreach (var s in new[] { 0.0, 12.3456, 3600.5 }) Yaz(new { tur = "komut", saniye = s, args = CropProbe.Arguments("C:\\a b\\k.mp4", s) });
        return n;
    }

    private static int Kalibrasyon(string yol)
    {
        using var y = Yazar(yol);
        var r = new Random(74);
        var c = typeof(CalibrationProbe);
        var n = 0;
        void Yaz(object o) { Satir(y, o); n++; }
        for (var i = 0; i < KalibrasyonSayisi; i++)
        {
            var sure = Sure(r);
            var bilgi = Kaynak(1920, 1080, Sec(r, 23.976, 30.0, 60.0), 60) with { DurationSeconds = sure };
            SceneMap? harita = null;
            if (r.Next(5) > 0)
            {
                var sinirlar = new List<double> { 0 };
                while (sinirlar[^1] < sure && sinirlar.Count < 40) sinirlar.Add(Math.Min(sure, Math.Round(sinirlar[^1] + 1 + r.NextDouble() * Math.Max(1, sure / 6), 3)));
                harita = new SceneMap
                {
                    Threshold = 0.1, Duration = sure,
                    Scenes = Enumerable.Range(0, sinirlar.Count - 1).Select(k => new Scene { Index = k, Start = sinirlar[k], End = sinirlar[k + 1], Bits = r.Next(9) == 0 ? 0 : r.Next(10_000, 90_000_000), Complexity = 1 }).ToArray()
                };
            }
            var hiz = Sec(r, Enum.GetValues<SpeedMode>());
            var w = (IReadOnlyList<SampleWindow>)Gizli(c, "Windows", bilgi, hiz, harita)!;
            Yaz(new { tur = "pencere", sure, hiz, sahneler = harita?.Scenes.Select(s => new[] { s.Start, s.End, s.Bits }).ToArray(), pencereler = Pencereler(w), kirpma = w.Select(x => Gizli(c, "TrimArgs", x)).ToArray() });
        }
        foreach (var kodek in new[] { "libx264", "libx265", "libsvtav1", "libvpx-vp9", "h264_nvenc", "hevc_nvenc", "av1_nvenc", "h264_qsv", "hevc_qsv", "av1_qsv", "h264_amf", "hevc_amf", "av1_amf" })
        foreach (var q in new[] { 18.0, 22.5, 23.5, 27.25, 30.96, 35.449 })
            Yaz(new { tur = "kalite", kodek, q, args = CalibrationProbe.QualityArgs(kodek, q) });
        foreach (var hdr in new[] { null, "", "zscale=t=linear" })
        foreach (var (en, boy) in new[] { (1920, 1080), (1280, 720) })
        foreach (var fps in new[] { 0.0, 23.976, 30.0, 59.995, 60.0 })
        {
            var taslak = new EncodePlan { Width = en, Height = boy, Fps = fps, HdrVideoFilter = hdr };
            Yaz(new { tur = "suzgec", hdr, en, boy, fps, sonuc = Gizli(c, "BuildFilter", Kaynak(1920, 1080, 60, 60), taslak) });
        }
        var aralik = (double)c.GetField("CrfGap", BindingFlags.Static | BindingFlags.NonPublic)!.GetRawConstantValue()!;
        foreach (var kodek in new[] { "libx264", "libx265", "libsvtav1", "libvpx-vp9", "h264_nvenc", "hevc_nvenc", "av1_nvenc", "h264_qsv", "hevc_amf" })
        foreach (var (crf, bitHizi) in new (int?, int)[] { (null, 0), (null, 90), (null, 900), (null, 4500), (null, 60000), (0, 0), (18, 0), (47, 0), (48, 0), (59, 0), (60, 0), (63, 0) })
        foreach (var referans in new[] { 0.018, 0.21 })
        {
            var taslak = new EncodePlan { Codec = kodek, Crf = crf, VideoBitrateK = bitHizi, Width = 1280, Height = 720, Fps = 30 };
            var profil = new ComplexityProfile { ReferenceBppf = referans, Measured = true };
            double[]? uclar = null;
            if (CodecModel.HasQualityScale(kodek))
            {
                var (min, max) = CodecModel.CrfRange(kodek);
                var capa = Math.Clamp((double)Gizli(c, "AnchorCrf", Kaynak(1920, 1080, 60, 60), taslak, profil)!, min, max);
                uclar = capa + aralik <= max ? [capa, capa + aralik] : [Math.Max(min, capa - aralik), capa];
                if (uclar[1] - uclar[0] < 1.0) uclar = null;
            }
            Yaz(new { tur = "capa", kodek, crf, bitHizi, referans, uclar });
        }
        return n;
    }
}
