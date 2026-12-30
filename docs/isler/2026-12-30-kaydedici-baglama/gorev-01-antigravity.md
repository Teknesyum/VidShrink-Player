Kök: C:\Users\Administrator\Desktop\Projeler\VidShrink\.claude\worktrees\ag-duzenleyici
Plan: yok
Taban: 8bb8c847a
Yazılacak: rust/crates/vidshrink-app, rust/crates/vidshrink-ui, rust/crates/vidshrink-locales/metinler, rust/Cargo.lock, docs/olcumler/rust-gpui-kaydedici.md
Kabul: cargo test --locked --manifest-path rust/Cargo.toml -p vidshrink-app -p vidshrink-ui -p vidshrink-mpv -p vidshrink-locales -p vidshrink-cli
Boy: büyük
Rapor: C:\Users\Administrator\Desktop\Projeler\VidShrink\.claude\worktrees\ag-duzenleyici\docs\isler\2026-12-30-kaydedici-baglama\rapor-01-antigravity.md

## Görev

Kaydedici sekmen denetlendi, düzeltildi, itildi. Bu dal Codex'in yardımcılarıyla birleşik kodun üstünde. Denetimde değişenler sonda, işe başlamadan oku.

Amaç: hazır çekirdek parçalarını arayüze bağlamak. Çağrı tablosu `docs/olcumler/rust-kaydedici-arayuz.md`. Cevap anahtarı C#: `src/VidShrink.App/Recorder`. Karşılığı olan metin için yeni anahtar açma.

Sırayla yap; limitin azalırsa bitirdiğin maddede dur, kalanı raporda söyle.

1. **Uygulama sesi.** Ses listesine `app_audio::compose` sonuçları girsin; listeleme işçide koşsun, hatırlanan uygulama kapalıysa da listede kalsın.
2. **Ses seviyesi.** `level::LevelSource` her seçili aygıt için; gösterge yalnız Kaydedici sekmesi görünürken ölçsün, sekmeden çıkınca kaynak bırakılsın.
3. **Genel kısayollar.** `hotkeys::GlobalHotkeys`; Ayarlar'da değiştirme, çakışma ve kaydolamayan kısayolu gösterme. Bas-konuş gerçek basılı tutma olsun: `Pressed` açar, `Released` kapatır; düğme de aynı davransın, basılıyken pencere odağı giderse kapansın.
4. **Tıklama, imleç vurgusu, tuş başlığı.** `input::InputHooks`; gösterim penceresi tıklamayı geçirir. Tuş başlığı varsayılan kapalı, açılınca C#'taki uyarı metni görünür. Kanca yalnız kayıt sürerken açık.
5. **Yakalamadan gizleme.** Kendi kayıt şeridimiz `desktop::exclude_from_capture` ile kayda girmesin; destek yoksa söylensin. Tıklama ve tuş gösterimi kayda girer, onlara uygulama.
6. **Masaüstü simgeleri.** `DesktopIconGuard` oturumla yaşar; bitiş, iptal, çökme ve pencere kapanışında bırakılır. Açılışta `recover_icons` çağrılır.
7. **Çalma listesi.** Uygulamadaki `playlist.rs` okuma ve yazmayı `vidshrink_core::playlist` ile yapsın, ikinci çözücü kalmasın.
8. **Kaydedicideki küçük eksikler.** aygıt ve kamera yoklaması süren kaydın işçisini bekletmesin; ekran görüntüsü iptal edilebilsin; çıktı adı geri sayım bitince alınsın; aynı `poll` hatası her turda yeniden yazılmasın; sonuç kartı dosyaya her çizimde bakmasın; kapanışta teslim bekleyişi sınırsız olmasın, süre dolarsa yarım kayıt kurtarılabilir kalsın.

9. **Mini şerit.** `RecorderMini.axaml` ve `RecorderView.Mini.cs`: kayıt sürerken küçük, taşınabilir, üstte duran şerit; süre, duraklat, bitir, bas-konuş. Kayda girmez (5. madde).
10. **Prompter.** `RecorderPrompter.axaml.cs` ve `RecorderView.Prompter.cs`: metin, hız, yazı boyu, kayda girmeme.

Bu görevde yok: ekrana çizim, büyüteç, bölge tutamaçları, altyazı arama ekranı, `localize_validation_error` (Codex hata türünü yazıyor, sonra bağlanacak). `vidshrink-recorder` sandığına yazma, Codex orada çalışıyor; eksik çağrıyı raporda iste.

Testler: bas-konuş basma, bırakma ve odak kaybı; simge koruyucusunun her çıkış yolunda bırakıldığı; seviye kaynağının sekmeden çıkınca kapandığı; kısayol ayarının gidiş dönüşü; çalma listesi gidiş dönüşü. Gerçek simge gizlemeyi ve gerçek kancayı testte açma. Stres testi yok.

Raporda denetimi kısaltan bir tablo olsun: her madde için C# dosya:satır, Rust dosya:satır, onu sınayan test, denenmeyen. Tesliminden önce kendi değişikliğini bir kez baştan oku; veri kaybı, arayüzü bekletme ve kapanışta açık kalan kaynak ara, bulduğunu düzelt ve rapora yaz.

Teslimden önce `cargo fmt --all --check` ve `cargo clippy --locked --workspace --all-targets -- -D warnings` temiz olsun, sonucunu rapora yaz.

### Önceki işte denetimin değiştirdikleri

- Teslim düşünce ya da iptal edilince çekim kayboluyordu. Yeni `RecorderPhase::Undelivered` çekimi tutuyor; kullanıcı yeniden dener ya da vazgeçer. Kapanışta teslim düşerse yarım kayıt kurtarılabilir kalıyor.
- Çıktı adındaki saat UTC'ydi, artık yerel saat.
- Kayıt sürerken arayüz her karede yeniden çiziliyordu. Artık 150 ms'lik `watch_recorder` yalnız `fingerprint()` değişince çizdiriyor; kayıt için `needs_next_frame` açma.
- Bölge seçici her zaman ana ekranda açılıyordu, artık seçilen ekranda ve fiziksel piksel koordinatıyla.
- Bölge artık ekran sınırının dışına taşmıyor (`region_within`).
- Dört yeni test eklendi.

## Kurallar

1. Plan "yok" değilse önce özeti sına: `node "C:/Users/Administrator/.claude/plugins/cache/teknesyum/teknesyum-core/0.97.0/scripts/is.js" ozet "C:\Users\Administrator\Desktop\Projeler\VidShrink\.claude\worktrees\ag-duzenleyici\docs\isler\2026-12-30-kaydedici-baglama\plan.md"`. Yukarıdakiyle aynı değilse işe başlama.
2. `git status` çıktısında Yazılacak alanında senin yapmadığın değişiklik varsa işe başlama.
3. Yalnız Yazılacak alanına ve rapora yaz. Commit atma.
4. Raporun ilk satırı `Durum: BİTTİ` ya da `Durum: TAKILDI` olsun. Altına kabul komutunun ham çıktısını, plandan sapmaları ve açık soruları yaz.
