Durum: TAKILDI

`codex/destek-gunluk` dalında `ae843e985` tabanı üzerinde 1–6. maddeler tamamlandı. 7. maddede paylaşım ihlali kontrollü olarak üretildi ve yeniden kullanılan test klasörleri ayrıldı. Önceki koşuda kilidi tutan süreç kaydedilmediği ve kendiliğinden düşüş bu turda gözlenmediği için geçmiş olayın kesin nedeni açık. Commit ve itme yapılmadı.

## Kaynak, karşılık ve doğrulama

C# yolları depo köküne, Rust yolları `rust/crates/` dizinine göre verilmiştir.

| Madde | C# | Rust | Sınama | Denenmeyen |
| --- | --- | --- | --- | --- |
| 1. Çıktı tarihi | `src/VidShrink.Core/CiktiDogrulama.cs:39`, `src/VidShrink.Ffmpeg/EncodeRunner.cs:155` | `vidshrink-ffmpeg/src/source_dates.rs:5`, `vidshrink-ffmpeg/src/runner.rs:257` ve `:297`. Var olan süre doğrulaması `vidshrink-core/src/engine/retry.rs:475` üzerinden çalışır. | `vidshrink-ffmpeg/tests/destek.rs:28` C# ile Windows oluşturma ve değiştirme tarihlerini eşledi. `:100` gerçek FFmpeg ile tarih açık ve kapalı teslimi sınadı. `vidshrink-core/tests/destek.rs:200` süre sınırlarını sınadı. | Unix dosya sisteminde tarih aktarımı. Sırf yazma izni engellendiğinde gerçek teslim. |
| 2. Günlük | `src/VidShrink.Core/Gunluk.cs:60`, `:73`, `:109`; `src/VidShrink.Core/KayitTanisi.cs:19`, `:70`; `src/VidShrink.Ffmpeg/EncodeRunner.cs:1042`; `src/VidShrink.Cli/CliApp.cs:134` | `vidshrink-core/src/diagnostics.rs:41`, `:71`, `:146`; `vidshrink-ffmpeg/src/diagnostic_log.rs:13`, `:41`; `vidshrink-ffmpeg/src/runner.rs:129`; `vidshrink-cli/src/main.rs:115` | `vidshrink-core/tests/destek.rs:15` blok ve kayıt tanısını C# ile eşledi, `:171` kullanıcı adı ve tam yolu ayrı test etti. `vidshrink-ffmpeg/tests/destek.rs:71` eşik, tek yedek ve son kayıt dosyasını sınadı. `vidshrink-cli/tests/destek.rs:167`, `:203` CLI ve gerçek kodlama günlüğünü sınadı. | Canlı kaydedici ve arayüz çağrıları. İşlem sona ermeden iptal edilen FFmpeg geçişinin günlüğü. |
| 3. Destek | `src/VidShrink.Core/Destek.cs:35`, `:41`, `:48`, `:72`, `:95`, `:112` | `vidshrink-core/src/support.rs:17`, `:33`, `:96`; `vidshrink-update/src/support.rs:10`, `:39` | `vidshrink-core/tests/destek.rs:15` sabit sistem girdileri, adresler, paket adı ve yol gizlemeyi eşledi. `vidshrink-update/tests/destek.rs:127` ZIP girişlerini ve boylarını C# ile eşledi, eksik günlükleri ve paket içindeki yol gizlemeyi sınadı. | Tarayıcıda adres açmak, gerçek kullanıcı verisinden paket almak ve ZIP'in sıkıştırılmış baytlarını karşılaştırmak. |
| 4. Elle denetim ve bildirim | `src/VidShrink.Core/ElleDenetim.cs:31`; `src/VidShrink.Core/AppliedUpdateNotice.cs:16`, `:19`, `:39` | `vidshrink-update/src/manual_check.rs:30`; `vidshrink-update/src/applied_notice.rs:20`, `:32`, `:40`; mevcut yazıcı `vidshrink-update/src/install.rs:134` | `vidshrink-update/tests/destek.rs:39`, `:71` işaret dosyası baytlarını, BOM ve boşluk okumayı, silmeyi, güncel/yeni/eksik/bozuk manifest sonuçlarını ve sağlık etkilerini sınadı. Sağlayıcı hatası ve iptal bellekten verildi. | Canlı yayın manifesti ve arayüzde bildirimin gösterilmesi. |
| 5. Küçültme isteği | `src/VidShrink.Core/ShrinkRequest.cs:27`, `:66`, `:75`; `src/VidShrink.Core/ShellIntegration.cs:146` | `vidshrink-core/src/shrink_request.rs:18`, `:60`, `:72` | `vidshrink-core/tests/destek.rs:15` ayrık/tırnaklı yol, sayısal ve liste hataları, dosya yokluğu ve kabuk argümanlarını C# ile eşledi. | Explorer menüsü, ikinci örnek ve adlandırılmış boru. Görev çözümleyici ile sınırlıydı. |
| 6. Komut satırı başlıkları | `src/VidShrink.Cli/CliRequest.cs:554`, `:742`; `src/VidShrink.Cli/CliApp.cs:273`, `:396`, `:412` | `vidshrink-cli/src/source_titles.rs:16`, `:81`, `:89`; `vidshrink-cli/src/main.rs:405`. Var olan `vidshrink-core/src/titles.rs:38` ve FFprobe envanteri kullanıldı. | `vidshrink-cli/tests/destek.rs:49` iki dilde seçenekleri, karşılıklı dışlamayı, süre sınırlarını, metin/JSON envanterini ve seçilen akışları sınadı. `:203` gerçek iki programlı MPEG-TS dosyasını taradı. Var olan `vidshrink-core/tests/kaynak_parcalari.rs` başlık seçimi için C# karşılaştırmasını koştu. | DVD ve Blu-ray girdileri, C# CLI'nin tüm seçeneklerinin karşılaştırılması. |
| 7. Windows OS 32 | Önceki olay `docs/isler/2026-12-31-kalite-olcumu/rapor-01-codex.md:29` içinde. | `vidshrink-update/src/swap/tests.rs:14`, `:279`; `vidshrink-update/tests/artiklar.rs:11`, `:138`; tutamacın kapsamı `vidshrink-update/src/swap.rs:69`, `:216` çevresinde incelendi. | Eski test düzeniyle kısıtlayıcı paylaşımda klasör temizliğinin düşmesi ve aynı dosyaya yazmanın OS 32 vermesi üretildi. Yeni örnek ayrı klasöre yazdı. Kurtarma testi paylaşım ihlalinde günlüğü sakladı ve kilit kalkınca eski sürümü geri getirdi. | Önceki olayın kilit sahibi. Dosya tutamacına ait tarihsel iz yok. |

