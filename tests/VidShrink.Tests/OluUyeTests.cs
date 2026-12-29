using System.Reflection;
using System.Runtime.CompilerServices;
using System.Text;
using System.Text.RegularExpressions;
using VidShrink.Core;
using VidShrink.Ffmpeg;
using Xunit;
using Xunit.Abstractions;

namespace VidShrink.Tests;

/// <summary>
/// Bir tur uyesinin kaynaktaki tek gorunumu: hangi dosya, hangi satir, tuketici konumda mi
/// ve hangi kural bu karari verdi.
/// </summary>
internal readonly record struct MemberUse(string File, int Line, bool Consumer, string Rule, string Text);

/// <summary>Olcunun saydigi tur uyesi. <paramref name="Kind"/> "enum" ya da "alan".</summary>
internal readonly record struct TypeMember(string Type, string Name, string Kind)
{
    public override string ToString() => $"{Type}.{Name}";
}

internal sealed record MemberVerdict(
    TypeMember Member,
    IReadOnlyList<MemberUse> Uses,
    IReadOnlyList<string> Masked,
    int OutsideUses,
    bool SiblingConsumed)
{
    public int Producers => Uses.Count(u => !u.Consumer);
    public int Consumers => Uses.Count(u => u.Consumer);

    /// <summary>
    /// "Sifir uretim tuketicisi": uyeyi ureten en az bir satir var, uzerine dallanan hicbir
    /// satir yok. Uretimi de olmayan uye bu sinifa girmez — o baska bir sey, hic kullanilmayan
    /// uye.
    /// </summary>
    public bool ZeroConsumer => Producers > 0 && Consumers == 0;

    public bool Unused => Uses.Count == 0;

    public bool Flagged => ZeroConsumer || Unused;

    /// <summary>
    /// Bulgunun bicimi, olcunun kendi verisinden hesaplanir — yorum degil, sayidir.
    /// <c>varsayilan-kol</c>: ayni turun baska bir uyesi okunuyor, bu uye okuma tarafinda hic
    /// adlandirilmiyor. <c>hic-okunmayan-tur</c>: turun hicbir uyesi okunmuyor.
    /// <c>yalniz-disarida</c>: uretimde hic gorunmuyor, testlerde/araclarda goruluyor —
    /// bu sinifin yedi olayinda tekrar eden "tek tuketici test" cumlesi budur.
    /// <c>hic-gorunmeyen</c>: hicbir yerde gorunmuyor.
    /// </summary>
    public string Shape =>
        Uses.Count == 0
            ? OutsideUses > 0 ? "yalniz-disarida" : "hic-gorunmeyen"
            : Consumers > 0 ? "tuketiliyor"
            : SiblingConsumed ? "varsayilan-kol" : "hic-okunmayan-tur";
}

/// <summary>
/// Sifir uretim tuketicili tur uyelerini sayan duzenek.
///
/// Kume <b>turden</b> cikarilir: derlenmis <c>VidShrink.Core</c> uzerinde yansima ile
/// enum uyeleri ve <c>public static readonly</c> alanlar sayilir. Anahtar kelime listesi
/// yoktur; yeni bir uye eklendiginde kume kendiliginden buyur.
///
/// Konum karari <b>kaynaktan</b> okunur: <c>src/**</c> altindaki her <c>.cs</c> dosyasinin
/// yorumlari ve dizgi sabitleri once bosluga cevrilir (T150 oncesi bir tarama tam bunu
/// atlayip docstring metnini uye adi sanmisti), sonra <c>Tur.Uye</c> gorunumleri bulunup
/// tuketici mi uretici mi diye siniflanir.
/// </summary>
internal static class MemberScan
{
    private static readonly string SourceRoot = Path.Combine(TipSources.Root, "src");

    /// <summary>
    /// Tuketici konumlarin kapali listesi. Her kural bir C# dilbilgisi konumudur, bir
    /// anahtar kelime tahmini degil: uye ya bir orunt konumundadir (<c>case</c>, <c>is</c>,
    /// desen birlestiricileri, <c>switch</c> kolunun solu, ozellik deseninin degeri), ya bir esitlik karsilastirmasinin
    /// tarafidir, ya da bir tablo aramasinin anahtaridir.
    /// </summary>
    private static readonly (string Rule, Regex? Before, Regex? After)[] ConsumerRules =
    {
        ("case", new Regex(@"\bcase\s*$", RegexOptions.Compiled), null),
        ("esitlik-sol", null, new Regex(@"^\s*(==|!=)", RegexOptions.Compiled)),
        ("esitlik-sag", new Regex(@"(==|!=)\s*$", RegexOptions.Compiled), null),
        ("orunt-onek", new Regex(@"\b(is|not|or|and)\s+$", RegexOptions.Compiled), null),
        ("orunt-birlestirici", null, new Regex(@"^\s*(or|and)\b", RegexOptions.Compiled)),
        ("switch-kolu", null, new Regex(@"^\s*=>", RegexOptions.Compiled)),
        ("ozellik-deseni", new Regex(@"\{\s*[A-Za-z_]\w*\s*:\s*$", RegexOptions.Compiled), null),
        ("arama-cagrisi",
            new Regex(@"\b(ContainsKey|ContainsValue|Contains|TryGetValue|HasFlag|IndexOf)\s*\(\s*$", RegexOptions.Compiled),
            null),
        ("arama-dizini", new Regex(@"\[\s*$", RegexOptions.Compiled), new Regex(@"^\s*\](?!\s*=[^=])", RegexOptions.Compiled))
    };

    internal static IReadOnlyList<TypeMember> Members()
    {
        var assembly = typeof(CodecModel).Assembly;
        var members = new List<TypeMember>();

        foreach (var type in assembly.GetTypes().OrderBy(t => t.FullName, StringComparer.Ordinal))
        {
            if (type.Namespace is null || !type.Namespace.StartsWith("VidShrink.Core", StringComparison.Ordinal))
                continue;
            if (type.IsDefined(typeof(CompilerGeneratedAttribute), false))
                continue;

            if (type.IsEnum)
            {
                foreach (var name in Enum.GetNames(type))
                    members.Add(new TypeMember(type.Name, name, "enum"));
                continue;
            }

            foreach (var field in type.GetFields(BindingFlags.Public | BindingFlags.Static | BindingFlags.DeclaredOnly))
                if (field.IsInitOnly && !field.IsDefined(typeof(CompilerGeneratedAttribute), false))
                    members.Add(new TypeMember(type.Name, field.Name, "alan"));
        }

        return members;
    }

    internal static IReadOnlyList<string> SourceFiles() => Files(SourceRoot);

    /// <summary>
    /// Uretim disindaki kullanicilar: testler ve olcum araclari. Bu sinifin yedi kayitli
    /// olayinda tekrar eden cumle "testler onu tek tuketici olarak ayakta tutuyor" idi;
    /// o cumlenin sayisi buradan cikar.
    /// </summary>
    internal static IReadOnlyList<string> OutsideFiles()
        => Files(Path.Combine(TipSources.Root, "tests"))
            .Concat(Files(Path.Combine(TipSources.Root, "tools")))
            .ToList();

    private static IReadOnlyList<string> Files(string root)
        => !Directory.Exists(root)
            ? Array.Empty<string>()
            : Directory
                .EnumerateFiles(root, "*.cs", SearchOption.AllDirectories)
                .Where(p => !p.Contains($"{Path.DirectorySeparatorChar}obj{Path.DirectorySeparatorChar}", StringComparison.Ordinal))
                .Where(p => !p.Contains($"{Path.DirectorySeparatorChar}bin{Path.DirectorySeparatorChar}", StringComparison.Ordinal))
                .OrderBy(p => p, StringComparer.Ordinal)
                .ToList();

    /// <summary>
    /// Turun kendi dosyasi: nitelenmemis okumayi ancak burada aramak guvenli. Ayni ad baska
    /// bir dosyada bambaska bir yerel degiskeni gosterebilir.
    /// </summary>
    private static readonly Regex TurBildirimi =
        new(@"\b(?:record\s+(?:struct|class)|class|struct|record|enum|interface)\s+([A-Za-z_][A-Za-z0-9_]*)", RegexOptions.Compiled);

    /// <summary>Bildirim satirinin kendisi okuma degildir: <c>readonly TimeSpan Window =</c>.</summary>
    private static readonly Regex AlanBildirimi =
        new(@"\b(?:readonly|const)\s+[\w<>?\[\],.]+\s+$", RegexOptions.Compiled);

    private static Dictionary<string, List<string>>? _bildirenler;

    /// <summary>
    /// Bir turu bildiren kaynak dosyalar. Nitelenmemis okuma yalnizca burada aranir: ayni ad
    /// baska bir dosyada bambaska bir yerel degiskeni gosterebilir.
    /// </summary>
    internal static IReadOnlyList<string>? Declares(IReadOnlyDictionary<string, string> stripped, string type)
    {
        if (_bildirenler is null)
        {
            _bildirenler = new Dictionary<string, List<string>>(StringComparer.Ordinal);
            foreach (var (file, text) in stripped)
                foreach (Match match in TurBildirimi.Matches(text))
                {
                    var ad = match.Groups[1].Value;
                    if (!_bildirenler.TryGetValue(ad, out var liste)) _bildirenler[ad] = liste = new List<string>();
                    if (!liste.Contains(file, StringComparer.Ordinal)) liste.Add(file);
                }
        }

        return _bildirenler.TryGetValue(type, out var bulunan) ? bulunan : null;
    }

