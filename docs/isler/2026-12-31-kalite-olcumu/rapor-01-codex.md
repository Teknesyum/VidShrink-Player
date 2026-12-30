Durum: BİTTİ

## Teslim

`codex/kalite-olcumu` dalında `ef7e5e3f3` tabanında çalışıldı. Mevcut Rust dosyalarına modül satırları eklendi. C# üreticisi ve çağrı tablosu hazır. Commit ve itme yapılmadı.

| Madde | C# dosya:satır | Rust dosya:satır | Sınayan test | Denenmeyen |
| --- | --- | --- | --- | --- |
| Arama | `src/VidShrink.Core/BracketSearch.cs:20`, `MeasuredQualitySearch.cs:27` | `vidshrink-core/src/engine/quality_search.rs:36`, `:183` | `csharp_quality_decisions` ve `canceled_search_does_not_sample` | Arayüzden gerçek örnek kodlamalı arama. |
| Kalite ölçer | `src/VidShrink.Ffmpeg/QualityMeter.cs:104`, `:308`, `OutputQualityCheck.cs:105` | `vidshrink-ffmpeg/src/quality.rs:549`, `:643`, `:766`, `:945` | `csharp_metric_and_probe_helpers`, `fake_timestamp_and_metric_outputs`, `tiny_live_quality_and_cleanup` | Gerçek HDR ve tonemap örnekleri, hasarlı sahnenin gerçek klipte ayrıştırılması ve sürümler arası VMAF puanı. |
| Tavan koruması | `src/VidShrink.Core/CeilingGuard.cs:30` | `vidshrink-core/src/engine/retry.rs:298`, `ceiling_guard.rs:1` | `csharp_quality_decisions` içindeki dokuz plan satırı | Yeni uçtan uca koşucu senaryosu. |
| Donanım hükmü | `src/VidShrink.Core/HardwareVerdict.cs:109` | `vidshrink-core/src/engine/hardware_verdict.rs:80` | `csharp_quality_decisions` içindeki 30 hüküm ve ayar satırı | Gerçek donanım yoklaması ve arayüz bağlantısı. |
| Başarım yoklaması | `src/VidShrink.Core/PerformanceCheck.cs:222`, `src/VidShrink.Ffmpeg/PerformanceProbe.cs:103` | `vidshrink-core/src/engine/performance.rs:163`, `vidshrink-ffmpeg/src/performance_probe.rs:136` | `csharp_quality_decisions`, `csharp_metric_and_probe_helpers`, `fake_probe_budget_cancel_and_offload` | Gerçek başarım yoklaması, canlı CPU kalibrasyonu ve stres. |

## Plandan sapmalar ve açık sorular

- Tavan hesabını yeniden yazmadım. Koşucu bağlantısı zaten `vidshrink-ffmpeg/src/attempts.rs:399` satırında. C# ayrıca İngilizce `Reason` metni yazıyor. Rust mevcut `RetryScaled` neden kodunu taşıyor. İngilizce metin birebir istenirse mevcut `engine/retry.rs` için ayrı davranış değişikliği gerekir.
- Başarım yolu Windows’ta süreç CPU zamanını ve iş parçacığı kalibrasyonunu okuyor. Diğer hedeflerde CPU sayacı ölçülemiyor, duvar süresinden türetilen sonuçlar kullanılabiliyor.
- Kalite ve başarım işleyicilerinin arayüze bağlanacağı çağrılar `docs/olcumler/rust-kalite-olcumu.md` tablosunda.

Son okumada iptal sırasında çocuğun kapanmasını, iki süreç borusunun boşaltılmasını ve geçici dosya sahipliğini denetledim. Kalite ölçer mevcut `tools::run` ve `run_with` çağrılarını kullanıyor. Performans yoklaması sonlanamayan çocuğu durduruyor. Geçici dosyalar C# ön ekleriyle ve çakışmasız oluşturulup kapsamdan çıkarken kaldırılıyor. Core hesapları saat, ortam ve dosya okumuyor.

## Doğrulama

