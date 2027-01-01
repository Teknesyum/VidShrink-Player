Durum: BİTTİ

# Kısayollar ve Çoklu Gömülü Altyazı Seçimi Raporu (`2027-01-01-kisayollar`)

Taban commit: `6cd436751`  
Çalışma klasörü: `<proje>\.claude\worktrees\ag-duzenleyici`  
Commit durumu: Commit atılmadı (işçi kuralı gereği).

## Özet

1. **Tuşlar haritadan okunuyor (`shortcuts_ui.rs`, `app.rs`):**
   - `vidshrink_userdata::keymap` (`Map::Player`, `Map::Shell`, `Map::Editor`, `defaults`, `load`, `slots`, `Input`) bağlandı; açılışta `window_dir` içinden `load_keymap_or_default` ile yükleniyor.
   - Basılan GPUI tuşunu `Input` türüne çeviren tek işlev: `shortcuts_ui::gpui_keystroke_to_input(&ev.keystroke)`.
   - `app.rs` `on_key_down` içinde metin kutusu açıkken veya tuş yakalama sürerken kısayollar çalışmıyor; normal durumda sırasıyla `Map::Shell`, `Map::Player` (oynatıcı sekmesinde) ve `Map::Editor` (düzenleyici sekmesinde) haritaları `lookup_binding` ile sorgulanıyor. Mevcut tuşların davranışı korundu.
2. **Kısayol değiştirme ekranı (`shortcuts_ui.rs`, `settings_tab.rs`, `app.rs`):**
   - Ayarlar sekmesinde üç harita (`Oynatıcı`, `Uygulama`, `Düzenleyici`) için liste eklendi: tuşu değiştirme (tıkla, tuşa bas; `Esc` iptal), `Kaldır` (`unbind`) ve `Varsayılana Dön` (`reset`).
   - Çakışma `keymap.assign` dönüşünden tespit edilip `shortcuts.moved` (`"{0} artık {1} için; {2} atamasız kaldı."`) ile kullanıcıya bildiriliyor, sessizce ezilmiyor; `keymap.save(&self.window_dir)` ile kaydediliyor (`!userdata_locked` iken).
   - Tüm renk ve ölçüler `vidshrink_ui::{palette, tema}` belirteçlerinden geliyor; tuş değiştirme ve kaldırma düğmelerinde `Role::Button` + `aria_label` var.
3. **Gömülü altyazı seçimi (`subtitles_ui.rs`, `player_tab.rs`, `app.rs`):**
   - Video açıldığında arka iş parçacığında `subtitles_ui::list_embedded_subtitles` ile gömülü altyazı izleri (`ordinal`, `codec`, `language`, `title`, `extractable`) taranıyor; iş bitince başka video açılmışsa sonuç atılıyor.
   - Birden fazla gömülü altyazı izi varsa oynatıcı çekmecesinde dil, başlık ve kodek bilgisiyle seçilebilir düğmeler (`sub-extract-track`) gösteriliyor; `start_subtitle_extract` sabit `0` yerine `selected_subtitle_ordinal` kullanıyor ve bitişte başka kaynak açılmışsa sonucu uygulamıyor.
4. **Ekranda deneme (Windows):**
   - Canlı pencerede tıklamalı doğrulama (Madde 1, 2, 3 ve geçen görevdeki liste kaydetme, altyazı çıkarma, anahtarsız arama) yapılmadı: **denenmedi**. Tüm mantık, harita çevirisi, çakışma/kalıcılık ve çoklu altyazı izi listeleme/çıkarma birim testleriyle doğrulandı.

## Haritada Olup Uygulamada Karşılığı Olmayan Komutlar

### Oynatıcı (`Map::Player`)
- `SpeedAb`
- `ToggleFill`
- `Mirror`
- `ToggleTopmost`
- `CopyFrame`
- `ToggleShuffle`
- `RepeatCycle`
- `SubtitleStep`
- `SubtitleCopy`
- `ClipExport`
- `GifExport`
- `MiniMode`
- `ContextMenu`
- `CompactOrFullscreen`
- `Zoom` (tekerlek)

### Düzenleyici (`Map::Editor` — `app/editor_tab.rs` ve `editor.rs` dokunulmadığı için istenenler)
Bağlananlar: `PlayPause`, `ShuttleStop`, `Split`, `DeleteSelected`, `Undo`, `Redo`, `Export`.  
Karşılığı olmayanlar (isteniyor):
- `ShuttleBack`, `ShuttleForward`, `FrameBack`, `FrameForward`, `Back5`, `Forward5`
- `PrevEdit`, `NextEdit`, `PrevKeyframe`, `NextKeyframe`, `GoToStart`, `GoToEnd`
- `MarkIn`, `MarkOut`, `GoToIn`, `GoToOut`, `AddMarker`, `ToggleSnap`
- `TrimHead`, `TrimTail`, `Extract`
- `ZoomIn`, `ZoomOut`, `ZoomFit`
- `ToolSelection`, `ToolRazor`, `ToolRipple`
- `AddText`, `FocusSpeed`, `SelectAll`, `Copy`, `Cut`, `Paste`, `Duplicate`, `GroupClips`, `UngroupClips`

### Kabuk (`Map::Shell`)
- Eksik yok: `TabPlayer`, `TabEditor`, `TabShrink`, `TabConvert`, `TabRecorder`, `TabSettings`, `OpenFile`, `Help`, `NextRegion`, `PreviousRegion` tamamı bağlı.

