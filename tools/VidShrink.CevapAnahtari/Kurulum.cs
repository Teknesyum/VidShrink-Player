using System.Globalization;
using Microsoft.Win32;
using VidShrink.Core;
using VidShrink.Core.Setup;

namespace VidShrink.CevapAnahtari;

internal static partial class Program
{
    private static int KurulumMetinleri(string yol)
    {
        using var y = Yazar(yol);
        var adet = 0;
        foreach (var anahtar in SetupText.Keys.Order(StringComparer.Ordinal))
        {
            Satir(y, new { key = anahtar, tr = SetupText.GetIn("tr", anahtar), en = SetupText.GetIn("en", anahtar) });
            adet++;
        }
        return adet;
    }

    private static int Kurulum(string yol)
    {
        if (!OperatingSystem.IsWindows()) throw new PlatformNotSupportedException();
        using var y = Yazar(yol);
        var adet = 0;
        void Yaz(object satir) { Satir(y, satir); adet++; }

        Yaz(new
        {
            tur = "kimlik",
            AppIdentity.Name, AppIdentity.FolderName, AppIdentity.LegacyFolderName, AppIdentity.LauncherExecutable, AppIdentity.AppExecutable,
            AppIdentity.SetupExecutable, AppIdentity.LegacyLauncherExecutable, AppIdentity.LegacyAppExecutable, AppIdentity.LegacySetupExecutable,
            AppIdentity.ProgId, AppIdentity.LegacyProgId, AppIdentity.ShellPackageName, AppIdentity.LegacyShellPackageName,
            AppIdentity.UninstallKeyName, AppIdentity.LegacyUninstallKeyName, AppIdentity.ShortcutName, AppIdentity.LegacyShortcutName,
            AppIdentity.RegistryVendorPath, RootUninstaller = RootUninstaller.FileName, Shim = CommandShim.Line
        });
        Yaz(new
        {
            tur = "uzanti", medya = ShellIntegration.MediaExtensions, ses = ShellIntegration.AudioExtensions, liste = ShellIntegration.PlaylistExtensions,
            varsayilan = ShellIntegration.DefaultAppExtensions, toplu = ShellIntegration.BulkDefaultExtensions, kabul = ShellIntegration.AcceptedShrinkTargetsMegabytes
        });
        foreach (var mimari in new[] { "x64", "arm64" })
        {
            var mpv = LibMpvPin.For(mimari);
            var ff = FfmpegPin.For(mimari);
            Yaz(new
            {
                tur = "pim", mimari, mpv.ZipUrl, mpv.ZipSha256, mpv.FileName, mpv.DllSha256,
                vulkanUrl = mpv.Vulkan!.Url, vulkanZip = mpv.Vulkan.ZipSha256, vulkanDll = mpv.Vulkan.DllSha256,
                ffmpegUrl = ff.Url, girdiler = ff.Entries.Select(e => new[] { e.EntryPath, e.FileName, e.Sha256 })
            });
        }

        var yollar = new[] { null, "", "  ", @"C:\A", @"C:\A;C:\B", @"C:\A;;C:\B; ", " \"C:\\A\\\" ; c:\\b/ ", @"%USERPROFILE%\bin;C:\A;c:\a\", ";", @"C:\Ä;C:\I", @"C:\B;C:\A;" };
        foreach (var deger in yollar)
            foreach (var klasor in new[] { @"C:\A", @"c:\b\", @"C:\ä", @"C:\ı", @"%userprofile%\BIN" })
                Yaz(new { tur = "yol", deger, klasor, ekle = UserPath.Add(deger, klasor), cikar = UserPath.Remove(deger, klasor), var = UserPath.Contains(deger, klasor) });

        foreach (var kok in new[] { @"HKCU:\Software\Classes", @"HKEY_CURRENT_USER\Software\X\", @"hkcu\Software\Classes\\", " HKCU:\\A ", @"HKLM:\Software", @"Software\Classes", "" })
        {
            string? sonuc = null, hata = null;
            try { sonuc = SetupOptions.NormalizeRegistryRoot(kok); } catch (SetupException e) { hata = e.Message; }
            Yaz(new { tur = "kok", kok, sonuc, hata });
        }
        foreach (var kok in new[] { @"Software\Classes", @"software\classes\", @"Software\Prova\Classes", "Classes", @"A\B\" })
        {
            var o = new SetupOptions { InstallRoot = "", LocalAppData = "", WorkRoot = "", ClassesRoot = kok };
            Yaz(new { tur = "anahtar", kok, o.UninstallKey, o.EnvironmentKey, yazilim = ShellRegistration.SoftwareRoot(kok), etiket = ShellRegistration.ShellLabelsKey(ShellRegistration.SoftwareRoot(kok)), kurucu = ShellRegistration.WriteAllowed(@"C:\x\vidshrinkplayer-setup.EXE", kok), baska = ShellRegistration.WriteAllowed(@"C:\x\VidShrinkPlayer.exe", kok) });
        }

        foreach (var komut in new[] { null, "", " ", "\"C:\\A b\\x.exe\" \"%1\"", "C:\\x.exe %1", "C:\\x.exe", "\"\" a", "\"yarim", "  \"C:\\q.exe\"" })
            Yaz(new { tur = "komut", komut, sonuc = ShellRegistration.CommandExecutable(komut) });
        foreach (var yolu in new[] { null, "", @"C:\R\app\VidShrinkPlayer.App.exe", @"C:\R\APP\vidshrinkplayer.app.EXE", @"C:\R\VidShrinkPlayer.App.exe", @"C:\R\app\x.exe", @"C:\Y\app\VidShrinkPlayer.App.exe" })
            Yaz(new { tur = "yerlesim", yolu, sonuc = ShellRegistration.IsInstalledLayout(yolu, p => p == @"C:\R\VidShrinkPlayer.exe") });
        foreach (var exe in new[] { @"C:\R\VidShrinkPlayer.exe", @"C:\R\vidshrinkplayer.EXE", @"C:\R\app\VidShrinkPlayer.App.exe", "VidShrinkPlayer.exe" })
            Yaz(new { tur = "acilis", exe, hedef = ShellIntegration.OpenCommandTarget(exe) });
        foreach (var (kok, yerel) in new[] { (@"C:\L\Programs\VidShrink Player", @"C:\L"), (@"C:\L\Programs", @"C:\L"), (@"C:\L\ProgramsX\a", @"C:\L"), (@"c:\l\programs\a", @"C:\L"), (@"C:\B", @"C:\L"), (@"C:\L\Programs\a\b", @"C:\L\") })
            Yaz(new { tur = "alti", kok, yerel, sonuc = SetupRunner.UnderPrograms(kok, yerel) });
        foreach (var secilen in new[] { null, " ", @"C:\L\Programs", @"C:\L\Programs\", @"C:\L\Programs\vidshrink player\", @"C:\L\Programs\Alt", @"C:\B", @"C:\L\Programs\x\..\..\y" })
            Yaz(new { tur = "konum", secilen, sonuc = SetupPanelLocation.Resolve(secilen, @"C:\L") });
        Yaz(new { tur = "kaldir", komut = UninstallEntry.UninstallCommand(@"C:\L\s.exe", @"C:\L\Programs\V"), sil = RootUninstaller.CommandLine(@"C:\L\Programs\V\"), kopya = UninstallEntry.SetupCopy(@"C:\L") });
        Yaz(new { tur = "toplu", metin = BulkAssociationCommand.Build(AppIdentity.ProgId, ["mp4", "mkv", "mp3"]) });

        for (var p = 0; p <= 100; p++)
            foreach (var evre in Enum.GetValues<SetupPanelPhase>())
                foreach (var atla in new[] { false, true })
                    Yaz(new { tur = "asama", p, evre = (int)evre, atla, durum = SetupPanelStages.States(evre, p, atla).Select(s => (int)s) });
        foreach (var evre in Enum.GetValues<SetupPanelPhase>())
            foreach (var prova in new[] { false, true })
                foreach (var ac in new[] { false, true })
                {
                    var s = SetupPanelChoices.For(evre, prova, ac);
                    Yaz(new { tur = "secim", evre = (int)evre, prova, ac, dugmeler = s.Buttons.Select(b => (int)b), birincil = (int?)s.Primary, odak = (int?)s.Focus, kapat = SetupPanelChoices.CanClose(evre), konum = SetupPanelChoices.CanChangeLocation(evre) });
                }
        foreach (var bayrak in new[] { "", "--panel", "--console", "--silent", "--PANEL --Silent", "--panel --uninstall", "--panel /?", "--tag v1", "--panel --tag v1" })
        {
            var parca = bayrak.Split(' ', StringSplitOptions.RemoveEmptyEntries);
            Yaz(new { tur = "bayrak", bayrak, panel = SetupLaunch.UsePanel(parca), sessiz = SetupLaunch.IsSilent(parca) });
        }
        foreach (var ileti in new[] { "tek", "a\r\nb\nc\rd", "" })
            Yaz(new { tur = "satir", ileti, sonuc = SetupPanelProgress.FormatLine(new DateTime(2026, 1, 2, 3, 4, 5), ileti) });

        var kaynak = Path.Combine(DepoKoku(), "src", "VidShrink.App", "Locales");
        foreach (var secim in new[] { "auto", "tr", "en", "de-DE" })
            foreach (var arayuz in new[] { "tr-TR", "en-US", "pt-BR", "pt-PT", "zh-Hant-TW", "zh-CN", "xx", "", " DE ", "sr-Latn-RS", "nb-NO", "-tr" })
                Yaz(new { tur = "dil", secim, arayuz, yalin = ShellRegistration.ResolveLanguage(secim, () => arayuz), tam = ShellRegistration.ResolveLanguage(secim, () => arayuz, kaynak) });
        foreach (var klasor in Directory.EnumerateDirectories(kaynak).Order(StringComparer.Ordinal))
        {
            var dil = Path.GetFileName(klasor);
            Yaz(new
            {
                tur = "etiket", dil, ac = ShellRegistration.OpenLabel(dil, kaynak), kucult = ShellRegistration.ShrinkLabel(dil, kaynak),
                sira = ShellRegistration.EnqueueLabel(dil, kaynak), hedefler = ShellIntegration.QuickShrinkMenu.Select(h => ShellRegistration.TargetLabel(h, dil, kaynak))
            });
        }
        Yaz(new { tur = "bildirim", metin = ShellRegistration.RenderPackageManifest("<a>\n__ITEM_TYPES__\n</a>").Replace("\r\n", "\n") });

        var taban = @"Software\VidShrink-CevapAnahtari-" + Environment.ProcessId.ToString(CultureInfo.InvariantCulture);
        try
        {
            const string exe = @"C:\R\VidShrinkPlayer.exe";
            var siniflar = taban + @"\Classes";
            foreach (var dil in new[] { "tr", "ar" })
            {
                var yazilan = ShellRegistration.WriteMenus(siniflar, exe, dil, kaynak);
                Yaz(new { tur = "menu", dil, exe, yazilan, kayit = Dok(taban) });
            }
            var kaldirilan = ShellRegistration.RemoveMenus(siniflar);
            Yaz(new { tur = "menusil", kaldirilan, kayit = Dok(taban) });
            var iliski = ShellRegistration.WriteFileAssociation(siniflar, exe);
            Yaz(new { tur = "iliski", exe, yazilan = iliski, kayit = Dok(taban) });
            var kopan = ShellRegistration.RemoveFileAssociation(siniflar);
            Yaz(new { tur = "iliskisil", kaldirilan = kopan, kayit = Dok(taban) });
        }
        finally
        {
            Registry.CurrentUser.DeleteSubKeyTree(taban, false);
        }
        return adet;
    }

    private static string DepoKoku()
    {
        for (var d = new DirectoryInfo(AppContext.BaseDirectory); d is not null; d = d.Parent)
            if (Directory.Exists(Path.Combine(d.FullName, "src", "VidShrink.App", "Locales"))) return d.FullName;
        throw new DirectoryNotFoundException("src/VidShrink.App/Locales");
    }

    [System.Runtime.Versioning.SupportedOSPlatform("windows")]
    private static List<string[]> Dok(string taban)
    {
        var satirlar = new List<string[]>();
        void Gez(string yol)
        {
            using var k = Registry.CurrentUser.OpenSubKey(yol);
            if (k is null) return;
            var kisa = yol[taban.Length..].TrimStart('\\');
            satirlar.Add([kisa]);
            foreach (var ad in k.GetValueNames().Order(StringComparer.Ordinal))
            {
                var deger = k.GetValue(ad, null, RegistryValueOptions.DoNotExpandEnvironmentNames);
                satirlar.Add([kisa, ad, k.GetValueKind(ad).ToString(), deger switch { byte[] b => Convert.ToHexString(b), _ => Convert.ToString(deger, CultureInfo.InvariantCulture) ?? "" }]);
            }
            foreach (var alt in k.GetSubKeyNames().Order(StringComparer.Ordinal)) Gez(yol + "\\" + alt);
        }
        Gez(taban);
        for (var i = 0; i < satirlar.Count; i++)
            satirlar[i] = satirlar[i].Select(s => s.Replace(taban, "{taban}", StringComparison.Ordinal)).ToArray();
        return satirlar;
    }
}
