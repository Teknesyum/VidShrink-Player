using VidShrink.Core;
using VidShrink.Core.Editing;

namespace VidShrink.CevapAnahtari;

internal static partial class Program
{
    private const int DesenSayisi = 900;
    private const int KayitAdiSayisi = 400;
    private const int ParcaAdiSayisi = 700;
    private const int KurguOnAyarSayisi = 500;

    private static readonly string[] AdParcalari = { "_", "-", ".", " ", "a", "İğne", "--", "__", "(1)", "😀", "ı" };
    private static readonly string[] BozukAdParcalari = { "{", "}", "{x}", "{}", "{AD}", "/", ":", "\t", "\u0001", "{{ad}}", "|" };
    private static readonly string?[] Etiketler = { "Giriş", "giriş", "a/b:c", " ", "", null, null, "Son. ", "??", "x_", "GİRİŞ", "- - tire" };
    private static readonly string[] AdKaynaklari = { "C:/is/bir.mp4", "C:/is/İki.MKV", "C:/is/a.b.mov", "C:/is/uc.webm", "C:/is/dort", "C:/is/.mp4", "C:/is/bes.", "C:/alti.M4V" };

    private static readonly (string Alan, string[] Degerler)[] KurguAyarAlanlari =
    {
        ("width", new[] { "1920", "0", "641", "-2", "8194", "\"5\"", "null" }),
        ("height", new[] { "1080", "0", "361", "8192", "2.5" }),
        ("fps", new[] { "30", "23.976", "0", "240.1", "-1", "null", "\"30\"", "1e999" }),
        ("videoCodec", new[] { "\"libx265\"", "\"libsvtav1\"", "\"vp9\"", "null", "\"LIBX264\"", "5" }),
        ("crf", new[] { "23", "0", "51", "52", "-1", "1.5" }),
        ("audioKbps", new[] { "128", "32", "31", "512", "513", "null" }),
        ("audioOnly", new[] { "true", "false", "null", "1" }),
        ("preset", new[] { "\"slow\"", "4" })
    };

    private static readonly (string Alan, string[] Degerler)[] KurguOnAyarAlanlari =
    {
        ("id", new[] { "\"a\"", "\"720P\"", "\"vertical\"", "\" \"", "null", "3" }),
        ("name", new[] { "\"İğne & 'x'\"", "null", "{}" }),
        ("settings", new[] { "{}", "null", "[]", "\"x\"", "5" })
    };

    private static string RastgeleDesen(Random r, IReadOnlyList<string> yerler)
    {
        var bozuk = r.Next(5) == 0;
        return string.Concat(Enumerable.Range(0, r.Next(0, 7)).Select(_ => r.Next(2) == 0 ? "{" + yerler[r.Next(yerler.Count)] + "}" : Sec(r, bozuk ? BozukAdParcalari : AdParcalari)));
    }

