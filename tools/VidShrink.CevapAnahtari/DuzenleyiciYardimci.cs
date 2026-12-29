using System.Reflection;
using VidShrink.Core;
using VidShrink.Core.Editing;

namespace VidShrink.CevapAnahtari;

internal static partial class Program
{
    private static readonly string[] SessizlikSayilari = { "0", "1.25", "-0.02", "3", "12.504", "1e1", "2.5E-1", "7.", "40", "41.7", "-3", "x", "" };

    private static readonly SilenceCutOptions[] SessizlikAyarlari =
    {
        new(), new() { Black = true }, new() { Silence = false, Black = true }, new() { Silence = false }, new() { ThresholdDb = -90, MinSeconds = 60 },
        new() { ThresholdDb = -5, PaddingStartSeconds = 0, PaddingEndSeconds = 0 }, new() { ThresholdDb = -90.1 }, new() { ThresholdDb = -4.9 }, new() { ThresholdDb = double.NaN },
        new() { MinSeconds = 0 }, new() { MinSeconds = 60.1 }, new() { MinSeconds = double.NaN }, new() { PaddingStartSeconds = -.1 }, new() { PaddingStartSeconds = 60.1 },
        new() { PaddingEndSeconds = -.1 }, new() { PaddingEndSeconds = 60 }, new() { PaddingEndSeconds = 60.1 }, new() { AudioTrack = -1 }, new() { AudioTrack = 3, ThresholdDb = -32.1256 }
    };

    private static object[] SessizlikYaz(SilenceCutOptions o) => new[] { o.Silence, o.Black, SayiYaz(o.ThresholdDb), SayiYaz(o.MinSeconds), SayiYaz(o.PaddingStartSeconds), SayiYaz(o.PaddingEndSeconds), o.AudioTrack };

    private static double[][] BosYaz(IEnumerable<IdleSpan> a) => a.Select(x => new[] { x.Start, x.End }).ToArray();

    private static IdleSpan[] BosKur(Random r) => Enumerable.Range(0, r.Next(7)).Select(_ =>
    {
        var a = Ondalik(r, -2, 42);
        return new IdleSpan(a, a + Sec(r, 0, .5, .2, Ondalik(r, -1, 9)));
    }).ToArray();

    private static object Ic(Type tur, string ad, params object[] girdi)
    {
        try { return tur.GetMethod(ad, BindingFlags.NonPublic | BindingFlags.Public | BindingFlags.Static)!.Invoke(null, girdi)!; }
        catch (TargetInvocationException e) when (e.InnerException is ArgumentException) { return "hata"; }
    }

    private static string SessizlikMetni(Random r)
    {
        var s = new System.Text.StringBuilder();
        for (var i = r.Next(9); i > 0; i--)
            s.Append(Sec(r, "[silencedetect @ 0x1] ", "", "x")).Append(Sec(r, "silence_start:", "silence_end:", "silence_start:", "silence_end:", "silence_", "silence_duration:"))
                .Append(Sec(r, " ", "", "  ", "\n")).Append(Sec(r, SessizlikSayilari)).Append(Sec(r, "\n", " | silence_duration: 2\n", "\r\n", " "));
        for (var i = r.Next(6); i > 0; i--)
            s.Append("black_start:").Append(Sec(r, "", " ")).Append(Sec(r, SessizlikSayilari)).Append(Sec(r, " ", " ", "  ", "")).Append(Sec(r, "black_end:", "black_end:", "black_en:")).Append(Sec(r, "", " ")).Append(Sec(r, SessizlikSayilari)).Append(Sec(r, " black_duration:1\n", "\n"));
        return s.ToString();
    }

