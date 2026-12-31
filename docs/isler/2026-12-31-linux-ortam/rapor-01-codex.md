Durum: BİTTİ

# Linux ortam tuşları ve MPRIS

`codex/linux-ortam` dalında, `ea67be8a2` tabanında `vidshrink-mpris` eklendi. Saf eşleme mevcut `vidshrink-instance::control::{Command, Status}` ve çekirdeğin medya adresi kurallarını kullanıyor. D-Bus tarafı Linux'a özgü. Arayüz bağlantısı sonraki iş için `docs/olcumler/rust-mpris.md` içinde tarif edildi. Commit ve itme yapılmadı.

## Kaynak, karşılık ve sınama

| Madde | C# | Rust | Sınayan test |
| --- | --- | --- | --- |
| 1. Crate ve platform ayrımı | `src/VidShrink.Core/Mpris.cs:16`, `src/VidShrink.App/Integration/MprisServer.cs:20` | `rust/Cargo.toml:17`, `rust/crates/vidshrink-mpris/Cargo.toml:1`, `rust/crates/vidshrink-mpris/src/lib.rs:9` | Windows kabul koşumu ve `x86_64-unknown-linux-gnu` çapraz Clippy. |
| 2. Saf eşleme | `src/VidShrink.Core/Mpris.cs:51`, `:69`, `:82`, `:106`, `:120`, `:162`, `:173` | `rust/crates/vidshrink-mpris/src/lib.rs:53`, `:80`, `:109`, `:171`, `:204`, `:242`, `:253` | `rust/crates/vidshrink-mpris/tests/mapping.rs:37`. C# cevap anahtarı 121 satır üretti ve Windows hepsini eşledi. Unix’e özgü yerel yol testi `:124` çapraz derlendi. |
| 3. Oturum sunucusu | `src/VidShrink.App/Integration/MprisServer.cs:56`, `:118`, `:159`, `:176`, `:228`, `:279`, `:422`, `:438` | `rust/crates/vidshrink-mpris/src/server.rs:32`, `:39`, `:117`, `:191`, `:233`, `:262`, `:300` | `tests/session.rs:79`, `:93`, `:108`. Ad çakışması, introspection, 20 özellik, komutlar, `PropertiesChanged`, `Seeked` ve adın kapanışta serbest kalması için canlı senaryo yazıldı ve çapraz derlendi. |
| 4. Veri yolu bağımlılığı | `src/VidShrink.App/Integration/MprisServer.cs:8`, `:15`, `:62` | `rust/crates/vidshrink-mpris/Cargo.toml:12` ve `rust/Cargo.lock` | Linux çapraz Clippy ve Windows kabulü. `Cargo.lock` yalnız yeni crate’in bağımlılık kaydını ekliyor. |
| 5. Linux canlı sınaması | `tests/VidShrink.Tests/MprisTests.cs:16` | `rust/crates/vidshrink-mpris/tests/session.rs:93`, `:108` | **Denenmedi.** Linux test ikilisi çapraz denetimden geçti. Canlı davranış için CI komutu aşağıda. |

## Bağımlılık ve arayüz

C# tarafı, Avalonia'nın getirdiği Tmds.DBus.Protocol ile başlıkları, özellik sözlüğünü ve introspection XML’ini elle kuruyor. Rust tarafında çalışma alanında zaten kilitli olan **zbus 6.8.0** seçildi ve crate’te sabitlendi. Paketin yerel README’sindeki sunucu örneği, `interface` makrosunun belgeleri, ad edinme bayrakları ve `Connection::close` davranışı okundu. zbus, D-Bus taşımasını, standart arayüzleri ve tür imzalarını sağlıyor. Tokio desteği sadece Linux'ta kullanılıyor. [zbus 6.8.0 paket belgeleri](https://docs.rs/zbus/6.8.0/zbus/)

Antigravity, `server::Player` üzerinde mevcut denetim kanalına `execute` çağrısını ve pencerenin öne alınmasına `raise` çağrısını bağlayabilir. Etkin G/Ç ve zamanlayıcısı olan Tokio çalışma zamanında `Server::start(player, secondary).await` çağrılır. Bağlantı kurulamazsa sonuç `None` olur. Kapanışta `Server::shutdown().await` çağrısı yoklamayı iptal eder ve bağlantı kapatmayı bir saniyeyle sınırlar.

## Sapmalar ve açık noktalar

- Standart `Properties` ve `Introspectable` arayüzlerini zbus üretir. Salt okunur bir özelliğe `Set` denemesinde C# `PropertyReadOnly` döndürür. zbus 6.8.0 tanımlı yazıcı bulamadığında `UnknownProperty` döndürür. Geçerli `Rate` ve `Volume` yazımları C# gibi kabul edilir, değer 1.0 kalır.
- Göreli yolun tabanı saf eşlemeye açık parametreyle verilir. Windows yerel yol satırları platform etiketli. Linux'ta platformdan bağımsız 115 C# satırına ek olarak Unix yol testi kullanılacak.
- Canlı Linux oturum veri yolu, masaüstü ortam tuşları ve arayüz bağlantısı bu makinede denenmedi. Core kancaları çalışma alanı sahibinin Ayarlar > Hooks güven onayını bekliyor. Kontroller doğrudan çalıştırıldı.

```sh
dbus-run-session -- cargo test --locked --manifest-path rust/Cargo.toml -p vidshrink-mpris --test session -- --include-ignored --nocapture
```

Oturum adresi yoksa canlı sınama atlama gerekçesini yazar.

## Doğrulama

- `cargo fmt --all --check` ve `cargo clippy --locked --workspace --all-targets -- -D warnings`: geçti.
- `cargo test --locked --workspace`: 507 geçti, 0 başarısız, 26 atlandı.
- `cargo clippy --locked --manifest-path rust/Cargo.toml -p vidshrink-mpris --target x86_64-unknown-linux-gnu --all-targets -- -D warnings`: geçti. Bu bir çapraz derleme denetimidir.
- C# cevap anahtarı `mpris`: 121 satır. Windows kabul testi 121 satırı karşılaştırdı. Linux'a özel oturum testi Windows'ta derlemeye girmedi.

## Kabul komutunun ham çıktısı

`cargo test --locked --manifest-path rust/Cargo.toml -p vidshrink-mpris`

Çalışma ağacının mutlak yolu `<WORKTREE>` olarak gösterildi.

```text
   Compiling vidshrink-mpris v0.1.0 (<WORKTREE>\rust\crates\vidshrink-mpris)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.30s
     Running unittests src\lib.rs (rust\target\debug\build\vidshrink-mpris/642738a3939cb680\out\vidshrink_mpris-642738a3939cb680.exe)

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\mapping.rs (rust\target\debug\build\vidshrink-mpris/3e8ca1f9383ce277\out\mapping-3e8ca1f9383ce277.exe)

running 1 test
test csharp_mpris_eslemesi ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\session.rs (rust\target\debug\build\vidshrink-mpris/3b73f4eeafaf4631\out\session-3b73f4eeafaf4631.exe)

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

   Doc-tests vidshrink_mpris

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```
