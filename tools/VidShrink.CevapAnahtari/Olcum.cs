using System.Globalization;
using VidShrink.Core;
using VidShrink.Ffmpeg;

namespace VidShrink.CevapAnahtari;

internal static partial class Program
{
    private static async Task<int> OlcAsync(string dosya, double hedefMb)
    {
        static string S(double x) => x.ToString("0.######", CultureInfo.InvariantCulture);
        static void Yaz(string ad, ComplexityProfile p) => Console.WriteLine(
            $"{ad} bppf={S(p.ReferenceBppf)} ayrinti={S(p.DetailExponent)} hareket={S(p.MotionExponent)} sn={S(p.SampledSeconds)} kare={p.SampledFrames} seviye={S(p.LevelFactor)} yarilama={S(p.HalvingStep)} sapma={S(p.WindowBias)} parlaklik={S(p.MeanLuma ?? -1)} kalibre={p.Calibrated}");

        var info = await FfprobeClient.ProbeAsync(dosya);
        var secenek = new PlanOptions { TargetMb = hedefMb };
        var yetenek = EncoderCapabilities.Instance;
        var sahne = await EncodeRunner.TryBuildSceneMapAsync(info);
        foreach (var s in sahne.Map?.Scenes ?? [])
            Console.WriteLine($"sahne {S(s.Start)} {S(s.End)} {S(s.Complexity)}");
        Console.WriteLine($"kirpma {(await CropProbe.RunAsync(info)).Rect?.ToString() ?? "yok"}");
        Yaz("yoklama", await ComplexityProbe.RunAsync(info, secenek.SpeedMode, default));
        var profil = (await ShrinkEngine.CalibrateAsync(info, sahne, secenek.SpeedMode, () => secenek, yetenek, null, default))!;
        Yaz("profil", profil);
        foreach (var (ad, p) in new[] { ("plan", profil), ("capasiz", profil with { QualityAnchor = null }) })
        {
            var plan = ShrinkEngine.Decide(info, secenek, p, yetenek).Plan;
            Console.WriteLine($"{ad} {plan.Codec} {plan.Width}x{plan.Height}@{S(plan.Fps)} {plan.ModeEnum} {plan.VideoBitrateK}k crf={plan.Crf}");
        }
        return 0;
    }
}
