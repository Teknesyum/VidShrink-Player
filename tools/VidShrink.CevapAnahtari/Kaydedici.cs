using System.Text.Json;
using System.Text.Json.Nodes;
using VidShrink.Core;

namespace VidShrink.CevapAnahtari;

internal static partial class Program
{
    private static int Kaydedici(string yol)
    {
        using var y = Yazar(yol);
        var adet = 0;
        void Yaz(string tur, string ad, object girdi, object sonuc)
        {
            Satir(y, new { tur, ad, girdi, sonuc });
            adet++;
        }

        void Komut(string ad, RecorderRequest r, string? cikti = null)
        {
            cikti ??= "kayıt." + RecorderArguments.Extension(r.Container);
            var input = KayitIstegi(r);
            var errors = RecorderArguments.Validate(r, cikti);
            var chosen = RecorderArguments.ChooseCapture(r, true, out var reason);
            var fallback = RecorderArguments.ChooseCapture(r, false, out var fallbackReason);
            var available = new[] { "hevc_qsv", "libx265" };
            var hdrRequest = RecorderArguments.WithHdrCodec(r, available.Contains, out var hdrOutcome);
            var hdrFallback = RecorderArguments.WithHdrCodec(r, _ => false, out var hdrFallbackOutcome);
            var dda = RecorderArguments.DdagrabTarget(r);
            Yaz("komut", ad, new { request = input, cikti, available }, new
            {
                errors,
                ffmpeg = KayitSonucu(() => RecorderArguments.Build(r, cikti)),
                snapshot = KayitSonucu(() => RecorderArguments.BuildSnapshot(r, "kare.png")),
                probe = KayitSonucu(() => RecorderArguments.BuildDdagrabProbe(r)),
                raw = KayitSonucu(() => RecorderArguments.BuildFrameGrab(r, "kare.raw")),
                blocker = RecorderArguments.DdagrabBlocker(r),
                dda = dda is { } d ? new { d.Output.Index, d.Local } : null,
                area = RecorderArguments.CaptureArea(r),
                clipped = RecorderArguments.WindowClipped(r),
                masks = RecorderArguments.MaskBoxes(r),
                keepsFrame = RecorderArguments.KeepsDeviceFrame(r),
                capture = new { changes = KayitFarki(input, chosen), reason },
                fallback = new { changes = KayitFarki(input, fallback), reason = fallbackReason },
                hdrChoice = new { changes = KayitFarki(input, hdrRequest), outcome = hdrOutcome },
                hdrFallback = new { changes = KayitFarki(input, hdrFallback), outcome = hdrFallbackOutcome },
                hdrCapture = RecorderArguments.HdrCapture(r),
                hdrLost = RecorderArguments.HdrLost(r),
                tonemap = RecorderArguments.HdrTonemapCapture(r),
                tonemapMissing = RecorderArguments.HdrTonemapMissing(r),
                hdrOnGdi = RecorderArguments.HdrOnGdigrab(r),
                white = RecorderArguments.SdrWhite(r),
                whiteAssumed = RecorderArguments.SdrWhiteAssumed(r),
                peak = RecorderArguments.PeakNits(r),
                hdrStatic = RecorderArguments.HdrStatic(r)
            });
        }

        var win = new RecorderRequest { Platform = RecorderPlatform.Windows, Target = RecorderTargetKind.Screen };
        var mac = win with { Platform = RecorderPlatform.MacOs };
        var linux = win with { Platform = RecorderPlatform.Linux };
        ScreenBounds[] screens = [new(0, 0, 0, 1920, 1080), new(1, -1600, 0, 1601, 901)];
        var rect = new RecorderRegion(-1560, 20, 640, 480);
        var positive = new RecorderRegion(80, 30, 640, 480);
        var camMode = new CameraMode(1920, 1080, 30000.0 / 1001);
        foreach (var host in new[] { win, mac, linux })
        {
            var prefix = host.Platform.ToString();
            Komut(prefix + "-ekran", host);
            Komut(prefix + "-tek-monitor", host with { Screens = [screens[0]] });
            Komut(prefix + "-ikinci-monitor", host with { Screens = screens, ScreenIndex = 1, ShowCursor = false, ShowClicks = true });
            Komut(prefix + "-bolge", host with { Screens = screens, Region = rect, Target = RecorderTargetKind.Region,
                ScreenIndex = host.Platform == RecorderPlatform.MacOs ? 1 : 0, Scale = new(320, 240),
                PreviewPath = "önizleme.JPG", MaxDuration = TimeSpan.FromTicks(12_345_678), Display = ":2.1" });
            Komut(prefix + "-bolge-eksik", host with { Target = RecorderTargetKind.Region });
            Komut(prefix + "-bolge-negatif-tek", host with { Target = RecorderTargetKind.Region, Region = rect });
            Komut(prefix + "-pencere", host with { Target = RecorderTargetKind.Window, WindowTitle = "Örnek: pencere",
                WindowId = "0x1a0204", WindowRegion = positive, ShowClicks = true });
            Komut(prefix + "-pencere-eksik", host with { Target = RecorderTargetKind.Window });
            Komut(prefix + "-aygit", host with { Target = RecorderTargetKind.Device, FramePath = "son.png",
                MaxDuration = TimeSpan.FromTicks(14_995_000),
                Device = host.Platform == RecorderPlatform.Linux ? "/dev/video4" : "Kamera 4",
                DeviceMode = host.Platform == RecorderPlatform.Windows ? camMode : null });
            Komut(prefix + "-aygit-hata", host with { Target = RecorderTargetKind.Device, FramePath = "son.gif", MaxMegabytes = 3.5,
                DeviceMode = new(0, 1080, 0), Capture = RecorderCapture.Ddagrab,
                Device = host.Platform == RecorderPlatform.Linux ? "video4" : "geçersiz:\"4" });
        }

        foreach (var fps in new[] { -1, 0, 1, 24, 30, 60, 120, 240, 241 })
        foreach (var mode in Enum.GetValues<RecorderFrameRateMode>())
            Komut($"fps-{fps}-{mode}", win with { Fps = fps, FrameRateMode = mode, KeyframeSeconds = fps % 2 == 0 ? 0 : 60 });

        var codecs = new[] { "libx264", "libx265", "libsvtav1", "libvpx-vp9", "h264_nvenc", "hevc_nvenc", "av1_nvenc",
            "h264_qsv", "hevc_qsv", "av1_qsv", "h264_amf", "hevc_amf", "av1_amf", "h264_videotoolbox",
            "hevc_videotoolbox", "h264_vaapi", "hevc_vaapi", "LIBX264", "bilinmiyor" };
        foreach (var codec in codecs)
        {
            Yaz("kodek", codec, new { codec }, new
            {
                profiles = RecorderArguments.ProfilesFor(codec), tunes = RecorderArguments.TunesFor(codec),
                formats = RecorderArguments.PixelFormatsFor(codec), hevcOrder = RecorderArguments.HdrHevcOrder(codec),
                preset = RecorderAutoPlan.PresetFor(codec),
                pixels = RecorderArguments.PixelFormats.Select(f => new {
                    format = f, argument = RecorderArguments.PixelFormatArgument(codec, f), vp9 = RecorderArguments.Vp9ProfileFor(f)
                })
            });
            foreach (var host in new[] { win, mac, linux })
            {
                Komut($"{host.Platform}-{codec}-kalite", host with { VideoCodec = codec, Quality = 22.5, Container = RecorderContainer.Mkv });
                Komut($"{host.Platform}-{codec}-bit-hizi", host with { VideoCodec = codec, RateControl = RecorderRateControl.Bitrate,
                    BitrateKbps = 4500, MaxBitrateKbps = 5000, BufferKbits = 10000, Container = RecorderContainer.Mov });
            }
            foreach (var format in RecorderArguments.PixelFormats)
                Komut($"{codec}-{format}", win with { VideoCodec = codec, PixelFormat = format, Quality = 23.005 });
        }

        Komut("renk-eksik", win with { PixelFormat = "", ColorSpace = "uydurma", ColorRange = "uydurma" });
        Komut("renk-bilinmeyen", mac with { PixelFormat = "nv12" });
        Komut("renk-linux", linux with { ColorSpace = "smpte170m", ColorRange = "pc", Profile = "HIGH", Tune = "Grain" });
        foreach (var space in RecorderArguments.ColorSpaces)
        foreach (var range in RecorderArguments.ColorRanges)
            Komut($"{space}-{range}", win with { ColorSpace = space, ColorRange = range });
        Komut("yapı-hataları", win with { Preset = "", ScreenIndex = -1, Target = RecorderTargetKind.Region,
            Region = new(-2, -2, 17, 28), Scale = new(2, 3), BitrateKbps = 1, Profile = "other", Tune = "other",
            KeyframeSeconds = 61, PreviewPath = "a.png", FramePath = "a.jpg", MaxMegabytes = 0 }, "a.flv");
        Komut("profil-yok", linux with { VideoCodec = "libsvtav1", Profile = "main", Tune = "none", KeyframeSeconds = -1 }, "");
        Komut("vp9-profil-uyumsuz", linux with { VideoCodec = "libvpx-vp9", PixelFormat = "yuv420p10le", Profile = "0" });
        Komut("vp9-profil-uyumlu", linux with { VideoCodec = "libvpx-vp9", PixelFormat = "yuv420p10le", Profile = "2" });
        Komut("bit-hizi-eksik", win with { RateControl = RecorderRateControl.Bitrate });
        Komut("bit-hizi-sifir", win with { RateControl = RecorderRateControl.Bitrate, BitrateKbps = 0, MaxBitrateKbps = 0, BufferKbits = 0 });
        Komut("bit-hizi-tepe-alcak", win with { RateControl = RecorderRateControl.Bitrate, BitrateKbps = 500, MaxBitrateKbps = 499 });
        Komut("bit-hizi-tamponsuz", win with { RateControl = RecorderRateControl.Bitrate, BitrateKbps = 500, MaxMegabytes = 0.0000019 });
        Komut("kap-uyumsuz", win, "kayıt.mov");
        Komut("monitor-eksik", win with { ScreenIndex = 1 });
        Komut("monitor-gecersiz", win with { Screens = [new(0, 0, 0, 1, 1)] });
        Komut("monitor-arasi", win with { Target = RecorderTargetKind.Region, Screens = screens, Region = new(-80, 40, 160, 100) });
        Komut("monitor-disinda", win with { Target = RecorderTargetKind.Region, Screens = screens, Region = new(-80, 870, 160, 80) });
        Komut("monitor-indis-bolge", win with { Target = RecorderTargetKind.Region, Screens = screens, Region = positive, ScreenIndex = 1 });
        Komut("bolge-pozitif-degil", win with { Target = RecorderTargetKind.Region, Region = new(4, 3, 0, -2), Scale = new(0, 2) });
        Komut("mac-pencere-tek", mac with { Target = RecorderTargetKind.Window, WindowRegion = new(-1, -1, 99, 101) });
        Komut("mac-pencere-sifir", mac with { Target = RecorderTargetKind.Window, WindowRegion = new(0, 0, 0, 0) });
        Komut("gif", win with { Container = RecorderContainer.Gif, Fps = 50 });
        Komut("gif-hatalar", win with { Container = RecorderContainer.Gif, Fps = 51, MaxMegabytes = 1, Split = new(),
            Audio = new(["-f", "pulse", "-i", "default"], null, ["1:a"], 1) });
        Komut("limit-hatalar", win with { MaxDuration = TimeSpan.Zero, MaxMegabytes = -1, Split = new(TimeSpan.FromSeconds(-1), 0) });
        Komut("limit-uzun-bolme", win with { MaxDuration = TimeSpan.FromSeconds(1), Split = new(TimeSpan.FromSeconds(2)) });

        KaydediciGoruntu(win, mac, linux, screens, positive, Komut);
        KaydediciSes(win, mac, linux, Komut, Yaz);
        KaydediciPlanlar(win, Yaz);
        KaydediciYardimcilar(win, Yaz);
        KaydediciAygitlar(Path.Combine(Path.GetDirectoryName(yol) ?? "", "kaydedici-aygit.jsonl"));
        return adet;
    }

