Kök: C:\Users\Administrator\Desktop\Projeler\VidShrink\.claude\worktrees\codex-kayit-ses
Plan: yok
Taban: ea67be8a2
Yazılacak: rust/crates/vidshrink-mpris, rust/Cargo.toml, rust/Cargo.lock, tools/VidShrink.CevapAnahtari/Mpris.cs, tools/VidShrink.CevapAnahtari/Program.cs, docs/olcumler/rust-mpris.md
Kabul: cargo test --locked --manifest-path rust/Cargo.toml -p vidshrink-mpris
Boy: orta
Limit: okundu 2026-12-31 21:26
Rapor: C:\Users\Administrator\Desktop\Projeler\VidShrink\.claude\worktrees\codex-kayit-ses\docs\isler\2026-12-31-linux-ortam\rapor-01-codex.md

## Görev

Amaç: Linux'ta ortam tuşları ve masaüstünün oynatma denetimi. Rust'ta karşılığı yok. C# kaynağı: `src/VidShrink.Core/Mpris.cs` (180 satır, saf eşleme) ve `src/VidShrink.App/Integration/MprisServer.cs` (467 satır, D-Bus sunucusu).

1. **Yeni crate `vidshrink-mpris`.** Saf eşleme her işletim sisteminde derlensin ve sınansın; D-Bus sunucusu yalnız Linux'ta (`cfg(target_os = "linux")`).
2. **Eşleme.** `Mpris.cs` ile birebir. Örnekleri C# cevap anahtarından üret (`tools/VidShrink.CevapAnahtari`, küme adı `mpris`), Rust testi onlarla karşılaştırsın.
3. **Sunucu.** Oynatıcıyı bir trait üstünden görsün; arayüz türlerine bağlanma. Veri yolu yoksa sessizce kapalı kalsın, uygulamayı düşürmesin. Kapanış süreyle sınırlı olsun. C#'ın açtığı bütün özellik, yöntem ve sinyaller bulunsun.
4. **Bağımlılık.** C#'taki el yazımı ya da kitaplık kullanımına bak; Rust'ta kitaplık seçersen önce belgesini oku, sürümü sabitle, nedenini rapora yaz.
5. **Linux testi.** `dbus-run-session` altında gerçek veri yoluyla çalışan bir test yaz; veri yolu yoksa atlandığını yazsın. Bu makinede koşamazsın, "denenmedi" yaz; CI'da ben koşturacağım.

Arayüze bağlamayı Antigravity sonra yapacak: `vidshrink-app` klasörüne dokunma. Raporda onun çağıracağı işlevleri kısaca yaz. Limitin azalırsa bitirdiğin maddede dur, kalanı "yapılmadı" diye yaz.

Raporda her madde için C# dosya:satır, Rust dosya:satır ve sınayan test tablosu olsun. `cargo fmt --all --check` ve `cargo clippy --locked --workspace --all-targets -- -D warnings` temiz olsun.

Önceki işin `claude/tur23` dalında birleşti; denetimde kusur çıkmadı.

## Kurallar

1. Plan "yok" değilse önce özeti sına: `node "C:/Users/Administrator/.claude/plugins/cache/teknesyum/teknesyum-core/0.99.2/scripts/is.js" ozet "C:\Users\Administrator\Desktop\Projeler\VidShrink\.claude\worktrees\codex-kayit-ses\docs\isler\2026-12-31-linux-ortam\plan.md"`. Yukarıdakiyle aynı değilse işe başlama.
2. `git status` çıktısında Yazılacak alanında senin yapmadığın değişiklik varsa işe başlama.
3. Yalnız Yazılacak alanına ve rapora yaz. Commit atma.
4. Raporun ilk satırı `Durum: BİTTİ` ya da `Durum: TAKILDI` olsun. Altına kabul komutunun ham çıktısını, plandan sapmaları ve açık soruları yaz.
