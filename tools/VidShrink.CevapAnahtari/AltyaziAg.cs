using System.Globalization;
using System.Net;
using System.Text;
using VidShrink.Core;
using VidShrink.Core.Share;
using VidShrink.Core.Subtitles;

namespace VidShrink.CevapAnahtari;

internal static partial class Program
{
    private const long AltyaziSimdi = 1_800_000_000;
    private static readonly int[] TekBaytliSayfalar = { 874, 1250, 1251, 1252, 1253, 1254, 1255, 1256, 1257, 1258 };

    private static int AltyaziKodlama(string yol)
    {
        using var y = Yazar(yol);
        Encoding.RegisterProvider(CodePagesEncodingProvider.Instance);
        var adet = 0;
        void Yaz(object deger) { Satir(y, deger); adet++; }

        foreach (var sayfa in TekBaytliSayfalar)
        {
            var kod = Encoding.GetEncoding(sayfa);
            Yaz(new { tur = "sayfa", sayfa, harfler = Enumerable.Range(128, 128).Select(b => (int)kod.GetString(new[] { (byte)b })[0]).ToArray() });
        }

        foreach (var dil in Diller())
            Yaz(new { tur = "dil", dil, sayfa = CultureInfo.GetCultureInfo(dil).TextInfo.ANSICodePage });

        const string metin = "1\r\n00:00:01,000 --> 00:00:02,000\r\nIşığı söndür, çağrı geldi 🎬\r\n";
        byte[] Hex(string s) => Convert.FromHexString(s.Replace(" ", ""));
        byte[] Birlestir(params byte[][] p) => p.SelectMany(b => b).ToArray();
        byte[] Kod(string ad, string s) => Encoding.GetEncoding(ad).GetBytes(s);
        var girdiler = new List<byte[]>
        {
            Array.Empty<byte>(), Kod("utf-8", metin), Birlestir(Hex("EFBBBF"), Kod("utf-8", metin)), Hex("EFBBBF FF"),
            Birlestir(Hex("FFFE"), Kod("utf-16", metin)), Birlestir(Hex("FEFF"), Kod("utf-16BE", metin)),
            Birlestir(Hex("FFFE0000"), Kod("utf-32", metin)), Birlestir(Hex("0000FEFF"), Kod("utf-32BE", metin)),
            Kod("utf-16", metin), Kod("utf-16BE", metin), Kod("utf-16", "аб"), Kod("utf-16", new string('я', 40) + "ab"),
            Hex("00"), Hex("4100"), Hex("0041"), Hex("410042"), Hex("41424300"), Hex("00004142"), Hex("FFFE"), Hex("FEFF"),
            Hex("FFFE 3DD8 4100"), Hex("FFFE 41"), Hex("FFFE 3DD8 41"), Hex("FFFE 3DD8"), Hex("FFFE 00DC 4100"), Hex("FFFE 3DD8 3DD8 00DC"),
            Hex("FEFF D83D 0041"), Hex("FEFF 00"), Hex("FEFF D83D DC"),
            Hex("FFFE0000 41000000 41"), Hex("FFFE0000 4100"), Hex("FFFE0000 00D80000 41000000"), Hex("FFFE0000 00001100"), Hex("FFFE0000 FFFFFFFF 42000000"),
            Hex("FFFE0000 410000"), Hex("0000FEFF 0000D800 00000041"), Hex("0000FEFF 000000"),
            Kod("windows-1254", "Işığı söndür"), Kod("windows-1251", "Привет"), Hex("C3"), Hex("C080"), Hex("EDA080"), Hex("F4908080"), Hex("8081"),
            Hex("41FF42"), Enumerable.Range(1, 255).Select(b => (byte)b).ToArray()
        };
        var uzun = Kod("utf-16", new string('a', 2100));
        for (var i = 4096; i < uzun.Length; i++) uzun[i] = 0x41;
        girdiler.Add(uzun);
        foreach (var girdi in girdiler)
            foreach (var sayfa in new[] { 1254, 1251, 0, 65001, 932, 99999 })
            {
                var okunan = SubtitleCharset.Read(girdi, sayfa);
                Yaz(new { tur = "oku", girdi = Convert.ToHexString(girdi), sayfa, sonuc = okunan.Kind.ToString(), ad = okunan.Name, yazi = okunan.Text });
            }

        string Govde(string json, bool dolgu = false)
        {
            var b = Convert.ToBase64String(Encoding.UTF8.GetBytes(json)).Replace('+', '-').Replace('/', '_');
            return dolgu ? b : b.TrimEnd('=');
        }
        foreach (var belirtec in new[]
                 {
                     "", " ", "a.b", "a.b.c.d", "a.!!.c", "a.QQ.c", "a.Q.c", "a..c", "a." + Govde("{\"exp\":1800000000}") + ".c", "a." + Govde("{\"exp\":1800000000}", true) + ".c",
                     "a." + Govde("{\"exp\":0}") + ".c", "a." + Govde("{\"exp\":-5}") + ".c", "a." + Govde("{\"exp\":1.5}") + ".c", "a." + Govde("{\"exp\":253402300799}") + ".c",
                     "a." + Govde("{\"exp\":253402300800}") + ".c", "a." + Govde("{\"exp\":99999999999999999999}") + ".c", "a." + Govde("[1]") + ".c", "a." + Govde("{\"ad\":\"ığüşöç??>>\",\"exp\":1800000001}") + ".c",
                     "a." + Govde("{\"exp\":1}") + "\n.c", "a." + Govde("{\"exp\":1800000000,}") + ".c"
                 })
            Yaz(new { tur = "omur", girdi = Convert.ToHexString(Encoding.UTF8.GetBytes(belirtec)), biter = JwtClaims.Expiry(belirtec)?.ToUnixTimeSeconds() });

        var uc = "ey" + "Jabcd.efgh.ijkl";
        foreach (var (yazi, sirlar) in new (string, string?[])[]
                 {
                     ("", new[] { "a" }), ("Error, invalid username/password", new[] { "gizli" }), ("{\"password\":\"x y\"}", Array.Empty<string?>()), ("{\"PassWord\" \n: \"\"}", Array.Empty<string?>()),
                     ("\"password\": 5", Array.Empty<string?>()), ("\"password\":\"yarim", Array.Empty<string?>()), ("\"password\" \"password\":\"a\" \"password\":\"b\"", Array.Empty<string?>()),
                     ("ğ " + uc + " ş", Array.Empty<string?>()), (uc + "." + uc, Array.Empty<string?>()), ("ey" + "Jab.efgh.ijkl", Array.Empty<string?>()), ("ey" + "J" + uc, Array.Empty<string?>()),
                     ("ey" + "Jabcd.efg.ijkl " + uc + "!", Array.Empty<string?>()), ("aaa bbb aaa", new[] { "aaa", null, "", "bbb" }), ("aaaa", new[] { "aa", "*" }), ("ey" + "Jabcd.ey" + "Jabcd.efgh.ijkl", Array.Empty<string?>())
                 })
            Yaz(new { tur = "maske", girdi = Convert.ToHexString(Encoding.UTF8.GetBytes(yazi)), sirlar, sonuc = Convert.ToHexString(Encoding.UTF8.GetBytes(Secrets.Mask(yazi, sirlar))) });
        return adet;
    }

