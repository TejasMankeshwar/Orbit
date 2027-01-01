use ratatui::style::Color;

use crate::cli::ThemeName;

#[derive(Debug, Clone, Copy)]
pub struct Theme {
    pub name: &'static str,
    pub ring_color: Color,
    pub core_color: Color,
    pub tether_color: Color,
    pub cpu_idle: Color,
    pub cpu_warm: Color,
    pub cpu_high: Color,
    pub cpu_alert: Color,
    pub mem_aura: Color,
    pub reticle: Color,
    pub label_normal: Color,
    pub label_selected: Color,
    pub hud_bg: Color,
    pub hud_fg: Color,
    pub accent: Color,
    pub muted: Color,
    pub danger: Color,
    pub border: Color,
}

impl Theme {
    pub fn from_name(name: ThemeName) -> Self {
        match name {
            ThemeName::Solar => Self {
                name: "solar",
                ring_color: Color::Rgb(58, 66, 86),
                core_color: Color::Rgb(255, 204, 102),
                tether_color: Color::Rgb(84, 96, 120),
                cpu_idle: Color::Rgb(92, 164, 184),
                cpu_warm: Color::Rgb(78, 205, 166),
                cpu_high: Color::Rgb(250, 189, 47),
                cpu_alert: Color::Rgb(255, 68, 68),
                mem_aura: Color::Rgb(211, 134, 195),
                reticle: Color::Rgb(255, 255, 255),
                label_normal: Color::Rgb(200, 210, 224),
                label_selected: Color::Rgb(255, 255, 255),
                hud_bg: Color::Rgb(20, 24, 34),
                hud_fg: Color::Rgb(226, 232, 240),
                accent: Color::Rgb(255, 194, 71),
                muted: Color::Rgb(120, 132, 152),
                danger: Color::Rgb(255, 76, 76),
                border: Color::Rgb(72, 82, 104),
            },
            ThemeName::Cyber => Self {
                name: "cyber",
                ring_color: Color::Rgb(42, 68, 92),
                core_color: Color::Rgb(0, 245, 255),
                tether_color: Color::Rgb(64, 108, 138),
                cpu_idle: Color::Rgb(72, 148, 210),
                cpu_warm: Color::Rgb(0, 255, 180),
                cpu_high: Color::Rgb(255, 174, 0),
                cpu_alert: Color::Rgb(255, 36, 118),
                mem_aura: Color::Rgb(192, 80, 255),
                reticle: Color::Rgb(0, 255, 255),
                label_normal: Color::Rgb(186, 230, 253),
                label_selected: Color::Rgb(0, 255, 255),
                hud_bg: Color::Rgb(10, 16, 28),
                hud_fg: Color::Rgb(220, 245, 255),
                accent: Color::Rgb(0, 245, 255),
                muted: Color::Rgb(96, 128, 156),
                danger: Color::Rgb(255, 48, 120),
                border: Color::Rgb(0, 168, 196),
            },
            ThemeName::Nord => Self {
                name: "nord",
                ring_color: Color::Rgb(67, 76, 94),
                core_color: Color::Rgb(136, 192, 208),
                tether_color: Color::Rgb(76, 86, 106),
                cpu_idle: Color::Rgb(129, 161, 193),
                cpu_warm: Color::Rgb(163, 190, 140),
                cpu_high: Color::Rgb(235, 203, 139),
                cpu_alert: Color::Rgb(191, 97, 106),
                mem_aura: Color::Rgb(180, 142, 173),
                reticle: Color::Rgb(236, 239, 244),
                label_normal: Color::Rgb(216, 222, 233),
                label_selected: Color::Rgb(236, 239, 244),
                hud_bg: Color::Rgb(46, 52, 64),
                hud_fg: Color::Rgb(229, 233, 240),
                accent: Color::Rgb(136, 192, 208),
                muted: Color::Rgb(118, 128, 148),
                danger: Color::Rgb(191, 97, 106),
                border: Color::Rgb(76, 86, 106),
            },
            ThemeName::Mono => Self {
                name: "mono",
                ring_color: Color::DarkGray,
                core_color: Color::White,
                tether_color: Color::DarkGray,
                cpu_idle: Color::Gray,
                cpu_warm: Color::White,
                cpu_high: Color::White,
                cpu_alert: Color::White,
                mem_aura: Color::Gray,
                reticle: Color::White,
                label_normal: Color::Gray,
                label_selected: Color::White,
                hud_bg: Color::Reset,
                hud_fg: Color::White,
                accent: Color::White,
                muted: Color::DarkGray,
                danger: Color::White,
                border: Color::Gray,
            },
        }
    }

    pub fn body_color(&self, cpu_pct: f32, cpu_alert: f32) -> Color {
        if cpu_pct >= cpu_alert {
            self.cpu_alert
        } else if cpu_pct >= 35.0 {
            self.cpu_high
        } else if cpu_pct >= 5.0 {
            self.cpu_warm
        } else {
            self.cpu_idle
        }
    }

    pub fn particle_color(&self, life: f32) -> Color {
        if self.name == "mono" {
            return if life > 0.35 {
                Color::White
            } else {
                Color::DarkGray
            };
        }
        if life > 0.78 {
            Color::Rgb(255, 255, 240)
        } else if life > 0.55 {
            Color::Rgb(255, 224, 96)
        } else if life > 0.32 {
            Color::Rgb(255, 138, 48)
        } else if life > 0.14 {
            Color::Rgb(220, 56, 48)
        } else {
            Color::Rgb(110, 110, 120)
        }
    }
}
