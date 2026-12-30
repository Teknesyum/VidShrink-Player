using VidShrink.Core;

namespace VidShrink.CevapAnahtari;

internal static partial class Program
{
    private static int Parca(string yol)
    {
        using var y = Yazar(yol);
        var kaynaklar = Kaynaklar.Concat(EkKaynaklar).ToArray();
        var secenekler = Secenekler.Concat(EkSecenekler).ToArray();
        var yetenekler = Yetenekler.Concat(EkYetenekler).ToDictionary(v => v.Ad);
        var adet = 0;
        void Yaz(string kaynak, string secenek, string yetenek, string? profil, double hedef, double baslangic, double? sure)
        {
            var bilgi = kaynaklar.First(k => k.Ad == kaynak).Bilgi;
            var o = new PlanOptions();
            secenekler.First(s => s.Ad == secenek).Kur(o);
            o.TargetMb = hedef;
            var p = profil is null ? null : Profiller.First(x => x.Ad == profil).Profil;
            EncodePlan plan;
            try { plan = PlanCalculator.BuildDetailed(bilgi, o, p, yetenekler[yetenek]).Plan; }
            catch (Exception) { return; }
            object sonuc;
            try
            {
                var s = PreviewSegment.For(bilgi, plan, baslangic, "parca.mp4", sure, p, yetenekler[yetenek]);
                sonuc = new { tur = s.Quality.Kind.ToString(), crf = s.Quality.Crf, planCrf = s.Plan.Crf, sure = s.DurationSeconds, kisaldi = s.WasClamped, tekGecis = s.DroppedSecondPass, yaklasik = s.IsApproximate, komut = s.Arguments };
            }
            catch (ArgumentOutOfRangeException) { sonuc = new { hata = true }; }
            Satir(y, new { kaynak, secenek, yetenek, profil, hedef, baslangic, istek = sure, sonuc });
            adet++;
        }

        foreach (var (kaynak, bilgi) in kaynaklar)
        {
            foreach (var profil in Profiller.Select(p => (string?)p.Ad).Prepend(null))
            foreach (var secenek in new[] { "varsayilan", "oto", "hizli" })
                Yaz(kaynak, secenek, "hepsi", profil, 25, 3.25, 2);
            foreach (var (baslangic, sure) in new (double, double?)[] { (0, null), (bilgi.DurationSeconds - 1.5, null), (bilgi.DurationSeconds, null), (bilgi.DurationSeconds + 4, 1), (-0.5, null), (1, 0), (1, -2), (0, 5.0000001), (12.3456, bilgi.DurationSeconds) })
                Yaz(kaynak, "varsayilan", "hepsi", null, 100, baslangic, sure);
            Yaz(kaynak, "varsayilan", "hepsi", null, 100000, 1, null);
        }
        foreach (var kaynak in new[] { "1080p60-uzun", "hdr10", "anamorfik", "dikey" })
        foreach (var (secenek, _) in secenekler)
        {
            Yaz(kaynak, secenek, "hepsi", null, 180, 2, null);
            if (secenek is "mf" or "mf-crf") Yaz(kaynak, secenek, "mf", null, 180, 2, null);
            if (secenek is "vp9" or "webm") Yaz(kaynak, secenek, "vp9", null, 180, 2, null);
        }
        return adet;
    }

    private const string TamPlan = """{"codec":"libx265","mode":"2pass","videoBitrateK":900,"crf":null,"audioCodec":"aac","audioBitrateK":96,"width":1280,"height":720,"fps":30,"preset":"slow","extraArgs":[],"reason":"kisa"}""";

