Kök: C:\Users\Administrator\Desktop\Projeler\VidShrink\.claude\worktrees\codex-kayit-ses
Plan: yok
Taban: 985bfcbdc
Yazılacak: rust/crates/vidshrink-userdata, rust/Cargo.toml, rust/Cargo.lock, tools/VidShrink.CevapAnahtari/KullaniciVerisi.cs, tools/VidShrink.CevapAnahtari/Program.cs, docs/olcumler/rust-kullanici-verisi.md
Kabul: cargo test --locked --manifest-path rust/Cargo.toml -p vidshrink-userdata
Boy: orta
Limit: okundu 2027-01-01 02:18
Rapor: C:\Users\Administrator\Desktop\Projeler\VidShrink\.claude\worktrees\codex-kayit-ses\docs\isler\2026-12-31-kullanici-verisi\rapor-01-codex.md

## Görev

Amaç: C# uygulamasında olup Rust çekirdeğinde karşılığı bulunmayan kullanıcı verisi parçalarını arayüzsüz yeni bir crate'e taşımak: `rust/crates/vidshrink-userdata`. `codex/yukleme` denetlendi, düzeltme gerekmeden birleşti; bu dal onun üstünden açıldı.

Her maddede önce Rust'ta karşılığı var mı diye ara; varsa yeniden yazma, raporda dosya:satır göster.

1. **Paylaşım kayıt defteri.** Kaynak: `src/VidShrink.Core/Share/` içindeki kayıt defteri ve `src/VidShrink.App/AppDataArchive.cs` ile `AppDataReset.cs` içindeki kullanımı. Yüklenen bağlantıyı kaydet, listele, sil, süresi geçeni ayıkla. `vidshrink_share::ShareLink` ile uyumlu olsun. Sahiplik belirteci hata metnine ve `Debug` çıktısına çıkmasın. C# dosyasını okuyabilsin; bozuk dosya sessizce silinmesin.
2. **Ayar yedeği, geri yükleme, sıfırlama.** Kaynak: `AppDataArchive.cs`, `AppDataReset.cs`, `MainWindow.AyarYedegi.cs`. Geri yükleme yarıda kalırsa eski veri yerinde kalsın. Arşivdeki `..`, mutlak yol, sürücü harfi ve bağlantı girdileri hedef klasörün dışına yazamasın; boyut sınırı olsun.
3. **Çıktı adı şablonu.** Kaynak: `AppSettings.cs` içindeki ad şablonu ve onu çözen kod. Rust'taki `name_template` ya da `output_name` (`conversion.rs`, `convert.rs`) yeterliyse yalnız eksiği ekle; çekirdekte değişiklik gerekiyorsa yazma, raporda iste.
4. **Kayıt geçmişi.** Kaynak: `src/VidShrink.App/Recorder/RecorderView.Gecmis.cs`. Yalnız veri ve dosya kısmı.
5. **Kısayol haritası.** Kaynak: `Playback/Keymap.cs`, `Editing/EditorKeymap.cs`. Varsayılanlar, değiştirme, çakışma bulma, saklama ve okuma. Tuş basımını dinleme yok.

1, 3 ve 5 için C#'tan karşılaştırma verisi üret (`tools/VidShrink.CevapAnahtari`, küme adı `kullanici-verisi`) ve Rust testinde eşle. Testler yalnız geçici klasörde çalışsın, gerçek `%APPDATA%\VidShrink` klasörüne dokunmasın. `vidshrink-app` içine yazma: Antigravity orada çalışıyor. Çağrı biçimini `docs/olcumler/rust-kullanici-verisi.md` içine yaz ki o bağlayabilsin.

Limitin azalırsa bitirdiğin maddede dur, kalanı "yapılmadı" diye yaz. `cargo fmt --all --check` ve `cargo clippy --locked --workspace --all-targets -- -D warnings` temiz olsun. Denemediğin her şeyi "denenmedi" diye yaz.

## Kurallar

1. Plan "yok" değilse önce özeti sına: `node "C:/Users/Administrator/.claude/plugins/cache/teknesyum/teknesyum-core/0.99.2/scripts/is.js" ozet "C:\Users\Administrator\Desktop\Projeler\VidShrink\.claude\worktrees\codex-kayit-ses\docs\isler\2026-12-31-kullanici-verisi\plan.md"`. Yukarıdakiyle aynı değilse işe başlama.
2. `git status` çıktısında Yazılacak alanında senin yapmadığın değişiklik varsa işe başlama.
3. Yalnız Yazılacak alanına ve rapora yaz. Commit atma.
4. Raporun ilk satırı `Durum: BİTTİ` ya da `Durum: TAKILDI` olsun. Altına kabul komutunun ham çıktısını, plandan sapmaları ve açık soruları yaz.
