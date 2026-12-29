using System.Collections;
using System.Globalization;
using System.Reflection;
using VidShrink.Core.Editing;

namespace VidShrink.CevapAnahtari;

internal static partial class Program
{
    private const int EtkiSayisi = 500;
    private const int IzSayisi = 150;
    private const int ParcaSayisi = 250;
    private const int KareSayisi = 150;

    private static readonly PropertyInfo[] EtkiAlanlari =
        typeof(ClipEffects).GetProperties(BindingFlags.Public | BindingFlags.Instance).Where(p => p.CanWrite).ToArray();

    private static readonly double[] KabaSayilar = { 0, -1, 1, 0.5, 0.1234567, 1e9, -1e9, double.NaN, double.PositiveInfinity, double.NegativeInfinity };

    private static object SayiYaz(double d) => double.IsFinite(d) ? d : d.ToString(CultureInfo.InvariantCulture);

    private static object[] AnahtarYaz(object k) => k switch
    {
        VolumeKey v => new[] { v.Offset, SayiYaz(v.Db), (int)v.Ease },
        CropKey c => new[] { c.Offset, SayiYaz(c.Left), SayiYaz(c.Top), SayiYaz(c.Right), SayiYaz(c.Bottom), (int)c.Ease },
        TransformKey t => new[] { t.Offset, SayiYaz(t.Scale), SayiYaz(t.OffsetX), SayiYaz(t.OffsetY), SayiYaz(t.Angle), (int)t.Ease },
        _ => throw new NotSupportedException()
    };

    private static object[] IzYaz(IEnumerable iz) => iz.Cast<object>().Select(AnahtarYaz).ToArray<object>();

    private static Dictionary<string, object?> EtkiYaz(ClipEffects e)
    {
        var o = new Dictionary<string, object?>();
        foreach (var p in EtkiAlanlari)
        {
            var d = p.GetValue(e);
            if (Equals(d, p.GetValue(ClipEffects.None)) && !(d is double sifir && sifir == 0 && double.IsNegative(sifir))) continue;
            o[p.Name] = d switch { double x => SayiYaz(x), string s => s, IEnumerable iz => IzYaz(iz), _ => d };
        }
        return o;
    }

    private static object? ParcaYaz(EditClip? c) => c is null ? null : new object?[]
    {
        c.SourceStart, c.SourceEnd, (long)(c.Speed * 100), c.Reversed, EtkiYaz(c.Effects), c.Source, c.Label, c.Group,
        c.Transition is { } t ? new object[] { (int)t.Kind, t.Duration } : null, c.Smooth
    };

    private static double Ondalik(Random r, double alt, double ust) => Math.Round(alt + r.NextDouble() * (ust - alt), r.Next(1, 9));

    private static KeyframeEase Yumusak(Random r) => (KeyframeEase)r.Next(Enum.GetValues<KeyframeEase>().Length);

    private static long Konum(Random r) => Sec(r, 0L, 0L, -500L, 240_000L, r.NextInt64(2_400_000), r.NextInt64(2_400_000), r.NextInt64(2_400_000));

    private static VolumeKey SesAnahtari(Random r) => new(Konum(r), Ondalik(r, -70, 30), Yumusak(r));

    private static CropKey KirpmaAnahtari(Random r) => new(Konum(r), Ondalik(r, 0, .5), Ondalik(r, 0, .5), Ondalik(r, 0, .5), Ondalik(r, 0, .5), Yumusak(r));

    private static TransformKey DonusumAnahtari(Random r) => new(Konum(r), Sec(r, 1, Ondalik(r, .05, 5)), Sec(r, 0, Ondalik(r, -.6, .6)), Sec(r, 0, Ondalik(r, -.6, .6)), Sec(r, 0, Ondalik(r, -400, 400)), Yumusak(r));

    private static T[] Coklu<T>(Random r, Func<Random, T> kur) => Enumerable.Range(0, Sec(r, 0, 1, 2, 3, 5)).Select(_ => kur(r)).ToArray();

