using System.Text.Json;
using System.Text.Json.Nodes;
using VidShrink.Core;
using VidShrink.Core.Editing;

namespace VidShrink.CevapAnahtari;

internal static partial class Program
{
    private const int AktarmaSayisi = 1000;
    private const int AktarmaYardimciSayisi = 300;

    private static readonly string[] AktarmaCiktilari = { "C:/cikti/a.mp4", "C:/cikti/a.mp4", "C:/cikti/a.mkv", "C:/cikti/a.mov", "C:/cikti/a.webm", "C:/cikti/İğne 'x'.MP4", "C:/cikti/a.ts", "C:/cikti/a.m4v", "C:/cikti/a" };

    private static readonly string[] AktarmaBicimleri = { "mov,mp4,m4a,3gp,3g2,mj2", "matroska,webm", "mpegts", "avi" };

    private static JsonObject BilgiYaz(MediaInfo m)
    {
        var bos = JsonSerializer.SerializeToNode(new MediaInfo { FilePath = "", FileSizeBytes = 0, DurationSeconds = 0, Width = 0, Height = 0, Fps = 0, VideoCodec = "", TotalBitrateBps = 0 }, Json)!.AsObject();
        var dolu = JsonSerializer.SerializeToNode(m, Json)!.AsObject();
        foreach (var (ad, deger) in bos.ToArray())
            if (JsonNode.DeepEquals(deger, dolu[ad])) dolu.Remove(ad);
        return dolu;
    }

    private static MediaInfo AktarmaBilgisi(Random r, string yol)
    {
        var ses = Sec(r, "aac", "aac", "aac", "opus", "ac3", "mp3", "flac", null);
        var izler = new List<SourceStream> { Akis(0, StreamKind.Video, "h264") };
        if (ses is not null)
            for (var i = r.Next(3) == 0 ? r.Next(2, 4) : 1; i > 0; i--)
                izler.Add(Akis(izler.Count, StreamKind.Audio, r.Next(6) == 0 ? "opus" : ses, Sec(r, null, "tur", "eng"), i == 1, kanal: Sec(r, 1, 2, 2, 6), hiz: Sec(r, 48000, 48000, 44100, 0)));
        for (var i = r.Next(3) == 0 ? r.Next(1, 3) : 0; i > 0; i--)
            izler.Add(Akis(izler.Count, StreamKind.Subtitle, Sec(r, "subrip", "mov_text", "ass", "hdmv_pgs_subtitle"), Sec(r, null, "tur"), i == 1, r.Next(3) == 0));
        if (r.Next(8) == 0) izler.Add(Akis(izler.Count, StreamKind.Video, "mjpeg", kapak: true));
        if (r.Next(8) == 0) izler.Add(Akis(izler.Count, StreamKind.Attachment, "ttf"));
        var (en, boy) = Sec(r, (1920, 1080), (1920, 1080), (1280, 720), (1080, 1920), (3840, 2160), (641, 361));
        var m = Kaynak(en, boy, Sec(r, 30, 30, 29.97, 23.976, 60, 0), 40) with
        {
            FilePath = yol, VideoCodec = Sec(r, "h264", "h264", "h264", "hevc", "av1", "vp9", "mpeg2video", "mpeg4"), AudioCodec = ses, AudioChannels = ses is null ? 0 : 2,
            FormatName = Sec(r, AktarmaBicimleri), Streams = izler, VideoProfile = Sec(r, "High", "Main", null), VideoTimeBase = r.Next(12) == 0 ? null : "1/15360",
            VideoExtradataHash = "SHA256:aa", VideoDelayFrames = r.Next(3), VideoCodecTag = Sec(r, null, "avc1", "hvc1", "hev1")
        };
        if (r.Next(6) == 0) m = m with { PixelFormat = "yuv420p10le", BitDepth = 10 };
        if (r.Next(10) == 0) m = m with { PixelFormat = Sec(r, null, "yuv422p", "yuv444p") };
        if (r.Next(12) == 0) m = m with { ParNum = 64, ParDen = 45 };
        if (r.Next(12) == 0) m = m with { IsHdr = true, BitDepth = 10, PixelFormat = "yuv420p10le", ColorPrimaries = "bt2020", ColorTransfer = "smpte2084", ColorSpace = "bt2020nc", ColorRange = "tv" };
        if (r.Next(3) == 0)
            m = m with { Chapters = Enumerable.Range(0, r.Next(1, 4)).Select(i => new ChapterMark(i + 1, i * .7, i == 2 ? 9 : (i + 1) * .7, Sec(r, null, "Bölüm", " "))).ToArray() };
        return m;
    }