## OS 32 incelemesi

- Önceki artık testi ürünün temizleme çağrısında değil, testin `fs::write` satırında düşmüştü. Bir takas testindeki `cift` ve `ustune` senaryoları ayrı adlar taşıyordu fakat kendi iç döngülerinde aynı PID tabanlı klasörü yeniden kullanıyordu. Önceki klasörün silinmesi başarısız olduğunda düzenek hatayı yutup aynı yola yazabiliyordu.
- Değişiklik öncesinde güncelleme sandığı bir kez varsayılan paralellikte ve bir kez iş klasörü içindeki TEMP ile seri çalıştı. İki koşumda da önceki hata görülmedi. Windows testinde yazma ve silme paylaşımı vermeyen bir tutamaçla, eski düzenekte kalan dosyaya yazmanın OS 32 ürettiği doğrulandı. Test klasörleri artık her örnek için benzersiz ve atomik olarak oluşturuluyor.
- Takas günlüğünü yazan tutamaç, `write_journal` döndüğünde kapanıyor. Kurtarma günlük metnini diskte açık tutmadan okuyor. Engellenen takas kurtarması ayrı Windows testiyle doğrulandı. Ürün yoluna bekleme, tekrar deneme veya OS 32 yutma eklenmedi. Tarihsel kilidin kaynağı kanıtlanamadığından sonuç bu maddede açık kaldı.

## Sapmalar ve açık noktalar

- C# cevap anahtarı 30 satırı sabit girdilerle üretti. Rust testleri ilgili JSON değerlerini birebir eşledi. Sistem özeti aynı alanları kullanıyor. Canlı Rust özetinin işletim sistemi ve çalışma zamanı metni Rust ortamından geliyor.
- Kullanıcı profili dışındaki günlük yolu destek çıktısında dosya adına kısalıyor. Boşluklu tırnaklı yollar da günlükte dosya adına iniyor. İşaret dosyası UTF-8 ve 0.0.3 biçiminde. `shown`, arada başka bir sürüm yazılmışsa yeni işareti saklıyor.
- Arayüz ve kaydedici sandığı görev kapsamı dışında kaldı. Bağlama yüzeyi `docs/olcumler/rust-destek-ve-gunluk.md` içinde. Kurulu veya gerçek `%APPDATA%` kullanılmadı. Destek ve elle denetim için haricî ağ isteği gönderilmedi. Tam C# ve Rust çalışma alanı test süitleri, stres koşusu, canlı yayın manifesti, macOS ve Linux denenmedi.
- Core kancaları, Ayarlar > Hooks altında çalışma alanı sahibinin güven onayını bekliyor. Kabul, biçim ve Clippy doğrudan çalıştırıldı.

- Yürütme ortamı, görev için oluşturulan `.calisma/codex-destek-gunluk/` klasörünü silme komutunu ilke nedeniyle reddetti. Geçici derleme ve test dosyaları bu klasörde kaldı.

## Doğrulama

- `cargo fmt --all --check` geçti.
- `cargo clippy --locked --workspace --all-targets -- -D warnings` geçti.
- C# `OluUyeTests.OluOzellikYuzeyiPimlenenKume` geçti (1 test).
- FFmpeg kurulu Windows'ta iki yeni `#[ignore]` testi ayrıca geçti. Tarih testi gerçek teslimde seçenek açık ve kapalı çıktıları doğruladı. CLI testi iki programı taradı ve gerçek küçültme günlüğünü `--gunluk` ile okudu.
- Dört Rust sandığının kabulü: 315 geçti, 0 başarısız, 17 atlandı. Atlananlardan yukarıdaki iki yeni test ayrıca koşuldu.

## Kabul komutunun ham çıktısı

`cargo test --locked --manifest-path rust/Cargo.toml -p vidshrink-core -p vidshrink-ffmpeg -p vidshrink-update -p vidshrink-cli`

Çıktıda çalışma ağacının mutlak yolu `<WORKTREE>` olarak gösterildi.

<details>
<summary>Cargo çıktısı</summary>