    private static object? AlanDegeri(Random r, PropertyInfo p, bool kaba)
    {
        var ad = p.Name;
        if (p.PropertyType == typeof(bool)) return true;
        if (ad == "Rotation") return Sec(r, 90, 180, 270, -90, 450, 45, 720);
        if (ad == "Temperature") return Sec(r, 1000, 4000, 9000, 40000, 100, 90000, r.Next(1000, 12000));
        if (ad is "FitNum" or "FitDen") return Sec(r, 0, 1, 1, 4, 9, 16, 21, -3, r.Next(1, 40));
        if (ad == "LutMix") return Sec(r, 0, 100, 100, 50, -5, 140);
        if (p.PropertyType == typeof(int)) return Sec(r, 0, 359, 360, -30, r.Next(-800, 800), r.Next(360));
        if (p.PropertyType == typeof(long)) return Sec(r, -10L, 24_000L, 240_000L, r.NextInt64(1_500_000));
        if (ad == "PadColor") return Sec(r, "ffffff", "#12AbEf", "12345", "", "zzzzzz", "FF8800", " 00ff00 ");
        if (ad == "Lut") return Sec(r, "C:/lut/a.cube", @"D:\Renk\İğne 'x', [b];.cube", "", "  ");
        if (ad == "VolumeKeys") return new KeyframeTrack<VolumeKey>(Coklu(r, SesAnahtari));
        if (ad == "CropKeys") return new KeyframeTrack<CropKey>(Coklu(r, KirpmaAnahtari));
        if (ad == "TransformKeys") return new KeyframeTrack<TransformKey>(Coklu(r, DonusumAnahtari));
        if (kaba && r.Next(4) == 0) return Sec(r, KabaSayilar);
        if (ad.EndsWith("Db")) return ad == "VolumeDb" ? Ondalik(r, -70, 30) : Ondalik(r, -15, 15);
        if (ad == "Angle") return Sec(r, 90, 180, -180, Ondalik(r, -400, 400));
        if (ad == "Scale") return Ondalik(r, 0.05, 5);
        if (ad == "BlurSigma") return Ondalik(r, 0, 60);
        if (ad.StartsWith("Crop")) return Ondalik(r, 0, 0.6);
        if (ad is "Contrast" or "Saturation" || ad.StartsWith("MatchGain")) return Ondalik(r, 0, 5);
        if (ad is "BlurX" or "BlurY" or "BlurWidth" or "BlurHeight" || ad.StartsWith("Curve")) return Ondalik(r, 0, 1);
        return Ondalik(r, -1.2, 1.2);
    }

    private static ClipEffects EtkiKur(Random r, bool kaba)
    {
        var e = new ClipEffects();
        var oran = Sec(r, 0.03, 0.1, 0.3, 0.7);
        foreach (var p in EtkiAlanlari)
            if (r.NextDouble() < oran) p.SetValue(e, AlanDegeri(r, p, kaba));
        return e;
    }

    private static string Bayraklar(ClipEffects e) => string.Concat(new[]
    {
        e.HasBlur, e.HasBlurRegion, e.HasTransform, e.HasKeyframes, e.HasMovingCrop, e.HasMovingTransform, e.HasLut, e.HasFit, e.HasEqualizer,
        e.HasCleanup, e.HasCrop, e.HasGeometry, e.HasAudio, e.HasCurves, e.HasWheels, e.HasGrade, e.HasMatch, e.HasColor, e.IsNeutral
    }.Select(b => b ? '1' : '0'));

    private static int[]? Boy((int Width, int Height)? b) => b is { } v ? new[] { v.Width, v.Height } : null;

    private static int[] Kutu((int X, int Y, int Width, int Height) k) => new[] { k.X, k.Y, k.Width, k.Height };

    private static object? Yansit(EditClip c, string ad, params object[] girdi)
    {
        try { return typeof(EditClip).GetMethod(ad, BindingFlags.NonPublic | BindingFlags.Instance)!.Invoke(c, girdi); }
        catch (TargetInvocationException e) when (e.InnerException is ArgumentException) { return null; }
    }

    private static T? Dene<T>(Func<T> kur) where T : class
    {
        try { return kur(); }
        catch (ArgumentException) { return null; }
    }