    private static MediaInfo AktarmaEsi(Random r, MediaInfo m, string yol)
    {
        var e = m with { FilePath = yol };
        return r.Next(18) switch
        {
            0 => e with { VideoCodec = "hevc" }, 1 => e with { VideoProfile = "Baseline" }, 2 => e with { VideoExtradataHash = "SHA256:bb" }, 3 => e with { Width = 640 },
            4 => e with { ParNum = 4, ParDen = 3 }, 5 => e with { PixelFormat = "yuv444p" }, 6 => e with { Fps = 25 }, 7 => e with { VideoTimeBase = "1/90000" },
            8 => e with { AudioCodec = null, Streams = e.Streams.Where(s => s.Kind != StreamKind.Audio).ToArray() },
            9 => e with { Streams = e.Streams.Select(s => s.Kind == StreamKind.Audio ? s with { SampleRate = 32000 } : s).ToArray() },
            10 => e with { AudioChannels = 1 }, 11 => e with { Streams = e.Streams.Append(Akis(9, StreamKind.Audio, "aac", kanal: 2, hiz: 48000)).ToArray() },
            12 => AktarmaBilgisi(r, yol), _ => e
        };
    }

    private static ExportSource AktarmaKaynagi(Random r, MediaInfo m)
    {
        var aralik = Sec(r, .5, .5, .25, 1.001);
        var kareler = r.Next(12) == 0 ? Array.Empty<double>() : Enumerable.Range(0, 24).Select(i => Math.Round(i * aralik, 6)).ToArray();
        var kesim = r.Next(5) == 0 ? null : kareler.Where(_ => r.Next(8) > 0).Select((k, i) => new SmartCutPoint(k, i * 15)).ToArray();
        return new ExportSource(m, kareler, Sec(r, 0, 0, 1.4, Ondalik(r, -.5, 3)), kesim);
    }

    private static EditClip DuzParca(Random r, int kaynak)
    {
        var bas = Sec(r, 0L, r.Next(4) * 120_000L, r.Next(4) * 120_000L, r.NextInt64(500_000));
        return new EditClip(bas, bas + Sec(r, r.Next(1, 5) * 120_000L, 1L, 20_000 + r.NextInt64(900_000)))
        {
            Source = r.Next(kaynak), Label = Sec(r, null, null, "ad"),
            Transition = r.Next(14) == 0 ? new ClipTransition((TransitionKind)r.Next(Enum.GetValues<TransitionKind>().Length), 24_000 + r.NextInt64(200_000)) : null
        };
    }

    private static EditClip TemizParca(Random r, int kaynak)
    {
        var bas = r.Next(6) == 0 ? r.NextInt64(500_000) : r.Next(8) * 120_000L;
        var hizli = r.Next(12) == 0;
        return new EditClip(bas, bas + Sec(r, r.Next(1, 7) * 120_000L, 120_000 + r.NextInt64(900_000)), hizli ? Hiz(r) : 1m) { Source = r.Next(kaynak), Label = Sec(r, null, null, "ad") };
    }

    private static EditExportSettings AktarmaAyari(Random r) => r.Next(3) > 0 ? EditExportSettings.Default : new EditExportSettings
    {
        Width = Sec(r, 0, 1280, 1080), Height = Sec(r, 0, 720, 1920), Fps = Sec(r, 0, 25, 23.976, 60), VideoCodec = Sec(r, "libx264", "libx265", "libsvtav1"),
        Crf = Sec(r, 18, 23, 28), AudioKbps = Sec(r, 192, 96, 320), AudioOnly = r.Next(3) == 0
    };

    private static object[] AyarYaz(EditExportSettings a) => new object[] { a.Width, a.Height, SayiYaz(a.Fps), a.VideoCodec, a.Crf, a.AudioKbps, a.AudioOnly };

