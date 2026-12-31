using System.Reflection;
using VidShrink.Core;
using VidShrink.Core.Editing;
using VidShrink.Core.Share;
using VidShrink.Ffmpeg;

namespace VidShrink.CevapAnahtari;

internal static partial class Program
{
    private static int RenkSatirlari(string yol)
    {
        using var y = Yazar(yol);
        var count = 0;
        void Yaz(string tur, object girdi, object? sonuc)
        {
            Satir(y, new { tur, girdi, sonuc });
            count++;
        }

        var first = new SizeSample(100, 1, true);
        foreach (var later in new[]
        {
            new SizeSample(80, 0.95, true), new SizeSample(80, 1.01, true),
            new SizeSample(81, 1, true), new SizeSample(79, 0.949, true),
            new SizeSample(60, 1.011, true), new SizeSample(80, 1, false)
        })
        {
            SizeSample[] earlier = [first, new(95, 1, true)];
            Yaz("taban", new { earlier, later }, Saturation.FloorReference(earlier, later));
        }
        foreach (double? value in new double?[] { null, 0.03, 0.499, 0.5, 0.78 })
            Yaz("verim", new { value }, Saturation.YieldIsDead(value));
        foreach (var (current, high, budget) in new (int, int?, int)[]
        {
            (25, 100, 200), (30, null, 40), (30, 20, 100), (30, null, 20),
        })
            Yaz("bit", new { current, high, budget }, Saturation.UnderBandBitrateK(current, high, budget));
        foreach (var (width, height, minHeight, audio, audioCodec) in new (int, int, int?, int, string?)[]
        {
            (1920, 818, 240, 64, "aac"), (704, 300, 280, 64, "aac"), (656, 280, 280, 64, "aac"),
            (1920, 818, null, 25, "aac"), (1920, 818, null, 24, "aac"), (1920, 818, null, 128, "copy"),
        })
        {
            var plan = new EncodePlan { Codec = "libsvtav1", Width = width, Height = height,
                Fps = 24, VideoBitrateK = 98, LayoutStepMinHeight = minHeight, AudioBitrateK = audio, AudioCodec = audioCodec };
            var result = Saturation.StepLayoutDown(plan, new(98, 1, true), new(29, 1, true), 0.45);
            Yaz("yerlesim", new { width, height, minHeight, audio, audioCodec }, result is null ? null :
                new { result.Width, result.Height, result.VideoBitrateK, result.AudioBitrateK });
        }

        const string input = "source file.mp4";
        const string output = "sample file.mkv";
        var info = Kaynak(1920, 1080, 30, 120) with { FilePath = input };
        var build = typeof(QualitySearchSampler).GetMethod("EncodeArgs", BindingFlags.Static | BindingFlags.NonPublic)!;
        foreach (var (start, length, width, height, fps, crf, threads) in new (double, double, int, int, double, int?, int?)[]
        {
            (0, 2, 1920, 1080, 30, null, null), (10.125, 2.5, 1280, 720, 24, null, 2), (1, 1.25, 1920, 1080, 30, 23, 1)
        })
        {
            var plan = new EncodePlan { Codec = "libx264", Preset = "medium", Width = width, Height = height,
                Fps = fps, Crf = crf, VideoBitrateK = 750, HdrColorArgs = ["-colorspace", "bt709"] };
            var args = build.Invoke(null, [info, plan, new SampleWindow(start, length, 1), output, threads]);
            Yaz("ornek-komut", new { input, output, start, length, width, height, fps, crf, threads }, args);
        }

        foreach (var (start, length, chain) in new[]
        {
            (0.0, 2.0, ""), (1.25, 2.5, "eq=contrast=1.2"), (-1.0, 0.0, ""),
        })
            Yaz("renk-komut", new { input, start, length, chain }, ClipMatch.ProbeArguments(input, start, length, chain));
        foreach (var log in new[]
        {
            "showinfo mean:[100 50 200] stdev:[10.0 5.0 20.0]\nshowinfo mean:[110 70 180] stdev:[10.0 5.0 20.0]\n",
            "mean:[0 0 0] stdev:[0.0 0.0 0.0]\n", "mean:[1 2] stdev:[3 4] \n",
        })
        {
            var stats = ClipMatch.Parse(log);
            Yaz("renk-istatistik", new { log }, stats is null ? null : new
            {
                mean = new[] { stats.MeanR, stats.MeanG, stats.MeanB },
                std = new[] { stats.StdR, stats.StdG, stats.StdB }, stats.Frames
            });
        }
        foreach (var (gain, lift) in new[] { (1.0, 0.0), (1.5, -0.2), (0.6, 0.3), (2.5, -0.9), (0.3, 0.8), (1.2, 0.1) })
        {
            var l = ClipMatch.Levels(gain, lift);
            Yaz("renk-seviye", new { gain, lift }, new[] { l.InMin, l.InMax, l.OutMin, l.OutMax });
        }
        var reference = new ColorStats(120, 100, 80, 40, 30, 20, 8);
        foreach (var source in new[] { new ColorStats(60, 140, 90, 20, 60, 10, 8), new ColorStats(10, 10, 10, 0, 0, 0, 1) })
        {
            var e = ClipMatch.Match(ClipEffects.None with { Contrast = 1.2 }, reference, source);
            Yaz("renk-esleme", new { reference, source }, new
            {
                gain = new[] { e.MatchGainR, e.MatchGainG, e.MatchGainB },
                lift = new[] { e.MatchLiftR, e.MatchLiftG, e.MatchLiftB },
                chain = ClipFilters.Color(e)
            });
        }

        var custom = """
            { // override
              "VERSION": 2, "Default": "MISSING", "TARGETS": [
                {"ID":"small","DisplayName":"Küçük","MaxBytes":10,"retentionDays":[],"fixedRetentionHours":3,
                 "endpoints":{"Upload":"https://example.invalid/upload","remove":" "},},
                {"id":"large","displayName":"large","endpoints":{},"maxBytes":20,"retentionDays":[1,2],"defaultRetentionDays":2,"canDelete":true},
                {"id":"same","displayName":"same","endpoints":{},"retentionDays":[],"maxBytes":20,"playsInBrowser":true},
                {"id":"unlimited","displayName":"unlimited","endpoints":{},"retentionDays":[],"maxBytes":-1},
              ],
            }
            """.Replace("\r\n", "\n", StringComparison.Ordinal);
        foreach (var (json, bytes, exclude, find) in new (string?, long, string?, string)[]
        {
            (custom, 10, null, "SMALL"), (custom, 11, null, "large"), (custom, 20, "LARGE", "same"),
            (custom, 21, null, "unlimited"), (custom, long.MaxValue, "UNLIMITED", "none"),
            (null, ShareTargetTable.UguuMaxBytes, null, "UGUU.SE"),
            (null, ShareTargetTable.UguuMaxBytes + 1, null, "storage.to"),
            (null, ShareTargetTable.StorageToMaxBytes + 1, null, ""),
            ("null", 1, null, "storage.to"), ("{}", 1, null, "uguu.se"),
        })
        {
            var parsed = json is null ? null : ShareTargetTable.Parse(json);
            var table = parsed?.Targets is { Count: > 0 } ? parsed : ShareTargetTable.Fallback;
            var match = table.Find(find);
            Yaz("paylasim", new { json, bytes, exclude, find }, new
            {
                table.Version, defaultId = table.DefaultTarget?.Id,
                accepting = table.Accepting(bytes).Select(t => t.Id).ToArray(),
                smallest = table.SmallestAccepting(bytes, exclude)?.Id,
                found = match?.Id, name = match?.DisplayName, days = match?.RetentionDays,
                defaultDays = match?.DefaultRetentionDays, hours = match?.FixedRetentionHours,
                fixedRetention = match?.HasFixedRetention, delete = match?.CanDelete, browser = match?.PlaysInBrowser,
                upload = match?.Endpoint("Upload"), lower = match?.Endpoint("upload"), remove = match?.Endpoint("remove")
            });
        }

        return count;
    }
}