## Değişen Dosyalar

- `rust/crates/vidshrink-app/src/app.rs`
- `rust/crates/vidshrink-app/src/main.rs`
- `rust/crates/vidshrink-app/src/app/player_tab.rs`
- `rust/crates/vidshrink-app/src/app/settings_tab.rs`
- `rust/crates/vidshrink-app/src/shortcuts_ui.rs` (yeni)
- `rust/crates/vidshrink-app/src/subtitles_ui.rs`
- `rust/crates/vidshrink-locales/metinler/tr.json`
- `rust/crates/vidshrink-locales/metinler/en.json`

(`Cargo.toml`, `Cargo.lock`, `app/editor_tab.rs`, `app/editor/` ve `editor.rs` değiştirilmedi.)

## Doğrulama Çıktıları

- `cargo fmt --manifest-path rust/Cargo.toml --all --check`: **0 hata (geçti)**
- `cargo clippy --locked --manifest-path rust/Cargo.toml --workspace --all-targets -- -D warnings`: **0 uyarı, 0 hata (geçti)**
- `cargo test --locked --manifest-path rust/Cargo.toml --workspace --quiet`: **exit code 0 (tüm workspace geçti)**

### Kabul Komutu Ham Çıktısı

Komut: `cargo test --locked --manifest-path rust/Cargo.toml -p vidshrink-app`

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 12.73s
     Running unittests src\main.rs (rust\target\debug\build\vidshrink-app/0a8f472912f25616\out\vidshrink_player-0a8f472912f25616.exe)

running 118 tests
test app::recorder_tab::tests::ptt_resets_when_idle_even_without_input_hooks ... ok
test app::editor::clip::tests::editor_clip_numeric_input_accepts_decimal_comma_and_rejects_nonfinite ... ok
test app::editor::media::tests::editor_still_insertion_and_video_layers_share_timeline_history ... ok
test app::editor::text::tests::editor_title_updates_are_undoable ... ok
test app::recorder_windows::tests::shared_ui_scale_clamps_to_supported_range ... ok
test app::recorder_windows::tests::sketch_state_cycles_ink_undo_clear_and_close ... ok
test app::recorder_windows::tests::region_editor_nudge_handles_move_and_resize_within_bounds ... ok
test app::editor::silence::tests::editor_scan_uses_detected_source_ranges_and_one_undo_step ... ok
test app::recorder_tab::tests::scheduled_recording_triggers_within_late_limit_and_disarms_once ... ok
test app::recorder_windows::tests::prompter_mirror_writes_back_to_recorder_settings ... ok
test app::tests::simulated_device_loss_resets_surface_without_losing_upload_counter ... ok
test bench::tests::undelivered_percent_is_not_clamped_at_zero ... ok
test app::shrink_tab::tests::removing_first_shrink_queue_item_reprobes_new_head_and_rejects_stale_probe ... ok
test app::editor::audio::tests::editor_audio_replacement_keeps_mix_settings_and_project_state ... ok
test app::editor::clip::tests::editor_clip_commands_are_undoable_and_restored_by_the_project ... ok
test convert::tests::preset_keeps_source_choices_and_other_files_drop_them ... ok
test convert::tests::unique_convert_output_never_matches_input ... ok
test core_bridges::tests::ai_fingerprint_follows_every_planning_option_but_not_the_destination ... ok
test core_bridges::tests::measured_clip_is_found_after_the_timeline_changes ... ok
test core_bridges::tests::recent_recordings_lists_only_prefixed_video_files ... ok
test core_bridges::tests::search_without_a_measurement_keeps_the_original_target ... ok
test core_bridges::tests::share_table_prefers_the_users_copy_then_the_exe_folder ... ok
test convert::tests::restored_orphan_queue_starts_paused_with_saved_options ... ok
test core_bridges::tests::short_preview_notices_report_clamped_and_approximate ... ok
test core_bridges::tests::remux_rows_request_and_extract_paths_work ... ok
test core_bridges::tests::only_targets_without_deletion_carry_a_note ... ok
test core_bridges::tests::quality_format_and_hardware_verdict_flow ... ok
test core_bridges::tests::output_name_pattern_preview_validates_and_rejects_invalid ... ok
test core_bridges::tests::ai_plan_session_parses_diffs_accepts_reverts_and_invalidates_stale ... ok
test core_bridges::tests::share_targets_and_color_match_helpers_work_offline ... ok
test core_bridges::tests::fake_performance_probe_localizes_findings_without_running_ffmpeg ... ok
test editor::tests::editor_export_handle_drop_cancels_flag ... ok
test gestures::tests::left_click_gesture_handles_single_double_drag_and_hold ... ok
test shortcuts_ui::tests::gpui_keystroke_maps_to_keymap_inputs_and_resolves_commands ... ok
test shortcuts_ui::tests::shortcut_assign_reports_conflict_unbinds_resets_and_persists ... ok
test subtitles_ui::tests::embedded_subtitles_lists_multiple_tracks_with_language_and_title ... ok
test subtitles_ui::tests::opensubtitles_without_key_and_password_masking_and_non_overwriting_download ... ok
test subtitles_ui::tests::unique_subtitle_output_never_overwrites_existing ... ok
test subtitles_ui::tests::extract_embedded_subtitle_creates_srt_avoids_overwrite_and_cancel_leaves_no_partial ... ok
...
test result: ok. 117 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 4.12s
```
