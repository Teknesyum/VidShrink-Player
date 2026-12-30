Kök: C:\Users\Administrator\Desktop\Projeler\VidShrink\.claude\worktrees\ag-duzenleyici
Plan: yok
Taban: 3ac5e730f
Yazılacak: rust/crates/vidshrink-app, rust/crates/vidshrink-ui, rust/crates/vidshrink-locales/metinler, rust/Cargo.lock, docs/olcumler/rust-gpui-kaydedici.md
Kabul: cargo test --locked --manifest-path rust/Cargo.toml -p vidshrink-app -p vidshrink-ui -p vidshrink-mpv -p vidshrink-locales -p vidshrink-cli
Boy: büyük
Rapor: C:\Users\Administrator\Desktop\Projeler\VidShrink\.claude\worktrees\ag-duzenleyici\docs\isler\2026-12-30-kaydedici-sekmesi\rapor-01-antigravity.md

## Görev

Önceki işin denetlendi, düzeltildi ve itildi. Bu dal, Codex'in son işiyle birleşik kodun üstünde. Denetimde değişenler sonda, işe başlamadan oku.

Amaç: Kaydedici sekmesi gerçekten kayıt yapsın. Kayıt çekirdeği hazır: `rust/crates/vidshrink-recorder`, çağrı tablosu `docs/olcumler/rust-kaydedici-arayuz.md`. Davranışın cevap anahtarı C#: `src/VidShrink.App/Recorder/RecorderView*.cs`. Metinler 42 dilde hazır: `src/VidShrink.App/Locales/<dil>/recorder.json`; karşılığı varsa yeni anahtar açma.

Sırayla yap; limitin azalırsa bitirdiğin maddede dur ve kalanı raporda söyle.

1. **İşçi.** `src/recorder.rs`: oturum, tekrar ve aygıt sorguları tek arka plan işçisinde koşar, arayüz iş parçacığı hiç beklemez. Teslim iptal edilebilir (`finish_with_cancel`). Pencere kapanırken süren kayıt düzgün bitirilir, yarım dosya bırakılmaz.
2. **Hedef.** Ekran, pencere, bölge, yalnız ses, kamera. Ekran ve pencere listesi Rust'ta yok; C# karşılığı `RecorderWindows.cs` ve `DdaOutputs.cs`. Bunları uygulama sandığına yaz. Bölge için ekranı kaplayan seçim penceresi yeterli, düzenleme tutamaçları sonraki göreve kalır.
3. **Ayarlar.** Kapsayıcı, kare hızı, kalite ya da bit hızı, ölçek, imleç, mikrofon, sistem sesi (aygıt listesindeki loopback girdisi), çıktı klasörü. C#'taki `RecorderSettings.cs` alan adları ve varsayılanları. `arguments::validate` hataları kullanıcının dilinde görünür, geçersiz istekte Başlat kapalıdır.
4. **Akış.** Geri sayım, başlat, duraklat, sürdür, bitir, iptal; süre, boyut, düşen kare; bölüm işareti; ekran görüntüsü (`snapshot`); bas-konuş düğmesi (`set_microphone`). Ses aygıtı değişir ya da kaybolursa `system_audio_state()` durumu gösterilir. `RecordOutcome::Partial` kullanıcıya söylenir. Açılışta yarım kayıt varsa kurtarma önerilir, kendiliğinden silinmez.
5. **Anında tekrar.** Aç, kapat, son N saniyeyi kaydet.
6. **Bitince.** Oynatıcıda aç, Küçült'e gönder, Düzenleyici'de aç, klasörü göster.
7. **Dış komut.** `AppControlHost::start_recording` ve `stop_recording` gerçek kayda bağlanır, `RecorderNotWired` kalkar. Uyku engeli kayıt sürerken açıktır.

Bu görevde yok: ses çalan uygulamayı seçme, ses seviyesi göstergesi, genel kısayollar, tıklama ve tuş gösterimi (Codex çekirdeğini yazıyor, düğmesini koyma); mini şerit, ekrana çizim, prompter, büyüteç (sonraki görev). `vidshrink-recorder` sandığına yazma, Codex orada çalışıyor; eksik bulduğun çağrıyı raporda iste.

Testler: işçi sahte `RecordingBackend` ile (başlat, duraklat, bitir, iptal, çöken kayıt, kapanış); ayar göçü; ekran ve pencere listesinin boş dönmediği yerel test CI'da ekran yoksa atlanır. Bir kez de gerçek ekranı 5 saniye kaydet, çıkan dosyanın süresini ve kare sayısını ffprobe ile rapora yaz, dosyayı sil. Stres testi yok.

Teslimden önce `cargo fmt --all --check` ve `cargo clippy --locked --workspace --all-targets -- -D warnings` temiz olsun, sonucunu rapora yaz.

### Önceki işte denetimin değiştirdikleri

- İkinci kopya açılınca pencere öne gelmiyordu; `OpenPaths` artık `activate_window` çağırıyor.
- `submit_shrink` kullanıcının kuyruğunu ezip iş sürerken de "tamam" dönüyordu; artık `start_shrink_with` ile kuyruğa dokunmuyor, iş varken `false` dönüyor.
- Yeni pencerede bütün veri klasörü pencereye özel kopyaya gidiyor ve kapanışta siliniyordu. Artık yalnız ayar, geçmiş ve oynatma kuyruğu `window_dir` içinde; proje, ön ayar ve kuyruk kaydı ortak `storage_dir` içinde. Kaydedici ayarı da `window_dir`e yazılsın.
- Yeni pencere sessiz güncelleme başlatmıyor.
- `trim_output_manual_respects_cancel` testi Türkçe metne bakıyordu, dil değiştiren testle yarışıyordu. Testlerde etkin dilin metnine bakma.

## Kurallar

1. Plan "yok" değilse önce özeti sına: `node "C:/Users/Administrator/.claude/plugins/cache/teknesyum/teknesyum-core/0.97.0/scripts/is.js" ozet "C:\Users\Administrator\Desktop\Projeler\VidShrink\.claude\worktrees\ag-duzenleyici\docs\isler\2026-12-30-kaydedici-sekmesi\plan.md"`. Yukarıdakiyle aynı değilse işe başlama.
2. `git status` çıktısında Yazılacak alanında senin yapmadığın değişiklik varsa işe başlama.
3. Yalnız Yazılacak alanına ve rapora yaz. Commit atma.
4. Raporun ilk satırı `Durum: BİTTİ` ya da `Durum: TAKILDI` olsun. Altına kabul komutunun ham çıktısını, plandan sapmaları ve açık soruları yaz.
