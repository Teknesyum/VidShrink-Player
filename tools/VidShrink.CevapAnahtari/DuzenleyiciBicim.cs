using VidShrink.Core.Editing;

namespace VidShrink.CevapAnahtari;

internal static partial class Program
{
    private static readonly double[] BicimHizlari = { 30000d / 1001, 60000d / 1001, 24000d / 1001, 120000d / 1001, 29.97, 59.94, 23.976, 24, 25, 30, 50, 60, 240, 12.5, 14.985, 1, 0.999, 240.5, 0, -30, double.NaN, double.PositiveInfinity };

    private static readonly string[] ZamanYazilari =
    {
        "", " ", "0", "1", "12", "123", "1234", "123456", "12345678", "123456789", "1234567890", "00:00:00:00", "00:01:00;00", "00:01:00;02", "00:10:00;00", "01:02:03:04", " 1:2 ", "1:2:3", "1:2:3:4:5",
        "1.5", "1;2;3.4", "59:59:29", "60:00", "00:60:00:00", "00:00:60:00", "00:00:00:29", "00:00:00:30", "00:00:00:59", "+5", "-5", "+ 5", "-999999999", "+", "-", "+a", "1:", ":1", "a", "1:-2", "1: 2", "٣", "999999999:00:00:00", "1234567890:00:00:00", "+1234567890", "00:05:00;00", "-600", "-601"
    };

    private static readonly string?[] BicimEtiketleri = { null, null, "giriş", "a, \"b\"", "iki\nsatır", "x\r\ny", "<son> & 'ses'", "tek\rdönüş", "\"", "sekme\tli", "👨‍👩‍👧" };

    private static readonly string[] BicimYollari = { "C:\\Çekim & 1\\ham (1).mp4", "/home/a b/ı%20#x.mkv", "\\\\sunucu\\pay\\v.mov", "video.tar.mp4", "adsiz", "D:/", ".mp4", "~a-b_c.!*'()[]" };

    private static readonly string[] BicimAdlari = { "a.CSV", "a.edl", "b.TXT", "c.xml", "d.cue", "e.srt", "f.VTT", "g.ass", "h.Ssa", "i.mp4", "csv", "a.csv.", "a.csv/b", "", ".srt" };

    private static readonly string[] CsvSatirlari =
    {
        "start,end,label", "0,1.5,ad", "1,2", ",", ",3", "2,", "5,4,ters", "0:01,0:59.5,\"a, \"\"b\"\"\"", "1:02:03,1:03:00.25", "1:60,2", "1:2:3:4,5", "60:00:01,99:00:00", "1:60:00,9", "61,75.1234567", "\"1\",\"2\",\"x", "a,b", ".5,5.", ".,1",
        " 1 , 2 , boşluk ", "1e3,2e3", "-1,2", "+1,2", "1,NaN", "1,99999999999999999999", "0,1,", "0,1,a,b", "", "   ", "1", "0,1,a\"b\"c"
    };

    private static readonly string[] CueSatirlari =
    {
        "PERFORMER \"x\"", "TITLE \"albüm\"", "FILE \"a.wav\" WAVE", "  TRACK 01 AUDIO", "  track 02 AUDIO", "    TITLE \"ilk, parça\"", "    TITLE düz", "    TITLE \"", "    TITLE", "    INDEX 00 00:01:00", "    INDEX 01 00:00:00", "    INDEX 01 00:02:37",
        "    index 01 01:00:74", "    INDEX 01 00:00:75", "    INDEX 01 00:60:00", "    INDEX 01", "    INDEX  01   00:03:10", "    INDEX 01 1:2", "    INDEX 01 +1:02:03", "    REM not", "TRACK", ""
    };

