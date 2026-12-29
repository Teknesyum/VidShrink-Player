using System.Globalization;
using System.Reflection;
using System.Text;
using System.Text.Json;
using VidShrink.Core;

namespace VidShrink.CevapAnahtari;

internal static partial class Program
{
    private const int SurumCiftiSayisi = 400;
    private const int ManifestSayisi = 500;
    private const int AyarSayisi = 700;
    private const int SaglikSayisi = 300;

    private static readonly string[] Surumler =
    {
        "0.0.3", "0.0.4", "v0.0.3", "V1.2", "1.2.0", "1.2.0.0", "1.2.0.1", "1.2.0.0.9", "1.2.0.0.x", "1.10", "1.9", "0.1.0+abc", "0.1.0-beta",
        "0.1.0-beta+x-y", "0.1.0-alpha", "0.1.0-", "0.1.0-Beta", "0.1.0-beta.10", "0.1.0-beta.9", "0.1.0-é", "0.1.0-z", "", "  ", "v", "vv1", ".", "1..2",
        ".1.2.", " 1.2.3 ", "v 1.2", "1. 2", "1.a", "2147483647", "2147483648", "1.2.3-rc-1", "+1", "-1", "1,2", "١.٢", "0", "0.0.0", "1\t.2", "0.1.0-😀", "0.1.0-\uffee"
    };

    private static readonly string?[] Mimariler =
    {
        null, "", " ", "X64", "x64", "AMD64", " amd64 ", "x86_64", "EM64T", "Arm64", "AARCH64", "X86", "i386", "i486", "i586", "I686", "Arm", "armv6l", "armv7l", "Wasm", "S390x", "x 64"
    };

    private static readonly (string Alan, string[] Degerler)[] ManifestAlanlari =
    {
        ("version", new[] { "\"0.0.3\"", "\"0.0.4\"", "\"\"", "null", "3" }),
        ("commit", new[] { "\"abc\"", "null", "5" }),
        ("built", new[] { "\"2026-12-20T10:11:12Z\"", "\"2026-12-20T10:11:12.1234567+03:00\"", "\"2024-02-29T23:59:59.5-05:30\"", "\"dün\"", "\"2026-13-01T00:00:00Z\"", "\"2026-02-29T00:00:00Z\"", "null", "4" }),
        ("rid", new[] { "\"win-x64\"", "null", "true" }),
        ("launcher", new[] { "[]", "null", "[{\"path\":\"VidShrinkPlayer.exe\",\"sha256\":\"AA\",\"size\":7}]", "[{\"path\":\" \",\"sha256\":\"aa\",\"size\":7}]" }),
        ("shell", new[] { "[]", "{}", "[{\"path\":\"a/b.dll\",\"sha256\":\"0f\",\"size\":0}]" })
    };

    private static readonly string[] ManifestDosyalari =
    {
        "{\"path\":\"a.dll\",\"sha256\":\"ABCDEF\",\"size\":12}", "{\"path\":\"alt\\\\b.dll\",\"sha256\":\"0a\",\"size\":9999999999}",
        "{\"path\":\"alt/ç.json\",\"sha256\":\"1b\",\"size\":-1,\"fazla\":[1]}", "{\"path\":\"\",\"sha256\":\"1b\",\"size\":1}", "{\"path\":\"x\",\"sha256\":null,\"size\":1}",
        "{\"path\":\"x\",\"sha256\":\"1\",\"size\":1.5}", "{\"path\":\"x\",\"sha256\":\"1\",\"size\":\"1\"}", "{\"path\":\"x\",\"sha256\":\"1\"}", "{\"sha256\":\"1\",\"size\":1}", "5", "null"
    };

    private static readonly string[] BozukMetinler = { "", " ", "null", "5", "\"x\"", "[]", "[{}]", "{}", "{", "{\"version\":\"1\"", "{\"version\":\"1\",}", "{\"version\":\"1\"} x", "// a\n{\"version\":\"1\"}" };

    private static readonly string[] SayiDegerleri = { "0", "1", "2", "-3", "1.0", "1e2", "2147483648", "null", "99" };
    private static readonly string[] OndalikDegerleri = { "8", "8.50", "0", "-1.25", "1e3", "1e20", "1e-7", "1e999", "null", "0.1", "123456789012345678" };
    private static readonly string[] IkiliDegerler = { "true", "false", "null", "1", "\"true\"" };
    private static readonly string[] YaziDegerleri = { "\"tr\"", "\"\"", "\"  \"", "null", "5", "\"İğne <b> & 'x' + `y` \\\"z\\\" \\n\\u0001\"", "\"😀\"", "\"640x360\"" };

    private static readonly string[] AyarSayilari =
    {
        "intent", "codec", "fixedResolution", "fillPolicy", "hdrPolicy", "qualityMode", "qualityValue", "container", "convertCodec",
        "resolution", "convertFps", "convertAudio", "shareTarget", "shareRetention"
    };
    private static readonly string[] AyarOndaliklari = { "targetMb", "qualityTarget" };
    private static readonly string[] AyarIkilileri = { "autoUpdate", "fastGpu", "chipSizeCapped", "mayLowerResolution", "whatsAppCompatible", "mayLowerFps", "autoUpdateDefaultOn", "autoUpdateDefaultOnMac" };
    private static readonly string[] AyarYazilari = { "language", "convertCodecName", "customResolution", "customFps", "audioBitrate", "trimStart", "trimEnd" };

