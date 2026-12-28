using VidShrink.Core;

namespace VidShrink.CevapAnahtari;

internal static partial class Program
{
    private static void KaydediciYardimcilar(RecorderRequest win, Action<string, string, object, object> yaz)
    {
        foreach (var (path, container, exists) in new (string, RecorderContainer, string[])[] {
            ("kayıt.gif", RecorderContainer.Gif, []),
            ("kayıt.yakalama.mkv", RecorderContainer.Mov, ["kayıt.mov", "kayıt_2.mov", "kayıt.yakalama.mp4"]),
            ("kayıt.yakalama.parça.YAKALAMA.MKV", RecorderContainer.Mp4, []),
            ("kayıt.mkv", RecorderContainer.Mkv, ["kayıt.mp4", "kayıt_2.mp4"]),
            (".mp4", RecorderContainer.Mp4, []), ("kayıt.", RecorderContainer.Mov, []), ("  ", RecorderContainer.Gif, []) })
        {
            var request = win with { Container = container };
            var capture = RecorderArguments.MatroskaCapturePath(path);
            yaz("yol", path, new { path, container, exists }, new {
                ext = RecorderArguments.Extension(container), parsed = RecorderArguments.ContainerOf(path),
                capture = RecorderArguments.CapturePath(path, container), captureContainer = RecorderArguments.CaptureContainer(container),
                request = KayitIstegi(RecorderArguments.CaptureRequest(request)), inMatroska = RecorderArguments.CapturesInMatroska(request),
                survives = RecorderArguments.SurvivesKill(container), generated = capture,
                delivery = RecorderArguments.MatroskaDeliveryPath(path, ".mov"),
                marked = RecorderArguments.IsMatroskaCapture(path), remux = RecorderArguments.RemuxTarget(path, exists.Contains),
                recovered = RecorderArguments.RecoveryTarget(path, container, exists.Contains),
                built = KayitSonucu(() => RecorderArguments.BuildRemuxToMp4(path, "hedef.mp4")),
                invalid = KayitSonucu(() => RecorderArguments.BuildRemuxToMp4(path, "hedef.mov")),
                delivered = RecorderArguments.BuildMatroskaDelivery(capture, "hedef.mov"),
                audioCodecs = RecorderArguments.AudioCodecsFor(container)
            });
        }

        foreach (var pixel in new string?[] { null, "", " NV12 ", "p010LE", "yuv422p10le", "yuv444p", "rgb24" })
            yaz("piksel", pixel ?? "null", new { pixel }, RecorderArguments.StoredPixelFormat(pixel));

        foreach (var (w, h, x, y, s, scale) in new (double, double, double, double, double, double)[] {
            (640, 480, 20.25, 40.75, 0, 2), (640, 480, -60, -20, 0, 1.5), (800, 400, 20, 20, -5, 0),
            (2, 3, 1919, 10, 0, 1), (200, 100, 4000, 40, 0, 2), (700, 500, -500, -800, -900, 1.25) })
            yaz("kirpma", $"{w}-{h}-{x}-{y}-{s}-{scale}", new { w, h, x, y, s, scale },
                RecorderArguments.WindowCrop(x, y, w, h, s, 0, 1920, 1080, scale)!);

        ScreenBounds[] displays = [new(1, -800, 0, 800, 600), new(0, 0, 0, 1920, 1081), new(2, 1950, 0, 1920, 1080)];
        foreach (var region in new RecorderRegion[] { new(-101, 30, 200, 200), new(-100, 30, 200, 200),
            new(1900, 30, 100, 200), new(1960, 30, 200, 200), new(0, 0, 0, 0), new(0, 1100, 64, 64) })
            yaz("monitor", $"{region.X}-{region.Y}-{region.Width}", new { displays, region }, new {
                screen = RecorderArguments.ScreenOf(displays, region), covered = RecorderLayout.Covered(displays, region),
                union = RecorderLayout.Union(displays)
            });

        foreach (var shape in Enum.GetValues<WebcamShape>())
        foreach (var place in new WebcamPlacement[] { new(0, 0, .05), new(1, 1, .5), new(.125, .375, .25) })
        {
            var area = new RecorderRegion(-5, 8, 1010, 754);
            yaz("kamera-yerlesimi", $"{shape}-{place.X}-{place.Y}-{place.Size}", new { shape, place, area }, new {
                rect = WebcamLayout.Rect(area, place, shape), moved = WebcamLayout.Move(area, place, shape, 66, -130),
                enlarged = WebcamLayout.Resize(area, place, shape, 300), shrunk = WebcamLayout.Resize(area, place, shape, -900)
            });
        }

        foreach (var (white, peak) in new[] { (80.0, 10.0), (79.9, 1000.0), (203.0, 1000.0), (400.0, 1500.3) })
            yaz("ton-esleme", $"{white}-{peak}", new { white, peak }, RecorderArguments.HdrSdrChain(white, peak));

        foreach (var mb in new[] { -0.0000001, 0, .0000009, .000001, 1.2345678, 2048.5000009, 1e13, -1e13 })
            yaz("bayt", $"{mb}", new { mb }, RecorderArguments.LimitBytes(mb));
    }
}