- 200 C# satırı yeniden üretildi ve bayt bayt aynı çıktı. Rust testleri metin ve argümanları birebir, kayan noktalı hesapları yuvarlama düzeyinde eşledi.
- `cargo fmt --all --check`, `cargo clippy --locked --workspace --all-targets -- -D warnings` ve `OluUyeTests.OluOzellikYuzeyiPimlenenKume` geçti.
- Linux hedefi için `cargo check --locked --target x86_64-unknown-linux-gnu -p vidshrink-core -p vidshrink-ffmpeg --all-targets` geçti. Önceden var olan `artiklar.rs` ve `izleme.rs` testlerinde kullanılmayan içe aktarımlar bildirildi.
- Ayrı `#[ignore]` denemesinde bir saniyelik sentetik klipte SSIM ve VMAF çalıştı, ilerleme geldi, iptal hatası döndü ve VMAF günlüğü kaldırıldı. Aynı FFmpeg kullanıldı.
- `cargo test --locked --workspace` değiştirilmeyen `vidshrink-update` testlerinde Windows paylaşım ihlali (OS 32) ile durdu. İlk koşum `eski_paketin_dosyalari_silinir_kullanicininki_kalir` testinde durdu. Tek iş parçacığıyla ve güncelleme sandığı tek başına tekrar koşulduğunda `geri_alma_da_yarida_kesilse_sonraki_acilis_tamamlar` ve `yarim_kalan_takasin_ustune_yeni_takas_once_geri_alir` başarısız oldu. Görevin core, FFmpeg ve CLI kabul koşumu geçti.
- Kabul koşumunda 250 test geçti, 14 test varsayılan olarak yok sayıldı.

## Kabul komutunun ham çıktısı

`cargo test --locked --manifest-path rust/Cargo.toml -p vidshrink-core -p vidshrink-ffmpeg -p vidshrink-cli` çıkış kodu 0.

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.18s
     Running unittests src\lib.rs (.calisma\codex-kalite-olcumu\target\debug\build\vidshrink-cli/201e66332013f4a1\out\vidshrink_cli-201e66332013f4a1.exe)

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running unittests src\main.rs (.calisma\codex-kalite-olcumu\target\debug\build\vidshrink-cli/b6016b93cb17a55f\out\vidshrink-b6016b93cb17a55f.exe)

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\donustur.rs (.calisma\codex-kalite-olcumu\target\debug\build\vidshrink-cli/988443e84f25200e\out\donustur-988443e84f25200e.exe)

running 11 tests
test gif_hedefe_iner ... ignored, ffmpeg ister
test iptal_ve_hata_iz_birakmaz ... ignored, ffmpeg ister
test kaplar_ve_kare_dizisi ... ignored, ffmpeg ister
test kesit_boyut_bolum_ve_etiket ... ignored, ffmpeg ister
test aralik ... ok
test boyut_ve_kare_hizi ... ok
test bolum_ve_ek_arguman ... ok
test kare_klasoru_bos_ad_secer ... ok
test kodek_ve_kalite ... ok
test varsayilan_secim ... ok
test kap_ciktidan_okunur ... ok

test result: ok. 7 passed; 0 failed; 4 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\izle.rs (.calisma\codex-kalite-olcumu\target\debug\build\vidshrink-cli/99e700f707d76a10\out\izle-99e700f707d76a10.exe)

running 3 tests
test klasordeki_video_kucultulur_bozuk_olan_not_edilir ... ignored, ffmpeg ister
test izle_istegi_okunur ... ok
test klasor_sorunlari_ayri_kodla_biter ... ok

test result: ok. 2 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.01s

     Running tests\kaynak.rs (.calisma\codex-kalite-olcumu\target\debug\build\vidshrink-cli/a3d9c1606ccdb296\out\kaynak-a3d9c1606ccdb296.exe)

running 1 test
test kaynaklarda_cift_kodlanmis_harf_yok ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.07s

     Running tests\komut.rs (.calisma\codex-kalite-olcumu\target\debug\build\vidshrink-cli/4798447a0e913f8f\out\komut-4798447a0e913f8f.exe)

running 8 tests
test gercek_dosya_hedef_banda_girer ... ignored, ffmpeg ister
test kaynagin_ustune_yazmaz ... ignored, ffmpeg ister
test boyut_birimleri ... ok
test cikti_adi_kimseyi_ezmez ... ok
test olcum_ve_kirpma_secenekleri ... ok
test istek_iki_dilde_okunur ... ok
test webm_tasiyamadigi_kodegi_adlandirmaz ... ok
test eksik_ya_da_yanlis_istek_reddedilir ... ok