    private static object[] Parcalar(object? p) => ((IEnumerable<EditClip>)p!).Select(c => ParcaYaz(c)!).ToArray();

    private static decimal Hiz(Random r) => Sec(r, 1m, 1m, 2m, 0.5m, 0.01m, 100m, 1.37m, 0.33m, 0.03m, 0.07m, r.Next(1, 1000) / 100m);

    private static EditClip ParcaKur(Random r)
    {
        var bas = r.NextInt64(5_000_000);
        var c = new EditClip(bas, bas + Sec(r, 1L, 7L, 30_000L, 240_000L, 1 + r.NextInt64(4_000_000)), Hiz(r), r.Next(2) == 0)
        {
            Source = r.Next(3), Label = Sec(r, null, "  ad ", "İğne", " "), Group = Sec<int?>(r, null, 4), Smooth = r.Next(2) == 0,
            Transition = r.Next(3) == 0 ? new ClipTransition((TransitionKind)r.Next(Enum.GetValues<TransitionKind>().Length), 24_000 + r.NextInt64(1_100_000)) : null
        };
        return r.Next(2) == 0 ? c with { Effects = EtkiKur(r, false).Normalized() } : c;
    }

    private static (long, long)[] Araliklar(Random r, EditClip c, int n) => Enumerable.Range(0, r.Next(n)).Select(_ =>
    {
        var a = c.SourceStart - 5000 + r.NextInt64(c.SourceLength + 10_000);
        return (a, a + r.NextInt64(c.SourceLength / 2 + 10));
    }).ToArray();

    private static long[][] Cift((long, long)[] a) => a.Select(x => new[] { x.Item1, x.Item2 }).ToArray();

