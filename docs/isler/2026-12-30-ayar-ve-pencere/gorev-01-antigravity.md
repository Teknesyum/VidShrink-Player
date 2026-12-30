Kök: C:\Users\Administrator\Desktop\Projeler\VidShrink\.claude\worktrees\ag-duzenleyici
Plan: yok
Taban: 3ddd0b953
Yazılacak: rust/crates/vidshrink-app, rust/crates/vidshrink-ui, rust/crates/vidshrink-mpv, rust/crates/vidshrink-locales/metinler, rust/Cargo.lock, docs/olcumler/rust-gpui-eksik-dil-anahtarlari.md
Kabul: cargo test --locked --manifest-path rust/Cargo.toml -p vidshrink-app -p vidshrink-ui -p vidshrink-mpv -p vidshrink-locales -p vidshrink-cli
Boy: orta
Rapor: C:\Users\Administrator\Desktop\Projeler\VidShrink\.claude\worktrees\ag-duzenleyici\docs\isler\2026-12-30-ayar-ve-pencere\rapor-01-antigravity.md

## Görev

Önceki işin (`8ec5e1d0c`) denetlendi ve birleştirildi. Bu klasör `ag/ayar-ve-pencere` dalında, birleşik kodun üstünde duruyor. Arka plan: `docs/raporlar/rust-gpui-v2-kilit.md`, "Sekizinci tur".

Sırayla yap; limitin azalırsa bitirdiğin maddede dur ve kalanı raporda söyle.

1. **Önce bu, yayını engelliyor.** `update_ui.rs` içindeki `start_silent_auto_update`, `autoUpdate` ayarı kapalıysa ya da `VIDSHRINK_UPDATE_DISABLED=1` ise başlamasın. Ayarlar sekmesine açma kapama düğmesi koy. Testini yaz.
2. Gömülü metin testi her dosyada ilk `#[cfg(test)]` satırında duruyor: `app.rs` 120. satırda, `shrink.rs` 414. satırda. Bu yüzden 56 + 15 metni görmüyor. Yalnız test modülünü atlasın, bulduklarını anahtara bağla. Türkçe harf taşımayan metinleri de bağla: "Tam", "Ses Yok", "Kapat", "Hedef: Doldur", "Otomatik kaydedildi.".
3. Yeni anahtarları `rust/crates/vidshrink-locales/metinler/tr.json` ve `en.json` dosyalarının ikisine de yaz; test iki dosyanın aynı anahtarları taşımasını istiyor. 378 eski anahtar orada, `i18n_fallback.rs` artık silinebilir.
4. `convert-queue-options.json` kalksın, ayarlar `JournalJob.options` alanında dursun. Yan dosya bütün pencerelerde ortaktı, iki pencere birbirini eziyordu.
5. `shrink.rs` içindeki disk ölçümü yerine `vidshrink_ffmpeg::disk` kullan. Duraklat/sürdür düğmesini `Cancel::pause/resume` ile bağla. Açılışta `leftovers::cleanup` çağır.
6. Tek örnek, yeni pencere ve dış komut kanalı: `vidshrink-instance`; pencere başına ayar dosyası `WindowSession::settings_file()`, ağ adresi `core::media_address`.

Kaydedici sekmesi bu görevde yok, sonraki görev. Teslimden önce `cargo fmt --all --check` ve `cargo clippy --locked --workspace --all-targets -- -D warnings` de temiz olsun, sonucunu rapora yaz.

## Kurallar

1. Plan "yok" değilse önce özeti sına: `node "C:/Users/Administrator/.claude/plugins/cache/teknesyum/teknesyum-core/0.97.0/scripts/is.js" ozet "C:\Users\Administrator\Desktop\Projeler\VidShrink\.claude\worktrees\ag-duzenleyici\docs\isler\2026-12-30-ayar-ve-pencere\plan.md"`. Yukarıdakiyle aynı değilse işe başlama.
2. `git status` çıktısında Yazılacak alanında senin yapmadığın değişiklik varsa işe başlama.
3. Yalnız Yazılacak alanına ve rapora yaz. Commit atma.
4. Raporun ilk satırı `Durum: BİTTİ` ya da `Durum: TAKILDI` olsun. Altına kabul komutunun ham çıktısını, plandan sapmaları ve açık soruları yaz.
5. Sahibe uzun metin yazma ve "Claude'a ilet" deme. Bütün rapor yukarıdaki `Rapor` dosyasına gider; ekrana yalnız "rapor hazır" ve dosya yolu yaz. Raporu Claude okur, commit ve itmeyi Claude yapar.