test result: ok. 6 passed; 0 failed; 2 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\kurgu_ortami.rs (.calisma\codex-kalite-olcumu\target\debug\build\vidshrink-cli/5a339e2489d734e4\out\kurgu_ortami-5a339e2489d734e4.exe)

running 2 tests
test ses_dalgasi_ve_sessizlik_okunur ... ignored, ffmpeg ister
test vekil_ve_kucuk_resim_uretilir ... ignored, ffmpeg ister

test result: ok. 0 passed; 0 failed; 2 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\teslim.rs (.calisma\codex-kalite-olcumu\target\debug\build\vidshrink-cli/cadcb5a1182f697b\out\teslim-cadcb5a1182f697b.exe)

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

     Running unittests src\lib.rs (.calisma\codex-kalite-olcumu\target\debug\build\vidshrink-core/05a9b433d8db092d\out\vidshrink_core-05a9b433d8db092d.exe)

running 5 tests
test edit::export::smart::tests::govde_hem_sure_hem_paket_ilerleyince_vardir ... ok
test edit::export::steps::tests::klasor_ve_ad_tek_ayracla_birlesir ... ok
test playback_focus::tests::stale_generation_cannot_resume_after_release ... ok
test playback_focus::tests::pause_all_stops_every_surface ... ok
test playback_focus::tests::claiming_new_surface_pauses_previous ... ok

test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\adlar.rs (.calisma\codex-kalite-olcumu\target\debug\build\vidshrink-core/803625eb3ea72c5b\out\adlar-803625eb3ea72c5b.exe)

running 5 tests
test kurgu_onayari_kaydi_csharp_ile_ayni ... ok
test ad_desenleri_csharp_ile_ayni ... ok
test kurgu_onayarlari_csharp_ile_ayni ... ok
test kayit_adlari_csharp_ile_ayni ... ok
test duzenleyici_cikti_adlari_csharp_ile_ayni ... ok

test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.05s

     Running tests\adres.rs (.calisma\codex-kalite-olcumu\target\debug\build\vidshrink-core/2d58209e973ceebc\out\adres-2d58209e973ceebc.exe)

running 4 tests
test ad_yolun_son_parcasi_yoksa_sunucu ... ok
test alti_sema_taninir_gerisi_adres_sayilmaz ... ok
test metinden_ve_bagimsiz_degiskenlerden_ilk_adres_alinir ... ok
test sorgu_parca_ve_kullanici_bilgisi_kayittan_duser ... ok

test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\aktarma.rs (.calisma\codex-kalite-olcumu\target\debug\build\vidshrink-core/b79e1ad9b0c26da1\out\aktarma-b79e1ad9b0c26da1.exe)

running 9 tests
test mpeg2_bit_hizi_tam_esikte_kullanilir ... ok
test bolumler_gecis_payi_kadar_kayar ... ok
test gecmeli_goruntude_yalniz_mpeg2_akilli_kesilir ... ok
test baslangictan_once_biten_bolum_duser ... ok
test tam_pay_kadar_yakin_paket_temiz_kesim_degil ... ok
test vp9_profili_bit_derinligiyle_eslesir ... ok
test sinirda_biten_yazi_komsu_parcayi_bozmaz ... ok
test aktarma_yardimcilari_csharp_ile_ayni ... ok
test aktarma_planlari_csharp_ile_ayni ... ok

test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.25s

     Running tests\aktarma_sinir.rs (.calisma\codex-kalite-olcumu\target\debug\build\vidshrink-core/10c26d3c972da5ee\out\aktarma_sinir-10c26d3c972da5ee.exe)

running 4 tests
test anahtar_kare_kaymasi_esikte_sayilir_ve_en_uzunu_verilir ... ok
test birlestirilemeyen_kaynak_turleri_tek_tek_reddedilir ... ok
test uzanti_ve_dosya_adi_sinirlari ... ok
test tam_kipe_dusus_yalniz_istenmeden_olunca_bildirilir ... ok

test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\altyazi.rs (.calisma\codex-kalite-olcumu\target\debug\build\vidshrink-core/978c923dc7d988ce\out\altyazi-978c923dc7d988ce.exe)