    internal static IReadOnlyList<MemberVerdict> Scan()
    {
        var files = SourceFiles();
        var outside = OutsideFiles().ToDictionary(f => f, f => Strip(File.ReadAllText(f)), StringComparer.Ordinal);
        var stripped = files.ToDictionary(f => f, f => Strip(File.ReadAllText(f)), StringComparer.Ordinal);
        var raw = files.ToDictionary(f => f, f => File.ReadAllText(f), StringComparer.Ordinal);

        var verdicts = new List<MemberVerdict>();
        foreach (var member in Members())
        {
            var pattern = new Regex($@"\b{Regex.Escape(member.Type)}\s*\.\s*{Regex.Escape(member.Name)}\b", RegexOptions.Compiled);
            var uses = new List<MemberUse>();
            var masked = new List<string>();

            foreach (var file in files)
            {
                var text = stripped[file];
                foreach (Match match in pattern.Matches(text))
                {
                    var (consumer, rule) = Classify(member, text, match);
                    uses.Add(new MemberUse(Relative(file), LineOf(text, match.Index), consumer, rule, LineText(text, match.Index)));
                }

                var kept = pattern.Matches(text).Select(m => m.Index).ToHashSet();
                foreach (Match match in pattern.Matches(raw[file]))
                    if (!kept.Contains(match.Index))
                        masked.Add($"{Relative(file)}:{LineOf(raw[file], match.Index)}  {LineText(raw[file], match.Index)}");
            }

            if (member.Kind == "alan" && Declares(stripped, member.Type) is { } kendiDosyalari)
            {
                var ciplak = new Regex($@"(?<![.\w]){Regex.Escape(member.Name)}\b", RegexOptions.Compiled);
                foreach (var file in kendiDosyalari)
                {
                    var text = stripped[file];
                    var ad = Relative(file);
                    foreach (Match match in ciplak.Matches(text))
                    {
                        if (AlanBildirimi.IsMatch(text[Math.Max(0, match.Index - 48)..match.Index])) continue;

                        var satir = LineOf(text, match.Index);
                        if (uses.Any(u => u.File == ad && u.Line == satir)) continue;

                        uses.Add(new MemberUse(ad, satir, true, "nitelenmemis-okuma", LineText(text, match.Index)));
                    }
                }
            }

            var outsideUses = outside.Values.Sum(text => pattern.Matches(text).Count);
            verdicts.Add(new MemberVerdict(member, uses, masked, outsideUses, false));
        }

        var readTypes = verdicts
            .Where(v => v.Consumers > 0)
            .Select(v => v.Member.Type)
            .ToHashSet(StringComparer.Ordinal);

        return verdicts
            .Select(v => v with { SiblingConsumed = readTypes.Contains(v.Member.Type) })
            .ToList();
    }

    private static (bool Consumer, string Rule) Classify(TypeMember member, string text, Match match)
    {
        if (member.Kind == "alan")
            return (true, "alan-okumasi");

        var before = Unqualify(text[Math.Max(0, match.Index - 64)..match.Index]);
        var after = text[(match.Index + match.Length)..Math.Min(text.Length, match.Index + match.Length + 48)];

        foreach (var (rule, beforePattern, afterPattern) in ConsumerRules)
        {
            if (beforePattern is not null && !beforePattern.IsMatch(before)) continue;
            if (afterPattern is not null && !afterPattern.IsMatch(after)) continue;
            if (beforePattern is null && afterPattern is null) continue;
            return (true, rule);
        }

        return (false, "uretim");
    }

    /// <summary>
    /// Uyeden onceki ad nitelemesini duser. <c>result.Failure == CoreShare.ShareFailure.Cancelled</c>
    /// satirinda esitligi goren tek yol budur: ad alani takma adi araya girince kural
    /// <c>==</c> yerine <c>CoreShare.</c> goruyordu ve on gorunum yanlislikla uretim sayildi.
    /// </summary>
    private static readonly Regex Qualifier = new(@"[A-Za-z_][A-Za-z0-9_]*\s*\.\s*$", RegexOptions.Compiled);

    private static string Unqualify(string before)
    {
        var trimmed = before;
        while (true)
        {
            var match = Qualifier.Match(trimmed);
            if (!match.Success) return trimmed;
            trimmed = trimmed[..match.Index];
        }
    }

    internal static string Relative(string path)
        => Path.GetRelativePath(TipSources.Root, path).Replace('\\', '/');

    private static int LineOf(string text, int index)
    {
        var line = 1;
        for (var i = 0; i < index; i++)
            if (text[i] == '\n') line++;
        return line;
    }

    private static string LineText(string text, int index)
    {
        var start = text.LastIndexOf('\n', Math.Max(0, index - 1)) + 1;
        var end = text.IndexOf('\n', index);
        if (end < 0) end = text.Length;
        return text[start..end].Trim();
    }

    /// <summary>
    /// Yorumlari ve dizgi sabitlerini bosluga cevirir; satir sonlarini korur, boylece
    /// satir numaralari kaymaz.
    /// </summary>
    internal static string Strip(string source)
    {
        var output = new StringBuilder(source.Length);
        var i = 0;

        void Blank(int from, int to)
        {
            for (var k = from; k < to && k < source.Length; k++)
                output.Append(source[k] == '\n' ? '\n' : source[k] == '\r' ? '\r' : ' ');
        }

        while (i < source.Length)
        {
            if (source[i] == '/' && i + 1 < source.Length && source[i + 1] == '/')
            {
                var end = source.IndexOf('\n', i);
                if (end < 0) end = source.Length;
                Blank(i, end);
                i = end;
                continue;
            }

            if (source[i] == '/' && i + 1 < source.Length && source[i + 1] == '*')
            {
                var end = source.IndexOf("*/", i + 2, StringComparison.Ordinal);
                end = end < 0 ? source.Length : end + 2;
                Blank(i, end);
                i = end;
                continue;
            }

            if (source[i] == '"' && i + 2 < source.Length && source[i + 1] == '"' && source[i + 2] == '"')
            {
                var end = source.IndexOf("\"\"\"", i + 3, StringComparison.Ordinal);
                end = end < 0 ? source.Length : end + 3;
                Blank(i, end);
                i = end;
                continue;
            }

            if (source[i] == '@' && i + 1 < source.Length && source[i + 1] == '"')
            {
                var k = i + 2;
                while (k < source.Length)
                {
                    if (source[k] == '"' && k + 1 < source.Length && source[k + 1] == '"') { k += 2; continue; }
                    if (source[k] == '"') { k++; break; }
                    k++;
                }
                Blank(i, k);
                i = k;
                continue;
            }

            if (source[i] == '"')
            {
                var k = i + 1;
                while (k < source.Length && source[k] != '\n')
                {
                    if (source[k] == '\\') { k += 2; continue; }
                    if (source[k] == '"') { k++; break; }
                    k++;
                }
                Blank(i, k);
                i = k;
                continue;
            }

            if (source[i] == '\'')
            {
                var k = i + 1;
                while (k < source.Length && source[k] != '\n')
                {
                    if (source[k] == '\\') { k += 2; continue; }
                    if (source[k] == '\'') { k++; break; }
                    k++;
                }
                Blank(i, k);
                i = k;
                continue;
            }

            output.Append(source[i]);
            i++;
        }

        return Directives.Replace(output.ToString(), m => new string(' ', m.Length));
    }

    /// <summary>
    /// Ad alani ve <c>using</c> yonergeleri uye okumasi degildir, ama desen
    /// <c>\.\s*Ad\b</c> onlari da yakaliyordu: <c>namespace VidShrink.Core.Subtitles;</c>
    /// satiri <c>StreamPlan.Subtitles</c>'i "uretimde tuketiliyor" gosterip pimden
    /// dusuruyordu. Yonergeler bosluga cevrilir; <c>using var x = ...</c> ve
    /// <c>using (var x = ...)</c> deyimleri desene girmez, cunku onlarda ad ile
    /// noktali virgul arasinda bosluk ve <c>=</c> vardir.
    /// </summary>
    private static readonly Regex Directives =
        new(@"^[ \t]*(?:global[ \t]+)?(?:using[ \t]+(?:static[ \t]+)?|namespace[ \t]+)[A-Za-z_][\w.]*[ \t]*(?:;|\r?$)",
            RegexOptions.Multiline | RegexOptions.Compiled);
}

/// <summary>
/// Ikinci olcu: model <b>ozellikleri</b>. Enum ve <c>public static readonly</c> taramasi
/// K8'in olu yuzeyini goremedi — <c>EncodePlan.SuggestedCrop</c> ile
/// <c>PlanOptions.DetectedCrop</c> ozellik, tur uyesi degil. Kume yine turden cikar:
/// <c>VidShrink.Core</c> ve <c>VidShrink.Ffmpeg</c> derlemelerindeki public turlerin
/// public ornek ozellikleri. Gorunum <c>.Ad</c> erisimleriyle sayilir; bildirim ve nesne
/// baslaticisi nokta tasimadigi icin kendiliginden sayimin disinda kalir. <c>= </c> takip
/// ediyorsa yazma (uretim), etmiyorsa okuma (tuketim).
/// </summary>
internal static class OzellikScan
{
    internal static IReadOnlyList<TypeMember> Members()
    {
        var members = new List<TypeMember>();
        foreach (var assembly in new[] { typeof(CodecModel).Assembly, typeof(FfprobeClient).Assembly })
        foreach (var type in assembly.GetTypes().OrderBy(t => t.FullName, StringComparer.Ordinal))
        {
            if (!type.IsPublic || type.IsEnum || type.Namespace is null) continue;
            if (!type.Namespace.StartsWith("VidShrink.Core", StringComparison.Ordinal)
                && !type.Namespace.StartsWith("VidShrink.Ffmpeg", StringComparison.Ordinal)) continue;
            if (type.IsDefined(typeof(CompilerGeneratedAttribute), false)) continue;

            foreach (var property in type.GetProperties(BindingFlags.Public | BindingFlags.Instance | BindingFlags.DeclaredOnly))
            {
                if (property.GetIndexParameters().Length > 0) continue;
                if (property.GetMethod is null || !property.GetMethod.IsPublic) continue;
                members.Add(new TypeMember(type.Name, property.Name, "ozellik"));
            }
        }
        return members;
    }

    private static readonly Regex Write = new(@"^\s*(=[^=]|\+=|-=)", RegexOptions.Compiled);

    /// <summary>
    /// Nitelenmemis okumanin onundeki sozcuk. Bir ad + bosluk neredeyse her zaman bildirimdir
    /// (<c>int Progressive</c>, konumlu kayit basligi dahil); asagidaki anahtar sozcuklerden
    /// sonrasi ise okumadir (<c>return Progressive</c>).
    /// </summary>
    private static readonly Regex OncekiSozcuk =
        new(@"([A-Za-z_][A-Za-z0-9_<>?\[\],.]*)\s+$", RegexOptions.Compiled);

    private static readonly HashSet<string> OkumaOnekleri = new(StringComparer.Ordinal)
    {
        "return", "new", "is", "as", "in", "out", "ref", "case", "when",
        "and", "or", "not", "await", "throw", "yield", "else", "do"
    };