    private static IEnumerable<string> YapayMetinler()
    {
        string Degis(string eski, string yeni) => TamPlan.Replace(eski, yeni);
        yield return "";
        yield return "   \r\n ";
        yield return "burada json yok";
        yield return "} ters {";
        yield return "{";
        yield return TamPlan;
        yield return "Elbette:\n```json\n" + TamPlan + "\n```\nBaska {not}";
        yield return "```\n" + TamPlan + "\n```";
        yield return "```json" + TamPlan + "```";
        yield return "```JSON\n" + TamPlan + "\n```";
        yield return "```json\n{\"extraArgs\":[],\"a\":{\"b\":1}}\n```";
        yield return "```json\n{\"a\":{}}\n``` ve ```json\n" + TamPlan + "\n```";
        yield return "Yanit: " + TamPlan + " son.";
        yield return TamPlan + "\n" + TamPlan;
        yield return "{}";
        yield return "{bozuk}";
        yield return "{\"codec\":}";
        yield return "{\"width\":1280 \"height\":720}";
        yield return "{,}";
        yield return "{\"width\":1280,,\"height\":720}";
        yield return "{\"extraArgs\":[,]}";
        yield return "{\"extraArgs\":[\"-tune\",\"film\",],}";
        yield return "{\n// yorum }\n\"width\":1280, /* ara \" yorum */ \"height\":720,\n}";
        yield return "{\"reason\":\"// yorum degil /* bu da */ ,}\",\"width\":1280,\"height\":720}";
        yield return "{\"reason\":\"tirnak \\\" , ] kacis \\\\\",\"width\":1280,\"height\":720,}";
        yield return "{\"CODEC\":\"libx264\",\"Mode\":\"CRF\",\"Crf\":22,\"WIDTH\":1280,\"height\":720,\"FPS\":30}";
        foreach (var kodek in new[] { "libx264", "LIBX264", "libsvtav1", "libvpx-vp9", "h264_nvenc", "av1_qsv", "hevc_amf", "h264_mf", "hevc_mf", "h264_videotoolbox", "hevc_videotoolbox", "av1_vaapi", "prores_ks", "PRORES_KS", "dnxhd", "mpeg4", "", "libx266" })
        {
            yield return Degis("libx265", kodek);
            yield return Degis("libx265", kodek).Replace("\"2pass\"", "\"crf\"").Replace("\"crf\":null", "\"crf\":24").Replace("\"slow\"", "\"\"");
        }
        foreach (var kip in new[] { "CRF", "2PASS", "vbr", "passthrough", "PassThrough", "" }) yield return Degis("2pass", kip);
        foreach (var crf in new[] { "0", "51", "52", "-1", "23.0", "23.5", "\"23\"", "2147483648" }) yield return Degis("\"crf\":null", "\"crf\":" + crf);
        foreach (var ses in new[] { "\"libopus\"", "\"AAC\"", "\"copy\"", "\"vorbis\"", "\"\"", "null", "5" }) yield return Degis("\"aac\"", ses);
        foreach (var (en, boy) in new[] { (0, 0), (1280, 0), (-2, 720), (1279, 719), (1920, 1080), (1921, 1081), (3840, 2160), (1280, 800), (854, 480), (853, 480), (640, 360), (720, 1280), (1918, 1080), (1900, 1080) })
            yield return Degis("1280", en.ToString()).Replace("\"height\":720", "\"height\":" + boy);
        foreach (var kare in new[] { "0", "-5", "24", "15.5", "30.005", "30.02", "60", "1e1", "\"30\"", "null" }) yield return Degis("\"fps\":30", "\"fps\":" + kare);
        foreach (var oran in new[] { "0", "-1", "1", "6000", "50000", "1.0", "1e3", "null", "true" }) yield return Degis("900", oran);
        foreach (var preset in new[] { "\"\"", "\"  \"", "\"SLOW\"", "\"p4\"", "\"8\"", "\"uydurma\"", "null" }) yield return Degis("\"slow\"", preset);
        foreach (var ek in new[] { "null", "[\"-tune\"]", "[\"-tune\",\"grain\"]", "[\"-TUNE\",\"GRAIN\"]", "[\"-tune\",\"uydurma\",\"-aq-mode\",\"3\"]", "[\"-vf\",\"movie=x\"]", "[\"-f\",\"-tune\",\"film\"]", "[\"-profile:v\",\"main10\",\"-level:v\",\"4.1\"]", "[\"-level:v\",\"4\",\"-level:v\",\"4.10\",\"-level:v\",\"41\",\"-level:v\",\"4.\"]", "[\"-level:v\",\"4.1\\n\"]", "[\"-aq-mode\",\"4\",\"-aq-mode\",\"5\",\"-aq-mode\",\"-1\",\"-aq-mode\",\" 2 \",\"-aq-mode\",\"+1\",\"-aq-mode\",\"1.0\"]", "[\"-aq-strength\",\"0.8\",\"-aq-strength\",\"3\",\"-aq-strength\",\"3.01\",\"-aq-strength\",\"-0.1\",\"-aq-strength\",\"1e0\",\"-aq-strength\",\".5\",\"-aq-strength\",\"5.\",\"-aq-strength\",\" 1 \",\"-aq-strength\",\"NaN\",\"-aq-strength\",\"1,5\"]", "\"-tune film\"", "[1]", "[\"-tune\",\"-tune\",\"film\"]" })
            yield return Degis("\"extraArgs\":[]", "\"extraArgs\":" + ek);
        yield return Degis("\"reason\"", "\"tune\":\"film\",\"pixelFormat\":\"yuv420p10le\",\"audioChannels\":1,\"bilinmeyen\":{\"a\":[1,2]},\"reason\"");
        yield return Degis("\"reason\"", "\"turboFirstPass\":true,\"bitrateBias\":9,\"trim\":{\"startSeconds\":1},\"reason\"");
        yield return Degis("\"kisa\"", "null");
        yield return Degis("\"kisa\"", "7");
    }