running 7 tests
test bayrakli_iz_sirasi ... ok
test belirsizde_secilmez ... ok
test dil_ve_tur_karismaz ... ok
test sayimsiz_ve_altyazisiz ... ok
test seyrek_iz_esigi ... ok
test cikarma_komutu_csharp_ile_ayni ... ok
test hash_iki_uctan_toplanir ... ok

test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\altyazikodlama.rs (.calisma\codex-kalite-olcumu\target\debug\build\vidshrink-core/ae196478c2fccb3e\out\altyazikodlama-ae196478c2fccb3e.exe)

running 3 tests
test dilin_sayfasi_csharp_ile_ayni ... ok
test tek_baytli_sayfalar_csharp_ile_ayni ... ok
test kodlama_okumasi_csharp_ile_ayni ... ok

test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\bicim.rs (.calisma\codex-kalite-olcumu\target\debug\build\vidshrink-core/cc878b025bbb30b4\out\bicim-cc878b025bbb30b4.exe)

running 6 tests
test dosya_adindan_bicim_csharp_ile_ayni ... ok
test zaman_kodu_csharp_ile_ayni ... ok
test srt_yazimi_csharp_ile_ayni ... ok
test altyazi_okumasi_csharp_ile_ayni ... ok
test kesim_listesi_okumasi_csharp_ile_ayni ... ok
test kesim_listesi_yazimi_csharp_ile_ayni ... ok

test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s

     Running tests\cizelge.rs (.calisma\codex-kalite-olcumu\target\debug\build\vidshrink-core/aeaf8313355dda59\out\cizelge-aeaf8313355dda59.exe)

running 3 tests
test saniye_csharp_ile_ayni ... ok
test parca_csharp_ile_ayni ... ok
test duzenleme_akisi_csharp_ile_ayni ... ok

test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.08s

     Running tests\dil.rs (.calisma\codex-kalite-olcumu\target\debug\build\vidshrink-core/d5fb3d8b0218728d\out\dil-d5fb3d8b0218728d.exe)

running 6 tests
test dil_secimi ... ok
test yer_tutucu_doldurma ... ok
test iki_yuz_yillik_iran_yilbasi_ayni ... ok
test tarih_bicimi_ayni ... ok
test sayi_yuzde_ve_boyut_bicimi_ayni ... ok
test baslik_ve_satir_baglama_ayni ... ok

test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.11s

     Running tests\donustur.rs (.calisma\codex-kalite-olcumu\target\debug\build\vidshrink-core/cfd09fb8cbcf1a55\out\donustur-cfd09fb8cbcf1a55.exe)

running 1 test
test donusturme_csharp_ile_ayni ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.18s

     Running tests\efekt.rs (.calisma\codex-kalite-olcumu\target\debug\build\vidshrink-core/53b78f56adc194d0\out\efekt-53b78f56adc194d0.exe)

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

test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.06s

     Running tests\guncelleme.rs (.calisma\codex-kalite-olcumu\target\debug\build\vidshrink-core/bbd31ec4aa5f26d9\out\guncelleme-bbd31ec4aa5f26d9.exe)

running 11 tests
test an_okunup_yazilinca_degismez ... ok
test yanlis_turdeki_alan_oburlerini_dusurmez ... ok
test klasor_disina_cikan_yol_reddedilir ... ok
test rozet_metni_ayni ... ok
test surum_karsilastirmasi_ayni ... ok
test mimari_karari_ayni ... ok
test varsayilan_acik_gocu_ayni ... ok
test paket_adlari_ayni ... ok
test manifest_okumasi_ayni ... ok
test guncelleme_sagligi_ayni ... ok
test ayar_dosyasi_ayni_okunur_ve_yazilir ... ok

test result: ok. 11 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s

     Running tests\hdr10arti.rs (.calisma\codex-kalite-olcumu\target\debug\build\vidshrink-core/1979f12cb0697fd2\out\hdr10arti-1979f12cb0697fd2.exe)

running 1 test
test hdr10_arti_json_csharp_ile_ayni ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\izleme.rs (.calisma\codex-kalite-olcumu\target\debug\build\vidshrink-core/3c2b2519bec9b60f\out\izleme-3c2b2519bec9b60f.exe)

running 3 tests
test adaylar_ayni ... ok
test durum_dosyasi_ayni_yerden_okunur_bozugu_ayni_adla_saklanir ... ok
test izleme_ayni_olaylari_ayni_sirayla_yasar ... ok

