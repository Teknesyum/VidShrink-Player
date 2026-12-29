use vidshrink_core::setup::identity::NAME;
use vidshrink_core::setup::panel::{Button, Phase, STAGE_KEYS, StageState, VISIBLE_LINES, stages};
use windows_sys::Win32::Foundation::RECT;
use windows_sys::Win32::Graphics::Gdi::{
    DT_CENTER, DT_LEFT, DT_PATH_ELLIPSIS, DT_RIGHT, SetBkMode, TRANSPARENT,
};
use windows_sys::Win32::Graphics::GdiPlus::RectF;
use windows_sys::Win32::UI::WindowsAndMessaging::{DI_NORMAL, DrawIconEx};

use super::paint::{BACKGROUND, Canvas, Graphics, Pen, dim, faded, rect};
use super::window::{
    BUTTON_HEIGHT, CLOSE_AREA, CLOSE_SIZE, FOOTER_TOP, ICON_SIZE, MARGIN, Panel, WIDTH, button_area,
};

const STEP_TOP: i32 = 92;
const STEP_HEIGHT: i32 = 42;
const CIRCLE: i32 = 26;
const BAR_TOP: i32 = 314;
const BAR_HEIGHT: i32 = 8;
const PERCENT_WIDTH: i32 = 52;
const LOG_TOP: i32 = 334;
const LOG_LINE: i32 = 15;
const LOG_PAD: i32 = 6;
const FADED_LINES: usize = 3;
const SWEEP: i32 = 140;

const GLASS: u32 = 0xE60F_1117;
const TEXT: u32 = 0xFFFF_FFFF;
const CYAN: u32 = 0xFF4D_A6FF;
const PURPLE: u32 = 0xFFB6_8FFF;
const PINK: u32 = 0xFFDE_7EF1;
const PINK_TEXT: u32 = 0xFFFA_8CFF;
const SUCCESS: u32 = 0xFF66_F09A;
const MUTED: u32 = 0xFF8A_8F9A;
const EDGE: u32 = 0xB34D_A6FF;
const HAIRLINE: u32 = 0x334D_A6FF;
const RUNNING_FILL: u32 = 0x266F_B7FF;
const RGB: u32 = 0x00FF_FFFF;

fn circle_color(state: StageState) -> u32 {
    match state {
        StageState::Running => CYAN,
        StageState::Done => SUCCESS,
        StageState::Failed => PINK,
        _ => EDGE,
    }
}

fn name_color(state: StageState) -> u32 {
    match state {
        StageState::Running => TEXT,
        StageState::Done => CYAN,
        StageState::Failed => PINK_TEXT,
        _ => MUTED,
    }
}

impl Panel {
    pub fn draw(&mut self, canvas: Canvas, width: i32, height: i32) {
        canvas.fill(&rect(0, 0, width, height), BACKGROUND);
        let states = stages(
            self.phase,
            self.snapshot.percent,
            self.options.skip_shortcuts,
        );
        let bar = if self.phase == Phase::Done {
            100.0
        } else {
            self.snapshot.bar
        };
        self.shapes(&Graphics::new(canvas), &states, bar, width, height);
        // SAFETY: yüzey çizim boyunca canlıdır.
        unsafe { SetBkMode(canvas.0, TRANSPARENT as i32) };
        self.header(canvas, width);
        for (index, state) in states.into_iter().enumerate() {
            self.stage(canvas, index, state, width);
        }
        let percent = rect(
            width - self.scaled(MARGIN + PERCENT_WIDTH),
            self.scaled(BAR_TOP - 6),
            width - self.scaled(MARGIN),
            self.scaled(BAR_TOP + BAR_HEIGHT + 6),
        );
        let color = if self.phase == Phase::Failed {
            PINK_TEXT
        } else {
            CYAN
        };
        let text = format!("{}%", bar.floor() as i32);
        canvas.text(self.fonts.log, &text, color, percent, DT_RIGHT);
        self.log(canvas);
        self.footer(canvas);
        for (index, button) in self.choice.buttons.iter().enumerate() {
            self.button(canvas, index, *button);
        }
    }

    fn row(&self, x: i32, y: i32, width: i32, height: i32) -> RECT {
        rect(x, y, x + width.max(0), y + height)
    }

