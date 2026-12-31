Kök: C:\Users\Administrator\Desktop\Projeler\VidShrink\.claude\worktrees\ag-duzenleyici
Önce: gorev-01-antigravity.md bitmiş ve raporu yazılmış olsun.
Yazılacak: görev 01 ile aynı alan; ölçüm belgesi docs/olcumler/rust-gpui-son-denemeler.md
Kabul: cargo test --locked --manifest-path rust/Cargo.toml -p vidshrink-app -p vidshrink-ui -p vidshrink-mpv -p vidshrink-locales
Boy: orta
Rapor: C:\Users\Administrator\Desktop\Projeler\VidShrink\.claude\worktrees\ag-duzenleyici\docs\isler\2026-12-31-destek-arayuz\rapor-02-antigravity.md

## Görev

Amaç: arayüzün hiç ekranda denenmemiş kalan yerlerini denemek, bulunan kusuru düzeltmek. Sırayla yap, limitin azalırsa bitirdiğin maddede dur.

1. Ekran okuyucu (Anlatıcı): bütün sekmelerde her düğmenin adı ve rolü okunuyor mu, klavyeyle hepsine ulaşılıyor mu.
2. Sağdan sola dil (Arapça): bütün sekmelerin düzeni, taşan ya da ters duran yer.
3. Uzun metinli dil (Almanca) ve %150, %200 ölçek: kesilen ya da üst üste binen metin.
4. Açık ve koyu birer temada bütün sekmeler: okunmayan metin, sabit kalmış renk.
5. Dönüştür ve Düzenle: gerçek kısa videoyla baştan sona birer iş; çıktı açılıyor mu, iptal çalışıyor mu.

Üst çubuğa iğne düğmesi ve hızlı araç ekleme. Çekirdek crate'lerine dokunma, eksiği rapora yaz. Kullanıcının ayar, geçmiş ve geçici dosyalarını silme. Yük testi ve sürücü sıfırlaması yapma. Commit atma.

Rapor `Durum: BİTTİ` ya da `Durum: TAKILDI` ile başlasın; kabul komutunun ham çıktısı ve her madde için ne yapıldı, ne görüldü, Rust dosya:satır, denenmeyen tablosu olsun. fmt ve clippy (`-D warnings`) temiz olsun.
