Kök: C:\Users\Administrator\Desktop\Projeler\VidShrink\.claude\worktrees\ag-duzenleyici
Plan: yok
Taban: 3d1ca3424
Yazılacak: rust/crates/vidshrink-app/src/app.rs, rust/crates/vidshrink-app/src/main.rs, rust/crates/vidshrink-app/src/app/player_tab.rs, rust/crates/vidshrink-app/src/app/settings_tab.rs, rust/crates/vidshrink-app/src/storage.rs, rust/crates/vidshrink-app/src/playlists_ui.rs, rust/crates/vidshrink-app/src/subtitles_ui.rs, rust/crates/vidshrink-locales/metinler/tr.json, rust/crates/vidshrink-locales/metinler/en.json, docs/olcumler/rust-gpui-liste-altyazi.md
Kabul: cargo test --locked --manifest-path rust/Cargo.toml -p vidshrink-app
Boy: orta
Limit: okundu 2027-01-01 12:58
Rapor: C:\Users\Administrator\Desktop\Projeler\VidShrink\.claude\worktrees\ag-duzenleyici\docs\isler\2027-01-01-oynatici-liste-altyazi\rapor-01-antigravity.md

## Görev

Küçült işin denetlendi ve birleşti. Denetimde düzeltilenler: çıktı adındaki tarih ve saat UTC çıkıyordu (artık yerel saat; `recorder::current_name_date`), `{sayac}` boş kalıyordu, geri yükleme ve sıfırlama sürerken uygulama ayar yazabiliyordu, iptal sürerken gelen izlenen dosya kayboluyordu, yedek bu sürümün geçmiş ve kuyruk dosyalarını kapsamıyordu. Bu dal onun üstünden açıldı.

Sıra önem sırasıdır. Her madde çalışır ve testli bitmeden sonrakine geçme:

1. **Kayıtlı oynatma listeleri.** Çekirdek hazır: `vidshrink_ffmpeg::playlists` (`in_settings`, `list`, `entries`, `save`, `rename`, `delete`, `import`, `export`). Oynatıcı sekmesinde: şimdiki kuyruğu adla kaydet, listeyi aç, yeniden adlandır, sil (onayla), içe ve dışa aktar. Eksik dosyalar listede belli olsun, oynatma onları atlasın. C# karşılığı: `src/VidShrink.App/Playback/PlayerView.AdliListeler.cs`, `PlayerView.ListeKaydet.cs`, `PlaylistsWindow.axaml.cs`.
2. **Gömülü altyazıyı dosyaya çıkar.** `vidshrink_core::subtitles::extraction` (`track`, `extension`, `build`) argümanları kurar; süreci `vidshrink-ffmpeg` içindeki hazır çağrılarla çalıştır. İptal edilebilsin, yarım dosya bırakmasın, var olan dosyanın üstüne yazmasın.
3. **Altyazı arama ve indirme.** Crate: `vidshrink-subtitles` (yol bağı `vidshrink-app/Cargo.toml` içinde hazır): `OpenSubtitles`, `FileSessionStore::beside`. C# karşılığı: `PlayerView.Subtitles.cs`, `Playback/SubtitleOptions.cs`. Anahtar ve hesap kullanıcınındır: yoksa nereden alınacağını söyle, gömülü anahtar koyma. Parola kaydedilmez, hiçbir günlüğe ya da hata metnine düşmez. İndirilen dosya videonun yanına yazılır ve oynatıcıya yüklenir; aynı adlı dosya ezilmez.
4. **Ekranda deneme (Windows).** Kısa kliplerle 1 ve 2. madde; 3. maddede anahtarsız ve ağsız durum. Ayrıca geçen görevde denenmeyenler: izlenen klasöre dosya bırakma, geri yükleme ve sıfırlama. Geri yükleme ve sıfırlamayı gerçek `%APPDATA%\VidShrink` klasöründe deneme: taşınabilir kip ya da geçici klasör kullan. Her biri için ne yaptığını ve ne gördüğünü yaz.

Kurallar: uzun iş ve ağ arayüz iş parçacığını bekletmez. Görünen metin için önce `vidshrink-locales` içindeki hazır anahtarı ara; yoksa `tr.json` ve `en.json` dosyasının **sonuna** ekle. Üst çubuğa düğme ekleme. Yeni bağımlılık ekleme; `Cargo.toml` ve `Cargo.lock` değişmesin.

Codex aynı anda düzenleyicide çalışıyor: `app/editor_tab.rs`, `app/editor/` ve `editor.rs` dosyalarına dokunma. `app.rs` ve `main.rs` içinde yalnız gereken satırları değiştir, başka satırı taşıma ya da biçimleme.

Haftalık limitin düşük: bitirdiğin maddede durabilirsin, kalanını "yapılmadı" diye yaz. `cargo fmt --all --check` ve `cargo clippy --locked --workspace --all-targets -- -D warnings` temiz olsun. Denemediğin her şeyi "denenmedi" diye yaz.

## Kurallar

1. Plan "yok" değilse önce özeti sına: `node "C:/Users/Administrator/.claude/plugins/cache/teknesyum/teknesyum-core/0.99.2/scripts/is.js" ozet "C:\Users\Administrator\Desktop\Projeler\VidShrink\.claude\worktrees\ag-duzenleyici\docs\isler\2027-01-01-oynatici-liste-altyazi\plan.md"`. Yukarıdakiyle aynı değilse işe başlama.
2. `git status` çıktısında Yazılacak alanında senin yapmadığın değişiklik varsa işe başlama.
3. Yalnız Yazılacak alanına ve rapora yaz. Commit atma.
4. Raporun ilk satırı `Durum: BİTTİ` ya da `Durum: TAKILDI` olsun. Altına kabul komutunun ham çıktısını, plandan sapmaları ve açık soruları yaz.
