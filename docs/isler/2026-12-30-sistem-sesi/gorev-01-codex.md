# Sistem sesi, bas-konuş, ekran görüntüsü

Klasör: bu worktree, `codex/kayit-ses` dalı. 17.10'da yarım kalan commit edilmemiş işin (`system_audio`, `snapshot.rs`, `session.rs`, testler) senin; oradan devam et. Önceki turun denetlendi ve birleştirildi, engel yok.

1. Windows sistem sesi: C# `LoopbackFeed.cs`, `SystemAudioCapture.cs` ile aynı davranış.
2. Bas-konuş: C# `SetMicrophone`.
3. Ekran görüntüsü: C# `CaptureAsync`, `DeviceFrame`.
4. Her biri için test yaz; aygıt isteyen test aygıt yoksa `SKIPPED` yazsın. Her `unsafe` bloğunun üstünde Türkçe `// SAFETY:` satırı olsun.
5. Arayüzün çağıracağı işlevleri `docs/olcumler/rust-kaydedici-arayuz.md` dosyasına ekle; Kaydedici sekmesi buna göre yazılacak.

Yalnız `rust/crates/vidshrink-recorder`, `rust/Cargo.lock`, `tools/VidShrink.CevapAnahtari/Kaydedici*.cs`, `docs/olcumler/rust-kaydedici-*` ve rapora yaz. Commit atma, commit ve itmeyi Claude yapar.

Kabul: `cargo fmt --all --check`, `cargo clippy --locked --workspace --all-targets -- -D warnings`, `cargo test --locked -p vidshrink-recorder`.

Rapor: bu klasörde `rapor-01-codex.md`. İlk satır `Durum: BİTTİ` ya da `Durum: TAKILDI`; altına kabul komutlarının ham çıktısı, C#'tan sapmalar, denenmeyenler, açık sorular. Sahibe uzun metin yazma; ekrana yalnız durumu ve rapor yolunu yaz.