    private static JsonNode KayitIstegi(RecorderRequest r)
    {
        var node = JsonSerializer.SerializeToNode(r, Json)!.AsObject();
        node.Remove("maxDuration");
        node["maxDurationTicks"] = r.MaxDuration?.Ticks;
        if (r.Split is { } split)
            node["split"] = JsonSerializer.SerializeToNode(new { durationTicks = split.Duration?.Ticks, split.Megabytes }, Json);
        if (r.DeviceMode is { } mode)
            node["deviceMode"] = JsonSerializer.SerializeToNode(new { mode.Width, mode.Height, mode.Fps }, Json);
        return node;
    }

    private static JsonObject KayitFarki(JsonNode input, RecorderRequest r)
    {
        var changes = new JsonObject();
        foreach (var (name, value) in KayitIstegi(r).AsObject())
            if (!JsonNode.DeepEquals(input[name], value))
                changes[name] = value?.DeepClone();
        return changes;
    }

    private static object KayitSonucu(Func<IReadOnlyList<string>> build)
    {
        try { return new { args = build(), error = (string?)null }; }
        catch (Exception ex) when (ex is ArgumentException or InvalidOperationException)
        {
            return new { args = (IReadOnlyList<string>?)null, error = ex.Message.Replace("\r\n", "\n") };
        }
    }
}
