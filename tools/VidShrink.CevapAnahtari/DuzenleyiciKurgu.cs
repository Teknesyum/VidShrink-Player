using VidShrink.Core.Editing;

namespace VidShrink.CevapAnahtari;

internal static partial class Program
{
    private const int KurguSayisi = 420;
    private const int KurguAdimi = 14;
    private const int YaziSayisi = 500;
    private const int SesParcaSayisi = 300;
    private const int BolumSayisi = 300;

    private static readonly string[] Yazilar = { "Merhaba dünya", "e\u0301a\u0301bc", "👨‍👩‍👧x🇹🇷", "a\r\nb", "", "İğne", "k" };

    private static object[] YaziYaz(TextLayer t) => new object[]
    {
        t.Text, t.Start, t.End, t.FontName, SayiYaz(t.Size), t.Color, t.Bold, t.Italic, t.FadeIn, t.FadeOut, t.Outline is { } o ? SayiYaz(o) : null!,
        SayiYaz(t.Shadow), t.Box, NoktaYaz(t), (int)t.MotionIn, (int)t.MotionOut, t.MotionInLength, t.MotionOutLength
    };

    private static object[] NoktaYaz(TextLayer t) => t.Keyframes.Select(k => (object)new[] { k.Offset, SayiYaz(k.X), SayiYaz(k.Y) }).ToArray();

    private static object[] KatYaz(VideoLayer l) => new[] { l.Path, l.Duration, l.Start, l.SourceStart, l.SourceEnd, SayiYaz(l.Scale), SayiYaz(l.X), SayiYaz(l.Y), l.ChromaKey };

    private static object[]? MuzikYaz(EditMusic? m) => m is null ? null : new object[] { m.Path, m.Duration, m.Start, m.LevelDb, m.Duck, m.DuckDb, m.DuckReleaseMs };

    private static object[] SesYaz(EditAudioClip a) => new object[] { a.Path, a.Duration, a.In, a.Out, a.Start, a.LevelDb, (int)a.Kind };

    private static object Sabitle(object o) => System.Text.Json.JsonSerializer.SerializeToElement(o);

    private static object KurguDurumu(EditTimeline t) => Sabitle(new
    {
        c = Parcalar(t.Clips), t = t.Texts.Select(YaziYaz), f = new[] { t.Frame.Num, t.Frame.Den }, m = MuzikYaz(t.Music),
        l = t.Layers.Select(KatYaz), a = t.AudioClips.Select(SesYaz)
    });

    private static object Ya<T>(Func<T> kos)
    {
        try { return kos()!; }
        catch (ArgumentException) { return "hata"; }
    }

    private static bool Yap(Action kos) { kos(); return true; }

    private static ClipTransition? Gecis(Random r) => r.Next(3) == 0 ? null
        : new ClipTransition((TransitionKind)r.Next(Enum.GetValues<TransitionKind>().Length), 24_000 + r.NextInt64(1_100_000));

    private static object[]? GecisYaz(ClipTransition? t) => t is null ? null : new object[] { (int)t.Kind, t.Duration };

    private static ClipEffects HafifEtki(Random r) => r.Next(3) == 0 ? ClipEffects.None : new ClipEffects
    {
        FadeIn = Sec(r, 0L, 0L, r.NextInt64(300_000)), FadeOut = Sec(r, 0L, 0L, r.NextInt64(300_000)), Muted = r.Next(4) == 0,
        VolumeDb = Sec(r, 0, 0, Ondalik(r, -70, 30)), Brightness = Sec(r, 0, 0, Ondalik(r, -.4, .4)),
        VolumeKeys = new KeyframeTrack<VolumeKey>(r.Next(4) == 0 ? new[] { SesAnahtari(r), SesAnahtari(r) } : Array.Empty<VolumeKey>())
    };

