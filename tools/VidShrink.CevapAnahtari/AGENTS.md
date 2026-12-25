# VidShrink.CevapAnahtari

Rust taşımasının cevap anahtarını üretir: C# motorunun planları, ffmpeg komutları ve sayı biçimleri.

```
dotnet run -c Release --project tools/VidShrink.CevapAnahtari -- rust/crates/vidshrink-core/tests/veri
```

- Windows'ta koşulur; ilk geçişin çıktısı `NUL` olarak yazılır.
- İki koşum bayt bayt aynıdır. Fark çıkarsa motor değişmiştir; anahtar 0.0.3'e aittir, güncellenmez.
- Çözüme (`VidShrink.sln`) eklenmedi.
