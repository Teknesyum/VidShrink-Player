# Rust kullanıcı verisi

`vidshrink-userdata` arayüzden bağımsızdır. Çağıran, veri klasörünü ve varsa özel ayar dosyasının adını sağlar. Sandık bu yolu ortam değişkenlerinden veya kullanıcı profilinden çözmez.

| Arayüz işlemi | Çağrı |
| --- | --- |
| Uygulama açılışı | `archive::DataFolder::new(&root)`, özel dosya kullanılıyorsa `with_settings_name(name)?`, ardından `recover_import()?` ve `recover_settings()?`. `SettingsRecovery::{None, Restored, Defaulted}` ile açılış uyarısını seç. |
| Yedeği kaydet | `data.export(&zip_path)?` pakete giren adları döndürür. |
| Paketi geri yükle | `data.import(&zip_path)?` yazılan adları döndürür. Başarılı olursa açık ayarları ve kısayol haritasını yeniden yükle. |
| Kullanıcı verisini sıfırla | `data.reset()?` silinen yolları döndürür. Açık ayarları ve haritayı yeniden yükle. |
| Yüklenen bağlantıyı kaydet | `ledger::Ledger::new(&root).add(&link)?`. `link`, paylaşım sağlayıcısının döndürdüğü `vidshrink_share::ShareLink` değeridir. |
| Paylaşımları göster ve temizle | `ledger.list()?`; sağlayıcıdaki silme başarılı olursa `ledger.remove(file_id)?`; süre sonunu açıkça verilen zamanla temizlemek için `ledger.prune_expired(now)?`. |
| Çıktı adı deseni | Ayar nesnesinden `naming::read(&settings)`; doğrulayıp aynı nesneyi güncellemek için `naming::write(&mut settings_object, pattern)?`; adın uzantısız önizlemesi için `naming::stem(&settings, &info)`. Aynı yol `vidshrink_core::naming::SHRINK` ile doğrular ve üretir. |
| Kayıt geçmişini yenile | `history::list(&recording_folder, history::LIMIT)`. Satırda tam yol, bayt ve yazılma zamanı vardır. |
| Kısayol ayarlarını aç | `keymap::Keymap::load(&root)?`; `keys.slots(Map::Player)` ve `keys.slots(Map::Editor)` varsayılan satırı ve etkin girdiyi döndürür. C# dosyasındaki `Map::Shell` bölümü de korunur. |
| Atamayı değiştir | Kullanıcı girdisini `keymap::Input::parse(&canonical)` ile çöz. `keys.conflicts(map, id, &input)` ile etkilenecek satırları göster. `keys.assign(map, id, input)?` bu satırları boşa çıkarır ve döndürür. `keys.unbind(map, id)?` tek satırı boşaltır, `keys.reset(map)` ilgili haritayı varsayılana döndürür. Değişiklikten sonra `keys.save(&root)?`. |

`settings.json` yedeği sadece C# izin listesindeki dosyaları içerir. OpenSubtitles anahtarı ve oturumu, paylaşım defteri ve masaüstü simgesi işaretçisi çıkarılır. İçe aktarma yereldeki OpenSubtitles anahtarını korur. Arşiv sınırları 128 girdi, 65 MiB ZIP, 64 MiB toplam açılmış veri ve dosya başına 16 MiB. Güvensiz adlar, bağlantı girdileri ve izin listesindeki yinelenen adlar paketi reddettirir.

Geri yükleme yazma aşamasında hata verirse önceki dosyalar geri konur. Kesilen işlemi `recover_import` açılışta tamamlar. `Error::RecoveryRequired` dönerse ayarları yüklemeyi ertele ve kullanıcıya hatayı bildir. `with_settings_name` aynı veri klasörü içindeki özel JSON dosyası içindir ve kurtarmada aynı adla çağrılır. Geri yükleme veya sıfırlama süresince açık arayüzün bu klasöre diğer yazmalarını beklet.

Paylaşım defteri geçersizse `Error::InvalidData` gösterilebilir. `ledger.quarantine()?` bozuk dosyayı `paylasimlar.json.bozuk-…` adıyla kenara ayırır, sonraki kayıtlar yeni defterle sürer. Sahiplik belirtecini yalnız sağlayıcıdaki silme akışına ilet. Kısayolların `Binding::id` değeri varsayılan hareketin C# yazımıdır. `Binding::rebindable()` tekerlek satırlarının düzenlenebilirlik kuralını verir. Player adımları için `Binding::step` ve `Binding::amount` birlikte kullanılabilir.

## C# karşılaştırma verisini yeniden üretme

Komutlar worktree kökünden PowerShell'de çalışır. C# uygulamasını oluşturan ilk komut, aracın donmuş C# varsayılan tablolarını yansıma ile okuyacağı derlemeyi üretir. Karşılaştırma dosyasına doğrudan araç yazar.

```powershell
dotnet build src/VidShrink.App/VidShrink.App.csproj --artifacts-path rust/target/userdata-dotnet
$env:VIDSHRINK_ORACLE_APP = (Resolve-Path 'rust/target/userdata-dotnet/bin/VidShrink.App/debug/VidShrinkPlayer.App.dll').Path
dotnet run --project tools/VidShrink.CevapAnahtari --artifacts-path rust/target/userdata-dotnet -- rust/crates/vidshrink-userdata/tests/veri kullanici-verisi
```

Üretim tabloları `src/defaults.json` ve `src/input-enums.json`, sırasıyla `binding` ve `input-enum` satırlarının `tur` alanı çıkarılmış JSON dizileridir.
