using System.Globalization;
using VidShrink.Core;

namespace VidShrink.CevapAnahtari;

internal static partial class Program
{
    private static void KaydediciPlanlar(RecorderRequest win, Action<string, string, object, object> yaz)
    {
        var r = win with { Target = RecorderTargetKind.Region, Region = new(20, 30, 640, 480), ShowCursor = false,
            RateControl = RecorderRateControl.Bitrate, BitrateKbps = 800, MaxBitrateKbps = 1000, BufferKbits = 2000,
            Profile = "high", Tune = "film", Audio = new(["-f", "dshow", "-i", "audio=Mic"], null, ["1:a"], 1) };
        string[][] encoders = [[], ["h264_qsv", "H264_NVENC", "h264_amf"], ["H264_QSV", "h264_amf"], ["h264_amf"], ["av1_nvenc"]];
        var rates = new[] { double.NaN, double.NegativeInfinity, -1, 0, 1, 23.49, 23.5, 24, 29.49, 29.5, 30,
            59.49, 59.5, 60, 75, 119.49, 119.5, 120, 240, double.PositiveInfinity };
        foreach (var hz in rates)
        foreach (var cap in new[] { -1, 0, 23, 30, 60, 120 })
        {
            var working = encoders[(Array.IndexOf(rates, hz) + cap + 1201) % encoders.Length];
            var width = cap == 23 ? 3 : 1921;
            var height = cap == 60 ? 3 : 1081;
            const int cpuCores = 8;
            var machine = new RecorderMachine(width, height, hz, cpuCores, working, cap);
            var choices = RecorderAutoPlan.Candidates(machine);
            var hzText = hz.ToString("R", CultureInfo.InvariantCulture);
            yaz("oto", $"hz-{hzText}-tavan-{cap}", new { machine.CaptureWidth, machine.CaptureHeight,
                refreshHz = hzText, cpuCores, machine.WorkingEncoders, machine.MaxCaptureFps, request = KayitIstegi(r) },
                new { choices, applied = choices.Select(c => KayitIstegi(RecorderAutoPlan.Apply(r, c))) });
        }

        foreach (var (mb, seconds, tracks) in new (double?, int?, int)[] { (null, 4, 1), (1, null, 0), (0, 1, 0), (1, 0, 0),
            (1, 10, -1), (.024999, 1, 0), (.025, 1, 0), (.045, 1, 1), (10.0055, 60, 2), (24, 100, 0) })
        {
            var budget = RecorderBudget.From(mb, seconds, tracks);
            yaz("butce", $"{mb}-{seconds}-{tracks}", new { mb, seconds, tracks, request = KayitIstegi(r) },
                new { budget, applied = KayitIstegi(RecorderAutoPlan.ApplyBudget(r, budget)) });
        }

        var splitTime = TimeSpan.FromSeconds(5);
        foreach (var (duration, size, split) in new (TimeSpan?, double?, RecorderSplit?)[] {
            (TimeSpan.FromSeconds(12), 8, new(splitTime, 3)), (TimeSpan.FromSeconds(12), null, new(splitTime)),
            (null, 8, new(null, 3)), (null, null, new(splitTime, 3)), (null, null, null),
            (TimeSpan.FromSeconds(12), 8, null), (null, null, new()) })
        foreach (var (before, written, exit) in new (long, double, long)[] {
            (0, 0, 50_000_000), (70_000_000, 5, 117_499_999), (70_000_000, 5, 117_500_000),
            (70_000_001, 5.000001, 117_500_001), (119_990_000, 7.999999, 120_000_000),
            (119_990_001, 7.9999999, 120_000_000), (130_000_000, 8.001, 140_000_000) })
        {
            var input = r with { MaxDuration = duration, MaxMegabytes = size, Split = split };
            var seg = RecorderArguments.ForSegment(input, TimeSpan.FromTicks(before), written);
            yaz("bolme", $"{duration?.Ticks}-{size}-{split is not null}-{split?.Duration?.Ticks}-{split?.Megabytes}-{before}-{written}-{exit}",
                new { request = KayitIstegi(input), before, written, exit }, new
                {
                    segment = seg is null ? null : KayitIstegi(seg),
                    continues = RecorderArguments.NaturalExitContinues(input, TimeSpan.FromTicks(before), written, TimeSpan.FromTicks(exit))
                });
        }
    }
}
