Durum: BİTTİ

# Rust paylaşım yüklemesi

`codex/yukleme` dalında `4a2401876` tabanı üzerinde `vidshrink-share` eklendi. Crate, çekirdekteki hedef tablosunu kullanır. Arayüz bağlantısı ve kayıt defteri bu turun kapsamı dışında kaldı. Commit ve itme yapılmadı.

## Kaynak, karşılık ve sınama

| Madde | C# | Rust | Sınayan test |
| --- | --- | --- | --- |
| 1. Crate ve hedef tablosu | `src/VidShrink.Core/Share/ShareTargets.cs:18`, `:145` | `rust/crates/vidshrink-share/Cargo.toml:1`, `rust/crates/vidshrink-share/src/decisions.rs:72` | `rust/crates/vidshrink-share/tests/loopback.rs:463` boyut tavanını ve yeterli en küçük hedef önerisini sınar. |
| 2. Saf kararlar | `src/VidShrink.Core/Share/ShareErrorClassifier.cs:88`, `:107`, `:190`; `ShareRetry.cs:17`; `UploadContent.cs:64`; `PresignedUploadProvider.cs:132`, `:190`; `MultipartUploadProvider.cs:99` | `rust/crates/vidshrink-share/src/decisions.rs:62`, `:72`, `:100`, `:113`, `:227`, `:270`, `:289`, `:304`, `:328` | `tests/yukleme.rs:80`, `:144`. C# üretecinin 174 satırı eşlendi. Sabit saatli HTTP tarihli `Retry-After` ayrıca sınandı. |
| 3. Yükleme, silme ve sağlık | `src/VidShrink.Core/Share/PresignedUploadProvider.cs:49`, `:155`; `MultipartUploadProvider.cs:33`, `:120`; `UploadContent.cs:36` | `rust/crates/vidshrink-share/src/providers.rs:121`, `:166`, `:226`, `:300`, `:328`; `src/transport.rs:175` | `tests/loopback.rs:185`, `:264` init, PUT, confirm, silme, HEAD ve çok parçalı dosya yüklemesini gerçek yerel bağlantıyla sınar. |
| 4. Taşıyıcı ve gizlilik | `src/VidShrink.Core/Share/HttpTransport.cs:8`, `:17` | `rust/crates/vidshrink-share/src/transport.rs:70`, `:132`, `:175`, `:293`; `src/providers.rs:383`. Var olan Rust örneği `rust/crates/vidshrink-subtitles/src/transport.rs:36`, `:77` incelendi. | `tests/loopback.rs:185`, `:352`. Başarılı bağlantının hata ayıklama çıktısı ve sunucunun sırları yansıttığı hata tanısı sınandı. |
| 5. Yerel hata ve iptal sınamaları | `src/VidShrink.Core/Share/ShareErrorClassifier.cs:190`; `UploadContent.cs:36`; `tests/VidShrink.Tests/ShareProviderTests.cs:460` | `rust/crates/vidshrink-share/tests/loopback.rs:306`, `:352`, `:385`, `:421`, `:463` | 4xx/5xx, zaman aşımı, yarıda kopma, sunucu okumazken iptal, boyut tavanı ve aktarım öncesi iptal geçti. Durdurulan aktarım bir saniyeden kısa sürede döndü. |

## Ağ katmanı ve arayüz

Mevcut ureq 3.6.1, taşıyıcıyı kapatarak bekleyen aktarımı kesebiliyor. Ancak Trace düzeyinde istek yolunu ve sorgusunu, alt protokol kütüphanesi de ham baytları kaydedebiliyor. İstek bazında bu dökümü kapatan seçenek bulunmadığı için `curl = "=0.4.51"` seçildi. Sağlayıcı HTTP istemcisini `Transport` trait'i üzerinden görür. Curl ağ dökümü kapalıdır, yönlendirmeler izlenmez ve istemcinin ham hata metni dışarı verilmez. Dosya sabit uzunlukla diskten akıtılır. İlerleme dosya baytları üzerinden hesaplanır. [ureq taşıyıcı belgesi](https://docs.rs/ureq/3.6.1/ureq/unversioned/transport/index.html), [curl Easy2 belgesi](https://docs.rs/curl/0.4.51/curl/easy/struct.Easy2.html), [curl Multi belgesi](https://docs.rs/curl/0.4.51/curl/multi/struct.Multi.html)