    internal static IReadOnlyList<MemberVerdict> Scan()
    {
        var files = MemberScan.SourceFiles();
        var stripped = files.ToDictionary(f => f, f => MemberScan.Strip(File.ReadAllText(f)), StringComparer.Ordinal);
        var outside = MemberScan.OutsideFiles().Select(f => MemberScan.Strip(File.ReadAllText(f))).ToList();

        var verdicts = new List<MemberVerdict>();
        foreach (var member in Members())
        {
            var pattern = new Regex($@"\.\s*{Regex.Escape(member.Name)}\b", RegexOptions.Compiled);
            var uses = new List<MemberUse>();
            foreach (var file in files)
            {
                var text = stripped[file];
                foreach (Match match in pattern.Matches(text))
                {
                    var after = text[(match.Index + match.Length)..Math.Min(text.Length, match.Index + match.Length + 8)];
                    uses.Add(new MemberUse(MemberScan.Relative(file), 0, !Write.IsMatch(after), "ozellik", string.Empty));
                }
            }
            if (MemberScan.Declares(stripped, member.Type) is { } kendiDosyalari)
            {
                var ciplak = new Regex($@"(?<![.\w]){Regex.Escape(member.Name)}\b", RegexOptions.Compiled);
                foreach (var file in kendiDosyalari)
                {
                    var text = stripped[file];
                    foreach (Match match in ciplak.Matches(text))
                    {
                        var before = text[Math.Max(0, match.Index - 64)..match.Index];
                        var onceki = OncekiSozcuk.Match(before);
                        if (onceki.Success && !OkumaOnekleri.Contains(onceki.Groups[1].Value)) continue;

                        var after = text[(match.Index + match.Length)..Math.Min(text.Length, match.Index + match.Length + 8)];
                        if (Write.IsMatch(after)) continue;

                        uses.Add(new MemberUse(
                            MemberScan.Relative(file), 0, true, "nitelenmemis-okuma", string.Empty));
                    }
                }
            }

            var outsideUses = outside.Sum(text => pattern.Matches(text).Count);
            verdicts.Add(new MemberVerdict(member, uses, Array.Empty<string>(), outsideUses, false));
        }
        return verdicts;
    }
}

/// <summary>
/// Olcunun pimi. Her satir bir bulguyu tasir: hangi uye, hangi bicim, karar ne ve <b>neden</b>.
/// <para>
/// <c>Verdict</c> iki degerden birini alir. <c>mesru</c>: uyenin okuma tarafinda
/// adlandirilmamasi kasitli, gerekcesi kodda ya da olcumde yazili. <c>borc</c>: T150 bu uyeyi
/// siniflamadi — mesru oldugu <b>gosterilmedi</b>, kaza oldugu da gosterilmedi; dusurmek
/// uretim davranisini degistirdigi icin karar ayri bir sozlesmenin isi.
/// </para>
/// <para>
/// Gerekcesiz satir yoktur: <c>mesru</c> satirlari bir gerekce cumlesi tasimak zorundadir,
/// <c>borc</c> satirlari da neyin olculmedigini soyler.
/// </para>
/// </summary>
internal readonly record struct PinnedFinding(string Member, string Shape, string Verdict, string Reason);

public sealed class OluUyeTests
{
    private const string Legitimate = "mesru";
    private const string MergeReason = "Kayipsiz birlestirme kararinin yeniden kodlama nedenleri. EditExport.Build yalniz Copy kolunu adiyla soruyor; kalan alti uye o kosulun else'i ve hepsi bugunku yeniden kodlama yoluna gidiyor, kullaniciya MergeForcedFull notu cikiyor. Neden ayrimi KayipsizBirlestirmeTests'te tek tek olculuyor.";
    private const string MismatchReason = "Kayipsiz birlestirmeyi kapatan ilk fark. MergeCompatibility.Decide yalniz None mi diye soruyor; kalan uyeler o kosulun else'i, ayrimi KayipsizBirlestirmeTests.TekAlanFarkiKopyayiKapatir alan alan olcuyor.";
    private const string Debt = "borc";

