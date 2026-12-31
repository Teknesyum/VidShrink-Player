Kök: C:\Users\Administrator\Desktop\Projeler\VidShrink\.claude\worktrees\codex-kayit-ses
Plan: yok
Taban: 4a2401876
Yazılacak: rust/crates/vidshrink-share, rust/Cargo.toml, rust/Cargo.lock, tools/VidShrink.CevapAnahtari/Yukleme.cs, tools/VidShrink.CevapAnahtari/Program.cs, docs/olcumler/rust-yukleme.md
Kabul: cargo test --locked --manifest-path rust/Cargo.toml -p vidshrink-share
Boy: orta
Limit: okundu 2026-12-31 22:10
Rapor: C:\Users\Administrator\Desktop\Projeler\VidShrink\.claude\worktrees\codex-kayit-ses\docs\isler\2026-12-31-yukleme\rapor-01-codex.md

## Görev

Amaç: dosyayı paylaşım hedefine yükleyip bağlantı alma. Rust'ta yalnız hedef tablosu var (`vidshrink-core/src/share_targets.rs`), yükleme yok. C# kaynağı: `src/VidShrink.Core/Share/` (yaklaşık 1.100 satır; `ShareTargets.cs` taşındı).

1. **Yeni crate `vidshrink-share`.** Hedef tablosunu `vidshrink-core`'dan kullan, kopyalama. `vidshrink-core`'a dokunma; eksik gördüğünü rapora yaz.
2. **Saf kısım.** Hata sınıflandırma, tekrar denenebilirlik, önerilen hedef, medya türü, yanıttan bağlantı çıkarma ve saklama süresi. C# ile birebir; örnekleri `tools/VidShrink.CevapAnahtari` içinde `yukleme` kümesiyle üret.
3. **Yükleme.** `PresignedUploadProvider` ve `MultipartUploadProvider` karşılıkları, silme ve sağlık denetimi. Dosya diskten akıtılsın, belleğe alınmasın; ilerleme bildirilsin; iptal aktarım sürerken de çalışsın.
4. **Ağ katmanı.** Bir trait arkasında olsun. Önce `vidshrink-subtitles/src/transport.rs` ve çalışma alanında zaten bulunan HTTP kitaplığına bak, onu kullan; yetmiyorsa nedenini yaz.
5. **Testler.** Yerel (127.0.0.1) sahte sunucuyla: başarı, 4xx, 5xx, zaman aşımı, yarıda kopma, iptal, dosya sınırı aşımı, silme. **Gerçek hizmetlere hiçbir şey yükleme.** Ziyaretçi belirteci ve imzalı adres günlüğe ya da hata metnine düşmesin; bunu da sına.

C# testleri başvuru: `ShareFlowTests.cs`, `ShareProviderTests.cs`, `PaylasimTekrarDenemeTests.cs`. Arayüze bağlama bu işte yok: `vidshrink-app`'e dokunma, çağrılacak işlevleri raporda kısaca yaz.

Raporda her madde için C# dosya:satır, Rust dosya:satır ve sınayan test tablosu olsun. Önceki işin `rust/v2`'de; denetimde kusur çıkmadı, canlı D-Bus testi CI'da geçti.

Limitin azalırsa bitirdiğin maddede dur, kalanı "yapılmadı" diye yaz. `cargo fmt --all --check` ve `cargo clippy --locked --workspace --all-targets -- -D warnings` temiz olsun. Denemediğin her şeyi "denenmedi" diye yaz.

## Kurallar

1. Plan "yok" değilse önce özeti sına: `node "C:/Users/Administrator/.claude/plugins/cache/teknesyum/teknesyum-core/0.99.2/scripts/is.js" ozet "C:\Users\Administrator\Desktop\Projeler\VidShrink\.claude\worktrees\codex-kayit-ses\docs\isler\2026-12-31-yukleme\plan.md"`. Yukarıdakiyle aynı değilse işe başlama.
2. `git status` çıktısında Yazılacak alanında senin yapmadığın değişiklik varsa işe başlama.
3. Yalnız Yazılacak alanına ve rapora yaz. Commit atma.
4. Raporun ilk satırı `Durum: BİTTİ` ya da `Durum: TAKILDI` olsun. Altına kabul komutunun ham çıktısını, plandan sapmaları ve açık soruları yaz.