test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.08s

     Running tests\kalite.rs (.calisma\codex-kalite-olcumu\target\debug\build\vidshrink-core/133c8b55f68c0afd\out\kalite-133c8b55f68c0afd.exe)

running 2 tests
test canceled_search_does_not_sample ... ok
test csharp_quality_decisions ... ok

test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\kaynak_parcalari.rs (.calisma\codex-kalite-olcumu\target\debug\build\vidshrink-core/617496d4efd8fb90\out\kaynak_parcalari-617496d4efd8fb90.exe)

running 7 tests
test ayrilan_cikti_adi_ikinci_ise_verilmez ... ok
test resim_dizisi_csharp_ile_ayni ... ok
test resim_dizisi_bilgisi_csharp_ile_ayni ... ok
test baslik_secimi_csharp_ile_ayni ... ok
test elle_kirpma_csharp_ile_ayni ... ok
test ses_yuksekligi_csharp_ile_ayni ... ok
test dosya_bilgisi_raporu_csharp_ile_ayni ... ok

test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s

     Running tests\kirpma.rs (.calisma\codex-kalite-olcumu\target\debug\build\vidshrink-core/a454e2433ea8bf0d\out\kirpma-a454e2433ea8bf0d.exe)

running 2 tests
test cikti_denetimi_sinirlari ... ok
test kirpma_plani_csharp_ile_ayni ... ok

test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s

     Running tests\kurgu.rs (.calisma\codex-kalite-olcumu\target\debug\build\vidshrink-core/4a3530eba977dcba\out\kurgu-4a3530eba977dcba.exe)

running 7 tests
test kenara_itilen_ince_goruntu_tuvalde_kalir ... ok
test sifir_uzunluk_ve_eksi_baslangic_reddedilir ... ok
test ses_muzik_ve_kat_csharp_ile_ayni ... ok
test isaret_ve_iz_csharp_ile_ayni ... ok
test sahne_bolme_csharp_ile_ayni ... ok
test yazi_katmani_csharp_ile_ayni ... ok
test islem_dizileri_csharp_ile_ayni ... ok

test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.39s

     Running tests\kurulum.rs (.calisma\codex-kalite-olcumu\target\debug\build\vidshrink-core/3634624a09a98d31\out\kurulum-3634624a09a98d31.exe)

running 19 tests
test cevrimdisi_isaret_okunur ... ok
test kaldirma_kaydi_yazilir_ve_silinir ... ok
test eski_uygulama_kaydi_yalniz_kurulum_yoksa_silinir ... ok
test path_kaydi_turunu_korur ... ok
test ilerleme_cubugu_geri_gitmez_ve_tavani_asmaz ... ok
test silme_siniri_programs_klasorunun_kendisini_vermez ... ok
test secenekler_cozulur ... ok
test menu_yeniden_yazilinca_eski_girdiler_kalmaz ... ok
test paket_bildirimi_ayni ... ok
test pimler_ayni ... ok
test yol_degeri_ayni ... ok
test kimlik_ve_uzantilar_ayni ... ok
test kaldirma_ve_toplu_atama_komutu_ayni ... ok
test diller_ve_etiketler_ayni ... ok
test kayit_kokleri_ayni ... ok
test baskasinin_kaydina_dokunulmaz ... ok
test panel_ayni ... ok
test yol_kurallari_ayni ... ok
test kayit_defterine_yazilan_ve_silinen_ayni ... ok

test result: ok. 19 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.07s

     Running tests\liste.rs (.calisma\codex-kalite-olcumu\target\debug\build\vidshrink-core/b68bf7a04116a2bf\out\liste-b68bf7a04116a2bf.exe)

running 7 tests
test listenin_kodlamasi ... ok
test unix_yollari ... ok
test liste_adi_csharp_ile_ayni ... ok
test liste_yazmasi_csharp_ile_ayni ... ok
test istasyon_basligi_csharp_ile_ayni ... ok
test liste_okumasi_csharp_ile_ayni ... ok
test hls_katmanlari_csharp_ile_ayni ... ok

test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\onayar.rs (.calisma\codex-kalite-olcumu\target\debug\build\vidshrink-core/1ac4d6617688188b\out\onayar-1ac4d6617688188b.exe)