Arayüz çağrıları `docs/olcumler/rust-yukleme.md` içinde. `Provider::{presigned, multipart}` ile hedefi kur, işçi iş parçacığında `upload`, `delete` veya `check_health` çağır. İşçiye verdiğin `Cancel` belirtecinin klonuyla aktarımı durdur. `ShareLink.url` paylaşım adresidir. `Diagnosis` ekranda yerelleştirilecek anahtarı, bağımsız değişkenleri ve yeniden deneme hükmünü taşır.

## Sapmalar ve açık noktalar

- Saf sınıflandırıcı, güvenli ayrıntı verildiğinde C# metin biçimini korur. Ağ yolunda doğrulanmamış yanıt gövdesi ve istemci hatası tanıya eklenmez. Ön imzalı PUT adresi, confirm yanıtında aynı kaynak olarak gelirse paylaşım adresi kabul edilmez.
- Zaman aşımı Rust taşıyıcısında ağ zaman aşımı olarak sınıflandırılır. Kullanıcının `Cancel` işareti ayrı iptal sonucudur. Bozuk veya eksik yanıt, imzalı adresi ve belirteçleri taşımayan tanı verir.
- Gerçek servis yüklemesi, gerçek servis silmesi, dış HTTPS/TLS ve vekil sunucu **denenmedi**. macOS ve Linux çalıştırması, tam C# süiti, CI ve arayüz bağlantısı **denenmedi**. Gerçek hizmetlere yükleme yapılmadı.
- C# kayıt defteri ve süreç geneli tanı sayaçları bu turda taşınmadı. Çekirdekte değişiklik gerekmedi.
- Core kancaları çalışma alanı sahibinin Ayarlar > Hooks güven onayını bekliyor. Kontroller doğrudan çalıştırıldı.

## Doğrulama

- `cargo fmt --all --check` ve `cargo clippy --locked --workspace --all-targets -- -D warnings` geçti.
- Kabul komutu 9 test geçirdi. `cargo test --locked --workspace` koşusunda 527 test geçti, 26 test atlandı.
- Kabul ve çalışma alanı çıktılarında yerel sınamalardaki sentetik ziyaretçi, sahiplik ve imza değerleri bulunmadı.

## Kabul komutunun ham çıktısı

`cargo test --locked --manifest-path rust/Cargo.toml -p vidshrink-share`

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.17s
     Running unittests src\lib.rs (rust\target\debug\build\vidshrink-share/78e3e663bcce64df\out\vidshrink_share-78e3e663bcce64df.exe)

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\loopback.rs (rust\target\debug\build\vidshrink-share/d44be14acadefb89\out\loopback-d44be14acadefb89.exe)

running 7 tests
test boyut_siniri_ve_on_iptal_agdan_once_sinanir ... ok
test sunucu_okumayi_biraktiginda_iptal_bekleyen_aktarimi_keser ... ok
test multipart_dosya_akisi_sabit_omur_ve_silme_destegi_yok ... ok
test ham_govde_ve_tasimaci_hatasi_sirlari_tani_metnine_tasimaz ... ok
test sunucu_hatalari_adim_ve_bekleme_suresini_tasir ... ok
test presigned_init_put_confirm_silme_ve_saglik ... ok
test zaman_asimi_ve_yuklemenin_yarida_kopmasi ... ok

test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.52s

     Running tests\yukleme.rs (rust\target\debug\build\vidshrink-share/67bd4b1c46a7215d\out\yukleme-67bd4b1c46a7215d.exe)

running 2 tests
test retry_after_delta_ve_http_tarihi ... ok
test csharp_yukleme_kararlari ... ok

test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

   Doc-tests vidshrink_share

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```