    private static EditClip HafifParca(Random r, long[] sureler)
    {
        var kaynak = r.Next(sureler.Length);
        var son = 2 + r.NextInt64(sureler[kaynak] - 2);
        var bas = Sec(r, 0L, r.NextInt64(son), r.NextInt64(son));
        return new EditClip(bas, Sec(r, son, sureler[kaynak]), Sec(r, 1m, 1m, 1m, Hiz(r)), r.Next(4) == 0)
        {
            Source = kaynak, Label = Sec(r, null, null, "ad"), Group = Sec<int?>(r, null, null, 1, 2, 5), Smooth = r.Next(5) == 0,
            Transition = r.Next(3) == 0 ? Gecis(r) : null, Effects = HafifEtki(r).Normalized()
        };
    }

    private static TextLayer YaziKur(Random r, bool bozuk)
    {
        var bas = r.NextInt64(2_000_000);
        var boy = Sec(r, 1L, 3L, 240_000L, 10 + r.NextInt64(2_000_000));
        var t = new TextLayer(Sec(r, Yazilar), bas, bas + boy);
        if (r.Next(2) == 0) t = t with { FontName = Sec(r, "Segoe UI", "Arial"), Size = Ondalik(r, 1, 50), Color = (uint)r.Next(0x1000000), Bold = r.Next(2) == 0, Italic = r.Next(2) == 0, Box = r.Next(2) == 0, Outline = Sec<double?>(r, null, 0, 50, Ondalik(r, 0, 50)), Shadow = Sec(r, 0, 50, Ondalik(r, 0, 50)) };
        if (r.Next(2) == 0) { var a = r.NextInt64(boy + 1); t = t with { FadeIn = a, FadeOut = Sec(r, boy - a, r.NextInt64(boy - a + 1)) }; }
        if (r.Next(3) > 0) { var a = r.NextInt64(boy + 1); t = t with { MotionIn = (TextMotion)r.Next(6), MotionOut = (TextMotion)r.Next(6), MotionInLength = a, MotionOutLength = Sec(r, boy - a, r.NextInt64(boy - a + 1)) }; }
        if (r.Next(2) == 0)
        {
            var yer = Enumerable.Range(0, r.Next(1, 5)).Select(_ => Sec(r, 0, boy, r.NextInt64(boy + 1))).Distinct().Order();
            var ayni = r.Next(4) == 0;
            t = t with { Keyframes = yer.Select(o => ayni ? new TextKeyframe(o, .25, .75) : new TextKeyframe(o, Ondalik(r, -.5, 1.5), Ondalik(r, -.5, 1.5))).ToArray() };
        }
        if (!bozuk) return t;
        return r.Next(16) switch
        {
            0 => t with { Start = -1 }, 1 => t with { End = t.Start }, 2 => t with { FontName = " " }, 3 => t with { Size = Sec(r, .99, 50.01, double.NaN) },
            4 => t with { Color = 0x1000000 }, 5 => t with { FadeIn = -1 }, 6 => t with { FadeOut = boy - t.FadeIn + 1 }, 7 => t with { Outline = Sec(r, -.1, 50.1, double.NaN) },
            8 => t with { Shadow = Sec(r, -.1, 50.1, double.NaN) }, 9 => t with { MotionInLength = -1 }, 10 => t with { MotionOutLength = boy - t.MotionInLength + 1 },
            11 => t with { Keyframes = Array.Empty<TextKeyframe>() }, 12 => t with { Keyframes = new[] { new TextKeyframe(Sec(r, -1, boy + 1), .5, .5) } },
            13 => t with { Keyframes = new[] { new TextKeyframe(1, .5, .5), new TextKeyframe(1, .6, .5) } },
            14 => t with { Keyframes = new[] { new TextKeyframe(0, double.NaN, .5) } }, _ => t with { Keyframes = new[] { new TextKeyframe(0, .5, double.PositiveInfinity) } }
        };
    }