    fn shapes(&self, g: &Graphics, states: &[StageState], bar: f64, width: i32, height: i32) {
        let edge = self.scale as f32;
        let (width, height) = (width as f32, height as f32);
        g.rectangle(EDGE, 0.0, 0.0, width, edge);
        g.rectangle(EDGE, 0.0, height - edge, width, edge);
        g.rectangle(EDGE, 0.0, edge, edge, height - 2.0 * edge);
        g.rectangle(EDGE, width - edge, edge, edge, height - 2.0 * edge);
        g.smooth(true);
        for (index, state) in states.iter().enumerate() {
            self.circle(g, *state, index);
        }
        self.close_glyph(g);
        g.smooth(false);
        self.bar(g, bar);
        let left = self.px(MARGIN.into());
        let top = self.px(LOG_TOP.into());
        let inner = self.px((WIDTH - 2 * MARGIN).into());
        let tall = self.px((VISIBLE_LINES as i32 * LOG_LINE + 2 * LOG_PAD).into());
        g.rectangle(GLASS, left, top, inner, tall);
        g.rectangle(HAIRLINE, left, top, inner, edge);
    }

    fn circle(&self, g: &Graphics, state: StageState, index: usize) {
        let size = self.px(CIRCLE.into());
        let x = self.px(MARGIN.into());
        let y =
            self.px((STEP_TOP + index as i32 * STEP_HEIGHT + (STEP_HEIGHT - CIRCLE) / 2).into());
        let color = circle_color(state);
        let running = state == StageState::Running;
        if running || state == StageState::Failed {
            let pulse = if running && self.animate {
                0.65 + 0.35 * (self.shimmer * std::f64::consts::PI * 4.0).sin()
            } else {
                1.0
            };
            for ring in 1..=4 {
                let grow = self.px(f64::from(ring * 2));
                let alpha = (f64::from(0x30) * pulse / f64::from(ring)) as u32;
                let glow = (alpha << 24) | (color & RGB);
                g.disc(glow, x - grow, y - grow, size + 2.0 * grow);
            }
        }
        if matches!(state, StageState::Done | StageState::Failed) {
            g.disc(color, x, y, size);
        } else {
            g.disc(if running { RUNNING_FILL } else { GLASS }, x, y, size);
            let line = if state == StageState::Skipped {
                HAIRLINE
            } else {
                color
            };
            let thickness = if running { 1.5 } else { 1.0 };
            g.ring(&Pen::new(line, self.px(thickness)), x, y, size);
        }
        if state == StageState::Done {
            let r = size / 2.0;
            let (cx, cy) = (x + r, y + r);
            let pen = Pen::round(BACKGROUND, self.px(2.0));
            let low = (cx - 0.12 * r, cy + 0.32 * r);
            g.line(&pen, (cx - 0.42 * r, cy + 0.02 * r), low);
            g.line(&pen, low, (cx + 0.45 * r, cy - 0.3 * r));
        }
    }

    fn close_glyph(&self, g: &Graphics) {
        const INSET: i32 = 9;
        let (x, y, width, height) = CLOSE_AREA;
        let color = if self.phase.can_close() {
            MUTED
        } else {
            dim(MUTED, 0.3)
        };
        let pen = Pen::round(color, self.px(1.5));
        let at = |x: i32, y: i32| (self.px(x.into()), self.px(y.into()));
        let (left, top) = (x + INSET, y + INSET);
        let (right, bottom) = (x + width - INSET, y + height - INSET);
        g.line(&pen, at(left, top), at(right, bottom));
        g.line(&pen, at(right, top), at(left, bottom));
    }

