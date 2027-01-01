use super::*;

impl VidShrinkApp {
    pub(super) fn apply_active_theme(&self, window: &Window) {
        if self.bench.is_some() {
            return;
        }
        let sys_light = match window.appearance() {
            WindowAppearance::Light | WindowAppearance::VibrantLight => Some(true),
            WindowAppearance::Dark | WindowAppearance::VibrantDark => Some(false),
        };
        let picked = pick_palette_name(
            &self.settings.theme_name,
            self.settings.theme_chosen_by_user,
            self.settings.theme_follow_system,
            sys_light,
            system_high_contrast(),
        );
        use_palette(picked);
    }

    pub(super) fn toggle_media_controls(&mut self, cx: &mut Context<Self>) {
        self.settings.media_controls = !self.settings.media_controls;
        self.persist_settings();
        if self.settings.media_controls {
            if self.mpris_bridge.is_none() {
                let mpris_env = std::env::var(MPRIS_ENV).ok();
                if should_start_mpris(self.bench.is_some(), true, mpris_env.as_deref()) {
                    let secondary = self
                        .instance_bridge
                        .as_ref()
                        .is_some_and(InstanceBridge::is_extra_window);
                    self.mpris_bridge = MprisBridge::start(secondary);
                }
            }
        } else if let Some(mut mpris) = self.mpris_bridge.take() {
            mpris.shutdown();
        }
        self.show_osd(if self.settings.media_controls {
            crate::i18n::tr("rust.ui.settings.t308")
        } else {
            crate::i18n::tr("rust.ui.settings.t309")
        });
        cx.notify();
    }

    pub(super) fn toggle_auto_resume(&mut self, cx: &mut Context<Self>) {
        self.settings.auto_resume = !self.settings.auto_resume;
        self.persist_settings();
        self.show_osd(if self.settings.auto_resume {
            crate::i18n::tr("rust.ui.settings.t310")
        } else {
            crate::i18n::tr("rust.ui.settings.t311")
        });
        cx.notify();
    }

    pub(super) fn set_ui_scale(&mut self, scale: f32, cx: &mut Context<Self>) {
        let clamped = scale.clamp(0.85, 2.00);
        self.settings.ui_scale = clamped;
        recorder_windows::set_shared_ui_scale(clamped);
        self.persist_settings();
        self.show_osd(crate::i18n::tr_fmt(
            "rust.ui.settings.t306",
            &[&format!("{:.0}", clamped * 100.0)],
        ));
        cx.notify();
    }

    pub(super) fn reset_settings(&mut self, cx: &mut Context<Self>) {
        self.settings = AppSettings::default();
        recorder_windows::set_shared_ui_scale(self.settings.ui_scale);
        self.hwdec = HardwareDecoding::No;
        self.cached_tone_mapping = true;
        self.reduced_motion = system_reduced_motion();
        self.volume = self.settings.volume;
        self.muted = false;
        self.stereo_downmix = false;
        self.silence_skip = false;
        self.sub_scale = 1.0;
        self.chrome.set_reduced_motion(self.reduced_motion);
        self.inspector.set_reduced_motion(self.reduced_motion);
        self.player_drawer.set_reduced_motion(self.reduced_motion);
        if let Some(engine) = &self.mpv_engine {
            let _ = engine.set_hardware_decoding(self.hwdec);
            engine.set_tone_mapping(true);
            let _ = engine.set_volume(self.volume);
            let _ = engine.set_muted(false);
            let _ = engine.set_subtitle_scale(1.0);
        }
        self.persist_settings();
        self.show_osd(crate::i18n::tr("rust.ui.settings.t312"));
        cx.notify();
    }

    pub(super) fn open_data_dir(&self) {
        let _ = std::fs::create_dir_all(&self.storage_dir);
        #[cfg(target_os = "windows")]
        {
            let _ = std::process::Command::new("explorer.exe")
                .arg(&self.storage_dir)
                .spawn();
        }
        #[cfg(target_os = "macos")]
        {
            let _ = std::process::Command::new("open")
                .arg(&self.storage_dir)
                .spawn();
        }
        #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
        {
            let _ = std::process::Command::new("xdg-open")
                .arg(&self.storage_dir)
                .spawn();
        }
    }

    pub(super) fn toggle_reduced_motion(&mut self, cx: &mut Context<Self>) {
        self.reduced_motion = !self.reduced_motion;
        self.settings.reduced_motion = Some(self.reduced_motion);
        self.persist_settings();
        self.inspector.set_reduced_motion(self.reduced_motion);
        self.player_drawer.set_reduced_motion(self.reduced_motion);
        self.chrome.set_reduced_motion(self.reduced_motion);
        self.show_osd(if self.reduced_motion {
            crate::i18n::tr("rust.ui.settings.t313")
        } else {
            crate::i18n::tr("rust.ui.settings.t314")
        });
        cx.notify();
    }

    pub(super) fn select_language(&mut self, code: Option<String>, cx: &mut Context<Self>) {
        self.settings.language = code;
        self.strings = UiStrings::load_for(self.settings.language.as_deref());
        crate::i18n::set_active(&self.strings);
        self.persist_settings();
        self.show_osd(format!(
            "{}: {}",
            self.strings.t("main.language.name"),
            self.strings.code()
        ));
        cx.notify();
    }

    pub(super) fn toggle_auto_update(&mut self, cx: &mut Context<Self>) {
        self.settings.auto_update = !self.settings.auto_update;
        AppSettings::sync_update_auto_setting(self.settings.auto_update);
        self.persist_settings();
        self.show_osd(if self.settings.auto_update {
            crate::i18n::tr("rust.ui.settings.auto_update_on")
        } else {
            crate::i18n::tr("rust.ui.settings.auto_update_off")
        });
        cx.notify();
    }

    pub(super) fn trigger_update_action(&mut self, cx: &mut Context<Self>) {
        let snap = self.update_ui.snapshot();
        if snap.phase == UpdatePhase::ManualDownload {
            let _ = crate::core_bridges::open_url_in_browser(
                vidshrink_core::update::names::RELEASES_PAGE_URL,
            );
            self.show_osd(crate::i18n::tr("rust.ui.update.open_download_page"));
        } else if snap.ready {
            self.update_ui.apply_ready_async();
            self.show_osd(self.strings.t("main.update.starting"));
        } else if snap.busy {
            self.update_ui.cancel();
            self.show_osd(self.strings.t("main.update.cancelled"));
        } else if snap.badge == Some(vidshrink_core::update::BadgeState::NewVersion) {
            let is_extra_window = self
                .instance_bridge
                .as_ref()
                .is_some_and(InstanceBridge::is_extra_window);
            self.update_ui.check_and_stage(
                self.app_version.clone(),
                self.settings_file.clone(),
                is_extra_window,
            );
            self.show_osd(self.strings.t("main.update.downloading"));
        } else {
            self.update_ui
                .manual_check(self.app_version.clone(), self.settings_file.clone());
            self.show_osd(self.strings.t("main.update.checking"));
        }
        cx.notify();
    }

