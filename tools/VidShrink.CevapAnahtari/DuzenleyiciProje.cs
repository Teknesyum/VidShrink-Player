using System.Text.Json;
using System.Text.Json.Nodes;
using VidShrink.Core.Editing;

namespace VidShrink.CevapAnahtari;

internal static partial class Program
{
    private const int ProjeSayisi = 160;
    private const int ProjeTabani = 3;

    private static readonly string[] ProjeDegerleri =
    {
        "null", "true", "false", "0", "-1", "1", "2", "3", "1.5", "-0.25", "1e2", "300000", "99999999999", "1e400", "\"\"", "\" \"", "\"x\"", "\"LEFT\"", "\"wipe\"", "\"smooth\"",
        "\"Narration\"", "\"Full\"", "\"var.cube\"", "[]", "[1]", "[{}]", "{}", "{\"V1\":{\"muted\":true,\"solo\":true},\"x\":1,\"A3\":{\"solo\":true}}"
    };

    private static readonly string[] HizYazilari =
    {
        "1", "1.5", "1.50", "0.01", "0.010", "0.001", "0.015", "0", "-1", "100", "100.00", "100.01", "1e2", "1E+2", "1e3", "15e-1", "1500e-3", "1505e-3", "1e-2", "1e-3", "0.1e1",
        "0.00001e5", "10000e-2", "0e0", "1e40", "123456789012345678901234567890"
    };

    private static EditProject ProjeKur(Random r, out object girdi)
    {
        var sureler = new[] { 700_000L, 500_000L, 300_000L }[..r.Next(1, 4)];
        var parcalar = Enumerable.Range(0, r.Next(1, 4)).Select(_ =>
        {
            var c = HafifParca(r, sureler);
            if (r.Next(2) == 0)
                c = c with { Effects = EtkiKur(r, false).Normalized() };
            return r.Next(3) == 0 ? c with { Effects = c.Effects with { Lut = Sec(r, "var.cube", "C:/yok/var.cube", "D:\\yok\\var.cube", "yok.cube", "C:/yok/renk ş.cube"), LutMix = r.Next(101) } } : c;
        }).ToArray();
        long? sure = r.Next(8) == 0 ? null : sureler[0];
        var t = new EditTimeline(Array.Empty<EditClip>(), sure, extraSources: sureler[1..]);
        t.Restore(parcalar, Enumerable.Range(0, r.Next(3)).Select(_ => YaziKur(r, false)).ToArray(), r.Next(2) == 0 ? MuzikKur(r) : null, new EditFrame(Sec(r, 0, 9, 18, 1), Sec(r, 0, 16, 1)),
            Enumerable.Range(0, r.Next(3)).Select(_ => KatKur(r, false)).ToArray(), Enumerable.Range(0, r.Next(3)).Select(_ => SesKur(r)).ToArray());
        foreach (var iz in EditTracks.All) if (r.Next(2) == 0) t.SetTrack(iz, IzDurumu(r));
        var damgalar = sureler.Select((_, k) => new SourceStamp(Sec(r, "C:/video & 'ses'", "D:\\çekim") + k + ".mp4", r.NextInt64(1L << 40), 638_000_000_000_000_000 + r.NextInt64(1L << 50))).ToArray();
        var isaretler = Enumerable.Range(0, r.Next(4)).Select(_ => new EditMarker(r.NextInt64(5) * 1000, Sec(r, null, "giriş", "son <1>"))).ToArray();
        var kip = Sec(r, null, "", "Smart", "Fast", "Full", "full", "Baska");
        var ses = Sec(r, -2, -2, -1, 0, 3);
        var p = EditProject.From(damgalar[0], t, kip, damgalar[1..], isaretler, ses);
        girdi = Sabitle(new
        {
            d = KurguDurumu(t), sure, ek = sureler[1..], damga = damgalar.Select(DamgaYaz), isaret = isaretler.Select(m => new object?[] { m.Time, m.Name }), kip, ses,
            iz = EditTracks.All.Select(v => IzDurumuYaz(t.Track(v)))
        });
        return p;
    }

    private static string DuzSatir(EditProject p) => p.ToJson().Replace("\r\n", "\n");

    private static object[] DamgaYaz(SourceStamp s) => new object[] { s.Path, s.Size, s.ModifiedUtcTicks };

    private static object[] YaziFarki(string taban, string yazi)
    {
        var kisa = Math.Min(taban.Length, yazi.Length);
        var bas = 0;
        while (bas < kisa && taban[bas] == yazi[bas]) bas++;
        var son = 0;
        while (son < kisa - bas && taban[^(son + 1)] == yazi[^(son + 1)]) son++;
        return new object[] { bas, son, yazi[bas..^son] };
    }

    private static IEnumerable<JsonNode> ProjeDugumleri(JsonNode kok)
    {
        var cocuklar = kok switch
        {
            JsonObject o => o.Select(p => p.Value),
            JsonArray a => a,
            _ => Enumerable.Empty<JsonNode?>()
        };
        foreach (var c in cocuklar.OfType<JsonNode>().ToArray())
        {
            yield return c;
            foreach (var alt in ProjeDugumleri(c)) yield return alt;
        }
    }