    private static int DuzenleyiciAdlar(string yol)
    {
        using var y = Yazar(yol);
        var r = new Random(977);
        var adet = 0;
        void Yaz(object o) { Satir(y, o); adet++; }
        DateTime An() => new(r.Next(1, 9999), r.Next(1, 13), r.Next(1, 28), r.Next(24), r.Next(60), r.Next(60));
        static int[] AnYaz(DateTime t) => new[] { t.Year, t.Month, t.Day, t.Hour, t.Minute, t.Second };

        for (var i = 0; i < DesenSayisi; i++)
        {
            var parca = i % 3 == 0;
            var desen = RastgeleDesen(r, parca ? AdlandirmaDeseni.ParcaYerTutuculari : AdlandirmaDeseni.YerTutucular);
            var b = new AdBilgisi(Sec(r, "video", "İğne.son", "a_", "", "-b"))
            {
                HedefMb = Sec<double?>(r, null, 0, -1, 8, 9.995, 12.345, 24.5), Crf = Sec<double?>(r, null, null, 23, 22.25, 22.35, 0),
                VideoBitrateK = Sec<int?>(r, null, 0, -4, 1500), Yukseklik = Sec<int?>(r, null, 0, 1080), Tarih = An(),
                Kodek = Sec(r, null, " ", "libx264", "HEVC_nvenc", "libsvtav1", "libvpx-vp9", "Prores_KS", "libx265", "avc1"),
                KareHizi = Sec<double?>(r, null, 0, 23.976, 59.94, 30), KaynakKlasoru = Sec(r, null, " ", "Film: 1/2", " Yaz "), Sayac = Sec<int?>(r, null, 0, 7, 1234),
                Parca = Sec(r, null, "01", "12"), Etiket = Sec(r, Etiketler), Zaman = Sec(r, null, "00h01m02s")
            };
            Yaz(new
            {
                tur = "desen", parca, desen, b = new object?[] { b.Ad, b.HedefMb, b.Crf, b.VideoBitrateK, b.Yukseklik, b.Kodek, AnYaz(b.Tarih), b.KareHizi, b.KaynakKlasoru, b.Sayac, b.Parca, b.Etiket, b.Zaman },
                s = new object?[] { parca ? AdlandirmaDeseni.ParcaHata(desen) : AdlandirmaDeseni.Hata(desen), parca ? AdlandirmaDeseni.ParcaUygula(desen, b) : AdlandirmaDeseni.Uygula(desen, b) }
            });
        }

        for (var i = 0; i < KayitAdiSayisi; i++)
        {
            var desen = RastgeleDesen(r, AdlandirmaDeseni.KayitYerTutuculari);
            var pencere = Sec(r, null, " ", "Tarayıcı - Sayfa", "a:b*c", new string('ş', 59) + " xyz", new string('k', 60), new string('m', 61), "??");
            var an = An();
            var dolu = Sec(r, 0, 0, 1, 3, 12);
            if (i % 100 == 99) { desen = "{sayac}"; dolu = 9999 + i / 100; }
            var gorulen = new List<string>();
            var ad = Path.GetFileName(AdlandirmaDeseni.KayitYolu("C:/k", desen, ".mkv", an, pencere, p => { if (gorulen.Count >= dolu) return false; gorulen.Add(p); return true; }));
            Yaz(new { tur = "kayit", desen, pencere, an = AnYaz(an), dolu, s = new object?[] { AdlandirmaDeseni.KayitHata(desen), ad } });
        }

        for (var i = 0; i < ParcaAdiSayisi; i++)
        {
            var cikti = Sec(r, AdKaynaklari);
            var parcalar = Enumerable.Range(0, r.Next(12) == 0 ? r.Next(100, 103) : r.Next(1, 6)).Select(_ => new SegmentName(r.Next(3) == 0 ? null : Sec(r, Etiketler), Sec(r, -5L, 0L, 1L, EditTime.TicksPerSecond * 59, EditTime.TicksPerSecond * 3725 + 1, EditTime.TicksPerSecond * 400000))).ToArray();
            if (r.Next(4) == 0) parcalar = parcalar.Select(p => p with { Label = null }).ToArray();
            var desen = r.Next(3) == 0 ? AdlandirmaDeseni.ParcaVarsayilan : RastgeleDesen(r, AdlandirmaDeseni.ParcaYerTutuculari.Where(a => a != "tarih").ToArray());
            var dolu = Sec(r, 0, 0, 1, 2, 4);
            Func<string, bool> Var() { var kalan = dolu; return _ => kalan-- > 0; }
            Yaz(new
            {
                tur = "parca", cikti, desen, dolu, parcalar = parcalar.Select(p => new object?[] { p.Label, p.Start }),
                s = new object?[] { EditOutputName.For(cikti, Var()), EditOutputName.Extension(cikti), EditOutputName.Segments(cikti, parcalar.Length, Var()), EditOutputName.Segments(cikti, parcalar, desen, Var()), parcalar.Select(p => EditOutputName.Stamp(p.Start)) }
            });
        }

        void KurguOnAyari(string metin)
        {
            var sonuc = OnAyarDene(() => Satirli(EditExportPresetLibrary.Serialize(EditExportPresetLibrary.Parse(metin))), out var yazilir);
            if (yazilir) Yaz(new { tur = "onayar", metin, sonuc });
        }

        string Zarf(string icerik) => $"{{\"schema\":1,\"kind\":\"{EditExportPresetLibrary.FileKind}\",\"presets\":[{icerik}]}}";
        foreach (var z in Zarflar) { KurguOnAyari(z); KurguOnAyari(z.Replace(ConversionPresetLibrary.FileKind, EditExportPresetLibrary.FileKind)); }
        KurguOnAyari($"{{\"schema\":2,\"kind\":\"{EditExportPresetLibrary.FileKind}\",\"presets\":[]}}");
        foreach (var (alan, degerler) in KurguOnAyarAlanlari)
            foreach (var d in degerler)
                KurguOnAyari(Zarf($"{{{(alan == "id" ? "" : "\"id\":\"a\",")}\"{alan}\":{d}}}"));
        foreach (var (alan, degerler) in KurguAyarAlanlari)
            foreach (var d in degerler)
                KurguOnAyari(Zarf($"{{\"id\":\"a\",\"settings\":{{\"{alan}\":{d}}}}}"));
        for (var i = 0; i < KurguOnAyarSayisi; i++)
            KurguOnAyari(Zarf(string.Join(",", Enumerable.Range(0, r.Next(1, 3)).Select(_ => AlanliOnAyar(r, KurguOnAyarAlanlari).Replace("{}", AlanliOnAyar(r, KurguAyarAlanlari).Replace("\"id\"", "\"x\""))))));

        var dosya = Path.Combine(Path.GetDirectoryName(Path.GetFullPath(yol))!, "kurgu-onayar-deneme.json");
        File.Delete(dosya);
        for (var i = 0; i < 40; i++)
        {
            var onayar = new EditExportPreset { Id = Sec(r, "a", "A", "b", "ı", "I", "1080P", " "), Name = Sec(r, null, "Ad"), Settings = new EditExportSettings { Width = Sec(r, 0, 1280, 3), Height = Sec(r, 0, 720), Fps = Sec(r, 0, 29.97), Crf = Sec(r, 18, 30) } };
            Yaz(new { tur = "kaydet", o = new object?[] { onayar.Id, onayar.Name, onayar.Settings.Width, onayar.Settings.Height, onayar.Settings.Fps, onayar.Settings.Crf }, sonuc = OnAyarDene(() => Satirli(EditExportPresetLibrary.Serialize(EditExportPresetLibrary.SaveUser(onayar, dosya))), out _) });
        }
        File.Delete(dosya);
        Yaz(new { tur = "gomulu", sonuc = Satirli(EditExportPresetLibrary.Serialize(EditExportPresetLibrary.BuiltIn)) });
        return adet;
    }
}