running 12 tests
test defter_is_ayarlarini_tasir ... ok
test tam_o_saatte_baslatma_ertesi_gune_kalir ... ok
test iceri_alma_ve_kaydetme ... ok
test sayi_yazimi_csharp_ile_ayni ... ok
test defter_csharp_ile_ayni ... ok
test zamanlama_csharp_ile_ayni ... ok
test yuva_hesabi_csharp_ile_ayni ... ok
test onayardan_plan_csharp_ile_ayni ... ok
test gomulu_onayarlar_csharp_ile_ayni ... ok
test kucult_onayari_csharp_ile_ayni ... ok
test donustur_onayari_csharp_ile_ayni ... ok
test elfreni_cevirisi_csharp_ile_ayni ... ok

test result: ok. 12 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.06s

     Running tests\onizleme.rs (.calisma\codex-kalite-olcumu\target\debug\build\vidshrink-core/9f284bfa46d6a7f2\out\onizleme-9f284bfa46d6a7f2.exe)

running 3 tests
test zaman_ve_renk_yazimi_csharp_ile_ayni ... ok
test altyazi_belgesi_csharp_ile_ayni ... ok
test onizleme_csharp_ile_ayni ... ok

test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.04s

     Running tests\otio.rs (.calisma\codex-kalite-olcumu\target\debug\build\vidshrink-core/2a737e211e57af8a\out\otio-2a737e211e57af8a.exe)

running 3 tests
test otio_yazimi_csharp_ile_ayni ... ok
test okunan_otio_projeye_doner ... ok
test otio_okumasi_csharp_ile_ayni ... ok

test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.06s

     Running tests\plan.rs (.calisma\codex-kalite-olcumu\target\debug\build\vidshrink-core/f86fff8791547b3b\out\plan-f86fff8791547b3b.exe)

running 2 tests
test csharp_planiyla_birebir ... ok
test genis_kumede_csharp_ile_birebir ... ok

test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 7.93s

     Running tests\proje.rs (.calisma\codex-kalite-olcumu\target\debug\build\vidshrink-core/ab57e820c66647ea\out\proje-ab57e820c66647ea.exe)

running 4 tests
test bos_kurgu_ve_eksik_damga_hata_verir ... ok
test hiz_yazilari_ve_gecersiz_metin ... ok
test proje_dosyasi_csharp_ile_ayni ... ok
test bozuk_proje_dosyasi_csharp_gibi_okunur ... ok

test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.59s

     Running tests\sayi.rs (.calisma\codex-kalite-olcumu\target\debug\build\vidshrink-core/801d2a6986a359b8\out\sayi-801d2a6986a359b8.exe)

running 1 test
test csharp_ile_birebir ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s

     Running tests\yardimci.rs (.calisma\codex-kalite-olcumu\target\debug\build\vidshrink-core/1f1145619919f7fd\out\yardimci-1f1145619919f7fd.exe)

running 8 tests
test slayt_ve_yazi_tipi_csharp_ile_ayni ... ok
test bolme_ve_denetim_csharp_ile_ayni ... ok
test sessizlik_csharp_ile_ayni ... ok
test serit_csharp_ile_ayni ... ok
test ses_tepeleri_csharp_ile_ayni ... ok
test ara_klip_csharp_ile_ayni ... ok
test yeniden_paketleme_csharp_ile_ayni ... ok
test on_klip_csharp_ile_ayni ... ok

test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.07s

     Running tests\yoklama.rs (.calisma\codex-kalite-olcumu\target\debug\build\vidshrink-core/65d233dabf9aac96\out\yoklama-65d233dabf9aac96.exe)

running 4 tests
test siyah_kenar_csharp_ile_ayni ... ok
test kalibrasyon_csharp_ile_ayni ... ok
test ornekleme_csharp_ile_ayni ... ok
test sahne_haritasi_csharp_ile_ayni ... ok

test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s

     Running unittests src\lib.rs (.calisma\codex-kalite-olcumu\target\debug\build\vidshrink-ffmpeg/bf18014772093b44\out\vidshrink_ffmpeg-bf18014772093b44.exe)

running 6 tests
test disk::tests::gereken_alan_hedefin_uc_kati_ve_iki_yuz ... ok
test measure::tests::paralel_sonuclar_sirasini_korur ... ok
test measure::tests::paralel_iptali_iletir ... ok
test disk::tests::olmayan_dosyanin_surucusu_okunur ... ok
test control::tests::duraktaki_sure_sayilmaz ... ok
test control::tests::durakta_bekleyen_surdurunce_ya_da_iptalde_gecer ... ok