    /// <summary>
    /// Bugunku kume. Bu liste olcunun <b>girdisi</b> degil <b>beklentisidir</b>: kume
    /// yansimayla turden cikar, bu satirlar yalniz cikanla karsilastirilir. Yeni bir sifir
    /// tuketicili uye acilirsa ya da var olan birine gercek bir tuketici gelirse burasi kirmizi
    /// olur.
    /// <para>
    /// Kume bugun 37 satir: 32 sifir uretim tuketicili uye + 5 hic kullanilmayan uye
    /// (<c>Flagged = ZeroConsumer || Unused</c>). T163 kumeyi 51 satirdan 37'ye indirdi ve
    /// kalan bir satirin bicimini degistirdi. Dusen 19 satir T165'in <c>ReasonCode.Manual*</c>
    /// kodlariydi: T165 onlari uretmis ama okuyamamisti, cunku okuma tarafi
    /// <c>src/VidShrink.App/**</c> ve orasi T163'un alaniydi; T163
    /// <c>MainWindow.axaml.cs:2625-2661</c>'e on dokuz kolun hepsini yazdi, kodlar artik
    /// tuketiliyor ve pimde isleri kalmadi. Bicimi degisen satir
    /// <c>EncoderPathOverride.Software</c>: T163 (<c>64125dc</c>) <c>MainWindow.axaml.cs:1005</c>
    /// ile uyeye uretimde ilk ureticiyi yazdi, uye
    /// <c>yalniz-disarida</c>'dan <c>varsayilan-kol</c>'a gecti. Kumeyi 37'den 32'ye indiren
    /// T171: T170'in pime getirdigi bes <c>ShrinkArgumentProblem</c> satiri artik uretimde
    /// tuketiliyor. <c>ShrinkJobWindow.ShowProblem</c> bes uyenin her birini adiyla okuyup
    /// kullanicinin gordugu bir cumleye ceviriyor
    /// (<c>ShrinkProblemText.Key</c>, bes ayri yerellestirme anahtari), bicim
    /// <c>hic-okunmayan-tur</c>'den <c>tuketiliyor</c>'a gecti ve satirlarin pimde isi kalmadi.
    /// Kumeyi 32'den 34'e cikaran 8c: ses girisi kolu <c>AudioSourceRole</c>'u Core'a ekledi,
    /// iki uyesi de uretimde uretiliyor ama hicbir uretim kolu rolu adiyla ayirmiyor
    /// (<c>hic-okunmayan-tur</c>); rolu okuyan secim yuzeyi 8b'nin alaninda. Ayni koldaki
    /// <c>CaptureBackend</c> pime girmedi: <c>AudioCaptureArguments.cs:29</c> esitlik,
    /// <c>:153</c> switch kolu, yani tuketiliyor.
    /// Kumeyi 34'ten 33'e indiren 8d: o beklenen secim yuzeyi acildi. <c>RecorderView.Ses.cs:62</c>
    /// mikrofonu adiyla soruyor (<c>role == AudioSourceRole.Microphone ? CmbMicrophone : CmbSystemAudio</c>),
    /// olcu bunu <c>esitlik-sag</c> tuketimi sayiyor ve <c>AudioSourceRole.Microphone</c>
    /// <c>tuketiliyor</c>'a gecip pimden dustu (uretim 5, tuketim 1). Ikinci uye dusmedi, bicim
    /// degistirdi: kardesi okundugu icin <c>hic-okunmayan-tur</c> yerine <c>varsayilan-kol</c>
    /// cikiyor ve borc degil mesru sayiliyor — <c>ConversionQualityMode.Bitrate</c> ile ayni kalip.
    /// Olcunun kendi ciktisi: <c>uye: 173  bu dosyada adi gecmeyen: 125  pimlenen: 33</c>.
    /// Kumeyi bir satir buyuten hedef boyut butcesi: <c>RecorderBudgetVerdict</c> dort uyeli
    /// acildi, ucu adiyla okunuyor, <c>NotRequested</c> olumsuz kol olarak kaliyor —
    /// <c>QualityTargetBound.Matched</c> ile ayni kalip, gosterilecek cumlesi olmayan hal.
    /// Kumeyi 34'ten 37'ye cikaran dalga 1c, akis eslemesi: <c>StreamKind.Data</c>,
    /// <c>StreamNote.LosslessAudioNotPassedThrough</c> ve <c>TrackAction.Encode</c> ucu de
    /// kardesleri adiyla okunan turun varsayilan kolu.
    /// Kumeyi bir satir buyuten yabanci ses aramasi (<c>--altyazi-tara</c>):
    /// <c>ForeignAudioOutcome.NoCandidate</c> <c>ForeignAudioPick.Slug</c>'in '_' kolu, bes kardesi adiyla okunuyor.
    /// Kumeyi bir satir kuculten WebP bit hizi notu: <c>ConversionArguments.Notes</c>
    /// <c>plan.QualityMode == ConversionQualityMode.Bitrate</c> diye soruyor, uye artik adiyla
    /// okunuyor ve pimden dustu; yukarida ona "ayni kalip" diye yapilan atif o gunun halidir.
    /// Kumeyi 35'ten 36'ya cikaran Paket 2b, kamera arka plani: <c>WebcamBackground.Keep</c>
    /// <c>RecorderArguments.WebcamKey</c> ve <c>RecorderView.BackgroundKey</c>'de '_' kolu, iki kardesi adiyla okunuyor.
    /// Kumeyi iki satir buyuten olcerek arama (later 141): kiskac cekirdegi tools/VidShrink.Ab'den Core'a
    /// tasindi, <c>TargetStepKind.Bisect</c> ve <c>.Multiplicative</c> uretimde yalniz Exhausted'in else'i olarak okunuyor.
    /// T165 turunda kume 31'den 51'e cikmisti. Bundan onceki degisim T150 tur 2'deydi: sifir
    /// tuketici 27'den 26'ya, kume 32 satirdan 31'e inmisti. O turda cikan uye
    /// <c>EncoderProbeState.NotWorking</c>:
    /// T139 <c>src/VidShrink.Ffmpeg/PerformanceProbe.cs:97</c> satirini yazdi
    /// (<c>2caff96</c> ekledi, <c>cf009f0</c> cagriyi <c>KnownState</c> olarak yeniden adlandirdi)
    /// ve satir <c>main</c>e <c>5df0a98</c> birlesmesiyle geldi. Satir
    /// <c>if (availability.KnownState(candidate) != EncoderProbeState.NotWorking) return candidate;</c>
    /// olcunun <c>esitlik-sag</c> kuralina dusuyor: uye artik dokuz yerde uretilip bir yerde
    /// tuketiliyor, sifir uretim tuketicisi degil. Pimden dusuruldu, uye dusurulmedi.
    /// Kumeyi bir satir kuculten DZA-85 kap ici iz isleri: <c>Remux.TracksOf</c> <c>stream.Kind != StreamKind.Data</c>
    /// diye soruyor, <c>StreamKind.Data</c> adiyla okunuyor ve pimden dustu (olcunun kendi ciktisindan).
    /// Kumeyi bir satir buyuten cizim murekkebi (later 42, 18 Ekim 2026): <c>SketchInk.Ember</c>
    /// <c>SketchCanvas.BrushKey</c>'in '_' kolu, uc kardesi adiyla okunuyor.
    /// </para>
    /// </summary>
    private static readonly PinnedFinding[] Pinned =
    {
        new("RecorderWizardAudio.Silent", "yalniz-disarida", Legitimate,
            "Sihirbazin ses sorusunun dorduncu karesi. RecorderView.Sihirbaz.cs:187 secilen karenin sirasini (RecorderWizardAudio)_wizardPicks[1] diye ture ceviriyor; RecorderWizard.cs:65-66 yalniz mikrofon ve sistem kollarini adiyla soruyor, Silent ikisinin de disinda kalan kol."),
        new("RecorderWizardContent.General", "yalniz-disarida", Legitimate,
            "Sihirbazin icerik sorusunun son karesi. RecorderView.Sihirbaz.cs:186 siradan ture ceviriyor; RecorderWizard.cs MaxFps ve kalite switch'leri Game ile Lesson'i adiyla yazip gerisini '_' koluna birakiyor."),
        new("RecorderWizardContent.Meeting", "yalniz-disarida", Legitimate,
            "Sihirbazin icerik sorusunun ucuncu karesi; General ile ayni yoldan uretilip ayni '_' kolunda tuketiliyor."),
        new("ArchitectureOutcome.Assumed", "varsayilan-kol", Legitimate,
            "Iki uyeli turun olumsuz kolu. VidShrinkPlayer-Setup.exe motoru (SetupRunner.RuntimeIdentifier) Read kolunu soruyor; Assumed o kosulun else'i ve kullaniciya varsayim mesajini orada yaziyor. Bicim bu yuzden hic-okunmayan-tur'den varsayilan-kol'a dondu; Read satirinin pimde isi kalmadi."),
        new("FillPolicy.QualityCeiling", "varsayilan-kol", Legitimate,
            "Iki degerli siyasetin olumsuz kolu. Uc okuyan da (PlanCalculator.cs:342, MainWindow.axaml.cs:2284, EncodeRunner.cs:140) 'fillPolicy == FillPolicy.FillTarget' soruyor; tavan kolu o kosulun else'i."),
        new("PreviewQuality.Yaklasik", "varsayilan-kol", Legitimate,
            "Rozet sayiyi tasiyan her kolu ayni yazar (PanelHost.RozetMetni: 'Crf is { } crf' => 'CRF x'); Kesin ile Yaklasik'i ayirmak kullanicinin 09-07 kararina aykiri olurdu. Adiyla sorulan tek uye sayi uretemeyen Desteklenmiyor. Olcum docs/olcumler/k8-onizleme-rozeti-2026-09-19.md."),
        new("QualityTargetBound.Matched", "varsayilan-kol", Legitimate,
            "Hedefe varildi demek; arayuz yalniz sapmalari yaziyor (MainWindow.axaml.cs:2517-2519: BelowFloor, AboveSourceCeiling, '_ => \"\"'). Varildiginda gosterilecek bir cumle yok, o yuzden okuyan da yok."),
        new("QueueStartMode.At", "yalniz-disarida", Legitimate,
            "Zamanlamanin iki kipinin olumsuz kolu. ShrinkJobWindow.Zamanlama.cs secim kutusunun sirasini (QueueStartMode)SelectedIndex diye ture ceviriyor; QueueSchedule.Resolve yalniz After'i adiyla soruyor, saat kipi onun else'i."),
        new("RecorderFrameRateMode.Auto", "varsayilan-kol", Legitimate,
            "Kare hizi kipinin varsayilani. RecorderArguments.Build yalniz Constant ve Variable'i soruyor ve -fps_mode yaziyor; Auto o kosulun else'i, ffmpeg'in kendi kararina birakir. Ayri bir dal argumansiz bir kol olurdu."),
        new("RecordingImpact.HardwareOffload", "varsayilan-kol", Legitimate,
            "PerformanceReportText.cs:22-26 mansetin Impact uzerinden kurulmadigini olcumle yaziyor: makine mesgulken Impact yazilim dalina kayiyor, dogru bilgi bulgularda. Alan raporda tasiniyor, karar vermiyor."),
        new("RecordingImpact.SoftwareHeavyLoad", "varsayilan-kol", Legitimate,
            "Ayni olcum: Impact karar alani degil, rapor alani. PerformanceReportText mansetini PerformanceFindingCode uzerinden kuruyor."),
        new("RecordingImpact.SoftwareLightLoad", "varsayilan-kol", Legitimate,
            "Ayni olcum: Impact karar alani degil, rapor alani. PerformanceReportText mansetini PerformanceFindingCode uzerinden kuruyor."),
        new("ShareFailure.FileTooLarge", "varsayilan-kol", Legitimate,
            "K8 borcu 5 olculdu: ayrim enum uzerinden degil ShareDiagnosis.Key uzerinden kullaniciya ulasiyor (11 uyeye karsi 22 anahtar, hepsi 42 dilde pimli). Enum'un tasidigi karar yeniden deneme: ShareRetry.IsRetryable RateLimited/NetworkFailure/ServiceError'i adiyla soruyor, bu uye o sorunun olumsuz kolu. Tavani asan dosya yeniden denemekle gecmez; onun kolu SuggestedTargetId ile 'su hedefle dene' dugmesine gidiyor. PaylasimTekrarDenemeTests.KalanUyelerHicbirAdimdaYenidenDenenmiyor kolu pimliyor; kumeyi genisletmek kirmizi veriyor (docs/olcumler/k8-paylasim-tekrar-2026-09-19.md)."),
        new("ShareFailure.FileUnreadable", "varsayilan-kol", Legitimate,
            "K8 borcu 5 olculdu: ayrim enum uzerinden degil ShareDiagnosis.Key uzerinden kullaniciya ulasiyor (11 uyeye karsi 22 anahtar, hepsi 42 dilde pimli). Enum'un tasidigi karar yeniden deneme: ShareRetry.IsRetryable RateLimited/NetworkFailure/ServiceError'i adiyla soruyor, bu uye o sorunun olumsuz kolu. Okunamayan dosya ikinci denemede de okunmaz. PaylasimTekrarDenemeTests.KalanUyelerHicbirAdimdaYenidenDenenmiyor kolu pimliyor; kumeyi genisletmek kirmizi veriyor (docs/olcumler/k8-paylasim-tekrar-2026-09-19.md)."),
        new("ShareFailure.LocalDiskFull", "varsayilan-kol", Legitimate,
            "K8 borcu 5 olculdu: ayrim enum uzerinden degil ShareDiagnosis.Key uzerinden kullaniciya ulasiyor (11 uyeye karsi 22 anahtar, hepsi 42 dilde pimli). Enum'un tasidigi karar yeniden deneme: ShareRetry.IsRetryable RateLimited/NetworkFailure/ServiceError'i adiyla soruyor, bu uye o sorunun olumsuz kolu. Disk dolu kaldigi surece deneme ayni yere duser. PaylasimTekrarDenemeTests.KalanUyelerHicbirAdimdaYenidenDenenmiyor kolu pimliyor; kumeyi genisletmek kirmizi veriyor (docs/olcumler/k8-paylasim-tekrar-2026-09-19.md)."),
        new("ShareFailure.NotAuthorized", "varsayilan-kol", Legitimate,
            "K8 borcu 5 olculdu: ayrim enum uzerinden degil ShareDiagnosis.Key uzerinden kullaniciya ulasiyor (11 uyeye karsi 22 anahtar, hepsi 42 dilde pimli). Enum'un tasidigi karar yeniden deneme: ShareRetry.IsRetryable RateLimited/NetworkFailure/ServiceError'i adiyla soruyor, bu uye o sorunun olumsuz kolu. Jeton yanlissa ya da icerik engellendiyse tekrar gondermek ayni yaniti alir. PaylasimTekrarDenemeTests.KalanUyelerHicbirAdimdaYenidenDenenmiyor kolu pimliyor; kumeyi genisletmek kirmizi veriyor (docs/olcumler/k8-paylasim-tekrar-2026-09-19.md)."),
        new("ShareFailure.QuotaExceeded", "varsayilan-kol", Legitimate,
            "K8 borcu 5 olculdu: ayrim enum uzerinden degil ShareDiagnosis.Key uzerinden kullaniciya ulasiyor (11 uyeye karsi 22 anahtar, hepsi 42 dilde pimli). Enum'un tasidigi karar yeniden deneme: ShareRetry.IsRetryable RateLimited/NetworkFailure/ServiceError'i adiyla soruyor, bu uye o sorunun olumsuz kolu. Kota doldu; bekleme suresi sunucudan gelmiyor, yeniden deneme onerilmiyor. PaylasimTekrarDenemeTests.KalanUyelerHicbirAdimdaYenidenDenenmiyor kolu pimliyor; kumeyi genisletmek kirmizi veriyor (docs/olcumler/k8-paylasim-tekrar-2026-09-19.md)."),
        new("SketchInk.Ember", "varsayilan-kol", Legitimate,
            "Cizim murekkebinin varsayilani ve paletin kayit rengi. SketchCanvas.BrushKey uc kardesi adiyla soruyor (NeonBlue, NeonPink, NeonSuccess), Ember '_' kolu ve NeonEmber'a cikiyor; arac panelinin ilk renk dugmesi onu uretiyor (later 42, 18 Ekim 2026)."),
        new("SpeedMode.Quality", "varsayilan-kol", Legitimate,
            "Iki degerli kipin olumsuz kolu ve varsayilani. On okuma yerinin hepsi 'speed == SpeedMode.Fast' kalibinda soruyor (dokuzu ==, CalibrationProbe.cs:148 !=); Quality o kosulun else'i."),
        new("StreamNote.LosslessAudioNotPassedThrough", "varsayilan-kol", Legitimate,
            "Plan notlarinin son kolu. PlanCalculator.AddStreamNotes yedi notu adiyla yaziyor, TrueHD/DTS cumlesi '_' kolunda; ayri bir kol ayni cumleyi verirdi."),
        new("TargetStepKind.Bisect", "varsayilan-kol", Legitimate,
            "Kiskac adiminin turu. BracketSearch.Next onu uretiyor; uretimdeki iki okuyucu (MeasuredQualitySearch, tools/VidShrink.Ab AbRunner) yalniz Exhausted'i adiyla soruyor, Bisect ile Multiplicative o kosulun else'i ve ayni sekilde ilerliyor. Ayrimi AbTests TargetSearch adimlarinda adiyla pimliyor (later 141, 20 Ekim 2026)."),
        new("TargetStepKind.Multiplicative", "varsayilan-kol", Legitimate,
            "Kiskac adiminin turu. BracketSearch.Next onu uretiyor; uretimdeki iki okuyucu (MeasuredQualitySearch, tools/VidShrink.Ab AbRunner) yalniz Exhausted'i adiyla soruyor, Bisect ile Multiplicative o kosulun else'i ve ayni sekilde ilerliyor. Ayrimi AbTests TargetSearch adimlarinda adiyla pimliyor (later 141, 20 Ekim 2026)."),
        new("TrackAction.Encode", "varsayilan-kol", Legitimate,
            "Iki degerli iz eyleminin varsayilani. Argumanlar 'action == TrackAction.Copy' diye soruyor; Encode o kosulun else'i."),
        new("TransitionKind.Dissolve", "varsayilan-kol", Legitimate,
            "Gecis turunun varsayilani. ClipTransition.XfadeName ve Key Wipe, Slide ve Iris'i adiyla yazip '_' koluna erimeyi (fade, dissolve) veriyor; ayri bir kol ayni degeri verirdi. Arayuz ve FromKey Dissolve'u adiyla da yaziyor."),
        new("WebcamBackground.Keep", "varsayilan-kol", Legitimate,
            "Kamera arka planinin varsayilani. RecorderArguments ve RecorderView.BackgroundKey Static ile Green'i adiyla yazip '_' koluna dokunulmamis goruntuyu veriyor; ayri bir kol ayni degeri verirdi."),
        new("WebcamCorner.BottomRight", "varsayilan-kol", Legitimate,
            "Kamera kosesinin varsayilani. RecorderArguments.WebcamPosition uc koseyi adlandirip '_' koluna sag-alti yaziyor; ayri bir kol ayni degeri verirdi. EKB-P5'ten beri arayuz koseyi yazmiyor (yer orandan gelir); kose yalniz orani olmayan istegin eski yolunda ve eski ayarin gocunde okunuyor."),
        new("WebcamShape.Rectangle", "varsayilan-kol", Legitimate,
            "Kamera biciminin varsayilani. RecorderArguments.WebcamMask, RecorderView.ShapeKey ve RecorderRegionEditor.ShowCamera Rounded ile Circle'i adiyla yazip '_' koluna maskesiz duz kutuyu veriyor; ayri bir kol ayni degeri verirdi."),
        new("WindowBiasSource.None", "varsayilan-kol", Legitimate,
            "Pencere sapmasinin 'kaynak yok' hali. ComplexityProfile.cs:128-132 Scan ve Packets'i adlandirip '_ => MeasuredBand' diyor; None olculmemis bandin ta kendisi, ayri bir kol ayni degeri verirdi."),
        new("FfmpegArguments.SceneMapRuleOfRecord", "yalniz-disarida", Legitimate,
            "K8 borcu 12 kapandi: uretimde sifir gorunum kusur degil sartin kendisi. Bu alan uretimin varsayilan kuralinin (ThresholdRule.Measured) altin kopyasi; Az_bolme_duzeltmesi_olculdugu_kuralda_kalir ikisinin kesim listesini karsilastiriyor. Uretime indirilse ya da Measured'dan okusa olcu sabiti kendisiyle karsilastirir ve kural kaysa bile hep yesil kalirdi - kayit ancak olculenden bagimsiz durdugu surece kayittir. Bagimsizligin yuk tasidigi olculdu (docs/olcumler/k8-kayitli-kural-2026-09-19.md): Measured'in Slope'u kaydirilinca kayit pimi kiziriyor, kayit Measured'dan okuyacak hale getirilince ayni kaydirmada o pim susuyor. Kayma yine de gorunur kaliyor - SceneMapTests.TuretilenEsik_KiskacHerIkiUctaBaglar ikinci bir bagimsiz olcu - ama susan tam da bu alani ayakta tutan pimdir."),
        new("AudioCodecChoice.Aac", "varsayilan-kol", Legitimate,
            "PlanCalculator.PickAudioCodec switchinin varsayilan girisi: Ac3 ve Eac3 adiyla yaziliyor, Aac ile Auto ayni aac kolunu calistiriyor. Motordaki ayrim Auto uzerinden: PlanCalculator ExplicitAudioCodec bayragini AudioCodec != Auto ile kuruyor, Aac adiyla anilmiyor."),
        new("AudioSourceRole.SystemAudio", "varsayilan-kol", Legitimate,
            "Iki degerli rolun olumsuz kolu. 8d ses girdisini motora baglayip secim yuzeyini acinca kardes uye tuketiciye kavustu: RecorderView.Ses.cs:62 'role == AudioSourceRole.Microphone ? CmbMicrophone : CmbSystemAudio' diye soruyor, sistem sesi o kosulun else'i. Bicim bu yuzden hic-okunmayan-tur'den varsayilan-kol'a dondu; sistem sesini ayrica adlandirmak ayni kutuyu iki yere yazardi."),
        new("PresetKind.General", "varsayilan-kol", Legitimate,
            "K8 borcu 6 kapandi: CliApp.ProfilListesi dort turu bir tablodan gezip her birini OfKind ile suzuyor, uye tabloda adiyla yaziliyor. Adiyla karsilastiran kol yalniz User'da (kullanici profilleri dosyadan gelir, kutuphaneden degil); geri kalan uc uye dongu degiskeniyle tuketiliyor, o yuzden bicim borc degil varsayilan-kol. Ayrica adlandirmak ayni tabloyu iki kez yazardi."),
        new("PresetKind.Platform", "varsayilan-kol", Legitimate,
            "Ayni tablonun ikinci satiri; gerekcesi PresetKind.General ile ayni."),
        new("PresetKind.Device", "varsayilan-kol", Legitimate,
            "Ayni tablonun ucuncu satiri; gerekcesi PresetKind.General ile ayni."),
        new("PresetSourceStatus.Code", "varsayilan-kol", Legitimate,
            "Iki degerli kaynak durumunun olumsuz kolu. PresetLibrary.Validate 'Status == PresetSourceStatus.Official' diye sorup resmi kaynaga adres sartini koyuyor; Code o kosulun else'i, adresi olmayabilir."),
        new("EditAudioKind.Narration", "varsayilan-kol", Legitimate,
            "Iki degerli A3 parca turunun ikinci kolu. EditorView.Ses.cs seslendirme kaydini bu uyeyle A3e koyuyor; EditProject yalniz Detached disini kind alanina yaziyor ve okurken Detached disinda kalani ayristirilan addan aliyor. Teslim ve cizelge iki turu ayni yoldan karistiriyor, ayrica adlandirmak ayni dali ikiye bolerdi."),
        new("EncoderPathOverride.Software", "varsayilan-kol", Legitimate,
            "Uc degerli turun orta uyesi; motor yolu 'Auto mu degil mi' ve 'Hardware mi' diye iki adimda soruyor (PlanCalculator.cs:271 kapiyi acar, :274 wantsHardware = EncoderPath == Hardware). Software ikinci sorunun else'i, o yuzden okuma tarafinda ada gerek kalmiyor; ayrica adlandirmak ayni dali ikiye bolerdi. T163 (64125dc) uretim tarafina tek uretici ekledi: MainWindow.axaml.cs:1005, gelismis ayarlar acilir kutusunun ikinci satiri kullanicinin secimini bu uyeye ceviriyor. Bicim o yuzden yalniz-disarida'dan varsayilan-kol'a dondu: uye artik uretimde uretiliyor ama hala hicbir kol onu adiyla tuketmiyor. Islevsel olarak ulasildigi asagidaki TheSoftwareEncoderPathIsReachedWithoutBeingNamed olcusuyle gosteriliyor: ayni girdide Auto donanim, Software yazilim, Hardware donanim kodegi veriyor ve uc sonuc da birbirinden farkli."),
        new("ForeignAudioOutcome.NoCandidate", "varsayilan-kol", Legitimate,
            "Yabanci ses aramasinin 'seyrek iz yok' hali. ForeignAudioPick.Slug bes sonucu adiyla yazip '_' koluna 'no-candidate' veriyor (StreamNotes.Slug ile ayni kalip); CLI sonucu yalniz Slug uzerinden okuyor, ayri bir kol ayni degeri verirdi."),
        new("HdrCodecOutcome.Unchanged", "varsayilan-kol", Legitimate,
            "HDR kodek gecisinin 'degismedi' hali ve varsayilani. RecorderView.CaptureNotice NoHevc ile SwitchedToHevc'i adiyla sorup kendi bildirimini veriyor; Unchanged iki kosulun da else'i, bildirim siradaki kola kalir. Ayri bir kol ayni sonucu verirdi."),
        new("KeyframeEase.Linear", "varsayilan-kol", Legitimate,
            "Anahtar kare gecisinin varsayilani. ClipKeyframes.Shape ve ShapeExpression EaseIn, EaseOut ve EaseInOut'u adiyla sorup egrisini yaziyor; Linear iki switch'in de '_' kolu, duz ara deger. Ayri bir kol ayni ifadeyi verirdi."),
        new("MergeDecision.AudioTrack", "varsayilan-kol", Legitimate, MergeReason),
        new("MergeDecision.CutOffKeyframe", "varsayilan-kol", Legitimate, MergeReason),
        new("MergeDecision.Edits", "varsayilan-kol", Legitimate, MergeReason),
        new("MergeDecision.FullRequested", "varsayilan-kol", Legitimate, MergeReason),
        new("MergeDecision.Incompatible", "varsayilan-kol", Legitimate, MergeReason),
        new("MergeDecision.NoKeyframes", "varsayilan-kol", Legitimate, MergeReason),
        new("MergeDecision.Settings", "varsayilan-kol", Legitimate, MergeReason),
        new("MergeMismatch.AudioCodec", "varsayilan-kol", Legitimate, MismatchReason),
        new("MergeMismatch.AudioPresence", "varsayilan-kol", Legitimate, MismatchReason),
        new("MergeMismatch.Channels", "varsayilan-kol", Legitimate, MismatchReason),
        new("MergeMismatch.Extradata", "varsayilan-kol", Legitimate, MismatchReason),
        new("MergeMismatch.FrameRate", "varsayilan-kol", Legitimate, MismatchReason),
        new("MergeMismatch.PixelAspect", "varsayilan-kol", Legitimate, MismatchReason),
        new("MergeMismatch.PixelFormat", "varsayilan-kol", Legitimate, MismatchReason),
        new("MergeMismatch.Resolution", "varsayilan-kol", Legitimate, MismatchReason),
        new("MergeMismatch.SampleRate", "varsayilan-kol", Legitimate, MismatchReason),
        new("MergeMismatch.StreamLayout", "varsayilan-kol", Legitimate, MismatchReason),
        new("MergeMismatch.TimeBase", "varsayilan-kol", Legitimate, MismatchReason),
        new("MergeMismatch.Unsupported", "varsayilan-kol", Legitimate, MismatchReason),
        new("MergeMismatch.VideoCodec", "varsayilan-kol", Legitimate, MismatchReason),
        new("MergeMismatch.VideoProfile", "varsayilan-kol", Legitimate, MismatchReason)
    };