    private static VideoLayer KatKur(Random r, bool bozuk)
    {
        var sure = 2 + r.NextInt64(3_000_000);
        var bas = r.NextInt64(sure - 1);
        var l = new VideoLayer("C:/kat.mp4", sure, r.NextInt64(1_000_000));
        if (r.Next(2) == 0) l = l with { SourceStart = bas, SourceEnd = bas + 1 + r.NextInt64(sure - bas), Scale = Sec(r, .05, 1, Ondalik(r, .05, 1)), X = Sec(r, 0, 1, Ondalik(r, 0, 1)), Y = Sec(r, 0, 1, Ondalik(r, 0, 1)), ChromaKey = r.Next(2) == 0 };
        if (!bozuk) return l;
        return r.Next(8) switch
        {
            0 => l with { Start = -1 }, 1 => l with { SourceStart = -1 }, 2 => l with { SourceEnd = l.SourceStart }, 3 => l with { SourceEnd = sure + 1 },
            4 => l with { Scale = Sec(r, .049, 1.01, double.NaN) }, 5 => l with { X = Sec(r, -.01, 1.01, double.NaN) }, _ => l with { Y = Sec(r, -.01, 1.01, double.NaN) }
        };
    }

    private static EditMusic MuzikKur(Random r) => new("C:/müzik.mp3", 1 + r.NextInt64(9_000_000), r.NextInt64(500_000), EditMusic.ClampLevel(Ondalik(r, -35, 10)))
    { Duck = r.Next(2) == 0, DuckDb = Sec(r, 12, EditMusic.ClampDuck(Ondalik(r, 0, 35))), DuckReleaseMs = Sec(r, 400, r.Next(50, 3001)) };

    private static EditAudioClip SesKur(Random r)
    {
        var sure = 2 + r.NextInt64(3_000_000);
        var bas = r.NextInt64(sure - 1);
        return new("C:/ses.wav", sure, bas, bas + 1 + r.NextInt64(sure - bas), r.NextInt64(2_000_000), EditAudioClip.ClampLevel(Ondalik(r, -70, 30)), (EditAudioKind)r.Next(2));
    }

    private static EditTrackState IzDurumu(Random r) => new(r.Next(2) == 0, r.Next(2) == 0, r.Next(2) == 0, r.Next(3) == 0);

    private static bool[] IzDurumuYaz(EditTrackState s) => new[] { s.Muted, s.Hidden, s.Locked, s.Solo };