    private static void SessizlikSatirlari(Random r, Action<object> yaz)
    {
        foreach (var o in SessizlikAyarlari)
            foreach (var yol in new[] { "C:/a.mp4", "" })
                yaz(new { tur = "sessizkomut", yol, o = SessizlikYaz(o), s = new[] { o.IsValid, Ya(() => SilenceCut.Arguments(yol, o)), SessizlikAyarlari.Select(o.SameScan) } });
        for (var i = 0; i < 400; i++)
        {
            var (metin, sure) = (SessizlikMetni(r), Sec(r, 0, 40, 41.7, Ondalik(r, 0, 60)));
            yaz(new { tur = "sessizoku", metin, sure, s = new object[] { BosYaz(SilenceCut.ParseSilence(metin, sure)), BosYaz(SilenceCut.ParseBlack(metin)) } });
        }
        foreach (var metin in new[] { "out_time_us=1500000", "out_time_ms=1500000", "out_time=00:00", "a\nout_time_us=7\nb", "out_time_us=7 \r\n", "out_time_us=7x", " out_time_us=7", "out_time_us=", "out_time_us=-5", "out_time_us=N/A\nout_time_us=9", "" })
            yaz(new { tur = "sessizilerleme", metin, s = new object?[] { SilenceCut.ParseProgress(metin) } });
        for (var i = 0; i < 400; i++)
        {
            var bos = BosKur(r);
            var sure = Sec(r, 40, 40, 0, -1, double.NaN, Ondalik(r, .1, 60));
            var o = new SilenceCutOptions { MinSeconds = Sec(r, .5, .5, .2, 3), PaddingStartSeconds = Sec(r, .1, 0, 1.5), PaddingEndSeconds = Sec(r, .1, 0, .7) };
            var plan = SilenceCut.Plan(bos, sure, o);
            var tik = SilenceCut.ToTicks(bos);
            var eylem = Enumerable.Range(0, r.Next(tik.Count + 2)).Select(_ => (IdleAction)r.Next(3)).ToArray();
            var (kes, hizli) = SilenceCut.Split(tik, eylem);
            yaz(new { tur = "sessizplan", bos = BosYaz(bos), sure = SayiYaz(sure), o = SessizlikYaz(o), eylem = eylem.Select(e => (int)e), s = new object[] { BosYaz(plan), Cift(tik.ToArray()), SilenceCut.Total(bos), Cift(kes.ToArray()), Cift(hizli.ToArray()) } });
        }
    }

    private static void SeritSatirlari(Random r, Action<object> yaz)
    {
        for (var i = 0; i < 400; i++)
        {
            var parcalar = Enumerable.Range(0, r.Next(1, 5)).Select(_ => HafifParca(r, new[] { 700_000L, 500_000L })).ToArray();
            var t = new EditTimeline(parcalar, null, null, null);
            var sn = Enumerable.Range(0, r.Next(30)).Select(_ => Sec(r, Ondalik(r, 0, 3), Ondalik(r, 0, 3), Ondalik(r, 0, 3), Ondalik(r, 0, 3), -1, double.NaN, double.PositiveInfinity, 1)).ToArray();
            var tik = TimelineStrip.SourceTicks(sn);
            var (a, k) = (Sec(r, 0L, r.NextInt64(t.Duration + 9), -50L), r.Next(2));
            var b = Sec(r, t.Duration, a + r.NextInt64(400_000), a + r.NextInt64(400_000), a - 1);
            var anahtar = TimelineStrip.Keyframes(t, tik, a, b, k);
            var (px, bosluk, en) = (Sec(r, .001, .0001, 0, -1, Ondalik(r, 0, .01)), Sec(r, 8, 40, 0, Ondalik(r, 0, 200)), Sec(r, 96, 0, -3, Ondalik(r, 0, 300)));
            var adim = Sec(r, 0L, -1L, 5_000 + r.NextInt64(200_000), 5_000 + r.NextInt64(200_000), 5_000 + r.NextInt64(200_000));
            var kaynaklar = new Dictionary<int, IReadOnlyList<long>> { [0] = tik, [1] = tik.Where((_, n) => n % 2 == 0).ToArray() };
            var hepsi = TimelineStrip.AllKeyframes(t, kaynaklar);
            var (imlec, pay) = (hepsi.Count > 0 && r.Next(2) == 0 ? hepsi[r.Next(hepsi.Count)] + r.Next(-3, 4) : r.NextInt64(t.Duration + 1), Sec(r, 0L, 2L, 5_000L));
            yaz(new
            {
                tur = "serit", c = Parcalar(parcalar), sn = sn.Select(SayiYaz), a, b, k, px, bosluk, en, adim, imlec, pay,
                s = new object?[]
                {
                    tik, anahtar, TimelineStrip.Thin(anahtar, px, bosluk), TimelineStrip.TileStep(px, en), TimelineStrip.Tiles(t, a, b, adim).Select(x => new[] { x.Time, x.SourceTime, x.Source }),
                    hepsi, TimelineStrip.NeighborKeyframe(hepsi, imlec, true, pay), TimelineStrip.NeighborKeyframe(hepsi, imlec, false, pay), TimelineStrip.OnKeyframe(t, kaynaklar, imlec, pay)
                }
            });
        }
    }