    private static readonly string[] EdlSatirlari =
    {
        "TITLE: ad", "FCM: NON-DROP FRAME", "001  AX       AA/V  C        00:00:00:00 00:00:02:00 00:00:00:00 00:00:02:00", "002  AX V C 00:00:01:05 00:00:03:00 00:00:02:00 00:00:03:20", "003  AX  A  C  00:00:00:10 00:00:02:10 00:00:00:00 00:00:02:00",
        "004 AX b D 030 00:00:01:00 00:00:02:15 00:00:00:00 00:00:01:15", "005 AX V C 00:00:02:00", "006A AX V C 0 1 2 3 4", "007 AX V C 00:00:00:99 00:00:02:00 0 0", "M2   AX       -60      00:00:00:00", "m2 AX 14.985 00:00:00:00", "M2 AX 0 0", "M2 AX", "M2 AX 12", "001 AX V C 00:00:01:00 00:00:02:00 0", "M2 AX 1e2 0", "M2 AX abc 0", "M2 AX +12.345 0",
        "* COMMENT: etiket", "* comment:  boşluklu  ", "* COMMENT:", "* FROM CLIP NAME: a.mp4", ">>> SOURCE", ""
    };

    private static readonly string[] SrtSatirlari =
    {
        "1", "00:00:01,000 --> 00:00:02,500", "00:00:02.500-->00:00:04.1 X1:40", "01:02,5 --> 01:03,75", "1:2:3,4 --> 1:2:4,0", "00:00:05,000 --> 00:00:04,000", "100:00:00,000 --> 101:00:00,0001", "00:00:01,0000 --> 00:00:02,000", "  00:01:00,000   -->   00:01:01,000", "00:00:01,000 -> 00:00:02,000", "Not --> ok",
        "<i>eğik</i> <b>kalın</B>", "<font color=\"red\">renk</font>", "<c.sari.x>vtt</c> <v Ali>söz", "<00:00:01.000>zaman <01:02:03.004>x <1:2.3>", "{\\an8}üst {düz}", "{\\an8 açık", "a &lt;b&gt; &amp;lt; &nbsp;c&lrm;&rlm;  ", "<br> <b <i>x>", "< b>x</ b>", "<ruby><rt>r</rt></ruby><lang tr>", "a < b > c", "", "", " ", "WEBVTT", "<u>", "x\ty "
    };

    private static readonly string[] AssSatirlari =
    {
        "[Script Info]", "[Events]", "[events]", "[V4+ Styles]", "Format: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text", "Format: Start, End, Text", "Format: Text, Start, End", "format: start,END,style,text", "Dialogue: 0,0:00:01.00,0:00:02.00,Default,,0,0,0,,Merhaba, dünya",
        "Dialogue: 0,0:00:02.00,0:00:03.50,Default,,0,0,0,,Merhaba, dünya", "Dialogue: 0,0:00:03.50,0:00:04.00,Baska,,0,0,0,,Merhaba, dünya", "Dialogue: 0:00:01.00,0:00:02.5,{\\b1}kalın{\\b0}\\Niki\\hüç\\{x\\}\\q", "dialogue: 0:00:02.5,0:00:03.123,x", "Dialogue: 0:00:05.00,0:00:06.00,Default,a{açık b", "  Dialogue: 0:0:6.1,1:00:00.00,s\\\u2060Nx\\  ",
        "Dialogue: 0,0:00:02.00,0:00:01.00,Default,,0,0,0,,ters", "Dialogue: 0,1", "Comment: 0,0:00:01.00,0:00:02.00,Default,,0,0,0,,yorum", "", "Dialogue: 0:60:00.00,0:61:99.00,son"
    };

    private static object[] KesimYaz(CutListEntry e) => new object[] { e.Start, e.End, e.Label!, e.Speed, e.Reversed, e.Source };

    private static string Karistir(Random r, string[] satirlar, string bas)
    {
        var son = Sec(r, "\n", "\n", "\r\n", "\r");
        var metin = bas + string.Join(son, Enumerable.Range(0, r.Next(1, 9)).Select(_ => Sec(r, satirlar)));
        for (var i = Sec(r, 0, 0, 1, 2); i > 0 && metin.Length > 0; i--)
        {
            var yer = r.Next(metin.Length);
            if (char.IsSurrogate(metin[yer])) continue;
            var ek = Sec(r, "", "", " ", ",", ":", "\"", "0", "7", "<", ">", "\n", "{", ".", "-");
            metin = metin[..yer] + ek + metin[(yer + r.Next(2))..];
        }
        return metin;
    }