    fn bar(&self, g: &Graphics, value: f64) {
        let x = self.px(MARGIN.into());
        let y = self.px(BAR_TOP.into());
        let width = self.px((WIDTH - 2 * MARGIN - PERCENT_WIDTH - 12).into());
        let height = self.px(BAR_HEIGHT.into());
        g.rectangle(GLASS, x, y, width, height);
        g.frame(&Pen::new(HAIRLINE, self.px(1.0)), x, y, width, height);
        let filled = (f64::from(width) * value.clamp(0.0, 100.0) / 100.0).round_ties_even() as f32;
        if filled <= 1.0 {
            return;
        }
        let failed = self.phase == Phase::Failed;
        let glow = if failed { PINK } else { PURPLE } & RGB;
        for ring in 1..=3u32 {
            let grow = self.px(f64::from(ring) * 1.5);
            let color = ((0x4D / ring) << 24) | glow;
            g.rectangle(color, x, y - grow, filled, height + 2.0 * grow);
        }
        if failed {
            g.rectangle(PINK, x, y, filled, height);
            return;
        }
        let area = |x, width| RectF {
            X: x,
            Y: y,
            Width: width,
            Height: height,
        };
        g.gradient(area(x - 1.0, width + 2.0), [CYAN, PURPLE, PINK], filled);
        if self.phase != Phase::Running || !self.animate {
            return;
        }
        let sweep = self.px(SWEEP.into());
        let light = x + self.shimmer.fract() as f32 * (filled + sweep) - sweep;
        g.shine(area(light, sweep), [RGB, 0x8CFF_FFFF, RGB], x, filled);
    }

    fn header(&self, canvas: Canvas, width: i32) {
        if !self.icon.is_null() {
            let size = self.scaled(ICON_SIZE);
            let (x, y) = (self.scaled(MARGIN), self.scaled(24));
            // SAFETY: yüzey ve simge çizim boyunca canlıdır.
            unsafe {
                DrawIconEx(
                    canvas.0,
                    x,
                    y,
                    self.icon,
                    size,
                    size,
                    0,
                    std::ptr::null_mut(),
                    DI_NORMAL,
                )
            };
        }
        let left = self.scaled(MARGIN + 54);
        let name = canvas.width(self.fonts.title, NAME);
        let (top, tall) = (self.scaled(20), self.scaled(30));
        let area = self.row(left, top, name + self.scaled(4), tall);
        canvas.text(self.fonts.title, NAME, TEXT, area, DT_LEFT);
        let title = self.texts.get("setup.panel.title");
        let area = self.row(left + name + self.scaled(7), top, self.scaled(300), tall);
        canvas.text(self.fonts.title, &title, CYAN, area, DT_LEFT);
        let (subtitle, color) = match self.phase {
            Phase::Running => (self.texts.get("setup.panel.running"), TEXT),
            Phase::Done if self.rehearsal => {
                (self.texts.get("setup.panel.rehearsal-done"), SUCCESS)
            }
            Phase::Done => (self.texts.get("setup.panel.done"), SUCCESS),
            Phase::Failed => (self.snapshot.step.clone(), PINK_TEXT),
            Phase::Ready => (self.texts.get("setup.panel.ready"), MUTED),
        };
        let room = width - left - self.scaled(MARGIN + CLOSE_SIZE + 8);
        let area = self.row(left, self.scaled(50), room, self.scaled(18));
        canvas.text(self.fonts.text, &subtitle, color, area, DT_LEFT);
    }

    fn stage(&self, canvas: Canvas, index: usize, state: StageState, width: i32) {
        let top = STEP_TOP + index as i32 * STEP_HEIGHT;
        let mark = match state {
            StageState::Failed => "!".to_owned(),
            StageState::Skipped => "–".to_owned(),
            StageState::Done => String::new(),
            _ => (index + 1).to_string(),
        };
        let bright = matches!(state, StageState::Failed | StageState::Running);
        let area = rect(
            self.scaled(MARGIN),
            self.scaled(top + (STEP_HEIGHT - CIRCLE) / 2),
            self.scaled(MARGIN + CIRCLE),
            self.scaled(top + (STEP_HEIGHT + CIRCLE) / 2),
        );
        let color = if bright { TEXT } else { MUTED };
        canvas.text(self.fonts.circle, &mark, color, area, DT_CENTER);
        let left = self.scaled(MARGIN + CIRCLE + 16);
        let room = width - left - self.scaled(MARGIN);
        let key = STAGE_KEYS[index];
        let area = self.row(left, self.scaled(top + 3), room, self.scaled(20));
        let name = self.texts.get(key);
        canvas.text(self.fonts.name, &name, name_color(state), area, DT_LEFT);
        let detail = if state == StageState::Running && !self.snapshot.step.is_empty() {
            self.snapshot.step.clone()
        } else {
            self.texts.get(&format!("{key}.detail"))
        };
        let color = if matches!(state, StageState::Pending | StageState::Skipped) {
            dim(MUTED, 0.75)
        } else {
            MUTED
        };
        let area = self.row(left, self.scaled(top + 23), room, self.scaled(18));
        canvas.text(self.fonts.text, &detail, color, area, DT_LEFT);
    }

