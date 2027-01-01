Kök: C:\Users\Administrator\Desktop\Projeler\VidShrink\.claude\worktrees\codex-kayit-ses
Plan: yok
Taban: 72510d44e
Yazılacak: rust/crates/vidshrink-app/src/app/editor_tab.rs, rust/crates/vidshrink-app/src/app/editor, rust/crates/vidshrink-app/src/editor.rs, rust/crates/vidshrink-app/src/app.rs, rust/crates/vidshrink-app/src/main.rs, rust/crates/vidshrink-locales/metinler/tr.json, rust/crates/vidshrink-locales/metinler/en.json
Kabul: cargo test --locked --manifest-path rust/Cargo.toml -p vidshrink-app
Boy: büyük
Limit: okundu 2027-01-01 12:31
Rapor: C:\Users\Administrator\Desktop\Projeler\VidShrink\.claude\worktrees\codex-kayit-ses\docs\isler\2027-01-01-duzenleyici-arayuz\rapor-01-codex.md

## Görev

Amaç: Rust düzenleyici sekmesini C# düzenleyicisinin düzeyine çıkarmak. Çekirdek hazır ve C# ile eşlenmiş durumda, ama arayüz çoğunu çağırmıyor. Kullanıcı verisi işin denetlendi, iki düzeltmeyle birleşti (bağlantılı üst klasör reddediliyordu; bozuk defterden sonra kayıt yazılamıyordu). Bu dal onun üstünden açıldı.

Önce `editor_tab.rs`, `editor.rs` ve aşağıdaki çekirdek modüllerini oku. Çekirdekte olanı arayüzde yeniden yazma; çekirdekte eksik ya da hata bulursan değiştirme, raporda dosya:satır ile iste. Dosya büyümesin diye yeni işleri `app/editor/` altında konu başına bir dosyaya koy. C# davranışının kaynağı her maddede yazıyor (`src/VidShrink.App/Editing/EditorView.*.cs`).

Sıra önem sırasıdır. Her madde çalışır ve testli bitmeden sonrakine geçme:

1. **Geçişler ve kliplerin ayarı.** Çekirdek: `edit/transition`, `motion`, `keyframes`, `ramp`, `speed`, `effects`. C#: `Gecis`, `Donusum`, `Klip`, `Konum`.
2. **Yazı klibi, katman ve durağan kare.** Çekirdek: `text`, `text_fonts`, `layer`, `still`. C#: `Metin`, `Katman`, `Durgun`, `DurgunAyar`.
3. **Ses.** Çekirdek: `audio`, `export/mixing`, `music`, `silence`. Müzik ekleme, vuruşa oturtma, sessizlik bulma ve kesme. C#: `Ses`, `Muzik`, `Sessizlik`.
4. **Renk.** Çekirdek: `grade`, `look`, `lut`. C#: `Renk`. Renk eşleme zaten var, bozma.
5. **Sahne bulma, parçalara bölme, kesim listesi.** Çekirdek: `scene_split`, `auto_split`, `cut_list` (EDL, FCPXML, metin), `project/otio`, `vidshrink_ffmpeg::edit_batch`. C#: `Sahne`, `Proje`, `TeslimAyar`.
6. **Slayt gösterisi, vekil dosya, küçük resim.** Çekirdek: `slideshow`, `proxy`, `thumbnail`. C#: `Slayt`, `Vekil`, `Teslim`.
7. **Düzenleyici kısayolları.** `vidshrink_userdata::keymap` `Map::Editor`: düzenleyici tuşları sabit değil bu haritadan okunsun. Kısayol değiştirme penceresi bu görevde yok.

Arayüz kuralları:
- Uzun iş (ffmpeg, sahne bulma, vekil üretimi) arayüz iş parçacığını bekletmez, iptal edilebilir ve hatası ekrana yazılır.
- Her değişiklik geri alınabilir, projeye kaydolur ve yeniden açılınca aynı gelir. Önizleme ile dışa aktarma aynı sonucu verir; önizlemede gösterilemeyen şey kullanıcıya söylenir.
- Renk ve ölçü yalnız `vidshrink-ui` belirteçlerinden gelir. Düğmelerin ekran okuyucu adı olur.
- Görünen metin koda gömülmez: önce `vidshrink-locales` içinde C#'tan gelen anahtarı ara (42 dilde hazır). Yoksa `metinler/tr.json` ve `en.json` içine, `rust.ui.editor_tab` anahtarlarının hemen ardına, `rust.ui.editor.` önekiyle ekle. Bu iki dosyanın başka yerine dokunma.
- Üst çubuğa düğme ekleme.

Antigravity aynı anda `vidshrink-app` içinde `app/shrink_tab.rs`, `shrink.rs`, `storage.rs`, ayarlar ve kaydedici sekmesinde çalışıyor: onlara dokunma. `app.rs` ve `main.rs` içinde yalnız zorunlu alan, modül ve çağrı satırlarını ekle, başka satırı taşıma ya da biçimleme. Yeni bağımlılık ekleme; `vidshrink-userdata` yol bağı hazır, `Cargo.toml` ve `Cargo.lock` değişmesin.

Testler yalnız geçici klasörde çalışsın; gerçek `%APPDATA%\VidShrink` klasörüne dokunma. Ekranda deneme yapabiliyorsan kısa bir kliple her maddeyi dene ve ne gördüğünü yaz. Stres testi yapma.

Limitin azalırsa bitirdiğin maddede dur, kalanını "yapılmadı" diye yaz: yarım madde bırakma. `cargo fmt --all --check`, `cargo clippy --locked --workspace --all-targets -- -D warnings` ve `cargo test --locked --workspace` temiz olsun. Denemediğin her şeyi "denenmedi" diye yaz.

## Kurallar

1. Plan "yok" değilse önce özeti sına: `node "C:/Users/Administrator/.claude/plugins/cache/teknesyum/teknesyum-core/0.99.2/scripts/is.js" ozet "C:\Users\Administrator\Desktop\Projeler\VidShrink\.claude\worktrees\codex-kayit-ses\docs\isler\2027-01-01-duzenleyici-arayuz\plan.md"`. Yukarıdakiyle aynı değilse işe başlama.
2. `git status` çıktısında Yazılacak alanında senin yapmadığın değişiklik varsa işe başlama.
3. Yalnız Yazılacak alanına ve rapora yaz. Commit atma.
4. Raporun ilk satırı `Durum: BİTTİ` ya da `Durum: TAKILDI` olsun. Altına kabul komutunun ham çıktısını, plandan sapmaları ve açık soruları yaz.
