using System.Text;
using VidShrink.Core;

namespace VidShrink.CevapAnahtari;

internal static partial class Program
{
    private const int IzlemeKosuSayisi = 700;
    private const int IzlemeDurumSayisi = 600;
    private const string IzlemeKlasoru = "/izle";
    private const string IzlemeCiktisi = "/cikti";

    private sealed record IzlemeIslemi(string Is, string Ad, long Boy, long Zaman, bool Kilitli);
    private sealed record IzlemeSonucu(int Kod, bool Basarili, string? Cikti, string? Hata, bool Iptal, IzlemeIslemi[] Sirada);

    private sealed class SahteIzleme : IWatchFileSystem, IWatchClock
    {
        public readonly SortedDictionary<string, (WatchFileStamp Damga, bool Kilitli)> Dosyalar = new(StringComparer.Ordinal);
        public readonly SortedDictionary<string, string> Yazilar = new(StringComparer.Ordinal);
        public readonly CancellationTokenSource Iptal = new();
        public readonly List<string> Silinenler = new();
        public Queue<(long Gecen, IzlemeIslemi[] Isler)> Adimlar = new();
        public Func<string, bool> Yazilamaz = _ => false;
        public bool Tasinamaz;
        public DateTime UtcNow { get; private set; } = new(2026, 12, 30, 1, 2, 3, DateTimeKind.Utc);

        public void Uygula(IEnumerable<IzlemeIslemi> isler)
        {
            foreach (var i in isler)
                if (i.Is == "sil") Dosyalar.Remove(IzlemeKlasoru + "/" + i.Ad);
                else Dosyalar[IzlemeKlasoru + "/" + i.Ad] = (new WatchFileStamp(i.Boy, UtcNow.Date.AddTicks(i.Zaman)), i.Kilitli);
        }

        public Task Delay(TimeSpan sure, CancellationToken ct)
        {
            if (!Adimlar.TryDequeue(out var adim)) Iptal.Cancel();
            ct.ThrowIfCancellationRequested();
            UtcNow = UtcNow.AddTicks(adim.Gecen);
            Uygula(adim.Isler);
            return Task.CompletedTask;
        }

        public bool DirectoryExists(string yol) => true;
        public void CreateDirectory(string yol) { }
        public IEnumerable<string> EnumerateFiles(string klasor) => Dosyalar.Keys.Reverse().ToList();
        public WatchFileStamp? Stat(string yol) => Dosyalar.TryGetValue(yol, out var d) ? d.Damga : null;
        public bool IsLocked(string yol) => Dosyalar[yol].Kilitli;
        public bool FileExists(string yol) => Yazilar.ContainsKey(yol);
        public string ReadAllText(string yol) => Yazilar[yol];

        public void WriteAllTextAtomic(string yol, string icerik)
        {
            if (Yazilamaz(yol)) throw new IOException("yazılamadı");
            Yazilar[yol] = icerik;
        }

        public void Move(string kaynak, string hedef)
        {
            if (Tasinamaz) throw new IOException("taşınamadı");
            Yazilar.Remove(kaynak, out var icerik);
            Yazilar[hedef] = icerik!;
        }

        public void Delete(string yol)
        {
            Silinenler.Add(yol);
            Yazilar.Remove(yol);
        }
    }

    private static readonly string[] IzlemeAdlari =
    {
        "a.mp4", "A.MP4", "b.mkv", "ışık.MOV", "IŞIK.mov", "tatil.mp4", "a_shrunk.mp4", "c.txt", ".gizli.mp4", "uzantisiz", "z.M2TS", "é.webm", "É.webm", "😀.gif", "\uE000.gif"
    };

    private static object?[] KayitYaz(WatchEntry e) => new object?[]
    {
        e.Name, e.Length, e.Failed, e.Retried, e.ExitCode, e.Output, e.Error, e.ProcessedUtc.Ticks
    };

    private static object DurumYaz(WatchState d) => new { surum = d.Version, kayitlar = d.Processed.Select(KayitYaz).ToArray() };

    private static readonly (string Alan, string[] Degerler)[] KayitAlanlari =
    {
        ("name", new[] { "\"a.mp4\"", "\"A.mp4\"", "\"b.mkv\"", "\"\\u0131\\u015f\\u0131k.mov\"", "\"tatil.mp4\"" }),
        ("length", new[] { "100", "200", "100", "9223372036854775807" }),
        ("failed", new[] { "true", "false" }),
        ("retried", new[] { "true", "false", "false" }),
        ("exitCode", new[] { "0", "1", "3" }),
        ("output", new[] { "\"a_shrunk.mp4\"", "\"A_SHRUNK.mp4\"", "null" }),
        ("error", new[] { "\"ağ <yok>\"", "null" }),
        ("processedUtc", new[] { "\"2026-12-29T08:09:10Z\"", "\"2026-12-29T08:09:10.1234567Z\"", "\"2026-12-29T08:09:10.5Z\"" })
    };

