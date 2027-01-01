Kök: C:\Users\Administrator\Desktop\Projeler\VidShrink\.claude\worktrees\ag-duzenleyici
Plan: yok
Taban: 6cd436751
Yazılacak: rust/crates/vidshrink-app/src/app.rs, rust/crates/vidshrink-app/src/main.rs, rust/crates/vidshrink-app/src/app/player_tab.rs, rust/crates/vidshrink-app/src/app/settings_tab.rs, rust/crates/vidshrink-app/src/storage.rs, rust/crates/vidshrink-app/src/subtitles_ui.rs, rust/crates/vidshrink-app/src/shortcuts_ui.rs, rust/crates/vidshrink-locales/metinler/tr.json, rust/crates/vidshrink-locales/metinler/en.json
Kabul: cargo test --locked --manifest-path rust/Cargo.toml -p vidshrink-app
Boy: orta
Limit: okundu 2027-01-01 13:36
Rapor: C:\Users\Administrator\Desktop\Projeler\VidShrink\.claude\worktrees\ag-duzenleyici\docs\isler\2027-01-01-kisayollar\rapor-01-antigravity.md

## Görev

Önceki görevin denetlendi ve birleşti. İki düzeltme yaptım: arama artık dosya özetini de yolluyor; arama ya da indirme sürerken video değişirse sonuç yeni videoya uygulanmıyor. Bu dal onun üstünden açıldı.

Sıra önem sırasıdır. Her madde çalışır ve testli bitmeden sonrakine geçme:

1. **Tuşlar haritadan okunsun.** Çekirdek hazır: `vidshrink_userdata::keymap` (`Map::Player`, `Map::Shell`, `Map::Editor`, `defaults`, `load`, `slots`, `Input`). Bugün tuşlar `app.rs` içindeki `on_key_down` kolunda sabit. Oynatıcı, kabuk ve düzenleyici tuşları bu haritadan okunsun; basılan tuşu `Input` türüne çeviren tek işlev olsun. Haritada komutu olup uygulamada karşılığı olmayanları raporda listele. Metin kutusu açıkken kısayol çalışmasın; bugünkü tuşların davranışı bozulmasın. C#: `Playback/Keymap.cs`, `Playback/ShellKeymap.cs`, `Editing/EditorKeymap.cs`.
2. **Kısayol değiştirme ekranı.** Ayarlar sekmesinde üç harita için liste: tuşu değiştir, kaldır, varsayılana dön. Çakışma `conflicts` ile bulunup kullanıcıya söylensin, sessizce ezilmesin. `assign`, `unbind`, `reset`, `save` hazır. C#: `Playback/PlayerShortcutsPanel.axaml.cs`, `ShellShortcutsPanel.axaml.cs`, `ShortcutKeyButton.cs`, `Editing/EditorShortcutsPanel.axaml.cs`.
3. **Gömülü altyazı seçimi.** Çıkarma bugün hep ilk altyazıyı alıyor (`start_subtitle_extract` içinde sabit `0`). Birden fazla varsa kullanıcı dil ve başlığa bakarak seçsin.
4. **Ekranda deneme (Windows).** Kısa kliplerle 1, 2 ve 3; geçen görevde denenmeyen liste kaydetme, altyazı çıkarma ve anahtarsız arama. Taşınabilir kip ya da geçici klasör kullan. Her biri için ne yaptığını ve ne gördüğünü yaz.

Yeni ekranı `shortcuts_ui.rs` içine koy. Yeni metin anahtarını `tr.json` ve `en.json` dosyasının **sonuna** ekle.

Codex aynı anda düzenleyicide çalışacak: `app/editor_tab.rs`, `app/editor/` ve `editor.rs` dosyalarına dokunma. Düzenleyici komutunun çağıracağı işlev orada yoksa raporda iste. `app.rs` ve `main.rs` içinde yalnız gereken satırları değiştir.

Uzun iş arayüz iş parçacığını bekletmez, iptal edilebilir, hatası ekrana yazılır; iş bitince başka kaynak açılmışsa sonucu atılır. Renk ve ölçü yalnız `vidshrink-ui` belirteçlerinden gelir, düğmelerin ekran okuyucu adı olur. Görünen metin koda gömülmez: önce `vidshrink-locales` içinde C#'tan gelen anahtarı ara. Üst çubuğa düğme ekleme. Yeni bağımlılık yok; `Cargo.toml` ve `Cargo.lock` değişmesin. Çekirdekte eksik ya da hata bulursan değiştirme, raporda dosya:satır ile iste ve sıradaki maddeye geç.

Testler yalnız geçici klasörde çalışsın; gerçek `%APPDATA%\VidShrink` klasörüne dokunma. Ekranda denerken `VIDSHRINK_LIBMPV` değişkenini `C:/Users/Administrator/Desktop/Projeler/VidShrink/tools/libmpv/libmpv-2.dll` yap. Stres testi yapma. `cargo fmt --all --check`, `cargo clippy --locked --workspace --all-targets -- -D warnings` ve `cargo test --locked --workspace` temiz olsun. Limitin azalırsa bitirdiğin maddede dur, kalanını "yapılmadı", denemediğini "denenmedi" diye yaz ve raporu `Durum: BİTTİ` ile ver.

## Kurallar

1. Plan "yok" değilse önce özeti sına: `node "C:/Users/Administrator/.claude/plugins/cache/teknesyum/teknesyum-core/0.99.2/scripts/is.js" ozet "C:\Users\Administrator\Desktop\Projeler\VidShrink\.claude\worktrees\ag-duzenleyici\docs\isler\2027-01-01-kisayollar\plan.md"`. Yukarıdakiyle aynı değilse işe başlama.
2. `git status` çıktısında Yazılacak alanında senin yapmadığın değişiklik varsa işe başlama.
3. Yalnız Yazılacak alanına ve rapora yaz. Commit atma.
4. Raporun ilk satırı `Durum: BİTTİ` ya da `Durum: TAKILDI` olsun. Altına kabul komutunun ham çıktısını, plandan sapmaları ve açık soruları yaz.
