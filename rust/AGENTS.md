# rust/ (VidShrink v2)

Plan: `docs/raporlar/tam-rust-gecisi-analizi.md`, kararlar: `docs/raporlar/rust-gpui-v2-kilit.md`.

- Entegrasyon dalı `rust/v2`, tabanı 0.0.3. İş `claude/<iş>`, `ag/<iş>` ya da `codex/<iş>` dalında, ayrı worktree'de yapılır; birleştirmeyi Claude yapar.
- `vidshrink-core`: dosya, süreç, ağ, saat ve ortam değişkeni okumaz. Gerekirse değer parametreyle gelir.
- `vidshrink-ffmpeg`: ffprobe ve ffmpeg süreçleri. `core`'a bağlıdır, tersi yasak.
- `vidshrink-update`: güncellemenin dosya tarafı (indirme, sahne, yerinde takas, geri alma, özet, ayar ve sağlık kaydı). `stage` ve `Install::apply` her düşüşü sağlık kaydına kendisi yazar. Yalnız `core`a bağlıdır; başlatıcı ffmpeg taşımasın diye ayrı.
- `vidshrink-instance`: tek örnek kilidi, dosya devri, yeni pencere kopyası ve dış komut kanalı (`SingleInstance`, `WindowSession`, `control`). Kilit ve boru adları C# ile ortaktır.
- `vidshrink-launcher`: `VidShrinkPlayer.exe`. Kapı, kilit ve klasör adları C# 0.0.3 ile ortaktır; değiştirilirse iki sürüm birbirini beklemez.
- `vidshrink-setup`: `VidShrinkPlayer-Setup.exe`, kurucu ve kaldırıcı. Kuralları `core::setup`ta; testleri gerçek kuruluma dokunmaz.
- `vidshrink-resource`: exe'lerin simgesi, manifesti ve sürüm bilgisi (`build.rs`); sürüm `VIDSHRINK_RELEASE_VERSION`dan. `.cargo/config.toml` VC çalışma zamanını gömer.
- Paket: `tools/rust-paket` (`Kabuk.ps1`, `Paketle.ps1`), denemesi `rust-paket.yml`. `app/package-files.json` paketin listesidir; başlatıcı listeden düşen dosyayı siler.
- `vidshrink-locales`: 42 dilin gömülü metni (`src/VidShrink.App/Locales`ten derlenir); başlık, sayı ve tarih kuralı `core::locale`de. `locale/cultures.jsonl` elle düzenlenmez: `VidShrink.CevapAnahtari <klasör> kultur`.
- `vidshrink-subtitles`: OpenSubtitles araması ve indirmesi, oturum kasası (Windows'ta DPAPI; dosya 0.0.3 ile ortak). `Session` ve `Request` hata çıktısına bilet ya da anahtar yazmaz.
- `vidshrink-cli`: `vidshrink kucult <dosya> --hedef <MB>`. Arayüzün çağrı sırası da buradaki `shrink` ile aynıdır.
- `vidshrink-mpv`, `vidshrink-ui`, `vidshrink-app`: Antigravity. `core`, `ffmpeg`, `cli`, `update`, `launcher`, `locales`, `setup`, `resource`, `instance`, `subtitles`: Claude. `vidshrink-recorder`: Codex. Lider Claude; güncel iş bölümü kilit belgesinin son turunda.
- Çekirdekte `.round()` ve ham ondalık biçimleme yok: `core::sayi` kullanılır (C# `Math.Round` çifte yuvarlar).
- Çekirdekte `.powf()` yok: `core::sayi::us` kullanılır (iyileştirici `2^x`i değiştirir, yayın derlemesi C#'tan son basamakta kayar).
- Cevap anahtarı `crates/vidshrink-core/tests/veri/`. Elle düzenlenmez, `tools/VidShrink.CevapAnahtari` üretir.
- Teslim ölçüsü: `cargo fmt --all --check`, `cargo clippy --locked --workspace --all-targets -- -D warnings`, `cargo test --locked --workspace`.
- Ekip düzeni: görev `docs/isler/<tarih>-<iş>/gorev-NN-<ajan>.md`, cevap aynı klasörde `rapor-NN-<ajan>.md`. Sahip rapor metni taşımaz; ajan ekrana yalnız durum ve rapor yolunu yazar. Lider raporu okur, işi denetler, commit atar, sonraki görevi yazar.
- Lider iş bölmeden önce `bus.js limit` ile kalan limitlere bakar; limiti biten ajana iş, açılma saatinden sonrası için yazılır.