    private readonly ITestOutputHelper _output;

    public OluUyeTests(ITestOutputHelper output) => _output = output;

    /// <summary>
    /// K3'un pimi. Kume yansimayla turden cikiyor, bu test cikani <see cref="Pinned"/> ile
    /// karsilastiriyor. Uretimde yeni bir sifir tuketicili uye acilirsa fazla satir,
    /// var olan birine gercek bir tuketici gelirse eksik satir cikar; iki mutasyon da kirmizi.
    /// </summary>
    [Fact]
    public void TheZeroConsumerSetIsThePinnedSet()
    {
        var found = MemberScan.Scan()
            .Where(v => v.Flagged)
            .Select(v => $"{v.Member}  {v.Shape}")
            .OrderBy(s => s, StringComparer.Ordinal)
            .ToList();

        var expected = Pinned
            .Select(p => $"{p.Member}  {p.Shape}")
            .OrderBy(s => s, StringComparer.Ordinal)
            .ToList();

        foreach (var line in found) _output.WriteLine(line);

        Assert.Equal(expected, found);
    }

    /// <summary>
    /// Kod borcu 1-2'nin kapanisi. Tarama <c>Tur.Uye</c> gorunumu ariyordu, oysa bir alan kendi
    /// sinifinin icinden nitelenmeden okunur: <c>Timeout = ManifestTimeout</c>. Uc pim bu kor
    /// noktayi gerekce satirinda itiraf ediyordu — yani duzenek yanlis bir iddiayi pimliyordu.
    ///
    /// Olcu, uc alanin da artik nitelenmemis okumasinin gorundugunu ve okumanin bildirim
    /// satirindan gelmedigini sayar. Tarayicinin kor olmadigi, bildirimin kendisinin okuma
    /// sayilmadigiyla birlikte pimli: sayilsaydi her alan kendiliginden tuketilmis olurdu.
    /// </summary>
    /// <summary>
    /// Ayni kor noktanin ozellik tarayicisindaki hali (kod borcu 13). <c>IdetCounts.Total</c>
    /// dort kolonu nitelenmeden topluyor; karar kurali <c>Total</c>'i okudugu icin progressive
    /// ve undetermined kolonlari da karara giriyordu, oysa pim "hic gorunmuyor" diyordu.
    /// Bildirim satiri okuma sayilmamali: sayilsaydi her ozellik kendiliginden tuketilmis
    /// olurdu — konumlu kayit basligindaki <c>int Progressive</c> tam olarak o tuzaktir.
    /// </summary>
    [Fact]
    public void OzellikteNitelenmemisOkumaGoruluyor()
    {
        var hepsi = OzellikScan.Scan().ToDictionary(v => v.Member.ToString(), StringComparer.Ordinal);

        foreach (var ad in new[] { "IdetCounts.Progressive", "IdetCounts.Undetermined" })
        {
            var hukum = hepsi[ad];
            Assert.Contains(hukum.Uses, u => u.Rule == "nitelenmemis-okuma");
            Assert.False(hukum.Flagged, $"{ad} hala isaretli: {hukum.Shape}");
        }

        Assert.Single(hepsi["IdetCounts.Progressive"].Uses, u => u.Rule == "nitelenmemis-okuma");
        Assert.True(hepsi["WatchFileStamp.LastWriteUtc"].Flagged,
            "Kalan kor nokta kapandiysa satiri pimden dusur: record struct esitligi hala gorulmuyordu.");
    }