test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.15s

     Running tests\artiklar.rs (.calisma\codex-kalite-olcumu\target\debug\build\vidshrink-ffmpeg/5b2b9a8e335fd52f\out\artiklar-5b2b9a8e335fd52f.exe)

running 3 tests
test olu_sahibin_kirasi_toplanir_tabani_tutmaz ... ok
test yalniz_eski_vidshrink_dosyalari_silinir ... ok
test canli_sahibin_yazabilecegi_durur_oncesi_gider ... ok

test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\attempts.rs (.calisma\codex-kalite-olcumu\target\debug\build\vidshrink-ffmpeg/46240319569dcecb\out\attempts-46240319569dcecb.exe)

running 1 test
test deneme_dongusu_csharp_ile_birebir ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.94s

     Running tests\calistirici.rs (.calisma\codex-kalite-olcumu\target\debug\build\vidshrink-ffmpeg/23fb84a3ffa91152\out\calistirici-23fb84a3ffa91152.exe)

running 6 tests
test kalan_sure_yuzde_birden_sonra_verilir ... ok
test idet_son_dolu_satiri_okur ... ok
test bozuk_cikti_nedenini_soyler ... ok
test kaynak_uzantisi_korunur ... ok
test paketler_ses_ve_goruntuyle_sinirli ... ok
test kirpma_komutu_yalniz_gereken_uclari_yazar ... ok

test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\canli.rs (.calisma\codex-kalite-olcumu\target\debug\build\vidshrink-ffmpeg/411fc738f9364c8e\out\canli-411fc738f9364c8e.exe)

running 3 tests
test acilmayan_girdi_kodu_ve_hata_metnini_verir ... ok
test durmayan_surec_sure_dolunca_birakilir_ve_zorla_kapanir ... ok
test ffmpeg_q_ile_kapanir_ve_dosya_okunur_kalir ... ok

test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.27s

     Running tests\duraklatma.rs (.calisma\codex-kalite-olcumu\target\debug\build\vidshrink-ffmpeg/02d2e389162d3f6b\out\duraklatma-02d2e389162d3f6b.exe)

running 3 tests
test durakta_yeni_surec_baslamaz ... ok
test durakta_iptal_sureci_bitirir ... ok
test durakta_dosya_buyumez_surdurunce_is_biter ... ok

test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 3.75s

     Running tests\ffprobe.rs (.calisma\codex-kalite-olcumu\target\debug\build\vidshrink-ffmpeg/3a2c65981d58b07c\out\ffprobe-3a2c65981d58b07c.exe)

running 1 test
test yoklama_csharp_ile_ayni ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.04s

     Running tests\izleme.rs (.calisma\codex-kalite-olcumu\target\debug\build\vidshrink-ffmpeg/60acba98e83e2810\out\izleme-60acba98e83e2810.exe)

running 10 tests
test uzun_yol_kisaltilir ... ok
test ayni_klasor_farkli_yazilsa_da_taninir ... ok
test durum_anahtari_csharp_ile_ayni ... ok
test yazilmakta_olan_dosya_kilitli_sayilir ... ok
test kuyruk_yalniz_yeni_dusen_videoyu_bir_kez_alir ... ok
test klasor_islenir_yeniden_baslayinca_tekrarlanmaz ... ok
test durum_yazilabilen_ilk_yere_acilir_ve_iz_birakmaz ... ok
test islenirken_degisen_dosyanin_ciktisi_silinir ... ok
test kuyruk_dongusu_bulur_ve_kaybi_bir_kez_duyurur ... ok
test iptal_beklemeyi_hemen_keser ... ok

test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.10s

     Running tests\kalite.rs (.calisma\codex-kalite-olcumu\target\debug\build\vidshrink-ffmpeg/c70410f84a5bfc70\out\kalite-c70410f84a5bfc70.exe)

running 4 tests
test tiny_live_quality_and_cleanup ... ignored, requires FFmpeg and ffprobe with zscale and ssim
test fake_timestamp_and_metric_outputs ... ok
test fake_probe_budget_cancel_and_offload ... ok
test csharp_metric_and_probe_helpers ... ok

