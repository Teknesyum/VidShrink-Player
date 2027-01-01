Kök: C:\Users\Administrator\Desktop\Projeler\VidShrink\.claude\worktrees\codex-kayit-ses
Plan: yok
Taban: 644dfa775
Yazılacak: rust/crates/vidshrink-app/src/app/editor_tab.rs, rust/crates/vidshrink-app/src/app/editor, rust/crates/vidshrink-app/src/editor.rs, rust/crates/vidshrink-app/src/app.rs, rust/crates/vidshrink-app/src/main.rs, rust/crates/vidshrink-locales/metinler/tr.json, rust/crates/vidshrink-locales/metinler/en.json
Kabul: cargo test --locked --manifest-path rust/Cargo.toml -p vidshrink-app
Boy: büyük
Limit: okundu 2027-01-01 13:04
Rapor: C:\Users\Administrator\Desktop\Projeler\VidShrink\.claude\worktrees\codex-kayit-ses\docs\isler\2027-01-01-duzenleyici-ses-renk\rapor-01-codex.md

## Görev

Amaç: Rust düzenleyici sekmesinde önceki görevden (`docs/isler/2027-01-01-duzenleyici-arayuz/`) kalan maddeleri tamamlamak. 1. ve 2. maddelerin denetlendi, bir düzeltmeyle birleşti: ara klipler `project_store_dir(storage)/ara-klipler` altına yazılıyor, çünkü `prune_project_stills` yalnız orayı temizliyor. Bu dal onun üstünden açıldı.

Vuruşa oturtma görev metninin hatasıydı: C#'ta da çekirdekte de yok, yapılmayacak. `src/VidShrink.App/Editing/EditorView.Muzik.cs` ne yapıyorsa o kadarı isteniyor.

Çekirdekte olanı arayüzde yeniden yazma. Çekirdekte eksik ya da hata bulursan değiştirme, raporda dosya:satır ile iste ve o parçayı atlayıp sıradaki maddeye geç: tek eksik yüzünden bütün görev durmasın. Yeni işleri `app/editor/` altında konu başına bir dosyaya koy.

Sıra önem sırasıdır. Her madde çalışır ve testli bitmeden sonrakine geçme:

1. **Ses.** Çekirdek: `audio`, `export/mixing`, `music`, `silence`; tarama `vidshrink_ffmpeg::edit_media`. Müzik ekleme (oynatma başına, sona sığmazsa başa; eski kısma ayarları korunur), düzey, kısma (duck) miktarı ve hızı, ek ses parçaları, sessizlik ve siyah bulma ile kesme. C#: `Ses`, `Muzik`, `Sessizlik`.
2. **Renk.** Çekirdek: `grade`, `look`, `lut`. C#: `Renk`. Renk eşleme zaten var, bozma.
3. **Sahne bulma, parçalara bölme, kesim listesi.** Çekirdek: `scene_split`, `auto_split`, `cut_list` (EDL, FCPXML, metin), `project/otio`, `vidshrink_ffmpeg::edit_batch`. C#: `Sahne`, `Proje`, `TeslimAyar`.
4. **Slayt gösterisi, vekil dosya, küçük resim.** Çekirdek: `slideshow`, `proxy`, `thumbnail`. C#: `Slayt`, `Vekil`, `Teslim`.
5. **Düzenleyici kısayolları.** `vidshrink_userdata::keymap` `Map::Editor`: düzenleyici tuşları sabit değil bu haritadan okunsun. Kısayol değiştirme penceresi bu görevde yok.

Arayüz kuralları:
- Uzun iş arayüz iş parçacığını bekletmez, iptal edilebilir ve hatası ekrana yazılır. İş bitince başka kaynak açılmışsa sonucu atılır.
- Her değişiklik geri alınabilir, projeye kaydolur ve yeniden açılınca aynı gelir. Önizlemede gösterilemeyen şey kullanıcıya söylenir.
- Renk ve ölçü yalnız `vidshrink-ui` belirteçlerinden gelir. Düğmelerin ekran okuyucu adı olur.
- Görünen metin koda gömülmez: önce `vidshrink-locales` içinde C#'tan gelen anahtarı ara. Yoksa `metinler/tr.json` ve `en.json` içine, `rust.ui.editor_tab` anahtarlarının hemen ardına, `rust.ui.editor.` önekiyle ekle. Bu iki dosyanın başka yerine dokunma.
- Üst çubuğa düğme ekleme.

Antigravity aynı anda `app.rs`, `main.rs`, `app/player_tab.rs`, `app/settings_tab.rs`, `storage.rs`, `playlists_ui.rs` ve `subtitles_ui.rs` üzerinde çalışıyor: son beşine dokunma, `app.rs` ve `main.rs` içinde yalnız zorunlu satırları ekle, başka satırı taşıma ya da biçimleme. Yeni bağımlılık ekleme, `Cargo.toml` ve `Cargo.lock` değişmesin.

Testler yalnız geçici klasörde çalışsın; gerçek `%APPDATA%\VidShrink` klasörüne dokunma. Ekranda deneme yapabiliyorsan `VIDSHRINK_LIBMPV` değişkenini `C:/Users/Administrator/Desktop/Projeler/VidShrink/tools/libmpv/libmpv-2.dll` yap, kısa bir kliple dene ve ne gördüğünü yaz. Stres testi yapma.

5 saatlik limitin azalırsa bitirdiğin maddede dur, kalanını "yapılmadı" diye yaz ve raporu `Durum: BİTTİ` ile ver: yarım madde bırakma. `cargo fmt --all --check`, `cargo clippy --locked --workspace --all-targets -- -D warnings` ve `cargo test --locked --workspace` temiz olsun. `vidshrink-update` testleri dosya paylaşım hatasıyla (OS 32) düşerse bir kez ayrı koş ve iki sonucu da yaz. Denemediğin her şeyi "denenmedi" diye yaz.

## Kurallar

1. Plan "yok" değilse önce özeti sına: `node "C:/Users/Administrator/.claude/plugins/cache/teknesyum/teknesyum-core/0.99.2/scripts/is.js" ozet "C:\Users\Administrator\Desktop\Projeler\VidShrink\.claude\worktrees\codex-kayit-ses\docs\isler\2027-01-01-duzenleyici-ses-renk\plan.md"`. Yukarıdakiyle aynı değilse işe başlama.
2. `git status` çıktısında Yazılacak alanında senin yapmadığın değişiklik varsa işe başlama.
3. Yalnız Yazılacak alanına ve rapora yaz. Commit atma.
4. Raporun ilk satırı `Durum: BİTTİ` ya da `Durum: TAKILDI` olsun. Altına kabul komutunun ham çıktısını, plandan sapmaları ve açık soruları yaz.