    private static string RasgeleNesne(Random r, IEnumerable<(string Alan, string[] Degerler)> alanlar, double oran, string ek = "")
    {
        var parcalar = alanlar.Where(_ => r.NextDouble() < oran).Select(a => $"\"{a.Alan}\":{a.Degerler[r.Next(a.Degerler.Length)]}").ToList();
        if (ek.Length > 0) parcalar.Insert(r.Next(parcalar.Count + 1), ek);
        return "{" + string.Join(r.Next(2) == 0 ? "," : ",\n ", parcalar) + "}";
    }

    private static object?[] DosyalariYaz(IReadOnlyList<ManifestFile> d) => d.Select(f => (object?)new object[] { f.Path, f.Sha256, f.Size }).ToArray();

    private static object ManifestOku(string metin)
    {
        try
        {
            var m = UpdateCheck.ParseManifest(metin);
            return new
            {
                m.Version, m.Commit, m.Rid,
                built = m.Built == DateTimeOffset.MinValue ? null : m.Built.ToString("O", CultureInfo.InvariantCulture),
                files = DosyalariYaz(m.Files), launcher = DosyalariYaz(m.Launcher), shell = DosyalariYaz(m.Shell)
            };
        }
        catch (InvalidDataException) { return new { hata = true }; }
    }

    private static object?[] AyarYaz(UpdateSettings s) => new object?[]
    {
        s.AutoUpdate, s.FastGpu, s.Language, s.TargetMb, s.QualityTarget, s.Intent, s.ChipSizeCapped, s.Codec, s.MayLowerResolution,
        s.FixedResolution, s.WhatsAppCompatible, s.MayLowerFps, s.FillPolicy, s.HdrPolicy, s.QualityMode, s.QualityValue, s.Container,
        s.ConvertCodec, s.ConvertCodecName, s.Resolution, s.CustomResolution, s.ConvertFps, s.CustomFps, s.ConvertAudio, s.AudioBitrate,
        s.TrimStart, s.TrimEnd, s.ShareTarget, s.ShareRetention
    };

    private static object AyarOku(string dosya, string metin)
    {
        File.WriteAllText(dosya, metin);
        UpdateSettings ayar;
        try { ayar = UpdateSettings.Load(dosya); }
        catch (InvalidOperationException) { return new { atar = true }; }
        ayar.Save(dosya);
        return new { ayar = AyarYaz(ayar), yazi = Satirli(File.ReadAllText(dosya)) };
    }

    private static object SaglikYaz(UpdateHealth h) => new object?[]
    {
        h.LastSuccess?.ToString("O", CultureInfo.InvariantCulture), h.FailingSince?.ToString("O", CultureInfo.InvariantCulture), h.Failures, h.LastError, h.Stuck
    };