    private static (string Ad, object?[] Girdi, Func<EditTimeline, object> Kos) Islem(Random r, EditTimeline t, List<EditClip> pano, bool zengin = false)
    {
        var son = t.Duration;
        var n = t.Clips.Count;
        long Zaman() => Sec(r, Sec(r, t.EditPoints.ToArray()), r.NextInt64(son + 1), r.NextInt64(son + 1), r.NextInt64(son + 1), r.Next(6) == 0 ? Sec(r, -1, son + 1) : 0);
        int Sira(int adet) => r.Next(12) == 0 ? adet : r.Next(Math.Max(1, adet));
        int[] Siralar() => Enumerable.Range(0, r.Next(4)).Select(_ => Sira(n)).ToArray();
        var kaynak = r.Next(t.ExtraSources.Count + (r.Next(6) == 0 ? 2 : 1));
        (long, long)[] Dilimler()
        {
            var c = n == 0 ? new EditClip(0, 900_000) : t.Clips[r.Next(n)];
            var d = Araliklar(r, c, 4).Select(a => (Math.Max(0, a.Item1), Math.Max(0, a.Item2)));
            if (r.Next(15) == 0) d = d.Append((5L, Sec(r, 4L, 5L)));
            if (r.Next(25) == 0) d = d.Append((0L, 90_000_000L));
            return d.ToArray();
        }
        long[] Sinirlar() => Dilimler().SelectMany(a => new[] { a.Item1, a.Item2 }).ToArray();
        long a, b; int i, j; bool h; int[] s; decimal hiz;
        switch (zengin ? 47 : r.Next(48))
        {
            case 0: a = Sec(r, 0L, 1 + r.NextInt64(900_000), 1 + r.NextInt64(900_000)); return ("AddSource", new object?[] { a }, x => x.AddSource(a));
            case 1: a = Sec(r, 0L, 1 + r.NextInt64(900_000), 1 + r.NextInt64(900_000)); b = Zaman(); return ("InsertSource", new object?[] { a, b }, x => x.InsertSource(a, b));
            case 2: case 3: a = Zaman(); return ("Split", new object?[] { a }, x => x.Split(a));
            case 4: i = Sira(n); return ("Delete", new object?[] { i }, x => Yap(() => x.Delete(i)));
            case 5: s = Siralar(); return ("DeleteMany", new object?[] { s }, x => x.DeleteMany(s));
            case 6: case 7: i = Sira(n); j = Sira(n); return ("Move", new object?[] { i, j }, x => x.Move(i, j));
            case 8: s = Siralar(); return ("Group", new object?[] { s }, x => x.Group(s));
            case 9: s = Siralar(); return ("Ungroup", new object?[] { s }, x => x.Ungroup(s));
            case 10: s = Siralar(); return ("Copy", new object?[] { s }, x => { var k = x.Copy(s); pano.Clear(); pano.AddRange(k); return Parcalar(k); });
            case 11: s = Siralar(); return ("Cut", new object?[] { s }, x => { var k = x.Cut(s); pano.Clear(); pano.AddRange(k); return Parcalar(k); });
            case 12: case 13:
                a = Zaman(); var y = pano.ToList();
                if (r.Next(3) == 0) y.Add(HafifParca(r, new[] { 700_000L, 500_000L, 300_000L }));
                return ("Paste", new object?[] { Parcalar(y), a }, x => x.Paste(y, a));
            case 14: case 15: a = Zaman(); b = Sec(r, Zaman(), a, a + r.NextInt64(200_000)); return ("DeleteRange", new object?[] { a, b }, x => x.DeleteRange(a, b));
            case 16: case 17: i = kaynak; a = Zaman(); h = r.Next(2) == 0; return ("PlaceSource", new object?[] { i, a, h }, x => x.PlaceSource(i, a, h));
            case 18: var d1 = Dilimler(); return ("RemoveSource", new object?[] { Cift(d1), kaynak }, x => x.RemoveSource(d1, kaynak));
            case 19: var d2 = Dilimler(); var d3 = Dilimler(); hiz = Sec(r, .5m, 1m, 2m, 4m, 1.5m); return ("ReshapeSource", new object?[] { Cift(d2), Cift(d3), (long)(hiz * 100), kaynak }, x => x.ReshapeSource(d2, d3, hiz, kaynak));
            case 20: var sn = Sinirlar(); a = Sec(r, 0L, 1L, 1L, 120_000L, 30_000L); return ("SplitSource", new object?[] { sn, a, kaynak }, x => x.SplitSource(sn, a, kaynak));
            case 21: a = Zaman(); return ("RippleTrimHead", new object?[] { a }, x => x.RippleTrimHead(a));
            case 22: a = Zaman(); return ("RippleTrimTail", new object?[] { a }, x => x.RippleTrimTail(a));
            case 23: case 24:
                i = Sira(n); h = r.Next(2) == 0; a = r.NextInt64(1_000_000);
                if (i < n) { var (en, ust) = t.TrimEdgeRange(i, h); if (ust == long.MaxValue) ust = 3_000_000; a = Sec(r, en, ust, en - 1, ust + 1, en + r.NextInt64(Math.Max(1, ust - en))); }
                return ("TrimEdge", new object?[] { i, h, a }, x => x.TrimEdge(i, h, a));
            case 25: i = Sira(n); hiz = Sec(r, 1m, -1m, 0m, 100m, 100.01m, Hiz(r), -Hiz(r)); return ("SetSpeed", new object?[] { i, (long)(hiz * 100) }, x => x.SetSpeed(i, hiz));
            case 26: hiz = Sec(r, 1m, -1m, 0m, Hiz(r), -Hiz(r)); return ("SetSpeedAll", new object?[] { (long)(hiz * 100) }, x => x.SetSpeedAll(hiz));
            case 27: i = Sira(n); hiz = Sec(r, 1m, .5m, 2m); var hedef = Sec(r, 1m, 4m, .25m); j = r.Next(2, 7); return ("RampSpeed", new object?[] { i, (long)(hiz * 100), (long)(hedef * 100), j }, x => x.RampSpeed(i, hiz, hedef, j));
            case 28: s = Siralar(); h = r.Next(2) == 0; return ("SetSmooth", new object?[] { s, h }, x => x.SetSmooth(s, h));
            case 29: s = Siralar(); var e = r.Next(4) == 0 ? new ClipEffects { VolumeDb = 1e-9 } : HafifEtki(r); return ("SetEffects", new object?[] { s, EtkiYaz(e) }, x => x.SetEffects(s, _ => e));
            case 30: s = Siralar(); var ad = Sec(r, null, " yeni ", "  ", "ad"); return ("SetLabel", new object?[] { s, ad }, x => x.SetLabel(s, ad));
            case 31: s = Siralar(); var g = Gecis(r); return ("SetTransition", new object?[] { s, GecisYaz(g) }, x => x.SetTransition(s, g));
            case 32: var k = Sec(r, new EditFrame(16, 9), new EditFrame(32, 18), new EditFrame(0, 3), new EditFrame(9, 16)); return ("SetFrame", new object?[] { k.Num, k.Den }, x => x.SetFrame(k));
            case 33: var m = r.Next(3) == 0 ? null : r.Next(3) == 0 ? t.Music : MuzikKur(r); return ("SetMusic", new object?[] { MuzikYaz(m) }, x => x.SetMusic(m));
            case 34: var kl = Enumerable.Range(0, r.Next(3)).Select(_ => KatKur(r, r.Next(6) == 0)).ToArray(); return ("SetLayers", new object?[] { kl.Select(KatYaz).ToArray() }, x => x.SetLayers(kl));
            case 35: var k1 = KatKur(r, r.Next(4) == 0); return ("AddLayer", new object?[] { KatYaz(k1) }, x => x.AddLayer(k1));
            case 36: i = Sira(t.Layers.Count); var k2 = i < t.Layers.Count && r.Next(4) == 0 ? t.Layers[i] : KatKur(r, r.Next(4) == 0); return ("UpdateLayer", new object?[] { i, KatYaz(k2) }, x => x.UpdateLayer(i, k2));
            case 37: i = Sira(t.Layers.Count); a = Sec(r, -1L, 0L, r.NextInt64(900_000)); if (r.Next(3) > 0) return ("MoveLayer", new object?[] { i, a }, x => x.MoveLayer(i, a)); return ("DeleteLayer", new object?[] { i }, x => Yap(() => x.DeleteLayer(i)));
            case 38: var t1 = YaziKur(r, r.Next(4) == 0); return ("AddText", new object?[] { YaziYaz(t1) }, x => x.AddText(t1));
            case 39: i = Sira(t.Texts.Count); var t2 = i < t.Texts.Count && r.Next(4) == 0 ? t.Texts[i] : YaziKur(r, r.Next(4) == 0); return ("UpdateText", new object?[] { i, YaziYaz(t2) }, x => x.UpdateText(i, t2));
            case 40: i = Sira(t.Texts.Count); a = Sec(r, -1L, 0L, r.NextInt64(900_000)); if (r.Next(3) > 0) return ("MoveText", new object?[] { i, a }, x => x.MoveText(i, a)); return ("DeleteText", new object?[] { i }, x => Yap(() => x.DeleteText(i)));
            case 41: i = Sira(t.Texts.Count); h = r.Next(2) == 0; a = Sec(r, -1L, r.NextInt64(4_000_000), r.NextInt64(4_000_000), i < t.Texts.Count ? t.Texts[i].Start + r.NextInt64(t.Texts[i].Length + 1) : 0); return ("TrimText", new object?[] { i, h, a }, x => x.TrimText(i, h, a));
            case 42: var s1 = SesKur(r); return ("AddAudio", new object?[] { SesYaz(s1) }, x => x.AddAudio(s1));
            case 43:
                i = Sira(t.AudioClips.Count); a = Sec(r, -1L, 0L, r.NextInt64(4_000_000)); h = r.Next(2) == 0; var db = Ondalik(r, -70, 30);
                return r.Next(4) switch
                {
                    0 => ("MoveAudio", new object?[] { i, a }, x => x.MoveAudio(i, a)),
                    1 => ("TrimAudio", new object?[] { i, h, a }, x => x.TrimAudio(i, h, a)),
                    2 => ("SetAudioLevel", new object?[] { i, db }, x => x.SetAudioLevel(i, db)),
                    _ => ("DeleteAudio", new object?[] { i }, x => Yap(() => x.DeleteAudio(i)))
                };
            case 44: i = Sira(n); var yer = Sec(r, "C:/ayrı.wav", "C:/ayrı.wav", " "); return ("DetachAudio", new object?[] { i, yer }, x => x.DetachAudio(i, yer));
            case 45:
                var ds = Enumerable.Range(0, r.Next(4)).Select(_ => r.Next(12) == 0 ? 0 : 1 + r.NextInt64(900_000)).ToArray(); var g2 = Gecis(r); h = r.Next(2) == 0; var m2 = r.Next(2) == 0 ? null : MuzikKur(r);
                return ("AppendSources", new object?[] { ds, GecisYaz(g2), h, MuzikYaz(m2) }, x => x.AppendSources(ds, g2, h, m2));
            case 46: var iz = (EditTrack)r.Next(4); var ds2 = IzDurumu(r); return ("SetTrack", new object?[] { (int)iz, IzDurumuYaz(ds2) }, x => x.SetTrack(iz, ds2));
            default:
                if (zengin)
                {
                    var z = new EditTimeline(t.Clips, null, Enumerable.Range(0, 3).Select(_ => YaziKur(r, false)), null, t.Frame, new[] { KatKur(r, false), KatKur(r, false) });
                    for (var q = 0; q < 3; q++) z.AddAudio(SesKur(r));
                    return ("Restore", new object?[] { KurguDurumu(z) }, x => x.Restore(z.Clips, z.Texts, z.Music, z.Frame, z.Layers, z.AudioClips));
                }
                var o = new EditTimeline(r.Next(3) == 0 ? t.Clips : t.Clips.Reverse(), null, r.Next(2) == 0 ? t.Texts : Array.Empty<TextLayer>(), null, r.Next(2) == 0 ? t.Frame : new EditFrame(4, 3), r.Next(2) == 0 ? t.Layers : Array.Empty<VideoLayer>());
                if (r.Next(2) == 0) o.SetMusic(t.Music);
                foreach (var ses in t.AudioClips) o.AddAudio(ses);
                return ("Restore", new object?[] { KurguDurumu(o) }, x => x.Restore(o.Clips, o.Texts, o.Music, o.Frame, o.Layers, o.AudioClips));
        }
    }

