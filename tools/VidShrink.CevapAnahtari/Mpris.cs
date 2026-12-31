using System.Globalization;
using VidShrink.Core;

namespace VidShrink.CevapAnahtari;

internal static partial class Program
{
    private static int MprisSatirlari(string yol)
    {
        using var writer = Yazar(yol);
        var count = 0;
        void Yaz(string tur, object girdi, object? sonuc)
        {
            Satir(writer, new { tur, girdi, sonuc });
            count++;
        }

        const string media = "https://ornek.test/a%20b.mp4?q=3";
        var loaded = new ControlStatus("idle", null, media, false, 10.0, false) { DurationSeconds = 60 };
        var playing = loaded with { Playing = true };
        var missing = loaded with { PlayerPath = null, Playing = true };
        var unknownLength = loaded with { DurationSeconds = null };
        var os = OperatingSystem.IsWindows() ? "windows" : "unix";
        var cwd = OperatingSystem.IsWindows() ? @"C:\mpris-fixture\folder" : "/mpris-fixture/folder";

        Yaz("constants", new { }, new
        {
            Mpris.ObjectPath, Mpris.RootInterface, Mpris.PlayerInterface, Mpris.PropertiesInterface,
            Mpris.IntrospectableInterface, Mpris.NoTrack, Mpris.TrackPrefix, Mpris.DesktopEntry,
            Mpris.Identity, Mpris.SwitchVariable, Mpris.UriSchemes, Mpris.MimeTypes
        });
        foreach (var linux in new[] { false, true })
            foreach (var variable in new[] { null, "", "0", " 0 ", "false", "1", "00" })
                Yaz("enabled", new { linux, variable }, Mpris.Enabled(linux, variable));
        foreach (int? instance in new int?[] { null, 42, 0 })
            Yaz("bus", new { instance }, Mpris.BusName(instance));

        foreach (var value in new[] { null, "1.5", "0", "-3", "NaN", "Infinity", "0.0000005", "0.0000015", "0.0000025", "1e20" })
        {
            var seconds = value is null ? (double?)null : double.Parse(value, CultureInfo.InvariantCulture);
            Yaz("micro", new { value }, Mpris.Microseconds(seconds));
        }
        foreach (var value in new[] { 0L, 2_250_000L, -500_000L, long.MaxValue, long.MinValue })
            Yaz("seconds", new { value }, Mpris.Seconds(value));

        foreach (var path in new[] { null, "", " ", media, "https://ornek.test/başka.mp4", @"C:\mpris-fixture\ü.mp4", "/mpris-fixture/ü.mp4" })
            Yaz("track", new { path }, Mpris.TrackId(path));

        foreach (var status in new[]
        {
            null, missing, loaded, playing, unknownLength, loaded with { PlayerPath = "" },
            loaded with { Title = "  Başlık  " }, loaded with { PlayerPath = "  rtmp://ornek.test/Canlı  ", Title = " " }
        })
            Yaz("metadata", new { status }, new { playback = Mpris.PlaybackStatus(status), metadata = Mpris.Metadata(status) });

        foreach (var path in new[] { null, " ", "  https://ornek.test/video.mp4  ", "srt://ornek.test:8090/v" })
            Yaz("url", new { path }, Mpris.Url(path));
        foreach (var relative in new[] { "a b.mp4", "../Türkçe #1%.webm", "relative/directory/" })
        {
            var absolute = Path.GetFullPath(relative, cwd);
            var url = Mpris.Url(absolute);
            Yaz("local", new { os, cwd, relative }, new { url, decoded = Mpris.PathFromUri(url) });
            var status = loaded with { PlayerPath = absolute, Title = "  " };
            Yaz("localMetadata", new { os, cwd, status }, Mpris.Metadata(status));
        }
        foreach (var uri in new[] { null, "", "no uri", "mailto:someone@ornek.test", "  rtsp://ornek.test/a  ", "udp://239.0.0.1:8080", "ftp://ornek.test/v" })
            Yaz("uri", new { uri }, Mpris.PathFromUri(uri));

        foreach (var member in new[] { "Play", "Pause", "PlayPause", "Stop", "Next", "Previous", "Seek", "SetPosition", "OpenUri", "Raise", "play" })
        {
            Yaz("method", new { member }, Mpris.IsPlayerMethod(member));
            Command(member, null);
            Command(member, loaded);
        }
        Command("PlayPause", playing);
        Command("Seek", playing, 2_250_000);
        Command("Seek", loaded, -30_000_000);
        Command("Seek", loaded, 99_000_000);
        Command("Seek", unknownLength, 99_000_000);
        var track = Mpris.TrackId(media);
        foreach (var n in new[] { -1L, 0, 42_000_000, 60_000_000, 60_000_001 })
            Command("SetPosition", loaded, n, track);
        Command("SetPosition", loaded, 1_000_000, Mpris.TrackId("other"));
        Command("OpenUri", null, argument: media);
        Command("OpenUri", loaded, argument: "mailto:someone@ornek.test");

        foreach (var (before, after, elapsed) in new (ControlStatus?, ControlStatus?, double)[]
        {
            (null, null, 1), (null, playing, 1), (loaded, loaded with { PositionSeconds = 30 }, 1),
            (playing, playing with { PositionSeconds = 11.0 }, 1),
            (playing, playing with { PositionSeconds = 12.5 }, 1),
            (playing, playing with { PositionSeconds = 12.501 }, 1),
            (loaded, playing, 1), (loaded, loaded with { Title = "new" }, 1),
            (playing, playing with { PlayerPath = "https://ornek.test/b.mp4", PositionSeconds = 1 }, 1),
            (loaded, missing, 1),
        })
            Yaz("change", new { before, after, elapsed },
                new { changed = Mpris.Changed(before, after), seeked = Mpris.Seeked(before, after, TimeSpan.FromSeconds(elapsed)) });

        return count;

        void Command(string member, ControlStatus? status, long micros = 0, string? argument = null)
        {
            var command = Mpris.Command(member, status, micros, argument);
            Yaz("command", new { member, status, micros, argument },
                command is null ? null : new { command.Name, command.Path, command.Seconds });
        }
    }
}