    /// <summary>
    /// Nitelenmemis okumanin gorulup gorulmedigi: satir numaralari kaynagin kendisinden
    /// pimleniyor.
    ///
    /// <para><b>19 Eylul 2026:</b> baslik tarama turu <c>UpdateCheck.cs</c>ye bir satir
    /// kaydirdi (205 -> 206, 1645 -> 1646). Deger degismedi, yeri degisti.</para>
    ///
    /// <para><b>25 Eylul 2026:</b> sahne muhru <c>UpdateStage.FindMismatch</c>e bes satir
    /// ekledi (1646 -> 1651). Deger degismedi, yeri degisti.</para>
    ///
    /// <para><b>26 Eylul 2026:</b> kapanista guncelleme <c>UpdateCheck.cs</c>ye on iki satir
    /// ekledi (1651 -> 1663). Deger degismedi, yeri degisti.</para>
    /// <para><b>26 Eylul 2026:</b> eski ayar dosyasinin tek seferlik otomatik guncelleme gocu <c>UpdateCheck.cs</c>ye
    /// on dort satir ekledi (1663 -> 1677). Deger degismedi, yeri degisti.</para>
    /// <para><b>27 Eylul 2026:</b> tek guncelleme paketinin iki ad yardimcisi <c>UpdateCheck.cs</c>ye
    /// dort satir ekledi (206 -> 210, 1677 -> 1681). Deger degismedi, yeri degisti.</para>
    /// <para><b>14 Ekim 2026:</b> donanim kodlayicilari (DON-P1) <c>UpdateCheck.cs</c>ye
    /// sekiz satir ekledi (1681 -> 1689). Deger degismedi, yeri degisti.</para>
    /// <para><b>15 Ekim 2026:</b> tasinabilir kip (AYR-P8) <c>CanSelfUpdateAt</c> ile dort satir ekledi, ayar
    /// yolunu <c>PortableMode</c>a tasiyip uc satir sildi (210 -> 214, 1689 -> 1690). Deger degismedi, yeri degisti.</para>
    /// <para><b>16 Ekim 2026:</b> <c>UpdateSettings.Save</c> bilinmeyen anahtarlari korumak icin <c>System.Text.Json.Nodes</c>
    /// using satiri ve birlestiren yazim ekledi (214 -> 215, 1690 -> 1717). Deger degismedi, yeri degisti. 2026-10-17: macOS varsayilani ve hazirlik sagligi UpdateSettings ile MacUpdate govdesine satir ekledi (1717 -> 1757).</para>
    /// </summary>
    [Fact]
    public void NitelenmemisOkumaGoruluyor()
    {
        var hepsi = MemberScan.Scan().ToDictionary(v => v.Member.ToString(), StringComparer.Ordinal);

        foreach (var (ad, dosya, satir) in new[]
                 {
                     ("UpdateCheck.ManifestTimeout", "src/VidShrink.Core/UpdateCheck.cs", 215),
                     ("MacUpdate.DownloadTimeout", "src/VidShrink.Core/UpdateCheck.cs", 1757),
                     ("DeveloperUnlock.Window", "src/VidShrink.Core/DeveloperUnlock.cs", 22)
                 })
        {
            var hukum = hepsi[ad];
            var okuma = Assert.Single(hukum.Uses, u => u.Rule == "nitelenmemis-okuma");

            Assert.Equal(dosya, okuma.File);
            Assert.Equal(satir, okuma.Line);
            Assert.True(okuma.Consumer);
            Assert.False(hukum.Flagged, $"{ad} hala isaretli: {hukum.Shape}");
        }

        Assert.DoesNotContain(
            hepsi["UpdateCheck.ManifestTimeout"].Uses,
            u => u.Text.Contains("static readonly", StringComparison.Ordinal));
    }