    private static int DuzenleyiciBicim(string yol)
    {
        using var y = Yazar(yol);
        var r = new Random(9173);
        var adet = 0;
        void Yaz(object o) { Satir(y, o); adet++; }

        foreach (var hiz in BicimHizlari)
        {
            var zamanlar = new[] { 0L, 1, 239_999, -500_000, 14_400_000, 14_414_400, 144_144_000, 864_000_000_000 }.Concat(Enumerable.Range(0, 30).Select(_ => r.NextInt64(3_000_000_000))).ToArray();
            Yaz(new
            {
                tur = "zamankodu", hiz = SayiYaz(hiz), zamanlar, yaz = zamanlar.Select(z => Ya(() => EditTimecode.Format(z, hiz))),
                oku = ZamanYazilari.Select(m => new object?[] { m, EditTimecode.TryParse(m, hiz, out var a) ? a : null, EditTimecode.TryParse(m, hiz, 4_804_800, out var b) ? b : null })
            });
        }
        foreach (var ad in BicimAdlari) Yaz(new { tur = "ad", ad, s = new[] { (int?)CutList.FormatOf(ad), (int?)SubtitleFile.FormatOf(ad) } });

        var yazilanlar = new List<(int, string, double)>();
        for (var i = 0; i < 140; i++)
        {
            var sureler = new[] { 700_000L, 500_000L, 2_000_000_000L }[..r.Next(1, 4)];
            var parcalar = Enumerable.Range(0, r.Next(5)).Select(_ => HafifParca(r, sureler) with { Label = Sec(r, BicimEtiketleri) }).ToArray();
            long? sure = r.Next(6) == 0 ? null : sureler[0];
            var t = new EditTimeline(Array.Empty<EditClip>(), sure, extraSources: sureler[1..]);
            t.Restore(parcalar, Array.Empty<TextLayer>(), null, EditFrame.Source, Array.Empty<VideoLayer>(), Array.Empty<EditAudioClip>());
            if (i is 20 or 21) t = new EditTimeline(new[] { new EditClip(0, 432_000_000), new EditClip(0, 432_000_000 - (i - 20)) }, sure = 432_000_000, extraSources: sureler[1..]);
            var yollar = Enumerable.Range(0, r.Next(4)).Select(_ => Sec(r, BicimYollari)).ToArray();
            var b = new CutListContext(yollar, r.Next(3) == 0 ? Sec(r, BicimHizlari) : Sec(r, BicimHizlari[..15]))
            {
                Width = Sec(r, 0, 1920), Height = Sec(r, 0, 1080), HasAudio = r.Next(3) > 0, Title = Sec(r, null, null, "Proje <1>"), ChapterTitle = Sec(r, "Chapter {0}", "{0}. bölüm")
            };
            var s = Enum.GetValues<CutListFormat>().Select(f => Ya(() => CutList.Write(f, t, b).Replace(f == CutListFormat.FcpXml ? "\r\n" : "\0", f == CutListFormat.FcpXml ? "\n" : "\0"))).ToArray();
            foreach (var k in new[] { 0, 1 }) if (s[k] is string m) yazilanlar.Add((k, m, b.Fps));
            Yaz(new
            {
                tur = "kesimyaz", g = new { d = KurguDurumu(t), sure, ek = sureler[1..], yollar, hiz = SayiYaz(b.Fps), b.Width, b.Height, b.HasAudio, b.Title, b.ChapterTitle },
                liste = CutList.Entries(t).Select(KesimYaz), s
            });
        }

        void KesimOku(int bicim, string metin, double hiz)
        {
            var sure = Sec(r, 480_000L, 20_000_000L, 5_000_000_000L, 0L);
            IReadOnlyList<CutListEntry>? s;
            try { s = CutList.Read((CutListFormat)bicim, metin, hiz, sure); }
            catch (OverflowException) { return; }
            Yaz(new { tur = "kesimoku", g = new object[] { bicim, metin, SayiYaz(hiz), sure }, s = s?.Select(KesimYaz) });
        }
        foreach (var (k, m, hiz) in yazilanlar.Where((_, i) => i % 3 == 0)) KesimOku(k, m, hiz);
        for (var i = 0; i < 900; i++)
        {
            var k = Sec(r, 0, 1, 4);
            KesimOku(k, Karistir(r, k switch { 0 => CsvSatirlari, 1 => EdlSatirlari, _ => CueSatirlari }, k == 4 ? Sec(r, "", "TRACK 01 AUDIO\nINDEX 01 00:00:00\n") : ""), Sec(r, BicimHizlari[..15]));
        }
        foreach (var satir in CsvSatirlari) KesimOku(0, "0,1\n" + satir, 25);
        foreach (var satir in EdlSatirlari) KesimOku(1, EdlSatirlari[2] + "\n" + satir, 30);
        foreach (var satir in CueSatirlari) KesimOku(4, "TRACK 01 AUDIO\nINDEX 01 00:00:01\n" + satir, 30);

        void AltyaziOku(int bicim, string metin)
        {
            var sure = Sec(r, 500_000L, 100_000_000L, 90_000_000_000L);
            var s = SubtitleFile.Read((SubtitleFormat)bicim, metin);
            Yaz(new { tur = "altyazioku", g = new object[] { bicim, metin, sure }, s = s?.Select(c => new object[] { c.Start, c.End, c.Text }), kat = s is null ? null : SubtitleFile.ToLayers(s, sure).Select(YaziYaz) });
        }
        for (var i = 0; i < 700; i++)
        {
            var k = r.Next(3);
            AltyaziOku(k, Karistir(r, k == 2 ? AssSatirlari : SrtSatirlari, k == 2 ? Sec(r, "", "[Events]\n", "[Events]\n", "\uFEFF[Events]\nFormat: Start, End, Text\n", "[Events]\nFormat: Start, End, Style, Text\n") : Sec(r, "", "\uFEFF", "00:00:01,000 --> 00:00:02,000\n")));
        }
        foreach (var satir in SrtSatirlari) foreach (var k in new[] { 0, 1 }) AltyaziOku(k, "00:00:01,000 --> 00:00:02,000\n" + satir);

        for (var i = 0; i < 80; i++)
        {
            var yazilar = Enumerable.Range(0, r.Next(5)).Select(_ => YaziKur(r, false)).ToArray();
            if (yazilar.Length > 1 && r.Next(2) == 0) yazilar[1] = yazilar[1].MovedTo(yazilar[0].Start);
            if (yazilar.Length > 0 && r.Next(2) == 0) yazilar[0] = yazilar[0] with { Text = Sec(r, "a\n\n b \r\nc", " \n ", "x\ry") };
            var srt = SubtitleFile.WriteSrt(yazilar);
            Yaz(new { tur = "srtyaz", g = yazilar.Select(YaziYaz), s = srt, bayt = Enumerable.Range(0, 3).Select(k => Ya(() => SubtitleFile.Bytes((SubtitleFormat)k, yazilar, 1920, 1080).Length)) });
        }
        var anlar = new[] { -5L, 0, 119, 120, 239_879, 239_880, 864_000_000, 87_000_000_000 };
        Yaz(new { tur = "srtzaman", anlar, s = anlar.Select(SubtitleFile.SrtTime) });
        foreach (var satir in new[] { "100:02,5 --> 100:03,5\nüç hane", "00:00:01,000 --> 00:00:01,000\nboş aralık", "00:00:01.000 --> 00:00:02.000\n<00:00:01.00>iki <00:00:01.0000>dört" }) foreach (var k in new[] { 0, 1 }) AltyaziOku(k, satir);
        AltyaziOku(2, "[Events]\nFormat: Text, Start, End\nDialogue: x,0:00:01.00,0:00:02.00");
        foreach (var satir in new[] { "001 AX V C -00:00:01:00 00:00:02:00 0 0", "001 AX V 00:00:01:00 00:00:02:00 0 0", "001 AX V C 00:00:01:00 00:00:02:00 0 0\nM2 AX 1e6 0", "001 AX V C 00:00:01:00 00:00:02:00 0 0\nM2 AX 0.0001 0" }) KesimOku(1, satir, 25);
        return adet;
    }
}