    private static int YapayZeka(string yol)
    {
        using var y = Yazar(yol);
        var adet = 0;
        object? Alanlar(EncodePlan? p) => p is null ? null : new
        {
            p.Codec, mode = p.ModeEnum == EncodeMode.Crf ? "crf" : "2pass", p.VideoBitrateK, p.Crf, p.AudioCodec, p.AudioBitrateK, p.AudioChannels, p.Width, p.Height, p.Fps, p.Preset, p.Tune, p.PixelFormat, p.ExtraArgs, p.Reason
        };
        var kaynaklar = Kaynaklar.Concat(EkKaynaklar).ToArray();
        var secenekler = Secenekler.Concat(EkSecenekler).ToArray();
        var metinler = YapayMetinler().ToArray();
        foreach (var (kaynak, secenek, hedef) in new[] { ("1080p30", "varsayilan", 25.0), ("sessiz", "yerlesim-sabit", 8.0), ("tek-sayili", "yerlesim-sabit", 512.5), ("2160p60", "oto", 12.345) })
        foreach (var metin in metinler)
        {
            var o = new PlanOptions();
            secenekler.First(s => s.Ad == secenek).Kur(o);
            o.TargetMb = hedef;
            var r = PlanParser.Parse(metin, kaynaklar.First(k => k.Ad == kaynak).Bilgi, o);
            const string bozuk = "JSON could not be parsed: ";
            Satir(y, new { tur = "ayristir", kaynak, secenek, hedef, metin, sonuc = new { plan = Alanlar(r.Plan), hatalar = r.Errors.Select(e => e.StartsWith(bozuk) ? bozuk : e), uyarilar = r.Warnings } });
            adet++;
        }

        foreach (var (kaynak, bilgi) in kaynaklar)
        {
            EncodePlan? onceki = null;
            foreach (var secenek in new[] { "varsayilan", "oto", "arsiv", "sosyal", "en-kucuk", "yerlesim-sabit", "ses-mono", "ses-yok", "sabit-720", "kilit-x265-crf" })
            {
                var o = new PlanOptions();
                secenekler.First(s => s.Ad == secenek).Kur(o);
                o.TargetMb = 25.128;
                var plan = PlanCalculator.BuildDetailed(bilgi, o, null, Yetenekler[0]).Plan;
                Satir(y, new { tur = "istem", kaynak, secenek, hedef = o.TargetMb, metin = PromptBuilder.Build(bilgi, o, plan).Replace("\r\n", "\n"), fark = (onceki ?? new EncodePlan()).DescribeDifferences(plan) });
                onceki = plan;
                adet++;
            }
        }
        return adet;
    }
}
