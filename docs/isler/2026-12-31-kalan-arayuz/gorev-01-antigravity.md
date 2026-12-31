Kök: C:\Users\Administrator\Desktop\Projeler\VidShrink\.claude\worktrees\ag-duzenleyici
Plan: yok
Taban: fca30455e
Yazılacak: rust/crates/vidshrink-app, rust/crates/vidshrink-ui, rust/crates/vidshrink-mpv, rust/crates/vidshrink-locales/metinler, rust/Cargo.lock, docs/olcumler/rust-gpui-kalan-arayuz.md
Kabul: cargo test --locked --manifest-path rust/Cargo.toml -p vidshrink-app -p vidshrink-ui -p vidshrink-mpv -p vidshrink-locales
Boy: büyük
Limit: okundu 2026-12-31 21:23
Rapor: C:\Users\Administrator\Desktop\Projeler\VidShrink\.claude\worktrees\ag-duzenleyici\docs\isler\2026-12-31-kalan-arayuz\rapor-01-antigravity.md

## Görev

Amaç: birleşen son çekirdek parçalarını arayüze bağlamak ve ekranda hâlâ denenmemiş yerleri kapatmak. Çekirdek işlevleri: `docs/olcumler/rust-renk-paylasim.md`. Çekirdek crate'lerine dokunma; eksik bulursan rapora yaz.

Sırayla git. Limitin azalırsa bitirdiğin maddede dur, kalanı raporda "yapılmadı" diye yaz.

1. **Kaydedici pencereleri ekranda.** Bölge tutamaçları, çizim, büyüteç, mini şerit, prompter. Önceki iki görevde denenmedi, bu yüzden ilk sırada. Her biri için ne yaptığını, ne gördüğünü yaz, kusuru düzelt.
2. **Ölçerek kalite arama.** `vidshrink_ffmpeg::quality_search::Sampler` küçültme akışında çağrılsın. Ne zaman koşacağına `vidshrink_core::engine::quality_search::should_run` karar verir. İptal edilebilsin, ilerlemesi görünsün.
3. **Renk eşleme.** `vidshrink_ffmpeg::color_probe` düzenleyicideki renk eşlemeye bağlansın. C# davranışını dosya:satır ile göster.
4. **Paylaşım hedefleri.** `vidshrink_core::share_targets` tablosu Küçült sekmesinde görünsün. Yalnız hedef seçimi: yükleme yapma, ağa çıkma.
5. **Arayüz ölçeği.** `set_rem_size` yalnız ana pencerede çağrılıyor (`app.rs`); `recorder_windows.rs` içindeki pencereler de ayardaki ölçeği alsın.
6. **Sağ tık küçültmesi.** Gerçek dosyayla `--kucult 20 <yol>` dene; tek dosya, iki dosya ve iş sürerken gelen ikinci istek. Kullanıcının kayıtlı kabuk ayarını değiştirme, komutu elle çalıştır.
7. **Gözle bakma.** Arapça, Almanca, %200 ölçek ve bir açık tema: taşan ya da kesilen metni düzelt.

Yeni metinler `tr.json` ve `en.json` anahtarlarına girsin. Üst çubuğa iğne düğmesi ve hızlı araç ekleme. Kullanıcının gerçek ayar ve geçmiş dosyalarını silme. Yük testi ve ekran sürücüsü sıfırlaması yapma. Ölçüm yerine sabit değer yazma.

Raporda her madde için Rust dosya:satır, sınayan test, ekranda görülen ve denenmeyen tablosu olsun. `cargo fmt --all --check` ve `cargo clippy --locked --workspace --all-targets -- -D warnings` temiz olsun.

### Önceki işte denetimin değiştirdikleri

- Kabuktan gelen küçültme isteği kullanıcının listesini siliyor ve işi başlatmıyordu; menüdeki 20 MB hedefini de reddediyordu. Artık hemen başlıyor, bütün dosyalar sıraya giriyor.
- Hata bildirme bağlantısı `cmd /C start` ile açılıyordu, adresteki `&` komut olarak işlenebilirdi. Artık `ShellExecuteW`.
- Kurulan sürüm bildirimi kapanmıyordu; 5 saniye sonra kapanıyor, fare üstündeyken bekliyor.
- Günlük önizlemesi en eski bölümü gösteriyordu; sonunu gösteriyor. Tanı paketinin adı yerel saati kullanıyor.

## Kurallar

1. Plan "yok" değilse önce özeti sına: `node "C:/Users/Administrator/.claude/plugins/cache/teknesyum/teknesyum-core/0.99.0/scripts/is.js" ozet "C:\Users\Administrator\Desktop\Projeler\VidShrink\.claude\worktrees\ag-duzenleyici\docs\isler\2026-12-31-kalan-arayuz\plan.md"`. Yukarıdakiyle aynı değilse işe başlama.
2. `git status` çıktısında Yazılacak alanında senin yapmadığın değişiklik varsa işe başlama.
3. Yalnız Yazılacak alanına ve rapora yaz. Commit atma.
4. Raporun ilk satırı `Durum: BİTTİ` ya da `Durum: TAKILDI` olsun. Altına kabul komutunun ham çıktısını, plandan sapmaları ve açık soruları yaz.