    private static int DuzenleyiciKurgu(string yol)
    {
        using var y = Yazar(yol);
        var r = new Random(6203);
        var adet = 0;
        void Yaz(object o) { Satir(y, o); adet++; }

        for (var i = 0; i < KurguSayisi; i++)
        {
            var sureler = new[] { 700_000L, 500_000L, 300_000L };
            var parcalar = Enumerable.Range(0, r.Next(1, 7)).Select(_ => HafifParca(r, sureler)).ToArray();
            long? sure = r.Next(8) == 0 ? null : sureler[0];
            var t = new EditTimeline(parcalar, sure, null, sureler[1..]);
            var bas = KurguDurumu(t);
            var pano = new List<EditClip>();
            var adimlar = new List<object>();
            var onceki = System.Text.Json.JsonSerializer.Serialize(bas);
            for (var k = 0; k < KurguAdimi; k++)
            {
                string ad; object?[] girdi; Func<EditTimeline, object> kos;
                var geri = r.Next(9);
                if (k == 0 && i % 3 > 0) (ad, girdi, kos) = Islem(r, t, pano, true);
                else if (geri == 0) (ad, girdi, kos) = ("Undo", Array.Empty<object?>(), x => x.Undo());
                else if (geri == 1) (ad, girdi, kos) = ("Redo", Array.Empty<object?>(), x => x.Redo());
                else (ad, girdi, kos) = Islem(r, t, pano);
                var sonuc = Ya(() => kos(t));
                object? durum = KurguDurumu(t);
                var yazi = System.Text.Json.JsonSerializer.Serialize(durum);
                if (yazi == onceki) durum = null; else onceki = yazi;
                var n = t.Clips.Count;
                var z = new[] { -1, 0, t.Duration, t.Duration + 1, r.NextInt64(t.Duration + 1), r.NextInt64(t.Duration + 1), Sec(r, t.EditPoints.ToArray()) };
                var sira = r.Next(n + 2);
                var bk = r.Next(3);
                var kz = r.NextInt64(700_000);
                var ds = n == 0 ? Array.Empty<(long, long)>() : Araliklar(r, t.Clips[r.Next(n)], 5);
                var uc = r.Next(2) == 0;
                adimlar.Add(Sabitle(new
                {
                    ad, g = girdi, s = sonuc, d = durum, geri = new[] { t.CanUndo, t.CanRedo }, ek = t.ExtraSources, sure = t.Duration, nokta = t.EditPoints,
                    binme = Enumerable.Range(0, n).Select(t.TransitionLength), toplam = t.TransitionOverlap, z, cikti = z.Select(t.ToOutput), kaynak = z.Select(v => Ya(() => t.ToSource(v))),
                    sira, basi = Ya(() => t.ClipStart(sira)), uc, kenar = Ya(() => { var (a, b) = t.TrimEdgeRange(sira, uc); return new[] { a, b }; }),
                    bk, kz, yer = t.ToTimeline(kz, bk), ds = Cift(ds), dilim = Cift(t.SourceToTimeline(ds, bk).ToArray()), var_ = new[] { t.HasEffects, t.HasTransitions },
                    iz = EditTracks.All.Select(v => new[] { t.Audible(v), t.Visible(v), t.IsLocked(v) })
                }));
            }
            Yaz(new { tur = "kurgu", bas, sure, ek = sureler[1..], adimlar, disari = KurguDurumu(t.ForExport()) });
        }

        for (var i = 0; i < YaziSayisi; i++)
        {
            var t = YaziKur(r, r.Next(4) == 0);
            var gecerli = Ya(() => Yap(t.Validate));
            if (gecerli is string) { Yaz(new { tur = "yazi", t = YaziYaz(t), s = gecerli }); continue; }
            var o = new[] { -5, 0, t.Length, t.Length + 5, t.MotionInLength, t.Length - t.MotionOutLength, r.NextInt64(t.Length + 1), r.NextInt64(t.Length + 1), r.NextInt64(t.Length + 1) };
            var x = o.Append(Sec(r, t.Keyframes.ToArray()).Offset).ToArray();
            var tol = Sec(r, 0L, 10L, 500_000L);
            var (bas, son) = (Sec(r, t.Start, t.Start + r.NextInt64(t.Length), r.NextInt64(4_000_000), -1L), Sec(r, t.End, t.End - r.NextInt64(t.Length), r.NextInt64(4_000_000)));
            Yaz(new
            {
                tur = "yazi", t = YaziYaz(t), s = gecerli, o = x, tol, bas, son, say = t.TextElementCount, kesik = t.MotionCuts(),
                yer = x.Select(v => { var p = t.PositionAt(v); return new[] { p.X, p.Y }; }), harf = x.Select(t.RevealedAt), kapsar = x.Select(v => t.Covers(t.Start + v)),
                koy = x.Select(v => NoktaYaz(t.WithPositionAt(v, .125, .875))), yakin = x.Select(v => t.HasKeyframeNear(v, tol)),
                ekle = x.Select(v => NoktaYaz(t.WithKeyframeAt(v))), sil = x.Select(v => NoktaYaz(t.WithoutKeyframeNear(v, tol))),
                kirp = Ya(() => YaziYaz(t.TrimmedTo(bas, son)))
            });
        }

        for (var i = 0; i < SesParcaSayisi; i++)
        {
            var (yer, sure, a, b, bas, db) = (Sec(r, "C:/a.wav", "C:/a.wav", "C:/a.wav", " "), Sec(r, 0L, 900_000L, 900_000L, 900_000L), Sec(r, -1L, 0L, 0L, r.NextInt64(900_000)), Sec(r, 0L, 900_001L, 900_000L, 900_000L, r.NextInt64(900_000)), Sec(r, -1L, 0L, 5L, r.NextInt64(900_000)),
                Sec(r, -60.1, -60, 20, 20.1, double.NaN, 0, Ondalik(r, -30, 6)));
            var kenar = Sec(r, -3L, long.MaxValue, r.NextInt64(2_000_000), r.NextInt64(2_000_000));
            var ham = Sec(r, double.NaN, double.PositiveInfinity, .25, .35, -.05, Ondalik(r, -80, 40));
            var (iner, birak) = (Sec(r, 2.99, 3, 30, 30.01, double.NaN, 12), Sec(r, 49, 50, 3000, 3001, 400));
            Yaz(new
            {
                tur = "ses", g = new object[] { yer, sure, a, b, bas, SayiYaz(db) }, kenar, ham = SayiYaz(ham), iner = SayiYaz(iner), birak,
                s = new object[]
                {
                    Ya(() => { var c = new EditAudioClip(yer, sure, a, b, bas, db); return new object[] { c.Length, c.End, SesYaz(c.WithLevel(ham)), SesYaz(c.TrimmedTo(true, kenar)), SesYaz(c.TrimmedTo(false, kenar)), Ya(() => SesYaz(c.MovedTo(kenar))) }; }),
                    Ya(() => { var m = new EditMusic(yer, sure, bas, db) { Duck = uint.IsEvenInteger((uint)i), DuckDb = iner, DuckReleaseMs = birak }; return new object?[] { MuzikYaz(m), m.HasDuckSettings, MuzikYaz(m.Placed(7, -3)) }; }),
                    Ya(() => KatYaz(new VideoLayer(yer, sure, bas))),
                    new object[] { EditAudioClip.ClampLevel(ham), EditMusic.ClampLevel(ham), EditMusic.ClampDuck(ham), EditMusic.ClampRelease(birak * 7 - 340) }
                }
            });
        }

        for (var i = 0; i < BolumSayisi; i++)
        {
            var c = Enumerable.Range(0, r.Next(1, 4)).Select(_ => ParcaKur(r)).ToArray();
            var sinir = Araliklar(r, c[0], 7).SelectMany(a => new[] { a.Item1, a.Item2 }).Concat(new[] { c[0].SourceStart, c[0].SourceEnd }).ToArray();
            var en = Sec(r, 0L, 1L, 1L, 100L, 120_000L, r.NextInt64(500_000));
            if (r.Next(3) == 0) sinir = sinir.Append(c[0].SourceStart + en).Append(c[0].SourceEnd - en).ToArray();
            var sn = Enumerable.Range(0, 6).Select(_ => Sec(r, 0, -1, double.NaN, 1.5, Ondalik(r, 0, 100))).ToArray();
            Yaz(new { tur = "bolum", c = Parcalar(c), sinir, en, sn = sn.Select(SayiYaz), s = new[] { Ya(() => SceneSplit.Accepted(c[0], sinir, en)), Ya(() => Parcalar(SceneSplit.Pieces(c[0], sinir, en))), Ya(() => Parcalar(SceneSplit.Plan(c, sinir, en))), SceneSplit.ToTicks(sn) } });
        }

        foreach (var (z, ad) in new (long, string?)[] { (-1, "a"), (0, " giriş "), (5, "  "), (7, null) })
            Yaz(new { tur = "isaret", z, ad, s = Ya(() => { var m = new EditMarker(z, ad); return new object?[] { m.Time, m.Name }; }) });
        foreach (var iz in EditTracks.All)
            for (var k = 0; k < 16; k++)
            {
                var d = new EditTrackState((k & 1) > 0, (k & 2) > 0, (k & 4) > 0, (k & 8) > 0);
                Yaz(new { tur = "iz", iz = (int)iz, g = IzDurumuYaz(d), ad = EditTracks.Name(iz), s = IzDurumuYaz(EditTracks.Normalized(iz, d)), bos = d.IsDefault, kucuk = EditTracks.Parse(EditTracks.Name(iz).ToLowerInvariant()) is null });
            }
        return adet;
    }
}
