Kök: C:\Users\Administrator\Desktop\Projeler\VidShrink\.claude\worktrees\ag-duzenleyici
Plan: yok
Taban: 72510d44e
Yazılacak: rust/crates/vidshrink-app/src/app.rs, rust/crates/vidshrink-app/src/main.rs, rust/crates/vidshrink-app/src/app/shrink_tab.rs, rust/crates/vidshrink-app/src/app/settings_tab.rs, rust/crates/vidshrink-app/src/app/recorder_tab.rs, rust/crates/vidshrink-app/src/shrink.rs, rust/crates/vidshrink-app/src/storage.rs, rust/crates/vidshrink-app/src/core_bridges.rs, rust/crates/vidshrink-locales/metinler/tr.json, rust/crates/vidshrink-locales/metinler/en.json, docs/olcumler/rust-gpui-kucult-tamam.md
Kabul: cargo test --locked --manifest-path rust/Cargo.toml -p vidshrink-app
Boy: orta
Limit: okundu 2027-01-01 12:31
Rapor: C:\Users\Administrator\Desktop\Projeler\VidShrink\.claude\worktrees\ag-duzenleyici\docs\isler\2027-01-01-kucult-tamam\rapor-01-antigravity.md

## Görev

Klasör izleme ve ön ayar işin denetlendi, iki düzeltmeyle birleşti: kayıtlı ön ayar dosyası bozukken içe aktarma ve silme onun üzerine yazıyordu (artık diskten okuyor ve hata veriyor), izleme hatası da iki kez sarılıyordu. Bu dal onun üstünden açıldı.

Sıra önem sırasıdır. Her madde çalışır ve testli bitmeden sonrakine geçme:

1. **İzlenen dosya kendiliğinden işlensin.** Şimdi bulunan dosya yalnız listeye düşüyor. Ayrıca kodlama listenin kopyasıyla başladığı için (`shrink_tab.rs`, `self.shrink_queue.clone()`), koşu sırasında gelen dosya o koşuya girmiyor. C#'ta (`src/VidShrink.App/ShrinkJobWindow.Izleme.cs`, `AcceptWatched`, `SaveWatch`, `WatchLost`) bulunan dosya sıraya girip işlenir, çalışan ya da bekleyen dosya ikinci kez alınmaz, klasör ve açık/kapalı seçimi kaydedilir ve sonraki açılışta izleme sürer. Klasör kaybolunca kayıtlı seçim silinmez. Rust'ta aynısı olsun; biten dosya yeniden kodlanmasın.
2. **Ön ayarın taşımadığı alanlar.** `PresetProfile` içindeki `audio_kbps`, `max_short_edge` ve hedef boyutsuz ön ayar (`target_mb: None`, `size_capped: false`) uygulanınca sessizce yok sayılıyor; HandBrake özeti ise bunları "aktarıldı" diye gösteriyor. C# karşılığı: `MainWindow.OnAyar.cs` `ApplyUserPreset` ve `CurrentPreset`. Ses hızı için çekirdekte `PlanOptions::locked_audio_kbps` hazır: Küçült ayarlarına ses hızı seçimi ekle, kaydet ve uygula. Çekirdekte karşılığı olmayan alanı uydurma: uygulanamadığını kullanıcıya söyle ve raporda iste.
3. **Kullanıcı verisi.** Crate: `vidshrink-userdata` (yol bağı `vidshrink-app/Cargo.toml` içinde hazır).
   - Açılışta ayarlar okunmadan önce `DataFolder::recover_import`, ayar dosyası bozuksa `recover_settings`. Sonucu kullanıcıya söyle.
   - Ayarlar sekmesinde yedek al, yedekten geri yükle, sıfırla (`archive::DataFolder::{export, import, reset}`). Geri yükleme ve sıfırlama onay ister ve sonrasında uygulamanın eski ayarı geri yazmasını engeller.
   - Kaydedici sekmesinde son kayıtlar (`history::list`): aç, klasörde göster.
   - Çıktı adı şablonu (`naming`): ayarlarda alan, canlı örnek, geçersiz kalıpta hata. Küçült çıktısı bu adı kullansın.
4. **Ekranda deneme (Windows).** Kısa kliplerle 1, 2 ve 3. madde; ayrıca geçen görevde denenmeyenler: kuyrukta ilk öğeyi silme, kalite aramayı başlatma ve iptal. Her biri için ne yaptığını ve ne gördüğünü yaz. Geri yükleme ve sıfırlamayı gerçek `%APPDATA%\VidShrink` klasöründe deneme: taşınabilir kip ya da geçici klasör kullan.

Kurallar: uzun iş arayüz iş parçacığını bekletmez. Görünen metin için önce `vidshrink-locales` içindeki hazır anahtarı ara; yoksa `tr.json` ve `en.json` dosyasının **sonuna** ekle. Üst çubuğa düğme ekleme. Yeni bağımlılık ekleme, `Cargo.toml` ve `Cargo.lock` değişmesin.

Codex aynı anda düzenleyicide çalışıyor: `app/editor_tab.rs`, `app/editor/` ve `editor.rs` dosyalarına dokunma. `app.rs` içinde yalnız gereken satırları değiştir, başka satırı taşıma ya da biçimleme.

Limitin azalırsa bitirdiğin maddede dur, kalanını "yapılmadı" diye yaz. `cargo fmt --all --check` ve `cargo clippy --locked --workspace --all-targets -- -D warnings` temiz olsun. Denemediğin her şeyi "denenmedi" diye yaz.

## Kurallar

1. Plan "yok" değilse önce özeti sına: `node "C:/Users/Administrator/.claude/plugins/cache/teknesyum/teknesyum-core/0.99.2/scripts/is.js" ozet "C:\Users\Administrator\Desktop\Projeler\VidShrink\.claude\worktrees\ag-duzenleyici\docs\isler\2027-01-01-kucult-tamam\plan.md"`. Yukarıdakiyle aynı değilse işe başlama.
2. `git status` çıktısında Yazılacak alanında senin yapmadığın değişiklik varsa işe başlama.
3. Yalnız Yazılacak alanına ve rapora yaz. Commit atma.
4. Raporun ilk satırı `Durum: BİTTİ` ya da `Durum: TAKILDI` olsun. Altına kabul komutunun ham çıktısını, plandan sapmaları ve açık soruları yaz.