    private static object?[] AdimYaz(ExportStep a) => new object?[]
    {
        a.Args, SayiYaz(a.DurationSeconds), a.ListPath, a.ListContent, a.AudioListPath, a.AudioListContent, a.ExtraLists.Select(l => new[] { l.Path, l.Content })
    };

    private static object PlanYaz(ExportPlan p) => new
    {
        kip = new[] { (int)p.Requested, (int)p.Effective }, adim = p.Steps.Select(AdimYaz), ters = p.ReverseOverLimit, sinir = SayiYaz(p.ReverseLimitSeconds),
        yer = new[] { p.OutputPath, p.WorkDirectory }, hareket = p.MotionClips, kayma = p.KeyframeLeads.Select(SayiYaz),
        zorla = new[] { p.TextForcedFull, p.EffectsForcedFull, p.AudioForcedFull, p.MergeForcedFull, p.SettingsForcedFull, p.TransitionsForcedFull, p.MusicForcedFull, p.LayersForcedFull },
        karar = (int?)p.MergeDecision, yazi = p.SubtitlePath is null ? null : new[] { p.SubtitlePath, p.SubtitleContent, p.FontsDirectory }, tip = p.FontFamilies
    };

    private static object[] BolumYaz(IEnumerable<RecorderChapter> b) => b.Select(x => (object)new object[] { x.Start.Ticks, x.End.Ticks, x.Title }).ToArray();