    private static readonly (string Alan, string[] Degerler)[] KayitBozuklari =
    {
        ("name", new[] { "null", "\"\"", "\" \\t\"", "5" }),
        ("Name", new[] { "\"x\"" }),
        ("length", new[] { "\"5\"", "1.5", "1e2", "null", "-3", "9223372036854775808" }),
        ("failed", new[] { "0", "null", "\"true\"" }),
        ("exitCode", new[] { "2147483648", "1.0", "null" }),
        ("output", new[] { "3", "{}", "\"\"" }),
        ("error", new[] { "[]", "false" }),
        ("processedUtc", new[] { "\"olmaz\"", "null", "5", "\"\"", "\"2026-13-01T00:00:00Z\"" }),
        ("fazla", new[] { "{\"a\":[1]}" })
    };

    private static readonly string[] BozukDurumlar =
    {
        "", " ", "{ bozuk", "null", "[]", "5", "\"x\"", "{}", "{\"version\":1}", "{\"processed\":[]}", "{\"version\":2,\"processed\":[]}",
        "{\"version\":1,\"processed\":null}", "{\"version\":1,\"processed\":[null]}", "{\"version\":1,\"processed\":[{}]}",
        "{\"version\":1,\"processed\":{}}", "{\"version\":\"1\",\"processed\":[]}", "{\"version\":null,\"processed\":[]}",
        "{\"version\":1,\"processed\":[],}", "{\"version\":1,\"processed\":[]} x", "// not\n{\"processed\":[]}", "{\"Processed\":[{\"name\":\"\"}],\"processed\":[]}",
        "{\"version\":1,\"processed\":[{\"name\":\"a.mp4\"}]}"
    };

    private static string RasgeleDurum(Random r, bool bozulabilir)
    {
        var kayitlar = Enumerable.Range(0, r.Next(4)).Select(_ =>
        {
            var alanlar = KayitAlanlari.Select(a => $"\"{a.Alan}\":{a.Degerler[r.Next(a.Degerler.Length)]}").ToList();
            if (bozulabilir && r.Next(2) == 0)
            {
                var (alan, degerler) = KayitBozuklari[r.Next(KayitBozuklari.Length)];
                alanlar.RemoveAll(x => x.StartsWith($"\"{alan}\":", StringComparison.Ordinal));
                if (r.Next(4) != 0) alanlar.Add($"\"{alan}\":{degerler[r.Next(degerler.Length)]}");
            }
            return "{" + string.Join(",", alanlar) + "}";
        });
        return $"{{\"version\":1,\"processed\":[{string.Join(",", kayitlar)}]}}";
    }

    private static IzlemeIslemi[] RasgeleIsler(Random r, int azami)
        => Enumerable.Range(0, r.Next(azami + 1)).Select(_ => new IzlemeIslemi(
            r.Next(6) == 0 ? "sil" : "koy", IzlemeAdlari[r.Next(IzlemeAdlari.Length)],
            r.Next(8) == 0 ? 0 : r.Next(1, 3) * 100, r.Next(3), r.Next(7) == 0)).ToArray();

