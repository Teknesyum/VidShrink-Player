Durum: BİTTİ

# Renk, ölçerek arama ve paylaşım

`codex/renk-paylasim` dalında `465cc72f7` tabanı üzerinde çalışıldı. C# üreteci 48 satır üretti. Çekirdek 45 satırı ve FFmpeg sandığı 3 örnekleme komutunu C# ile birebir eşledi. Sayısal karşılaştırma, aynı değerin JSON'da tam sayı veya ondalık olarak yazılmasına izin verir. Commit ve itme yapılmadı.

## Kaynak, karşılık ve sınama

| Madde | C# | Rust | Sınayan test | Denenmeyen |
| --- | --- | --- | --- | --- |
| Doygunluk | `src/VidShrink.Core/Saturation.cs:17`, `:28`, `:65`; `src/VidShrink.Core/PlanCalculator.cs:1138`; `src/VidShrink.Ffmpeg/EncodeRunner.cs:519`, `:526`, `:579` | Var olan `rust/crates/vidshrink-core/src/engine/retry.rs:69`, `:82`, `:108`, `:158`; `rust/crates/vidshrink-core/src/engine/calculator.rs:1189`, `:1198`; `rust/crates/vidshrink-ffmpeg/src/attempts.rs:316`, `:334`, `:388` | `vidshrink-core/tests/renk.rs:41`, `:162` taban, ölü verim, alt bant, düzen adımı, ses kopyası ve yan akış bütçesi. Var olan `vidshrink-ffmpeg/tests/attempts.rs:166` C# deneme döngüsü karşılaştırması. | Donanım kodlayıcısında gerçek taban olayı. |
| Ölçerek arama örnekleyicisi | `src/VidShrink.Ffmpeg/QualitySearchSampler.cs:31`, `:59`, `:75`, `:92`; `src/VidShrink.App/MainWindow.OlcerekArama.cs:39` | `rust/crates/vidshrink-ffmpeg/src/quality_search.rs:24`, `:71`, `:114`, `:150`. Var olan `rust/crates/vidshrink-core/src/engine/quality_search.rs:183` karar döngüsünü, `rust/crates/vidshrink-ffmpeg/src/quality.rs:945` pencere VMAF NEG ölçümünü yapar. | `vidshrink-ffmpeg/tests/renk.rs:14`, `:89`, `:225` komutlar, iptal, ölçüm yokluğu, gerçek VMAF penceresi ve ölçerek arama. `vidshrink-ffmpeg/src/quality_search.rs:207` ağırlıklar. Var olan `vidshrink-core/tests/kalite.rs:49` aramanın C# karşılaştırmaları. | Donanım kodlayıcısı, HDR kaynak ve 120 saniyelik zaman aşımını gerçek süreçle doldurma. |
| Renk yoklaması ve eşleme | `src/VidShrink.Ffmpeg/ColorProbe.cs:7`; `src/VidShrink.App/Editing/EditorView.Eslesme.cs:35`, `:49`, `:83`; `src/VidShrink.Core/Editing/ClipMatch.cs:53` | `rust/crates/vidshrink-ffmpeg/src/color_probe.rs:5`, `:20`, `:33`. Var olan `rust/crates/vidshrink-core/src/edit/color_match.rs:22`, `:66`, `:107`, `:145` ve `rust/crates/vidshrink-core/src/edit/filters.rs:207`. | `vidshrink-core/tests/renk.rs:41` komut, kanal istatistiği, seviye ve eşleme. `vidshrink-ffmpeg/tests/renk.rs:62`, `:129` kaynak zamanı, geçersiz kaynak, iptal ve gerçek FFmpeg ile renk farkının azalması. | Arayüzde toplu uygulama, haricî LUT dosyası ve canlı önizleme. |
| Paylaşım hedefleri | `src/VidShrink.Core/Share/ShareTargets.cs:55`, `:101`, `:127`, `:150`, `:173` | `rust/crates/vidshrink-core/src/share_targets.rs:26`, `:61`, `:88`, `:104`, `:116`, `:153` | `vidshrink-core/tests/renk.rs:41`, `:142` varsayılan hedef, bayt sınırları, sınırsız hedef, dışlama, ömür, izinler, uç nokta metni ve bozuk tablo yedeği. | Kullanıcının diskindeki tabloyu bulma ve gerçek servis işlemleri. |

