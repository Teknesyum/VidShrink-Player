# Tam Rust Geçişi: Analiz ve Karar

Tarih: 2026-12-25. Sahibin kararı: C# şimdilik duruyor. Soru: çekirdek dahil her şey Rust olsun mu?

**Hüküm: evet.** Şartı, C#'ın silinmeyip taşıma bitene kadar cevap anahtarı olarak kalmasıdır. Bu belge `rust-gpui-v2-faz2-kararlari.md` Karar 1'in yerine geçer: CLI köprüsü yapılmaz.

## Neden görüş değişti

Köprü, C# gelişmeye devam ederken iki tarafı bağlamak içindi. C# donunca iki şey değişir:

- Taşınan kod artık hareket etmiyor. Yalnız `src` altında 2026-09-01'den beri 1.367 commit vardı; bu hızda taşıma hiç yetişemezdi.
- Köprü iki çalışma ortamı, iki paket ve sonradan atılacak iptal ve sözleşme işi demekti.

Çekirdek GPUI'ye bağlı değildir. Video kapısı geçilmezse bile taşınan çekirdek başka bir arayüzle kullanılır.

## Büyüklük (ölçüldü)

Satırlar boşluk ve yorum dahildir. Parantez içi, boş ve yalnız yorum olan satırlar çıkınca kalan.

| Parça | Satır | Not |
|---|---|---|
| Core | 42.557 (30.679) | 196 dosya, 45'i dosya, ağ ya da süreç kullanıyor |
| Ffmpeg | 10.038 (7.821) | Süreç yönetimi, yoklama, ses yakalama |
| Player | 2.846 (2.177) | Rust'ta kısmen başladı |
| Cli | 3.632 (3.029) | |
| Launcher, Setup, ShellExtension | 2.698 | Windows'a özgü |
| App | 77.908 (axaml dahil) | GPUI'de yeniden tasarlanır, satır satır taşınmaz |
| Rust, bugün | 2.676 | |

Core, Ffmpeg, Player ve Cli toplamı 59.073 satır. Asıl yük çekirdek değil, 78 bin satırlık arayüzdür ve o Rust'a geçişte zaten yazılacaktı.

## Kazanç

- Tek dil, tek derleme, tek paket. .NET çalışma ortamı kalkar.
- Açılış: C#'ta süreç doğumundan arayüz çerçevesinin hazır olmasına ortanca 300 ms (`docs/olcumler/aot-dalgasi.md`). Rust karşılığı ölçülmedi.
- Paket: C# v0.0.3 Linux ve macOS arşivleri 54-59 MB. Rust uygulamasının son boyutu bilinmiyor, 12 MB iddiası eksik bir uygulamaya ait.
- `InvariantCulture` kullanan 508 yer Rust'ta gereksizleşir, sayı biçimi zaten dilden bağımsızdır.

Kazanç **olmayan** şey: sıkıştırma hızı ve kalitesi. İkisini de ffmpeg belirler.

## Riskler

| Risk | Kanıt | Önlem |
|---|---|---|
| Sessiz karar kayması | `Math.Round` 135 yerde; çoğu varsayılan kipte ve C# varsayılanı .5'i çifte yuvarlar. Rust `round()` sıfırdan uzağa yuvarlar | Tek yuvarlama modülü, `round_ties_even`; doğrudan `.round()` CI'da yasak |
| Sayı biçimi | 170 yerde biçimli `ToString` | Biçim yardımcıları, birebir argüman karşılaştırması |
| Dosya uyumu | 86 yerde JSON kullanımı | Kullanıcının ayar, ön ayar, kuyruk ve `EditProject` dosyaları iki yönde okuma testinden geçer |
| Düzenli ifadeler | 22 yer; Rust `regex` ileri ve geri bakışı desteklemez. Core ve Ffmpeg tarandı, böyle desen çıkmadı | Düşük risk |
| Ölçülmüş ince ayarların kaybı | `docs/olcumler/` ve kod içi eşikler | Eşikler değer olarak aynen taşınır, taşıma sırasında iyileştirme yapılmaz |
| Mevcut kullanıcının güncellemesi | 0.0.3 güncelleyicisi `vidshrink-update-<rid>.zip` içinde `app/` ve `launcher/` bekler | İlk Rust sürümü bu düzene uyar; 0.0.3'ten geçiş gerçek kurulumda denenir |
| GPUI | 1.0 öncesi, Windows'ta dış doku yok | Karar 2 video kapısı aynen geçerli |

## Güvence: cevap anahtarı

C# tarafında 5.848 test işareti var; 1.728'i arayüze dokunmayan dosyalarda. Hepsini elle çevirmek yerine:

1. Küçük bir C# aracı (`tools/`), sabit bir girdi kümesini Core'dan geçirir ve plan ile ffmpeg argümanlarını JSON'a yazar.
2. Kümede çözünürlük, kare hızı, HDR, ses izi, altyazı, kodek, hedef boyut ve platform çeşitleri bulunur. Yuvarlama sınırları özellikle eklenir.
3. Rust testi aynı girdide birebir aynı çıktıyı ister. Tek fark kırmızıdır.
4. Arayüzsüz testlerden davranış ölçenler ayrıca Rust'a çevrilir.

ffmpeg çağıran parçalar ayrıca gerçek kodlamayla denenir: hedef boyut bandı, iptal, yarım dosya bırakmama.

## Sıra

| Aşama | İçerik | Bitti ölçütü |
|---|---|---|
| 0 | Cevap anahtarı aracı, Rust CI | Küme üretiliyor, CI yeşil |
| 1 | `MediaInfo`, ffprobe, kodek modeli, ffmpeg argümanları, akış eşleme, filtre zinciri | Argümanlar birebir |
| 2 | `PlanCalculator`, karmaşıklık, hedef boyut bandı | Planlar birebir |
| 3 | Kodlama koşucusu, yoklamalar, donanım yetenekleri, Rust CLI | Gerçek dosya hedef banda giriyor. **Küçült sekmesi çalışır** |
| 4 | Dönüştürme, kuyruk, ön ayarlar | Argümanlar ve dosyalar birebir |
| 5 | Düzenleme (`Editing`, 9.177 kod satırı) | Proje dosyaları iki yönde açılıyor |
| 6 | Kaydedici ve ses yakalama | Gerçek kayıt, ses eşzamanlı |
| 7 | Kurulum, güncelleme, sağ tık menüsü, dil dosyaları | 0.0.3'ten güncelleme gerçek kurulumda geçiyor |

Video kapısı (Antigravity) ile 0-3 (Claude) aynı anda yürür, ortak dosyaları yoktur.

**Dönüş noktası Aşama 2'nin sonu.** Planlar birebir tutmuyorsa ya da video kapısı geçilmemişse durulur ve yeniden karar verilir. O ana kadar C# 0.0.3 yayında kalır.

## C# tarafı

- Yeni özellik ve sürüm yok. 0.0.4 dalı (`t0/surum-0.0.4`) ve "later" dalları silinmez.
- Bu dallardaki işler Rust için istek listesidir: tek oynatma, açılışta tam ekran, sol üstteki bildirim, 95, 114, 139+103, 141, 147, 149.
- Cevap anahtarı `main`den (0.0.3) üretilir. 0.0.4 ve "later" davranışları ayrı istek olarak eklenir.
- C# kaynağı, Rust sürümü aynı işleri yapıp yayımlanana kadar depoda kalır.