    private static int Izleme(string yol)
    {
        using var y = Yazar(yol);
        var adet = 0;
        void Ekle(object o) { Satir(y, o); adet++; }
        var r = new Random(83);

        foreach (var ad in IzlemeAdlari.Concat(new[] { "a.MP4 ", "a.mp4.tmp", "a.", "", ".mp4", "x.3GP", "x.ts", "x.mpeg", "x.mp3", "k/.b/c.avi", "a.gİf" }))
            Ekle(new { tur = "aday", ad, sonuc = WatchFolder.IsCandidate(ad) });

        foreach (var klasor in new[] { @"C:\izle\gelen", @"c:\IZLE\gelen\", @"C:\izle\..\ışık\Çığ", @"D:\", @"\\sunucu\pay\İzle" })
            Ekle(new
            {
                tur = "anahtar", klasor,
                duyarsiz = WatchFolder.StateKey(klasor, StringComparison.OrdinalIgnoreCase),
                duyarli = WatchFolder.StateKey(klasor, StringComparison.Ordinal)
            });

        var adaylar = new[] { "/izle/d.json", "/cikti/d.json", "/yedek/d.json" };
        for (var i = 0; i < IzlemeDurumSayisi; i++)
        {
            var fs = new SahteIzleme { Tasinamaz = i % 5 == 0 };
            var metinler = adaylar.Select((_, k) => k == 0 || r.Next(3) == 0
                ? i < BozukDurumlar.Length ? BozukDurumlar[i] : RasgeleDurum(r, true)
                : null).ToArray();
            if (r.Next(4) == 0) metinler[0] = null;
            var kapali = adaylar.Select(_ => r.Next(3) == 0).ToArray();
            for (var k = 0; k < adaylar.Length; k++)
                if (metinler[k] is { } m) fs.Yazilar[adaylar[k]] = m;
            fs.Yazilamaz = p => adaylar.Where((_, k) => kapali[k]).Any(a => p.StartsWith(a, StringComparison.Ordinal));
            var yazilabilir = adaylar.FirstOrDefault(a => !fs.Yazilamaz(a));
            var secilen = yazilabilir ?? adaylar[0];
            var kaynak = fs.FileExists(secilen) ? secilen : adaylar.FirstOrDefault(fs.FileExists);
            var yuk = kaynak is null ? new WatchStateLoad(new WatchState(), null) : WatchFolder.LoadState(fs, kaynak, fs.UtcNow);
            Ekle(new { tur = "durum", metinler, kapali, tasinamaz = fs.Tasinamaz, secilen, yazilir = yazilabilir is not null, yedek = yuk.CorruptBackup, durum = DurumYaz(yuk.State), kalan = fs.Yazilar });
        }

        for (var i = 0; i < IzlemeKosuSayisi; i++)
        {
            var fs = new SahteIzleme();
            var durum = r.Next(3) == 0 ? RasgeleDurum(r, false) : null;
            var ilk = RasgeleIsler(r, 5);
            var adimlar = Enumerable.Range(0, r.Next(3, 12)).Select(_ => (Gecen: r.Next(4) * 10_000_000L, Isler: r.Next(3) == 0 ? RasgeleIsler(r, 2) : Array.Empty<IzlemeIslemi>())).ToArray();
            var sonuclar = Enumerable.Range(0, 12).Select(k =>
            {
                var basarili = r.Next(3) != 0;
                return new IzlemeSonucu(basarili ? r.Next(3) : 1, basarili, r.Next(5) == 0 ? null : $"{IzlemeCiktisi}/{IzlemeAdlari[r.Next(IzlemeAdlari.Length)]}",
                    basarili ? null : "hata " + k, r.Next(12) == 0, r.Next(4) == 0 ? RasgeleIsler(r, 2) : Array.Empty<IzlemeIslemi>());
            }).ToArray();
            var yazilmaz = r.Next(6) == 0;
            var birKez = r.Next(2) == 0;
            var oturma = r.Next(4) * 10_000_000L;
            if (durum is not null) fs.Yazilar["/izle/d.json"] = durum;
            var yuk = WatchFolder.LoadState(fs, "/izle/d.json", fs.UtcNow);
            fs.Yazilamaz = _ => yazilmaz;
            fs.Uygula(ilk);
            fs.Adimlar = new Queue<(long, IzlemeIslemi[])>(adimlar);
            var izleyici = new WatchFolder(new WatchOptions
            {
                WatchDirectory = IzlemeKlasoru, OutputDirectory = IzlemeCiktisi, StatePath = "/izle/d.json",
                StableFor = TimeSpan.FromTicks(oturma), Once = birKez
            }, fs, fs, yuk.State);
            var gunluk = new List<object?[]>();
            var sira = 0;
            var sonuc = izleyici.RunAsync((yolu, ct) =>
            {
                var s = sonuclar[sira++ % sonuclar.Length];
                if (s.Cikti is { } c) fs.Yazilar[c] = "video";
                fs.Uygula(s.Sirada);
                if (s.Iptal) fs.Iptal.Cancel();
                return Task.FromResult(new WatchOutcome(s.Kod, s.Basarili, s.Cikti, s.Hata));
            }, e => gunluk.Add(new object?[] { e.Kind.ToString(), e.Path, e.Detail }), fs.Iptal.Token).GetAwaiter().GetResult();
            Ekle(new
            {
                tur = "kosu", durum, ilk, adimlar = adimlar.Select(a => new object[] { a.Gecen, a.Isler }).ToArray(), sonuclar, yazilmaz, birKez, oturma,
                gunluk, sonuc = sonuc.ToString(), basarisiz = izleyici.FailedCount, cakisan = izleyici.CollidedCount,
                son = DurumYaz(izleyici.State), yazi = Satirli(WatchFolder.Serialize(izleyici.State)), silinen = fs.Silinenler
            });
        }
        return adet;
    }
}
