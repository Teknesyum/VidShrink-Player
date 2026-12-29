# Rust + GPUI Ekran Okuyucu ve Klavye Dolaşımı Denemesi

**Tarih:** 28 Aralık 2026  
**Dal:** `ag/tema-olcum`  
**Yürütülen ikili:** `rust/target/release/vidshrink-player.exe` (`PID=23220`, `Handle=592052`)

## Eklenen AccessKit Rolleri

- `vidshrink-ui/src/shell.rs`: Üst sekme çubuğu öğeleri `Role::Tab` (`aria_label`, `aria_selected`), pencere düğmeleri (`win-min`, `win-max`, `win-close`) `Role::Button` (`"Küçült"`, `"Ekranı Kapla"` / `"Pencere Boyutuna Döndür"`, `"Kapat"`).
- `vidshrink-app/src/app.rs`: `action_button` (`Role::Button`), tema çipleri (`Role::Button` + `aria_selected`), `player-seek-track` ve `cmp-seek-track` (`Role::Slider` + `aria_numeric_value`), metin girişleri (`shrink-size-input`, `hist-filter-input`, `Role::TextInput`), kısayollar penceresi (`Role::Dialog`).
- Klavye dolaşımı: `Ctrl+1..6` doğrudan sekme geçişi, `Ctrl+Tab` / `Ctrl+Shift+Tab` sekme döngüsü, `Küçült` ve `Ayarlar` sekmelerinde `Tab` / `Shift+Tab` ile 8 ana denetim arasında odak dolaşımı (`kbd_focus_index`) ve `Enter` / `Space` ile etkinleştirme.

## Canlı Windows Anlatıcı (`Narrator.exe`) ve UI Automation Çıktısı

`Narrator.exe` başlatılıp (`NARRATOR ACTIVE: True`) `System.Windows.Automation.AutomationElement::FromHandle(592052)` ile canlı erişilebilirlik ağacı okundu (`TreeScope::Descendants`). Toplam **31** UIA düğümü doğrulandı:

```text
NARRATOR ACTIVE: True (startedByTest=True)
APP PID=23220 Handle=592052 Title='VidShrink Player'
=== UIA Oynatici (count=31) ===
  [0] ControlType.Button : 'Video Aç'
  [1] ControlType.Slider : 'Oynatma konumu'
  [2] ControlType.Button : 'Oynat'
  [3] ControlType.Button : '◀|'
  [4] ControlType.Button : '|▶'
  [5] ControlType.Button : 'Önceki'
  [6] ControlType.Button : 'Sonraki'
  [7] ControlType.Button : 'Aç'
  [8] ControlType.Button : 'Ses İzi'
  [9] ControlType.Button : 'Altyazı'
  [10] ControlType.Button : '+Alt'
  [11] ControlType.Button : 'A-B'
  [12] ControlType.Button : 'Tekrar'
  [13] ControlType.Button : 'HDR ✓'
  [14] ControlType.Button : 'Yazılım'
  [15] ControlType.Button : 'Kare'
  [16] ControlType.Button : 'Gelişmiş'
  [17] ControlType.Button : 'Bilgi'
  [18] ControlType.Button : 'Sustur'
  [19] ControlType.Button : '−'
  [20] ControlType.Button : '+'
  [21] ControlType.Button : 'Tam Ekran'
  [22] ControlType.TabItem : 'Oynatıcı'
  [23] ControlType.TabItem : 'Düzenleyici'
  [24] ControlType.TabItem : 'Küçült'
  [25] ControlType.TabItem : 'Dönüştür'
  [26] ControlType.TabItem : 'Kaydedici'
  [27] ControlType.TabItem : 'Ayarlar'
  [28] ControlType.Button : 'Küçült'
  [29] ControlType.Button : 'Pencere Boyutuna Döndür'
  [30] ControlType.Button : 'Kapat'
```

## Bulgular ve Bilinen Sınırlar

- **Doğrulanan:** Windows UIA köprüsü (`accesskit_windows`) gerçek `Narrator.exe` çalışırken aktifleşiyor; tüm sekmeler `ControlType.TabItem`, zaman çubuğu `ControlType.Slider`, eylem ve pencere düğmeleri `ControlType.Button` olarak doğru Türkçe adlarla görünüyor.
- **İyileştirilmesi gereken:** `−`, `+`, `◀|`, `|▶` düğmelerinde ekranda görünen sembol yerine daha açıklayıcı `aria_label` (ör. `"Sesi azalt"`, `"Bir kare geri"`) verilmesi sesli okuma kalitesini artırır.
- **Sınır:** Sesli dinleme (insan kulağıyla Anlatıcı / NVDA telaffuz denetimi) ve `SendKeys('^3')` ile ön planda gerçek kullanıcı sekme geçişi bu başsız oturumda doğrulanamadı (`Narrator.exe` başlangıç penceresi odağı aldığı için `SendKeys` hedefi kaçırdı).