    private static void TepeSatirlari(Random r, Action<object> yaz)
    {
        yaz(new { tur = "tepekomut", yol = "C:/a.mp4", s = new[] { Ic(typeof(AudioPeaks), "Arguments", "C:/a.mp4") } });
        foreach (var metin in new[] { "Output file does not contain ANY stream", "Stream map '0:a' matches no streams.", "Invalid data", "" })
            yaz(new { tur = "tepeses", metin, s = new[] { Ic(typeof(AudioPeaks), "ReportsNoAudio", metin) } });
        for (var i = 0; i < 300; i++)
        {
            var tavan = Sec(r, 32768, 900, 1);
            var pcm = Enumerable.Range(0, Sec(r, 0, 1, 79, 80, 81, r.Next(1200))).Select(_ => (short)r.Next(-tavan, tavan)).ToArray();
            var p = AudioPeaks.FromPcm(pcm);
            var (a, ters, adet) = (Sec(r, 0L, -1L, r.NextInt64(40_000), r.NextInt64(40_000)), r.Next(2) == 0, Sec(r, 0, 1, 7, r.Next(1, 40)));
            var b = a + Sec(r, 0L, 1L, r.NextInt64(1, 40_000), r.NextInt64(1, 40_000), 5_000_000_000_000_000_000L);
            yaz(new
            {
                tur = "tepe", pcm, a, b, ters, adet,
                s = new object[] { Enumerable.Range(0, p.Count).Select(n => new[] { p[n].Min, p[n].Max }), p.SampleCount, p.Duration, p.Loudest, Ya(() => p.Slice(a, b, ters, adet).Select(x => new[] { x.Min, x.Max }).ToArray()) }
            });
        }
    }

    private static void BolmeSatirlari(Random r, Action<object> yaz)
    {
        for (var i = 0; i < 400; i++)
        {
            var (sure, kip) = (Sec(r, 0L, -1L, 240_000L, 1 + r.NextInt64(90_000_000), 1 + r.NextInt64(90_000_000), 1 + r.NextInt64(90_000_000)), (AutoSplitMode)r.Next(3));
            var deger = Sec(r, 1, 2, 3, 7, 1000, 1001, 0, -1, double.NaN, double.PositiveInfinity, 1e9, 1e-300, Ondalik(r, 0, 90), Ondalik(r, 0, 90), Ondalik(r, 0, 90), r.Next(1, 40), r.Next(1, 40));
            var bayt = Sec(r, 0L, -1L, 1L, r.NextInt64(1, 900_000_000), r.NextInt64(1, 900_000_000), r.NextInt64(1, 900_000_000));
            yaz(new { tur = "bolme", sure, kip = (int)kip, deger = SayiYaz(deger), bayt, s = new[] { Ya(() => AutoSplit.Boundaries(sure, kip, deger, bayt)) } });
        }
        for (var i = 0; i < 200; i++)
        {
            var (ses, siyah, sahne) = (BosKur(r), BosKur(r), Enumerable.Range(0, r.Next(4)).Select(_ => Sec(r, 0, 1, 3725.0004, 90_000.5, Ondalik(r, 0, 50))).ToArray());
            var girdiler = AuditReport.Build(r.Next(5) == 0 ? null : new SilenceScan(ses, siyah, SilenceCutOptions.Default), sahne);
            yaz(new
            {
                tur = "denetim", dolu = girdiler.Any(g => g.Kind != AuditKind.Scene), ses = BosYaz(ses), siyah = BosYaz(siyah), sahne,
                s = new object[] { girdiler.Select(g => new object?[] { (int)g.Kind, g.Start, g.End }), AuditReport.Text(girdiler, k => "ad" + (int)k).Replace("\r\n", "\n") }
            });
        }
    }

    private static MediaInfo BoyBilgisi(Random r) => Kaynak(Sec(r, 1920, 1080, 641, 1, 0, 4096, r.Next(1, 8000)), Sec(r, 1080, 1920, 361, 1, 0, 540, 541, r.Next(1, 8000)), Sec(r, 30, 23.976, 0, -1), 5) with
    {
        ParNum = Sec(r, 1, 1, 64, 0), ParDen = Sec(r, 1, 45, 0), BitDepth = Sec(r, 8, 8, 8, 10), VideoCodec = Sec(r, "h264", "h264", "HEVC", "av1", "vp9", "ProRes", "dnxhd", "cfhd", "ffv1", "mpeg4")
    };

