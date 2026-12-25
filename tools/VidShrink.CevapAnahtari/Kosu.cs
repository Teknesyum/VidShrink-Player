using System.Reflection;
using VidShrink.Core;
using VidShrink.Ffmpeg;

namespace VidShrink.CevapAnahtari;

internal static partial class Program
{
    private static readonly string[] KosuSecenekleri =
    {
        "varsayilan", "oto", "hizli", "en-kucuk", "kalite-tavani", "kirpma", "kilit-svt", "vp9", "kilit-x264", "tabanlar",
        "kilit-iki-gecis", "tune-gecersiz", "ses-512", "ses-yok-kbps", "ses-ac3-izler", "en-az-720", "yol-donanim", "vp9-crf", "crf-yuksek"
    };

    private static object PlanIzi(EncodePlan p) => new
    {
        p.Codec, p.Mode, p.VideoBitrateK, p.Crf, p.Width, p.Height, p.Fps, p.AudioBitrateK, p.NonVideoK, p.BitrateBias, p.PeakEqualsRate
    };

    private static Func<EncodePlan, int, double> BoyutKurali(Random r, double hedef, double sure)
    {
        double Yan(EncodePlan p) => p.NonVideoK * sure / 8000.0;
        double Istek(EncodePlan p) => p.VideoBitrateK * sure / 8000.0;
        var verim = 0.55 + r.NextDouble() * 0.9;
        var us = 0.5 + r.NextDouble() * 0.9;
        var gurultu = r.NextDouble() * 0.06;
        var taban = hedef * (0.9 + r.NextDouble() * 0.5);
        var tavan = hedef * (0.1 + r.NextDouble() * 0.8);
        var ilkK = 0;
        double Egri(EncodePlan p)
        {
            if (p.VideoBitrateK <= 0) return hedef * (0.6 + r.NextDouble() * 0.6);
            if (ilkK == 0) ilkK = p.VideoBitrateK;
            var kat = Math.Pow((double)p.VideoBitrateK / ilkK, us);
            return Yan(p) + ilkK * sure / 8000.0 * verim * kat * (1 + (r.NextDouble() - 0.5) * gurultu);
        }
        return r.Next(8) switch
        {
            0 => (p, _) => Math.Max(taban, Egri(p)),
            1 => (p, _) => Math.Min(tavan, Egri(p)),
            2 => (_, _) => hedef * (0.3 + r.NextDouble() * 1.2),
            3 => (_, _) => hedef * (0.93 + r.NextDouble() * 0.1),
            4 => (p, _) => Yan(p) + Istek(p) * (0.98 + r.NextDouble() * 0.06),
            5 => (p, _) => taban * p.Width * p.Height / (1920.0 * 1080) + Yan(p),
            6 => (p, n) => n == 1 ? hedef * (0.2 + r.NextDouble() * 0.75) : hedef * (0.85 + r.NextDouble() * 0.3),
            _ => (p, _) => Egri(p)
        };
    }

    private static object? Kosu(int tohum, string klasor, out string imza)
    {
        imza = "";
        var r = new Random(tohum);
        var kaynaklar = Kaynaklar.Concat(EkKaynaklar).ToArray();
        var yetenekler = Yetenekler;
        var (kaynak, bilgi) = kaynaklar[r.Next(kaynaklar.Length)];
        var secenek = KosuSecenekleri[r.Next(KosuSecenekleri.Length)];
        var yetenek = r.Next(4) == 0 ? yetenekler[r.Next(yetenekler.Length)] : yetenekler.First(v => v.Ad == "hepsi");
        var profil = r.Next(2) == 0 ? null : Profiller[r.Next(Profiller.Length)].Ad;
        var hedef = new[] { 1.5, 3, 8, 12.5, 25, 60 }[r.Next(6)];
        var o = new PlanOptions();
        Secenekler.Concat(EkSecenekler).First(s => s.Ad == secenek).Kur(o);
        o.TargetMb = hedef;
        EncodePlan plan;
        try { plan = PlanCalculator.BuildDetailed(bilgi, o, profil is null ? null : Profiller.First(x => x.Ad == profil).Profil, yetenek).Plan; }
        catch (ArgumentException) { return null; }
        if (plan.ModeEnum == EncodeMode.PassThrough || plan.Hdr10PlusBridge || VideoFilterChain.NeedsInterlaceProbe(bilgi, plan.Filters)) return null;

        var politika = r.Next(5) == 0 ? FillPolicy.QualityCeiling : FillPolicy.FillTarget;
        var etkin = EncodeRunner.EffectiveTargetMb(hedef, plan);
        var boyut = BoyutKurali(r, etkin, plan.EffectiveDurationSeconds(bilgi.DurationSeconds));
        var bozuk = r.Next(12) == 0 ? r.Next(1, 5) : 0;
        var secimler = r.Next(6) == 0
            ? Enumerable.Range(0, 5).Select(_ => r.Next(5) switch { 0 => OvershootChoice.Leave, 1 => OvershootChoice.AcceptLarger, 2 => OvershootChoice.TrimEnd, _ => OvershootChoice.Retry }).ToArray()
            : null;