    private static int DuzenleyiciAktarma(string yol)
    {
        using var y = Yazar(yol);
        var r = new Random(60231);
        var adet = 0;
        void Yaz(object o) { Satir(y, o); adet++; }

        for (var i = 0; i < AktarmaSayisi; i++)
        {
            var n = Sec(r, 1, 1, 2, 3);
            var temiz = r.Next(5) < 3;
            var ilk = AktarmaBilgisi(r, "C:/kaynak/bir.mp4");
            if (temiz)
                ilk = ilk with
                {
                    VideoCodec = Sec(r, "h264", "h264", "hevc", "vp9", "av1", "mpeg2video"), PixelFormat = "yuv420p", BitDepth = 8, VideoTimeBase = "1/15360", AudioCodec = "aac", AudioChannels = 2,
                    Streams = ilk.Streams.Where(s => s.Kind != StreamKind.Audio).Append(Akis(5, StreamKind.Audio, "aac", "tur", true, kanal: 2, hiz: 48000)).ToArray()
                };
            var kaynaklar = Enumerable.Range(0, n).ToDictionary(k => k, k => AktarmaKaynagi(r, k == 0 ? ilk : temiz && r.Next(5) > 0 ? ilk with { FilePath = "C:/kaynak/es 'ı'.mp4" } : AktarmaEsi(r, ilk, $"C:/kaynak/{k} 'ı'.mkv")));
            if (r.Next(40) == 0) kaynaklar.Remove(n - 1);
            var tarz = r.Next(20);
            var parcalar = Enumerable.Range(0, r.Next(30) == 0 ? 0 : r.Next(1, 5)).Select(_ => temiz ? TemizParca(r, n) : tarz < 13 ? DuzParca(r, n)
                : tarz < 17 ? HafifParca(r, new[] { 700_000L, 500_000L, 300_000L }) : ParcaKur(r)).Select(c => c with { Source = Math.Min(c.Source, n - 1) }).ToArray();
            if (r.Next(temiz ? 25 : 12) == 0 && parcalar.Length > 0) parcalar[0] = new EditClip(parcalar[0].SourceStart, parcalar[0].SourceEnd, 1m, true) { Source = parcalar[0].Source };
            var kare = Sec(r, default, default, default, new EditFrame(16, 9), new EditFrame(9, 16));
            var sade = r.Next(5) > 1;
            var yazilar = sade || r.Next(2) == 0 ? Array.Empty<TextLayer>() : Enumerable.Range(0, r.Next(1, 3)).Select(_ => YaziKur(r, false)).ToArray();
            var katlar = sade || r.Next(2) == 0 ? Array.Empty<VideoLayer>() : Enumerable.Range(0, r.Next(1, 3)).Select(_ => KatKur(r, false)).ToArray();
            var ek = temiz ? r.Next(14) : 0;
            if (temiz)
            {
                sade = true;
                yazilar = ek == 1 ? new[] { YaziKur(r, false) } : Array.Empty<TextLayer>();
                katlar = ek == 2 ? new[] { KatKur(r, false) } : Array.Empty<VideoLayer>();
                if (r.Next(4) > 0) kare = default;
                if (ek is 5 or 6 && parcalar.Length > 1)
                    parcalar[0] = parcalar[0] with { Transition = new ClipTransition((TransitionKind)r.Next(Enum.GetValues<TransitionKind>().Length), 24_000 + r.NextInt64(60_000)) };
            }

            var t = new EditTimeline(parcalar, null, yazilar, null, kare, katlar);
            if (ek == 3) t.SetMusic(MuzikKur(r));
            if (ek == 4) t.AddAudio(SesKur(r));
            if (!sade && r.Next(2) == 0) t.SetMusic(MuzikKur(r));
            if (!sade && r.Next(2) == 0)
                for (var k = r.Next(1, 3); k > 0; k--) t.AddAudio(SesKur(r));

            var kip = (ExportMode)r.Next(3);
            if (kip == ExportMode.Full && r.Next(2) == 0) kip = Sec(r, ExportMode.Fast, ExportMode.Smart);
            var cikti = Sec(r, AktarmaCiktilari);
            var ayar = temiz && r.Next(8) > 0 ? EditExportSettings.Default : AktarmaAyari(r);
            if (ayar.AudioOnly) cikti = Sec(r, "C:/cikti/s.m4a", "C:/cikti/s.MP3");
            var butce = Sec(r, 4_000_000_000L, 900_000_000L, 50_000_000L);
            var iz = Sec(r, EditAudioTrack.All, EditAudioTrack.All, EditAudioTrack.All, EditAudioTrack.None, 0, 1, 5);
            if (temiz && r.Next(5) > 0) iz = EditAudioTrack.All;
            var kodlayici = Sec(r, null, null, new[] { "libx264", "libx265" }, new[] { "libsvtav1", "libvpx-vp9", "mpeg2video", "libaom-av1" }, Array.Empty<string>());
            if (temiz && r.Next(3) > 0) kodlayici = null;
            Func<string, bool>? varMi = kodlayici is null ? null : kodlayici.Contains;
            var (meta, bolumlu, baslik) = (r.Next(4) == 0, r.Next(3) == 0, Sec(r, EditChapters.DefaultTitle, "Bölüm {0}", "sabit"));
            var ortak = "C:/is";
            var parca = r.Next(3) == 0;
            var eksik = parca && r.Next(20) == 0 ? 1 : 0;
            var ciktilar = Enumerable.Range(0, Math.Max(0, parcalar.Length - eksik)).Select(k => cikti.Replace("/cikti/", $"/cikti/{k}-")).ToArray();
            var isler = ciktilar.Select((_, k) => $"{ortak}/{k}").ToArray();
            object Kur()
            {
                if (parca) return EditExport.BuildSegments(t, kaynaklar, kip, ciktilar, isler, butce, varMi, meta, ayar, iz, bolumlu, baslik).Select(PlanYaz).ToArray();
                return new[] { PlanYaz(EditExport.Build(t, kaynaklar, kip, cikti, ortak, butce, varMi, meta, ayar, iz, bolumlu, baslik)) };
            }

            object Tek()
            {
                var k = kaynaklar[0];
                return new[] { PlanYaz(EditExport.Build(t, k.Info, k.Keyframes, k.StartTime, kip, cikti, ortak, butce, k.Cuts, varMi, meta, ayar, iz)) };
            }

            Yaz(new
            {
                tur = "aktarma",
                k = kaynaklar.Select(k => new object?[] { k.Key, BilgiYaz(k.Value.Info), k.Value.Keyframes, SayiYaz(k.Value.StartTime), k.Value.Cuts?.Select(c => new object[] { c.Time, c.Packet }) }),
                c = Parcalar(t.Clips), t = t.Texts.Select(YaziYaz), f = new[] { t.Frame.Num, t.Frame.Den }, m = MuzikYaz(t.Music), l = t.Layers.Select(KatYaz), a = t.AudioClips.Select(SesYaz),
                kip = (int)kip, cikti, ayar = AyarYaz(ayar), butce, iz, kodlayici, meta, bolumlu, baslik, parca, eksik,
                s = AktarmaYa(Kur), tek = !parca && n == 1 && i % 4 == 0 && kaynaklar.Count == 1 ? AktarmaYa(Tek) : null,
                bolum = AktarmaYa(() => BolumYaz(EditExport.ChaptersFor(t, kaynaklar, bolumlu, baslik)))
            });
        }

        for (var i = 0; i < AktarmaYardimciSayisi; i++)
        {
            var bilgi = AktarmaBilgisi(r, "C:/kaynak/bir.mp4");
            var es = AktarmaEsi(r, bilgi, "C:/iki.mp4");
            var iz = Sec(r, -2, -1, 0, 1, 2, 7);
            var hiz = Hiz(r);
            var hasta = Sec(r, 0, 1.4, -2);
            var csv = string.Join(Sec(r, "\n", "\r\n"), Enumerable.Range(0, r.Next(12)).Select(_ => Sec(r, $"{Ondalik(r, -1, 20)},K__", $"{Ondalik(r, -1, 20)},K__", $"{Ondalik(r, -1, 20)},___", "N/A,K__", "", "1.4", "abc", $"{Ondalik(r, 0, 9)},K_D,")));
            var paketler = Enumerable.Range(0, r.Next(14)).Select(k => new SmartCutPacket(r.Next(40) == 0 ? double.NaN : Math.Round(k * .1 + r.Next(-2, 3) * .1, 3), r.Next(3) == 0)).ToArray();
            var ayar = new EditExportSettings
            {
                Width = Sec(r, 0, 1920, 641, -2, 8194), Height = Sec(r, 0, 1080, 361, 8192), Fps = Sec(r, 0, 30, 240, 240.1, -1, double.NaN),
                VideoCodec = Sec(r, "libx264", "libx264", "vp9"), Crf = Sec(r, 18, 0, 51, 52, -1), AudioKbps = Sec(r, 192, 32, 31, 512, 513)
            };
            var cikti = Sec(r, AktarmaCiktilari);
            Yaz(new
            {
                tur = "yardimci", bilgi = BilgiYaz(bilgi), es = BilgiYaz(es), iz, hiz = (int)(hiz * 100), hasta, csv, paketler = paketler.Select(p => new[] { SayiYaz(p.Time), p.Key }), ayar = AyarYaz(ayar), cikti,
                s = new object?[]
                {
                    EditAudioTrack.Resolve(bilgi, iz), EditAudioTrack.Tracks(bilgi, iz), BilgiYaz(EditAudioTrack.Select(bilgi, iz)), EditAudioTrack.Language(bilgi, iz),
                    (int)MergeCompatibility.Check(new[] { bilgi, es }), EditExport.AtempoFilter(hiz), EditExport.SupportsSegments(bilgi),
                    new[] { EditExport.SmartAudioCopies(bilgi, false, cikti), EditExport.SmartAudioCopies(bilgi, true, cikti) }, SayiYaz(SmartCutCodec.CopySeekNudge(bilgi)),
                    KareYaz(EditExport.ParseKeyframes(csv)), SmartCutCodec.ParsePackets(csv).Select(p => new[] { SayiYaz(p.Time), p.Key }),
                    SmartCutCodec.CleanCuts(paketler, hasta).Select(p => new object[] { SayiYaz(p.Time), p.Packet }),
                    SmartCutCodec.Resolve(bilgi) is { } e ? new object?[] { e.Encoder, e.VideoArgs, e.Container, e.Extension, e.OutputTag } : null,
                    ayar.Invalid(), new[] { ayar.Preset, ayar.AudioBitrate, EditExportSettings.AudioOnlyCodec(cikti) },
                    AktarmaYa(() => EditChapters.Markers(bilgi.Chapters, hasta).Select(m => new object?[] { m.Time, m.Name }).ToArray())
                }
            });
        }

        return adet;
    }

    private static object KareYaz((IReadOnlyList<double> Keyframes, double StartTime) k) => new object[] { k.Keyframes, k.StartTime };

    private static object AktarmaYa<T>(Func<T> kos)
    {
        try { return kos()!; }
        catch (Exception e) when (e is ArgumentException or KeyNotFoundException or InvalidOperationException) { return "hata"; }
    }
}