## Sapmalar ve açık noktalar

- Doygunluk ve saf renk eşleme bu tabanda mevcuttu. Bu hesapları çağıran yeni adaptörler ve karşılaştırma kapsamı eklendi. Arayüzün çağrı tablosu `docs/olcumler/rust-renk-paylasim.md` içinde.
- Paylaşım tablosu metni çağırandan alır. Adresler metin olarak döner. Paylaşım ve yükleme ağı kullanılmadı. Var olan saf çözümleyici yorum ve sondaki virgül desteği için kullanıldı.
- Yeni C# cevap anahtarı kodlayıcıya bağlı seçeneklerin değişkenliğini önlemek için örnekleme komutlarını libx264 ile üretir. Gerçek çalıştırma testi Windows'ta FFmpeg, VMAF ve zscale kullandı. macOS ve Linux, tam C# süiti, stres testi ve CI koşulmadı.
- Core kancaları çalışma alanı sahibinin Ayarlar > Hooks güven onayını bekliyor. Kabul ve biçim denetimleri doğrudan komut satırından çalıştırıldı.

## Doğrulama

- `cargo fmt --all --check` ve `cargo clippy --locked --workspace --all-targets -- -D warnings` geçti.
- Belirtilen kabul komutunda 248 test geçti, 4 test atlandı.
- `cargo test --locked --workspace` koşusunda 501 test geçti, 26 test atlandı.
- FFmpeg renk testleri `--include-ignored` ile ayrıca koşuldu ve 5 test geçti. Bunların ikisi gerçek renk yoklaması ve gerçek ölçerek arama testi.
- Derleme çıktısı `rust/target` altında kaldı. `Cargo.lock` değişmedi.

## Kabul komutunun ham çıktısı

`cargo test --locked --manifest-path rust/Cargo.toml -p vidshrink-core -p vidshrink-ffmpeg`

Çalışma ağacının mutlak yolu `<WORKTREE>` olarak gösterildi.

<details>
<summary>Cargo çıktısı</summary>

