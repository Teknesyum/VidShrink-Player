# Rust GPUI Son Denemeler ve Arayüz Denetimi (2026-12-31)

## Bulunan ve Düzeltilen Kusurlar

1. **Ekran okuyucu rolleri ve adları:** Küçült sekmesindeki hedef boyut yongaları (`shrink-preset-*`), kodek yongaları (`shrink-codec-*`), kuyruk silme düğmesi (`shrink-rm-*`, `"×"`) ve Düzenleyici zaman çizgisi klip öğelerinde `role(Role::Button)` ve `aria_label` eksikti; eklendi (`shrink_tab.rs`, `editor_tab.rs`).
2. **%150 ve %200 arayüz ölçeği:** `settings_tab.rs::set_ui_scale` üst sınırı `1.50`'de kilitliydi ve `%200` düğmesi yoktu; üst sınır `2.00`'a çıkarıldı, `%200` düğmesi eklendi. Ayrıca `app.rs::render` içinde `window.set_rem_size(px(16.0 * self.settings.ui_scale.clamp(0.85, 2.00)))` hiç çağrılmadığı için ölçek seçimi `sp(...)` metinlerine yansımıyordu; düzeltildi.
3. **Sabit renk taraması:** `vidshrink-app/src` ve `vidshrink-ui/src` genelinde `gpui::hsla`, `gpui::rgb`, `gpui::rgba`, `gpui::white`, `gpui::black` araması yapıldı; sıfır sabit renk bulundu. Tüm 37 açık ve koyu tema `vidshrink-ui::tests::paletler` kontrast testinden geçti.
4. **Sağdan sola (Arapça) ve uzun metin (Almanca):** `TitleBarProps.rtl` `app.rs` üzerinden `self.strings.is_rtl()` ile bağlanıyor; `ar` (RTL) ve `de` kataloglarının tüm sekme ve pencere etiketleri dolu (`app::tests::rtl_arabic_german_and_light_dark_themes_switch_cleanly`).
5. **Dönüştür ve Düzenle gerçek video uçtan uca:** `convert::tests::real_file_converts_and_keeps_source_intact`, `convert::tests::convert_cancel_leaves_no_partial_files`, `editor::tests::editor_split_delete_edl_autosave_and_export_roundtrip` ve `editor::tests::editor_export_cancel_leaves_no_partial_files` gerçek FFmpeg kısa videosuyla koşup geçti.

## Ekranda Elle Denenmeyenler

Bu ortamda Anlatıcı (Narrator) seslendirme dinleme ve etkileşimli fare/ekran görüntüsü gezintisi bulunmadığı için aşağıdakiler görsel/işitsel olarak ekranda **denenmedi**:
- Anlatıcı (Narrator) ile canlı sesli okuma ve Tab gezintisi.
- Arapça (RTL), Almanca (%150 / %200) ve açık/koyu temaların her sekmede görsel kırpılma/taşma denetimi.
- Dönüştür ve Düzenle çıktılarının GUI penceresinde elle tıklanarak oynatıcıda açılması.
