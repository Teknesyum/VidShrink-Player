using VidShrink.Core.Editing;

namespace VidShrink.CevapAnahtari;

internal static partial class Program
{
    private const int CizelgeParcaSayisi = 1500;
    private const int CizelgeAkisSayisi = 400;
    private const int CizelgeSayiSayisi = 600;

    private static double CizelgeHizi(Random r) => (r.Next(4) == 0 ? -1 : 1) * (r.Next(6) switch
    {
        0 => Sec(r, 0.0, 0.004, 0.005, 0.01, 0.015, 1.005, 2.675, 99.994, 99.995, 100.0, 100.004, 100.005, 250.0),
        1 => Sec(r, 0.25, 0.5, 0.75, 1.0, 1.25, 1.5, 2.0, 3.0, 4.0, 8.0, 16.0),
        2 => r.Next(1, 10001) / 100.0,
        3 => r.Next(1, 100001) / 1000.0,
        4 => 0.01 + r.NextDouble() * 0.3,
        _ => r.NextDouble() * 8
    });

    private static object? DeneCizelge(Func<object?> is_)
    {
        try { return is_(); }
        catch (ArgumentOutOfRangeException) { return "hata"; }
    }

    private static object[] Durum(EditTimeline t) => t.Clips
        .Select(c => (object)new object[] { c.Source, c.SourceStart, c.SourceEnd, (long)(c.Speed * 100), c.Reversed, c.TimelineLength }).ToArray();

    private static int Cizelge(string yol)
    {
        using var y = Yazar(yol);
        var r = new Random(211);
        var n = 0;
        void Yaz(object o) { Satir(y, o); n++; }

        for (var i = 0; i < CizelgeSayiSayisi; i++)
        {
            var s = i % 3 == 0 ? r.NextInt64(-100, 2_000_000_000) / 480_000.0 : (r.NextDouble() - 0.05) * 20_000;
            Yaz(new { tur = "saniye", girdi = s, tick = EditTime.FromSeconds(s), geri = EditTime.ToSeconds(EditTime.FromSeconds(s)) });
        }

        for (var i = 0; i < CizelgeParcaSayisi; i++)
        {
            var bas = r.Next(3) == 0 ? 0 : r.NextInt64(0, 100_000_000);
            var uzun = r.Next(3) switch { 0 => r.NextInt64(1, 40), 1 => r.NextInt64(1, 30_000), _ => r.NextInt64(1, 2_000_000_000) };
            var hiz = r.Next(1, r.Next(2) == 0 ? 301 : 10001);
            var c = new EditClip(bas, bas + uzun, hiz / 100m, r.Next(2) == 0);
            var u = c.TimelineLength;
            var anlar = new[] { -1, 0, 1, u / 2, u - 1, u, r.NextInt64(0, u), r.NextInt64(0, u), r.NextInt64(0, u) };
            var kaynaklar = new[] { bas - 1, bas, bas + 1, bas + uzun - 1, bas + uzun, bas + r.NextInt64(0, uzun), bas + r.NextInt64(0, uzun) };
            Yaz(new
            {
                tur = "parca", bas, son = bas + uzun, hiz, ters = c.Reversed, uzunluk = u,
                anlar = anlar.Select(a => new[] { a, DeneCizelge(() => c.ToSource(a)) }).ToArray(),
                kaynaklar = kaynaklar.Select(k => new[] { k, DeneCizelge(() => c.ToOffset(k)) }).ToArray()
            });
        }

        for (var i = 0; i < CizelgeAkisSayisi; i++)
        {
            var kisa = r.Next(3) == 0;
            long Sureler() => kisa ? r.NextInt64(1, 60) : r.NextInt64(1, 500_000_000);
            var ilk = Sureler();
            var t = EditTimeline.FromSource(ilk);
            var adimlar = new List<object>();
            for (var k = 0; k < 24; k++)
            {
                var sira = r.Next(0, t.Clips.Count + 1);
                var an = r.Next(8) == 0 ? Sec(r, -1L, 0L, t.Duration, t.Duration + 1)
                    : r.Next(5) == 0 ? t.ClipStart(sira) : r.NextInt64(0, t.Duration + 1);
                string ad;
                object?[] girdi;
                object? sonuc;
                switch (r.Next(12))
                {
                    case < 4:
                        ad = "bol"; girdi = new object?[] { an };
                        sonuc = DeneCizelge(() => t.Split(an));
                        break;
                    case 4 or 5:
                        var hiz = CizelgeHizi(r);
                        ad = "hiz"; girdi = new object?[] { sira, hiz };
                        sonuc = DeneCizelge(() => t.SetSpeed(sira, (decimal)hiz));
                        break;
                    case 6 or 7:
                        var basi = r.Next(2) == 0;
                        var aralik = sira < t.Clips.Count ? t.TrimEdgeRange(sira, basi) : (Min: 0L, Max: 10L);
                        var kenar = r.Next(6) switch
                        {
                            0 => aralik.Min - 1, 1 => aralik.Min, 2 => aralik.Max, 3 => aralik.Max + 1,
                            _ => aralik.Max <= aralik.Min ? aralik.Min : r.NextInt64(aralik.Min, aralik.Max + 1)
                        };
                        ad = "kirp"; girdi = new object?[] { sira, basi, kenar };
                        sonuc = DeneCizelge(() => t.TrimEdge(sira, basi, kenar));
                        break;
                    case 8:
                        var hedef = r.Next(0, t.Clips.Count + 1);
                        ad = "tasi"; girdi = new object?[] { sira, hedef };
                        sonuc = DeneCizelge(() => t.Move(sira, hedef));
                        break;
                    case 9 when r.Next(2) == 0:
                        ad = "sil"; girdi = new object?[] { sira };
                        sonuc = DeneCizelge(() => { t.Delete(sira); return true; });
                        break;
                    case 9:
                        var ek = r.Next(6) == 0 ? 0 : Sureler();
                        ad = "ekle"; girdi = new object?[] { ek };
                        sonuc = DeneCizelge(() => t.AddSource(ek));
                        break;
                    case 10:
                        ad = "geri"; girdi = Array.Empty<object?>(); sonuc = t.Undo();
                        break;
                    default:
                        ad = "ileri"; girdi = Array.Empty<object?>(); sonuc = t.Redo();
                        break;
                }

                var bak = t.Duration > 0 ? r.NextInt64(0, t.Duration) : 0;
                var kaynak = r.Next(0, t.ExtraSources.Count + 1);
                var tik = r.NextInt64(0, t.DurationOf(kaynak)!.Value);
                adimlar.Add(new
                {
                    ad, girdi, sonuc, durum = Durum(t), sure = t.Duration, geri = t.CanUndo, ileri = t.CanRedo,
                    bak, kaynagi = DeneCizelge(() => t.ToSource(bak)), kaynak, tik, cizelgede = t.ToTimeline(tik, kaynak)
                });
            }

            Yaz(new { tur = "akis", ilk, adimlar });
        }

        return n;
    }
}