    fn log(&self, canvas: Canvas) {
        let lines = &self.snapshot.lines;
        let left = self.scaled(MARGIN + 12);
        let room = self.scaled(WIDTH - MARGIN - 12) - left;
        let step = &self.snapshot.step;
        for (index, line) in lines.iter().enumerate() {
            let slot = VISIBLE_LINES - lines.len() + index;
            let failure =
                self.phase == Phase::Failed && !step.is_empty() && line.ends_with(step.as_str());
            let color = if failure {
                PINK_TEXT
            } else if index == lines.len() - 1 {
                TEXT
            } else {
                CYAN
            };
            let top = self.scaled(LOG_TOP + LOG_PAD + slot as i32 * LOG_LINE);
            let area = self.row(left, top, room, self.scaled(LOG_LINE));
            let color = faded(color, slot, FADED_LINES);
            canvas.text(self.fonts.log, line, color, area, DT_LEFT);
        }
    }

    fn footer(&mut self, canvas: Canvas) {
        let top = self.scaled(FOOTER_TOP);
        let bottom = top + self.scaled(BUTTON_HEIGHT);
        let font = self.fonts.text;
        let label = self.texts.get("setup.panel.location");
        let left = self.scaled(MARGIN);
        let label_width = canvas.width(font, &label);
        let area = rect(left, top, left + label_width + self.scaled(2), bottom);
        canvas.text(font, &label, MUTED, area, DT_LEFT);
        let buttons = self.scaled(button_area(0, self.choice.buttons.len()).0) - self.scaled(16);
        let change = self.texts.get("setup.panel.change");
        let change_width = self
            .phase
            .can_change_location()
            .then(|| canvas.width(self.fonts.link, &change));
        let path_left = left + label_width + self.scaled(8);
        let path_right = buttons - change_width.map_or(0, |width| width + self.scaled(14));
        let area = rect(path_left, top, path_right.max(path_left), bottom);
        let root = &self.options.install_root;
        canvas.text(font, root, TEXT, area, DT_LEFT | DT_PATH_ELLIPSIS);
        self.change = change_width.map(|width| {
            let used = canvas.width(font, root).min(area.right - area.left);
            (path_left + used + self.scaled(12), width + self.scaled(2))
        });
        if let Some((left, width)) = self.change {
            let color = if self.picking { MUTED } else { CYAN };
            let area = rect(left, top, left + width, bottom);
            canvas.text(self.fonts.link, &change, color, area, DT_LEFT);
        }
    }

    fn button(&self, canvas: Canvas, index: usize, button: Button) {
        let (x, y, width, height) = button_area(index, self.choice.buttons.len());
        let area = rect(
            self.scaled(x),
            self.scaled(y),
            self.scaled(x + width),
            self.scaled(y + height),
        );
        let enabled = button != Button::Installing;
        let primary = enabled && self.choice.primary == button;
        let line = self.scaled(1).max(1);
        let color = if enabled { CYAN } else { MUTED };
        if primary {
            canvas.fill(&area, CYAN);
        } else {
            canvas.fill(&area, BACKGROUND);
            canvas.outline(&area, line, color);
        }
        if self.focus == Some(index) {
            let gap = self.scaled(3);
            let around = rect(
                area.left - gap,
                area.top - gap,
                area.right + gap,
                area.bottom + gap,
            );
            canvas.outline(&around, line, TEXT);
        }
        let label = self.texts.get(match button {
            Button::Install => "setup.panel.install",
            Button::Installing => "setup.panel.installing",
            Button::Retry => "setup.panel.retry",
            Button::OpenApp => "setup.panel.open-app",
            Button::OpenLog => "setup.panel.open-log",
            Button::Close => "setup.panel.close",
        });
        let color = if primary { BACKGROUND } else { color };
        canvas.text(self.fonts.button, &label, color, area, DT_CENTER);
    }
}
