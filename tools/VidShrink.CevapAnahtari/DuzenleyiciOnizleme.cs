using VidShrink.Core.Editing;

namespace VidShrink.CevapAnahtari;

internal static partial class Program
{
    private const int OnizlemeSayisi = 500;
    private const int AssSayisi = 500;

    private static readonly string[][] OnizlemeYollari =
    {
        new[] { @"C:\Video\a.mp4", "D:/İğne 'x', [b]; %5%.mkv", "c.mov" }, new[] { "a", "b", "c" },
        new[] { "a", "b", "c" }, new[] { "a", "", "c" }, new[] { "a", "b" }, Array.Empty<string>()
    };

    private static EdlPatch[] Yamalar(Random r, EditTimeline t) => Enumerable.Range(0, r.Next(4)).Select(_ =>
    {
        var n = r.Next(t.Clips.Count + 1);
        var boy = n < t.Clips.Count ? t.Clips[n].TimelineLength : 1000;
        var a = Sec(r, 0L, r.NextInt64(boy + 1), r.NextInt64(boy + 1), -1L);
        return new EdlPatch(n, a, Sec(r, boy, a, a + r.NextInt64(boy / 2 + 2), a + r.NextInt64(boy / 2 + 2)), Sec(r, "y1.mkv", "yama ö.mkv", "y3.mkv", ""));
    }).ToArray();

    private static object AssYaz(Func<string> yaz) => Ya(yaz);

    private static object OnizlemeSonucu(EdlPreview p, long[] zt, long[] ze, double[] sn, int w, int h, int pn, int pd, TextLayer[] yazilar)
    {
        var g = new EditLook(p, w, h, pn, pd);
        return new
        {
            parca = p.Parts.Select(x => new object?[] { x.TimelineStart, x.TimelineEnd, x.EdlStart, x.EdlEnd, x.Head, x.Tail, x.Blend, x.Ratio, x.HeadConsumed, x.TailConsumed, x.SourceFrom, x.Clip.Source }),
            uri = p.Uri, belge = p.Document, sure = new[] { p.TimelineDuration, p.EdlDuration }, gecisli = p.HasBlends,
            edl = zt.Select(z => Ya(() => p.ToEdl(z))), cizelge = ze.Select(z => Ya(() => p.ToTimeline(z))),
            pt = zt.Select(z => Ya(() => p.PartAtTimeline(z).Index)), pe = ze.Select(z => Ya(() => p.PartAtEdl(z).Index)), ps = sn.Select(z => Ya(() => p.PartAtSeconds(z).Index)),
            zaman = p.Parts.Select(ClipFilters.PartTime), bicim = p.Parts.Select(g.Geometry), tuval = Boy(g.Canvas), video = g.TimedVideo, ses = g.TimedAudio,
            ass = AssYaz(() => AssWriter.WritePreview(yazilar, w, h, p))
        };
    }

    private static int DuzenleyiciOnizleme(string yol)
    {
        using var y = Yazar(yol);
        var r = new Random(9127);
        var adet = 0;
        void Yaz(object o) { Satir(y, o); adet++; }

        for (var i = 0; i < OnizlemeSayisi; i++)
        {
            var parcalar = Enumerable.Range(0, r.Next(12) == 0 ? 0 : r.Next(1, 5))
                .Select(_ => r.Next(3) == 0 ? ParcaKur(r) : HafifParca(r, new[] { 700_000L, 500_000L, 300_000L })).ToArray();
            var kare = Sec(r, default, new EditFrame(16, 9), new EditFrame(9, 16));
            var t = new EditTimeline(parcalar, null, null, null, kare);
            var yollar = r.Next(8) == 0 ? Sec(r, OnizlemeYollari) : OnizlemeYollari[r.Next(2)];
            var gecis = Enumerable.Range(0, parcalar.Length + 2).Where(_ => r.Next(3) > 0).ToDictionary(k => k, k => Sec(r, "g.mkv", "geçiş.mkv", "g2.mkv", ""));
            var yama = r.Next(2) == 0 ? Yamalar(r, t) : Array.Empty<EdlPatch>();
            var (w, h) = (Sec(r, 0, 1, 1920, 1280, r.Next(2, 4000)), Sec(r, 0, 1080, 720, r.Next(2, 2300)));
            var (pn, pd) = Sec(r, (1, 1), (1, 1), (0, 0), (64, 45));
            var yazilar = Enumerable.Range(0, r.Next(3)).Select(_ => YaziKur(r, false)).ToArray();
            EdlPreview? p = null;
            var kuruldu = Ya(() => { p = new EdlPreview(yollar, t, gecis, yama); return true; });
            var (ts, es) = (p?.TimelineDuration ?? 0, p?.EdlDuration ?? 0);
            var zt = new[] { -1, 0, ts, ts + 1, Math.Max(0, ts - 1) }.Concat(p?.Parts.SelectMany(x => new[] { x.TimelineStart, x.TimelineEnd - 1, x.TimelineStart + r.NextInt64(x.TimelineLength) }) ?? Array.Empty<long>()).ToArray();
            var ze = new[] { -1, 0, es, es + 1 }.Concat(p?.Parts.SelectMany(x => new[] { x.EdlStart, x.EdlEnd - 1, x.EdlStart + r.NextInt64(x.EdlLength) }) ?? Array.Empty<long>()).ToArray();
            var sn = new[] { double.NaN, double.PositiveInfinity, -3, es / 240_000.0 + 5, Ondalik(r, 0, 8), Ondalik(r, 0, 3) };
            Yaz(new
            {
                tur = "onizleme", yollar, c = Parcalar(t.Clips), f = new[] { kare.Num, kare.Den }, gecis = gecis.Select(k => new object[] { k.Key, k.Value }),
                yama = yama.Select(k => new object[] { k.Clip, k.From, k.To, k.Path }), w, h, pn, pd, t = yazilar.Select(YaziYaz), zt, ze, sn = sn.Select(SayiYaz),
                s = p is null ? kuruldu : OnizlemeSonucu(p, zt, ze, sn, w, h, pn, pd, yazilar)
            });
        }

        for (var i = 0; i < AssSayisi; i++)
        {
            var yazilar = Enumerable.Range(0, r.Next(1, 4)).Select(_ => YaziKur(r, false) with { Text = Sec(r, Yazilar.Append(@"a\N{b}\").Append("x\ry\n\r\nz").Append("שלום").Append("سلام 1").ToArray()), FontName = Sec(r, "Arial", " Yazı, Tipi ") }).ToArray();
            var (w, h) = (Sec(r, 1920, 1080, 0, r.Next(1, 4000)), Sec(r, 1080, 1920, r.Next(1, 40), r.Next(1, 2300)));
            Yaz(new { tur = "ass", t = yazilar.Select(YaziYaz), w, h, s = AssYaz(() => AssWriter.Write(yazilar, w, h)) });
        }

        for (var i = 0; i < 300; i++)
        {
            var z = Sec(r, r.NextInt64(-5000, 5000), r.NextInt64(400_000_000), r.NextInt64(4_000_000_000));
            var renk = (uint)r.Next(0x1000000);
            Yaz(new { tur = "an", z, renk, s = new[] { AssWriter.Timestamp(z), EdlPreview.Seconds(z), AssWriter.Color(renk) } });
        }

        return adet;
    }
}