    private static void AraKlipSatirlari(Random r, Action<object> yaz)
    {
        for (var i = 0; i < 300; i++)
        {
            var m = r.Next(12) == 0 ? null : BoyBilgisi(r);
            var sn = Sec(r, .5, 60, 61, .1, 2.345, 2.355, double.NaN, double.PositiveInfinity, Ondalik(r, 0, 61));
            var (fw, fh) = StillClip.Frame(m);
            var (iw, ih) = StillClip.ImageFrame(m);
            yaz(new
            {
                tur = "araklip", m = m is null ? null : BilgiYaz(m), sn = SayiYaz(sn),
                s = new object[] { new[] { fw, fh }, StillClip.Rate(m), StillClip.ClampSeconds(sn), new[] { iw, ih }, m is not null && ProxyMedia.IsHeavy(m), m is null ? 0 : Ya(() => { var (w, h) = ProxyMedia.Size(m.Width, m.Height); return new[] { w, h }; }) }
            });
        }
        for (var i = 0; i < 300; i++)
        {
            var (h, s, l) = (Sec(r, 0, 360, -30, 60, double.NaN, Ondalik(r, -800, 800), Ondalik(r, 0, 360)), Sec(r, 0, 1, 1.5, double.NaN, Ondalik(r, 0, 1), Ondalik(r, 0, 1)), Sec(r, 0, 1, .5, -1, Ondalik(r, 0, 1), Ondalik(r, 0, 1)));
            var yazi = Sec(r, "", " #12aBef ", "##ffffff", "12345", "#1234567", "gg0000", "#000000", "#808080", "# 12345", "+12345", $"#{r.Next(0x1000000):x6}", $"#{r.Next(0x1000000):X6}", $"{r.Next(0x1000000):X6}");
            var olur = StillClip.TryHsl(yazi, out var hh, out var ss, out var ll);
            yaz(new { tur = "renk", hsl = new[] { SayiYaz(h), SayiYaz(s), SayiYaz(l) }, yazi, s = new object?[] { StillClip.FromHsl(h, s, l), StillClip.TryColor(yazi, out var c) ? c : null, olur ? new[] { hh, ss, ll } : null } });
        }
        for (var i = 0; i < 60; i++)
        {
            var (w, h, fps, sn, renk) = (r.Next(1, 4000), r.Next(-1, 3000), Sec(r, 30, 29.97, 23.976023976, .4, 2.5), Ondalik(r, -1, 60), Sec(r, "#FFFFFF", "000000", "yok"));
            yaz(new
            {
                tur = "araklipkomut", w, h, fps, sn, renk,
                s = new[]
                {
                    StillClip.FromImage("C:/r.png", "o.mp4", w, h, fps, sn), Ya(() => StillClip.FromColor(renk, "o.mp4", w, h, fps, sn)), StillClip.GrabFrame("C:/v.mp4", sn, "k.png"),
                    Ya(() => ProxyMedia.Arguments("C:/v.mp4", "p.mp4", w, h)), Ya(() => ProxyMedia.Arguments(Sec(r, "", "a"), "", w, h))
                }
            });
        }
    }