    private sealed class SahteAg : IHttpTransport
    {
        public required Queue<AgYaniti> Yanitlar { get; init; }
        public List<object> Istekler { get; } = new();

        public async Task<HttpResponseMessage> SendAsync(HttpRequestMessage istek, CancellationToken ct)
        {
            string? Baslik(string ad) => istek.Headers.TryGetValues(ad, out var v) ? string.Join(" ", v) : null;
            Istekler.Add(new
            {
                yontem = istek.Method.Method, adres = istek.RequestUri!.OriginalString, anahtar = Baslik("Api-Key"), kabul = Baslik("Accept"), kimlik = Baslik("Authorization"),
                govde = istek.Content is null ? null : await istek.Content.ReadAsStringAsync(ct)
            });
            var yanit = Yanitlar.Dequeue();
            if (yanit.Durum == 0) throw new HttpRequestException("kopuk");
            var mesaj = new HttpResponseMessage((HttpStatusCode)yanit.Durum) { Content = new StringContent(yanit.Govde, Encoding.UTF8, "application/json") };
            if (yanit.Bekle is not null) mesaj.Headers.TryAddWithoutValidation("Retry-After", yanit.Bekle);
            return mesaj;
        }
    }

    private sealed record AgYaniti(int Durum, string Govde = "", string? Bekle = null);

