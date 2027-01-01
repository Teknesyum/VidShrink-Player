Kök: C:\Users\Administrator\Desktop\Projeler\VidShrink\.claude\worktrees\codex-kayit-ses
Plan: yok
Taban: 6cd436751
Yazılacak: rust/crates/vidshrink-app/src/app/editor_tab.rs, rust/crates/vidshrink-app/src/app/editor/, rust/crates/vidshrink-app/src/editor.rs, rust/crates/vidshrink-app/src/app.rs, rust/crates/vidshrink-locales/metinler/tr.json, rust/crates/vidshrink-locales/metinler/en.json
Kabul: cargo test --locked --manifest-path rust/Cargo.toml -p vidshrink-app
Boy: büyük
Limit: okundu 2027-01-01 13:36
Rapor: C:\Users\Administrator\Desktop\Projeler\VidShrink\.claude\worktrees\codex-kayit-ses\docs\isler\2027-01-01-duzenleyici-renk-sahne\rapor-01-codex.md

## Görev

Ses ve sessizlik maddesi denetlendi ve değişmeden birleşti. Bu dal onun üstünden açıldı; kalan üç maddeyi tamamla. Düzenleyici kısayolları bu görevden çıktı, Antigravity yapıyor.

Sıra önem sırasıdır. Her madde çalışır ve testli bitmeden sonrakine geçme:

1. **Renk.** Çekirdek: `grade`, `look`, `lut`. C#: `src/VidShrink.App/Editing/EditorView.Renk.cs`. Renk eşleme zaten var, bozma.
2. **Sahne bulma, parçalara bölme, kesim listesi.** Çekirdek: `scene_split`, `auto_split`, `cut_list` (EDL, FCPXML, metin), `project/otio`, `vidshrink_ffmpeg::edit_batch`. C#: aynı klasörde `Sahne`, `Proje`, `TeslimAyar`.
3. **Slayt gösterisi, vekil dosya, küçük resim.** Çekirdek: `slideshow`, `proxy`, `thumbnail`. C#: `Slayt`, `Vekil`, `Teslim`.
4. **Ekranda deneme (Windows).** Ses panelini ve yeni panelleri kısa bir kliple dene. Dosya seçme penceresi engel olursa klibi uygulamaya komut satırından ver. Ne yaptığını ve ne gördüğünü yaz.

Yeni işleri `app/editor/` altında konu başına bir dosyaya koy. Her değişiklik geri alınabilsin, projeye kaydolsun ve yeniden açılınca aynı gelsin. Önizlemede gösterilemeyen şey kullanıcıya söylensin. Yeni metin anahtarını `tr.json` ve `en.json` içinde `rust.ui.editor_tab` anahtarlarının hemen ardına, `rust.ui.editor.` önekiyle ekle; dosyanın başka yerine dokunma.

Antigravity aynı anda `app.rs`, `main.rs`, `app/player_tab.rs`, `app/settings_tab.rs`, `storage.rs`, `subtitles_ui.rs` ve `shortcuts_ui.rs` üzerinde çalışıyor: bunlara dokunma; `app.rs` içinde yalnız zorunlu satırı ekle.

Uzun iş arayüz iş parçacığını bekletmez, iptal edilebilir, hatası ekrana yazılır; iş bitince başka kaynak açılmışsa sonucu atılır. Renk ve ölçü yalnız `vidshrink-ui` belirteçlerinden gelir, düğmelerin ekran okuyucu adı olur. Görünen metin koda gömülmez: önce `vidshrink-locales` içinde C#'tan gelen anahtarı ara. Üst çubuğa düğme ekleme. Yeni bağımlılık yok; `Cargo.toml` ve `Cargo.lock` değişmesin. Çekirdekte eksik ya da hata bulursan değiştirme, raporda dosya:satır ile iste ve sıradaki maddeye geç.

Testler yalnız geçici klasörde çalışsın; gerçek `%APPDATA%\VidShrink` klasörüne dokunma. Ekranda denerken `VIDSHRINK_LIBMPV` değişkenini `C:/Users/Administrator/Desktop/Projeler/VidShrink/tools/libmpv/libmpv-2.dll` yap. Stres testi yapma. `cargo fmt --all --check`, `cargo clippy --locked --workspace --all-targets -- -D warnings` ve `cargo test --locked --workspace` temiz olsun. Limitin azalırsa bitirdiğin maddede dur, kalanını "yapılmadı", denemediğini "denenmedi" diye yaz ve raporu `Durum: BİTTİ` ile ver.

## Kurallar

1. Plan "yok" değilse önce özeti sına: `node "C:/Users/Administrator/.claude/plugins/cache/teknesyum/teknesyum-core/0.99.2/scripts/is.js" ozet "C:\Users\Administrator\Desktop\Projeler\VidShrink\.claude\worktrees\codex-kayit-ses\docs\isler\2027-01-01-duzenleyici-renk-sahne\plan.md"`. Yukarıdakiyle aynı değilse işe başlama.
2. `git status` çıktısında Yazılacak alanında senin yapmadığın değişiklik varsa işe başlama.
3. Yalnız Yazılacak alanına ve rapora yaz. Commit atma.
4. Raporun ilk satırı `Durum: BİTTİ` ya da `Durum: TAKILDI` olsun. Altına kabul komutunun ham çıktısını, plandan sapmaları ve açık soruları yaz.
