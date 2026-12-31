using VidShrink.Core;

namespace VidShrink.CevapAnahtari;

internal static partial class Program
{
    private static int DestekSatirlari(string hedef)
    {
        using var y = Yazar(hedef);
        var sayi = 0;
        var zaman = new DateTimeOffset(2026, 12, 31, 10, 12, 34, TimeSpan.FromHours(3));
        var surum = " V0.0.3-beta+build ";
        const string os = "Windows & Türkçe (X64)";
        const string ev = @"C:\Users\Deneme";
        const string yol = ev + @"\AppData\gunluk\vidshrink.log";
        string gizli = Destek.GizliYol(yol, ev);
        void Yaz(string ad, object? sonuc)
        {
            Satir(y, new { ad, sonuc });
            sayi++;
        }

        Yaz("surum-notu", Destek.SurumNotlari(surum));
        Yaz("hata-adresi", Destek.HataBildir(surum, os, gizli));
        Yaz("paket-adi", Destek.PaketAdi(zaman));
        Yaz("gizli-yol", gizli);
        Yaz("komsu-yol", Destek.GizliYol(ev + "2\\clip.mp4", ev));
        Yaz("bos-ev", Destek.GizliYol(yol, ""));
        Yaz("yol-indirge", Gunluk.YoluIndirge(@"C:\Users\Deneme\girdi.mp4 /home/deneme/out.mkv \\sunucu\share\clip.mov -map 0:v:0"));
        var blok = Gunluk.Blok(@"ffmpeg -i C:\Users\Deneme\girdi.mp4", "0.0.3", "8.0", 1,
            TimeSpan.FromSeconds(1.25), Enumerable.Range(0, 17).Select(i => $"hata {i}: /home/deneme/clip.mp4"));
        Yaz("gunluk-blok", "=== 2026-12-31 10:12:34 +03:00 ===\n" + LF(blok).Split('\n', 2)[1]);
        var once = Directory.GetCurrentDirectory();
        var klasor = Path.Combine(once, ".calisma", "codex-destek-gunluk", "csharp-" + Guid.NewGuid().ToString("N"));
        Directory.CreateDirectory(klasor);
        try
        {
            Directory.SetCurrentDirectory(klasor);
            var sistemAyar = Path.Combine(klasor, "sistem", "settings.json");
            UpdateHealth.RecordSuccess(sistemAyar, zaman.AddDays(-1));
            for (var i = 0; i < 3; i++)
                UpdateHealth.RecordFailure(sistemAyar, zaman, @"açılmadı C:\Users\Deneme\manifest.json");
            var saglik = UpdateHealth.Load(sistemAyar);
            foreach (var (ad, durum) in new[] { ("sistem", saglik), ("sistem-bos", new UpdateHealth()) })
            {
                var satirlar = LF(Destek.SistemBilgisi(surum, os, gizli, durum)).Split('\n');
                satirlar[2] = "rid: win-x64";
                satirlar[3] = "dotnet: .NET 8.0.0";
                satirlar[4] = "culture: tr-TR";
                Yaz(ad, string.Join("\n", satirlar));
            }


            File.WriteAllText("media title.mp4", "input");
            int[] hizli = [8, 25];
            var flag = ShellIntegration.ShrinkFlag;
            foreach (var (ad, args) in new (string, string[])[]
            {
                ("istek-ayrik", ["--other", flag, "  +8 ", "media", "title.mp4", "--other"]),
                ("istek-tirnak", [flag, "25", "\"media title.mp4\""]),
                ("istek-hedefsiz", [flag]),
                ("istek-harf", [flag, "eight"]),
                ("istek-sifir", [flag, "0"]),
                ("istek-listede-yok", [flag, "16"]),
                ("istek-dosya-yok", [flag, "8", "absent.mp4"]),
            })
            {
                var sonuc = ShrinkRequestResolver.Resolve(args, hizli);
                Yaz(ad, sonuc.Ok ? (object)ShrinkRequestResolver.ShellArguments(sonuc.Request!) : sonuc.Problem?.ToString());
            }
            var istek = new ShrinkRequest(8, "media title.mp4");
            Yaz("istek-kontrol", ShrinkRequestResolver.Check(istek, hizli, _ => true)?.ToString());
            Yaz("istek-kontrol-yok", ShrinkRequestResolver.Check(istek, hizli, _ => false)?.ToString());

            AppliedUpdateNotice.Write(klasor, "0.0.3");
            var bildirim = new AppliedUpdateNotice(klasor);
            Yaz("bildirim-bayt", Convert.ToHexString(File.ReadAllBytes(AppliedUpdateNotice.MarkerFileName)));
            Yaz("bildirim", bildirim.Load() ? bildirim.Version : null);
            bildirim.Shown();
            Yaz("bildirim-silindi", !File.Exists(AppliedUpdateNotice.MarkerFileName));
            var kayit = new RecorderRequest
            {
                Platform = RecorderPlatform.Windows, Target = RecorderTargetKind.Screen,
                Fps = 25, Container = RecorderContainer.Mkv, VideoCodec = "libx264", PixelFormat = "yuv420p"
            };
            Yaz("kayit", LF(KayitTanisi.Metin(kayit, ["-i", "desktop", yol], "0.0.3", zaman)));
            Yaz("kayit-hata", LF(KayitTanisi.Metin(kayit, null, "0.0.3", zaman, @"açılmadı C:\Users\Deneme\clip.mkv")));

            var ayar = Path.Combine(klasor, "settings.json");
            foreach (var (ad, json) in new (string, string?)[]
            {
                ("denetim-yok", null),
                ("denetim-yeni", """{"version":"0.0.4","files":[]}"""),
                ("denetim-guncel", """{"version":"0.0.3","files":[]}"""),
                ("denetim-bozuk", "{bozuk"),
            })
            {
                var sonuc = ElleDenetim.CalistirAsync(_ => Task.FromResult(json), "0.0.3", ayar, zaman, default).GetAwaiter().GetResult();
                var saglikSonucu = UpdateHealth.Load(ayar);
                Yaz(ad, new { durum = sonuc.Durum.ToString(), surum = sonuc.Surum, sebep = sonuc.Sebep, saglikSonucu.Failures, saglikSonucu.LastError });
            }

            File.WriteAllText("output.mp4", "output");
            var kaynakTarihi = zaman.UtcDateTime.AddDays(-2);
            File.SetLastWriteTimeUtc("media title.mp4", kaynakTarihi);
            if (OperatingSystem.IsWindows()) File.SetCreationTimeUtc("media title.mp4", kaynakTarihi.AddDays(-1));
            var tasindi = KaynakTarihi.Tasi("media title.mp4", "output.mp4");
            Yaz("cikti-tarihi", new
            {
                tasindi,
                degistirme = File.GetLastWriteTimeUtc("output.mp4") == kaynakTarihi,
                olusturma = !OperatingSystem.IsWindows() || File.GetCreationTimeUtc("output.mp4") == kaynakTarihi.AddDays(-1),
                eksikHedef = KaynakTarihi.Tasi("media title.mp4", "absent.mp4")
            });

            Gunluk.Yaz(klasor, new string('x', (int)Gunluk.DevirmeSiniri));
            Gunluk.Yaz(klasor, "yeni\n");
            var paket = Path.Combine(klasor, "support.zip");
            Destek.PaketYaz(paket, klasor, "sistem\n");
            using var zip = System.IO.Compression.ZipFile.OpenRead(paket);
            Yaz("paket", zip.Entries.Select(giris => new { giris.Name, giris.Length }).ToArray());
        }
        finally
        {
            Directory.SetCurrentDirectory(once);
            Directory.Delete(klasor, true);
        }
        return sayi;
    }

    private static string LF(string text) => text.Replace("\r\n", "\n", StringComparison.Ordinal);
}
