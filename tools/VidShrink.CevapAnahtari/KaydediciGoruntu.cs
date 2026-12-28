using VidShrink.Core;

namespace VidShrink.CevapAnahtari;

internal static partial class Program
{
    private static void KaydediciGoruntu(RecorderRequest win, RecorderRequest mac, RecorderRequest linux,
        ScreenBounds[] screens, RecorderRegion region, Action<string, RecorderRequest, string?> komut)
    {
        var display = new DdaDisplayInfo(.708, .292, .170, .797, .131, .046, .3127, .3290, .005, 1000.5, 449.5);
        DdaOutput[] outputs = [new(0, 0, 0, 1920, 1080, true, display, 187.125), new(1, -1600, 0, 1600, 900)];
        var dda = win with { Capture = RecorderCapture.Ddagrab, Screens = screens, DdaOutputs = outputs };
        komut("dda-hdr", dda with { Profile = "high" }, null);
        komut("dda-hdr-donanim", dda with { VideoCodec = "h264_nvenc", Preset = "p4", Profile = "main" }, null);
        komut("dda-hdr-kayip", dda with { VideoCodec = "h264_qsv" }, null);
        komut("dda-hdr-gdi", dda with { Capture = RecorderCapture.Gdigrab }, null);
        komut("dda-hdr-esleme", dda with { HdrToSdr = true }, null);
        komut("dda-hdr-esleme-varsayilan", dda with { HdrToSdr = true, DdaOutputs = [outputs[0] with { SdrWhiteNits = null, Display = null }] }, null);
        komut("dda-hdr-esleme-yok", dda with { HdrToSdr = true, CanTonemap = false }, null);
        komut("dda-hdr-esleme-sinir", dda with { HdrToSdr = true, DdaOutputs = [outputs[0] with { SdrWhiteNits = 80, Display = display with { MaxNits = 1 } }] }, null);
        komut("dda-hdr-x265", dda with { VideoCodec = "libx265", Profile = "main", PixelFormat = "yuv422p" }, null);
        komut("dda-hdr-vp9", dda with { VideoCodec = "libvpx-vp9", Profile = "1", PixelFormat = "yuv444p" }, null);
        komut("dda-hdr-444", dda with { VideoCodec = "libx264", Profile = "high", PixelFormat = "yuv444p" }, null);
        komut("dda-hdr-422", dda with { VideoCodec = "libx264", Profile = "high", PixelFormat = "yuv422p" }, null);
        komut("dda-hdr-paketli-420", dda with { VideoCodec = "hevc_nvenc", PixelFormat = "yuv444p" }, null);
        komut("dda-hdr-svt-varsayilan-koordinat", dda with { VideoCodec = "libsvtav1",
            DdaOutputs = [outputs[0] with { Display = display with { RedX = 0, MinNits = -1, MaxFullFrameNits = 0 } }] }, null);
        komut("dda-hdr-gecersiz-parlaklik", dda with { DdaOutputs = [outputs[0] with { Display = display with { MaxNits = 0.5 } }] }, null);
        komut("dda-hdr-parlaklik-sinir", dda with { DdaOutputs = [outputs[0] with { Display = display with { MinNits = 1500, MaxFullFrameNits = 1500 } }] }, null);
        komut("dda-gif", dda with { Container = RecorderContainer.Gif }, null);
        komut("dda-tam-kare", dda with { Screens = [] }, null);
        komut("dda-cikti-yok", win with { Capture = RecorderCapture.Ddagrab }, null);
        komut("dda-macos", mac with { Capture = RecorderCapture.Ddagrab }, null);
        komut("dda-pencere-yok", dda with { Target = RecorderTargetKind.Window }, null);
        komut("dda-pencere-yarim", dda with { Target = RecorderTargetKind.Window, WindowRegion = new(-120, 30, 300, 333) }, null);
        komut("dda-pencere-sdr-iki-ekran", dda with { Target = RecorderTargetKind.Window, WindowRegion = new(-120, 30, 300, 333),
            DdaOutputs = [outputs[0] with { Hdr = false }, outputs[1]] }, null);
        komut("dda-pencere-sdr-tek-ekran", dda with { Target = RecorderTargetKind.Window, WindowRegion = new(1800, 30, 300, 332),
            DdaOutputs = [outputs[0] with { Hdr = false }] }, null);
        komut("dda-pencere-disarida", dda with { Target = RecorderTargetKind.Window, WindowRegion = new(2000, 1100, 300, 332) }, null);
        komut("dda-bolge", dda with { Target = RecorderTargetKind.Region, Region = region, ShowCursor = false }, null);
        komut("dda-bolge-iki-ekran", dda with { Target = RecorderTargetKind.Region, Region = new(-100, 30, 300, 332) }, null);
        komut("dda-bolge-kucuk", dda with { Target = RecorderTargetKind.Region, Region = new(10, 30, 1, 332) }, null);
        komut("dda-ikinci-ekran", dda with { ScreenIndex = 1, Target = RecorderTargetKind.Screen }, null);
        komut("maskeler", win with { Region = region, Target = RecorderTargetKind.Region, Scale = new(320, 240),
            PrivacyMasks = [new(81, 31, 3, 3), new(685, 485, 100, 100), new(0, 0, 100, 100), new(740, 490, 100, 100)] }, null);
        komut("maskeler-pencere", win with { Target = RecorderTargetKind.Window, PrivacyMasks = [new(0, 0, -1, 0)] }, null);
        komut("maskeler-konum-yok", win with { PrivacyMasks = [new(0, 0, 10, 10)] }, null);
        komut("maskeler-y-kapsam-disi", win with { Region = region, Target = RecorderTargetKind.Region,
            PrivacyMasks = [new(85, 1000, 5, 5)] }, null);
        foreach (var corner in Enum.GetValues<WebcamCorner>())
        foreach (var background in Enum.GetValues<WebcamBackground>())
        foreach (var shape in Enum.GetValues<WebcamShape>())
            komut($"kamera-{corner}-{background}-{shape}", win with { Webcam = new("Webcam 2", 240, corner, background) { Shape = shape, Mirror = shape == WebcamShape.Circle } }, null);
        komut("kamera-yerlesim", mac with { Region = region, Target = RecorderTargetKind.Region,
            Webcam = new("2", 64, Background: WebcamBackground.Green) { Placement = new(.12345, .98765, .5), Shape = WebcamShape.Circle } }, null);
        komut("kamera-yerlesim-duz", linux with { Webcam = new("/dev/video2", 1920) { Placement = new(0, 1, .05) } }, null);
        komut("kamera-yerlesim-gecersiz", linux with { Webcam = new("", 63) { Placement = new(-.01, 1.1, .51) } }, null);
        komut("kamera-ayni-aygit", win with { Target = RecorderTargetKind.Device, Device = "Camera", Webcam = new("camera", 240) }, null);
        komut("kamera-kolon", mac with { Webcam = new("camera:4", 241) }, null);
        komut("aygit-adi-bos", win with { Target = RecorderTargetKind.Device }, null);
        komut("aygit-modu-yanlis-hedef", win with { DeviceMode = new(640, 480, 25) }, null);
    }
}