    /// <summary>
    /// Ozellik olcusunun zarfi: kume 1003 ozellikten cikiyor, bugun 103'si isaretli. Bu liste
    /// ad + bicim tasir, gerekce tasimaz — gerekce zorunlulugu <see cref="OzellikBorclari"/>
    /// satirlarinda, yani A1'in actigi yuzeyde. Yeni bir olu ozellik acilirsa ya da var olan
    /// birine uretimde okuyucu gelirse burasi kirmizi olur.
    ///
    /// Kod borcu 13'un kapanisi: tarama eskiden yalniz <c>.Uye</c> gorunumunu ariyordu, oysa
    /// bir ozellik kendi turunun icinden nitelenmeden okunur (<c>Total =&gt; Tff + Bff +
    /// Progressive + Undetermined</c>). Elli satir bu yuzden "olu" diye pimliydi; altisi elle
    /// dogrulandi, hepsi gercekten okunuyordu. Tarama artik turu bildiren dosyada ciplak adi
    /// da ariyor; bildirim (<c>int Progressive</c>) ve yazma konumu okuma sayilmiyor.
    ///
    /// Olcunun kalan kor noktasi: tarama ad esliyor, tur esliyemiyor. Bir baska turun ayni
    /// adli uyesi uretimde okununca olu uye canli gorunuyor — RecordProgress.Captured bu yuzden
    /// listeden dustu, uretimde okunan Pointer.Captured'di. Satiri silmeden once okuyanin
    /// gercekten o tur oldugunu dogrula. RemoteZip.Paths de ayni yoldan dustu: OYB-P7 ile
    /// ForwardedRequest.Paths uretimde okunuyor, RemoteZip.Paths hala okunmuyor. QualityScore.Ssim
    /// later 122 ile dustu: OutputQualityCheck SSIM kolunda uretimde okuyor. ShareLink.TargetId 18 Ekim 2026 (later 72, EKB-27) ile dustu: ShareSession.DeleteAsync kaydedicinin Sil dugmesinde baglantinin hedefini ondan buluyor. Kosum (18 Ekim 2026): 1643 ozellik, 68 isaretli.
    /// later 69 ile dustu: UnknownCaptureDeviceException.DeviceName kamera hata metninde okunuyor.
    /// later 141 ile iki satir girdi: QualitySearchResult.Converged ve .Deviation olcerek aramanin raporu, okuyanlari tools/VidShrink.Ab ara komutu ve testler.
    /// </summary>
    private static readonly string[] PinnedOzellik =
    {
        "AppliedUpdateNotice.IsPending  yalniz-disarida",
        "AudioCaptureDevice.Alternative  yalniz-disarida",
        "ComparisonFrameRequest.Realtime  hic-gorunmeyen",
        "ComparisonSourceStatus.FeedFps  hic-gorunmeyen",
        "ComparisonSourceStatus.PoolAllocations  hic-gorunmeyen",
        "ComparisonSourceStatus.ReadErrors  yalniz-disarida",
        "ComplexityProfile.EstimateBand  yalniz-disarida",
        "ComplexityProfile.QualityMeasured  yalniz-disarida",
        "EdlPreview.Document  yalniz-disarida",
        "EncodeAttempt.MeasuredEfficiency  yalniz-disarida",
        "EncodePlan.BitrateBias  hic-okunmayan-tur",
        "EncodePlan.SuggestedCrop  hic-okunmayan-tur",
        "EncodeResult.DroppedAnOption  yalniz-disarida",
        "EncoderCost.ReportedCpuParallelism  hic-gorunmeyen",
        "FfmpegRun.DroppedAnOption  yalniz-disarida",
        "FramePool.Rented  hic-gorunmeyen",
        "HardwareVerdict.HeadroomRatio  yalniz-disarida",
        "KeyframeRange.FromSceneMap  yalniz-disarida",
        "LauncherSkew.Mismatched  hic-gorunmeyen",
        "LayoutScoreParts.Hysteresis  yalniz-disarida",
        "LayoutScoreParts.Provided  yalniz-disarida",
        "LayoutScoreParts.Required  yalniz-disarida",
        "PerformanceCheckResult.CpuAccountingTrustworthy  yalniz-disarida",
        "PerformanceCheckResult.HardwareMeasured  yalniz-disarida",
        "PerformanceCheckResult.Impact  yalniz-disarida",
        "PerformanceCheckResult.SoftwareMeasured  yalniz-disarida",
        "PlaybackFrame.RightPresentation  yalniz-disarida",
        "PlaybackFrame.SplitX  yalniz-disarida",
        "PresetSource.Checked  yalniz-disarida",
        "PresignedUploadProvider.VisitorToken  hic-gorunmeyen",
        "PreviewSegment.WasClamped  yalniz-disarida",
        "ProbeResult.HasQuality  yalniz-disarida",
        "QualityAnchor.Points  hic-gorunmeyen",
        "QualityAnchor.SpreadHalvings  hic-gorunmeyen",
        "QualityLevel.SlopeMeasured  yalniz-disarida",
        "QualityMeasurementFailedException.PartialScore  yalniz-disarida",
        "QualityScore.ColorNormalization  yalniz-disarida",
        "QualityScore.TonemappedReference  yalniz-disarida",
        "QualityScore.Xpsnr  yalniz-disarida",
        "QualitySearchResult.Converged  yalniz-disarida",
        "QualitySearchResult.Deviation  yalniz-disarida",
        "QualityTargetResult.Evaluations  yalniz-disarida",
        "QualityTargetResult.QualityError  yalniz-disarida",
        "RecordResult.DroppedAnOption  yalniz-disarida",
        "RecordResult.WasSplit  hic-gorunmeyen",
        "RecorderMachine.CpuCores  hic-gorunmeyen",
        "RecorderSession.SegmentCount  hic-gorunmeyen",
        "ReleaseManifest.Built  yalniz-disarida",
        "Scene.Complexity  yalniz-disarida",
        "SceneMap.Rule  yalniz-disarida",
        "SceneMap.Threshold  yalniz-disarida",
        "SetupResult.FfmpegDownloaded  yalniz-disarida",
        "SetupResult.LibMpvReused  yalniz-disarida",
        "SetupResult.ModernMenu  hic-gorunmeyen",
        "ShareLink.SharedAt  hic-gorunmeyen",
        "ShareTarget.HasFixedRetention  yalniz-disarida",
        "ShareTarget.PlaysInBrowser  yalniz-disarida",
        "ShrinkRequestQueue.PipeName  yalniz-disarida",
        "SizeEstimate.SpreadRatio  hic-gorunmeyen",
        "StrategyAdvice.SuggestedCodec  yalniz-disarida",
        "StrategyAdvice.SuggestedPreference  yalniz-disarida",
        "SubtitleTrack.Image  hic-gorunmeyen",
        "TimeEstimate.ExpectedSeconds  yalniz-disarida",
        "TimeEstimate.HighSeconds  yalniz-disarida",
        "TimeEstimate.LowSeconds  yalniz-disarida",
        "TrimOutcome.Rounds  yalniz-disarida",
        "WatchEntry.ProcessedUtc  yalniz-disarida",
        "WatchFileStamp.LastWriteUtc  yalniz-disarida"
    };

    /// <summary>
    /// K8'in olu yuzeyi: kirpma yoklamasi motorda hazir, kullaniciya teslim edilmedi.
    /// Her satir borc, cunku dusurmek de baglamak da C1'in (arayuz) isi.
    /// </summary>
    private static readonly PinnedFinding[] OzellikBorclari =
    {
        new("EncodePlan.SuggestedCrop", "hic-okunmayan-tur", Debt,
            "K8: PlanCalculator oneriyi plana yaziyor, uretimde okuyan yok. Tek tik kirpma dugmesi C1'de; motor hazir, kullanici yolu yok. Oneri ile uygulamayi VideoFilterChainTests ayri ayri okuyor."),
        new("EdlPreview.Document", "yalniz-disarida", Debt,
            "K19 D2: edl:// onizlemenin dosya bicimi (# mpv EDL v0 basligi). D2 motora Uri ile veriyor; .edl dosyasina yazan yol D3'te. Bugun yalniz DuzenleyiciEdlTests okuyor."),
        new("WatchEntry.ProcessedUtc", "yalniz-disarida", Debt,
            "A3: izle durumunun zaman damgasi. Uretim yaziyor, okuyan kod yok cunku teslim yolu JSON: WatchFolder.Serialize alani .vidshrink-izle.json'a koyuyor, kullanici ve destek oradan okuyor. Tarama serilestirmeyi gormuyor; degerin gercekten yazildigini WatchFolderTests okuyor."),
        new("WatchFileStamp.LastWriteUtc", "yalniz-disarida", Debt,
            "A3: kararlilik olcusunun zaman kolonu. record struct esitligiyle okunuyor (iki ardisik taramanin damgasi ==  ile kiyaslaniyor), nokta ile erisim uretimde yok; olcunun bilinen kor noktasi. Kolonun gercek degerini WatchFolderTests Stat uzerinden pimliyor.")
    };

    /// <summary>
    /// K3'un ikinci olcusu: ozellik yuzeyi. Enum taramasi K8'in olu yuzeyini goremiyordu.
    /// </summary>
    [Fact]
    public void OluOzellikYuzeyiPimlenenKume()
    {
        var scan = OzellikScan.Scan();
        var found = scan
            .Where(v => v.Flagged)
            .Select(v => $"{v.Member}  {v.Shape}")
            .OrderBy(s => s, StringComparer.Ordinal)
            .ToList();

        foreach (var line in found) _output.WriteLine(line);
        _output.WriteLine($"ozellik: {scan.Count}  isaretli: {found.Count}");

        Assert.Equal(PinnedOzellik.OrderBy(s => s, StringComparer.Ordinal).ToList(), found);
    }

    /// <summary>
    /// K8'in borc satirlari olculen kumede duruyor ve her biri gerekce tasiyor.
    /// </summary>
    [Fact]
    public void K8OluYuzeyiGerekceliBorcOlarakDuruyor()
    {
        var found = OzellikScan.Scan()
            .Where(v => v.Flagged)
            .ToDictionary(v => v.Member.ToString(), v => v.Shape, StringComparer.Ordinal);

        foreach (var borc in OzellikBorclari)
        {
            Assert.True(found.ContainsKey(borc.Member), $"{borc.Member}: olculen kumede yok");
            Assert.Equal(borc.Shape, found[borc.Member]);
            Assert.Equal(Debt, borc.Verdict);
            Assert.True(borc.Reason.Length >= 60, $"{borc.Member}: gerekce yok ya da tek kelimelik");
        }
    }

    /// <summary>
    /// K4: beyaz liste gerekcesiz satir kabul etmez. <c>mesru</c> satiri neden mesru oldugunu
    /// soyler, <c>borc</c> satiri neyin olculmedigini soyler.
    /// </summary>
    [Fact]
    public void EveryPinnedFindingCarriesAReason()
    {
        foreach (var finding in Pinned)
        {
            Assert.True(finding.Verdict is Legitimate or Debt, $"{finding.Member}: taninmayan karar '{finding.Verdict}'");
            Assert.True(finding.Reason.Length >= 60, $"{finding.Member}: gerekce yok ya da tek kelimelik");
        }

        _output.WriteLine($"mesru: {Pinned.Count(p => p.Verdict == Legitimate)}  borc: {Pinned.Count(p => p.Verdict == Debt)}");
    }

    /// <summary>
    /// K2: kume anahtar kelime listesinden degil turden cikiyor. Kanit, olcunun bu dosyada
    /// adi hic gecmeyen uyeleri de bulmasi — pimlenen 34 satir 167 uyelik kumenin bir parcasi,
    /// kumenin kendisi degil.
    /// </summary>
    [Fact]
    public void TheMemberSetComesFromTheAssemblyNotFromThisFile()
    {
        var testSource = File.ReadAllText(Path.Combine(TipSources.Root, "tests", "VidShrink.Tests", "OluUyeTests.cs"));
        var members = MemberScan.Members();
        var unnamed = members.Count(m => !testSource.Contains(m.ToString(), StringComparison.Ordinal));

        _output.WriteLine($"uye: {members.Count}  bu dosyada adi gecmeyen: {unnamed}  pimlenen: {Pinned.Length}");

        Assert.True(unnamed >= 90, $"olcu kumeyi kendi dosyasindan sayiyor olabilir: adi gecmeyen yalniz {unnamed}");
        Assert.True(members.Count > Pinned.Length * 3, "kume pim listesinden buyuk degil");
    }

    /// <summary>
    /// T150 oncesi bir tarama enum govdesini yorumlariyla birlikte ayristirip 63 olu uye
    /// bildirmisti; adlarin yarisi docstring metniydi. Bu test kirpicinin yalnizca yorum ve
    /// dizgi sakladigini pimler: saklanan her gorunum bir docstring satirindan gelmeli.
    /// </summary>
    [Fact]
    public void TheStripperHidesOnlyCommentsAndStringLiterals()
    {
        var masked = MemberScan.Scan().SelectMany(v => v.Masked).ToList();

        foreach (var line in masked) _output.WriteLine(line);
        _output.WriteLine($"saklanan gorunum: {masked.Count}");

        Assert.NotEmpty(masked);
        Assert.All(masked, line =>
        {
            var text = line[(line.IndexOf("  ", StringComparison.Ordinal) + 2)..].TrimStart();
            Assert.StartsWith("///", text, StringComparison.Ordinal);
        });
    }

    /// <summary>
    /// K5: <c>QualityArgs</c>'in son kolu <c>-crf</c> uretir ve VideoToolbox <c>-crf</c> kabul
    /// etmez. Kol artik sessizce gecersiz bayrak uretmiyor, acikca patliyor.
    /// </summary>
    [Theory]
    [InlineData("h264_videotoolbox")]
    [InlineData("hevc_videotoolbox")]
    public void VideoToolboxDoesNotFallIntoTheCrfArm(string codec)
    {
        var error = Assert.Throws<NotSupportedException>(() => CodecModel.QualityArgs(codec, 23));

        Assert.Contains(codec, error.Message, StringComparison.Ordinal);
        Assert.Contains("-q:v", error.Message, StringComparison.Ordinal);
    }