```text
   Compiling vidshrink-ffmpeg v0.1.0 (<WORKTREE>\rust\crates\vidshrink-ffmpeg)
   Compiling vidshrink-core v0.1.0 (<WORKTREE>\rust\crates\vidshrink-core)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 3.64s
     Running unittests src\lib.rs (rust\target\debug\build\vidshrink-core/acd87ba481a592f0\out\vidshrink_core-acd87ba481a592f0.exe)

running 6 tests
test countdown::tests::duraklatinca_kalan_sure_saklanir ... ok
test edit::export::smart::tests::govde_hem_sure_hem_paket_ilerleyince_vardir ... ok
test edit::export::steps::tests::klasor_ve_ad_tek_ayracla_birlesir ... ok
test playback_focus::tests::claiming_new_surface_pauses_previous ... ok
test playback_focus::tests::pause_all_stops_every_surface ... ok
test playback_focus::tests::stale_generation_cannot_resume_after_release ... ok

test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\adlar.rs (rust\target\debug\build\vidshrink-core/8c8944e8637e8685\out\adlar-8c8944e8637e8685.exe)

running 5 tests
test kurgu_onayari_kaydi_csharp_ile_ayni ... ok
test ad_desenleri_csharp_ile_ayni ... ok
test kurgu_onayarlari_csharp_ile_ayni ... ok
test kayit_adlari_csharp_ile_ayni ... ok
test duzenleyici_cikti_adlari_csharp_ile_ayni ... ok

test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.07s

     Running tests\adres.rs (rust\target\debug\build\vidshrink-core/3ac728738560ccfe\out\adres-3ac728738560ccfe.exe)

running 4 tests
test ad_yolun_son_parcasi_yoksa_sunucu ... ok
test alti_sema_taninir_gerisi_adres_sayilmaz ... ok
test metinden_ve_bagimsiz_degiskenlerden_ilk_adres_alinir ... ok
test sorgu_parca_ve_kullanici_bilgisi_kayittan_duser ... ok

test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\aktarma.rs (rust\target\debug\build\vidshrink-core/26a22b9453ae1b6a\out\aktarma-26a22b9453ae1b6a.exe)

running 9 tests
test baslangictan_once_biten_bolum_duser ... ok
test bolumler_gecis_payi_kadar_kayar ... ok
test vp9_profili_bit_derinligiyle_eslesir ... ok
test gecmeli_goruntude_yalniz_mpeg2_akilli_kesilir ... ok
test mpeg2_bit_hizi_tam_esikte_kullanilir ... ok
test tam_pay_kadar_yakin_paket_temiz_kesim_degil ... ok
test sinirda_biten_yazi_komsu_parcayi_bozmaz ... ok
test aktarma_yardimcilari_csharp_ile_ayni ... ok
test aktarma_planlari_csharp_ile_ayni ... ok

test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.32s

     Running tests\aktarma_sinir.rs (rust\target\debug\build\vidshrink-core/529cba34411a742a\out\aktarma_sinir-529cba34411a742a.exe)

running 4 tests
test anahtar_kare_kaymasi_esikte_sayilir_ve_en_uzunu_verilir ... ok
test birlestirilemeyen_kaynak_turleri_tek_tek_reddedilir ... ok
test tam_kipe_dusus_yalniz_istenmeden_olunca_bildirilir ... ok
test uzanti_ve_dosya_adi_sinirlari ... ok

test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\altyazi.rs (rust\target\debug\build\vidshrink-core/9f8ac622b5c31d6d\out\altyazi-9f8ac622b5c31d6d.exe)

running 7 tests
test bayrakli_iz_sirasi ... ok
test cikarma_komutu_csharp_ile_ayni ... ok
test belirsizde_secilmez ... ok
test dil_ve_tur_karismaz ... ok
test sayimsiz_ve_altyazisiz ... ok
test seyrek_iz_esigi ... ok
test hash_iki_uctan_toplanir ... ok

test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\altyazikodlama.rs (rust\target\debug\build\vidshrink-core/e0734d51fb7e89b1\out\altyazikodlama-e0734d51fb7e89b1.exe)

running 3 tests
test dilin_sayfasi_csharp_ile_ayni ... ok
test tek_baytli_sayfalar_csharp_ile_ayni ... ok
test kodlama_okumasi_csharp_ile_ayni ... ok

test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\bicim.rs (rust\target\debug\build\vidshrink-core/c26b00ffafdb3ae1\out\bicim-c26b00ffafdb3ae1.exe)

running 6 tests
test dosya_adindan_bicim_csharp_ile_ayni ... ok
test zaman_kodu_csharp_ile_ayni ... ok
test srt_yazimi_csharp_ile_ayni ... ok
test kesim_listesi_okumasi_csharp_ile_ayni ... ok
test altyazi_okumasi_csharp_ile_ayni ... ok
test kesim_listesi_yazimi_csharp_ile_ayni ... ok

test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s

     Running tests\cizelge.rs (rust\target\debug\build\vidshrink-core/5562f678039718e2\out\cizelge-5562f678039718e2.exe)

running 3 tests
test saniye_csharp_ile_ayni ... ok
test parca_csharp_ile_ayni ... ok
test duzenleme_akisi_csharp_ile_ayni ... ok

test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.10s

     Running tests\destek.rs (rust\target\debug\build\vidshrink-core/ae75e88aa8b867eb\out\destek-ae75e88aa8b867eb.exe)

running 3 tests
test mevcut_sure_dogrulamasi_kisa_ve_okunamayan_ciktiyi_ayirir ... ok
test gunlukte_tam_yol_ve_kullanici_adi_yok ... ok
test csharp_destek_ve_istek ... ok

test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\dil.rs (rust\target\debug\build\vidshrink-core/ac847df2ff5bd7b0\out\dil-ac847df2ff5bd7b0.exe)

running 6 tests
test dil_secimi ... ok
test yer_tutucu_doldurma ... ok
test iki_yuz_yillik_iran_yilbasi_ayni ... ok
test tarih_bicimi_ayni ... ok
test sayi_yuzde_ve_boyut_bicimi_ayni ... ok
test baslik_ve_satir_baglama_ayni ... ok

test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.14s

     Running tests\donustur.rs (rust\target\debug\build\vidshrink-core/246fed40af228900\out\donustur-246fed40af228900.exe)

running 1 test
test donusturme_csharp_ile_ayni ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.22s

     Running tests\efekt.rs (rust\target\debug\build\vidshrink-core/815d1068faa1bda2\out\efekt-815d1068faa1bda2.exe)

running 9 tests
test gecis_ve_yumusatma_adlari_csharp_ile_ayni ... ok
test kare_ve_tuval_csharp_ile_ayni ... ok
test renk_hesaplari_csharp_ile_ayni ... ok
test renk_eslestirme_csharp_ile_ayni ... ok
test etki_duzeltme_csharp_ile_ayni ... ok
test anahtar_izleri_csharp_ile_ayni ... ok
test lut_dosyasi_csharp_ile_ayni ... ok
test parca_islemleri_csharp_ile_ayni ... ok
test etki_islemleri_ve_filtreleri_csharp_ile_ayni ... ok

test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.08s

     Running tests\guncelleme.rs (rust\target\debug\build\vidshrink-core/f6b420348d58d84d\out\guncelleme-f6b420348d58d84d.exe)

running 11 tests
test an_okunup_yazilinca_degismez ... ok
test klasor_disina_cikan_yol_reddedilir ... ok
test yanlis_turdeki_alan_oburlerini_dusurmez ... ok
test mimari_karari_ayni ... ok
test paket_adlari_ayni ... ok
test rozet_metni_ayni ... ok
test varsayilan_acik_gocu_ayni ... ok
test surum_karsilastirmasi_ayni ... ok
test manifest_okumasi_ayni ... ok
test guncelleme_sagligi_ayni ... ok
test ayar_dosyasi_ayni_okunur_ve_yazilir ... ok

test result: ok. 11 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s

     Running tests\hdr10arti.rs (rust\target\debug\build\vidshrink-core/dbff50f6167100ae\out\hdr10arti-dbff50f6167100ae.exe)

running 1 test
test hdr10_arti_json_csharp_ile_ayni ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\izleme.rs (rust\target\debug\build\vidshrink-core/235b2cfae5db57fd\out\izleme-235b2cfae5db57fd.exe)

running 3 tests
test adaylar_ayni ... ok
test durum_dosyasi_ayni_yerden_okunur_bozugu_ayni_adla_saklanir ... ok
test izleme_ayni_olaylari_ayni_sirayla_yasar ... ok

test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.11s

     Running tests\kalite.rs (rust\target\debug\build\vidshrink-core/3f7cd11260baa837\out\kalite-3f7cd11260baa837.exe)

running 2 tests
test canceled_search_does_not_sample ... ok
test csharp_quality_decisions ... ok

test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\kaynak_parcalari.rs (rust\target\debug\build\vidshrink-core/b277953dc2053fe1\out\kaynak_parcalari-b277953dc2053fe1.exe)

running 7 tests
test ayrilan_cikti_adi_ikinci_ise_verilmez ... ok
test resim_dizisi_bilgisi_csharp_ile_ayni ... ok
test resim_dizisi_csharp_ile_ayni ... ok
test baslik_secimi_csharp_ile_ayni ... ok
test ses_yuksekligi_csharp_ile_ayni ... ok
test elle_kirpma_csharp_ile_ayni ... ok
test dosya_bilgisi_raporu_csharp_ile_ayni ... ok

test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.05s

     Running tests\kirpma.rs (rust\target\debug\build\vidshrink-core/c919167f409fe8d9\out\kirpma-c919167f409fe8d9.exe)

running 2 tests
test cikti_denetimi_sinirlari ... ok
test kirpma_plani_csharp_ile_ayni ... ok

test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s

     Running tests\kurgu.rs (rust\target\debug\build\vidshrink-core/850bec8db52f1541\out\kurgu-850bec8db52f1541.exe)

running 7 tests
test sifir_uzunluk_ve_eksi_baslangic_reddedilir ... ok
test kenara_itilen_ince_goruntu_tuvalde_kalir ... ok
test ses_muzik_ve_kat_csharp_ile_ayni ... ok
test isaret_ve_iz_csharp_ile_ayni ... ok
test sahne_bolme_csharp_ile_ayni ... ok
test yazi_katmani_csharp_ile_ayni ... ok
test islem_dizileri_csharp_ile_ayni ... ok

test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.48s

     Running tests\kurulum.rs (rust\target\debug\build\vidshrink-core/515154bcc52ddad3\out\kurulum-515154bcc52ddad3.exe)

running 19 tests
test cevrimdisi_isaret_okunur ... ok
test ilerleme_cubugu_geri_gitmez_ve_tavani_asmaz ... ok
test kaldirma_kaydi_yazilir_ve_silinir ... ok
test eski_uygulama_kaydi_yalniz_kurulum_yoksa_silinir ... ok
test path_kaydi_turunu_korur ... ok
test secenekler_cozulur ... ok
test silme_siniri_programs_klasorunun_kendisini_vermez ... ok
test menu_yeniden_yazilinca_eski_girdiler_kalmaz ... ok
test pimler_ayni ... ok
test paket_bildirimi_ayni ... ok
test yol_degeri_ayni ... ok
test kaldirma_ve_toplu_atama_komutu_ayni ... ok
test kimlik_ve_uzantilar_ayni ... ok
test diller_ve_etiketler_ayni ... ok
test kayit_kokleri_ayni ... ok
test panel_ayni ... ok
test baskasinin_kaydina_dokunulmaz ... ok
test yol_kurallari_ayni ... ok
test kayit_defterine_yazilan_ve_silinen_ayni ... ok

test result: ok. 19 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.09s

     Running tests\liste.rs (rust\target\debug\build\vidshrink-core/3f9aadb1c358d459\out\liste-3f9aadb1c358d459.exe)

running 7 tests
test listenin_kodlamasi ... ok
test unix_yollari ... ok
test liste_adi_csharp_ile_ayni ... ok
test istasyon_basligi_csharp_ile_ayni ... ok
test liste_yazmasi_csharp_ile_ayni ... ok
test liste_okumasi_csharp_ile_ayni ... ok
test hls_katmanlari_csharp_ile_ayni ... ok

test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\onayar.rs (rust\target\debug\build\vidshrink-core/158ae3dae3bdb884\out\onayar-158ae3dae3bdb884.exe)

running 12 tests
test tam_o_saatte_baslatma_ertesi_gune_kalir ... ok
test defter_is_ayarlarini_tasir ... ok
test iceri_alma_ve_kaydetme ... ok
test yuva_hesabi_csharp_ile_ayni ... ok
test defter_csharp_ile_ayni ... ok
test sayi_yazimi_csharp_ile_ayni ... ok
test gomulu_onayarlar_csharp_ile_ayni ... ok
test zamanlama_csharp_ile_ayni ... ok
test onayardan_plan_csharp_ile_ayni ... ok
test donustur_onayari_csharp_ile_ayni ... ok
test kucult_onayari_csharp_ile_ayni ... ok
test elfreni_cevirisi_csharp_ile_ayni ... ok

test result: ok. 12 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.07s

     Running tests\onizleme.rs (rust\target\debug\build\vidshrink-core/233751269e592961\out\onizleme-233751269e592961.exe)

running 3 tests
test zaman_ve_renk_yazimi_csharp_ile_ayni ... ok
test altyazi_belgesi_csharp_ile_ayni ... ok
test onizleme_csharp_ile_ayni ... ok

test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.04s

     Running tests\otio.rs (rust\target\debug\build\vidshrink-core/d55e1097811fdd19\out\otio-d55e1097811fdd19.exe)

running 3 tests
test otio_yazimi_csharp_ile_ayni ... ok
test okunan_otio_projeye_doner ... ok
test otio_okumasi_csharp_ile_ayni ... ok

test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.07s

     Running tests\parca.rs (rust\target\debug\build\vidshrink-core/cbc688826eb8b51c\out\parca-cbc688826eb8b51c.exe)

running 2 tests
test yapay_zeka_plani_csharp_ile_ayni ... ok
test onizleme_parcasi_csharp_ile_ayni ... ok

test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.12s

     Running tests\plan.rs (rust\target\debug\build\vidshrink-core/cede0cfab717c988\out\plan-cede0cfab717c988.exe)

running 2 tests
test csharp_planiyla_birebir ... ok
test genis_kumede_csharp_ile_birebir ... ok

test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 8.62s

     Running tests\proje.rs (rust\target\debug\build\vidshrink-core/b27a9b4ea416270e\out\proje-b27a9b4ea416270e.exe)

running 4 tests
test bos_kurgu_ve_eksik_damga_hata_verir ... ok
test hiz_yazilari_ve_gecersiz_metin ... ok
test proje_dosyasi_csharp_ile_ayni ... ok
test bozuk_proje_dosyasi_csharp_gibi_okunur ... ok

test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.70s

     Running tests\renk.rs (rust\target\debug\build\vidshrink-core/7005305a6fad2727\out\renk-7005305a6fad2727.exe)

running 3 tests
test bozuk_paylasim_tablosu_adressiz_yedege_doner ... ok
test ses_tabani_kopyalanan_izleri_ve_yan_akis_butcesini_korur ... ok
test renk_doygunluk_ve_paylasim_csharp_ile_ayni ... ok

test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\sayi.rs (rust\target\debug\build\vidshrink-core/0fa7827acc0f29d8\out\sayi-0fa7827acc0f29d8.exe)

running 1 test
test csharp_ile_birebir ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s

     Running tests\yardimci.rs (rust\target\debug\build\vidshrink-core/249e3c49aebab872\out\yardimci-249e3c49aebab872.exe)

running 8 tests
test bolme_ve_denetim_csharp_ile_ayni ... ok
test slayt_ve_yazi_tipi_csharp_ile_ayni ... ok
test ses_tepeleri_csharp_ile_ayni ... ok
test serit_csharp_ile_ayni ... ok
test sessizlik_csharp_ile_ayni ... ok
test ara_klip_csharp_ile_ayni ... ok
test yeniden_paketleme_csharp_ile_ayni ... ok
test on_klip_csharp_ile_ayni ... ok

test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.09s

     Running tests\yoklama.rs (rust\target\debug\build\vidshrink-core/0df478571035d697\out\yoklama-0df478571035d697.exe)

running 4 tests
test siyah_kenar_csharp_ile_ayni ... ok
test kalibrasyon_csharp_ile_ayni ... ok
test ornekleme_csharp_ile_ayni ... ok
test sahne_haritasi_csharp_ile_ayni ... ok

test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.04s

     Running unittests src\lib.rs (rust\target\debug\build\vidshrink-ffmpeg/f3aa86e16ac453e6\out\vidshrink_ffmpeg-f3aa86e16ac453e6.exe)

running 7 tests
test disk::tests::gereken_alan_hedefin_uc_kati_ve_iki_yuz ... ok
test quality_search::tests::weights_and_missing_windows ... ok
test measure::tests::paralel_iptali_iletir ... ok
test measure::tests::paralel_sonuclar_sirasini_korur ... ok
test disk::tests::olmayan_dosyanin_surucusu_okunur ... ok
test control::tests::duraktaki_sure_sayilmaz ... ok
test control::tests::durakta_bekleyen_surdurunce_ya_da_iptalde_gecer ... ok

test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.15s

     Running tests\artiklar.rs (rust\target\debug\build\vidshrink-ffmpeg/2fa61cb81e710b3c\out\artiklar-2fa61cb81e710b3c.exe)

running 3 tests
test olu_sahibin_kirasi_toplanir_tabani_tutmaz ... ok
test canli_sahibin_yazabilecegi_durur_oncesi_gider ... ok
test yalniz_eski_vidshrink_dosyalari_silinir ... ok

test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\attempts.rs (rust\target\debug\build\vidshrink-ffmpeg/dc0ac5f50a6c674d\out\attempts-dc0ac5f50a6c674d.exe)

running 1 test
test deneme_dongusu_csharp_ile_birebir ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.35s

     Running tests\calistirici.rs (rust\target\debug\build\vidshrink-ffmpeg/69250da3ce6a744e\out\calistirici-69250da3ce6a744e.exe)

running 6 tests
test idet_son_dolu_satiri_okur ... ok
test kalan_sure_yuzde_birden_sonra_verilir ... ok
test bozuk_cikti_nedenini_soyler ... ok
test kaynak_uzantisi_korunur ... ok
test kirpma_komutu_yalniz_gereken_uclari_yazar ... ok
test paketler_ses_ve_goruntuyle_sinirli ... ok

test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\canli.rs (rust\target\debug\build\vidshrink-ffmpeg/64020314ddb47be4\out\canli-64020314ddb47be4.exe)

running 3 tests
test acilmayan_girdi_kodu_ve_hata_metnini_verir ... ok
test durmayan_surec_sure_dolunca_birakilir_ve_zorla_kapanir ... ok
test ffmpeg_q_ile_kapanir_ve_dosya_okunur_kalir ... ok

test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.27s

     Running tests\destek.rs (rust\target\debug\build\vidshrink-ffmpeg/1af6af097c10264c\out\destek-1af6af097c10264c.exe)

running 3 tests
test gercek_teslim_tarihi_yalniz_secenek_acikken_korur ... ignored, ffmpeg ister
test kaynak_tarihi_csharp_ile_ayni ... ok
test gunluk_esikte_doner_ve_son_kayit_ustu_yazilir ... ok

test result: ok. 2 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.04s

     Running tests\duraklatma.rs (rust\target\debug\build\vidshrink-ffmpeg/6c9c0b279feebb29\out\duraklatma-6c9c0b279feebb29.exe)

running 3 tests
test durakta_yeni_surec_baslamaz ... ok
test durakta_iptal_sureci_bitirir ... ok
test durakta_dosya_buyumez_surdurunce_is_biter ... ok

test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 3.76s

     Running tests\ffprobe.rs (rust\target\debug\build\vidshrink-ffmpeg/73d22b2cee7c326f\out\ffprobe-73d22b2cee7c326f.exe)

running 1 test
test yoklama_csharp_ile_ayni ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s

     Running tests\izleme.rs (rust\target\debug\build\vidshrink-ffmpeg/659d28b02821050b\out\izleme-659d28b02821050b.exe)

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

     Running tests\kalite.rs (rust\target\debug\build\vidshrink-ffmpeg/546d24fa01103e30\out\kalite-546d24fa01103e30.exe)

running 4 tests
test tiny_live_quality_and_cleanup ... ignored, requires FFmpeg and ffprobe with zscale and ssim
test fake_timestamp_and_metric_outputs ... ok
test fake_probe_budget_cancel_and_offload ... ok
test csharp_metric_and_probe_helpers ... ok

test result: ok. 3 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\kaynaklar.rs (rust\target\debug\build\vidshrink-ffmpeg/60e81ecaa0adfea4\out\kaynaklar-60e81ecaa0adfea4.exe)

running 1 test
test resim_klasoru_ve_ses_yuksekligi_gercek_dosyada ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.14s

     Running tests\kurgu_dosyalari.rs (rust\target\debug\build\vidshrink-ffmpeg/1a22dc83380439b6\out\kurgu_dosyalari-1a22dc83380439b6.exe)

running 6 tests
test adlar_sabit_ve_girdiye_bagli ... ok
test kucuk_resim_kuyrugu_sirali_iptal_edilir_ve_sinirli ... ok
test eski_ara_klip_silinir_kullanilan_ve_yeni_kalir ... ok
test vekil_kaynagin_damgasiyla_bulunur ... ok
test olu_surecin_gecis_klasoru_silinir ... ok
test proje_ara_klibini_korur_okunmayan_proje_silmeyi_durdurur ... ok

test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s

     Running tests\kuyruk.rs (rust\target\debug\build\vidshrink-ffmpeg/f6462d8ab24ecbb1\out\kuyruk-f6462d8ab24ecbb1.exe)

running 8 tests
test siradaki_isler_tasinir_degisir_cikarilir ... ok
test pompa_birakilinca_kosan_is_durur ... ok
test kullanici_onayarlari_dosyada_kalir ... ok
test iptal_yalniz_o_isi_durdurur_hepsini_iptal_sirayi_bosaltir ... ok
test surec_canliligi ... ok
test defter_yazar_siler_ve_sahipsizi_bir_kez_alir ... ok
test donanim_yuvasi_ikiyle_sinirli_ve_iptal_edilebilir ... ok
test siniri_asmadan_hepsini_kosar_ve_bir_kez_bosalir ... ok

test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.19s

     Running tests\listeler.rs (rust\target\debug\build\vidshrink-ffmpeg/6ef99176fb214ca0\out\listeler-6ef99176fb214ca0.exe)

running 4 tests
test yazilamayan_liste_gecici_dosya_birakmaz ... ok
test birakilan_klasor_bir_duzey_taranir ... ok
test yazilan_liste_geri_okunur ... ok
test adli_listeler ... ok

test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s

     Running tests\onizleme.rs (rust\target\debug\build\vidshrink-ffmpeg/6c5f4655b0f3684d\out\onizleme-6c5f4655b0f3684d.exe)

running 3 tests
test yeniden_paketleme_kaynagi_korur_ve_iz_cikarir ... ok
test yeni_istek_yuruyen_parcayi_keser ... ok
test parca_cifti_uretilir_ve_eskisi_silinir ... ok

test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.77s

     Running tests\projeler.rs (rust\target\debug\build\vidshrink-ffmpeg/216e164fd1412105\out\projeler-216e164fd1412105.exe)

running 7 tests
test bos_klasor_ve_sifir_tavan_reddedilir ... ok
test dosya_adlari_csharp_ile_ayni ... ok
test baska_kaynagin_dosyasi_acilmaz ... ok
test tavani_asan_en_eski_projeler_silinir ... ok
test renk_dosyasi_bulunamazsa_proje_yanina_bakilir ... ok
test kaydedilen_proje_geri_acilir ... ok
test yazilamayan_yerde_gecici_dosya_kalmaz ... ok

test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.04s

     Running tests\renk.rs (rust\target\debug\build\vidshrink-ffmpeg/fbfe2e93a0ed0327\out\renk-fbfe2e93a0ed0327.exe)

running 5 tests
test gercek_pencere_olculur_ve_gecici_dosya_silinir ... ignored, ffmpeg, libvmaf ve zscale ister
test gercek_renk_yoklamasi_ve_esleme ... ignored, ffmpeg ister
test arama_iptali_ve_olculemeyen_pencere ... ok
test klip_yoklamasi_kaynak_zamanini_kullanir_ve_iptal_olur ... ok
test ornek_komutu_csharp_ile_ayni ... ok

test result: ok. 3 passed; 0 failed; 2 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\teslim.rs (rust\target\debug\build\vidshrink-ffmpeg/a36eefe4b7802207\out\teslim-a36eefe4b7802207.exe)

running 7 tests
test bellek_siniri_makineden_okunur ... ok
test iptal_kalan_isleri_de_iptal_eder ... ok
test parca_ilerlemesi_butune_oranlanir ... ok
test toplu_teslim_sirayla_yurur_ve_hatayi_gecer ... ok
test damga_dosyayla_degisir ... ok
test lut_karisimi_bir_kez_yazilir ... ok
test yazi_tipi_yalniz_kurulu_olandan_kopyalanir ... ok

test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s

     Running tests\yabanci_ses.rs (rust\target\debug\build\vidshrink-ffmpeg/1d1b64378250b447\out\yabanci_ses-1d1b64378250b447.exe)

running 2 tests
test paketler_akisa_gore_sayilir_bozuk_satir_atlanir ... ok
test isaretli_altyazi_varken_dosya_taranmaz ... ok

test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\yoklama_olcumu.rs (rust\target\debug\build\vidshrink-ffmpeg/f4e99d9002865ae6\out\yoklama_olcumu-f4e99d9002865ae6.exe)

running 1 test
test olculmemis_kodlayici_secilmeden_once_olculur ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.77s

   Doc-tests vidshrink_core

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

   Doc-tests vidshrink_ffmpeg

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

</details>