    private static void SlaytSatirlari(Random r, Action<object> yaz)
    {
        for (var i = 0; i < 300; i++)
        {
            var (muzik, n, sn, gecis, fps) = (Sec(r, 0, -1, double.NaN, 30, Ondalik(r, 0, 400)), r.Next(-1, 9), Sec(r, 3, .5, double.NaN, 70, Ondalik(r, .1, 9)), Sec(r, 0, 1, -1, double.NaN, .1, 8, Ondalik(r, 0, 6)), Sec(r, 30, 0, double.NaN, 29.97, 23.976, 60));
            var p = Slideshow.Plan(n, sn, gecis, fps);
            yaz(new { tur = "slayt", muzik = SayiYaz(muzik), n, sn = SayiYaz(sn), gecis = SayiYaz(gecis), fps = SayiYaz(fps), s = new object[] { Slideshow.FitSeconds(muzik, n), p.Seconds, p.TransitionSeconds } });
        }
        var adlar = new[] { "b.png", "B.PNG", "a.jpg", "İ.jpeg", "i.bmp", "ı.tif", "I.tiff", "z.webp", "z.gif", "a10.png", "a_.png", "a2.png", "ab.png", "yok" };
        for (var i = 0; i < 60; i++)
        {
            var yollar = Enumerable.Range(0, r.Next(12)).Select(_ => Sec(r, @"C:\r\", @"C:\R\", @"D:\x\") + Sec(r, adlar)).ToArray();
            yaz(new { tur = "slaytsira", yollar, s = new object[] { Slideshow.Order(yollar) } });
        }
        var yuzler = new[] { "Arial (TrueType)", "Arial Bold (TrueType)", "ARIAL Kalın İtalik (TrueType)", "Arial Narrow (TrueType)", "Cambria & Cambria Math (TrueType)", "Cambria Bold", "Segoe UI Italic (OpenType) x", " (TrueType)", "Arial  Bold (x)", "İnce İTALİK (x)", "Arialx" };
        for (var i = 0; i < 120; i++)
        {
            var aile = Enumerable.Range(0, r.Next(4)).Select(_ => Sec(r, " Arial ", "arial", "Cambria Math", "cambria", "Segoe UI", "İnce", "", "Arial Narrow")).ToArray();
            var kurulu = Enumerable.Range(0, r.Next(9)).Select(_ => new KeyValuePair<string, string>(Sec(r, yuzler), Sec(r, "a.ttf", "A.TTF", "b.ttf", "c.ttc", "d.otf"))).ToArray();
            yaz(new { tur = "yazitipi", aile, kurulu = kurulu.Select(k => new[] { k.Key, k.Value }), s = new object[] { TextFonts.FilesFor(aile, kurulu) } });
        }
    }

    private static object[] IzYaz(RemuxTrack t) => new object?[] { t.Index, t.Kind, t.Language, t.Title, t.IsDefault, t.OffsetMs, t.Rotation, t.Source }!;

    private static void PaketSatirlari(Random r, Action<object> yaz)
    {
        for (var i = 0; i < 500; i++)
        {
            var izler = Enumerable.Range(0, r.Next(15) == 0 ? 0 : r.Next(1, 6)).Select(n =>
            {
                var tur = Sec(r, StreamKind.Video, StreamKind.Audio, StreamKind.Audio, StreamKind.Subtitle, StreamKind.Attachment);
                return new RemuxTrack(n, tur, Sec(r, null, null, "tur", " ENG ", "deu", r.Next(8) == 0 ? "tr" : "fra"), Sec(r, null, "", "Ad 'x'"), r.Next(2) == 0, Sec(r, 0L, 0L, 0L, 1500L, -250L, 1L),
                    tur == StreamKind.Video || r.Next(40) == 0 ? Sec<int?>(r, null, 0, 90, 180, 270, r.Next(6) == 0 ? 45 : 90) : null, Sec(r, null, null, @"C:\V\A.mp4", @"C:\v\b.mka"));
            }).ToArray();
            var istek = new RemuxRequest(@"C:\v\a.mp4", Sec(r, "o.mp4", "o.M4V", "o.mkv", "o.mkv", "o.mov", "o"), izler, Sec(r, null, null, "Baş", ""), Sec(r, null, null, null, "k.png", "k.JPG", "k.jpeg", "k.webp"));
            yaz(new
            {
                tur = "paket", istek.Output, istek.FileTitle, istek.Cover, izler = izler.Select(IzYaz),
                s = new[] { Ya(() => Remux.Arguments(istek)), Remux.CarriesCover(istek.Output), izler.Length == 0 ? new string[0] : Remux.ExtractArguments(istek.Source, izler[0], "c.mkv") }
            });
        }
        foreach (var k in new[] { "aac", "ALAC", "mp3", "opus", "vorbis", "flac", "ac3", "eac3", "pcm_s16le", "PCM_x", "subrip", "ass", "ssa", "webvtt", "hdmv_pgs_subtitle", "mov_text", "h264", "" })
            yaz(new { tur = "paketuzanti", k, s = new[] { Remux.ExtractExtension(k) } });
        foreach (var k in new[] { "tur", "TUR", "tr", "turk", "t1r", "çok", "" })
            yaz(new { tur = "paketdil", k, s = new object[] { Remux.IsLanguage(k) } });
        for (var i = 0; i < 40; i++)
        {
            var m = AktarmaBilgisi(r, "C:/a.mp4");
            if (i % 5 == 0) m = m with { Streams = m.Streams.Append(Akis(9, StreamKind.Data, "bin_data")).ToArray() };
            yaz(new { tur = "paketiz", m = BilgiYaz(m), s = new object[] { Remux.TracksOf(m).Select(IzYaz) } });
        }
        foreach (var (yol, tik, boy) in new[] { ("C:/a.mp4", 0L, 90), ("C:/a.mp4", -5L, 90), ("a", 1_234_567L, 1), ("", 0L, 90), ("a", 0L, 0), ("a", 240_000L, -1) })
            yaz(new { tur = "kucukresim", yol, tik, boy, s = new[] { yol.Length == 0 || boy <= 0 ? "hata" : Ya(() => FfmpegThumbnailSource.Arguments(yol, tik, boy)) } });
    }

    private static EditClip EksiSifirsiz(EditClip c)
    {
        var e = c.Effects with { LutMix = 100 };
        foreach (var p in EtkiAlanlari)
            if (p.GetValue(e) is 0.0) p.SetValue(e, 0.0);
        return c with { Effects = e };
    }

    private static void OnKlipSatirlari(Random r, Action<object> yaz)
    {
        for (var i = 0; i < 600; i++)
        {
            var parcalar = Enumerable.Range(0, r.Next(1, 6)).Select(_ => r.Next(3) > 0 ? HafifParca(r, new[] { 700_000L, 500_000L, 300_000L })
                : EksiSifirsiz(ParcaKur(r))).ToArray();
            var katlar = Enumerable.Range(0, r.Next(5)).Select(_ => KatKur(r, false)).ToArray();
            var t = new EditTimeline(parcalar, null, null, null, default, katlar);
            var bilgiler = Enumerable.Range(0, 3).Select(k => AktarmaBilgisi(r, $"C:/k{k}.mp4")).ToArray();
            var yollar = bilgiler.Select(b => b.FilePath).ToArray();
            var (en, boy, fps, ses, iz, cikti) = (Sec(r, 1920, 640, 1080), Sec(r, 1080, 360, 1920), Sec(r, 30, 29.97, 0, 23.976, 60), r.Next(3) > 0, Sec(r, 0, 0, 1, 2), r.Next(20) == 0 ? "" : "o.mkv");
            var gecis = TransitionPreview.Pending(t);
            var kat = LayerPreview.Pending(t);
            var n = gecis.Count > 0 && r.Next(6) > 0 ? gecis[r.Next(gecis.Count)] : r.Next(parcalar.Length + 1);
            var ac = kat.Count > 0 && r.Next(6) > 0 ? kat[r.Next(kat.Count)] : new LayerSpan(r.Next(parcalar.Length + 1), Sec(r, 0L, 0L, -1L, 5L), Sec(r, 5L, 24_000L, 90_000_000_000L));
            yaz(new
            {
                tur = "onklip", c = Parcalar(parcalar), l = katlar.Select(KatYaz), m = bilgiler.Select(BilgiYaz), en, boy, fps, ses, iz, cikti, n, ac = new[] { ac.Clip, ac.From, ac.To },
                s = new[]
                {
                    gecis, kat.Select(x => new[] { x.Clip, x.From, x.To }), Ya(() => TransitionPreview.Arguments(t, n, yollar, bilgiler, (en, boy), fps, ses, iz, cikti)),
                    Ya(() => LayerPreview.Arguments(t, ac, yollar, bilgiler, (en, boy), fps, ses, iz, cikti))
                }
            });
        }
    }

    private static int DuzenleyiciYardimci(string yol)
    {
        using var y = Yazar(yol);
        var r = new Random(7331);
        var adet = 0;
        void Yaz(object o) { Satir(y, o); adet++; }
        SessizlikSatirlari(r, Yaz);
        SeritSatirlari(r, Yaz);
        TepeSatirlari(r, Yaz);
        BolmeSatirlari(r, Yaz);
        AraKlipSatirlari(r, Yaz);
        SlaytSatirlari(r, Yaz);
        PaketSatirlari(r, Yaz);
        OnKlipSatirlari(r, Yaz);
        return adet;
    }
}