    /// <summary>Ayni kol yazilim kodlayicisini eskisi gibi <c>-crf</c>'e goturuyor.</summary>
    [Theory]
    [InlineData("libx264")]
    [InlineData("libx265")]
    [InlineData("libsvtav1")]
    public void TheSoftwareArmStillProducesCrf(string codec)
    {
        Assert.Equal(new[] { "-crf", "23" }, CodecModel.QualityArgs(codec, 23));
    }

    /// <summary>
    /// K5'in siniri K12'de tasindi: kapi bit hizi kipine acildi, kalite kipine acilmadi.
    /// VideoToolbox ve VAAPI plani <c>crf</c> kipiyle gelirse cozumleyici reddeder; boylece
    /// <c>QualityArgs</c>'in patlayan koluna uretimden ulasan yine yok. Onizleme bu aileleri
    /// modellemiyor, o dosya hala adlarini tasimiyor.
    /// </summary>
    [Theory]
    [InlineData("h264_videotoolbox", HostPlatform.MacOS)]
    [InlineData("hevc_videotoolbox", HostPlatform.MacOS)]
    [InlineData("h264_vaapi", HostPlatform.Linux)]
    [InlineData("av1_vaapi", HostPlatform.Linux)]
    public void TheGateOpensForBitrateOnly(string codec, HostPlatform platform)
    {
        var info = new MediaInfo { FilePath = "in.mp4", FileSizeBytes = 40_000_000, DurationSeconds = 60, Width = 1920, Height = 1080, Fps = 30, VideoCodec = "h264", TotalBitrateBps = 5_000_000 };
        var bitrate = $$"""{"codec":"{{codec}}","mode":"2pass","videoBitrateK":1500,"preset":"default","width":1920,"height":1080,"fps":30}""";
        var crf = $$"""{"codec":"{{codec}}","mode":"crf","crf":24,"preset":"default","width":1920,"height":1080,"fps":30}""";
        var preview = File.ReadAllText(Path.Combine(TipSources.Root, "src", "VidShrink.Core", "PreviewSegment.cs"));

        var open = PlanParser.Parse(bitrate, info, new PlanOptions { TargetMb = 200 }, platform);
        var closed = PlanParser.Parse(crf, info, new PlanOptions { TargetMb = 200 }, platform);

        Assert.True(open.Ok, string.Join("; ", open.Errors));
        Assert.False(closed.Ok);
        Assert.Contains(closed.Errors, e => e.Contains("2pass mode only", StringComparison.Ordinal));
        Assert.DoesNotContain("videotoolbox", preview, StringComparison.OrdinalIgnoreCase);
        Assert.DoesNotContain("vaapi", preview, StringComparison.OrdinalIgnoreCase);
    }

    private sealed class FakeAvailability : IEncoderAvailability
    {
        private readonly Dictionary<string, EncoderProbeState> _states;

        public FakeAvailability(params (string Codec, EncoderProbeState State)[] states)
            => _states = states.ToDictionary(s => s.Codec, s => s.State, StringComparer.OrdinalIgnoreCase);

        public bool HasEncoder(string name) => _states.ContainsKey(name);
        public bool WorksAsEncoder(string codec) => _states.TryGetValue(codec, out var s) && s == EncoderProbeState.Working;
        public EncoderProbeState EncoderState(string codec) => _states.TryGetValue(codec, out var s) ? s : EncoderProbeState.NotWorking;
    }

    private static FakeAvailability AllWorking() => new(
        ("libx264", EncoderProbeState.Working),
        ("libx265", EncoderProbeState.Working),
        ("libsvtav1", EncoderProbeState.Working),
        ("h264_nvenc", EncoderProbeState.Working),
        ("hevc_nvenc", EncoderProbeState.Working),
        ("av1_nvenc", EncoderProbeState.Working));

    private static MediaInfo Kaynak() => new()
    {
        FilePath = "sample.mp4",
        FileSizeBytes = 500_000_000L,
        DurationSeconds = 120,
        Width = 1920,
        Height = 1080,
        Fps = 30,
        VideoCodec = "h264",
        TotalBitrateBps = 35_000_000,
        AudioCodec = "aac",
        AudioBitrateBps = 128_000,
        AudioChannels = 2
    };

    private static MediaInfo HedefinAltindaKaynak() => new()
    {
        FilePath = "zaten-kucuk.mp4",
        FileSizeBytes = 10_000_000L,
        DurationSeconds = 60,
        Width = 1280,
        Height = 720,
        Fps = 30,
        VideoCodec = "h264",
        TotalBitrateBps = 1_400_000,
        AudioCodec = "aac",
        AudioBitrateBps = 128_000,
        AudioChannels = 2
    };

    /// <summary>
    /// <c>EncoderPathOverride.Software</c>'in pimi neden <c>mesru</c>: uye uretimde ada gore
    /// hic gecmiyor ama islevsel olarak ulasiliyor. Motor yolu iki adimda soruyor —
    /// <c>PlanCalculator.cs:271</c> kapiyi <c>!= Auto</c> ile acar, <c>:274</c>
    /// <c>wantsHardware = EncoderPath == Hardware</c> der. <c>Software</c> ikinci sorunun
    /// else'idir. Uc degerin ucu de ayni girdide farkli plan uretirse uye canlidir.
    /// </summary>
    [Fact]
    public void TheSoftwareEncoderPathIsReachedWithoutBeingNamed()
    {
        var info = Kaynak();
        PlanResult Kur(EncoderPathOverride yol) => PlanCalculator.BuildDetailed(
            info,
            new PlanOptions { TargetMb = 25, Codec = CodecPreference.Fast, SpeedMode = SpeedMode.Fast, EncoderPath = yol },
            null,
            AllWorking());

        var auto = Kur(EncoderPathOverride.Auto);
        var software = Kur(EncoderPathOverride.Software);
        var hardware = Kur(EncoderPathOverride.Hardware);

        _output.WriteLine($"Auto     -> {auto.Plan.Codec} (donanim={CodecModel.IsHardware(auto.Plan.Codec)})");
        _output.WriteLine($"Software -> {software.Plan.Codec} (donanim={CodecModel.IsHardware(software.Plan.Codec)})");
        _output.WriteLine($"Hardware -> {hardware.Plan.Codec} (donanim={CodecModel.IsHardware(hardware.Plan.Codec)})");

        Assert.True(CodecModel.IsHardware(auto.Plan.Codec),
            $"motor kendiliginden donanim secmezse bu olcu bir sey kanitlamaz (bulunan {auto.Plan.Codec})");
        Assert.False(CodecModel.IsHardware(software.Plan.Codec));
        Assert.True(CodecModel.IsHardware(hardware.Plan.Codec));
        Assert.NotEqual(auto.Plan.Codec, software.Plan.Codec);

        var not = Assert.Single(software.Plan.ReasonCodes, n => n.Code == ReasonCode.ManualEncoderPathOverride);
        Assert.Equal("Software", not.ManualOverrideValue);
        Assert.DoesNotContain(auto.Plan.ReasonCodes, n => n.Code == ReasonCode.ManualEncoderPathOverride);
    }

    /// <summary>
    /// Ayni uyenin oteki iki uretim kapisi: <c>PlanCalculator.cs:263-264</c> (kodek kilidiyle
    /// celisme) ve <c>:799</c> (kopyalama yolunda dusme). Ikisinde de <c>Software</c> degeri
    /// nota <b>adiyla</b> giriyor — yani ada gore gorunmemesi taramanin siniri, uyenin degil.
    /// </summary>
    [Fact]
    public void TheSoftwarePathValueReachesBothOtherProductionGates()
    {
        var kilit = PlanCalculator.BuildDetailed(
            Kaynak(),
            new PlanOptions { TargetMb = 25, Codec = CodecPreference.Compatible, LockedCodec = "hevc_nvenc", EncoderPath = EncoderPathOverride.Software },
            null,
            AllWorking());

        var kopya = PlanCalculator.BuildDetailed(
            HedefinAltindaKaynak(),
            new PlanOptions { TargetMb = 25, Codec = CodecPreference.Auto, EncoderPath = EncoderPathOverride.Software },
            null,
            AllWorking());

        _output.WriteLine($"kilit: codec={kilit.Plan.Codec} gerekce={kilit.Plan.Reason}");
        _output.WriteLine($"kopya: mode={kopya.Plan.Mode} gerekce={kopya.Plan.Reason}");

        var kilitNotu = Assert.Single(kilit.Plan.ReasonCodes, n => n.Code == ReasonCode.ManualEncoderPathSupersededByCodec);
        Assert.Equal("Software", kilitNotu.ManualOverrideValue);
        Assert.Equal("hevc_nvenc", kilit.Plan.Codec);

        var kopyaNotu = Assert.Single(kopya.Plan.ReasonCodes, n => n.Code == ReasonCode.ManualOverrideDroppedOnPassThrough);
        Assert.Equal("passthrough", kopya.Plan.Mode);
        Assert.Equal("kodlayici yolu=Software", kopyaNotu.ManualOverrideValue);
    }

    [Fact]
    public void TheScanDumpsEveryMemberItFound()
    {
        var verdicts = MemberScan.Scan();

        _output.WriteLine($"dosya: {MemberScan.SourceFiles().Count}  uye: {verdicts.Count}");
        _output.WriteLine($"sifir tuketici: {verdicts.Count(v => v.ZeroConsumer)}  hic kullanilmayan: {verdicts.Count(v => v.Unused)}");
        _output.WriteLine($"dizgi/yorum icinde kalan gorunum: {verdicts.Sum(v => v.Masked.Count)}");
        _output.WriteLine("");

        foreach (var verdict in verdicts.OrderBy(v => v.Member.ToString(), StringComparer.Ordinal))
        {
            var state = verdict.Unused ? "KULLANILMIYOR" : verdict.ZeroConsumer ? "SIFIR-TUKETICI" : "tuketiliyor";
            _output.WriteLine($"{verdict.Member} [{verdict.Member.Kind}] {state} uretim={verdict.Producers} tuketim={verdict.Consumers} disarida={verdict.OutsideUses} maskeli={verdict.Masked.Count}");
            foreach (var use in verdict.Uses)
                _output.WriteLine($"    {(use.Consumer ? "T" : "U")} {use.Rule,-20} {use.File}:{use.Line}  {use.Text}");
            foreach (var line in verdict.Masked)
                _output.WriteLine($"    M maskeli              {line}");
        }

        Assert.NotEmpty(verdicts);
    }
}