    pub(super) fn render_settings_tab(&self, cx: &mut Context<Self>) -> AnyElement {
        let pal = palette();
        let hw_mode = if self.hwdec == HardwareDecoding::No {
            crate::i18n::tr("main.advanced.encoder-path.software")
        } else {
            crate::i18n::tr("rust.ui.common.auto_copy")
        };
        let r_libmpv = crate::i18n::tr("rust.ui.settings.libmpv_status");
        let r_vulkan = crate::i18n::tr("rust.ui.settings.t315");
        let r_vulkan_val = if self.vulkan_available {
            crate::i18n::tr("rust.ui.common.present")
        } else {
            crate::i18n::tr("rust.ui.common.absent")
        };
        let r_data = crate::i18n::tr("rust.ui.settings.t316");
        let r_focus = crate::i18n::tr("rust.ui.settings.t317");
        let r_none = crate::i18n::tr("rust.ui.settings.t318");
        let rows = [
            (r_libmpv.as_str(), self.mpv_status.as_str()),
            (r_vulkan.as_str(), r_vulkan_val.as_str()),
            ("ffmpeg", self.ffmpeg_status.as_str()),
            ("ffprobe", self.ffprobe_status.as_str()),
            (r_data.as_str(), self.storage_dir.to_str().unwrap_or("—")),
            (
                r_focus.as_str(),
                self.focus
                    .owner()
                    .map(SurfaceId::label)
                    .unwrap_or(r_none.as_str()),
            ),
        ];

        let mut list = div().flex().flex_col().gap(px(tema::SPACE_2));
        for (k, v) in rows {
            list = list.child(
                div()
                    .p(px(tema::SPACE_3))
                    .rounded(px(tema::RADIUS))
                    .bg(pal.panel.to_hsla())
                    .border_1()
                    .border_color(pal.border_default.to_hsla())
                    .flex()
                    .flex_row()
                    .justify_between()
                    .gap(px(tema::SPACE_3))
                    .child(
                        div()
                            .flex_shrink_0()
                            .text_color(pal.text_label.to_hsla())
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(SharedString::from(k.to_string())),
                    )
                    .child(
                        div()
                            .min_w(px(0.0))
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .text_color(pal.text_body.to_hsla())
                            .child(SharedString::from(v.to_string())),
                    ),
            );
        }

        let controls = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .gap(px(tema::SPACE_2))
            .child(action_button(
                "set-hwdec",
                if self.hwdec == HardwareDecoding::No {
                    crate::i18n::tr("rust.ui.settings.t319")
                } else {
                    crate::i18n::tr("rust.ui.settings.t320")
                },
                false,
                cx.listener(|this, _, _, cx| this.toggle_hwdec(cx)),
            ))
            .child(action_button(
                "set-hdr",
                if self.cached_tone_mapping {
                    crate::i18n::tr("rust.ui.settings.t321")
                } else {
                    crate::i18n::tr("rust.ui.settings.t322")
                },
                false,
                cx.listener(|this, _, _, cx| this.toggle_tone_mapping(cx)),
            ))
            .child(action_button(
                "set-motion",
                if self.reduced_motion {
                    crate::i18n::tr("rust.ui.settings.t323")
                } else {
                    crate::i18n::tr("rust.ui.settings.t324")
                },
                false,
                cx.listener(|this, _, _, cx| this.toggle_reduced_motion(cx)),
            ))
            .child(action_button(
                "set-media-ctrl",
                if self.settings.media_controls {
                    crate::i18n::tr("rust.ui.settings.t325")
                } else {
                    crate::i18n::tr("rust.ui.settings.t326")
                },
                false,
                cx.listener(|this, _, _, cx| this.toggle_media_controls(cx)),
            ))
            .child(action_button(
                "set-resume",
                if self.settings.auto_resume {
                    crate::i18n::tr("rust.ui.settings.t327")
                } else {
                    crate::i18n::tr("rust.ui.settings.t328")
                },
                false,
                cx.listener(|this, _, _, cx| this.toggle_auto_resume(cx)),
            ))
            .child(action_button(
                "set-open-data",
                crate::i18n::tr("rust.ui.settings.t329"),
                false,
                cx.listener(|this, _, _, _cx| this.open_data_dir()),
            ))
            .child(action_button(
                "set-new-window",
                crate::i18n::tr("rust.ui.settings.new_window"),
                false,
                cx.listener(|_this, _, _, _cx| {
                    let _ = crate::instance::spawn_new_window(None);
                }),
            ))
            .child(action_button(
                "set-reset-all",
                crate::i18n::tr("rust.ui.settings.t330"),
                false,
                cx.listener(|this, _, _, cx| this.reset_settings(cx)),
            ));

        let scale_row = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(px(tema::SPACE_2))
            .child(
                div()
                    .text_size(sp(tema::FONT_SIZE_1 - 1.0))
                    .text_color(pal.text_label.to_hsla())
                    .child(crate::i18n::tr("rust.ui.settings.t331")),
            )
            .child(action_button(
                "scale-100",
                if (self.settings.ui_scale - 1.0).abs() < 0.02 {
                    "%100 ✓"
                } else {
                    "%100"
                },
                false,
                cx.listener(|this, _, _, cx| this.set_ui_scale(1.0, cx)),
            ))
            .child(action_button(
                "scale-115",
                if (self.settings.ui_scale - 1.15).abs() < 0.02 {
                    "%115 ✓"
                } else {
                    "%115"
                },
                false,
                cx.listener(|this, _, _, cx| this.set_ui_scale(1.15, cx)),
            ))
            .child(action_button(
                "scale-125",
                if (self.settings.ui_scale - 1.25).abs() < 0.02 {
                    "%125 ✓"
                } else {
                    "%125"
                },
                false,
                cx.listener(|this, _, _, cx| this.set_ui_scale(1.25, cx)),
            ))
            .child(action_button(
                "scale-150",
                if (self.settings.ui_scale - 1.50).abs() < 0.02 {
                    "%150 ✓"
                } else {
                    "%150"
                },
                false,
                cx.listener(|this, _, _, cx| this.set_ui_scale(1.50, cx)),
            ))
            .child(action_button(
                "scale-200",
                if (self.settings.ui_scale - 2.00).abs() < 0.02 {
                    "%200 ✓"
                } else {
                    "%200"
                },
                false,
                cx.listener(|this, _, _, cx| this.set_ui_scale(2.00, cx)),
            ));

        let cur_pal = palette();
        let all_palettes = palettes();
        let mut dark_chips = div().flex().flex_row().flex_wrap().gap(px(tema::SPACE_1));
        let mut light_chips = div().flex().flex_row().flex_wrap().gap(px(tema::SPACE_1));
        for p in all_palettes {
            let selected = cur_pal.name == p.name;
            let name = p.name;
            let title = if selected {
                format!("{} ✓", p.title)
            } else {
                p.title.to_string()
            };
            let chip = div()
                .id(SharedString::from(format!("theme-{name}")))
                .role(Role::Button)
                .aria_label(SharedString::from(format!("Tema: {}", p.title)))
                .aria_selected(selected)
                .cursor_pointer()
                .px(px(tema::SPACE_2 + 2.0))
                .py(px(tema::SPACE_1))
                .rounded(px(tema::RADIUS))
                .bg(p.surface.to_hsla())
                .border_1()
                .border_color(if selected {
                    cur_pal.renk_1.to_hsla()
                } else {
                    p.border_decorative.to_hsla()
                })
                .flex()
                .flex_row()
                .items_center()
                .gap(px(tema::SPACE_1))
                .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                .text_color(p.text_body.to_hsla())
                .on_click(cx.listener(move |this, _, _window, cx| {
                    this.settings.theme_name = name.to_string();
                    this.settings.theme_chosen_by_user = true;
                    this.settings.theme_follow_system = false;
                    use_palette(name);
                    this.persist_settings();
                    this.show_osd(format!("Tema: {name}"));
                    cx.notify();
                }))
                .child(
                    div()
                        .w(px(10.0))
                        .h(px(10.0))
                        .rounded(px(5.0))
                        .bg(p.renk_1.to_hsla()),
                )
                .child(SharedString::from(title));
            if p.light {
                light_chips = light_chips.child(chip);
            } else {
                dark_chips = dark_chips.child(chip);
            }
        }

        let theme_section = div()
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
                    .flex_wrap()
                    .justify_between()
                    .items_center()
                    .gap(px(tema::SPACE_2))
                    .child(
                        div()
                            .text_size(sp(tema::FONT_SIZE_2))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(pal.text_label.to_hsla())
                            .child(SharedString::from(format!(
                                "Temalar ({} · Etkin: {})",
                                all_palettes.len(),
                                cur_pal.title
                            ))),
                    )
                    .child(action_button(
                        "theme-follow-sys",
                        if self.settings.theme_follow_system {
                            crate::i18n::tr("rust.ui.settings.t332")
                        } else {
                            crate::i18n::tr("rust.ui.settings.t333")
                        },
                        self.settings.theme_follow_system,
                        cx.listener(|this, _, window, cx| {
                            this.settings.theme_follow_system = !this.settings.theme_follow_system;
                            this.apply_active_theme(window);
                            this.persist_settings();
                            cx.notify();
                        }),
                    )),
            )
            .child(
                div()
                    .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                    .text_color(pal.text_muted.to_hsla())
                    .child(crate::i18n::tr("rust.ui.settings.dark_themes")),
            )
            .child(dark_chips)
            .child(
                div()
                    .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                    .text_color(pal.text_muted.to_hsla())
                    .child(crate::i18n::tr("rust.ui.settings.t334")),
            )
            .child(light_chips);

