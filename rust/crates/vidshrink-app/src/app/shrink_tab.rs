use super::*;

impl VidShrinkApp {
    pub(super) fn open_shrink_dialog(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some("Küçültülecek video dosyalarını seçin".into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await
                && !paths.is_empty()
            {
                let _ = this.update(cx, |app, cx| {
                    app.add_shrink_files(paths, cx);
                });
            }
        })
        .detach();
    }

    pub(super) fn add_shrink_files(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        let mut added = 0usize;
        for p in paths {
            if !self.shrink_queue.contains(&p) {
                self.shrink_queue.push(p);
                added += 1;
            }
        }
        if added > 0 {
            self.shrink_last_outcome = None;
            self.status_line = format!(
                "{added} dosya kuyruğa eklendi (toplam: {}).",
                self.shrink_queue.len()
            );
            if let Some(first) = self.shrink_queue.first().cloned() {
                self.probe_shrink_preview(first, cx);
            }
        }
        cx.notify();
    }

    pub(super) fn probe_shrink_preview(&mut self, input: PathBuf, cx: &mut Context<Self>) {
        if let Some(prev) = self.shrink_measure_handle.take() {
            prev.cancel();
        }
        self.shrink_measure_stage = Some("Dosya inceleniyor...".to_string());
        self.shrink_measured = None;
        self.shrink_preview = None;
        self.shrink_preview_error = None;
        let opts = self.shrink_options.clone();
        let task = cx
            .background_executor()
            .spawn(async move { ProbeCache::load(&input).map(Arc::new) });
        cx.spawn(async move |this, cx| {
            let res = task.await;
            let _ = this.update(cx, |app, cx| {
                match res {
                    Ok(cache) => {
                        app.shrink_probe_cache = Some(Arc::clone(&cache));
                        app.shrink_measure_handle = Some(PreviewMeasureHandle::start(cache, opts));
                    }
                    Err(err) => {
                        app.shrink_probe_cache = None;
                        app.shrink_measure_stage = None;
                        app.shrink_preview_error = Some(err);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn refresh_shrink_preview(&mut self) {
        if let Some(prev) = self.shrink_measure_handle.take() {
            prev.cancel();
        }
        self.shrink_measured = None;
        if let Some(ref cache) = self.shrink_probe_cache {
            self.shrink_measure_stage = Some("Ölçüm hazırlanıyor...".to_string());
            self.shrink_preview_error = None;
            self.shrink_measure_handle = Some(PreviewMeasureHandle::start(
                Arc::clone(cache),
                self.shrink_options.clone(),
            ));
        }
    }

    pub(super) fn pick_shrink_output_dir(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Çıktı klasörünü seçin".into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await
                && let Some(dir) = paths.into_iter().next()
            {
                let _ = this.update(cx, |app, cx| {
                    app.shrink_options.output_dir = Some(dir);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub(super) fn run_manual_trim(
        &mut self,
        source: PathBuf,
        target_mb: f64,
        cx: &mut Context<Self>,
    ) {
        if let Some(prev) = self.manual_trim_cancel.take() {
            prev.cancel();
        }
        let cancel = Cancel::default();
        self.manual_trim_cancel = Some(cancel.clone());
        self.show_osd("Kayıpsız sondan kırpma başlatıldı...");
        cx.notify();
        let task = cx
            .background_executor()
            .spawn(async move { trim_output_manual(&source, target_mb, TrimSide::End, &cancel) });
        cx.spawn(async move |this, cx| {
            let res = task.await;
            let _ = this.update(cx, |app, cx| {
                app.manual_trim_cancel = None;
                match res {
                    Ok((out_path, mb)) => {
                        app.show_osd(format!(
                            "Kırpma tamamlandı: {:.2} MB ({})",
                            mb,
                            out_path
                                .file_name()
                                .and_then(|s| s.to_str())
                                .unwrap_or("çıktı")
                        ));
                    }
                    Err(err) => app.show_osd(format!("Kırpma başarısız: {err}")),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn cancel_manual_trim(&mut self, cx: &mut Context<Self>) {
        if let Some(cancel) = self.manual_trim_cancel.take() {
            cancel.cancel();
            self.show_osd("Kayıpsız kırpma iptal ediliyor...");
            cx.notify();
        }
    }

    pub(super) fn start_shrink(&mut self, cx: &mut Context<Self>) {
        if self.shrink_handle.as_ref().is_some_and(|h| h.snapshot().0) {
            return;
        }
        if self.shrink_queue.is_empty() {
            self.status_line = "Önce en az bir video dosyası ekleyin.".to_string();
            cx.notify();
            return;
        }
        if let Some(prev) = self.shrink_measure_handle.take() {
            prev.cancel();
            self.shrink_measure_stage = None;
        }
        self.shrink_last_outcome = None;
        self.shrink_last_progress = None;
        self.shrink_last_overshoot = None;
        self.shrink_last_items.clear();
        self.shrink_handle = Some(ShrinkBatchHandle::start(
            self.shrink_queue.clone(),
            self.shrink_options.clone(),
            self.shrink_measured.clone(),
        ));
        self.status_line = format!(
            "Toplu küçültme başlatıldı ({} dosya)...",
            self.shrink_queue.len()
        );
        cx.notify();
    }

    pub(super) fn cancel_shrink(&mut self, cx: &mut Context<Self>) {
        if let Some(handle) = &self.shrink_handle {
            handle.cancel();
            self.status_line = "Küçültme iptal ediliyor...".to_string();
            cx.notify();
        }
    }

    pub(super) fn open_compare_panel(
        &mut self,
        source_path: PathBuf,
        output_path: PathBuf,
        input_mb: f64,
        output_mb: f64,
        cx: &mut Context<Self>,
    ) {
        let engine = match MpvEngine::new_with_options(HardwareDecoding::No) {
            Ok(e) => e,
            Err(err) => {
                self.status_line = format!("Karşılaştırma motoru açılamadı: {err}");
                cx.notify();
                return;
            }
        };
        let target = output_path.to_string_lossy().to_string();
        if let Err(err) = engine.open_blocking(&target, Duration::from_secs(10)) {
            self.status_line = format!("Karşılaştırma dosyası açılamadı: {err}");
            cx.notify();
            return;
        }
        let _ = engine.pause();
        self.compare = Some(ComparisonState {
            engine,
            surface: PlayerSurfaceState::default(),
            source_path,
            output_path,
            input_mb,
            output_mb,
            showing_output: true,
            playing: false,
            seeking: false,
        });
        self.status_line = "Karşılaştırma hazır (A/B veya Tab ile değiştirin).".to_string();
        cx.notify();
    }

    pub(super) fn close_compare_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(mut cmp) = self.compare.take() {
            self.focus.release(SurfaceId::Comparison);
            let _ = cmp.engine.pause();
            cmp.surface.clear(window);
        }
        cx.notify();
    }

    pub(super) fn toggle_compare_play(&mut self, cx: &mut Context<Self>) {
        let Some(ref mut cmp) = self.compare else {
            return;
        };
        if cmp.playing {
            cmp.playing = false;
            self.focus.release(SurfaceId::Comparison);
            let _ = cmp.engine.pause();
        } else {
            let _ = self.focus.claim(SurfaceId::Comparison);
            self.player_playing = false;
            self.editor_playing = false;
            if let Some(main) = &self.mpv_engine {
                let _ = main.pause();
            }
            if let Err(err) = cmp.engine.play() {
                self.status_line = format!("Karşılaştırma oynatılamadı: {err}");
                cx.notify();
                return;
            }
            cmp.playing = true;
        }
        cx.notify();
    }

    pub(super) fn toggle_compare_source(&mut self, cx: &mut Context<Self>) {
        let Some(ref mut cmp) = self.compare else {
            return;
        };
        let pos = cmp.engine.position();
        let was_playing = cmp.playing;
        cmp.showing_output = !cmp.showing_output;
        let target = if cmp.showing_output {
            cmp.output_path.to_string_lossy().to_string()
        } else {
            cmp.source_path.to_string_lossy().to_string()
        };
        if let Err(err) = cmp.engine.open_blocking(&target, Duration::from_secs(10)) {
            self.status_line = format!("Karşılaştırma kaynağı açılamadı: {err}");
            cx.notify();
            return;
        }
        let _ = cmp.engine.seek(pos, SeekPrecision::Exact);
        if was_playing {
            let _ = cmp.engine.play();
        } else {
            let _ = cmp.engine.pause();
        }
        self.status_line = if cmp.showing_output {
            "Karşılaştırma: Çıktı (B)".to_string()
        } else {
            "Karşılaştırma: Kaynak (A)".to_string()
        };
        cx.notify();
    }

    pub(super) fn render_shrink_tab(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let pal = palette();
        let (running, _active_idx, items, progress, outcome, overshoot) =
            if let Some(handle) = &self.shrink_handle {
                let snap = handle.snapshot();
                self.shrink_last_items = snap.2.clone();
                self.shrink_last_progress = snap.3.clone();
                self.shrink_last_overshoot = snap.5.clone();
                if snap.4.is_some() {
                    self.shrink_last_outcome = snap.4.clone();
                }
                snap
            } else {
                (
                    false,
                    None,
                    self.shrink_last_items.clone(),
                    self.shrink_last_progress.clone(),
                    self.shrink_last_outcome.clone(),
                    self.shrink_last_overshoot.clone(),
                )
            };

        let mut target_row = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(px(tema::SPACE_2));
        for (preset, label) in [
            (8.0_f64, "8 MB"),
            (10.0, "10 MB Discord"),
            (16.0, "16 MB WhatsApp"),
            (25.0, "25 MB"),
            (50.0, "50 MB"),
            (100.0, "100 MB"),
        ] {
            let active = (self.shrink_options.target_mb - preset).abs() < 0.01;
            let id = SharedString::from(format!("shrink-preset-{preset:.0}"));
            target_row = target_row.child(
                div()
                    .id(id)
                    .cursor_pointer()
                    .px(px(tema::SPACE_3))
                    .py(px(tema::SPACE_1 + 2.0))
                    .rounded(px(tema::RADIUS))
                    .text_size(sp(tema::FONT_SIZE_1 - 1.0))
                    .bg(if active {
                        pal.renk_1.to_hsla()
                    } else {
                        pal.hover_overlay.to_hsla()
                    })
                    .text_color(if active {
                        pal.on_renk_1.to_hsla()
                    } else {
                        pal.text_body.to_hsla()
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !running {
                            this.shrink_options.target_mb = preset;
                            this.settings.shrink_target_mb = preset;
                            this.persist_settings();
                            this.refresh_shrink_preview();
                            cx.notify();
                        }
                    }))
                    .child(label),
            );
        }
        for (id, label, delta) in [
            ("shrink-dec-5", "−5", -5.0_f64),
            ("shrink-dec-1", "−1", -1.0_f64),
            ("shrink-inc-1", "+1", 1.0_f64),
            ("shrink-inc-5", "+5", 5.0_f64),
        ] {
            target_row = target_row.child(action_button(
                id,
                label,
                false,
                cx.listener(move |this, _, _, cx| {
                    if !running {
                        this.shrink_options.target_mb =
                            (this.shrink_options.target_mb + delta).clamp(1.0, 4096.0);
                        this.refresh_shrink_preview();
                        cx.notify();
                    }
                }),
            ));
        }

        let mut codec_row = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(px(tema::SPACE_2));
        for codec in ShrinkCodec::ALL {
            let active = self.shrink_options.codec == codec;
            let id = SharedString::from(format!("shrink-codec-{}", codec.label()));
            codec_row = codec_row.child(
                div()
                    .id(id)
                    .cursor_pointer()
                    .px(px(tema::SPACE_3))
                    .py(px(tema::SPACE_1 + 2.0))
                    .rounded(px(tema::RADIUS))
                    .text_size(sp(tema::FONT_SIZE_1 - 1.0))
                    .bg(if active {
                        pal.renk_1.to_hsla()
                    } else {
                        pal.hover_overlay.to_hsla()
                    })
                    .text_color(if active {
                        pal.on_renk_1.to_hsla()
                    } else {
                        pal.text_body.to_hsla()
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !running {
                            this.shrink_options.codec = codec;
                            this.settings.shrink_codec = format!("{codec:?}");
                            this.persist_settings();
                            this.refresh_shrink_preview();
                            cx.notify();
                        }
                    }))
                    .child(codec.label()),
            );
        }

        let o = &self.shrink_options;
        let opts_row = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .gap(px(tema::SPACE_1))
            .child(action_button(
                "opt-intent",
                match o.intent {
                    Intent::Sharing => "Amaç: Paylaşım",
                    Intent::Archive => "Amaç: Arşiv",
                    Intent::SocialMedia => "Amaç: Sosyal",
                },
                false,
                cx.listener(|this, _, _, cx| {
                    this.shrink_options.intent = match this.shrink_options.intent {
                        Intent::Sharing => Intent::Archive,
                        Intent::Archive => Intent::SocialMedia,
                        Intent::SocialMedia => Intent::Sharing,
                    };
                    this.refresh_shrink_preview();
                    cx.notify();
                }),
            ))
            .child(action_button(
                "opt-speed",
                match o.speed_mode {
                    SpeedMode::Quality => "Hız: Kalite",
                    SpeedMode::Fast => "Hız: Hızlı",
                },
                false,
                cx.listener(|this, _, _, cx| {
                    this.shrink_options.speed_mode = match this.shrink_options.speed_mode {
                        SpeedMode::Quality => SpeedMode::Fast,
                        SpeedMode::Fast => SpeedMode::Quality,
                    };
                    this.refresh_shrink_preview();
                    cx.notify();
                }),
            ))
            .child(action_button(
                "opt-encpath",
                match o.encoder_path {
                    EncoderPathOverride::Auto => "Yol: Oto",
                    EncoderPathOverride::Software => "Yol: Yazılım",
                    EncoderPathOverride::Hardware => "Yol: Donanım",
                },
                false,
                cx.listener(|this, _, _, cx| {
                    this.shrink_options.encoder_path = match this.shrink_options.encoder_path {
                        EncoderPathOverride::Auto => EncoderPathOverride::Software,
                        EncoderPathOverride::Software => EncoderPathOverride::Hardware,
                        EncoderPathOverride::Hardware => EncoderPathOverride::Auto,
                    };
                    this.refresh_shrink_preview();
                    cx.notify();
                }),
            ))
            .child(action_button(
                "opt-container",
                match o.container {
                    None => "Kap: Oto",
                    Some(OutputContainer::Mp4) => "Kap: MP4",
                    Some(OutputContainer::Mkv) => "Kap: MKV",
                    Some(OutputContainer::WebM) => "Kap: WebM",
                    Some(OutputContainer::Mov) => "Kap: MOV",
                },
                false,
                cx.listener(|this, _, _, cx| {
                    this.shrink_options.container = match this.shrink_options.container {
                        None => Some(OutputContainer::Mp4),
                        Some(OutputContainer::Mp4) => Some(OutputContainer::Mkv),
                        Some(OutputContainer::Mkv) => Some(OutputContainer::WebM),
                        Some(OutputContainer::WebM) => Some(OutputContainer::Mov),
                        Some(OutputContainer::Mov) => None,
                    };
                    this.refresh_shrink_preview();
                    cx.notify();
                }),
            ))
            .child(action_button(
                "opt-hdr",
                match o.hdr_policy {
                    HdrPolicy::Preserve => "HDR: Koru",
                    HdrPolicy::TonemapToSdr => "HDR: SDR",
                },
                false,
                cx.listener(|this, _, _, cx| {
                    this.shrink_options.hdr_policy = match this.shrink_options.hdr_policy {
                        HdrPolicy::Preserve => HdrPolicy::TonemapToSdr,
                        HdrPolicy::TonemapToSdr => HdrPolicy::Preserve,
                    };
                    this.refresh_shrink_preview();
                    cx.notify();
                }),
            ))
            .child(action_button(
                "opt-fill",
                match o.fill_policy {
                    FillPolicy::FillTarget => "Hedef: Doldur",
                    FillPolicy::QualityCeiling => "Hedef: Tavan",
                },
                false,
                cx.listener(|this, _, _, cx| {
                    this.shrink_options.fill_policy = match this.shrink_options.fill_policy {
                        FillPolicy::FillTarget => FillPolicy::QualityCeiling,
                        FillPolicy::QualityCeiling => FillPolicy::FillTarget,
                    };
                    this.refresh_shrink_preview();
                    cx.notify();
                }),
            ))
            .child(action_button(
                "opt-audio-ch",
                match o.audio_channels {
                    AudioChannelOverride::Auto => "Ses: Oto",
                    AudioChannelOverride::Stereo => "Ses: Stereo",
                    AudioChannelOverride::Mono => "Ses: Mono",
                    AudioChannelOverride::None => "Ses: Yok",
                    AudioChannelOverride::Source => "Ses: Kaynak",
                },
                false,
                cx.listener(|this, _, _, cx| {
                    this.shrink_options.audio_channels = match this.shrink_options.audio_channels {
                        AudioChannelOverride::Auto => AudioChannelOverride::Stereo,
                        AudioChannelOverride::Stereo => AudioChannelOverride::Mono,
                        AudioChannelOverride::Mono => AudioChannelOverride::None,
                        _ => AudioChannelOverride::Auto,
                    };
                    this.refresh_shrink_preview();
                    cx.notify();
                }),
            ))
            .child(action_button(
                "opt-res-drop",
                if o.allow_resolution_drop {
                    "Çözünürlük Düşür ✓"
                } else {
                    "Çözünürlük Sabit"
                },
                false,
                cx.listener(|this, _, _, cx| {
                    this.shrink_options.allow_resolution_drop =
                        !this.shrink_options.allow_resolution_drop;
                    this.refresh_shrink_preview();
                    cx.notify();
                }),
            ))
            .child(action_button(
                "opt-fps-drop",
                if o.allow_fps_drop {
                    "FPS Düşür ✓"
                } else {
                    "FPS Sabit"
                },
                false,
                cx.listener(|this, _, _, cx| {
                    this.shrink_options.allow_fps_drop = !this.shrink_options.allow_fps_drop;
                    this.refresh_shrink_preview();
                    cx.notify();
                }),
            ))
            .child(action_button(
                "opt-loudnorm",
                if o.audio_loudnorm {
                    "Ses Denge ✓"
                } else {
                    "Ses Denge"
                },
                false,
                cx.listener(|this, _, _, cx| {
                    this.shrink_options.audio_loudnorm = !this.shrink_options.audio_loudnorm;
                    this.refresh_shrink_preview();
                    cx.notify();
                }),
            ))
            .child(action_button(
                "opt-denoise",
                if o.audio_denoise {
                    "Gürültü Azalt ✓"
                } else {
                    "Gürültü Azalt"
                },
                false,
                cx.listener(|this, _, _, cx| {
                    this.shrink_options.audio_denoise = !this.shrink_options.audio_denoise;
                    this.refresh_shrink_preview();
                    cx.notify();
                }),
            ))
            .child(action_button(
                "opt-meta",
                if o.drop_metadata {
                    "Üstveri Sil ✓"
                } else {
                    "Üstveri Koru"
                },
                false,
                cx.listener(|this, _, _, cx| {
                    this.shrink_options.drop_metadata = !this.shrink_options.drop_metadata;
                    this.refresh_shrink_preview();
                    cx.notify();
                }),
            ));

        let filters_row = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .gap(px(tema::SPACE_1))
            .child(action_button(
                "flt-transpose",
                match o.transpose {
                    TransposeMode::None => "Döndür: Yok",
                    TransposeMode::Clockwise => "Döndür: 90° Sağ",
                    TransposeMode::CounterClockwise => "Döndür: 90° Sol",
                    TransposeMode::UpsideDown => "Döndür: 180°",
                    TransposeMode::FlipHorizontal => "Döndür: Yatay Ayna",
                    TransposeMode::FlipVertical => "Döndür: Dikey Ayna",
                },
                false,
                cx.listener(|this, _, _, cx| {
                    this.shrink_options.transpose = match this.shrink_options.transpose {
                        TransposeMode::None => TransposeMode::Clockwise,
                        TransposeMode::Clockwise => TransposeMode::CounterClockwise,
                        TransposeMode::CounterClockwise => TransposeMode::UpsideDown,
                        TransposeMode::UpsideDown => TransposeMode::FlipHorizontal,
                        TransposeMode::FlipHorizontal => TransposeMode::FlipVertical,
                        TransposeMode::FlipVertical => TransposeMode::None,
                    };
                    this.refresh_shrink_preview();
                    cx.notify();
                }),
            ))
            .child(action_button(
                "flt-denoise",
                match o.denoise {
                    DenoiseFilter::Off => "Gürültü: Yok",
                    DenoiseFilter::Hqdn3d => "Gürültü: Hızlı",
                    DenoiseFilter::NlMeans => "Gürültü: NLMeans",
                },
                false,
                cx.listener(|this, _, _, cx| {
                    this.shrink_options.denoise = match this.shrink_options.denoise {
                        DenoiseFilter::Off => DenoiseFilter::Hqdn3d,
                        DenoiseFilter::Hqdn3d => DenoiseFilter::NlMeans,
                        DenoiseFilter::NlMeans => DenoiseFilter::Off,
                    };
                    this.refresh_shrink_preview();
                    cx.notify();
                }),
            ))
            .child(action_button(
                "flt-sharpen",
                match o.sharpen {
                    SharpenMode::Off => "Keskinlik: Yok",
                    SharpenMode::Light => "Keskinlik: Hafif",
                    SharpenMode::Medium => "Keskinlik: Orta",
                    SharpenMode::Strong => "Keskinlik: Güçlü",
                },
                false,
                cx.listener(|this, _, _, cx| {
                    this.shrink_options.sharpen = match this.shrink_options.sharpen {
                        SharpenMode::Off => SharpenMode::Light,
                        SharpenMode::Light => SharpenMode::Medium,
                        SharpenMode::Medium => SharpenMode::Strong,
                        SharpenMode::Strong => SharpenMode::Off,
                    };
                    this.refresh_shrink_preview();
                    cx.notify();
                }),
            ))
            .child(action_button(
                "flt-deint",
                match o.deinterlace {
                    DeinterlaceMode::Auto => "Tarama Çöz: Oto",
                    DeinterlaceMode::Off => "Tarama Çöz: Yok",
                    DeinterlaceMode::On => "Tarama Çöz: Açık",
                },
                false,
                cx.listener(|this, _, _, cx| {
                    this.shrink_options.deinterlace = match this.shrink_options.deinterlace {
                        DeinterlaceMode::Auto => DeinterlaceMode::On,
                        DeinterlaceMode::On => DeinterlaceMode::Off,
                        DeinterlaceMode::Off => DeinterlaceMode::Auto,
                    };
                    this.refresh_shrink_preview();
                    cx.notify();
                }),
            ))
            .child(action_button(
                "flt-gray",
                if o.grayscale {
                    "Siyah-Beyaz ✓"
                } else {
                    "Siyah-Beyaz"
                },
                false,
                cx.listener(|this, _, _, cx| {
                    this.shrink_options.grayscale = !this.shrink_options.grayscale;
                    this.refresh_shrink_preview();
                    cx.notify();
                }),
            ))
            .child(action_button(
                "flt-ab-trim",
                "Oynatıcı A-B Aralığını Al",
                false,
                cx.listener(|this, _, _, cx| {
                    if let (Some(a), Some(b)) = (this.ab_loop_a, this.ab_loop_b)
                        && b > a + 0.1
                    {
                        this.shrink_options.trim_start_sec = Some(a);
                        this.shrink_options.trim_end_sec = Some(b);
                        this.refresh_shrink_preview();
                        this.show_osd(format!(
                            "Kırpma aralığı alındı: {} – {}",
                            format_seconds(a),
                            format_seconds(b)
                        ));
                    } else {
                        this.show_osd("Önce Oynatıcıda L tuşuyla A ve B noktalarını işaretleyin.");
                    }
                    cx.notify();
                }),
            ))
            .children(
                (o.trim_start_sec.is_some() || o.trim_end_sec.is_some()).then(|| {
                    action_button(
                        "flt-ab-clear",
                        "Kırpmayı Temizle",
                        false,
                        cx.listener(|this, _, _, cx| {
                            this.shrink_options.trim_start_sec = None;
                            this.shrink_options.trim_end_sec = None;
                            this.refresh_shrink_preview();
                            cx.notify();
                        }),
                    )
                }),
            )
            .child(action_button(
                "flt-measure",
                if o.measure {
                    "Ölçüm: Açık ✓"
                } else {
                    "Ölçüm: Hızlı"
                },
                false,
                cx.listener(|this, _, _, cx| {
                    this.shrink_options.measure = !this.shrink_options.measure;
                    this.refresh_shrink_preview();
                    cx.notify();
                }),
            ))
            .child(action_button(
                "flt-resolve",
                if o.auto_resolve_filters {
                    "Oto Süzgeç ✓"
                } else {
                    "Oto Süzgeç"
                },
                false,
                cx.listener(|this, _, _, cx| {
                    this.shrink_options.auto_resolve_filters =
                        !this.shrink_options.auto_resolve_filters;
                    this.refresh_shrink_preview();
                    cx.notify();
                }),
            ))
            .child(action_button(
                "flt-autocrop",
                match o.auto_crop {
                    None => "Siyah Kenar: Yok",
                    Some(ShrinkCropMode::Auto) => "Siyah Kenar: Oto",
                    Some(ShrinkCropMode::Conservative) => "Siyah Kenar: Temkinli",
                },
                false,
                cx.listener(|this, _, _, cx| {
                    this.shrink_options.auto_crop = match this.shrink_options.auto_crop {
                        None => Some(ShrinkCropMode::Auto),
                        Some(ShrinkCropMode::Auto) => Some(ShrinkCropMode::Conservative),
                        Some(ShrinkCropMode::Conservative) => None,
                    };
                    this.refresh_shrink_preview();
                    cx.notify();
                }),
            ))
            .child(action_button(
                "flt-priority",
                match o.priority {
                    EncodePriority::Normal => "Öncelik: Normal",
                    EncodePriority::BelowNormal => "Öncelik: Düşük",
                    EncodePriority::Low => "Öncelik: Çok Düşük",
                    EncodePriority::AboveNormal => "Öncelik: Yüksek",
                },
                false,
                cx.listener(|this, _, _, cx| {
                    this.shrink_options.priority = match this.shrink_options.priority {
                        EncodePriority::Normal => EncodePriority::BelowNormal,
                        EncodePriority::BelowNormal => EncodePriority::Low,
                        EncodePriority::Low => EncodePriority::AboveNormal,
                        EncodePriority::AboveNormal => EncodePriority::Normal,
                    };
                    this.refresh_shrink_preview();
                    cx.notify();
                }),
            ))
            .child(action_button(
                "flt-outdir",
                if o.output_dir.is_some() {
                    "Çıktı: Özel Klasör"
                } else {
                    "Çıktı: Kaynak Yanı"
                },
                false,
                cx.listener(|this, _, _, cx| this.pick_shrink_output_dir(cx)),
            ))
            .children(o.output_dir.is_some().then(|| {
                action_button(
                    "flt-outdir-reset",
                    "Klasörü Sıfırla",
                    false,
                    cx.listener(|this, _, _, cx| {
                        this.shrink_options.output_dir = None;
                        cx.notify();
                    }),
                )
            }));

        let preview_block = if let Some(ref stage) = self.shrink_measure_stage {
            Some(
                div()
                    .p(px(tema::SPACE_2))
                    .rounded(px(tema::RADIUS))
                    .bg(pal.surface.to_hsla())
                    .border_1()
                    .border_color(pal.border_decorative.to_hsla())
                    .flex()
                    .flex_row()
                    .justify_between()
                    .items_center()
                    .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                    .text_color(pal.renk_1.to_hsla())
                    .child(SharedString::from(format!("Ölçüm sürüyor: {stage}")))
                    .child(action_button(
                        "btn-measure-cancel",
                        "Ölçümü İptal Et",
                        false,
                        cx.listener(|this, _, _, cx| {
                            if let Some(h) = this.shrink_measure_handle.take() {
                                h.cancel();
                            }
                            this.shrink_measure_stage = None;
                            cx.notify();
                        }),
                    )),
            )
        } else if let Some(ref pv) = self.shrink_preview {
            let measure_tag = if pv.measured {
                if pv.calibrated {
                    format!("Ölçülmüş · {} sahne", pv.scene_count)
                } else {
                    format!("Örneklenmiş · {} sahne", pv.scene_count)
                }
            } else {
                "Hızlı tahmin".to_string()
            };
            let mut box_el = div()
                .p(px(tema::SPACE_2))
                .rounded(px(tema::RADIUS))
                .bg(pal.surface.to_hsla())
                .border_1()
                .border_color(pal.border_decorative.to_hsla())
                .flex()
                .flex_col()
                .gap(px(tema::SPACE_1))
                .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                .text_color(pal.text_body.to_hsla())
                .child(SharedString::from(format!(
                    "Canlı Plan ({} · {measure_tag})  ·  {} {}×{} {:.1} fps / {} ({:.2} MB) → {} [{}] {}×{} {:.1} fps · {} kb/s video · {} kb/s ses · tahmini kalite {:.0}",
                    pv.regime_label,
                    pv.source_codec,
                    pv.source_width,
                    pv.source_height,
                    pv.source_fps,
                    format_seconds(pv.source_duration),
                    pv.source_mb,
                    pv.plan_codec,
                    pv.plan_mode,
                    pv.plan_width,
                    pv.plan_height,
                    pv.plan_fps,
                    pv.video_bitrate_k,
                    pv.audio_bitrate_k,
                    pv.predicted_quality,
                )));
            if let Some(crop) = pv.detected_crop {
                box_el = box_el.child(
                    div()
                        .text_color(pal.renk_1.to_hsla())
                        .child(SharedString::from(format!("• Siyah kenar kırpma: {crop}"))),
                );
            }
            if let (Some(a), Some(b)) = (o.trim_start_sec, o.trim_end_sec) {
                box_el = box_el.child(div().text_color(pal.renk_1.to_hsla()).child(
                    SharedString::from(format!(
                        "• Kırpma: {} – {}",
                        format_seconds(a),
                        format_seconds(b)
                    )),
                ));
            }
            for note in &pv.advice_notes {
                box_el = box_el.child(
                    div()
                        .text_color(pal.text_muted.to_hsla())
                        .child(SharedString::from(format!("• {note}"))),
                );
            }
            Some(box_el)
        } else {
            self.shrink_preview_error.as_ref().map(|err| {
                div()
                    .p(px(tema::SPACE_2))
                    .rounded(px(tema::RADIUS))
                    .bg(pal.surface.to_hsla())
                    .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                    .text_color(pal.danger_text.to_hsla())
                    .child(SharedString::from(format!("Plan hatası: {err}")))
            })
        };

        let mut queue_block = div().flex().flex_col().gap(px(tema::SPACE_1));
        if self.shrink_queue.is_empty() {
            queue_block = queue_block.child(
                div()
                    .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                    .text_color(pal.text_muted.to_hsla())
                    .child("Henüz dosya eklenmedi. Seçin veya buraya sürükleyin (çoklu seçim desteklenir)."),
            );
        } else if !items.is_empty() {
            for (idx, it) in items.iter().enumerate() {
                let fname = it
                    .input_path
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("dosya");
                let text = if let Some(ref _out) = it.output_path {
                    format!(
                        "{} — {} ({:.2} MB → {:.2} MB)",
                        fname,
                        it.status.label(),
                        it.input_mb,
                        it.output_mb
                    )
                } else {
                    format!("{} — {} ({:.2} MB)", fname, it.status.label(), it.input_mb)
                };
                let mut row = div()
                    .p(px(tema::SPACE_2))
                    .rounded(px(tema::RADIUS))
                    .bg(pal.surface.to_hsla())
                    .flex()
                    .flex_row()
                    .justify_between()
                    .items_center()
                    .gap(px(tema::SPACE_2))
                    .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                    .text_color(pal.text_body.to_hsla())
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .child(SharedString::from(text)),
                    );
                if let Some(out_path) = it.output_path.clone() {
                    let src_path = it.input_path.clone();
                    let p_open = out_path.clone();
                    let p_reveal = out_path.clone();
                    let in_mb = it.input_mb;
                    let out_mb = it.output_mb;
                    row = row
                        .child(action_button(
                            if idx == 0 { "q-open-0" } else { "q-open-n" },
                            "Oynat",
                            false,
                            cx.listener(move |this, _, _, cx| {
                                this.pause_compare_internal();
                                this.open_media_path(p_open.clone(), true, cx);
                            }),
                        ))
                        .child(action_button(
                            if idx == 0 { "q-cmp-0" } else { "q-cmp-n" },
                            "A/B",
                            false,
                            cx.listener(move |this, _, _, cx| {
                                this.open_compare_panel(
                                    src_path.clone(),
                                    out_path.clone(),
                                    in_mb,
                                    out_mb,
                                    cx,
                                );
                            }),
                        ))
                        .child(action_button(
                            if idx == 0 { "q-rev-0" } else { "q-rev-n" },
                            "Klasörde",
                            false,
                            cx.listener(move |this, _, _, _cx| {
                                this.reveal_in_folder(&p_reveal);
                            }),
                        ));
                }
                queue_block = queue_block.child(row);
            }
        } else {
            for (idx, p) in self.shrink_queue.iter().enumerate() {
                let name = p
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("dosya")
                    .to_string();
                let mb = std::fs::metadata(p)
                    .map(|m| m.len() as f64 / (1024.0 * 1024.0))
                    .unwrap_or(0.0);
                queue_block = queue_block.child(
                    div()
                        .p(px(tema::SPACE_2))
                        .rounded(px(tema::RADIUS))
                        .bg(pal.surface.to_hsla())
                        .flex()
                        .flex_row()
                        .justify_between()
                        .items_center()
                        .gap(px(tema::SPACE_2))
                        .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                        .text_color(pal.text_body.to_hsla())
                        .child(SharedString::from(format!(
                            "{name} ({mb:.2} MB) — Bekliyor"
                        )))
                        .child(
                            div()
                                .id(SharedString::from(format!("shrink-rm-{idx}")))
                                .cursor_pointer()
                                .px(px(tema::SPACE_2))
                                .text_color(pal.text_muted.to_hsla())
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if idx < this.shrink_queue.len() {
                                        this.shrink_queue.remove(idx);
                                        if this.shrink_queue.is_empty() {
                                            this.shrink_probe_cache = None;
                                            this.shrink_preview = None;
                                            this.shrink_preview_error = None;
                                        }
                                        cx.notify();
                                    }
                                }))
                                .child("×"),
                        ),
                );
            }
        }

        let progress_block = progress.map(|p| {
            let pct = (p.fraction * 100.0).clamp(0.0, 100.0);
            let rem = p
                .remaining
                .map(|r| format!(" · kalan {} sn", r.as_secs()))
                .unwrap_or_default();
            let size_text = if p.output_mb > 0.0 {
                format!(" · {:.2} MB", p.output_mb)
            } else {
                String::new()
            };
            div()
                .p(px(tema::SPACE_3))
                .rounded(px(tema::RADIUS))
                .bg(pal.surface.to_hsla())
                .border_1()
                .border_color(pal.border_decorative.to_hsla())
                .flex()
                .flex_col()
                .gap(px(tema::SPACE_2))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .justify_between()
                        .text_size(sp(tema::FONT_SIZE_1 - 1.0))
                        .child(
                            div()
                                .text_color(pal.text_body.to_hsla())
                                .child(SharedString::from(p.stage)),
                        )
                        .child(
                            div()
                                .text_color(pal.renk_1.to_hsla())
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(SharedString::from(format!("%{pct:.0}{size_text}{rem}"))),
                        ),
                )
                .child(
                    div()
                        .w_full()
                        .h(px(8.0))
                        .rounded(px(4.0))
                        .bg(pal.border_decorative.to_hsla())
                        .child(
                            div()
                                .h_full()
                                .w(gpui::relative(p.fraction.clamp(0.0, 1.0) as f32))
                                .rounded(px(4.0))
                                .bg(pal.renk_1.to_hsla()),
                        ),
                )
        });

        let overshoot_block = overshoot.map(|ov| {
            let mut btns = div().flex().flex_row().flex_wrap().gap(px(tema::SPACE_2));
            if ov.can_retry {
                btns = btns.child(action_button(
                    "ov-retry",
                    "Yeniden Kodla",
                    true,
                    cx.listener(|this, _, _, cx| {
                        if let Some(h) = &this.shrink_handle {
                            h.respond_overshoot(OvershootChoice::Retry);
                        }
                        cx.notify();
                    }),
                ));
            }
            for (i, tp) in ov.trims.iter().enumerate() {
                let side = tp.side;
                let lbl = match side {
                    TrimSide::End => format!("Sondan Kırp ({})", format_seconds(tp.kept_seconds())),
                    TrimSide::Start => {
                        format!("Baştan Kırp ({})", format_seconds(tp.kept_seconds()))
                    }
                    TrimSide::Both => {
                        format!("İki Uçtan Kırp ({})", format_seconds(tp.kept_seconds()))
                    }
                };
                btns = btns.child(
                    div()
                        .id(SharedString::from(format!("ov-trim-{i}")))
                        .cursor_pointer()
                        .px(px(tema::SPACE_3))
                        .py(px(tema::SPACE_1 + 2.0))
                        .rounded(px(tema::RADIUS))
                        .bg(pal.hover_overlay.to_hsla())
                        .border_1()
                        .border_color(pal.warning_border.to_hsla())
                        .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                        .text_color(pal.text_body.to_hsla())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(h) = &this.shrink_handle {
                                h.respond_overshoot(OvershootChoice::Trim(side));
                            }
                            cx.notify();
                        }))
                        .child(SharedString::from(lbl)),
                );
            }
            btns = btns
                .child(action_button(
                    "ov-accept",
                    "Büyük Çıktıyı Kabul Et",
                    false,
                    cx.listener(|this, _, _, cx| {
                        if let Some(h) = &this.shrink_handle {
                            h.respond_overshoot(OvershootChoice::AcceptLarger);
                        }
                        cx.notify();
                    }),
                ))
                .child(action_button(
                    "ov-leave",
                    "Bırak",
                    false,
                    cx.listener(|this, _, _, cx| {
                        if let Some(h) = &this.shrink_handle {
                            h.respond_overshoot(OvershootChoice::Leave);
                        }
                        cx.notify();
                    }),
                ));

            div()
                .p(px(tema::SPACE_3))
                .rounded(px(tema::RADIUS))
                .bg(pal.surface.to_hsla())
                .border_1()
                .border_color(pal.warning_border.to_hsla())
                .flex()
                .flex_col()
                .gap(px(tema::SPACE_2))
                .child(
                    div()
                        .text_size(sp(tema::FONT_SIZE_1 - 1.0))
                        .text_color(pal.warning.to_hsla())
                        .child(SharedString::from(format!(
                            "Hedef aşıldı ({} · deneme {}/{}): {:.2} MB çıktı, hedef {:.2} MB. Nasıl devam edilsin?",
                            ov.file_name, ov.attempt, ov.max_attempts, ov.actual_mb, ov.target_mb
                        ))),
                )
                .child(btns)
        });

        let outcome_block = outcome
            .filter(|res| !matches!(res.status, ShrinkStatus::Pending | ShrinkStatus::Running))
            .map(|res| {
                let summary = if let Some(path) = &res.output_path {
                    format!(
                        "{}: {:.2} MB → {:.2} MB (hedef {:.1} MB)\nÇıktı: {}",
                        res.status.label(),
                        res.input_mb,
                        res.output_mb,
                        res.target_mb,
                        path.display()
                    )
                } else {
                    format!(
                        "{}: {}",
                        res.status.label(),
                        res.message.as_deref().unwrap_or("")
                    )
                };
                let mut box_el = div()
                    .p(px(tema::SPACE_3))
                    .rounded(px(tema::RADIUS))
                    .bg(pal.surface.to_hsla())
                    .border_1()
                    .border_color(pal.border_default.to_hsla())
                    .flex()
                    .flex_col()
                    .gap(px(tema::SPACE_2))
                    .text_size(sp(tema::FONT_SIZE_1 - 1.0))
                    .text_color(pal.text_body.to_hsla())
                    .child(SharedString::from(summary));

                if let Some(out_path) = res.output_path.clone() {
                    let src_path = res.input_path.clone();
                    let p_open = out_path.clone();
                    let p_cmp = out_path.clone();
                    let p_trim = out_path;
                    let target_mb = res.target_mb;
                    let show_trim = res.status == ShrinkStatus::CeilingExceeded;
                    let in_mb = res.input_mb;
                    let out_mb = res.output_mb;
                    let mut action_row = div()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .gap(px(tema::SPACE_2))
                        .child(action_button(
                            "btn-shrink-open-player",
                            "Çıktıyı Oynatıcıda Aç",
                            false,
                            cx.listener(move |this, _, _, cx| {
                                this.pause_compare_internal();
                                this.open_media_path(p_open.clone(), true, cx);
                            }),
                        ))
                        .child(action_button(
                            "btn-shrink-compare",
                            "Kaynak ↔ Çıktı Karşılaştır (A/B)",
                            true,
                            cx.listener(move |this, _, _, cx| {
                                this.open_compare_panel(
                                    src_path.clone(),
                                    p_cmp.clone(),
                                    in_mb,
                                    out_mb,
                                    cx,
                                );
                            }),
                        ));
                    if show_trim {
                        if self.manual_trim_cancel.is_some() {
                            action_row = action_row.child(action_button(
                                "btn-shrink-trim-cancel",
                                "Kırpmayı İptal Et",
                                true,
                                cx.listener(|this, _, _, cx| this.cancel_manual_trim(cx)),
                            ));
                        } else {
                            action_row = action_row.child(action_button(
                                "btn-shrink-manual-trim",
                                "Sondan Kayıpsız Kırp",
                                false,
                                cx.listener(move |this, _, _, cx| {
                                    this.run_manual_trim(p_trim.clone(), target_mb, cx);
                                }),
                            ));
                        }
                    }
                    box_el = box_el.child(action_row);
                }
                box_el
            });

        let mut card = div()
            .w_full()
            .max_w(px(860.0))
            .p(px(tema::SPACE_4))
            .rounded(px(tema::RADIUS))
            .bg(pal.panel.to_hsla())
            .border_1()
            .border_color(pal.border_default.to_hsla())
            .flex()
            .flex_col()
            .gap(px(tema::SPACE_2))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .justify_between()
                    .items_center()
                    .child(
                        div()
                            .text_size(sp(tema::FONT_SIZE_3))
                            .font_weight(FontWeight::BOLD)
                            .text_color(pal.renk_1.to_hsla())
                            .child("Videoyu Hedef Boyuta Küçült"),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .gap(px(tema::SPACE_2))
                            .child(action_button(
                                "btn-shrink-pick",
                                "Dosya Ekle",
                                false,
                                cx.listener(|this, _, _, cx| {
                                    if !this.shrink_handle.as_ref().is_some_and(|h| h.snapshot().0)
                                    {
                                        this.open_shrink_dialog(cx);
                                    }
                                }),
                            ))
                            .child(action_button(
                                "btn-shrink-clear",
                                "Kuyruğu Temizle",
                                false,
                                cx.listener(|this, _, _, cx| {
                                    if !this.shrink_handle.as_ref().is_some_and(|h| h.snapshot().0)
                                    {
                                        this.shrink_queue.clear();
                                        this.shrink_last_items.clear();
                                        this.shrink_probe_cache = None;
                                        this.shrink_preview = None;
                                        this.shrink_preview_error = None;
                                        this.shrink_last_outcome = None;
                                        cx.notify();
                                    }
                                }),
                            )),
                    ),
            )
            .child(queue_block)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(tema::SPACE_1))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(tema::SPACE_2))
                            .child(
                                div()
                                    .text_size(sp(tema::FONT_SIZE_1 - 1.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(pal.text_label.to_hsla())
                                    .child(SharedString::from(format!(
                                        "Hedef Boyut: {:.1} MB",
                                        self.shrink_options.target_mb
                                    ))),
                            )
                            .child(
                                div()
                                    .id("shrink-size-input")
                                    .role(Role::TextInput)
                                    .aria_label("Hedef boyut girişi")
                                    .cursor_pointer()
                                    .px(px(tema::SPACE_2))
                                    .py(px(tema::SPACE_1 * 0.5))
                                    .rounded(px(tema::RADIUS))
                                    .bg(pal.surface.to_hsla())
                                    .border_1()
                                    .border_color(if self.shrink_size_editing {
                                        pal.renk_1.to_hsla()
                                    } else {
                                        pal.border_decorative.to_hsla()
                                    })
                                    .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                                    .text_color(pal.text_body.to_hsla())
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.shrink_size_editing = true;
                                        this.shrink_size_text =
                                            format!("{:.0}", this.shrink_options.target_mb);
                                        cx.notify();
                                    }))
                                    .child(SharedString::from(if self.shrink_size_editing {
                                        format!("{}|", self.shrink_size_text)
                                    } else {
                                        "Yazarak gir (örn. 25, 1.5GB)".to_string()
                                    })),
                            ),
                    )
                    .child(target_row),
            )
            .child(codec_row)
            .child(opts_row)
            .child(filters_row);

        if let Some(block) = preview_block {
            card = card.child(block);
        }

        card = card.child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(tema::SPACE_2))
                .child(action_button(
                    "btn-shrink-start",
                    if running {
                        "Çalışıyor..."
                    } else {
                        "Küçültmeyi Başlat"
                    },
                    true,
                    cx.listener(|this, _, _, cx| this.start_shrink(cx)),
                ))
                .child(action_button(
                    "btn-shrink-cancel",
                    "İptal Et",
                    false,
                    cx.listener(|this, _, _, cx| this.cancel_shrink(cx)),
                )),
        );

        if let Some(block) = progress_block {
            card = card.child(block);
        }
        if let Some(block) = overshoot_block {
            card = card.child(block);
        }
        if let Some(block) = outcome_block {
            card = card.child(block);
        }

        if let Some(ref cmp) = self.compare {
            let pct_delta = if cmp.input_mb > 0.0 {
                ((cmp.output_mb - cmp.input_mb) / cmp.input_mb) * 100.0
            } else {
                0.0
            };
            let pos = cmp.engine.position();
            let dur = cmp.engine.duration();
            let ratio = if dur > 0.0 {
                (pos / dur).clamp(0.0, 1.0) as f32
            } else {
                0.0
            };
            let preview = if let Some(ref frame_img) = cmp.surface.current_image {
                img(ImageSource::Render(Arc::clone(frame_img)))
                    .size_full()
                    .object_fit(ObjectFit::Contain)
                    .into_any_element()
            } else {
                div()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(pal.text_muted.to_hsla())
                    .child("Kare bekleniyor...")
                    .into_any_element()
            };
            let compare_panel = div()
                .w_full()
                .max_w(px(860.0))
                .p(px(tema::SPACE_3))
                .rounded(px(tema::RADIUS))
                .bg(pal.panel.to_hsla())
                .border_1()
                .border_color(pal.border_default.to_hsla())
                .flex()
                .flex_col()
                .gap(px(tema::SPACE_2))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .justify_between()
                        .items_center()
                        .child(
                            div()
                                .text_size(sp(tema::FONT_SIZE_1 - 1.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(pal.renk_1.to_hsla())
                                .child(SharedString::from(format!(
                                    "{}  ·  {:.2} MB → {:.2} MB ({pct_delta:+.1}%)",
                                    if cmp.showing_output {
                                        "ÇIKTI (B)"
                                    } else {
                                        "KAYNAK (A)"
                                    },
                                    cmp.input_mb,
                                    cmp.output_mb
                                ))),
                        )
                        .child(action_button(
                            "btn-cmp-close",
                            "Karşılaştırmayı Kapat",
                            false,
                            cx.listener(|this, _, window, cx| this.close_compare_panel(window, cx)),
                        )),
                )
                .child(
                    div()
                        .w_full()
                        .h(px(260.0))
                        .rounded(px(tema::RADIUS))
                        .bg(pal.app_bg.to_hsla())
                        .overflow_hidden()
                        .child(preview),
                )
                .child(
                    div()
                        .id("cmp-seek-track")
                        .role(Role::Slider)
                        .aria_label("Karşılaştırma konumu")
                        .aria_numeric_value(pos)
                        .cursor_pointer()
                        .w_full()
                        .h(px(tema::SPACE_3))
                        .flex()
                        .items_center()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, ev: &MouseDownEvent, window, cx| {
                                if let Some(ref mut cmp) = this.compare {
                                    cmp.seeking = true;
                                    let w = (f32::from(window.viewport_size().width) - 64.0)
                                        .clamp(1.0, 836.0);
                                    let left = ((f32::from(window.viewport_size().width) - w)
                                        * 0.5)
                                        .max(0.0);
                                    let frac =
                                        ((f32::from(ev.position.x) - left) / w).clamp(0.0, 1.0);
                                    let target = frac as f64 * cmp.engine.duration();
                                    let _ = cmp.engine.seek(target, SeekPrecision::Keyframe);
                                    cx.notify();
                                }
                            }),
                        )
                        .child(
                            div()
                                .w_full()
                                .h(px(6.0))
                                .rounded(px(3.0))
                                .bg(pal.border_decorative.to_hsla())
                                .child(
                                    div()
                                        .h_full()
                                        .w(gpui::relative(ratio))
                                        .rounded(px(3.0))
                                        .bg(pal.renk_1.to_hsla()),
                                ),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(tema::SPACE_2))
                                .child(action_button(
                                    "btn-cmp-play",
                                    if cmp.playing { "Duraklat" } else { "Oynat" },
                                    true,
                                    cx.listener(|this, _, _, cx| this.toggle_compare_play(cx)),
                                ))
                                .child(action_button_aria(
                                    "btn-cmp-step-back",
                                    "◀|",
                                    "Karşılaştırmada bir kare geri",
                                    false,
                                    cx.listener(|this, _, _, _cx| {
                                        if let Some(ref cmp) = this.compare {
                                            let _ = cmp.engine.step_frame(true);
                                        }
                                    }),
                                ))
                                .child(action_button_aria(
                                    "btn-cmp-step-fwd",
                                    "|▶",
                                    "Karşılaştırmada bir kare ileri",
                                    false,
                                    cx.listener(|this, _, _, _cx| {
                                        if let Some(ref cmp) = this.compare {
                                            let _ = cmp.engine.step_frame(false);
                                        }
                                    }),
                                ))
                                .child(action_button(
                                    "btn-cmp-toggle",
                                    if cmp.showing_output {
                                        "Kaynağı Göster (A)"
                                    } else {
                                        "Çıktıyı Göster (B)"
                                    },
                                    false,
                                    cx.listener(|this, _, _, cx| this.toggle_compare_source(cx)),
                                )),
                        )
                        .child(
                            div()
                                .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                                .text_color(pal.text_muted.to_hsla())
                                .child(SharedString::from(format!(
                                    "{} / {}",
                                    format_seconds(pos),
                                    format_seconds(dur)
                                ))),
                        ),
                );

            return div()
                .id("shrink-surface")
                .flex_1()
                .p(px(tema::SPACE_4))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(tema::SPACE_3))
                .child(compare_panel)
                .child(card)
                .into_any_element();
        }

        div()
            .id("shrink-surface")
            .flex_1()
            .p(px(tema::SPACE_4))
            .flex()
            .items_center()
            .justify_center()
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _window, cx| {
                if !this.shrink_handle.as_ref().is_some_and(|h| h.snapshot().0) {
                    let expanded = collect_media_paths(paths.paths());
                    if !expanded.is_empty() {
                        this.add_shrink_files(expanded, cx);
                    }
                }
            }))
            .child(card)
            .into_any_element()
    }
}
