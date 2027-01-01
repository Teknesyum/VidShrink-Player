using System.Collections;
using System.Reflection;
using System.Runtime.Loader;
using System.Text.Json;
using VidShrink.Core;
using VidShrink.Core.Share;

namespace VidShrink.CevapAnahtari;

internal static partial class Program
{
    private static int KullaniciVerisiSatirlari(string yol)
    {
        var appPath = Path.GetFullPath(Environment.GetEnvironmentVariable("VIDSHRINK_ORACLE_APP")
            ?? throw new InvalidOperationException("VIDSHRINK_ORACLE_APP"));
        var appDir = Path.GetDirectoryName(appPath)!;
        var loader = AssemblyLoadContext.Default;
        Assembly? Resolve(AssemblyLoadContext context, AssemblyName name)
        {
            var candidate = Path.Combine(appDir, name.Name + ".dll");
            return File.Exists(candidate) ? context.LoadFromAssemblyPath(candidate) : null;
        }

        var temp = Path.Combine(".calisma", "codex-kullanici-verisi", Guid.NewGuid().ToString("N"));
        Directory.CreateDirectory(temp);
        loader.Resolving += Resolve;
        try
        {
            using var writer = Yazar(yol);
            int count = 0;
            void Row(object value) { Satir(writer, value); count++; }
            var ledgerPath = Path.Combine(temp, "paylasimlar.json");
            var ledger = new ShareLedger(ledgerPath);
            var date = new DateTimeOffset(2026, 12, 31, 9, 8, 7, TimeSpan.FromHours(3));
            var a = new ShareLink("demo", "a", "https://example.invalid/a", "görüntü.mp4", date, date.AddDays(1), "synthetic");
            var b = new ShareLink("demo-2", "b", "https://example.invalid/b", "b.mkv", date);
            void Ledger(string step) => Row(new { tur = "ledger", step, json = ReadFixtureJson(ledgerPath) });
            ledger.Add(a);
            Ledger("add");
            ledger.Add(b);
            Ledger("second");
            ledger.Add(a with { FileName = "yeni.mp4" });
            Ledger("replace");
            ledger.Remove("b");
            Ledger("remove");

            var info = new AdBilgisi("örnek") { Kodek = "libx265", Yukseklik = 1080, KareHizi = 23.976,
                Tarih = date.DateTime, HedefMb = 12.5, Sayac = 2, KaynakKlasoru = "ham", VideoBitrateK = 1400 };
            foreach (var pattern in new[] { null, "", "{ad}_shrunk", "{ad}-{hedef}-{cozunurluk}-{kodek}",
                         "{tarih}_{saat}_{karehizi}_{klasor}_{sayac}_{bithizi}", "{ad}_{bilinmiyor}", "{ad",
                         "{ad}/a", "{kalite}-{ad}", "___", "{AD}" })
                Row(new { tur = "name", pattern, valid = AdlandirmaDeseni.Gecerli(pattern), stem = AdlandirmaDeseni.Uygula(pattern, info) });

            var app = loader.LoadFromAssemblyPath(appPath);
            Type TypeOf(string name) => app.GetType("VidShrink.App." + name, throwOnError: true)!;
            const BindingFlags stat = BindingFlags.Static | BindingFlags.NonPublic;
            var shortcuts = TypeOf("Playback.ShortcutBindings");
            object? Call(string name, params object[] args) => shortcuts.GetMethod(name, stat)!.Invoke(null, args);
            string Canon(object input) => (string)Call("Canon", input)!;
            var bindingPath = Path.Combine(temp, "shortcut-bindings.json");
            Call("UseFile", bindingPath);
            foreach (var (map, type) in new[] { ("player", "Playback.Keymap"), ("editor", "Editing.EditorKeymap"), ("shell", "Playback.ShellKeymap") })
            foreach (var row in (IEnumerable)TypeOf(type).GetField("DefaultRows", stat)!.GetValue(null)!)
            {
                var input = FixtureProperty(row, "Input")!;
                var action = map == "player" ? FixtureProperty(row, "Action")! : row;
                Row(new { tur = "binding", map, id = Canon(input), command = FixtureProperty(action, "Command")!.ToString(),
                    amount = map == "player" ? FixtureProperty(action, "Amount") : null,
                    step = map == "player" ? FixtureProperty(action, "Step")!.ToString() : null,
                    labelKey = map != "shell" ? FixtureProperty(action, "LabelKey") : null });
            }

            var key = TypeOf("Playback.PlayerInput").GetProperty("Key")!.PropertyType;
            foreach (var (kind, type) in new[] { ("key", key), ("button", TypeOf("Playback.PlayerButton")) })
            foreach (var name in Enum.GetNames(type))
            {
                var value = Enum.Parse(type, name);
                Row(new { tur = "input-enum", kind, name, number = Convert.ToInt32(value), canon = value.ToString() });
            }
            foreach (var input in new[] { "Key/Space/0", "Key/Return/04", "Key/space/0", "Key/None/0", "Key/A/0//",
                         "Key/A/-1", "Key/A/2147483648", "Press/0", "Press/ Forward ", "Wheel/2147483647", "Wheel/+2" })
                Row(new { tur = "parse", input, canon = Call("Parse", input) is { } parsed ? Canon(parsed) : null });

            object Map(string name) => Enum.Parse(TypeOf("Playback.ShortcutMap"), name, ignoreCase: true);
            void Assign(string map, string id, string input)
            {
                var stolen = ((IEnumerable)Call("Assign", Map(map), id, Call("Parse", input)!)!).Cast<object>()
                    .Select(slot => (string)FixtureProperty(slot, "Id")!).ToArray();
                Row(new { tur = "assign", map, id, input, stolen, json = ReadFixtureJson(bindingPath) });
            }
            Assign("player", "Key/Space/0", "Key/F/0");
            Assign("editor", "Key/Space/0", "Key/F/0");
            Assign("player", "Key/Space/0", "Key/Space/0");
            Assign("player", "Key/Space/0", "Key/Space/0/ ");
            Call("Reset", Map("player"));
            Row(new { tur = "reset", map = "player", json = ReadFixtureJson(bindingPath) });
            return count;
        }
        finally
        {
            loader.Resolving -= Resolve;
            Directory.Delete(temp, recursive: true);
        }
    }

    private static object? FixtureProperty(object value, string name)
        => value.GetType().GetProperty(name, BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic)!.GetValue(value);

    private static JsonElement ReadFixtureJson(string path)
    {
        using var document = JsonDocument.Parse(File.ReadAllBytes(path));
        return document.RootElement.Clone();
    }
}
