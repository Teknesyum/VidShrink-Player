using System.Collections;
using System.Reflection;

namespace VidShrink.CevapAnahtari;

internal static partial class Program
{
    private static int KaydediciEkranlar(string yol)
    {
        var app = KaydediciUygulamasi();
        Type TypeOf(string name) => app.GetType("VidShrink.App.Recorder." + name, throwOnError: true)!;
        var edit = TypeOf("RegionEdit");
        var draw = TypeOf("RegionDraw");
        var snap = TypeOf("RegionSnap");
        var gripType = TypeOf("RegionGrip");
        var schedule = TypeOf("RecorderSchedule");
        var repeatType = TypeOf("RecorderRepeat");
        const BindingFlags Internal = BindingFlags.Static | BindingFlags.NonPublic;
        MethodInfo Method(Type type, string name) => type.GetMethod(name, Internal)!;
        object? Call(Type type, string name, params object?[] args) => Method(type, name).Invoke(null, args);
        var rectType = Method(edit, "Fit").GetParameters()[0].ParameterType;
        var pointType = Method(edit, "Hit").GetParameters()[0].ParameterType;
        var vectorType = Method(edit, "Drag").GetParameters()[2].ParameterType;
        var sizeType = Method(edit, "Toolbar").GetParameters()[1].ParameterType;
        object New(Type type, int[] values) => Activator.CreateInstance(type, values.Cast<object>().ToArray())!;
        object Rect(int[] r) => New(rectType, r);
        object Point(int[] p) => New(pointType, p);
        object Vector(int[] p) => New(vectorType, p);
        object? Field(object value, string name) => value.GetType().GetProperty(name)!.GetValue(value);
        int[] Fields(object value, params string[] names) => names.Select(name => (int)Field(value, name)!).ToArray();
        int[] R(object value) => Fields(value, "X", "Y", "Width", "Height");
        int[] P(object value) => Fields(value, "X", "Y");
        int[][] Rects(object value) => ((IEnumerable)value).Cast<object>().Select(R).ToArray();
        object? Guide(object? guide) => guide is null ? null : new { vertical = Field(guide, "Vertical"), at = Field(guide, "At") };
        object Snap(object value, string point) => new { point = P(Field(value, point)!), x = Guide(Field(value, "X")), y = Guide(Field(value, "Y")) };
        Array RectArray(int[][] input)
        {
            var array = Array.CreateInstance(rectType, input.Length);
            for (var i = 0; i < input.Length; i++) array.SetValue(Rect(input[i]), i);
            return array;
        }

        var count = 0;
        using var y = Yazar(yol);
        void Row(object row) { Satir(y, row); count++; }

        var bounds = new[] { -300, -120, 801, 601 };
        int[][] regions = [[-125, -40, 205, 101], [-300, -120, 50, 40], [390, 370, 100, 96]];
        int[][] deltas = [[0, 0], [19, 7], [-31, -83], [1000, 130], [-801, 600], [7, -9]];
        double?[] ratios = [null, 1, 16.0 / 9, 4.0 / 3, 9.0 / 16];
        foreach (var start in regions)
        foreach (var grip in Enum.GetValues(gripType))
        foreach (var delta in deltas)
        foreach (var ratio in ratios)
            Row(new { kind = "drag", start, grip, delta, ratio, bounds,
                expected = R(Call(edit, "Drag", Rect(start), grip, Vector(delta), ratio, Rect(bounds))!) });

        var target = regions[0];
        int[][] screens = [[-300, 0, 300, 180], [0, 0, 370, 240], [500, 15, 200, 200]];
        int[][] windows = [[15, -40, 219, 249], [125, -90, 200, 150], [1, 1, 0, 7], [80, 71, 16, 10]];
        var snaps = RectArray(screens.Concat(windows).ToArray());
        foreach (var grip in Enum.GetValues(gripType))
        {
            Row(new { kind = "handle", region = target, grip, size = 9, expected = R(Call(edit, "HandleRect", Rect(target), grip, 9)!) });
            foreach (var delta in deltas)
            foreach (var (threshold, off) in new[] { (9, false), (0, false), (25, true) })
                Row(new { kind = "snap_drag", start = target, grip, delta, targets = screens.Concat(windows), threshold, off,
                    expected = Snap(Call(snap, "Drag", Rect(target), grip, Vector(delta), snaps, threshold, off)!, "Delta") });
        }

        int[][] points = [[-125, -40], [-125, 0], [-126, 10], [0, 0], [80, 61], [500, 11], [-305, -121], [701, 600]];
        foreach (var point in points)
        {
            const int band = 5, handle = 7;
            Row(new { kind = "hit", point, region = target, band, handle, expected = Call(edit, "Hit", Point(point), Rect(target), band, handle) });
            foreach (var threshold in new[] { -1, 4, 11 })
                Row(new { kind = "snap_point", point, targets = screens.Concat(windows), threshold, off = false,
                    expected = Snap(Call(snap, "Point", Point(point), snaps, threshold, false)!, "Point") });
            foreach (var end in points)
            foreach (var ratio in ratios.Take(3))
                Row(new { kind = "draw", start = point, end, ratio, bounds, expected = R(Call(draw, "FromDrag", Point(point), Point(end), ratio, Rect(bounds))!) });
        }
        foreach (var region in regions.Concat(new int[][] { [-100, 120, 242, 300], [710, 190, 100, 100], [-80, 40, 10, 4] }))
        {
            var panel = new[] { region[0] + 5, region[1] + 5, 90, 33 };
            int[] bar = [110, 40];
            int[] origin = [-300, -120];
            Row(new { kind = "toolbar", region, bar, gap = 8, bounds, expected = P(Call(edit, "Toolbar", Rect(region), New(sizeType, bar), 8, Rect(bounds))!) });
            Row(new { kind = "screen", region, screens, bounds, expected = R(Call(edit, "ScreenOf", Rect(region), RectArray(screens), Rect(bounds))!) });
            foreach (var editable in new[] { true, false })
                Row(new { kind = "shape", region, band = 7, handle = 8, panel, origin, editable,
                    expected = Rects(Call(edit, "Shape", Rect(region), 7, 8, Rect(panel), Point(origin), editable)!) });
        }
        foreach (var input in new[] { Array.Empty<int[]>(), screens })
            Row(new { kind = "desktop", screens = input, expected = R(Call(draw, "Desktop", RectArray(input))!) });
        Row(new { kind = "targets", screens, windows, expected = Rects(Call(snap, "Targets", RectArray(screens), RectArray(windows))!) });
        foreach (var (x, gy, thickness) in new[] { (-126, 61, 3), (-124, -39, 0), (79, 31, 2), (0, 0, 5) })
        {
            var guideType = TypeOf("SnapGuide");
            var first = Activator.CreateInstance(guideType, true, x);
            var second = Activator.CreateInstance(guideType, false, gy);
            Row(new { kind = "lines", region = target, x = Guide(first), y = Guide(second), thickness,
                expected = Rects(Call(snap, "Lines", Rect(target), first, second, thickness)!) });
        }
        foreach (var input in new[] { null, "", "free", "16:9", "4:3", "1:1", "9:16", " +5 : 2 ", "33:7", "1:0", "0:3", "oops", "1:2:3" })
            Row(new { kind = "ratio", input, expected = Call(draw, "Ratio", input) });

        var anchor = new DateTime(2024, 2, 28, 9, 15, 0);
        foreach (var repeat in Enum.GetValues(repeatType))
        foreach (var offset in new[] { -1441, -1, 0, 1, 1439, 1440, 7 * 1440, 14 * 1440 + 9 })
        {
            var now = anchor.AddMinutes(offset);
            var upcoming = Call(schedule, "Upcoming", anchor, repeat, now);
            var latest = Call(schedule, "Latest", anchor, repeat, now);
            Row(new { kind = "schedule", anchor = anchor.Ticks, now = now.Ticks, repeat,
                expected = new { upcoming = (upcoming as DateTime?)?.Ticks, latest = (latest as DateTime?)?.Ticks } });
            foreach (var day in Enum.GetValues<DayOfWeek>())
            {
                var time = TimeSpan.FromHours(9) + TimeSpan.FromMinutes(15);
                var first = (DateTime)Call(schedule, "First", now, time, repeat, day)!;
                Row(new { kind = "first", now = now.Ticks, time = time.Ticks, repeat, day, expected = first.Ticks });
            }
        }
        var late = (TimeSpan)schedule.GetField("LateLimit", Internal)!.GetValue(null)!;
        Row(new { kind = "late", expected = late.Ticks });
        foreach (var input in new[] { null, "", "0:00", "00:00", "9:05", "09:05", "23:59", "24:00", "23:60", "1:1", " 7:04 ", "07: 04", "+2:10", "-2:10", "1:000", "0:0\0", "9\0:05", "００:０１", "000001:59", "1:00:00" })
        {
            object?[] args = [input, null];
            var parsed = (bool)Method(schedule, "TryParseTime").Invoke(null, args)!;
            Row(new { kind = "time", input, expected = parsed ? (long?)((TimeSpan)args[1]!).Ticks : null });
        }
        foreach (var raw in new uint[] { 0, 1, 500, 1000, 1250, 2500, 8200, uint.MaxValue })
            Row(new { kind = "white", raw, expected = Call(TypeOf("SdrWhiteLevel"), "ToNits", raw) });
        return count;
    }
}