test result: ok. 3 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\kaynaklar.rs (.calisma\codex-kalite-olcumu\target\debug\build\vidshrink-ffmpeg/b0dadf13f53cbb31\out\kaynaklar-b0dadf13f53cbb31.exe)

running 1 test
test resim_klasoru_ve_ses_yuksekligi_gercek_dosyada ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.14s

     Running tests\kurgu_dosyalari.rs (.calisma\codex-kalite-olcumu\target\debug\build\vidshrink-ffmpeg/e59f90fd9b53840c\out\kurgu_dosyalari-e59f90fd9b53840c.exe)

running 6 tests
test adlar_sabit_ve_girdiye_bagli ... ok
test kucuk_resim_kuyrugu_sirali_iptal_edilir_ve_sinirli ... ok
test eski_ara_klip_silinir_kullanilan_ve_yeni_kalir ... ok
test vekil_kaynagin_damgasiyla_bulunur ... ok
test olu_surecin_gecis_klasoru_silinir ... ok
test proje_ara_klibini_korur_okunmayan_proje_silmeyi_durdurur ... ok

test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\kuyruk.rs (.calisma\codex-kalite-olcumu\target\debug\build\vidshrink-ffmpeg/c4317fc327d2e664\out\kuyruk-c4317fc327d2e664.exe)

running 8 tests
test siradaki_isler_tasinir_degisir_cikarilir ... ok
test kullanici_onayarlari_dosyada_kalir ... ok
test pompa_birakilinca_kosan_is_durur ... ok
test defter_yazar_siler_ve_sahipsizi_bir_kez_alir ... ok
test surec_canliligi ... ok
test iptal_yalniz_o_isi_durdurur_hepsini_iptal_sirayi_bosaltir ... ok
test donanim_yuvasi_ikiyle_sinirli_ve_iptal_edilebilir ... ok
test siniri_asmadan_hepsini_kosar_ve_bir_kez_bosalir ... ok

test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.19s

     Running tests\listeler.rs (.calisma\codex-kalite-olcumu\target\debug\build\vidshrink-ffmpeg/509f629fdf87bd2c\out\listeler-509f629fdf87bd2c.exe)

running 4 tests
test yazilamayan_liste_gecici_dosya_birakmaz ... ok
test yazilan_liste_geri_okunur ... ok
test birakilan_klasor_bir_duzey_taranir ... ok
test adli_listeler ... ok

test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s

     Running tests\projeler.rs (.calisma\codex-kalite-olcumu\target\debug\build\vidshrink-ffmpeg/1c25dddc3852cf18\out\projeler-1c25dddc3852cf18.exe)

running 7 tests
test bos_klasor_ve_sifir_tavan_reddedilir ... ok
test dosya_adlari_csharp_ile_ayni ... ok
test tavani_asan_en_eski_projeler_silinir ... ok
test baska_kaynagin_dosyasi_acilmaz ... ok
test renk_dosyasi_bulunamazsa_proje_yanina_bakilir ... ok
test kaydedilen_proje_geri_acilir ... ok
test yazilamayan_yerde_gecici_dosya_kalmaz ... ok

test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.04s

     Running tests\teslim.rs (.calisma\codex-kalite-olcumu\target\debug\build\vidshrink-ffmpeg/2fb043ce7b7e2c0d\out\teslim-2fb043ce7b7e2c0d.exe)

running 7 tests
test bellek_siniri_makineden_okunur ... ok
test parca_ilerlemesi_butune_oranlanir ... ok
test iptal_kalan_isleri_de_iptal_eder ... ok
test toplu_teslim_sirayla_yurur_ve_hatayi_gecer ... ok
test damga_dosyayla_degisir ... ok
test lut_karisimi_bir_kez_yazilir ... ok
test yazi_tipi_yalniz_kurulu_olandan_kopyalanir ... ok

test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s

     Running tests\yabanci_ses.rs (.calisma\codex-kalite-olcumu\target\debug\build\vidshrink-ffmpeg/9391e9299e2c80ec\out\yabanci_ses-9391e9299e2c80ec.exe)

running 2 tests
test paketler_akisa_gore_sayilir_bozuk_satir_atlanir ... ok
test isaretli_altyazi_varken_dosya_taranmaz ... ok

test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

   Doc-tests vidshrink_cli

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

   Doc-tests vidshrink_core

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

   Doc-tests vidshrink_ffmpeg

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```