    private static int DuzenleyiciProje(string yol)
    {
        using var y = Yazar(yol);
        var r = new Random(7411);
        var adet = 0;
        void Yaz(object o) { Satir(y, o); adet++; }

        var projeler = new List<string>();
        for (var i = 0; i < ProjeSayisi; i++)
        {
            EditProject p;
            object g;
            string j;
            do
            {
                p = ProjeKur(r, out g);
                j = DuzSatir(p);
            }
            while (j.Contains(": -0,") || j.Contains(": -0\n"));
            projeler.Add(j);
            var geri = EditProject.Parse(j)!;
            var damgalar = p.ExtraSources.Select(e => e.Stamp).Prepend(p.Source).ToArray();
            var degisen = Sec(r, -1, -1, r.Next(damgalar.Length));
            var bozma = r.Next(3);
            SourceStamp? Bak(string ad)
            {
                var s = damgalar.First(d => d.Path == ad);
                if (degisen < 0 || damgalar[degisen].Path != ad) return s;
                return bozma switch { 0 => null, 1 => s with { Size = s.Size + 1 }, _ => s with { ModifiedUtcTicks = s.ModifiedUtcTicks - 1 } };
            }
            var is_ = geri.ToJob(Bak, out var bayat);
            var sinir = r.NextInt64(1_000_000);
            Yaz(new
            {
                tur = "proje", g, j, k = DuzSatir(geri), eksik = geri.MissingLuts, sinir, sigar = geri.FitsIn(sinir), degisen, bozma, bayat,
                is_ = is_ is null ? null : new { yollar = is_.Sources, d = KurguDurumu(is_.Timeline), kip = (int)is_.Mode, ses = is_.AudioTrack, iz = EditTracks.All.Select(v => IzDurumuYaz(is_.Timeline.Track(v))) }
            });
        }

        var klasor = Directory.CreateTempSubdirectory("vidshrink-proje-").FullName;
        try
        {
            File.WriteAllText(Path.Combine(klasor, "var.cube"), "");
            var klasorYazisi = JsonEncodedText.Encode(klasor + Path.DirectorySeparatorChar).ToString();
            int Cesit(string j) => ProjeDugumleri(JsonNode.Parse(j)!).Select(d => System.Text.RegularExpressions.Regex.Replace(d.GetPath(), @"\[\d+\]", "[]")).Distinct().Count();
            foreach (var (t, j) in projeler.OrderByDescending(Cesit).Take(ProjeTabani).Select((j, t) => (t, j)))
            {
                var taban = JsonNode.Parse(j)!.ToJsonString();
                Yaz(new { tur = "taban", taban, cikti = j });
                var sayi = ProjeDugumleri(JsonNode.Parse(j)!).Count();
                for (var n = 0; n < sayi; n++)
                    for (var k = 0; k < 7; k++)
                    {
                        var kok = JsonNode.Parse(j)!;
                        var dugum = ProjeDugumleri(kok).ElementAt(n);
                        if (k == 0)
                        {
                            if (dugum.Parent is JsonObject o) o.Remove(dugum.GetPropertyName());
                            else ((JsonArray)dugum.Parent!).Remove(dugum);
                        }
                        else dugum.ReplaceWith(JsonNode.Parse(Sec(r, ProjeDegerleri)));
                        var girdi = kok.ToJsonString();
                        var p = EditProject.Parse(girdi, klasor);
                        Yaz(new { tur = "bozuk", t, g = YaziFarki(taban, girdi), s = p is null ? null : YaziFarki(j, DuzSatir(p).Replace(klasorYazisi, "K:")), eksik = p?.MissingLuts });
                    }
            }
        }
        finally
        {
            Directory.Delete(klasor, true);
        }

        const string kalip = "{\"version\":1,\"source\":{\"path\":\"a\",\"size\":1,\"modifiedUtcTicks\":2},\"sourceDuration\":9,\"clips\":[{\"start\":0,\"end\":9,\"speed\":#,\"reversed\":false}]}";
        foreach (var ham in HizYazilari) Yaz(new { tur = "hiz", ham, s = (double?)EditProject.Parse(kalip.Replace("#", ham))?.Clips[0].Speed });
        foreach (var ham in new[] { "", " ", "{", "null", "[]", "1", kalip.Replace("#", "1") + ",", kalip.Replace("#", "1").Replace(":1,\"source\"", ":3,\"source\"") })
            Yaz(new { tur = "metin", ham, s = EditProject.Parse(ham) is not null });
        var depo = new EditProjectStore("depo");
        foreach (var ham in new[] { "a.mp4", "A.MP4", "ılık İğne.mp4", "ILIK iğne.mp4", "straße.mkv", "µ ÿ ŉ.mkv", "ſ ς σ.mkv", "ǆ ǅ Ǆ.mkv", "é e\u0301.mkv", "ﬁ ΐ.mkv", "Ⴀ ა ꭰ.mkv", "𐐨 😀.mkv" })
            Yaz(new { tur = "dosyaadi", yol = "C:\\Video\\" + ham, s = Path.GetFileName(depo.PathFor("C:\\Video\\" + ham)) });
        return adet;
    }
}
