Kök: C:\Users\Administrator\Desktop\Projeler\VidShrink\.claude\worktrees\ag-duzenleyici
Plan: yok
Taban: 4a2401876
Yazılacak: rust/crates/vidshrink-app, rust/crates/vidshrink-ui, rust/crates/vidshrink-mpv, rust/crates/vidshrink-locales/metinler, rust/Cargo.lock, docs/olcumler/rust-gpui-arayuz-baglari.md
Kabul: cargo test --locked --manifest-path rust/Cargo.toml -p vidshrink-app -p vidshrink-ui
Boy: orta
Limit: okundu 2026-12-31 22:10
Rapor: C:\Users\Administrator\Desktop\Projeler\VidShrink\.claude\worktrees\ag-duzenleyici\docs\isler\2026-12-31-arayuz-baglari\rapor-01-antigravity.md

## Görev

Amaç: çekirdekte hazır iki parçayı uygulamaya bağlamak ve son eklenenleri ekranda denemek. Önceki işin denetimindeki düzeltmeler `docs/raporlar/rust-gpui-v2-kilit.md` içinde, "`ag/kalan-arayuz` denetimi" bölümünde; önce onu oku.

1. **Linux ortam tuşları.** `vidshrink_mpris::server::{Player, Server}` (sözleşme: `docs/olcumler/rust-mpris.md`). `execute` mevcut `vidshrink-instance` denetim yoluna gitsin, `raise` pencereyi öne alsın. İkinci pencere `secondary = true` versin. Tokio çalışma zamanı kendi iş parçacığında dursun, arayüz iş parçacığı beklemesin; çıkışta `shutdown` süreyle sınırlı kalsın. Bağımlılık yalnız `cfg(target_os = "linux")` altında.
2. **macOS'ta kendini güncelleme.** `vidshrink-update` içindeki `bundle.rs` ve `mac.rs`. `update_ui.rs`: açılışta (otomatik güncelleme kapalı olsa da) `discard()`; hazırlık arka planda `mac::prepare`; çıkışta `mac::commit`. `Bundle::running()` boşsa ya da `can_swap()` hayır diyorsa elle indirme yoluna düş ve bunu kullanıcıya söyle. Ayar klasöründeki `UpdateLock` alınsın. Ek pencerelerde ve `VIDSHRINK_UPDATE_DISABLED=1` iken hiçbiri çalışmasın. Her düşüş `UpdateHealth`'e sayılsın.
3. **Küçült kuyruğu.** Kuyruğun ilk öğesi silinip başkaları kalınca yeni ilk öğe yeniden yoklansın; eski dosyanın ölçümü ona uygulanmasın. Test yaz.
4. **Ekranda deneme (Windows).** Kalite arama (başlat, iptal, kaynak değiştir), renk eşleme, paylaşım hedefi düğmeleri, %150 ve %200 ölçek, Arapça, Almanca ve açık tema. Her biri için ne yaptığını ve ne gördüğünü yaz. Kısa klip kullan, gerçek hizmete dosya yükleme.

1 ve 2 bu makinede çalıştırılamaz: ekran denemesi için "denenmedi" yaz, saf karar kısımlarını (ne zaman hazırla, ne zaman düş) her işletim sisteminde koşan testlerle sına. Linux ve macOS derlemesini CI'da ben koşturacağım. Üst çubuğa iğne düğmesi ya da hızlı araç ekleme.

Limitin azalırsa bitirdiğin maddede dur, kalanı "yapılmadı" diye yaz. `cargo fmt --all --check` ve `cargo clippy --locked --workspace --all-targets -- -D warnings` temiz olsun. Denemediğin her şeyi "denenmedi" diye yaz.

## Kurallar

1. Plan "yok" değilse önce özeti sına: `node "C:/Users/Administrator/.claude/plugins/cache/teknesyum/teknesyum-core/0.99.2/scripts/is.js" ozet "C:\Users\Administrator\Desktop\Projeler\VidShrink\.claude\worktrees\ag-duzenleyici\docs\isler\2026-12-31-arayuz-baglari\plan.md"`. Yukarıdakiyle aynı değilse işe başlama.
2. `git status` çıktısında Yazılacak alanında senin yapmadığın değişiklik varsa işe başlama.
3. Yalnız Yazılacak alanına ve rapora yaz. Commit atma.
4. Raporun ilk satırı `Durum: BİTTİ` ya da `Durum: TAKILDI` olsun. Altına kabul komutunun ham çıktısını, plandan sapmaları ve açık soruları yaz.
