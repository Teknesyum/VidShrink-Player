using System.Text.Encodings.Web;
using System.Text.Json;
using System.Text.Json.Nodes;
using VidShrink.Core.Editing;

namespace VidShrink.CevapAnahtari;

internal static partial class Program
{
    private static readonly string[] OtioAdresleri =
    {
        "file:///C:/a%20b.mov", "file://localhost/C:/x/y.mp4", "FILE://LOCALHOST/tmp/%C3%A7ek%c4%b1m.mp4", "file:/tmp/a.mov", "file:C:/q", "file:", "file://", "file:///", "file://sunucu/pay/a.mov", "a%20b.mov", "/media/b.mp4", "C:\\düz\\yol.mp4",
        "file:///x%", "file:///x%4", "file:///%zz%41", "file:///%ff%C3%A7%C3", "file:///%E2%82", "file:///%F0%9F%8E%AC%80", "file:///%C3x%A7", "file:///%00%2F%25", "file:///ç%C3%A7", "file:///%ED%A0%80", "http://a/b.mov", " ", "", "file:///C:", "file:///1:/a", "file:///%C0%AF%f4%90%80%80"
    };

    private static readonly string[] OtioDegerleri =
    {
        "null", "0", "-1", "1", "1.5", "2.345", "2.355", "0.001", "1e3", "250", "1e30", "-0.0", "1e999", "12345678901234567890", "true", "false", "\"\"", "\"x\"", "{}", "[]", "[1]", "[{}]", "\"Audio\"", "\"Video\"", "\"Clip.1\"", "\"Gap.1\"", "\"Track.1\"", "\"Stack.1\"", "\"MissingReference.1\"", "\"music\"", "\"source-audio\"", "\"DEFAULT_MEDIA\"", "\" boş \\n luk \""
    };

    private const string OtioElle = """
        {"OTIO_SCHEMA":"Timeline.1","name":"Resolve kurgusu","tracks":{"OTIO_SCHEMA":"Stack.1","children":[{"OTIO_SCHEMA":"Track.1","kind":"Video","children":[
        {"OTIO_SCHEMA":"Clip.1","name":"A001","source_range":{"duration":{"rate":24.0,"value":48.0},"start_time":{"rate":24.0,"value":86424.0}},"media_reference":{"OTIO_SCHEMA":"ExternalReference.1","available_range":{"duration":{"rate":24.0,"value":2400.0},"start_time":{"rate":24.0,"value":86400.0}},"target_url":"file:///C:/Videos/a%20b.mov"}},
        {"OTIO_SCHEMA":"Gap.1","source_range":{"duration":{"rate":24.0,"value":24.0}}},
        {"OTIO_SCHEMA":"Clip.2","metadata":{"Resolve":{"color":"Orange"}},"name":"b.mp4","source_range":{"duration":{"rate":25,"value":72},"start_time":{"rate":24.0,"value":12.0}},"media_references":{"DEFAULT_MEDIA":{"OTIO_SCHEMA":"ExternalReference.1","available_range":null,"target_url":"/media/b.mp4"}},"active_media_reference_key":"DEFAULT_MEDIA"},
        {"OTIO_SCHEMA":"Clip.1","metadata":{"vidshrink":{"speed":2.345,"group":4,"label":" son ","reversed":true,"transition":{"kind":"wipe","duration":2400},"effects":{"brightness":"bozuk"}}},"name":"Kapanış","source_range":null,"media_reference":{"OTIO_SCHEMA":"ExternalReference.1","available_range":{"duration":{"rate":24.0,"value":240.0}},"target_url":"file:///C:/Videos/a%20b.mov"}}]},
        {"OTIO_SCHEMA":"Track.1","kind":"Audio","children":[{"OTIO_SCHEMA":"Clip.1","source_range":null,"media_reference":{"OTIO_SCHEMA":"ExternalReference.1","target_url":"file:///C:/Videos/a%20b.mov"}},{"OTIO_SCHEMA":"Clip.1"}]},
        {"OTIO_SCHEMA":"Track.1","kind":"Audio","children":[{"OTIO_SCHEMA":"Gap.1","source_range":{"duration":{"rate":24.0,"value":36.0}}},{"OTIO_SCHEMA":"Clip.1","enabled":false,"source_range":{"duration":{"rate":24.0,"value":12.0}}},
        {"OTIO_SCHEMA":"Clip.1","metadata":{"vidshrink":{"level":-6.25}},"source_range":{"duration":{"rate":24.0,"value":100.0},"start_time":{"rate":24.0,"value":7}},"media_reference":{"OTIO_SCHEMA":"ExternalReference.1","target_url":"/ses/tema.wav"}},{"OTIO_SCHEMA":"Gap.1"},{"OTIO_SCHEMA":"Clip.1"}]},
        {"OTIO_SCHEMA":"Track.1","kind":"Video","children":[{"OTIO_SCHEMA":"Clip.1","media_reference":{"OTIO_SCHEMA":"MissingReference.1"}}]}]},
        "metadata":{"vidshrink":{"version":1,"markers":[{"time":500,"name":"b"},{"time":20},{"time":500,"name":"a"}]}}}
        """;

