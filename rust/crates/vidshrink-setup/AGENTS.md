# vidshrink-setup

Windows kurucusu ve kaldırıcısı (`VidShrinkPlayer-Setup.exe`). Kurallar `vidshrink_core::setup`ta, burası yalnız dosya, kayıt defteri, ağ ve süreç.

- `runner.rs` kurma ve kaldırma akışı; dış dünya `Host` üstünden gelir, gerçek hâli `system.rs`.
- Klasör, kayıt ve kısayol adları C# 0.0.3 ile ortaktır; değişirse eski kurulumun üstüne geçilemez.
- Testler yalnız geçici klasör ve `HKCU\Software\VidShrink-Test\<ad>` altında koşar. Gerçek kuruluma dokunan test yazılmaz.
