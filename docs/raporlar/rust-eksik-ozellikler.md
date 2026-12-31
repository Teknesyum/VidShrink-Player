# Rust Sürümünde Eksik Kalanlar

Tarih: 2026-12-31. Taban: `rust/v2` `4a2401876`. Karşılaştırılan: C# 0.0.3 (`src/`).

Yöntem: çekirdek modül adları ve özellik anahtar sözcükleri `vidshrink-app` ile `vidshrink-ui`
içinde arandı. Bu bir ad taramasıdır: başka adla ya da dolaylı kullanılan modül burada "bağlı
değil" görünebilir. Bir satırı işe çevirmeden önce kodda doğrulanır. Komut satırı bölümü ise
iki tarafın kaynağı okunarak çıkarıldı.

## 1. Çekirdekte Var, Uygulamada Adı Geçmiyor

| Alan | Modüller |
|---|---|
| Düzenleyici | `ass`, `auto_split`, `cut_list`, `cut_list/fcpxml`, `export/graph`, `export/merge`, `export/mixing`, `grade`, `keyframes`, `layer`, `look`, `lut`, `music`, `preview_clip`, `project/otio`, `proxy`, `ramp`, `scene_split`, `slideshow`, `still`, `text_fonts`, `thumbnail`, `transition` |
| Küçült ve Dönüştür | `custom_arguments`, `hdr10plus`, `presets/fields`, `presets/handbrake`, `conversion_support`, `image_sequence`, `loudness`, `manual_crop` |
| Kuyruk ve izleme | `watch` (çekirdek ve ffmpeg), `reservations`, `source_dates`, `edit_batch` |
| Oynatıcı | `playlists`, `hls_variants`, `playback_focus`, `titles`, `media_report` |
| Altyazı | `subtitles/extraction`, `subtitles/foreign_audio`, `subtitles/movie_hash`, `vidshrink-subtitles` crate'inin tamamı |
| Kurulum | `setup/association` |

## 2. Uygulamada Anahtar Sözcüğü Hiç Geçmeyen Özellikler

- **Altyazı:** indirme, görüntüye yakma, dosyadan çıkarma.
- **Oynatıcı:** kayıtlı oynatma listeleri, bağlantıdan indirme.
- **Kaydedici:** kurulum sihirbazı, kayıt geçmişi, gizlilik maskesi.
- **Düzenleyici:** slayt gösterisi, vekil dosya, sahne bulma, kesim listesi, müzik ve vuruş,
  parçalara bölerek dışa aktarma, durağan kare, yazı klibi, geçişler.
- **Küçült ve Dönüştür:** ön ayar kaydetme, iz seçimi, klasör izleme, çıktı adı şablonu,
  dosya tarihini koruma.
- **Genel:** tepsi simgesi, bitiş bildirimi ve sesi, hareketi azaltma, ffmpeg yolu, ayar yedeği,
  varsayılan uygulama, kısayol değiştirme, ayarlarda arama.

## 3. Komut Satırı

| C# komutu | Rust |
|---|---|
| `kucult`, `donustur`, `kurgu`, `izle`, `gunluk` | var |
| `plan` | yok |
| `profiller` (listeleme, dışa aktarma) | yok |
| `kaydet`, `tamamlama`, açık uygulamayı uzaktan yönetme | yok |
| `--surum`, `yardim` | yok |

`kucult` için eksik seçenek kümeleri: kalite hedefi ve CRF, ön ayar ve profil, kesme ve bölüm,
süzgeçler ve kırpma kipi, ses (kodek, normalleştirme, kazanç, örnekleme), dış ses ve altyazı,
altyazı yakma ve tarama, kare hızı, `--json`, `--vmaf`, öncelik ve iş parçacığı.

Bunların önünü kesen çekirdek eksiği süzgeç metnini çözen `VideoFilterChain.Parse` idi. Kalite
hedefi (`calculator::target_mb_for_quality`) çekirdekte hazır.

## 4. Paylaşım

| Kim | İş |
|---|---|
| Antigravity | 1. ve 2. bölüm: hazır çekirdeği arayüze bağlama |
| Claude | 3. bölüm: komut satırı ve süzgeç çözücü |
| Codex | 2. bölümde çekirdeği olmayan parçalar; tek tek doğrulandıktan sonra |

Pay her dağıtımda haftalık limite göre yeniden kurulur.
