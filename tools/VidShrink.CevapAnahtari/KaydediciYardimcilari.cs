using System.Reflection;
using System.Runtime.Loader;
using VidShrink.Core;

namespace VidShrink.CevapAnahtari;

internal static partial class Program
{
    private static Assembly KaydediciUygulamasi()
    {
        var uygulamaYolu = Path.GetFullPath(Environment.GetEnvironmentVariable("VIDSHRINK_ORACLE_APP")
            ?? throw new InvalidOperationException("VIDSHRINK_ORACLE_APP must point to VidShrinkPlayer.App.dll"));
        var resolver = new AssemblyDependencyResolver(uygulamaYolu);
        var context = AssemblyLoadContext.Default;
        context.Resolving += (_, name) => resolver.ResolveAssemblyToPath(name) is { } path ? context.LoadFromAssemblyPath(path) : null;
        return context.LoadFromAssemblyPath(uygulamaYolu);
    }

    private static int KaydediciYardimcilari(string yol)
    {
        var app = KaydediciUygulamasi();
        var hotkeys = app.GetType("VidShrink.App.Recorder.RecorderHotkeys", throwOnError: true)!;
        var tracker = app.GetType("VidShrink.App.Recorder.KeyTracker", throwOnError: true)!;
        const BindingFlags InternalStatic = BindingFlags.Static | BindingFlags.NonPublic;
        var read = hotkeys.GetMethod("Read", InternalStatic)!;
        var write = hotkeys.GetMethod("Write", InternalStatic)!;
        var defaults = hotkeys.GetField("All", InternalStatic)!.GetValue(null);
        var defaultText = (string)write.Invoke(null, [defaults])!;
        var count = 0;
        using var y = Yazar(yol);
        void Row(object row) { Satir(y, row); count++; }

        var devices = new AudioCaptureDevice[] {
            new("Mic", CaptureBackend.DirectShow, AudioSourceRole.Microphone),
            new(LoopbackAudio.LoopbackName, CaptureBackend.WasapiLoopback, AudioSourceRole.SystemAudio, LoopbackAudio.PipeToken),
            AppAudio.Placeholder, AppAudio.For("old"),
            new(AppAudio.NamePrefix + "mic", CaptureBackend.DirectShow, AudioSourceRole.Microphone)
        };
        AppAudioSession[] sessions = [
            new(1, "self", true), new(0, "zero", true), new(-2, "negative", true),
            new(3, "Zulu", false), new(4, "zULU", true), new(5, "alpha", true),
            new(6, "bad/name", true), new(7, "bad\\name", true), new(8, "bad\"name", true),
            new(9, "  ", true), new(10, "  beta  ", true), new(11, "Écho", true), new(12, "écho", false),
            new(13, "\U00010400", false), new(14, "\uE000", false)
        ];
        foreach (var (windows, major, build, remembered) in new (bool, int?, int, string?)[] {
            (false, 11, 0, null), (true, null, 0, null), (true, 10, 19040, null),
            (true, 10, 19041, AppAudio.NamePrefix + "Closed"), (true, 11, 0, AppAudio.NamePrefix + "alpha"),
            (true, 10, 22000, AppAudio.NamePrefix + "/"), (true, 10, 19045, AppAudio.PlaceholderName),
        })
        {
            var supported = AppAudio.Supported(windows, major is { } m ? new Version(m, 0, build) : null);
            Row(new { kind = "compose", windows, major, build, remembered, supported, devices, sessions, own = 1,
                expected = AppAudio.Compose(devices, supported, sessions, 1, remembered) });
        }

        Row(new { kind = "defaults", expected = defaultText });
        string[] settings = [defaultText, "", "0:F7,0:F8,0:F9,0:F10", "0:F6,0:F8,0:F9,0:F10,0:F11",
            "0:F7,0:F8,0:F9,0:F10,0:F11,0:None,0:None", "0:F7,0:F7,0:F9,0:F10,0:F11",
            "0:None,0:F8,0:F9,0:F10,0:F11", "4:A,0:F8,0:F9,0:F10,0:F11", "8:F7,0:F8,0:F9,0:F10,0:F11",
            "2:F7,0:F7,0:F9,0:F10,0:F11", " 0:F7,0:F8,0:F9,0:F10,0:F11", "000:F7 ,0:F8,0:F9,0:F10,0:F11"];
        var keyType = hotkeys.GetMethod("VirtualKeyOf", InternalStatic)!.GetParameters()[0].ParameterType;
        var tail = string.Join(',', defaultText.Split(',').Skip(1).Take(4));
        foreach (var input in settings.Concat(Enum.GetNames(keyType).SelectMany(name =>
                     new[] { $"2:{name},{tail}", $"2:{Convert.ToInt32(Enum.Parse(keyType, name))},{tail}" })))
        {
            var parsed = read.Invoke(null, [input]);
            Row(new { kind = "hotkey", input, expected = parsed is null ? null : write.Invoke(null, [parsed]) });
        }

        foreach (var input in new string[][] { [], ["-f", "dshow", "-i", "audio=Mic"], ["-f", "pulse", "-i", "default"], ["dshow", "-f", "dshow", "-f", "dshow"] })
            Row(new { kind = "arguments", input, expected = AudioLevel.Arguments(input) });

        foreach (var peak in new[] { -1, 0, 1, 103, 104, 164, 4096, 32767, 32768, 65535 })
        {
            var db = AudioLevel.Db(peak);
            Row(new { kind = "peak", peak, db = double.IsFinite(db) ? (double?)db : null, fraction = AudioLevel.Fraction(db) });
        }
        var hold = AudioLevelHold.Silent;
        foreach (var (db, elapsed) in new (double?, double)[] { (-10, 0.01), (-70, 0.45), (-35, 0.05), (-35, 0.1), (null, 0.2), (-20, -1), (5, 1) })
        {
            var previous = hold;
            hold = AudioLevel.Advance(hold, db ?? double.NaN, elapsed);
            Row(new { kind = "hold", previous, db, elapsed, expected = hold });
        }
        foreach (var (shown, target, elapsed) in new[] { (0.0, 1.0, 1.0/60), (0.8, 0.1, 0.1), (0.0, 1.0, -1.0), (0.01, 0.0, 10.0) })
            Row(new { kind = "smooth", shown, target, elapsed, expected = AudioLevel.Smooth(shown, target, elapsed) });

        var bytes = new byte[AudioLevel.WindowSamples * 4];
        bytes[0] = 0x00; bytes[1] = 0x80; bytes[AudioLevel.WindowSamples * 2 + 1] = 0x10;
        var window = new AudioLevelWindow();
        var levels = new List<double>();
        window.Add(bytes.AsSpan(0, 3), levels.Add);
        window.Add(bytes.AsSpan(3, 398), levels.Add);
        window.Add(bytes.AsSpan(401), levels.Add);
        Row(new { kind = "pcm", input = bytes.Select(b => (int)b), offsets = new[] { 3, 401 }, expected = levels });

        uint[] keys = [0x41, 0xa0, 0x42, 0xa2, 0x41, 0xa4, 0x5b, 0x25, 0x41, 0xa2, 0xa4, 0x5b, 0xa0, 0x70, 0x60, 0xba, 0xff];
        var up = new HashSet<int> { 8, 9, 10, 11, 12 };
        foreach (var shortcutsOnly in new[] { true, false })
        {
            var instance = Activator.CreateInstance(tracker, [shortcutsOnly])!;
            var feed = tracker.GetMethod("Feed", BindingFlags.NonPublic | BindingFlags.Instance)!;
            var input = keys.Select((key, i) => new { key, down = !up.Contains(i) }).ToArray();
            var expected = input.Select(item => (string?)feed.Invoke(instance, [item.key, item.down])).ToArray();
            Row(new { kind = "keys", shortcutsOnly, input, expected });
        }
        return count;
    }
}