```text
   Compiling vidshrink-update v0.1.0 (<WORKTREE>\rust\crates\vidshrink-update)
   Compiling vidshrink-cli v0.1.0 (<WORKTREE>\rust\crates\vidshrink-cli)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 2.08s
     Running unittests src\lib.rs (.calisma\codex-destek-gunluk\target\debug\build\vidshrink-cli/c05546d3c3c13f71\out\vidshrink_cli-c05546d3c3c13f71.exe)

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running unittests src\main.rs (.calisma\codex-destek-gunluk\target\debug\build\vidshrink-cli/6f5749b8e9869bea\out\vidshrink-6f5749b8e9869bea.exe)

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\destek.rs (.calisma\codex-destek-gunluk\target\debug\build\vidshrink-cli/de240a7ba419a115\out\destek-de240a7ba419a115.exe)

running 3 tests
test gercek_envanter_ve_kucultme_gunlugu ... ignored, ffmpeg ister
test baslik_secenekleri_envanteri_ve_secimi_belirler ... ok
test komut_satiri_gunlugu_ayar_klasorunden_okur ... ok

test result: ok. 2 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.01s

     Running tests\donustur.rs (.calisma\codex-destek-gunluk\target\debug\build\vidshrink-cli/46595a83c404b617\out\donustur-46595a83c404b617.exe)

running 11 tests
test gif_hedefe_iner ... ignored, ffmpeg ister
test iptal_ve_hata_iz_birakmaz ... ignored, ffmpeg ister
test kaplar_ve_kare_dizisi ... ignored, ffmpeg ister
test kesit_boyut_bolum_ve_etiket ... ignored, ffmpeg ister
test aralik ... ok
test kare_klasoru_bos_ad_secer ... ok
test varsayilan_secim ... ok
test kap_ciktidan_okunur ... ok
test bolum_ve_ek_arguman ... ok
test kodek_ve_kalite ... ok
test boyut_ve_kare_hizi ... ok

test result: ok. 7 passed; 0 failed; 4 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\izle.rs (.calisma\codex-destek-gunluk\target\debug\build\vidshrink-cli/9358764172a6de0a\out\izle-9358764172a6de0a.exe)

running 3 tests
test klasordeki_video_kucultulur_bozuk_olan_not_edilir ... ignored, ffmpeg ister
test izle_istegi_okunur ... ok
test klasor_sorunlari_ayri_kodla_biter ... ok

test result: ok. 2 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.04s

     Running tests\kaynak.rs (.calisma\codex-destek-gunluk\target\debug\build\vidshrink-cli/a37b2c1403e7ffc6\out\kaynak-a37b2c1403e7ffc6.exe)

running 1 test
test kaynaklarda_cift_kodlanmis_harf_yok ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.07s

     Running tests\komut.rs (.calisma\codex-destek-gunluk\target\debug\build\vidshrink-cli/7e9f5a22404e87b5\out\komut-7e9f5a22404e87b5.exe)

running 8 tests
test gercek_dosya_hedef_banda_girer ... ignored, ffmpeg ister
test kaynagin_ustune_yazmaz ... ignored, ffmpeg ister
test boyut_birimleri ... ok
test cikti_adi_kimseyi_ezmez ... ok
test istek_iki_dilde_okunur ... ok
test olcum_ve_kirpma_secenekleri ... ok
test webm_tasiyamadigi_kodegi_adlandirmaz ... ok
test eksik_ya_da_yanlis_istek_reddedilir ... ok

test result: ok. 6 passed; 0 failed; 2 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\kurgu_ortami.rs (.calisma\codex-destek-gunluk\target\debug\build\vidshrink-cli/508499d4b7763b50\out\kurgu_ortami-508499d4b7763b50.exe)

running 2 tests
test ses_dalgasi_ve_sessizlik_okunur ... ignored, ffmpeg ister
test vekil_ve_kucuk_resim_uretilir ... ignored, ffmpeg ister

test result: ok. 0 passed; 0 failed; 2 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\teslim.rs (.calisma\codex-destek-gunluk\target\debug\build\vidshrink-cli/c210abcb649e74a6\out\teslim-c210abcb649e74a6.exe)

running 9 tests
test parcalar_ayri_dosyalara_yazilir_ve_iptal_iz_birakmaz ... ignored, ffmpeg ister
test proje_uc_kipte_teslim_edilir ... ignored, ffmpeg ister
test toplu_teslim_bozuk_projeyi_atlayip_surer ... ignored, ffmpeg ister
test varsayilan_cikti_kaynagin_yanina_yazilir ... ignored, ffmpeg ister
test istek_iki_dilde_okunur ... ok
test sure_yazimi ... ok
test yanlis_istek_geri_cevrilir ... ok
test okunmayan_ve_olmayan_proje_hata_verir ... ok
test degisen_kaynak_ve_kaynagin_ustu_reddedilir ... ok

test result: ok. 5 passed; 0 failed; 4 ignored; 0 measured; 0 filtered out; finished in 0.01s

     Running unittests src\lib.rs (.calisma\codex-destek-gunluk\target\debug\build\vidshrink-core/51cb252f013c9f0f\out\vidshrink_core-51cb252f013c9f0f.exe)

running 6 tests
test countdown::tests::duraklatinca_kalan_sure_saklanir ... ok
test edit::export::smart::tests::govde_hem_sure_hem_paket_ilerleyince_vardir ... ok
test edit::export::steps::tests::klasor_ve_ad_tek_ayracla_birlesir ... ok
test playback_focus::tests::pause_all_stops_every_surface ... ok
test playback_focus::tests::claiming_new_surface_pauses_previous ... ok
test playback_focus::tests::stale_generation_cannot_resume_after_release ... ok

test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\adlar.rs (.calisma\codex-destek-gunluk\target\debug\build\vidshrink-core/e046eeab1c7e4038\out\adlar-e046eeab1c7e4038.exe)

running 5 tests
test kurgu_onayari_kaydi_csharp_ile_ayni ... ok
test ad_desenleri_csharp_ile_ayni ... ok
test kurgu_onayarlari_csharp_ile_ayni ... ok
test kayit_adlari_csharp_ile_ayni ... ok
test duzenleyici_cikti_adlari_csharp_ile_ayni ... ok

test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.06s

     Running tests\adres.rs (.calisma\codex-destek-gunluk\target\debug\build\vidshrink-core/b6393f101d1d4cdb\out\adres-b6393f101d1d4cdb.exe)

running 4 tests
test ad_yolun_son_parcasi_yoksa_sunucu ... ok
test alti_sema_taninir_gerisi_adres_sayilmaz ... ok
test sorgu_parca_ve_kullanici_bilgisi_kayittan_duser ... ok
test metinden_ve_bagimsiz_degiskenlerden_ilk_adres_alinir ... ok

test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\aktarma.rs (.calisma\codex-destek-gunluk\target\debug\build\vidshrink-core/9f9bf61ddaae21d1\out\aktarma-9f9bf61ddaae21d1.exe)

running 9 tests
test baslangictan_once_biten_bolum_duser ... ok
test gecmeli_goruntude_yalniz_mpeg2_akilli_kesilir ... ok
test mpeg2_bit_hizi_tam_esikte_kullanilir ... ok
test bolumler_gecis_payi_kadar_kayar ... ok
test tam_pay_kadar_yakin_paket_temiz_kesim_degil ... ok
test vp9_profili_bit_derinligiyle_eslesir ... ok
test sinirda_biten_yazi_komsu_parcayi_bozmaz ... ok
test aktarma_yardimcilari_csharp_ile_ayni ... ok
test aktarma_planlari_csharp_ile_ayni ... ok

test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.28s

     Running tests\aktarma_sinir.rs (.calisma\codex-destek-gunluk\target\debug\build\vidshrink-core/fc0a9d835e20b2a9\out\aktarma_sinir-fc0a9d835e20b2a9.exe)

running 4 tests
test anahtar_kare_kaymasi_esikte_sayilir_ve_en_uzunu_verilir ... ok
test tam_kipe_dusus_yalniz_istenmeden_olunca_bildirilir ... ok
test birlestirilemeyen_kaynak_turleri_tek_tek_reddedilir ... ok
test uzanti_ve_dosya_adi_sinirlari ... ok

test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\altyazi.rs (.calisma\codex-destek-gunluk\target\debug\build\vidshrink-core/6a686da2cee1abd8\out\altyazi-6a686da2cee1abd8.exe)

running 7 tests
test cikarma_komutu_csharp_ile_ayni ... ok
test bayrakli_iz_sirasi ... ok
test dil_ve_tur_karismaz ... ok
test sayimsiz_ve_altyazisiz ... ok
test seyrek_iz_esigi ... ok
test belirsizde_secilmez ... ok
test hash_iki_uctan_toplanir ... ok

test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\altyazikodlama.rs (.calisma\codex-destek-gunluk\target\debug\build\vidshrink-core/0af8b16d0726d09b\out\altyazikodlama-0af8b16d0726d09b.exe)

running 3 tests
test dilin_sayfasi_csharp_ile_ayni ... ok
test tek_baytli_sayfalar_csharp_ile_ayni ... ok
test kodlama_okumasi_csharp_ile_ayni ... ok

test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\bicim.rs (.calisma\codex-destek-gunluk\target\debug\build\vidshrink-core/ff26d94cc51047dd\out\bicim-ff26d94cc51047dd.exe)

running 6 tests
test dosya_adindan_bicim_csharp_ile_ayni ... ok
test zaman_kodu_csharp_ile_ayni ... ok
test srt_yazimi_csharp_ile_ayni ... ok
test kesim_listesi_okumasi_csharp_ile_ayni ... ok
test altyazi_okumasi_csharp_ile_ayni ... ok
test kesim_listesi_yazimi_csharp_ile_ayni ... ok

test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s

     Running tests\cizelge.rs (.calisma\codex-destek-gunluk\target\debug\build\vidshrink-core/5a80681e56d809bc\out\cizelge-5a80681e56d809bc.exe)

running 3 tests
test saniye_csharp_ile_ayni ... ok
test parca_csharp_ile_ayni ... ok
test duzenleme_akisi_csharp_ile_ayni ... ok

test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.10s

     Running tests\destek.rs (.calisma\codex-destek-gunluk\target\debug\build\vidshrink-core/c5197cc26340e535\out\destek-c5197cc26340e535.exe)

running 3 tests
test mevcut_sure_dogrulamasi_kisa_ve_okunamayan_ciktiyi_ayirir ... ok
test gunlukte_tam_yol_ve_kullanici_adi_yok ... ok
test csharp_destek_ve_istek ... ok

test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\dil.rs (.calisma\codex-destek-gunluk\target\debug\build\vidshrink-core/3088690f3559d2db\out\dil-3088690f3559d2db.exe)

running 6 tests
test dil_secimi ... ok
test yer_tutucu_doldurma ... ok
test iki_yuz_yillik_iran_yilbasi_ayni ... ok
test tarih_bicimi_ayni ... ok
test sayi_yuzde_ve_boyut_bicimi_ayni ... ok
test baslik_ve_satir_baglama_ayni ... ok

test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.14s

     Running tests\donustur.rs (.calisma\codex-destek-gunluk\target\debug\build\vidshrink-core/87ecdc23d14b69c7\out\donustur-87ecdc23d14b69c7.exe)

running 1 test
test donusturme_csharp_ile_ayni ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.22s

     Running tests\efekt.rs (.calisma\codex-destek-gunluk\target\debug\build\vidshrink-core/4509755c12dd06fb\out\efekt-4509755c12dd06fb.exe)

running 9 tests
test gecis_ve_yumusatma_adlari_csharp_ile_ayni ... ok
test renk_hesaplari_csharp_ile_ayni ... ok
test kare_ve_tuval_csharp_ile_ayni ... ok
test renk_eslestirme_csharp_ile_ayni ... ok
test etki_duzeltme_csharp_ile_ayni ... ok
test lut_dosyasi_csharp_ile_ayni ... ok
test anahtar_izleri_csharp_ile_ayni ... ok
test parca_islemleri_csharp_ile_ayni ... ok
test etki_islemleri_ve_filtreleri_csharp_ile_ayni ... ok

test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.07s

     Running tests\guncelleme.rs (.calisma\codex-destek-gunluk\target\debug\build\vidshrink-core/91877535ca7e68f5\out\guncelleme-91877535ca7e68f5.exe)

running 11 tests
test an_okunup_yazilinca_degismez ... ok
test yanlis_turdeki_alan_oburlerini_dusurmez ... ok
test klasor_disina_cikan_yol_reddedilir ... ok
test rozet_metni_ayni ... ok
test varsayilan_acik_gocu_ayni ... ok
test mimari_karari_ayni ... ok
test paket_adlari_ayni ... ok
test surum_karsilastirmasi_ayni ... ok
test manifest_okumasi_ayni ... ok
test guncelleme_sagligi_ayni ... ok
test ayar_dosyasi_ayni_okunur_ve_yazilir ... ok

test result: ok. 11 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s

     Running tests\hdr10arti.rs (.calisma\codex-destek-gunluk\target\debug\build\vidshrink-core/af78bef70cc0526c\out\hdr10arti-af78bef70cc0526c.exe)

running 1 test
test hdr10_arti_json_csharp_ile_ayni ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\izleme.rs (.calisma\codex-destek-gunluk\target\debug\build\vidshrink-core/855c0cf569c16e5a\out\izleme-855c0cf569c16e5a.exe)

running 3 tests
test adaylar_ayni ... ok
test durum_dosyasi_ayni_yerden_okunur_bozugu_ayni_adla_saklanir ... ok
test izleme_ayni_olaylari_ayni_sirayla_yasar ... ok

test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.09s

     Running tests\kalite.rs (.calisma\codex-destek-gunluk\target\debug\build\vidshrink-core/4f38d4957cc28988\out\kalite-4f38d4957cc28988.exe)

running 2 tests
test canceled_search_does_not_sample ... ok
test csharp_quality_decisions ... ok

test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\kaynak_parcalari.rs (.calisma\codex-destek-gunluk\target\debug\build\vidshrink-core/d42a3060b49a3436\out\kaynak_parcalari-d42a3060b49a3436.exe)

running 7 tests
test ayrilan_cikti_adi_ikinci_ise_verilmez ... ok
test resim_dizisi_csharp_ile_ayni ... ok
test resim_dizisi_bilgisi_csharp_ile_ayni ... ok
test baslik_secimi_csharp_ile_ayni ... ok
test elle_kirpma_csharp_ile_ayni ... ok
test ses_yuksekligi_csharp_ile_ayni ... ok
test dosya_bilgisi_raporu_csharp_ile_ayni ... ok

test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s

     Running tests\kirpma.rs (.calisma\codex-destek-gunluk\target\debug\build\vidshrink-core/e02bb9867b657f75\out\kirpma-e02bb9867b657f75.exe)

running 2 tests
test cikti_denetimi_sinirlari ... ok
test kirpma_plani_csharp_ile_ayni ... ok

test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s

     Running tests\kurgu.rs (.calisma\codex-destek-gunluk\target\debug\build\vidshrink-core/539eb07bc3420ff8\out\kurgu-539eb07bc3420ff8.exe)

running 7 tests
test sifir_uzunluk_ve_eksi_baslangic_reddedilir ... ok
test kenara_itilen_ince_goruntu_tuvalde_kalir ... ok
test ses_muzik_ve_kat_csharp_ile_ayni ... ok
test isaret_ve_iz_csharp_ile_ayni ... ok
test yazi_katmani_csharp_ile_ayni ... ok
test sahne_bolme_csharp_ile_ayni ... ok
test islem_dizileri_csharp_ile_ayni ... ok

test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.42s

     Running tests\kurulum.rs (.calisma\codex-destek-gunluk\target\debug\build\vidshrink-core/0d3fff3699c54bfb\out\kurulum-0d3fff3699c54bfb.exe)

running 19 tests
test cevrimdisi_isaret_okunur ... ok
test ilerleme_cubugu_geri_gitmez_ve_tavani_asmaz ... ok
test path_kaydi_turunu_korur ... ok
test eski_uygulama_kaydi_yalniz_kurulum_yoksa_silinir ... ok
test kaldirma_kaydi_yazilir_ve_silinir ... ok
test silme_siniri_programs_klasorunun_kendisini_vermez ... ok
test secenekler_cozulur ... ok
test menu_yeniden_yazilinca_eski_girdiler_kalmaz ... ok
test pimler_ayni ... ok
test paket_bildirimi_ayni ... ok
test yol_degeri_ayni ... ok
test diller_ve_etiketler_ayni ... ok
test kimlik_ve_uzantilar_ayni ... ok
test kaldirma_ve_toplu_atama_komutu_ayni ... ok
test kayit_kokleri_ayni ... ok
test baskasinin_kaydina_dokunulmaz ... ok
test panel_ayni ... ok
test yol_kurallari_ayni ... ok
test kayit_defterine_yazilan_ve_silinen_ayni ... ok

test result: ok. 19 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.09s

     Running tests\liste.rs (.calisma\codex-destek-gunluk\target\debug\build\vidshrink-core/cffcaf3a0e889d59\out\liste-cffcaf3a0e889d59.exe)

running 7 tests
test listenin_kodlamasi ... ok
test unix_yollari ... ok
test liste_yazmasi_csharp_ile_ayni ... ok
test istasyon_basligi_csharp_ile_ayni ... ok
test liste_adi_csharp_ile_ayni ... ok
test hls_katmanlari_csharp_ile_ayni ... ok
test liste_okumasi_csharp_ile_ayni ... ok

test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\onayar.rs (.calisma\codex-destek-gunluk\target\debug\build\vidshrink-core/45b753ef452e43fd\out\onayar-45b753ef452e43fd.exe)

running 12 tests
test defter_is_ayarlarini_tasir ... ok
test tam_o_saatte_baslatma_ertesi_gune_kalir ... ok
test iceri_alma_ve_kaydetme ... ok
test yuva_hesabi_csharp_ile_ayni ... ok
test sayi_yazimi_csharp_ile_ayni ... ok
test gomulu_onayarlar_csharp_ile_ayni ... ok
test defter_csharp_ile_ayni ... ok
test zamanlama_csharp_ile_ayni ... ok
test donustur_onayari_csharp_ile_ayni ... ok
test onayardan_plan_csharp_ile_ayni ... ok
test kucult_onayari_csharp_ile_ayni ... ok
test elfreni_cevirisi_csharp_ile_ayni ... ok

test result: ok. 12 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.07s

     Running tests\onizleme.rs (.calisma\codex-destek-gunluk\target\debug\build\vidshrink-core/c5482e13cd2ce475\out\onizleme-c5482e13cd2ce475.exe)

running 3 tests
test zaman_ve_renk_yazimi_csharp_ile_ayni ... ok
test altyazi_belgesi_csharp_ile_ayni ... ok
test onizleme_csharp_ile_ayni ... ok

test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.04s

     Running tests\otio.rs (.calisma\codex-destek-gunluk\target\debug\build\vidshrink-core/828ad9a46663cd37\out\otio-828ad9a46663cd37.exe)

running 3 tests
test otio_yazimi_csharp_ile_ayni ... ok
test okunan_otio_projeye_doner ... ok
test otio_okumasi_csharp_ile_ayni ... ok

test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.07s

     Running tests\parca.rs (.calisma\codex-destek-gunluk\target\debug\build\vidshrink-core/c786b8d0f9f9e9c5\out\parca-c786b8d0f9f9e9c5.exe)

running 2 tests
test yapay_zeka_plani_csharp_ile_ayni ... ok
test onizleme_parcasi_csharp_ile_ayni ... ok

test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.12s

     Running tests\plan.rs (.calisma\codex-destek-gunluk\target\debug\build\vidshrink-core/7e7215fc9badadf7\out\plan-7e7215fc9badadf7.exe)

running 2 tests
test csharp_planiyla_birebir ... ok
test genis_kumede_csharp_ile_birebir ... ok

test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 8.44s

     Running tests\proje.rs (.calisma\codex-destek-gunluk\target\debug\build\vidshrink-core/8cf3de0372218598\out\proje-8cf3de0372218598.exe)

running 4 tests
test bos_kurgu_ve_eksik_damga_hata_verir ... ok
test hiz_yazilari_ve_gecersiz_metin ... ok
test proje_dosyasi_csharp_ile_ayni ... ok
test bozuk_proje_dosyasi_csharp_gibi_okunur ... ok

test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.73s

     Running tests\sayi.rs (.calisma\codex-destek-gunluk\target\debug\build\vidshrink-core/88cb4f0850f8c00b\out\sayi-88cb4f0850f8c00b.exe)

running 1 test
test csharp_ile_birebir ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s

     Running tests\yardimci.rs (.calisma\codex-destek-gunluk\target\debug\build\vidshrink-core/4cf2ceee190ef5e0\out\yardimci-4cf2ceee190ef5e0.exe)

running 8 tests
test bolme_ve_denetim_csharp_ile_ayni ... ok
test slayt_ve_yazi_tipi_csharp_ile_ayni ... ok
test serit_csharp_ile_ayni ... ok
test ses_tepeleri_csharp_ile_ayni ... ok
test sessizlik_csharp_ile_ayni ... ok
test ara_klip_csharp_ile_ayni ... ok
test yeniden_paketleme_csharp_ile_ayni ... ok
test on_klip_csharp_ile_ayni ... ok

test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.08s

     Running tests\yoklama.rs (.calisma\codex-destek-gunluk\target\debug\build\vidshrink-core/8bd6e660e7ad1283\out\yoklama-8bd6e660e7ad1283.exe)

running 4 tests
test siyah_kenar_csharp_ile_ayni ... ok
test kalibrasyon_csharp_ile_ayni ... ok
test ornekleme_csharp_ile_ayni ... ok
test sahne_haritasi_csharp_ile_ayni ... ok

test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.04s

     Running unittests src\lib.rs (.calisma\codex-destek-gunluk\target\debug\build\vidshrink-ffmpeg/674ee851c95465f4\out\vidshrink_ffmpeg-674ee851c95465f4.exe)

running 6 tests
test disk::tests::gereken_alan_hedefin_uc_kati_ve_iki_yuz ... ok
test measure::tests::paralel_sonuclar_sirasini_korur ... ok
test measure::tests::paralel_iptali_iletir ... ok
test disk::tests::olmayan_dosyanin_surucusu_okunur ... ok
test control::tests::duraktaki_sure_sayilmaz ... ok
test control::tests::durakta_bekleyen_surdurunce_ya_da_iptalde_gecer ... ok

test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.15s

     Running tests\artiklar.rs (.calisma\codex-destek-gunluk\target\debug\build\vidshrink-ffmpeg/6aa86e9c66ffb0fe\out\artiklar-6aa86e9c66ffb0fe.exe)

running 3 tests
test olu_sahibin_kirasi_toplanir_tabani_tutmaz ... ok
test canli_sahibin_yazabilecegi_durur_oncesi_gider ... ok
test yalniz_eski_vidshrink_dosyalari_silinir ... ok

test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\attempts.rs (.calisma\codex-destek-gunluk\target\debug\build\vidshrink-ffmpeg/4fc3717f29cbef35\out\attempts-4fc3717f29cbef35.exe)

running 1 test
test deneme_dongusu_csharp_ile_birebir ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.06s

     Running tests\calistirici.rs (.calisma\codex-destek-gunluk\target\debug\build\vidshrink-ffmpeg/67028453facbed3a\out\calistirici-67028453facbed3a.exe)

running 6 tests
test idet_son_dolu_satiri_okur ... ok
test bozuk_cikti_nedenini_soyler ... ok
test kalan_sure_yuzde_birden_sonra_verilir ... ok
test kaynak_uzantisi_korunur ... ok
test paketler_ses_ve_goruntuyle_sinirli ... ok
test kirpma_komutu_yalniz_gereken_uclari_yazar ... ok

test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\canli.rs (.calisma\codex-destek-gunluk\target\debug\build\vidshrink-ffmpeg/4d34ab0effd4eccc\out\canli-4d34ab0effd4eccc.exe)

running 3 tests
test acilmayan_girdi_kodu_ve_hata_metnini_verir ... ok
test durmayan_surec_sure_dolunca_birakilir_ve_zorla_kapanir ... ok
test ffmpeg_q_ile_kapanir_ve_dosya_okunur_kalir ... ok

test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.27s

     Running tests\destek.rs (.calisma\codex-destek-gunluk\target\debug\build\vidshrink-ffmpeg/dd12f565c06309c9\out\destek-dd12f565c06309c9.exe)

running 3 tests
test gercek_teslim_tarihi_yalniz_secenek_acikken_korur ... ignored, ffmpeg ister
test kaynak_tarihi_csharp_ile_ayni ... ok
test gunluk_esikte_doner_ve_son_kayit_ustu_yazilir ... ok

test result: ok. 2 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.04s

     Running tests\duraklatma.rs (.calisma\codex-destek-gunluk\target\debug\build\vidshrink-ffmpeg/fdc6b526d2268729\out\duraklatma-fdc6b526d2268729.exe)

running 3 tests
test durakta_yeni_surec_baslamaz ... ok
test durakta_iptal_sureci_bitirir ... ok
test durakta_dosya_buyumez_surdurunce_is_biter ... ok

test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 3.75s

     Running tests\ffprobe.rs (.calisma\codex-destek-gunluk\target\debug\build\vidshrink-ffmpeg/ebfe3e3153726f60\out\ffprobe-ebfe3e3153726f60.exe)

running 1 test
test yoklama_csharp_ile_ayni ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.04s

     Running tests\izleme.rs (.calisma\codex-destek-gunluk\target\debug\build\vidshrink-ffmpeg/9a463e34a0a36749\out\izleme-9a463e34a0a36749.exe)

running 10 tests
test uzun_yol_kisaltilir ... ok
test ayni_klasor_farkli_yazilsa_da_taninir ... ok
test yazilmakta_olan_dosya_kilitli_sayilir ... ok
test durum_anahtari_csharp_ile_ayni ... ok
test kuyruk_yalniz_yeni_dusen_videoyu_bir_kez_alir ... ok
test klasor_islenir_yeniden_baslayinca_tekrarlanmaz ... ok
test durum_yazilabilen_ilk_yere_acilir_ve_iz_birakmaz ... ok
test islenirken_degisen_dosyanin_ciktisi_silinir ... ok
test kuyruk_dongusu_bulur_ve_kaybi_bir_kez_duyurur ... ok
test iptal_beklemeyi_hemen_keser ... ok

test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.10s

     Running tests\kalite.rs (.calisma\codex-destek-gunluk\target\debug\build\vidshrink-ffmpeg/73a57714cdac2e83\out\kalite-73a57714cdac2e83.exe)

running 4 tests
test tiny_live_quality_and_cleanup ... ignored, requires FFmpeg and ffprobe with zscale and ssim
test fake_timestamp_and_metric_outputs ... ok
test fake_probe_budget_cancel_and_offload ... ok
test csharp_metric_and_probe_helpers ... ok

test result: ok. 3 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\kaynaklar.rs (.calisma\codex-destek-gunluk\target\debug\build\vidshrink-ffmpeg/58fb9fa09cc59b52\out\kaynaklar-58fb9fa09cc59b52.exe)

running 1 test
test resim_klasoru_ve_ses_yuksekligi_gercek_dosyada ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.13s

     Running tests\kurgu_dosyalari.rs (.calisma\codex-destek-gunluk\target\debug\build\vidshrink-ffmpeg/724f1a7dba4e1352\out\kurgu_dosyalari-724f1a7dba4e1352.exe)

running 6 tests
test adlar_sabit_ve_girdiye_bagli ... ok
test kucuk_resim_kuyrugu_sirali_iptal_edilir_ve_sinirli ... ok
test eski_ara_klip_silinir_kullanilan_ve_yeni_kalir ... ok
test vekil_kaynagin_damgasiyla_bulunur ... ok
test proje_ara_klibini_korur_okunmayan_proje_silmeyi_durdurur ... ok
test olu_surecin_gecis_klasoru_silinir ... ok

test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\kuyruk.rs (.calisma\codex-destek-gunluk\target\debug\build\vidshrink-ffmpeg/37a10db6d82b7f9b\out\kuyruk-37a10db6d82b7f9b.exe)

running 8 tests
test siradaki_isler_tasinir_degisir_cikarilir ... ok
test kullanici_onayarlari_dosyada_kalir ... ok
test pompa_birakilinca_kosan_is_durur ... ok
test defter_yazar_siler_ve_sahipsizi_bir_kez_alir ... ok
test iptal_yalniz_o_isi_durdurur_hepsini_iptal_sirayi_bosaltir ... ok
test surec_canliligi ... ok
test donanim_yuvasi_ikiyle_sinirli_ve_iptal_edilebilir ... ok
test siniri_asmadan_hepsini_kosar_ve_bir_kez_bosalir ... ok

test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.18s

     Running tests\listeler.rs (.calisma\codex-destek-gunluk\target\debug\build\vidshrink-ffmpeg/d8fc8b1c47b8d855\out\listeler-d8fc8b1c47b8d855.exe)

running 4 tests
test birakilan_klasor_bir_duzey_taranir ... ok
test yazilamayan_liste_gecici_dosya_birakmaz ... ok
test yazilan_liste_geri_okunur ... ok
test adli_listeler ... ok

test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s

     Running tests\onizleme.rs (.calisma\codex-destek-gunluk\target\debug\build\vidshrink-ffmpeg/2ad5b09790039269\out\onizleme-2ad5b09790039269.exe)

running 3 tests
test yeniden_paketleme_kaynagi_korur_ve_iz_cikarir ... ok
test yeni_istek_yuruyen_parcayi_keser ... ok
test parca_cifti_uretilir_ve_eskisi_silinir ... ok

test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.80s

     Running tests\projeler.rs (.calisma\codex-destek-gunluk\target\debug\build\vidshrink-ffmpeg/f74761cbcd253f1c\out\projeler-f74761cbcd253f1c.exe)

running 7 tests
test bos_klasor_ve_sifir_tavan_reddedilir ... ok
test tavani_asan_en_eski_projeler_silinir ... ok
test dosya_adlari_csharp_ile_ayni ... ok
test baska_kaynagin_dosyasi_acilmaz ... ok
test kaydedilen_proje_geri_acilir ... ok
test renk_dosyasi_bulunamazsa_proje_yanina_bakilir ... ok
test yazilamayan_yerde_gecici_dosya_kalmaz ... ok

test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.04s

     Running tests\teslim.rs (.calisma\codex-destek-gunluk\target\debug\build\vidshrink-ffmpeg/763dfc5f714fac33\out\teslim-763dfc5f714fac33.exe)

running 7 tests
test bellek_siniri_makineden_okunur ... ok
test iptal_kalan_isleri_de_iptal_eder ... ok
test parca_ilerlemesi_butune_oranlanir ... ok
test toplu_teslim_sirayla_yurur_ve_hatayi_gecer ... ok
test damga_dosyayla_degisir ... ok
test lut_karisimi_bir_kez_yazilir ... ok
test yazi_tipi_yalniz_kurulu_olandan_kopyalanir ... ok

test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s

     Running tests\yabanci_ses.rs (.calisma\codex-destek-gunluk\target\debug\build\vidshrink-ffmpeg/b987bced8a0ba333\out\yabanci_ses-b987bced8a0ba333.exe)

running 2 tests
test paketler_akisa_gore_sayilir_bozuk_satir_atlanir ... ok
test isaretli_altyazi_varken_dosya_taranmaz ... ok

test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running unittests src\lib.rs (.calisma\codex-destek-gunluk\target\debug\build\vidshrink-update/8206e3c39b8cbe4d\out\vidshrink_update-8206e3c39b8cbe4d.exe)

running 14 tests
test gate::tests::kapinin_adi_csharp_ile_ayni ... ok
test gate::tests::sahibi_olen_kapi_alinabilir ... ok
test gate::tests::kapi_tek_kisiliktir_ve_birakilinca_acilir ... ok
test swap::tests::takasin_koymadigi_dosyaya_geri_alma_dokunmaz ... ok
test swap::tests::gecici_kilit_cozulunce_yarim_takas_geri_alinir ... ok
test swap::tests::kilitli_dosya_takasi_dusurur_eski_surum_kalir ... ok
test swap::tests::takas_yeni_surumu_koyar_ve_gunlugu_siler ... ok
test swap::tests::kosan_program_takas_edilir ... ok
test swap::tests::sahne_silinmis_olsa_da_geri_alinir ... ok
test swap::tests::bozuk_gunluk_dosyalara_dokunmaz ... ok
test swap::tests::hata_veren_adim_kendi_kendine_geri_alinir ... ok
test swap::tests::yarim_kalan_takasin_ustune_yeni_takas_once_geri_alir ... ok
test swap::tests::surec_her_adimda_olse_de_klasor_eski_surume_doner ... ok
test swap::tests::geri_alma_da_yarida_kesilse_sonraki_acilis_tamamlar ... ok

test result: ok. 14 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.36s

     Running tests\artiklar.rs (.calisma\codex-destek-gunluk\target\debug\build\vidshrink-update/4e994e76f63d568e\out\artiklar-4e994e76f63d568e.exe)

running 5 tests
test kilitli_eski_ornek_yeni_ornekle_dosya_paylasmaz ... ok
test listedeki_disari_cikan_yol_yok_sayilir ... ok
test sonraki_surumun_biraktigi_dosya_da_silinir ... ok
test eski_paketin_dosyalari_silinir_kullanicininki_kalir ... ok
test yarim_kurulumda_ve_listesiz_pakette_hicbir_sey_silinmez ... ok

test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s

     Running tests\destek.rs (.calisma\codex-destek-gunluk\target\debug\build\vidshrink-update/bd043c40ff5b57b9\out\destek-bd043c40ff5b57b9.exe)

running 3 tests
test csharp_bildirim_dosyasiyla_uyumlu ... ok
test csharp_elle_denetim_sonuclari_ve_saglik ... ok
test paket_yalniz_sistem_ve_mevcut_gunlukleri_alir ... ok

test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.10s

     Running tests\dosyalar.rs (.calisma\codex-destek-gunluk\target\debug\build\vidshrink-update/fcb8f69de5ed646d\out\dosyalar-fcb8f69de5ed646d.exe)

running 8 tests
test surum_isareti_okunur ... ok
test klasorler_tasinabilir_kipe_ve_degiskene_uyar ... ok
test eski_surumun_onbellegi_okunur ... ok
test yalniz_degisen_dosyalar_listelenir ... ok
test ayar_yazilinca_bilinmeyen_alan_kalir ... ok
test onbellek_dosya_degisene_kadar_ozeti_yeniden_hesaplamaz ... ok
test ucuncu_dususte_takildi_sayilir ... ok
test ozet_bilinen_degere_esit ... ok

test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s

     Running tests\indirme.rs (.calisma\codex-destek-gunluk\target\debug\build\vidshrink-update/bd8ba61b338d79a6\out\indirme-bd8ba61b338d79a6.exe)

running 15 tests
test gercek_yayinin_manifesti_okunur ... ignored, ağ ister
test hiz_siniri_yalniz_acikken_bekletir ... ok
test ozet_satirlari ... ok
test kilit_tek_kisiliktir ... ok
test dosyalar_ayniysa_yalniz_surum_isareti_yazilir ... ok
test kullanilan_menu_dosyasi_yana_alinip_yenilenir ... ok
test iptal_indirmeyi_durdurur_ve_kalan_yerden_surer ... ok
test klasordeki_paket_iner_kurulur_ve_guncel_sayilir ... ok
test hic_acilmayan_menu_dosyasi_kurulumu_dusurmez ... ok
test sahnede_bozulan_dosya_kurulmaz ... ok
test fazla_uzun_yarim_dosya_bastan_iner ... ok
test hazir_sahne_yeniden_indirilmez_yeni_surum_sahneyi_yeniler ... ok
test kopan_indirme_kaldigi_yerden_surer ... ok
test bozuk_yayin_kurulu_surume_dokunmaz ... ok
test sunucuda_olmayan_manifest_ve_kapali_sunucu_ayri_hatadir ... ok

test result: ok. 14 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 2.16s

     Running tests\kosu.rs (.calisma\codex-destek-gunluk\target\debug\build\vidshrink-update/7e262434544a4ee7\out\kosu-7e262434544a4ee7.exe)

running 8 tests
test prova_yalniz_indirir ... ok
test bos_klasore_kurulur_ikinci_kosu_guncel_der ... ok
test baska_klasorun_uygulamasi_beklenmez ... ok
test hazir_sahne_ikinci_kez_kurulmaz ... ok
test kosan_uygulamanin_ustune_kurulmaz_kapaninca_kurulur ... ok
test suresinde_inmeyen_guncelleme_birakilir ... ok
test beklerken_kapanan_uygulamadan_sonra_kurulur ... ok
test kapi_ve_kilit_tutulurken_kurulmaz ... ok

test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.65s

   Doc-tests vidshrink_cli

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

   Doc-tests vidshrink_core

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

   Doc-tests vidshrink_ffmpeg

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

   Doc-tests vidshrink_update

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

</details>