    private static List<(JsonNode Ana, string? Ad, int Sira)> OtioDugumleri(JsonNode kok)
    {
        var liste = new List<(JsonNode, string?, int)>();
        void Gez(JsonNode? dugum)
        {
            if (dugum is JsonObject o) foreach (var (ad, alt) in o.ToArray()) { liste.Add((o, ad, 0)); Gez(alt); }
            else if (dugum is JsonArray a) for (var i = 0; i < a.Count; i++) { liste.Add((a, null, i)); Gez(a[i]); }
        }
        Gez(kok);
        return liste;
    }

    private static void OtioBoz(Random r, JsonNode kok)
    {
        var dugumler = OtioDugumleri(kok).Where(d => d.Ad is null or not ("effects" or "markers") || r.Next(5) == 0).ToArray();
        var (ana, ad, sira) = Sec(r, dugumler);
        var sil = r.Next(3) == 0;
        var yeni = JsonNode.Parse(Sec(r, OtioDegerleri));
        if (ana is JsonObject o) { if (sil) o.Remove(ad!); else o[ad!] = ad == "target_url" ? Sec(r, OtioAdresleri) : yeni; }
        else if (ana is JsonArray a) { if (sil) a.RemoveAt(sira); else if (r.Next(3) == 0) a.Insert(r.Next(a.Count + 1), a[sira]?.DeepClone()); else a[sira] = yeni; }
    }