    private static int Guncelleme(string yol)
    {
        using var y = Yazar(yol);
        var adet = 0;
        void Ekle(object o) { Satir(y, o); adet++; }
        var r = new Random(71);

        foreach (var a in Surumler) Ekle(new { tur = "surum", aday = a, eski = "0.1.0", yeni = UpdateCheck.IsNewer(a, "0.1.0"), ters = UpdateCheck.IsNewer("0.1.0", a) });
        for (var i = 0; i < SurumCiftiSayisi; i++)
        {
            var (a, b) = (Surumler[r.Next(Surumler.Length)], Surumler[r.Next(Surumler.Length)]);
            Ekle(new { tur = "surum", aday = a, eski = b, yeni = UpdateCheck.IsNewer(a, b), ters = UpdateCheck.IsNewer(b, a) });
        }

        foreach (var a in Mimariler)
        foreach (var b in new[] { null, "AMD64", "yok" })
        foreach (var c in new[] { null, "x86" })
        foreach (var d in new[] { true, false })
        {
            var k = ArchitectureChoice.Decide(a, b, c, d);
            Ekle(new { tur = "mimari", girdi = new object?[] { a, b, c, d }, sonuc = new object[] { k.Architecture, k.Outcome == ArchitectureOutcome.Assumed, k.NoteKey } });
        }

        foreach (var p in new[] { "windows", "macos", "linux" })
        foreach (var m in new[] { "x64", "arm64", "x86" })
        {
            var rid = UpdateCheck.RidFor(p, m);
            Ekle(new
            {
                tur = "adlar", platform = p, mimari = m, rid, yayinda = UpdateCheck.ReleasedRids.Contains(rid),
                adlar = new[] { UpdateCheck.ManifestAssetName(rid), UpdateCheck.ArchiveAssetName(rid), UpdateCheck.LauncherArchiveAssetName(rid), UpdateCheck.PackageAssetName(rid), UpdateCheck.ChecksumsAssetName(rid) },
                adres = UpdateCheck.LatestAssetUrl(UpdateCheck.ManifestAssetName(rid))
            });
        }

        foreach (var m in BozukMetinler) Ekle(new { tur = "manifest", metin = m, sonuc = ManifestOku(m) });
        for (var i = 0; i < ManifestSayisi; i++)
        {
            var saglam = i % 2 == 0;
            var dosyalar = "\"files\":[" + string.Join(",", Enumerable.Range(0, r.Next(4)).Select(_ => ManifestDosyalari[r.Next(saglam ? 3 : ManifestDosyalari.Length)])) + "]";
            var metin = saglam
                ? RasgeleNesne(r, ManifestAlanlari.Skip(1).Select(a => (a.Alan, a.Degerler.Take(3).Where(d => d is not ("5" or "true")).ToArray())), 0.7, "\"version\":\"0.0.4\"," + dosyalar)
                : RasgeleNesne(r, ManifestAlanlari, 0.8, dosyalar);
            Ekle(new { tur = "manifest", metin, sonuc = ManifestOku(metin) });
        }

        var klasor = Directory.CreateTempSubdirectory("vidshrink-anahtar-");
        try
        {
            var dosya = Path.Combine(klasor.FullName, "settings.json");
            foreach (var m in BozukMetinler) Ekle(new { tur = "ayar", metin = m, sonuc = AyarOku(dosya, m) });
            for (var i = 0; i < AyarSayisi; i++)
            {
                var alanlar = AyarSayilari.Select(a => (a, SayiDegerleri.Where(d => d != "null").ToArray()))
                    .Concat(AyarOndaliklari.Select(a => (a, OndalikDegerleri.Where(d => d != "null").ToArray())))
                    .Concat(AyarIkilileri.Select(a => (a, IkiliDegerler)))
                    .Concat(AyarYazilari.Select(a => (a, YaziDegerleri)))
                    .Append(("bilinmeyen", new[] { "1.50", "{\"a\":[1,{\"b\":null}],\"c\":{}}", "\"ş\"", "[]" })).ToArray();
                r.Shuffle(alanlar);
                if (i % 20 == 0) alanlar[r.Next(alanlar.Length)].Item2 = new[] { "\"x\"" };
                var metin = RasgeleNesne(r, alanlar, 0.4);
                Ekle(new { tur = "ayar", metin, sonuc = AyarOku(dosya, metin) });
            }

            var gocer = typeof(UpdateSettings).GetMethod("MigratesOff", BindingFlags.NonPublic | BindingFlags.Static)!;
            foreach (var metin in new[] { "{}", "{\"autoUpdateDefaultOn\":true}", "{\"autoUpdateDefaultOnMac\":null}", "{\"autoUpdateDefaultOn\":0,\"autoUpdateDefaultOnMac\":true}" })
            {
                using var belge = JsonDocument.Parse(metin);
                Ekle(new
                {
                    tur = "goc", metin,
                    sonuc = new[] { (true, false), (false, true), (false, false) }.Select(p => gocer.Invoke(null, new object[] { belge.RootElement, p.Item1, p.Item2 })).ToArray()
                });
            }

            var saglikDosyasi = UpdateHealth.PathFor(dosya);
            (string, string[])[] saglikAlanlari =
            {
                ("lastSuccess", new[] { "\"2026-12-20T10:11:12.1234567+03:00\"", "\"2026-12-20T10:11:12.0000000+00:00\"", "\"2026-12-20T10:11:12Z\"", "\"olmaz\"", "null", "5" }),
                ("failingSince", new[] { "\"2026-01-02T03:04:05.6000000-02:30\"", "\"\"", "\"2026-01-02T03:04:05.61Z\"" }),
                ("failures", new[] { "0", "1", "2", "3", "7", "-4", "1.5", "\"2\"", "null" }),
                ("lastError", new[] { "\"ağ yok\"", "\"\"", "null", "3" })
            };
            var an = new DateTimeOffset(2026, 12, 29, 8, 9, 10, TimeSpan.FromHours(3)).AddTicks(1234);
            for (var i = 0; i < SaglikSayisi; i++)
            {
                var metin = i < BozukMetinler.Length ? BozukMetinler[i] : RasgeleNesne(r, saglikAlanlari, 0.75);
                File.WriteAllText(saglikDosyasi, metin);
                var okunan = SaglikYaz(UpdateHealth.Load(dosya));
                UpdateHealth.RecordFailure(dosya, an, "takas düştü");
                var dusus = SaglikYaz(UpdateHealth.Load(dosya));
                UpdateHealth.RecordSuccess(dosya, an);
                Ekle(new { tur = "saglik", metin, okunan, dusus, basari = SaglikYaz(UpdateHealth.Load(dosya)) });
            }

            foreach (var durum in Enum.GetValues<UpdateBadgeState>())
                Ekle(new { tur = "rozet", durum = durum.ToString(), sonuc = UpdateBadge.Compose(durum, "Güncel", an) });
        }
        finally { klasor.Delete(true); }
        return adet;
    }
}