    private static int DuzenleyiciEfekt(string yol)
    {
        using var y = Yazar(yol);
        var r = new Random(5101);
        var adet = 0;
        void Yaz(object o) { Satir(y, o); adet++; }

        var onceki = ClipEffects.None;
        for (var i = 0; i < EtkiSayisi; i++)
        {
            var ham = EtkiKur(r, true);
            var n = ham.Normalized();
            Yaz(new { tur = "duzle", e = EtkiYaz(ham), bayrak = Bayraklar(ham), n = EtkiYaz(n), bayrakN = Bayraklar(n) });

            var (w, h) = Sec(r, (1920, 1080), (1080, 1920), (3840, 2160), (720, 576), (641, 359), (3, 2), (r.Next(2, 4000), r.Next(2, 3000)));
            var (pn, pd) = Sec(r, (1, 1), (0, 0), (16, 15), (64, 45), (0, 1), (1, 2));
            var boy = Sec(r, 1L, 24_000L, 240_000L, r.NextInt64(1, 3_000_000));
            var (a, b) = (r.NextInt64(1_000_000), r.NextInt64(1_000_000, 2_000_000));
            var k = Sec(r, 0.5, 2, 1.37, 0.01, 100);
            var (on, od) = Sec(r, (16, 9), (9, 16), (1, 1), (0, 1), (4, 5), (21, 9), (50, 1), (1, -1));
            var renk = Sec(r, "ffffff", "#ABCDEF", "bozuk", "");
            var q = Enumerable.Range(0, 4).Select(_ => Ondalik(r, -.2, 1.2)).ToArray();
            var tuval = Sec<(int Width, int Height)?>(r, null, (1920, 1080), (1080, 1080), (640, 360));
            var zaman = Sec(r, "t", "(t+1.5)");
            Yaz(new
            {
                tur = "etki", e = EtkiYaz(n), o = EtkiYaz(onceki), w, h, pn, pd, boy, a, b, k, on, od, renk, q, tuval = Boy(tuval), zaman,
                s = new object?[]
                {
                    Kutu(n.CropRect(w, h)), Boy(n.OutputSize(w, h)), Kutu(n.BlurRect(w, h)), new[] { n.Fades(boy).In, n.Fades(boy).Out },
                    EtkiYaz(n.WithAspect(on, od, w, h)), EtkiYaz(n.WithFit(on, od, renk)), EtkiYaz(n.WithBlurRegion(q[0], q[1], q[2], q[3])),
                    EtkiYaz(n.WithColor(onceki)), EtkiYaz(n.WithGrade(onceki)), EtkiYaz(n.WithoutMatch()),
                    EtkiYaz(n.SlicedKeys(a, b)), EtkiYaz(n.ScaledKeys(k)), EtkiYaz(n.MirroredKeys(b)), AnahtarYaz(n.StillTransform),
                    ClipFilters.Geometry(n, w, h, pn, pd, tuval, zaman), ClipFilters.Gain(n, zaman), ClipFilters.VideoFades(n, boy),
                    ClipFilters.ColorParts(n), ClipFilters.Blur(n, w, h, "p"), ClipFilters.Audio(n, boy), ClipFilters.DisplayWidth(w, pn, pd),
                    Boy(ClipFilters.Frame(w, h, tuval))
                }
            });
            onceki = n;
        }

        for (var i = 0; i < IzSayisi; i++)
        {
            void Iz<T>(string ad, Func<Random, T> kur, Func<T, double> al) where T : struct, IClipKeyframe<T>
            {
                var ham = Enumerable.Range(0, r.Next(1, 7)).Select(_ => kur(r)).ToArray();
                var iz = new KeyframeTrack<T>(ham);
                var ek = kur(r);
                var anlar = Enumerable.Range(0, 6).Select(_ => r.NextInt64(-1000, 2_500_000)).Append(iz[0].Offset).ToArray();
                var a = Sec(r, r.NextInt64(1_500_000), r.NextInt64(1_500_000), iz[r.Next(iz.Count)].Offset);
                var b = Sec(r, r.NextInt64(2_500_000), r.NextInt64(2_500_000), r.NextInt64(2_500_000), a);
                var k = Sec(r, 0.5, 2, 1.37, 0.01);
                Yaz(new
                {
                    tur = "iz", ad, ham = IzYaz(ham), ek = AnahtarYaz(ek), anlar, a, b, k,
                    s = new object[]
                    {
                        IzYaz(iz), IzYaz(iz.With(ek)), anlar.Select(t => AnahtarYaz(iz.ValueAt(t))).ToArray(), IzYaz(iz.Slice(a, b)),
                        IzYaz(iz.Scaled(k)), IzYaz(iz.Mirrored(b)), iz.Expression(al, "t")
                    }
                });
            }
            Iz("ses", SesAnahtari, x => x.Db);
            Iz("kirpma", KirpmaAnahtari, x => x.Left);
            Iz("donusum", DonusumAnahtari, x => x.Angle);
        }

        for (var i = 0; i < ParcaSayisi; i++)
        {
            var c = ParcaKur(r);
            var konum = Sec(r, 0L, 1L, c.TimelineLength, c.TimelineLength + 1, r.NextInt64(c.TimelineLength + 1), r.NextInt64(c.TimelineLength + 1));
            var kaynak = Sec(r, c.SourceStart, c.SourceEnd, c.SourceEnd - 1, c.SourceStart - 1, r.NextInt64(c.SourceStart, c.SourceEnd));
            var (a, b) = (c.SourceStart + r.NextInt64(-3000, c.SourceLength + 1), c.SourceStart + r.NextInt64(-3000, c.SourceLength + 3000));
            var (hiz, ters) = (Hiz(r), r.Next(2) == 0);
            var (kes, hizli) = (Araliklar(r, c, 5), Araliklar(r, c, 4));
            var carpan = Sec(r, 2m, 4m, 1.5m, 1m);
            var tasar = hizli.Length > 0 && c.Speed * carpan > EditClip.MaxSpeed;
            var bolu = Yansit(c, "SplitAt", konum) is ValueTuple<EditClip, EditClip> v ? new[] { ParcaYaz(v.Item1), ParcaYaz(v.Item2) } : null;
            var (h1, h2, dilim) = (Hiz(r), Hiz(r), r.Next(2, 9));
            var fps = Sec(r, 23.976, 25, 30, 60, 0, 59.94);
            Yaz(new
            {
                tur = "parca", c = ParcaYaz(c), konum, kaynak, a, b, hiz = (long)(hiz * 100), ters, kes = Cift(kes), hizli = Cift(hizli),
                carpan = (long)(carpan * 100), tasar, h1 = (long)(h1 * 100), h2 = (long)(h2 * 100), dilim, fps,
                s = new object?[]
                {
                    c.SourceLength, c.TimelineLength, Dene<object>(() => c.ToSource(konum)), Dene<object>(() => c.ToOffset(kaynak)), c.Contains(kaynak),
                    c.OffsetsOf(a, b) is { } o ? new[] { o.From, o.To } : null, ParcaYaz((EditClip?)Yansit(c, "WithMotion", hiz, ters)),
                    ParcaYaz((EditClip?)Yansit(c, "WithRange", a, b)), bolu, Parcalar(Yansit(c, "Without", new object[] { kes })),
                    tasar ? null : Parcalar(Yansit(c, "Reshape", kes, hizli, carpan)),
                    SpeedRamp.Speeds(h1, h2, dilim).Select(x => (long)(x * 100)).ToArray(), Parcalar(SpeedRamp.Pieces(c, h1, h2, dilim)),
                    SpeedRamp.Interpolates(c), SpeedRamp.SmoothFilter(fps, c)
                }
            });
        }

        for (var i = 0; i < KareSayisi; i++)
        {
            var kare = new EditFrame(Sec(r, 0, 1, 16, 9, 21, -2, r.Next(1, 200)), Sec(r, 0, 1, 9, 16, 4, r.Next(1, 200)));
            var (w, h) = (r.Next(1, 4100), r.Next(1, 2300));
            var parcalar = Enumerable.Range(0, r.Next(0, 4)).Select(_ => ParcaKur(r)).ToArray();
            var (pn, pd) = Sec(r, (1, 1), (0, 0), (64, 45));
            Yaz(new
            {
                tur = "kare", kare = new[] { kare.Num, kare.Den }, w, h, pn, pd, parcalar = parcalar.Select(ParcaYaz).ToArray(),
                s = new object?[]
                {
                    kare.IsSource, new[] { kare.Normalized().Num, kare.Normalized().Den }, kare.ToString(), kare.IsSource ? null : Boy(kare.Size(w, h)),
                    Boy(ClipFilters.Canvas(parcalar, w, h, pn, pd, kare))
                }
            });
        }

        for (var i = 0; i < 120; i++)
        {
            var kazanc = Sec(r, 1, Ondalik(r, .25, 4));
            var kaydir = Sec(r, 0, Ondalik(r, -1, 1));
            var (renk, guc) = (r.Next(-400, 800), Ondalik(r, -1, 1));
            var saniye = Sec(r, Ondalik(r, 0, 9000), r.Next(20_000_000) / 480_000.0);
            var (l, s) = (ClipMatch.Levels(kazanc, kaydir), ClipGrade.Shift(renk, guc));
            var (bas, sure) = (Ondalik(r, 0, 500), Sec(r, Ondalik(r, 0, 90), 0, -1));
            var zincir = Sec(r, "", "eq=brightness=0.1");
            Yaz(new
            {
                tur = "renk", kazanc, kaydir, renk, guc, saniye, bas, sure, zincir,
                s = new object[]
                {
                    new[] { l.InMin, l.InMax, l.OutMin, l.OutMax }, new[] { s.Red, s.Green, s.Blue }, EditTime.FromSeconds(saniye),
                    EditTime.ToSeconds(EditTime.FromSeconds(saniye)), ClipMatch.ProbeArguments("a b.mp4", bas, sure, zincir)
                }
            });
        }

        for (var i = 0; i < 120; i++)
        {
            string Metin()
            {
                var m = new System.Text.StringBuilder("frame=1\n");
                string Duzlem(double ust) => string.Join(" ", Enumerable.Range(0, Sec(r, 3, 3, 3, 3, 3, 3, 3, 1)).Select(_ => Ondalik(r, 0, ust).ToString("0.###", CultureInfo.InvariantCulture)));
                var kare = Sec(r, 1, 2, 3, 5, 0);
                for (var f = 0; f < kare; f++)
                {
                    m.Append($"[Parsed_showinfo_2 @ 000001] n:{f} mean:[").Append(Duzlem(255)).Append(']');
                    if (r.Next(12) != 0) m.Append(" stdev:[").Append(Duzlem(Sec(r, 80, 80, 80, 0.8))).Append(']');
                    m.Append('\n');
                }
                return m.ToString();
            }
            var (m1, m2) = (Metin(), Metin());
            var (d1, d2) = (ClipMatch.Parse(m1), ClipMatch.Parse(m2));
            object? Olcum(ColorStats? d) => d is null ? null : new object[] { d.MeanR, d.MeanG, d.MeanB, d.StdR, d.StdG, d.StdB, d.Frames };
            var hedef = EtkiKur(r, false).Normalized();
            Yaz(new
            {
                tur = "eslestir", m1, m2, hedef = EtkiYaz(hedef), s = new[] { Olcum(d1), Olcum(d2), d1 is null || d2 is null ? null : EtkiYaz(ClipMatch.Match(hedef, d1, d2)) }
            });
        }

        for (var i = 0; i < 120; i++)
        {
            var n = Sec(r, 2, 2, 3, 1, 4);
            var satirlar = new List<string>();
            if (r.Next(2) == 0) satirlar.Add("TITLE \"Deneme\"");
            if (r.Next(3) == 0) satirlar.Add("# yorum");
            if (r.Next(15) != 0) satirlar.Add(Sec(r, "LUT_3D_SIZE ", "LUT_3D_SIZE\t", "  LUT_3D_SIZE  ") + n);
            if (r.Next(20) == 0) satirlar.Add("LUT_1D_SIZE 4");
            if (r.Next(4) == 0) satirlar.Add("DOMAIN_MIN 0 -0.1 0.05");
            if (r.Next(4) == 0) satirlar.Add(Sec(r, "DOMAIN_MAX 1 1.5 2", "DOMAIN_MAX 1 1", "DOMAIN_MAX 0 0 0"));
            var toplam = n * n * n + Sec(r, 0, 0, 0, 0, 0, 0, 1, -1);
            for (var j = 0; j < toplam; j++)
                satirlar.Add(string.Join(Sec(r, " ", "  ", "\t"), Enumerable.Range(0, 3).Select(_ => r.Next(400) == 0 ? "x" : Ondalik(r, -.1, 1.1).ToString(CultureInfo.InvariantCulture))));
            var metin = string.Join(Sec(r, "\n", "\r\n"), satirlar) + Sec(r, "", "\n");
            var kup = LutFile.Parse(metin);
            var karisim = Sec(r, 0, 33, 50, 100, r.Next(-10, 120));
            Yaz(new { tur = "lut", metin, karisim, s = kup is null ? null : new object[] { kup.Size, Satirli(LutFile.Write(kup)), Satirli(LutFile.Write(LutFile.Blend(kup, karisim))) } });
        }

        foreach (var p in new[] { "a.cube", @"C:\Lut\b.cube", "C:/x'y/ğ.cube", "a,b;[c]:d.cube", "", @"\\ağ\pay\l.cube", "a%20=.cube" })
            Yaz(new { tur = "lutyolu", p, s = LutFile.FilterPath(p) });
        foreach (var t in Enum.GetValues<TransitionKind>())
            Yaz(new { tur = "gecis", t = (int)t, s = new[] { ClipTransition.XfadeName(t), ClipTransition.Key(t), t.ToString() } });
        foreach (var e in Enum.GetValues<KeyframeEase>())
        {
            var p = Enumerable.Range(-2, 25).Select(x => x / 20.0).ToArray();
            Yaz(new { tur = "yumusak", e = (int)e, p, s = new object[] { KeyframeEaseKeys.Key(e), (int)KeyframeTrack<VolumeKey>.Mirror(e), p.Select(x => KeyframeTrack<VolumeKey>.Shape(e, x)).ToArray() } });
        }
        return adet;
    }
}
