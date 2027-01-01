Durum: BİTTİ

`codex/kullanici-verisi` dalında, `985bfcbdc` tabanı üstünde beş parça tamamlandı. Commit ve itme yapılmadı. Arayüzün çağrı sırası `docs/olcumler/rust-kullanici-verisi.md` dosyasında.

- Paylaşım defteri C# alan adlarını okuyor ve yazıyor. Dosya kimliğiyle güncelliyor, siliyor ve verilen zamanda süresi dolanları ayıklıyor. Sahiplik belirtecini hata ve Debug çıktısına taşımıyor. Bozuk defteri koruyor.
- Ayar dışa ve içe aktarma izin listesiyle çalışıyor. Yedekten gizli verileri çıkarıyor, yerel OpenSubtitles anahtarını saklıyor, boyut sınırlarını ve girdi doğrulamasını uyguluyor. İkinci yazımda yapay hata ve yarıda kesilmiş işlem günlüğüyle geri alma doğrulandı. Sıfırlama kapsamı ve ayar dosyasının yedekten kurtarılması ayrıca sınandı.
- Çıktı adı için mevcut `vidshrink_core::naming::SHRINK` kullanıldı (`rust/crates/vidshrink-core/src/naming.rs:136`, doğrulama 187, üretim 215). `outputNamePattern` ayarına okuma ve yazma katmanı eklendi.
- Kayıt geçmişi kaydedici uzantılarını `rust/crates/vidshrink-recorder/src/arguments/paths.rs:43` üzerinden kullanıyor, dosyaları yazılma zamanına göre sıralıyor ve üst sınırı uyguluyor. Sıfırlama proje klasörü için `rust/crates/vidshrink-ffmpeg/src/edit_projects.rs:15`, masaüstü durum işaretçisi için `rust/crates/vidshrink-recorder/src/desktop.rs:6` kullanıyor.
- Player, Editor ve Shell varsayılanları, C# kısayol dosyası, çakışma önizlemesi, atama ve harita sıfırlaması eklendi. Paylaşım defteri mevcut `ShareLink` ve kapalı Debug gösterimini kullanıyor (`rust/crates/vidshrink-share/src/providers.rs:18` ve 36).

## Doğrulama

- C# üreteci 403 satır yazdı ve ikinci üretimde dosya özeti aynı kaldı. Rust karşılaştırması 4 defter durumu, 11 ad deseni, 144 varsayılan kısayol, 228 enum adı, 11 hareket ayrıştırma örneği, 4 atama ve 1 sıfırlama satırını kullandı.
- `cargo fmt --all --check` ve `cargo clippy --locked --workspace --all-targets -- -D warnings` geçti.
- `cargo test --locked --workspace` son çalıştırmada 572 geçti, 0 başarısız, 27 atlandı. İlk çalıştırmada `vidshrink-update` geri alma testi Windows dosya paylaşımı hatası (OS 32) verdi. Aynı test tek başına ve ardından tam süitte geçti.
- `OluUyeTests.OluOzellikYuzeyiPimlenenKume` hem çalışma ağacında hem de `985bfcbdc` kaynaklarıyla yapılan bağımsız taramada aynı şekilde başarısız oldu. Beklenen `ShareLink.SharedAt  hic-gorunmeyen`, bulunan `ShareLink.SharedAt  yalniz-disarida`. Tabanın `tools/VidShrink.CevapAnahtari/Yukleme.cs:110` satırı özelliği okuyor. Bu pim ve mevcut yükleme üreteci görev sınırı dışında kaldı.

## Sapmalar ve açık konular

- C# metin olarak farklı saat dilimi ofsetleri yazabiliyor. Rust UTC yazıyor ve karşılaştırma aynı zaman anını doğruluyor. Bozuk defter Rust'ta açık hata verir. `quarantine` ayrı kopya alır ve asıl dosya üzerinde sonraki yazma işlemleri doğrulama hatası verir.
- Rust arşiv boyut sınırlarını, güvensiz ve yinelenen girdi reddini ve yarıda kesilen yazımı geri alma günlüğünü ekliyor. Arayüz başlangıçta `recover_import` çağırmalı. Özel ayar dosyası, verilen veri klasörünün içinde bir JSON dosyası olarak seçilir.
- GPUI bağlama, gerçek paylaşım sağlayıcısında silme, gerçek kullanıcı profili, fiziksel güç kesintisi, NTFS bağlantısı ve Unix hedef bağlantısı, macOS/Linux, tam C# süiti, stres testi ve uzak CI denenmedi. ZIP bağlantı girdisi Windows'ta test edildi.
- Teknesyum Core kancaları Codex ayarlarında sahibin güven onayını bekliyor.

## Kabul komutunun ham çıktısı

`cargo test --locked --manifest-path rust/Cargo.toml -p vidshrink-userdata`

```text
   Compiling vidshrink-userdata v0.1.0 (<worktree>\rust\crates\vidshrink-userdata)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 1.19s
     Running unittests src\lib.rs (rust\target\debug\build\vidshrink-userdata/5ffdb89bb702677f\out\vidshrink_userdata-5ffdb89bb702677f.exe)

running 3 tests
test keymap::tests::csharp_enum_aliases_are_supported ... ok
test archive::tests::interrupted_import_restores_old_files_and_removes_new_files ... ok
test archive::tests::ikinci_dosya_yazilamazsa_ilk_yazim_geri_alinir ... ok

test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s

     Running tests\kullanici_verisi.rs (rust\target\debug\build\vidshrink-userdata/00710e9903317199\out\kullanici_verisi-00710e9903317199.exe)

running 10 tests
test csharp_output_name_settings_and_rendering ... ok
test csharp_default_shortcuts_and_input_parser ... ok
test recent_recordings_filter_sort_and_limit_by_filesystem_metadata ... ok
test keymap_invalid_overrides_are_ignored_and_empty_means_unassigned ... ok
test ledger_expiry_boundary_and_corrupt_bytes_are_preserved ... ok
test settings_recovery_and_reset_have_bounded_scope ... ok
test csharp_shortcut_conflicts_rebind_reset_and_reload ... ok
test csharp_ledger_read_write_and_remove ... ok
test settings_archive_roundtrip_keeps_local_secrets_and_excludes_machine_data ... ok
test archive_rejects_path_traversal_links_corruption_duplicates_and_oversize ... ok

test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.47s

   Doc-tests vidshrink_userdata

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```
