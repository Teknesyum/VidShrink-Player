Kök: C:\Users\Administrator\Desktop\Projeler\VidShrink\.claude\worktrees\ag-duzenleyici
Plan: yok
Taban: 985bfcbdc
Yazılacak: rust/crates/vidshrink-app, rust/crates/vidshrink-ui, rust/crates/vidshrink-mpv, rust/crates/vidshrink-locales/metinler, docs/olcumler/rust-gpui-klasor-izleme.md
Kabul: cargo test --locked --manifest-path rust/Cargo.toml -p vidshrink-app -p vidshrink-ui
Boy: orta
Limit: okundu 2027-01-01 02:18
Rapor: C:\Users\Administrator\Desktop\Projeler\VidShrink\.claude\worktrees\ag-duzenleyici\docs\isler\2026-12-31-klasor-izleme\rapor-01-antigravity.md

## Görev

Amaç: çekirdekte hazır olan klasör izlemeyi ve ön ayar kaydetmeyi uygulamaya bağlamak, geçen görevden kalan ekran denemelerini yapmak. `ag/arayuz-baglari` denetlendi ve `claude/tur25` içinde birleşti; bu dal onun üstünden açıldı.

1. **macOS'ta "şimdi kur" sonrası yeniden açılış.** `update_ui.rs` `apply_ready_async` macOS kolunda `commit_mac_staged` başarılı olunca yalnız `should_quit` veriyor; uygulama kapanıyor ve yeni sürüm açılmıyor. Windows kolu başlatıcıyla yeniden açıyor. macOS'ta da takas başarılıysa yeni paket açılsın, eski süreç kapanırken tek örnek denetimine takılmasın. Çıkışta sessiz kurulumda (`install_on_exit`) yeniden açılmasın. Karar kısmını her işletim sisteminde koşan testle sına.
2. **Klasör izleme.** Çekirdek: `vidshrink_core::engine::watch::{WatchFolder, WatchOptions, WatchHost, WatchEvent, WatchEnd}`, `vidshrink_ffmpeg::watch`. Örnek kullanım: `rust/crates/vidshrink-cli/src/main.rs` `watch_folder`. C# davranışı: `src/VidShrink.App/QueueWatch.cs`. Küçült kuyruğunda klasör seç, izlemeyi başlat ve durdur; bulunan dosya kuyruğa düşsün, uygulamanın kendi çıktısı yeniden alınmasın, klasör kaybolursa söylensin. İzleme arayüz iş parçacığını bekletmesin.
3. **Ön ayar kaydetme.** `vidshrink_ffmpeg::preset_files::{load_user, save_user, export, import, translate}`. C# davranışı: `src/VidShrink.App/MainWindow.OnAyar.cs`. Küçült sekmesinde geçerli ayarı adla kaydet, sil, dosyaya aktar, dosyadan al. HandBrake dosyası alınırken yaklaşık ve düşen alanlar kullanıcıya gösterilsin. Bozuk dosya var olan ön ayarları silmesin.
4. **Ekranda deneme (Windows).** Kısa kliplerle: 2. ve 3. madde, Küçült kuyruğunda ilk öğeyi silme, kalite aramayı başlatma ve iptal, %150 ölçek. Her biri için ne yaptığını ve ne gördüğünü yaz.

Yeni metinler `tr.json` ve `en.json` içine girer. Üst çubuğa iğne düğmesi ve hızlı araç ekleme. Yeni bağımlılık ekleme, `rust/Cargo.lock` değişmesin: Codex o dosyada çalışıyor. macOS davranışı bu makinede denenemez, "denenmedi" yaz.

Limitin azalırsa bitirdiğin maddede dur, kalanı "yapılmadı" diye yaz. `cargo fmt --all --check` ve `cargo clippy --locked --workspace --all-targets -- -D warnings` temiz olsun. Denemediğin her şeyi "denenmedi" diye yaz.

## Kurallar

1. Plan "yok" değilse önce özeti sına: `node "C:/Users/Administrator/.claude/plugins/cache/teknesyum/teknesyum-core/0.99.2/scripts/is.js" ozet "C:\Users\Administrator\Desktop\Projeler\VidShrink\.claude\worktrees\ag-duzenleyici\docs\isler\2026-12-31-klasor-izleme\plan.md"`. Yukarıdakiyle aynı değilse işe başlama.
2. `git status` çıktısında Yazılacak alanında senin yapmadığın değişiklik varsa işe başlama.
3. Yalnız Yazılacak alanına ve rapora yaz. Commit atma.
4. Raporun ilk satırı `Durum: BİTTİ` ya da `Durum: TAKILDI` olsun. Altına kabul komutunun ham çıktısını, plandan sapmaları ve açık soruları yaz.