        var cagrilar = new List<object>();
        var kacinci = 0;
        Func<EncodePlan, string, int, Task> kodla = (p, yol, gecis) =>
        {
            if (gecis == 1) { cagrilar.Add(new { gecis, plan = PlanIzi(p), bayt = 0L }); return Task.CompletedTask; }
            kacinci++;
            var bayt = kacinci == bozuk ? -1 : Megabayt.Tavan(Math.Max(0.01, boyut(p, kacinci)));
            cagrilar.Add(new { gecis, plan = PlanIzi(p), bayt });
            if (bayt < 0) throw new InvalidOperationException("sahte kodlayici dustu");
            using var f = File.Create(yol);
            f.SetLength(bayt);
            return Task.CompletedTask;
        };
        var kosucu = new EncodeRunner();
        typeof(EncodeRunner).GetProperty("SahteKodlayici", BindingFlags.Instance | BindingFlags.NonPublic)!.SetValue(kosucu, kodla);

        var sorular = new List<object>();
        RetryDecisionAsync? sor = secimler is null ? null : (s, _) =>
        {
            var secim = secimler[sorular.Count];
            sorular.Add(new { s.Attempt, s.MaxAttempts, s.TargetMb, s.ActualMb, s.HasUnderBandFallback, s.FallbackMb, secim = secim.ToString() });
            return Task.FromResult(secim);
        };

        var cikti = Path.Combine(klasor, "cikti.mp4");
        File.Delete(cikti);
        object sonuc;
        try
        {
            var s = kosucu.RunAsync(bilgi, plan, cikti, hedef, null, default, politika, null, sor).GetAwaiter().GetResult();
            imza = string.Join('|', s.Trace!.Select(t => t.Branch)) + $"|{s.Success}{s.UnderBand}{s.Saturated}{s.OverTarget}{s.DeliveredAttemptNumber}";
            sonuc = new
            {
                s.Success, s.OutputMb, s.Attempts, teslim = s.DeliveredAttemptNumber, s.Error, s.UnderBand, s.CeilingExceeded, s.OverTarget, s.Saturated,
                plan = PlanIzi(s.PlanUsed), notlar = Notlar(s.PlanUsed),
                iz = s.Trace!.Select(t => new { t.Number, t.Branch, t.AimMb, t.ActualMb, t.VideoBitrateK, t.Mode, t.MeasuredEfficiency }),
                dosya = File.Exists(cikti) ? new FileInfo(cikti).Length : -1
            };
        }
        catch (InvalidOperationException)
        {
            imza = "dustu" + kacinci;
            sonuc = new { hata = true, dosya = File.Exists(cikti) ? new FileInfo(cikti).Length : -1 };
        }
        if (Directory.GetFiles(klasor).Any(f => f != cikti)) throw new InvalidOperationException("artik dosya kaldi");
        return new
        {
            tur = "kosu", tohum, kaynak, secenek, yetenek = yetenek.Ad, profil, hedef, politika = politika.ToString(),
            cagrilar, sorular = secimler is null ? null : sorular, sonuc
        };
    }

    private static int Kosular(string yol)
    {
        var klasor = Directory.CreateTempSubdirectory("vidshrink-anahtar-").FullName;
        using var y = Yazar(yol);
        foreach (var (ad, bilgi) in Kaynaklar.Concat(EkKaynaklar)) Satir(y, new { tur = "kaynak", ad, bilgi });
        foreach (var v in Yetenekler) Satir(y, new { tur = "yetenek", v.Ad, v.Kodekler, v.Secenekler, v.Hdr10 });
        foreach (var (ad, profil) in Profiller) Satir(y, new { tur = "profil", ad, profil });
        foreach (var (ad, kur) in Secenekler.Concat(EkSecenekler).Where(s => KosuSecenekleri.Contains(s.Ad)))
        {
            var o = new PlanOptions();
            kur(o);
            Satir(y, new { tur = "secenek", ad, secenek = o });
        }
        var gorulen = new Dictionary<string, int>();
        var adet = 0;
        for (var tohum = 1; tohum <= 9000; tohum++)
        {
            var satir = Kosu(tohum, klasor, out var imza);
            if (satir is null) continue;
            var kac = gorulen.GetValueOrDefault(imza);
            gorulen[imza] = kac + 1;
            if (kac >= 6) continue;
            Satir(y, satir);
            adet++;
        }
        Directory.Delete(klasor, true);
        foreach (var dal in gorulen.Keys.SelectMany(k => k.Split('|')).GroupBy(d => d).OrderBy(g => g.Key)) Console.WriteLine($"  {dal.Count(),4} {dal.Key}");
        return adet;
    }
}
