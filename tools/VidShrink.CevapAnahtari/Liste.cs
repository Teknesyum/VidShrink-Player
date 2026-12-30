using VidShrink.Core;

namespace VidShrink.CevapAnahtari;

internal static partial class Program
{
    private static int Liste(string yol)
    {
        using var y = Yazar(yol);
        var adet = 0;
        void Yaz(object deger) { Satir(y, deger); adet++; }

        const string klasor = @"C:\Müzik\Liste";
        var listeler = new (string Uzanti, string Metin)[]
        {
            ("m3u", ""), ("m3u", "#EXTM3U\n"), ("m3u8", "\uFEFF#EXTM3U\r\n#EXTINF:12,Ad\r\nbir.mp4\r\n  iki.mkv  \r\n\r\nBIR.MP4\r\n"),
            ("m3u", "alt/üç.mp4\nalt\\dört.mp4\n..\\beş.mp4\n../../altı.mp4\n../../../../yedi.mp4\n./sekiz.mp4\nalt/./x/../dokuz.mp4"),
            ("m3u", "D:\\Film\\a.mp4\nd:/film/A.mp4\n\\\\sunucu\\pay\\b.mp4\n//sunucu/pay/B.mp4\n\\\\sunucu\\pay\\..\\..\\c.mp4"),
            ("m3u", "http://ornek.com/a.mp4\nHTTP://ornek.com/b.m3u8?x=1&y=2\nhttps://\nhttp:yol\nhttp://bos luk/a.mp4\nrtsp://k:s@h:554/x\nudp://@239.0.0.1:1234\nmms://h/a.wma"),
            ("m3u", "Sanatçı: Parça.mp3\nAC: DC.mp3\nab:cd.mp3\na+b:c.mp3\n1a:b.mp3\nfoo_bar:x.mp3"),
            ("m3u", "file:///C:/M%C3%BCzik/a%20b.mp4\nfile://sunucu/pay/x%23y.mp4\nFILE:///D:/q.mp4\nfile:///C:/a.mp4#son\nfile:///C:/100%25.mp4\nfile:///C:/a%zz.mp4"),
            ("m3u", "başka.m3u8\nic.PLS\nhttp://h/ic.m3u8\nson.mp4\nson.mp4.\nnokta. \nal?t.mp4\nyıldız*.mp4"),
            ("m3u", "# yorum\n#EXTINF\n #boşluklu yorum\n.gizli.mp4\nx\t.mp4\n%20.mp4"),
            ("bilinmeyen", "bir.mp4"), ("", "bir.mp4"), ("M3U", "bir.mp4\rbir2.mp4"),
            ("pls", "[playlist]\nFile2=iki.mp4\nFile1=bir.mp4\nTitle1=Bir\nNumberOfEntries=2\nVersion=2"),
            ("PLS", "file1 = a.mp4 \r\nFILE10=on.mp4\r\nFile9=dokuz.mp4\r\nFile1=son.mp4\r\nFile=yok.mp4\r\nFile99999999999=tasma.mp4\r\nxFile3=yok.mp4\r\nFile4=\r\nFile5=a=b.mp4\r\nFile-6=x.mp4"),
            ("pls", "File1=http://radyo.com:8000/\nTitle1=Radyo\nLength1=-1"),
            ("wpl", "<?wpl version=\"1.0\"?><smil><body><seq><media src=\"a &amp; b.mp4\"/><media cid=\"{1}\" src='..\\tek&apos;li.mp4' /><MEDIA SRC = \"c.mp4\"></seq></body></smil>"),
            ("zpl", "<media data-src=\"d.mp4\"/><mediax src=\"yok.mp4\"/><media src=yok.mp4/><media src=\"\"/><media a=\"1>2\" src=\"yok2.mp4\"/><media src=\"x>y.mp4\"/><media asrc=\"yok3.mp4\" src=\"var.mp4\"/>"),
            ("wpl", "<media src=\"&#252;.mp4\"/><media src=\"&#xFC;b.mp4\"/><media src=\"&lt;&gt;&quot;.mp4\"/><media src=\"&bilinmez;.mp4\"/><media src=\"&amp;amp;.mp4\"/><media src=\"a&b.mp4\"/><media src=\"&#1F;x.mp4\"/><media src=\"kapanmaz.mp4"),
            ("asx", "<asx version=\"3.0\"><entry><ref href=\"http://h/a.asf\"/></entry><ENTRY><REF HREF='b.wmv'/></ENTRY><entryref href=\"yok.asx\"/></asx>"),
            ("wax", "<ref href=\"a.wma\"/>"), ("wvx", "<ref\n  href=\"a.wmv\"/>"), ("wmx", "<ref href = 'a.wmv'/>"),
        };
        foreach (var (uzanti, metin) in listeler)
            Yaz(new { tur = "oku", uzanti, metin, klasor, sonuc = PlaylistFile.Parse(metin, uzanti, klasor), baslik = PlaylistFile.PlsTitle(metin) });

        foreach (var metin in new[]
        {
            "Title1=Tek", "File1=\nTitle1=Boş yol", "File1=a\nTitle1=", "File2=b\nTitle2=İki\nFile1=a", "File3=c\nTitle3= Üç \nFile5=e\nTitle5=Beş",
            "TITLE1=Büyük\nfile1=a", "File1=a\nTitle1=Eski\nTitle1=Yeni", "\uFEFFFile1=a\nTitle1 = Ad = değer",
        })
            Yaz(new { tur = "baslik", metin, baslik = PlaylistFile.PlsTitle(metin) });

        var girdiler = new PlaylistEntry[][]
        {
            Array.Empty<PlaylistEntry>(),
            new PlaylistEntry[] { new(@"C:\Müzik\Liste\a.mp4"), new(@"c:\müzik\liste\Alt\b.c.mkv", 12.5), new(@"C:\Müzik\c.mp4", 13.5, "Ad\r\nsoyad"), new(@"D:\d.mp4", 0, "") },
            new PlaylistEntry[] { new(@"C:\Müzik\Liste\#a.mp4"), new(@"C:\Müzik\Liste\ boşluk.mp4", -3), new(@"C:\Müzik\Listem\e.mp4"), new(@"C:\Müzik\Liste"), new("göreli.mp4", 1.49) },
            new PlaylistEntry[] { new("http://h/a.mp4"), new("http://h/b.mp4", 61.2), new("http://h/c.mp4", null, " Radyo "), new(@"\\s\p\f.mp4", 0.4), new(@"C:\Müzik\Liste\.mp4"), new(@"C:\Müzik\Liste\uzantisiz") },
        };
        foreach (var girdi in girdiler)
            foreach (var k in new[] { klasor, "", @"\\s\p", @"C:\" })
                Yaz(new { tur = "yaz", klasor = k, girdi, sonuc = PlaylistFile.Format(girdi, k) });

        foreach (var ad in new string?[]
        {
            null, "", "  ", "Liste", " Akşam ", "a/b\\c:d", "...", "___", "_._", "ad...", "ad . . ", "CON", "con.txt", "com1", "COM10", "lpt9 .x", "nul ", "aux", "a\tb",
            "a\u0085b", "<>|?*\"", "a?", new string('x', 100), new string('x', 130), new string('x', 98) + ". yz", new string('ş', 101), "🎬 film", ".gizli",
        })
            Yaz(new { tur = "ad", ad, sonuc = NamedPlaylists.CleanName(ad) });

        foreach (var metin in new[]
        {
            "", "#EXTM3U\na.ts",
            "#EXT-X-STREAM-INF:BANDWIDTH=1280000,RESOLUTION=1280x720\na\n#EXT-X-STREAM-INF:BANDWIDTH=2560000,RESOLUTION=1920X1080\nb\n#EXT-X-STREAM-INF:BANDWIDTH=640000\nc",
            "#EXT-X-STREAM-INF:CODECS=\"avc1,mp4a\",BANDWIDTH=5,RESOLUTION=1x2\r\n#ext-x-stream-inf:bandwidth=7 , resolution = 3x4\r\n",
            "#EXT-X-STREAM-INF:BANDWIDTH=5\n#EXT-X-STREAM-INF:BANDWIDTH=5,RESOLUTION=9x9\n#EXT-X-STREAM-INF:BANDWIDTH=0\n#EXT-X-STREAM-INF:BANDWIDTH=-4\n#EXT-X-STREAM-INF:BANDWIDTH=x",
            "#EXT-X-STREAM-INF:AVERAGE-BANDWIDTH=9,BANDWIDTH=\"8\",RESOLUTION=0x4\n#EXT-X-STREAM-INF:NAME=\"kapanmaz,BANDWIDTH=3\n#EXT-X-STREAM-INF:BANDWIDTH=2,RESOLUTION=1x2x3\n#EXT-X-STREAM-INF:BANDWIDTH=+1",
            "  #EXT-X-STREAM-INF:BANDWIDTH=99999999999999999999\n#EXT-X-STREAM-INF:BANDWIDTH=9999999999,RESOLUTION=99999999999x1\n#EXT-X-I-FRAME-STREAM-INF:BANDWIDTH=4\n#EXT-X-STREAM-INF:X,BANDWIDTH=6",
        })
            Yaz(new { tur = "hls", metin, sonuc = HlsVariants.Parse(metin) });
        foreach (var adres in new string?[] { null, "a.m3u8", "http://h/a.m3u8", "https://h/a.M3U8?t=1", "http://h/a.mp4", "http://h/a.m3u8/b", "http://h/", "ftp://h/a.m3u8", "rtsp://h/a.m3u8" })
            Yaz(new { tur = "aday", adres, sonuc = HlsVariants.IsCandidate(adres) });

        return adet;
    }
}
