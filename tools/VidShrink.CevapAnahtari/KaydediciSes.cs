using VidShrink.Core;

namespace VidShrink.CevapAnahtari;

internal static partial class Program
{
    private static void KaydediciSes(RecorderRequest win, RecorderRequest mac, RecorderRequest linux,
        Action<string, RecorderRequest, string?> komut, Action<string, string, object, object> yaz)
    {
        var dshow = new AudioCaptureDevice(@"Mikrofon: Ö\7", CaptureBackend.DirectShow, AudioSourceRole.Microphone, "yok", "@device_cm_test");
        var stereo = new AudioCaptureDevice("Stereo Mix", CaptureBackend.DirectShow, AudioSourceRole.SystemAudio);
        var avMic = new AudioCaptureDevice("Mikrofon", CaptureBackend.AvFoundation, AudioSourceRole.Microphone, "3");
        var avSys = new AudioCaptureDevice("BlackHole", CaptureBackend.AvFoundation, AudioSourceRole.SystemAudio, "6");
        var pulseMic = new AudioCaptureDevice("Pulse mic", CaptureBackend.PulseAudio, AudioSourceRole.Microphone);
        var pulseSys = new AudioCaptureDevice("Monitor", CaptureBackend.PulseAudio, AudioSourceRole.SystemAudio, "alsa_output.monitor");
        var loop = LoopbackAudio.Device;
        var app = AppAudio.For("örnek");
        var filters = new AudioFilterOptions(2.675, true, true, true, true);
        AudioCaptureDevice[] listed = [dshow with { Role = AudioSourceRole.SystemAudio }, dshow, stereo, avMic, avSys, pulseMic, pulseSys, loop, app];

        AudioCapturePlan Ses(string ad, AudioCaptureSelection selection, int first, AudioTrackLayout layout,
            AudioFilterOptions options, AudioCaptureDevice[]? devices = null)
        {
            devices ??= listed;
            var ok = AudioCaptureArguments.TryBuild(selection, devices, first, layout, options, out var plan, out var reason);
            yaz("ses", ad, new { selection, listed = devices, first, layout, options }, new {
                ok, plan, reason = reason?.Replace("\r\n", "\n"),
                chain = AudioCaptureArguments.FilterChain(options),
                ptt = AudioCaptureArguments.UsesPushToTalk(plan),
                loopback = LoopbackAudio.Uses(plan.Inputs)
            });
            return plan;
        }

        foreach (var (host, mic, system) in new[] { (win, dshow, stereo), (win, dshow, loop), (win, dshow, app), (mac, avMic, avSys), (linux, pulseMic, pulseSys) })
        foreach (var layout in Enum.GetValues<AudioTrackLayout>())
        foreach (var options in new[] { AudioFilterOptions.None, filters, new AudioFilterOptions(PushToTalk: true), filters with { PushToTalk = true } })
        {
            var baseName = $"{host.Platform}-{system.Name}-{layout}-{options.IsSet}-{options.PushToTalk}";
            foreach (var selection in new AudioCaptureSelection[] { new(), new(mic), new(null, system), new(mic, system) })
            {
                Ses($"{baseName}-{selection.Microphone is not null}-{selection.SystemAudio is not null}", selection, 1, layout, options);
            }
            var pair = new AudioCaptureSelection(mic, system);
            var video = AudioCaptureArguments.Build(pair, listed, 1, layout, options);
            komut(baseName + "-video", host with { Audio = video, Container = RecorderContainer.Mkv, AudioCodec = "libopus" }, null);
            var only = Ses(baseName + "-yalnız-ses", pair, 0, layout, options);
            komut(baseName + "-yalnız-ses", host with { Audio = only, Target = RecorderTargetKind.AudioOnly, Container = RecorderContainer.Mkv }, null);
        }

        Ses("aygit-bulunamadi", new(dshow with { Name = "Bilinmeyen" }), 1, AudioTrackLayout.MixedSingleTrack, new());
        Ses("rol-yanlis", new(stereo), 1, AudioTrackLayout.MixedSingleTrack, new());
        Ses("bos-referans", new(pulseMic), 1, AudioTrackLayout.MixedSingleTrack, new(), [pulseMic with { Address = "  " }]);
        Ses("avfoundation-ad-yedek", new(avMic), 1, AudioTrackLayout.MixedSingleTrack, new(), [avMic with { Address = null }]);
        Ses("gercek-listelenen-referans", new(avMic with { Name = "MİKROFON", Address = "999" }), 1, AudioTrackLayout.MixedSingleTrack,
            new(), [avMic with { Name = "mİkrofon" }]);
        Ses("negatif-girdi", new(), -1, AudioTrackLayout.MixedSingleTrack, new());
        Ses("girdi-tasma", new(dshow, stereo), int.MaxValue, AudioTrackLayout.MixedSingleTrack, new());
        foreach (var gain in new[] { -60.001, -60, -0.00001, -0.005, 0, 0.005, 29.999, 30, 30.001 })
            Ses($"kazanç-{gain}", new(dshow), 1, AudioTrackLayout.MixedSingleTrack, new(gain));
        var loopPlan = AudioCaptureArguments.Build(new(dshow, loop), listed, 1, AudioTrackLayout.SeparateTracks, filters with { PushToTalk = true });
        komut("ses-kamera-birlikte", win with { Audio = loopPlan, Webcam = new("Camera", 240) }, null);
        komut("ses-loopback-macos", mac with { Audio = loopPlan }, null);
        komut("ses-aac-mov", win with { Audio = loopPlan, Container = RecorderContainer.Mov }, null);
        komut("ses-opus-mov", win with { Audio = loopPlan, Container = RecorderContainer.Mov, AudioCodec = "libopus" }, null);
        komut("yalniz-ses-gecersiz", mac with { Target = RecorderTargetKind.AudioOnly, Container = RecorderContainer.Gif,
            Webcam = new("Camera", 240), PreviewPath = "önizleme.jpg", Capture = RecorderCapture.Ddagrab, DeviceMode = new(320, 240, 30) }, null);
        komut("yalniz-ses-loopback-linux", linux with { Target = RecorderTargetKind.AudioOnly, Audio = loopPlan }, null);
        komut("yalniz-ses-opus-mov", win with { Target = RecorderTargetKind.AudioOnly, Audio = loopPlan, Container = RecorderContainer.Mov, AudioCodec = "libopus" }, null);
        yaz("ses-sabitleri", "bas-konuş", new { }, new {
            open = AudioCaptureArguments.PushToTalkCommand(true), closed = AudioCaptureArguments.PushToTalkCommand(false),
            firstAudio = RecorderArguments.AudioFirstInputIndexFor(RecorderTargetKind.AudioOnly), firstVideo = RecorderArguments.AudioFirstInputIndexFor(RecorderTargetKind.Screen)
        });
    }
}
