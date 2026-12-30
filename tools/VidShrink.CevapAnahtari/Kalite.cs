using System.Globalization;
using System.Reflection;
using VidShrink.Core;
using VidShrink.Ffmpeg;

namespace VidShrink.CevapAnahtari;

internal static partial class Program
{
    private sealed class KaliteIlerleme : IProgress<QualitySearchRound>
    {
        public List<QualitySearchRound> Rows { get; } = new();
        public void Report(QualitySearchRound value) => Rows.Add(value);
    }

    private static int Kalite(string path)
    {
        using var writer = Yazar(path);
        var count = 0;
        void Row(object row) { Satir(writer, row); count++; }

        foreach (var (probes, scaled) in new (SearchProbe[], double)[] {
            ([new(8, 60)], 10), ([new(8, 60), new(12, 80)], 14),
            ([new(9.999, 62), new(10, 78)], 12), ([new(12, 60), new(8, 80)], 10),
            ([new(10, 70)], 12), ([new(10, 0)], 12), ([new(10, 60)], 0),
            ([new(9, 60), new(9, 61), new(12, 80), new(13, 0)], 15),
        })
        {
            var expected = BracketSearch.Next(probes, q => q < 69 ? -1 : q > 71 ? 1 : 0, _ => scaled);
            Row(new { kind = "bracket", probes, scaled, expected });
        }

        foreach (var (values, start, predicted, step, limit, tolerance, ceiling) in new (double?[], double, double, double, int, double, double)[] {
            ([63, 70], 4.5, 75, 6, 4, 1, 500),
            ([70], 4.5, 70, 6, 4, 1, 500),
            ([10, 20, 30, 40], 4, 80, 6, 4, 1, 500),
            ([63, 79, 71], 8, 68, 12, 4, 1, 500),
            ([null], 4.5, 75, 10, 4, 1, 500),
            ([0], 4.5, 75, 10, 4, 1, 500),
            ([91, 75, 89, 78], 8, 75, 6, 4, 0.01, 500),
            ([32, 42], 8, 75, 99, 4, 1, 10),
            ([63, 64], 4.5, 75, 1, 2, 0.1, 500),
        })
        {
            var progress = new KaliteIlerleme();
            var i = 0;
            var requested = 70.0;
            var floor = 0.1;
            var searched = MeasuredQualitySearch.RunAsync(requested, start, floor, ceiling,
                (_, _) => Task.FromResult(i < values.Length ? values[i++] : null), _ => predicted, _ => step,
                progress, CancellationToken.None, limit, tolerance).GetAwaiter().GetResult();
            var expected = new { searched.TargetMb, searched.MeasuredQuality, searched.RequestedQuality, searched.SearchRounds, searched.Converged };
            Row(new { kind = "search", values, start, requested, floor, ceiling, predicted, step, limit, tolerance,
                expected, deviation = searched.Deviation, progress = progress.Rows });
        }

        foreach (var mask in Enumerable.Range(0, 16))
        {
            var enabled = (mask & 1) != 0;
            var drives = (mask & 2) != 0;
            var meter = (mask & 4) != 0;
            var overridden = (mask & 8) != 0;
            Row(new { kind = "should", enabled, drives, meter, overridden, expected = MeasuredQualitySearch.ShouldRun(enabled, drives, meter, overridden) });
        }

        const double mib = 1024.0 * 1024.0 / Megabayt.Bayt;
        SizeSample[] ramp = [new(1174, 1.497 * mib, true), new(1102, 1.707 * mib, true), new(908, 1.522 * mib, true)];
        double Mb(int k, double yield) => k * 10 / Megabayt.Kbit / 0.995 * yield;
        foreach (var (codec, k, samples, ceiling, duration) in new (string, int, SizeSample[], double, double)[] {
            ("libx264", 908, ramp, 1.4648 * mib, 10), ("libx265", 908, ramp, 1.4648 * mib, 10),
            ("libsvtav1", 908, ramp, 1.4648 * mib, 10),
            ("libx264", 990, [new(1000, Mb(1000, 0.98), true), new(990, Mb(990, 0.99), true)], 1, 10),
            ("libsvtav1", 500, [..ramp, new(500, Mb(500, 1.9), false)], 1.4648 * mib, 10),
            ("libsvtav1", 908, ramp.Take(1).ToArray(), 1.4648 * mib, 10),
            ("libsvtav1", 908, ramp, 0.002, 10),
            ("libx264", 908, ramp, 0, 10), ("libx264", 908, ramp, 1.5, 0),
        })
        {
            var plan = new EncodePlan { Codec = codec, Mode = "2pass", VideoBitrateK = k, Width = 1920, Height = 1080, Fps = 24,
                AudioCodec = null, AudioBitrateK = 0, Preset = codec == "libsvtav1" ? "6" : "slow" };
            var guarded = CeilingGuard.Plan(plan, samples, ceiling, duration);
            var expected = guarded is null ? null : new { guarded.VideoBitrateK, guarded.Crf, guarded.BitrateBias, guarded.PeakEqualsRate };
            Row(new { kind = "ceiling", codec, k, samples, ceiling, duration, expected });
        }

        const int w = 1920, h = 1080;
        const double fps = 60;
        var bitrateFloor = CodecModel.UsableBitrateK("h264_nvenc", w, h, fps);
        var hw = new EncoderProbeResult("h264_nvenc", true, 200);
        foreach (var (probe, rate) in new (EncoderProbeResult, int)[] {
            (new("libx264", true, 500), bitrateFloor), (new("h264_nvenc", false, 100), bitrateFloor),
            (EncoderProbeResult.Missing("h264_nvenc"), bitrateFloor), (EncoderProbeResult.Unmeasured("h264_qsv", 15000), bitrateFloor),
            (hw, bitrateFloor), (hw, bitrateFloor - 1), (hw, 0), (hw with { ElapsedMs = 1500 }, bitrateFloor),
            (hw with { ElapsedMs = 1501 }, bitrateFloor), (new("av1_nvenc", true, 250), 10000),
        })
        {
            var verdict = HardwareVerdict.Decide(probe, rate, w, h, fps);
            var expected = new { verdict.EnableFastMode, verdict.Reason, verdict.Codec, verdict.ElapsedMs, verdict.RequestedBitrateK, verdict.UsableBitrateK, verdict.Measured };
            foreach (bool? prior in new bool?[] { null, true, false })
            {
                var settings = new UpdateSettings { FastGpu = prior };
                var applied = verdict.ApplyTo(settings);
                Row(new { kind = "hardware", probe, rate, w, h, fps, expected, headroom = verdict.HeadroomRatio,
                    prior, applied, selected = settings.FastGpu });
            }
        }

        var software = new EncoderCost("libx264", true, 1000, 7000, 6000);
        var single = new EncoderCost("h264_nvenc", true, 80, 500, 6000);
        var free = new EncoderCost("h264_nvenc", true, 90, 440, 6000);
        foreach (var (sw, s, f, cores, elapsed, budget, present, factor) in
            new (EncoderCost?, EncoderCost?, EncoderCost?, int, long, long, bool, double)[] {
                (null, null, null, 0, 100, 20000, false, 0),
                (null, null, null, 8, 20001, 20000, true, 0),
                (software, null, null, 8, 2000, 20000, false, 1),
                (software with { WallMs = 5999 }, null, null, 32, 400, 20000, false, 1),
                (software with { WallMs = 6000 }, null, null, 64, 400, 20000, false, 1),
                (software, EncoderCost.Missing("h264_nvenc"), null, 8, 20000, 20000, true, 1.5),
                (software, single, free, 16, 2500, 20000, true, 2),
                (software, single, free with { WallMs = 399 }, 16, 3000, 20000, true, 0),
                (null, single, free with { WallMs = 400 }, 16, 23000, 20000, true, 0),
                (null, single, null, 16, 15000, 20000, true, 1),
                (software with { VideoMs = 0 }, null, null, 4, 200, 0, false, 1),
            })
        {
            var verdict = PerformanceCheck.Evaluate(sw, s, f, cores, elapsed, budget, present, factor);
            var expected = new { verdict.Impact, verdict.HardwareCodec, verdict.SoftwareCodec, verdict.HardwarePipelineRealtimeFactor,
                verdict.SoftwareRealtimeCores, verdict.LogicalCores, verdict.ElapsedMs, verdict.CpuAccountingFactor, verdict.Findings };
            Row(new { kind = "performance", sw, single = s, free = f, cores, elapsed, budget, present, factor,
                expected, verdict.CpuAccountingTrustworthy, verdict.SoftwareMeasured, verdict.HardwareMeasured, verdict.BudgetExhausted });
        }

        var subtract = typeof(PerformanceProbe).GetMethod("Subtract", BindingFlags.NonPublic | BindingFlags.Static)!;
        foreach (var (measured, baseline) in new[] { (software, single), (free, single), (single, free) })
            Row(new { kind = "subtract", measured, baseline, expected = (EncoderCost)subtract.Invoke(null, [measured, baseline])! });

        foreach (var metric in Enum.GetValues<OutputQualityMetric>())
        {
            foreach (var sub in new[] { 0, 1, 2, 25 })
                Row(new { kind = "output_args", metric, sub, expected = OutputQualityCheck.Arguments("test.mp4", "ref.mp4", "zscale=w=320:h=180", "format=yuv420p", metric, sub) });
            foreach (var score in new[] { 0.89, 0.90, 0.95, 0.98, 1, 31, 32, 37, 42, 69, 70, 85, 93, 100 })
                Row(new { kind = "band", metric, score, expected = OutputQualityCheck.BandOf(metric, score) });
            foreach (var stderr in new[] { "VMAF score: 95.579", "SSIM Y:0.992 U:0.995 V:0.997 All:0.994", "PSNR y:44 u:42 v:47 average:44.77 min:39", "[pt] PSNR y:inf average:inf", "empty" })
            {
                var score = OutputQualityCheck.ParseScore(metric, stderr);
                Row(new { kind = "parse", metric, stderr, expected = score?.ToString(CultureInfo.InvariantCulture) });
            }
        }
        foreach (var filters in new string[][] { [], ["libvmaf"], ["zscale"], ["zscale", "vmaf"], ["zscale", "psnr"],
            ["zscale", "psnr", "ssim"], ["libvmaf", "zscale", "ssim", "psnr"] })
            Row(new { kind = "pick", filters, expected = OutputQualityCheck.Pick(filters.Contains) });

        foreach (var (duration, frames) in new[] { (10.0, 60.0), (10.01, 60.0), (180.0, 60.0), (25.0, 0.0), (-1.0, 25.0) })
            Row(new { kind = "subsample", duration, fps = frames, expected = OutputQualityCheck.Subsample(duration, frames) });

        foreach (var line in new[] { "out_time_us=1500000", "out_time_ms=20000000 ", "out_time_us=0", "out_time_us=-1",
            "out_time_us=99q", "out_time=00:00:01.50", "out_time_ms=99999999999999999999" })
            Row(new { kind = "progress", line, duration = 10, expected = OutputQualityCheck.ProgressFraction(line, 10) });

        var colorFilter = typeof(QualityMeter).GetMethod("ColorFilter", BindingFlags.NonPublic | BindingFlags.Static)!;
        var incompatible = typeof(QualityMeter).GetMethod("ColorIncompatibility", BindingFlags.NonPublic | BindingFlags.Static)!;
        var sdr = Kaynak(1920, 1080, 60, 1) with { ColorPrimaries = "bt709", ColorTransfer = "bt709", ColorSpace = "bt709", ColorRange = "tv" };
        var untagged = Kaynak(1920, 1080, 60, 1);
        var hdr = sdr with { IsHdr = true, ColorTransfer = "smpte2084", ColorPrimaries = "bt2020", ColorSpace = "bt2020nc", ColorRange = "pc" };
        foreach (var (reference, test) in new[] { (sdr, sdr), (sdr, untagged), (hdr, sdr), (hdr, hdr),
            (hdr, hdr with { ColorTransfer = "arib-std-b67" }), (untagged, sdr with { ColorSpace = "smpte170m", ColorRange = "full" }),
            (sdr with { ColorSpace = "smpte170m" }, untagged), (hdr with { ColorRange = null }, hdr with { ColorRange = "mpeg" }) })
            Row(new { kind = "color", reference, test, expected = colorFilter.Invoke(null, [test, reference, 320, 180]),
                why = incompatible.Invoke(null, [reference, test]) });

        foreach (var (a, b, filter) in new[] { ("scale=320:180", "format=yuv420p", "ssim"), ("format=yuv420p", "format=yuv420p", "libvmaf"), ("", "null", "null") })
        {
            string? expected;
            try { expected = MeasureFilterGraph.Build(a, b, filter); } catch (ArgumentException) { expected = null; }
            Row(new { kind = "graph", a, b, filter, expected });
        }

        var varied = Enumerable.Repeat(90.0, 60).Concat(Enumerable.Repeat(50.0, 20)).Concat(Enumerable.Repeat(80.0, 32)).ToArray();
        foreach (var (scores, frameRate, offset, cuts) in new (double[], double, double, double[])[] {
            ([90], 25, 0, []), ([0, 0.5, 4, 10], 25, 0, []),
            ([96, 96, 96, 0], 24, 1.25, []), ([2, 3, 4, 8, 20], 0, 3.75, []),
            (varied, 25, 0, []), (varied, 25, 0, [2.4, 3.2]), (varied, 25, 10, [10.20, 12.4, 13.2, 14.2]),
            (varied, 25, 10, [12.4, 14.42]), (varied, 25, 10, [0, 1, 2, 4]),
            ([.. Enumerable.Repeat(99.0, 105), .. Enumerable.Repeat(10.0, 5)], 25, 0, [2, 4.2]),
        })
        {
            var map = new SceneMap { Threshold = 0.105, Duration = offset + scores.Length / (frameRate > 0 ? frameRate : 25),
                Scenes = cuts.Select((end, i) => new Scene { Index = i, Start = i == 0 ? 0 : cuts[i - 1], End = end, Bits = 0, Complexity = 0 }).ToList() };
            var expected = QualityMeter.AggregateVmaf(scores, frameRate, offset, map);
            Row(new { kind = "pool", scores, fps = frameRate, offset, cuts, expected });
        }

        foreach (var json in new[] { """{"frames":[{"metrics":{"vmaf":91}},{"metrics":{"vmaf_neg":80}},{"metrics":{"foo":0}}]}""",
            """{"frames":[]}""", """{"frames":[{"metrics":{"vmaf":"bad"}}]}""", "not json", "{}" })
        {
            var scratch = System.Environment.GetEnvironmentVariable("VIDSHRINK_KALITE_SCRATCH")
                ?? Path.GetTempPath();
            var log = Path.Combine(scratch, "vidshrink_vmaf_" + Guid.NewGuid().ToString("N") + ".json");
            IReadOnlyList<double>? expected;
            try
            {
                File.WriteAllText(log, json);
                try { expected = QualityMeter.ReadVmafScoresAsync(log).GetAwaiter().GetResult(); }
                catch (QualityMeasurementFailedException) { expected = null; }
            }
            finally { File.Delete(log); }
            Row(new { kind = "vmaf_json", json, expected });
        }
        return count;
    }
}