    private static int DuzenleyiciOtio(string yol)
    {
        using var y = Yazar(yol);
        var r = new Random(4471);
        var adet = 0;
        var duz = new JsonSerializerOptions { Encoder = JavaScriptEncoder.UnsafeRelaxedJsonEscaping };
        void Yaz(object o) { Satir(y, o); adet++; }
        void Oku(string metin)
        {
            OtioImport? s;
            try { s = Otio.Read(metin); }
            catch (InvalidOperationException) { return; }
            Yaz(new
            {
                tur = "otiooku", metin,
                s = s is null ? null : new object?[] { s.Name, SayiYaz(s.Fps), s.Sources, s.Durations, Parcalar(s.Clips), s.Texts.Select(YaziYaz), s.Markers.Select(m => new object?[] { m.Time, m.Name }), MuzikYaz(s.Music), s.Skipped }
            });
        }

        var belgeler = new List<string>();
        for (var i = 0; i < 90; i++)
        {
            var sureler = new[] { 700_000L, 500_000L, 90_000_000L }[..r.Next(1, 4)];
            var parcalar = Enumerable.Range(0, r.Next(4)).Select(_ => r.Next(6) == 0 ? ParcaKur(r) with { Source = 0 } : HafifParca(r, sureler) with { Label = Sec(r, BicimEtiketleri) }).ToArray();
            var t = new EditTimeline(Array.Empty<EditClip>(), r.Next(8) == 0 ? null : sureler[0], extraSources: sureler[1..]);
            t.Restore(parcalar, Enumerable.Range(0, r.Next(3)).Select(_ => YaziKur(r, false)).ToArray(), r.Next(2) == 0 ? MuzikKur(r).Placed(r.Next(3) == 0 ? 0 : r.Next(90_000), -4.5) : null, EditFrame.Source, Array.Empty<VideoLayer>(), Array.Empty<EditAudioClip>());
            var yollar = Enumerable.Range(0, r.Next(1, 4)).Select(_ => Sec(r, BicimYollari)).ToArray();
            var b = new CutListContext(yollar, r.Next(4) == 0 ? Sec(r, BicimHizlari) : Sec(r, BicimHizlari[..15])) { HasAudio = r.Next(2) == 0, Title = Sec(r, null, "Kurgu") };
            var isaretler = Enumerable.Range(0, r.Next(4)).Select(_ => new EditMarker(r.Next(4) * 1000, Sec(r, null, "ş\"", "b"))).ToArray();
            var s = Ya(() => Otio.Write(t, b, isaretler).Replace("\r\n", "\n"));
            if (s is string m && m != "hata") belgeler.Add(JsonNode.Parse(m)!.ToJsonString(duz));
            Yaz(new { tur = "otioyaz", g = new { d = KurguDurumu(t), sure = t.SourceDuration, ek = sureler[1..], yollar, hiz = SayiYaz(b.Fps), b.HasAudio, b.Title, isaretler = isaretler.Select(x => new object?[] { x.Time, x.Name }) }, s });
        }
        foreach (var m in belgeler) Oku(m);
        foreach (var m in new[] { "", " ", "{}", "[]", "null", "{\"OTIO_SCHEMA\":\"Timeline.1\"}", OtioElle + "x", OtioElle }) Oku(m);
        foreach (var adres in OtioAdresleri) foreach (var yer in new[] { "file:///C:/Videos/a%20b.mov", "/ses/tema.wav" }) Oku(OtioElle.Replace(yer, JavaScriptEncoder.UnsafeRelaxedJsonEscaping.Encode(adres)));
        for (var i = 0; i < 900; i++)
        {
            var kok = JsonNode.Parse(r.Next(4) == 0 ? Sec(r, belgeler.Where(b => b.Length < 6000).ToArray()) : OtioElle)!;
            for (var k = r.Next(1, 4); k > 0; k--) OtioBoz(r, kok);
            Oku(kok.ToJsonString(duz));
        }
        const string kaynakAdi = "file:///C:/Videos/a%20b.mov", muzikAdi = "/ses/tema.wav";
        foreach (var (eski, yeni) in new[]
        {
            ("\"name\":\"A001\"", "\"enabled\":false,\"name\":\"A001\""),
            ("\"kind\":\"Video\",\"children\":[\n{\"OTIO_SCHEMA\":\"Clip.1\",\"name\":\"A001\"", "\"enabled\":false,\"kind\":\"Video\",\"children\":[\n{\"OTIO_SCHEMA\":\"Clip.1\",\"name\":\"A001\""),
            ("\"enabled\":false,\"source_range\"", "\"enabled\":false,\"media_reference\":{\"OTIO_SCHEMA\":\"ExternalReference.1\",\"target_url\":\"/ses/kapali.wav\"},\"source_range\""),
            ("\"kind\":\"Audio\",\"children\":[{\"OTIO_SCHEMA\":\"Gap.1\"", "\"enabled\":false,\"kind\":\"Audio\",\"children\":[{\"OTIO_SCHEMA\":\"Gap.1\""),
            ("\"kind\":\"Audio\",\"children\":[{\"OTIO_SCHEMA\":\"Gap.1\"", "\"metadata\":{\"vidshrink\":{\"role\":\"music\"}},\"kind\":\"Audio\",\"children\":[{\"OTIO_SCHEMA\":\"Gap.1\""),
            ("2.345", "1e30"), ("2.345", "-1e30"), ("2.345", "1e28"), ("2.345", "250"), ("2.345", "0.001")
        })
        {
            var metin = OtioElle.Replace("\r\n", "\n");
            if (!metin.Contains(eski)) throw new InvalidOperationException(eski);
            metin = metin.Replace(eski, yeni);
            Oku(metin);
            Oku(metin.Replace(muzikAdi, kaynakAdi));
        }
        foreach (var (hiz, bas) in new[] { (0.5, 0L), (0.75, 0L), (240.5, 0L), (25d, 1L), (25d, 0L) })
        {
            var t = new EditTimeline(new[] { new EditClip(0, 480_000) }, 700_000L);
            t.Restore(t.Clips.ToArray(), Array.Empty<TextLayer>(), MuzikKur(r).Placed(bas, -4.5), EditFrame.Source, Array.Empty<VideoLayer>(), Array.Empty<EditAudioClip>());
            var yollar = new[] { BicimYollari[0] };
            var b = new CutListContext(yollar, hiz) { HasAudio = true, Title = null };
            Yaz(new { tur = "otioyaz", g = new { d = KurguDurumu(t), sure = t.SourceDuration, ek = Array.Empty<long>(), yollar, hiz = SayiYaz(b.Fps), b.HasAudio, b.Title, isaretler = Array.Empty<object>() }, s = Ya(() => Otio.Write(t, b, Array.Empty<EditMarker>()).Replace("\r\n", "\n")) });
        }
        return adet;
    }
}
