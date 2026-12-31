using System.Net;
using System.Net.Http.Headers;
using System.Net.Sockets;
using System.Reflection;
using VidShrink.Core.Share;

namespace VidShrink.CevapAnahtari;

internal static partial class Program
{
    private static int YuklemeSatirlari(string yol)
    {
        using var y = Yazar(yol);
        int count = 0;
        void Yaz(string tur, object girdi, object? sonuc)
        {
            Satir(y, new { tur, girdi, sonuc });
            count++;
        }

        var table = ShareTargetTable.Fallback;
        var target = table.Find("uguu.se")!;
        var presigned = new PresignedUploadProvider(table.DefaultTarget!, new YuklemeTasiyici(), "fixture-visitor");
        var clamp = typeof(PresignedUploadProvider).GetMethod("ClampRetention", BindingFlags.Instance | BindingFlags.NonPublic)!;
        var first = typeof(MultipartUploadProvider).GetMethod("FirstUrl", BindingFlags.Static | BindingFlags.NonPublic)!;
        var id = typeof(MultipartUploadProvider).GetMethod("IdFromUrl", BindingFlags.Static | BindingFlags.NonPublic)!;

        object? Tani(ShareDiagnosis? d) => d is null ? null : new
        {
            d.Failure, d.Key, args = d.Args.Select(v => v is TimeSpan t ? (object)t.TotalSeconds : v),
            retry = d.RetryAfter?.TotalSeconds, d.SuggestedTargetId, d.Step
        };

        foreach (var status in new[] { 200, 301, 400, 401, 403, 404, 408, 410, 413, 418, 422, 429, 500, 501, 502, 503, 504, 507 })
        {
            foreach (int? wait in new int?[] { null, 120 })
            {
                using var response = new HttpResponseMessage((HttpStatusCode)status);
                if (wait is { } n) response.Headers.RetryAfter = new RetryConditionHeaderValue(TimeSpan.FromSeconds(n));
                string body = wait.HasValue ? "beklenmedik\r\n yanıt" : " ";
                var step = wait.HasValue ? ShareStep.Upload : ShareStep.Init;
                Yaz("response", new { status, wait, body, step }, Tani(ShareErrorClassifier.FromResponse(target, response, body, step)));
            }
            var health = ShareHealth.HeadAsync(target, new YuklemeTasiyici(((HttpStatusCode)status, "")),
                "https://ornek.invalid/head", default).GetAwaiter().GetResult();
            Yaz("health", new { status }, health.Ok);
        }

        using (var response = new HttpResponseMessage((HttpStatusCode)418))
        {
            var body = new string('x', 309);
            Yaz("response", new { status = 418, wait = (int?)null, body, step = ShareStep.Probe },
                Tani(ShareErrorClassifier.FromResponse(target, response, body, ShareStep.Probe)));
        }

        foreach (var (kind, error) in new (string, Exception)[]
        {
            ("Cancelled", new OperationCanceledException()), ("Dns", new HttpRequestException("dns", new SocketException((int)SocketError.HostNotFound))),
            ("Connect", new HttpRequestException("connect", new SocketException((int)SocketError.ConnectionRefused))),
            ("Unreachable", new HttpRequestException()), ("FileMissing", new FileNotFoundException()),
            ("FileLocked", new UnauthorizedAccessException()), ("DiskFull", new IOException("full", unchecked((int)0x80070070))),
            ("Dropped", new IOException()), ("Unexpected", new ArgumentException("test-detail")),
        })
            Yaz("error", new { kind, step = ShareStep.Delete }, Tani(ShareErrorClassifier.FromException(target, error, ShareStep.Delete)));

        foreach (var failure in Enum.GetValues<ShareFailure>().Where(f => f != ShareFailure.None))
            foreach (var step in Enum.GetValues<ShareStep>())
                Yaz("retry", new { failure, step }, ShareRetry.IsRetryable(failure, step));

        foreach (var bytes in new[] { 0L, target.MaxBytes, target.MaxBytes + 1, ShareTargetTable.StorageToMaxBytes, long.MaxValue })
            Yaz("size", new { bytes }, Tani(ShareErrorClassifier.CheckSize(target, bytes, table)));
        foreach (var targetId in new[] { "storage.to", "uguu.se" })
            Yaz("delete-unsupported", new { targetId }, Tani(ShareErrorClassifier.DeleteUnsupported(table.Find(targetId)!)));

        foreach (var file in new[] { "a.MP4", "a.m4v", "a.mkv", "a.mov", "a.webm", "a.avi", "a.gif", "a.webp", "a.avif", "a.mp3", "a.png", "a", "a." })
            Yaz("mime", new { file }, MediaTypes.ForFile(file));
        foreach (int? days in new int?[] { null, -2, 0, 1, 2, 7, 8, 32 })
            Yaz("days", new { days }, clamp.Invoke(presigned, [days]));
        var custom = new ShareTarget { RetentionDays = Array.Empty<int>(), DefaultRetentionDays = null };
        var customProvider = new PresignedUploadProvider(custom, new YuklemeTasiyici(), "fixture-visitor");
        foreach (int? days in new int?[] { null, 4, 0 })
            Yaz("unrestricted-days", new { days }, clamp.Invoke(customProvider, [days]));

        foreach (string body in new[] { "", "message", " https://ornek.invalid/file\nhttp://ornek.invalid/later\r\n", "\r\n HTTP://ornek.invalid/exit  \n", "http-no-url" })
            Yaz("first", new { body }, first.Invoke(null, [body]));
        foreach (var url in new[] { "https://ornek.invalid/a%20b/?id=42", "https://ornek.invalid/", "folder/file", "https://ornek.invalid/a/../last/" })
            Yaz("id", new { url }, id.Invoke(null, [url]));

        var temporary = Path.Combine(".calisma", "codex-yukleme", "oracle-" + Guid.NewGuid().ToString("N"));
        Directory.CreateDirectory(temporary);
        try
        {
            var file = Path.Combine(temporary, "example.mp4");
            File.WriteAllBytes(file, [1, 2, 3]);
            const string init = """{"upload_url":"https://ornek.invalid/put?private=fixture-signature","r2_key":"placeholder"}""";
            foreach (string body in new[]
            {
                """{"owner_token":"owner-root","file":{"id":"one","owner_token":"owner-file","url":"https://ornek.invalid/share/one","cdn_url":"https://ornek.invalid/cdn","expires_at":"2027-01-02T12:00:00+03:00"}}""",
                """{"url":"https://ornek.invalid/share/two?query=a","expires_at":"bad","owner_token":"owner-file"}""",
                """{"file":{"url":"https://ornek.invalid/share/three"},"cdn_url":"https://ornek.invalid/cdn"}""",
            })
            {
                var transport = new YuklemeTasiyici((HttpStatusCode.OK, init), (HttpStatusCode.OK, ""), (HttpStatusCode.OK, body));
                var provider = new PresignedUploadProvider(table.DefaultTarget!, transport, "fixture-visitor");
                var link = provider.UploadAsync(file).GetAwaiter().GetResult().Link!;
                Yaz("confirm", new { body }, new { link.Url, link.FileId, link.OwnerToken, expiry = link.ExpiresAt?.ToUnixTimeSeconds() });
            }
            var multipart = new MultipartUploadProvider(target, new YuklemeTasiyici((HttpStatusCode.OK, "https://ornek.invalid/v")));
            var fixedLink = multipart.UploadAsync(file, 7).GetAwaiter().GetResult().Link!;
            Yaz("fixed-expiry", new { }, Math.Round((fixedLink.ExpiresAt!.Value - fixedLink.SharedAt).TotalSeconds));
        }
        finally
        {
            Directory.Delete(temporary, true);
        }
        return count;
    }

    private sealed class YuklemeTasiyici(params (HttpStatusCode Status, string Body)[] responses) : IHttpTransport
    {
        private readonly Queue<(HttpStatusCode Status, string Body)> _responses = new(responses);

        public Task<HttpResponseMessage> SendAsync(HttpRequestMessage request, CancellationToken cancellationToken)
        {
            var (status, body) = _responses.Dequeue();
            return Task.FromResult(new HttpResponseMessage(status) { Content = new StringContent(body) });
        }
    }
}
