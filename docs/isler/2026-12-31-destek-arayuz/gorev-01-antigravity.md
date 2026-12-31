Kök: C:\Users\Administrator\Desktop\Projeler\VidShrink\.claude\worktrees\ag-duzenleyici
Plan: yok
Taban: 465cc72f7
Yazılacak: rust/crates/vidshrink-app, rust/crates/vidshrink-ui, rust/crates/vidshrink-mpv, rust/crates/vidshrink-locales/metinler, rust/Cargo.lock, docs/olcumler/rust-gpui-destek-ve-ekran.md
Kabul: cargo test --locked --manifest-path rust/Cargo.toml -p vidshrink-app -p vidshrink-ui -p vidshrink-mpv -p vidshrink-locales
Boy: büyük
Limit: okundu 2026-12-31 13:10
Rapor: C:\Users\Administrator\Desktop\Projeler\VidShrink\.claude\worktrees\ag-duzenleyici\docs\isler\2026-12-31-destek-arayuz\rapor-01-antigravity.md

## Görev

Amaç: birleşen destek çekirdeğini arayüze bağlamak ve şimdiye dek yalnız testle görülen pencereleri gerçek ekranda denemek. Çağrılacak işlevler: `docs/olcumler/rust-destek-ve-gunluk.md`. Çekirdek crate'lerine dokunma; eksik bulursan rapora yaz.

1. **Ayarlar > Destek.** Günlüğü göster ve kopyala, sistem özetini kopyala, destek paketini kaydet, sürüm notlarını aç, hata bildir. Adres yalnız düğmeye basılınca tarayıcıda açılsın.
2. **Güncelleme.** Elle denetim düğmesi `manual_check` üstünden çalışsın; kurulan sürüm bildirimi bir kez, sol üstte görünsün.
3. **Küçült.** Kaynağın tarihini çıktıya taşıma ayarı (`RunOptions.keep_source_dates`) ve günlük klasörü (`RunOptions.log_folder`) koşucuya geçsin. Varsayılanlar C# ile aynı olsun, C# dosya:satırını yaz.
4. **Kabuktan gelen küçültme isteği** `shrink_request` ile çözülsün; geçersiz istek anlaşılır bir cümle göstersin.
5. **Ekranda deneme.** Kaydedici: bölge tutamaçları, çizim, büyüteç, mini şerit, prompter. Küçült: canlı önizleme, kalite ölçümü, pano, kap değiştirme. Her biri için ne yaptığını, ne gördüğünü yaz ve bulduğun kusuru düzelt. Denemediğini "denenmedi" diye yaz.
6. **Ekran okuyucu adları.** Yalnız simgeli düğmelere (`−`, `+`, `◀|`, `|▶`) anlamlı ad ver.

Yeni metinler `tr.json` ve `en.json` anahtarlarına girsin. Üst çubuğa iğne düğmesi ve hızlı araç ekleme. Kullanıcının gerçek ayar ve geçmiş dosyalarını silme. Yük testi ve ekran sürücüsü sıfırlaması yapma.

Raporda her madde için Rust dosya:satır, sınayan test, ekranda görülen ve denenmeyen tablosu olsun. `cargo fmt --all --check` ve `cargo clippy --locked --workspace --all-targets -- -D warnings` temiz olsun.

### Önceki işte denetimin değiştirdikleri

İşin `rust/v2`'ye birleşti, şu düzeltmelerle:

- Donanım hükmü sabit "başarılı, 120 ms" ile veriliyordu; artık arka planda gerçek yoklama koşuyor.
- Hızlı GPU düğmesi kodlama yolunu değiştiriyordu; C#'taki gibi hız kipini değiştiriyor.
- Kabul edilen yapay zekâ planı başka dosyaya da uygulanabiliyordu; artık dosya ve bütün plan ayarları aynıysa geçerli.

Ölçüm yerine geçen sabit değer yazma. Ölçemiyorsan "ölçülmedi" durumunu göster.

## Kurallar

1. Plan "yok" değilse önce özeti sına: `node "C:/Users/Administrator/.claude/plugins/cache/teknesyum/teknesyum-core/0.98.2/scripts/is.js" ozet "C:\Users\Administrator\Desktop\Projeler\VidShrink\.claude\worktrees\ag-duzenleyici\docs\isler\2026-12-31-destek-arayuz\plan.md"`. Yukarıdakiyle aynı değilse işe başlama.
2. `git status` çıktısında Yazılacak alanında senin yapmadığın değişiklik varsa işe başlama.
3. Yalnız Yazılacak alanına ve rapora yaz. Commit atma.
4. Raporun ilk satırı `Durum: BİTTİ` ya da `Durum: TAKILDI` olsun. Altına kabul komutunun ham çıktısını, plandan sapmaları ve açık soruları yaz.