        let current_lang = self.strings.code();
        let all_langs = UiStrings::all_languages();
        let mut lang_chips = div().flex().flex_row().flex_wrap().gap(px(tema::SPACE_1));
        for (idx, lang) in all_langs.iter().enumerate() {
            let code = lang.code;
            let active = current_lang == code;
            let label_text = lang.label.clone();
            lang_chips = lang_chips.child(
                div()
                    .id(("lang-pick", idx))
                    .role(Role::Button)
                    .aria_label(SharedString::from(label_text.clone()))
                    .cursor_pointer()
                    .px(px(tema::SPACE_2))
                    .py(px(4.0))
                    .rounded(px(tema::RADIUS))
                    .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                    .bg(if active {
                        pal.renk_1.to_hsla()
                    } else {
                        pal.surface.to_hsla()
                    })
                    .text_color(if active {
                        pal.on_renk_1.to_hsla()
                    } else {
                        pal.text_body.to_hsla()
                    })
                    .border_1()
                    .border_color(if active {
                        pal.renk_1.to_hsla()
                    } else {
                        pal.border_decorative.to_hsla()
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.select_language(Some(code.to_string()), cx);
                    }))
                    .child(SharedString::from(label_text)),
            );
        }

        let lang_section = div()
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
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap(px(tema::SPACE_2))
                    .child(
                        div()
                            .text_size(sp(tema::FONT_SIZE_2))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(pal.text_body.to_hsla())
                            .child(SharedString::from(format!(
                                "{} ({} · {}){}",
                                self.strings.t("main.language.name"),
                                current_lang,
                                all_langs.len(),
                                if self.strings.is_rtl() { " · RTL" } else { "" }
                            ))),
                    )
                    .child(action_button(
                        "lang-follow-sys",
                        crate::i18n::tr("rust.ui.settings.system_language"),
                        self.settings.language.is_none(),
                        cx.listener(|this, _, _, cx| this.select_language(None, cx)),
                    )),
            )
            .child(lang_chips);

        let update_snap = self.update_ui.snapshot();
        let update_status_text = if let Some(ref err) = update_snap.error {
            format!("{}: {err}", self.strings.t("main.update.failed"))
        } else {
            match update_snap.phase {
                UpdatePhase::Checking => self.strings.t("main.update.checking"),
                UpdatePhase::Downloading => format!(
                    "{} %{:.0}",
                    self.strings.t("main.update.downloading"),
                    (update_snap.fraction * 100.0).clamp(0.0, 100.0)
                ),
                UpdatePhase::Ready => format!(
                    "{} ({})",
                    self.strings.t("main.update.ready"),
                    update_snap.found_version.as_deref().unwrap_or("")
                ),
                UpdatePhase::ReadyOnExit => self.strings.t("main.update.ready-on-exit"),
                UpdatePhase::Installing => self.strings.t("main.update.starting"),
                UpdatePhase::UpToDate => self.strings.t("main.update.current"),
                UpdatePhase::Offline => self.strings.t("main.update.offline"),
                UpdatePhase::LockBusy => self.strings.t("main.update.checking"),
                UpdatePhase::ManualDownload => crate::i18n::tr("rust.ui.update.manual_download"),
                UpdatePhase::NotInstalled | UpdatePhase::Idle | UpdatePhase::Failed => {
                    self.app_version.clone()
                }
            }
        };

        let update_section = div()
            .p(px(tema::SPACE_3))
            .rounded(px(tema::RADIUS))
            .bg(pal.panel.to_hsla())
            .border_1()
            .border_color(pal.border_default.to_hsla())
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap(px(tema::SPACE_2))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(
                        div()
                            .text_size(sp(tema::FONT_SIZE_2))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(pal.text_body.to_hsla())
                            .child(SharedString::from(self.strings.t("main.update.badge"))),
                    )
                    .child(
                        div()
                            .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                            .text_color(pal.text_muted.to_hsla())
                            .child(SharedString::from(format!(
                                "{} · {update_status_text}",
                                self.app_version
                            ))),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap(px(tema::SPACE_2))
                    .child(action_button(
                        "set-auto-update",
                        if self.settings.auto_update {
                            crate::i18n::tr("rust.ui.settings.auto_update_on")
                        } else {
                            crate::i18n::tr("rust.ui.settings.auto_update_off")
                        },
                        self.settings.auto_update,
                        cx.listener(|this, _, _, cx| this.toggle_auto_update(cx)),
                    ))
                    .child(action_button(
                        "btn-settings-update",
                        if update_snap.phase == UpdatePhase::ManualDownload {
                            crate::i18n::tr("rust.ui.update.open_download_page")
                        } else if update_snap.ready {
                            crate::i18n::tr("main.action.install")
                        } else if update_snap.busy {
                            crate::i18n::tr("main.action.cancel")
                        } else {
                            crate::i18n::tr("rust.ui.settings.check_update")
                        },
                        update_snap.ready || update_snap.phase == UpdatePhase::ManualDownload,
                        cx.listener(|this, _, _, cx| this.trigger_update_action(cx)),
                    )),
            );

        div()
            .id("settings-scroll")
            .flex_1()
            .overflow_y_scroll()
            .p(px(tema::SPACE_4))
            .flex()
            .flex_col()
            .gap(px(tema::SPACE_3))
            .child(
                div()
                    .text_size(sp(tema::FONT_SIZE_3))
                    .font_weight(FontWeight::BOLD)
                    .text_color(pal.renk_1.to_hsla())
                    .child(SharedString::from(self.strings.t("main.tab.settings"))),
            )
            .child(
                div()
                    .text_size(sp(tema::FONT_SIZE_1 - 1.0))
                    .text_color(pal.text_muted.to_hsla())
                    .child(SharedString::from(crate::i18n::tr_fmt(
                        "rust.ui.settings.t307",
                        &[&hw_mode.to_string()],
                    ))),
            )
            .child(update_section)
            .child(self.render_output_name_section(cx))
            .child(self.render_opensubtitles_section(cx))
            .child(self.render_userdata_section(cx))
            .child(self.render_support_section(cx))
            .child(self.render_performance_section(cx))
            .child(crate::shortcuts_ui::render_shortcuts_section(self, cx))
            .child(self.render_hotkeys_section(cx))
            .child(lang_section)
            .child(controls)
            .child(scale_row)
            .child(theme_section)
            .child(list)
            .into_any_element()
    }

    fn render_hotkeys_section(&self, cx: &mut Context<Self>) -> AnyElement {
        let pal = palette();
        let mut rows = div().flex().flex_row().flex_wrap().gap(px(tema::SPACE_1));
        for (idx, binding) in self.recorder_hotkeys.bindings().iter().copied().enumerate() {
            let action = binding.action();
            let editing = self.recorder_hotkey_editing == Some(action);
            let label = if editing {
                format!(
                    "{}: {}",
                    crate::recorder_helpers::hotkey_action_label(action),
                    crate::i18n::tr("rust.ui.recorder.press_key")
                )
            } else {
                format!(
                    "{}: {}",
                    crate::recorder_helpers::hotkey_action_label(action),
                    crate::recorder_helpers::format_binding_label(binding)
                )
            };
            rows = rows.child(action_button(
                ("set-hk", idx),
                label,
                editing,
                cx.listener(move |this, _, _, cx| {
                    this.recorder_hotkey_editing = if this.recorder_hotkey_editing == Some(action) {
                        None
                    } else {
                        Some(action)
                    };
                    this.recorder_hotkey_error = None;
                    cx.notify();
                }),
            ));
        }

        let failed_list: Vec<String> = self
            .recorder_hotkeys
            .failed()
            .iter()
            .copied()
            .map(crate::recorder_helpers::format_binding_label)
            .collect();

        div()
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
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap(px(tema::SPACE_2))
                    .child(
                        div()
                            .text_size(sp(tema::FONT_SIZE_2))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(pal.text_body.to_hsla())
                            .child(crate::i18n::tr("recorder.hotkeys.title")),
                    )
                    .child(action_button(
                        "set-hk-reset",
                        crate::i18n::tr("recorder.hotkeys.reset"),
                        false,
                        cx.listener(|this, _, _, cx| {
                            this.recorder_hotkeys.reset_defaults();
                            this.recorder_settings.hotkeys = this.recorder_hotkeys.serialize();
                            this.recorder_hotkey_editing = None;
                            this.recorder_hotkey_error = None;
                            this.persist_recorder_settings();
                            cx.notify();
                        }),
                    )),
            )
            .child(rows)
            .when_some(self.recorder_hotkey_error.clone(), |col, err| {
                col.child(
                    div()
                        .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                        .text_color(pal.renk_1.to_hsla())
                        .child(SharedString::from(err)),
                )
            })
            .when(!failed_list.is_empty(), |col| {
                col.child(
                    div()
                        .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                        .text_color(pal.text_muted.to_hsla())
                        .child(SharedString::from(crate::i18n::tr_fmt(
                            "recorder.hotkey.taken",
                            &[&failed_list.join(", ")],
                        ))),
                )
            })
            .into_any_element()
    }

    pub(super) fn start_performance_probe(&mut self, cx: &mut Context<Self>) {
        if let Some(prev) = self.perf_probe_handle.take() {
            prev.cancel();
        }
        let scratch = self.storage_dir.join("perfcheck");
        self.perf_probe_handle = Some(crate::core_bridges::PerformanceProbeHandle::start(scratch));
        self.perf_probe_status = Some(crate::core_bridges::PerformanceProbeStatus::Running);
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(200))
                    .await;
                let keep = this
                    .update(cx, |app, cx| {
                        let status = app.perf_probe_handle.as_ref().map(|h| h.snapshot());
                        if let Some(st) = status {
                            let running =
                                matches!(st, crate::core_bridges::PerformanceProbeStatus::Running);
                            app.perf_probe_status = Some(st);
                            if !running {
                                app.perf_probe_handle = None;
                            }
                            cx.notify();
                            running
                        } else {
                            false
                        }
                    })
                    .unwrap_or(false);
                if !keep {
                    break;
                }
            }
        })
        .detach();
        cx.notify();
    }

    fn render_performance_section(&self, cx: &mut Context<Self>) -> AnyElement {
        let pal = palette();
        let running = matches!(
            self.perf_probe_status,
            Some(crate::core_bridges::PerformanceProbeStatus::Running)
        );
        let mut body = div()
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
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap(px(tema::SPACE_2))
                    .child(
                        div()
                            .text_size(sp(tema::FONT_SIZE_2))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(pal.text_body.to_hsla())
                            .child(crate::i18n::tr("performance.title")),
                    )
                    .child(if running {
                        action_button(
                            "set-perf-cancel",
                            crate::i18n::tr("main.action.cancel"),
                            false,
                            cx.listener(|this, _, _, cx| {
                                if let Some(h) = this.perf_probe_handle.take() {
                                    h.cancel();
                                }
                                this.perf_probe_status =
                                    Some(crate::core_bridges::PerformanceProbeStatus::Canceled);
                                cx.notify();
                            }),
                        )
                    } else {
                        action_button(
                            "set-perf-run",
                            crate::i18n::tr("performance.run"),
                            false,
                            cx.listener(|this, _, _, cx| this.start_performance_probe(cx)),
                        )
                    }),
            );

        match &self.perf_probe_status {
            Some(crate::core_bridges::PerformanceProbeStatus::Running) => {
                body = body.child(
                    div()
                        .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                        .text_color(pal.text_muted.to_hsla())
                        .child(crate::i18n::tr("performance.running")),
                );
            }
            Some(crate::core_bridges::PerformanceProbeStatus::Done(res)) => {
                body = body.child(
                    div()
                        .text_size(sp(tema::FONT_SIZE_1 - 1.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(pal.renk_1.to_hsla())
                        .child(SharedString::from(
                            crate::core_bridges::localize_performance_headline(res),
                        )),
                );
                for finding in &res.findings {
                    body = body.child(
                        div()
                            .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                            .text_color(pal.text_body.to_hsla())
                            .child(SharedString::from(format!(
                                "• {}",
                                crate::core_bridges::localize_performance_finding(finding)
                            ))),
                    );
                }
            }
            Some(crate::core_bridges::PerformanceProbeStatus::Failed(err)) => {
                body = body.child(
                    div()
                        .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                        .text_color(pal.renk_1.to_hsla())
                        .child(SharedString::from(format!(
                            "{}: {err}",
                            crate::i18n::tr("performance.failed")
                        ))),
                );
            }
            _ => {}
        }
        body.into_any_element()
    }

    fn save_support_package_async(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(crate::i18n::tr("settings.diag.package").into()),
        });
        let settings_file = self.settings_file.clone();
        let version = self.app_version.clone();
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await
                && let Some(dir) = paths.into_iter().next()
            {
                let res = cx
                    .background_executor()
                    .spawn(async move {
                        crate::core_bridges::save_support_package(&dir, &settings_file, &version)
                    })
                    .await;
                let _ = this.update(cx, |app, cx| {
                    app.support_status = Some(match res {
                        Ok(path) => {
                            crate::i18n::tr_fmt("settings.diag.saved", &[&path.to_string_lossy()])
                        }
                        Err(err) => crate::i18n::tr_fmt("settings.diag.failed", &[&err]),
                    });
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn render_support_section(&self, cx: &mut Context<Self>) -> AnyElement {
        let pal = palette();
        let mut card = div()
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
                    .text_size(sp(tema::FONT_SIZE_2))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(pal.text_body.to_hsla())
                    .child(crate::i18n::tr("settings.diag.title")),
            )
            .child(
                div()
                    .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                    .text_color(pal.text_muted.to_hsla())
                    .child(crate::i18n::tr("settings.diag.hint")),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap(px(tema::SPACE_1))
                    .child(action_button(
                        "set-sup-log-toggle",
                        if self.support_log_visible {
                            crate::i18n::tr("rust.ui.support.hide_log")
                        } else {
                            crate::i18n::tr("settings.log.open")
                        },
                        self.support_log_visible,
                        cx.listener(|this, _, _, cx| {
                            this.support_log_visible = !this.support_log_visible;
                            if this.support_log_visible {
                                let text =
                                    crate::core_bridges::read_diagnostic_log(&this.settings_file);
                                this.support_log_text = if text.trim().is_empty() {
                                    crate::i18n::tr("settings.log.empty")
                                } else {
                                    text
                                };
                            }
                            cx.notify();
                        }),
                    ))
                    .child(action_button(
                        "set-sup-copy-log",
                        crate::i18n::tr("settings.diag.copy"),
                        false,
                        cx.listener(|this, _, _, cx| {
                            let text =
                                crate::core_bridges::read_diagnostic_log(&this.settings_file);
                            if text.trim().is_empty() {
                                this.support_status = Some(crate::i18n::tr("settings.log.empty"));
                            } else {
                                cx.write_to_clipboard(ClipboardItem::new_string(text));
                                this.support_status = Some(crate::i18n::tr("settings.diag.copied"));
                            }
                            cx.notify();
                        }),
                    ))
                    .child(action_button(
                        "set-sup-copy-sys",
                        crate::i18n::tr("rust.ui.support.copy_system"),
                        false,
                        cx.listener(|this, _, _, cx| {
                            let summary = crate::core_bridges::current_system_summary(
                                &this.app_version,
                                &this.settings_file,
                            );
                            cx.write_to_clipboard(ClipboardItem::new_string(summary));
                            this.support_status =
                                Some(crate::i18n::tr("rust.ui.support.system_copied"));
                            cx.notify();
                        }),
                    ))
                    .child(action_button(
                        "set-sup-save-pkg",
                        crate::i18n::tr("settings.diag.package"),
                        false,
                        cx.listener(|this, _, _, cx| this.save_support_package_async(cx)),
                    ))
                    .child(action_button(
                        "set-sup-notes",
                        crate::i18n::tr("main.about.notes"),
                        false,
                        cx.listener(|this, _, _, _| {
                            let (notes, _) = crate::core_bridges::build_support_urls(
                                &this.app_version,
                                &this.settings_file,
                            );
                            let _ = crate::core_bridges::open_url_in_browser(&notes);
                        }),
                    ))
                    .child(action_button(
                        "set-sup-issue",
                        crate::i18n::tr("settings.log.report"),
                        false,
                        cx.listener(|this, _, _, _| {
                            let (_, issue) = crate::core_bridges::build_support_urls(
                                &this.app_version,
                                &this.settings_file,
                            );
                            let _ = crate::core_bridges::open_url_in_browser(&issue);
                        }),
                    )),
            );

        if let Some(ref status) = self.support_status {
            card = card.child(
                div()
                    .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                    .text_color(pal.renk_1.to_hsla())
                    .child(SharedString::from(status.clone())),
            );
        }
        if self.support_log_visible {
            let text = self.support_log_text.trim_end();
            let skip = text.chars().count().saturating_sub(4000);
            let preview: String = text.chars().skip(skip).collect();
            card = card.child(
                div()
                    .p(px(tema::SPACE_2))
                    .rounded(px(tema::RADIUS))
                    .bg(pal.surface.to_hsla())
                    .border_1()
                    .border_color(pal.border_default.to_hsla())
                    .text_size(sp(tema::FONT_SIZE_1 - 3.0))
                    .text_color(pal.text_body.to_hsla())
                    .child(SharedString::from(preview)),
            );
        }
        card.into_any_element()
    }

    pub(super) fn save_output_name_pattern(&mut self, cx: &mut Context<Self>) {
        let candidate = self.output_name_text.trim().to_string();
        match crate::core_bridges::preview_output_name_pattern(&candidate) {
            Ok(_) => {
                self.settings.output_name_pattern = candidate.clone();
                self.shrink_options.output_name_pattern = candidate.clone();
                self.output_name_text = candidate;
                self.output_name_editing = false;
                self.persist_settings();
                self.show_osd(crate::i18n::tr("rust.ui.userdata.pattern_saved"));
            }
            Err(err) => {
                self.show_osd(err);
            }
        }
        cx.notify();
    }

    fn reset_output_name_pattern(&mut self, cx: &mut Context<Self>) {
        let default_pat = vidshrink_core::naming::SHRINK.default.to_string();
        self.output_name_text = default_pat.clone();
        self.settings.output_name_pattern = default_pat.clone();
        self.shrink_options.output_name_pattern = default_pat;
        self.output_name_editing = false;
        self.persist_settings();
        self.show_osd(crate::i18n::tr("rust.ui.userdata.pattern_saved"));
        cx.notify();
    }

    fn render_output_name_section(&self, cx: &mut Context<Self>) -> AnyElement {
        let pal = palette();
        let preview_res = crate::core_bridges::preview_output_name_pattern(&self.output_name_text);
        let can_save = preview_res.is_ok();
        let (preview_line, is_err) = match preview_res {
            Ok(sample) => (
                crate::i18n::tr_fmt("settings-tab.output-name.preview", &[&sample]),
                false,
            ),
            Err(err) => (err, true),
        };
        let mut field_display = self.output_name_text.clone();
        if self.output_name_editing {
            if let Some(ref ime) = self.marked_ime_text {
                field_display.push_str(ime);
            }
            field_display.push('|');
        }

        div()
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
                    .text_size(sp(tema::FONT_SIZE_2))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(pal.text_body.to_hsla())
                    .child(SharedString::from(
                        self.strings.t("settings-tab.output-name.label"),
                    )),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap(px(tema::SPACE_2))
                    .child(
                        div()
                            .id("set-output-name-input")
                            .min_w(px(260.0))
                            .px(px(tema::SPACE_2))
                            .py(px(tema::SPACE_1))
                            .rounded(px(tema::RADIUS))
                            .bg(pal.surface.to_hsla())
                            .border_1()
                            .border_color(if is_err {
                                pal.danger_text.to_hsla()
                            } else if self.output_name_editing {
                                pal.renk_1.to_hsla()
                            } else {
                                pal.border_default.to_hsla()
                            })
                            .text_size(sp(tema::FONT_SIZE_1 - 1.0))
                            .text_color(pal.text_body.to_hsla())
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.output_name_editing = true;
                                window.focus(&this.focus_handle, cx);
                                cx.notify();
                            }))
                            .child(SharedString::from(field_display)),
                    )
                    .child(action_button(
                        "set-output-name-save",
                        crate::i18n::tr("rust.ui.userdata.save_pattern"),
                        can_save && self.output_name_text != self.settings.output_name_pattern,
                        cx.listener(|this, _, _, cx| this.save_output_name_pattern(cx)),
                    ))
                    .child(action_button(
                        "set-output-name-reset",
                        self.strings.t("settings-tab.output-name.reset"),
                        false,
                        cx.listener(|this, _, _, cx| this.reset_output_name_pattern(cx)),
                    )),
            )
            .child(
                div()
                    .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                    .text_color(if is_err {
                        pal.danger_text.to_hsla()
                    } else {
                        pal.text_muted.to_hsla()
                    })
                    .child(SharedString::from(preview_line)),
            )
            .into_any_element()
    }

    fn export_userdata_dialog(&mut self, cx: &mut Context<Self>) {
        if self.userdata_busy {
            return;
        }
        let default_dir = self.storage_dir.clone();
        let rx = cx.prompt_for_new_path(&default_dir, Some("vidshrink-yedek.zip"));
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(dest))) = rx.await {
                let _ = this.update(cx, |app, cx| {
                    app.userdata_busy = true;
                    let sf = app.settings_file.clone();
                    cx.notify();
                    let task = cx.background_executor().spawn(async move {
                        crate::core_bridges::export_userdata_backup(&sf, &dest)
                    });
                    cx.spawn(async move |this, cx| {
                        let res = task.await;
                        let _ = this.update(cx, |app, cx| {
                            app.userdata_busy = false;
                            let msg = match res {
                                Ok(n) => crate::i18n::tr_fmt(
                                    "rust.ui.userdata.exported",
                                    &[&n.to_string()],
                                ),
                                Err(err) => crate::i18n::tr_fmt("rust.ui.userdata.error", &[&err]),
                            };
                            app.userdata_notice = Some(msg.clone());
                            app.show_osd(msg);
                            cx.notify();
                        });
                    })
                    .detach();
                });
            }
        })
        .detach();
    }

    fn pick_userdata_import_dialog(&mut self, cx: &mut Context<Self>) {
        if self.userdata_busy {
            return;
        }
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(crate::i18n::tr("rust.ui.userdata.import").into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await
                && let Some(src) = paths.into_iter().next()
            {
                let _ = this.update(cx, |app, cx| {
                    app.userdata_confirm_reset = false;
                    app.userdata_confirm_import = Some(src);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn run_userdata_import(&mut self, src: PathBuf, cx: &mut Context<Self>) {
        if self.userdata_busy {
            return;
        }
        self.userdata_confirm_import = None;
        self.userdata_busy = true;
        let was_locked = std::mem::replace(&mut self.userdata_locked, true);
        let sf = self.settings_file.clone();
        cx.notify();
        let task = cx
            .background_executor()
            .spawn(async move { crate::core_bridges::import_userdata_backup(&sf, &src) });
        cx.spawn(async move |this, cx| {
            let res = task.await;
            let _ = this.update(cx, |app, cx| {
                app.userdata_busy = false;
                let msg = match res {
                    Ok(n) => crate::i18n::tr_fmt("rust.ui.userdata.imported", &[&n.to_string()]),
                    Err(err) => {
                        app.userdata_locked = was_locked;
                        crate::i18n::tr_fmt("rust.ui.userdata.error", &[&err])
                    }
                };
                app.userdata_notice = Some(msg.clone());
                app.show_osd(msg);
                cx.notify();
            });
        })
        .detach();
    }

    fn run_userdata_reset(&mut self, cx: &mut Context<Self>) {
        if self.userdata_busy {
            return;
        }
        self.userdata_confirm_reset = false;
        self.userdata_busy = true;
        let was_locked = std::mem::replace(&mut self.userdata_locked, true);
        let sf = self.settings_file.clone();
        cx.notify();
        let task = cx
            .background_executor()
            .spawn(async move { crate::core_bridges::reset_userdata_folder(&sf) });
        cx.spawn(async move |this, cx| {
            let res = task.await;
            let _ = this.update(cx, |app, cx| {
                app.userdata_busy = false;
                let msg = match res {
                    Ok(n) => crate::i18n::tr_fmt("rust.ui.userdata.reset_done", &[&n.to_string()]),
                    Err(err) => {
                        app.userdata_locked = was_locked;
                        crate::i18n::tr_fmt("rust.ui.userdata.error", &[&err])
                    }
                };
                app.userdata_notice = Some(msg.clone());
                app.show_osd(msg);
                cx.notify();
            });
        })
        .detach();
    }

    fn render_userdata_section(&self, cx: &mut Context<Self>) -> AnyElement {
        let pal = palette();
        let mut card = div()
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
                    .text_size(sp(tema::FONT_SIZE_2))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(pal.text_body.to_hsla())
                    .child(SharedString::from(crate::i18n::tr(
                        "rust.ui.userdata.section",
                    ))),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap(px(tema::SPACE_2))
                    .child(action_button(
                        "set-ud-export",
                        crate::i18n::tr("rust.ui.userdata.export"),
                        false,
                        cx.listener(|this, _, _, cx| this.export_userdata_dialog(cx)),
                    ))
                    .child(action_button(
                        "set-ud-import",
                        crate::i18n::tr("rust.ui.userdata.import"),
                        self.userdata_confirm_import.is_some(),
                        cx.listener(|this, _, _, cx| this.pick_userdata_import_dialog(cx)),
                    ))
                    .child(action_button(
                        "set-ud-reset",
                        crate::i18n::tr("rust.ui.userdata.reset"),
                        self.userdata_confirm_reset,
                        cx.listener(|this, _, _, cx| {
                            this.userdata_confirm_import = None;
                            this.userdata_confirm_reset = true;
                            cx.notify();
                        }),
                    )),
            );

        if let Some(ref src) = self.userdata_confirm_import {
            let src_clone = src.clone();
            let fname = src
                .file_name()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| src.to_string_lossy().into_owned());
            card = card.child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap(px(tema::SPACE_2))
                    .child(action_button(
                        "set-ud-import-confirm",
                        crate::i18n::tr_fmt("rust.ui.userdata.confirm_import", &[&fname]),
                        true,
                        cx.listener(move |this, _, _, cx| {
                            this.run_userdata_import(src_clone.clone(), cx);
                        }),
                    ))
                    .child(action_button(
                        "set-ud-import-cancel",
                        self.strings.t("main.action.cancel"),
                        false,
                        cx.listener(|this, _, _, cx| {
                            this.userdata_confirm_import = None;
                            cx.notify();
                        }),
                    )),
            );
        }

        if self.userdata_confirm_reset {
            card = card.child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap(px(tema::SPACE_2))
                    .child(action_button(
                        "set-ud-reset-confirm",
                        crate::i18n::tr("rust.ui.userdata.confirm_reset"),
                        true,
                        cx.listener(|this, _, _, cx| this.run_userdata_reset(cx)),
                    ))
                    .child(action_button(
                        "set-ud-reset-cancel",
                        self.strings.t("main.action.cancel"),
                        false,
                        cx.listener(|this, _, _, cx| {
                            this.userdata_confirm_reset = false;
                            cx.notify();
                        }),
                    )),
            );
        }

        if let Some(ref notice) = self.userdata_notice {
            card = card.child(
                div()
                    .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                    .text_color(pal.renk_1.to_hsla())
                    .child(SharedString::from(notice.clone())),
            );
        }

        card.into_any_element()
    }

    pub(super) fn save_opensubtitles_settings(&mut self, cx: &mut Context<Self>) {
        self.settings.opensubtitles_api_key = self.subtitles_online.api_key_text.trim().to_string();
        self.settings.opensubtitles_username =
            self.subtitles_online.username_text.trim().to_string();
        let langs = self.subtitles_online.languages_text.trim().to_string();
        self.settings.subtitle_search_languages = if langs.is_empty() {
            "tr,en".to_string()
        } else {
            langs
        };
        self.subtitles_online.api_key_editing = false;
        self.subtitles_online.username_editing = false;
        self.subtitles_online.languages_editing = false;
        self.persist_settings();
        cx.notify();
    }

    pub(super) fn sign_in_opensubtitles(&mut self, cx: &mut Context<Self>) {
        if self.subtitles_online.signing_in {
            return;
        }
        self.save_opensubtitles_settings(cx);
        let api_key = self.settings.opensubtitles_api_key.clone();
        let username = self.settings.opensubtitles_username.clone();
        let password = std::mem::take(&mut self.subtitles_online.password_text);
        self.subtitles_online.password_editing = false;
        if api_key.is_empty() {
            self.subtitles_online.account_notice =
                Some(self.strings.t("player.subtitle.download.nokey"));
            cx.notify();
            return;
        }
        self.subtitles_online.signing_in = true;
        self.subtitles_online.account_notice =
            Some(self.strings.t("settings-tab.opensubtitles.signingin"));
        let sf = self.settings_file.clone();
        let ver = self.app_version.clone();
        let cancel = Arc::clone(&self.subtitles_online.cancel);
        cancel.store(false, std::sync::atomic::Ordering::Release);
        cx.notify();

        let task = cx.background_executor().spawn(async move {
            let client = crate::subtitles_ui::open_subtitles_client(&sf, &api_key, &ver);
            client.login(&username, &password, &cancel)
        });
        cx.spawn(async move |this, cx| {
            let res = task.await;
            let _ = this.update(cx, |app, cx| {
                app.subtitles_online.signing_in = false;
                let msg = if res.outcome == vidshrink_subtitles::SubtitleOutcome::Ok {
                    crate::i18n::tr_fmt(
                        "settings-tab.opensubtitles.signedin",
                        &[&app.settings.opensubtitles_username],
                    )
                } else {
                    app.strings.t("settings-tab.opensubtitles.signinfailed")
                };
                app.subtitles_online.account_notice = Some(msg.clone());
                app.show_osd(msg);
                cx.notify();
            });
        })
        .detach();
    }

    fn sign_out_opensubtitles(&mut self, cx: &mut Context<Self>) {
        let client = crate::subtitles_ui::open_subtitles_client(
            &self.settings_file,
            &self.settings.opensubtitles_api_key,
            &self.app_version,
        );
        client.sign_out();
        let msg = self.strings.t("settings-tab.opensubtitles.signedout");
        self.subtitles_online.account_notice = Some(msg.clone());
        self.show_osd(msg);
        cx.notify();
    }

    fn render_opensubtitles_section(&self, cx: &mut Context<Self>) -> AnyElement {
        let pal = palette();
        let has_session = crate::subtitles_ui::open_subtitles_client(
            &self.settings_file,
            &self.settings.opensubtitles_api_key,
            &self.app_version,
        )
        .has_session();
        let key_display = if self.subtitles_online.api_key_editing {
            format!("{}|", self.subtitles_online.api_key_text)
        } else if self.subtitles_online.api_key_text.is_empty() {
            self.strings.t("settings-tab.opensubtitles.label")
        } else {
            "••••••••••••".to_string()
        };
        let user_display = if self.subtitles_online.username_editing {
            format!("{}|", self.subtitles_online.username_text)
        } else if self.subtitles_online.username_text.is_empty() {
            self.strings.t("settings-tab.opensubtitles.user")
        } else {
            self.subtitles_online.username_text.clone()
        };
        let pass_masked: String = "•".repeat(self.subtitles_online.password_text.chars().count());
        let pass_display = if self.subtitles_online.password_editing {
            format!("{pass_masked}|")
        } else if pass_masked.is_empty() {
            self.strings.t("settings-tab.opensubtitles.password")
        } else {
            pass_masked
        };
        let langs_display = if self.subtitles_online.languages_editing {
            format!("{}|", self.subtitles_online.languages_text)
        } else {
            self.subtitles_online.languages_text.clone()
        };

        let mut card = div()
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
                    .items_center()
                    .justify_between()
                    .gap(px(tema::SPACE_2))
                    .child(
                        div()
                            .text_size(sp(tema::FONT_SIZE_2))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(pal.text_body.to_hsla())
                            .child(SharedString::from(
                                self.strings.t("settings-tab.opensubtitles.label"),
                            )),
                    )
                    .child(action_button(
                        "set-osub-getkey",
                        self.strings.t("settings-tab.opensubtitles.get"),
                        false,
                        cx.listener(|_, _, _, _| {
                            let _ = crate::core_bridges::open_url_in_browser(
                                vidshrink_subtitles::KEY_PAGE_URL,
                            );
                        }),
                    )),
            )
            .child(
                div()
                    .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                    .text_color(pal.text_muted.to_hsla())
                    .child(SharedString::from(
                        self.strings.t("settings-tab.opensubtitles.hint"),
                    )),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap(px(tema::SPACE_2))
                    .child(
                        div()
                            .id("set-osub-key-input")
                            .min_w(px(220.0))
                            .px(px(tema::SPACE_2))
                            .py(px(tema::SPACE_1))
                            .rounded(px(tema::RADIUS))
                            .bg(pal.surface.to_hsla())
                            .border_1()
                            .border_color(if self.subtitles_online.api_key_editing {
                                pal.renk_1.to_hsla()
                            } else {
                                pal.border_default.to_hsla()
                            })
                            .text_size(sp(tema::FONT_SIZE_1 - 1.0))
                            .text_color(pal.text_body.to_hsla())
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.output_name_editing = false;
                                this.subtitles_online.api_key_editing = true;
                                this.subtitles_online.username_editing = false;
                                this.subtitles_online.password_editing = false;
                                this.subtitles_online.languages_editing = false;
                                window.focus(&this.focus_handle, cx);
                                cx.notify();
                            }))
                            .child(SharedString::from(key_display)),
                    )
                    .child(
                        div()
                            .id("set-osub-lang-input")
                            .min_w(px(120.0))
                            .px(px(tema::SPACE_2))
                            .py(px(tema::SPACE_1))
                            .rounded(px(tema::RADIUS))
                            .bg(pal.surface.to_hsla())
                            .border_1()
                            .border_color(if self.subtitles_online.languages_editing {
                                pal.renk_1.to_hsla()
                            } else {
                                pal.border_default.to_hsla()
                            })
                            .text_size(sp(tema::FONT_SIZE_1 - 1.0))
                            .text_color(pal.text_body.to_hsla())
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.output_name_editing = false;
                                this.subtitles_online.api_key_editing = false;
                                this.subtitles_online.username_editing = false;
                                this.subtitles_online.password_editing = false;
                                this.subtitles_online.languages_editing = true;
                                window.focus(&this.focus_handle, cx);
                                cx.notify();
                            }))
                            .child(SharedString::from(langs_display)),
                    )
                    .child(action_button(
                        "set-osub-save",
                        self.strings.t("main.preset.save"),
                        false,
                        cx.listener(|this, _, _, cx| this.save_opensubtitles_settings(cx)),
                    )),
            )
            .child(
                div()
                    .text_size(sp(tema::FONT_SIZE_1 - 1.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(pal.text_body.to_hsla())
                    .child(SharedString::from(
                        self.strings.t("settings-tab.opensubtitles.account"),
                    )),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap(px(tema::SPACE_2))
                    .child(
                        div()
                            .id("set-osub-user-input")
                            .min_w(px(160.0))
                            .px(px(tema::SPACE_2))
                            .py(px(tema::SPACE_1))
                            .rounded(px(tema::RADIUS))
                            .bg(pal.surface.to_hsla())
                            .border_1()
                            .border_color(if self.subtitles_online.username_editing {
                                pal.renk_1.to_hsla()
                            } else {
                                pal.border_default.to_hsla()
                            })
                            .text_size(sp(tema::FONT_SIZE_1 - 1.0))
                            .text_color(pal.text_body.to_hsla())
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.output_name_editing = false;
                                this.subtitles_online.api_key_editing = false;
                                this.subtitles_online.username_editing = true;
                                this.subtitles_online.password_editing = false;
                                this.subtitles_online.languages_editing = false;
                                window.focus(&this.focus_handle, cx);
                                cx.notify();
                            }))
                            .child(SharedString::from(user_display)),
                    )
                    .child(
                        div()
                            .id("set-osub-pass-input")
                            .min_w(px(160.0))
                            .px(px(tema::SPACE_2))
                            .py(px(tema::SPACE_1))
                            .rounded(px(tema::RADIUS))
                            .bg(pal.surface.to_hsla())
                            .border_1()
                            .border_color(if self.subtitles_online.password_editing {
                                pal.renk_1.to_hsla()
                            } else {
                                pal.border_default.to_hsla()
                            })
                            .text_size(sp(tema::FONT_SIZE_1 - 1.0))
                            .text_color(pal.text_body.to_hsla())
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.output_name_editing = false;
                                this.subtitles_online.api_key_editing = false;
                                this.subtitles_online.username_editing = false;
                                this.subtitles_online.password_editing = true;
                                this.subtitles_online.languages_editing = false;
                                window.focus(&this.focus_handle, cx);
                                cx.notify();
                            }))
                            .child(SharedString::from(pass_display)),
                    )
                    .child(action_button(
                        "set-osub-signin",
                        self.strings.t("settings-tab.opensubtitles.signin"),
                        false,
                        cx.listener(|this, _, _, cx| this.sign_in_opensubtitles(cx)),
                    ))
                    .when(has_session, |el| {
                        el.child(action_button(
                            "set-osub-signout",
                            self.strings.t("settings-tab.opensubtitles.signout"),
                            false,
                            cx.listener(|this, _, _, cx| this.sign_out_opensubtitles(cx)),
                        ))
                    }),
            );

        if let Some(ref notice) = self.subtitles_online.account_notice {
            card = card.child(
                div()
                    .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                    .text_color(pal.renk_1.to_hsla())
                    .child(SharedString::from(notice.clone())),
            );
        }
        card.into_any_element()
    }
}
