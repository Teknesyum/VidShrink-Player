# Rust + GPUI D3D11 Aygıt Kaybı (Device-Lost) Toparlanma Raporu

**Tarih:** 28 Aralık 2026  
**Dal:** `ag/tema-olcum`

> **Önemli not:** Bu makinede gerçek ekran kartı sürücü sıfırlaması (`TDR`) veya GPU stres testi **denenmedi**. Aşağıdaki sonuçlar kaynak kod incelemesi ve benzetimli birim/tümleştirme testlerine dayanır.

## GPUI D3D11 İç Mekanizması (`gpui_renderer_d3d11-0.3.0`)

- `gpui_renderer_d3d11.rs:85`: `D3D11Session::device_monitor`, her karede `device.GetDeviceRemovedReason()` çağrısını denetler.
- Hata saptanırsa `350 ms` bekler (`std::thread::sleep`), `DirectXDevices::new()` ile yeni aygıtı oluşturur ve `on_recovered` geri çağrısıyla yeni oturumu kurar.
- `directx_atlas.rs:90`: `DirectXAtlas::handle_device_lost`, eski doku listelerini (`monochrome_textures`, `polychrome_textures`, `subpixel_textures`) temizleyip yeni `ID3D11Device` / `ID3D11DeviceContext` nesnelerini bağlar.

## VidShrink Uygulama Katmanı Kurtarma Yolu

1. **`vidshrink-mpv/src/engine.rs` (`MpvEngine::request_redraw`):**
   - `MpvShared` üzerine `force_redraw: AtomicBool` eklendi.
   - `render_loop`, `force_redraw` işaretli olduğunda duraklatılmış videoda bile `libmpv`'den geçerli kareyi tekrar BGRA olarak üretir.
   - Zorlanan yeniden çizim `MPV_RENDER_UPDATE_FRAME` bayrağı yoksa `is_new = false` olarak işaretlenir; böylece `frames_rendered` ve `ui_frames_uploaded` sayaçları şişmez.
2. **`vidshrink-app/src/app.rs` (`PlayerSurfaceState::reset_for_device_recovery`):**
   - Eski `current_image` ve `retired_image` referanslarını temizler (`window.drop_image` ile GPU tarafını bırakır), `last_serial` değerini `0`'a çeker.
   - `frames_uploaded` ve `redraws_uploaded` sayaçlarını korur.

## Benzetimli Testler

- **`engine::tests::request_redraw_reemits_paused_frame_as_non_new_redraw`** (`vidshrink-mpv`): Duraklatılmış `av://lavfi:color=c=green:s=320x180:d=1` karesi alındıktan sonra `request_redraw()` çağrıldı; yeni BGRA kare `is_new_frame == false` olarak geldi ve `frames_rendered` sayacı değişmedi.
- **`app::tests::simulated_device_loss_resets_surface_without_losing_upload_counter`** (`vidshrink-app`): `reset_for_device_recovery(None)` sonrası doku referanslarının temizlendiği, `last_serial`'ın sıfırlandığı ve sayaçların korunduğu doğrulandı.

## Durum Özeti

| Madde | Durum |
| --- | --- |
| GPUI `GetDeviceRemovedReason` + `DirectXAtlas` yenilemesi | Kod yolunda doğrulandı |
| Duraklatılmış kareden `request_redraw()` ile geri çizim | Benzetimli testle geçti |
| Gerçek sürücü sıfırlaması (`TDR`) ve stres testi | **Bu makinede denenmedi** |