    private static int AltyaziAg(string yol)
    {
        using var y = Yazar(yol);
        var adet = 0;
        var an = DateTimeOffset.FromUnixTimeSeconds(AltyaziSimdi);
        SubtitleSession Oturum(string konak, long fark = 60) => new("bilet", konak, an.AddSeconds(fark));
        object? Acik(SubtitleSession? o) => o is null ? null : new { bilet = o.Token, konak = o.Host, biter = o.Expires.ToUnixTimeSeconds() };

        void Kos(string tur, object girdi, string? anahtar, string? taban, SubtitleSession? oturum, AgYaniti[] yanitlar, Func<OpenSubtitlesProvider, object> islem)
        {
            var ag = new SahteAg { Yanitlar = new Queue<AgYaniti>(yanitlar) };
            var depo = new MemorySessionStore();
            if (oturum is not null) depo.Write(oturum);
            var sonuc = islem(new OpenSubtitlesProvider(ag, anahtar, taban, depo, () => an));
            Satir(y, new
            {
                tur, girdi, anahtar, taban, oturum = Acik(oturum), yanitlar = yanitlar.Select(v => new { durum = v.Durum, govde = v.Govde, bekle = v.Bekle }),
                istekler = ag.Istekler, sonuc, sonra = Acik(depo.Read())
            });
            adet++;
        }

        void Giris(string ad, string parola, string? anahtar, string? taban, SubtitleSession? oturum, params AgYaniti[] yanitlar)
            => Kos("giris", new { ad, parola }, anahtar, taban, oturum, yanitlar, p =>
            {
                var s = p.LoginAsync(ad, parola, default).GetAwaiter().GetResult();
                return new { kol = s.Outcome.ToString(), ayrinti = s.Detail };
            });

        void Ara(string? ozet, string? ad, string[] diller, string? anahtar, string? taban, SubtitleSession? oturum, params AgYaniti[] yanitlar)
            => Kos("ara", new { ozet, ad, diller }, anahtar, taban, oturum, yanitlar, p =>
            {
                var s = p.SearchAsync(new SubtitleQuery(ozet, ad!, diller), default).GetAwaiter().GetResult();
                return new { kol = s.Outcome.ToString(), adaylar = s.Candidates.Select(a => new object[] { a.FileId, a.Language, a.Release, a.FileName, a.DownloadCount, a.HashMatch }) };
            });

        void Indir(string dil, string? anahtar, SubtitleSession? oturum, params AgYaniti[] yanitlar)
            => Kos("indir", new { dil }, anahtar, null, oturum, yanitlar, p =>
            {
                var klasor = Directory.CreateTempSubdirectory("vidshrink-anahtar-");
                try
                {
                    var s = p.DownloadAsync(new SubtitleCandidate(77, dil, "", "", 0, false), Path.Combine(klasor.FullName, "Film.2020.mkv"), default).GetAwaiter().GetResult();
                    return new { kol = s.Outcome.ToString(), kalan = s.Remaining, bekle = s.RetryAfterSeconds, dosya = s.Path is null ? null : Path.GetFileName(s.Path), icerik = s.Path is null ? null : File.ReadAllText(s.Path) };
                }
                finally { klasor.Delete(true); }
            });

        const string iyi = "{\"token\":\"yeni\",\"base_url\":\"vip-api.opensubtitles.com\"}";
        Giris("kul", "par", null, null, null);
        Giris("kul", "par", "  ", null, null);
        Giris(" ", "par", "K", null, null);
        Giris("kul", "", "K", null, null);
        Giris(" kul ", " pa\"r ", " K ", null, null, new AgYaniti(200, iyi));
        Giris("kul", "par", "K", " ", Oturum("vip-api.opensubtitles.com"), new AgYaniti(200, "{\"token\":\"yeni\"}"));
        Giris("kul", "par", "K", "http://localhost:1/x/", null, new AgYaniti(200, iyi));
        Giris("kul", "par", "K", null, null, new AgYaniti(200, "{\"token\":\"\",\"password\":\"par\"}"));
        Giris("kul", "par", "K", null, null, new AgYaniti(200, "{\"token\":5}"));
        Giris("kul", "par", "K", null, null, new AgYaniti(200, "bozuk"));
        Giris("kul", "par", "K", null, null, new AgYaniti(0));
        foreach (var durum in new[] { 400, 401, 403, 404, 406, 410, 429, 500, 503 })
            Giris("kul", "par", "K", null, null, new AgYaniti(durum, "{\"message\":\"kul par olmadi\"}"));

        string Veri(params object[] ogeler) => System.Text.Json.JsonSerializer.Serialize(new { data = ogeler });
        object Oge(string dil, int sayi, object? tutar, params long[] dosyalar) => new { attributes = new { language = dil, release = "R" + sayi, download_count = sayi, moviehash_match = tutar, files = dosyalar.Select(d => new { file_id = d, file_name = "d" + d }) } };
        var bos = new AgYaniti(200, "{\"data\":[]}");
        var karisik = new AgYaniti(200, Veri(Oge("en", 90, false, 9, 3), Oge("TR", 5, false, 4), Oge("tr", 5, null, 2), Oge("de", 1, true, 8), Oge("fr", 500, "true", 7), Oge("en", 3, true, 6)));
        Ara("AB", "x", new[] { "tr" }, null, null, null);
        Ara("ABCDEF0123456789", "Film", new[] { "tr", "EN", " de ", "tr", "", "pt-BR" }, "K", null, null, karisik);
        Ara("ab", "Kış Uykusu (2014) & İstanbul+I ~_-.!'*", new[] { "tr", "en" }, "K", null, null, bos, karisik);
        Ara(null, "  A  B ", Array.Empty<string>(), "K", null, Oturum("vip-api.opensubtitles.com"), karisik);
        Ara(null, "çay/ÇAY?=#%20 日本 🎬", new[] { "en" }, "K", null, Oturum("api.opensubtitles.com"), bos);
        Ara(null, "a", new[] { "en" }, "K", null, Oturum("", 60), bos);
        Ara(null, "a", new[] { "en" }, "K", null, Oturum("vip-api.opensubtitles.com", 0), bos);
        Ara(null, "a", new[] { "en" }, "K", "https://ornek.test/api///", Oturum("VIP.x"), bos);
        Ara("", " ", new[] { "en" }, "K", null, null);
        Ara("ab", null, new[] { "en" }, "K", null, null, bos);
        foreach (var govde in new[] { "bozuk", "[]", "{}", "{\"data\":5}", "{\"data\":[1,{},{\"attributes\":1},{\"attributes\":{}},{\"attributes\":{\"files\":[1,{},{\"file_id\":1.5},{\"file_id\":3}]}}]}", "{\"data\":[{\"attributes\":{\"language\":5,\"release\":null,\"download_count\":99999999999,\"files\":[{\"file_id\":5000000000}]}}]}" })
            Ara("ab", "", new[] { "en" }, "K", null, null, new AgYaniti(200, govde));
        foreach (var durum in new[] { 0, 304, 401, 406, 429, 500 }) Ara("ab", "x", new[] { "en" }, "K", null, null, new AgYaniti(durum, "{\"data\":[]}"), bos);

        var bag = new AgYaniti(200, "{\"link\":\"https://dosya.test/a.srt?imza=1\",\"remaining\":4}");
        var srt = new AgYaniti(200, "1\n00:00:01,000 --> 00:00:02,000\nçay\n");
        Indir("tr", null, null);
        Indir("TR", "K", Oturum("api.opensubtitles.com"), bag, srt);
        Indir(" ", "K", Oturum("vip-api.opensubtitles.com"), bag, srt);
        Indir("en", "K", null, new AgYaniti(200, "{\"link\":\"https://dosya.test/b\"}"), srt);
        foreach (var (durum, govde, bekle) in new (int, string, string?)[]
                 {
                     (0, "", null), (401, "{\"message\":\"no\"}", null), (403, "", null), (401, "{\"Remaining\":0,\"remaining\":0}", null), (401, "{\"RESET_TIME\":\"x\"}", null), (406, "{\"remaining\":-3}", null),
                     (406, "{\"remaining\":\"2\"", null), (429, "", "37"), (429, "", "Fri, 15 Jan 2027 08:00:37 GMT"), (429, "", "Fri, 15 Jan 2027 07:00:00 GMT"), (429, "", null), (429, "", "abc"), (429, "", "-5"), (429, "", "1.5"),
                     (429, "", " 12 "), (500, "{\"remaining\":3}", null), (200, "bozuk", null), (200, "{}", null), (200, "{\"link\":5,\"remaining\":2}", null), (200, "{\"link\":\"\",\"remaining\":2}", null)
                 })
            Indir("tr", "K", Oturum("api.opensubtitles.com"), new AgYaniti(durum, govde, bekle));
        foreach (var yanit in new[] { new AgYaniti(0), new AgYaniti(410), new AgYaniti(429, "", "37"), new AgYaniti(403), new AgYaniti(304), new AgYaniti(200, ""), new AgYaniti(500) })
            Indir("tr", "K", Oturum("api.opensubtitles.com"), bag, yanit);
        return adet;
    }
}
