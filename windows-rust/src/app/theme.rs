//! The current Voice Room's look, from site/style.css: colours, type sizes, fonts.
use std::sync::Arc;

use eframe::egui::{self, text::LayoutJob, Color32, FontData, FontDefinitions, FontFamily, FontId, Galley, TextFormat};

pub const fn rgb(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

/// CSS color-mix(in srgb, a pct, b).
pub fn mix(a: Color32, pct: f32, b: Color32) -> Color32 {
    let m = |x: u8, y: u8| (x as f32 * pct + y as f32 * (1.0 - pct)).round() as u8;
    Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
}

/// CSS color-mix(in srgb, c pct, transparent): the colour at that opacity, blended as a browser blends.
/// (Premultiplied here, in plain sRGB numbers: egui 0.31's own from_rgba_unmultiplied premultiplies in
/// linear light, which makes every translucent colour come out far stronger than in the page.)
pub fn alpha(c: Color32, pct: f32) -> Color32 {
    let m = |x: u8| (x as f32 * pct).round() as u8;
    Color32::from_rgba_premultiplied(m(c.r()), m(c.g()), m(c.b()), (255.0 * pct).round() as u8)
}

/// The page's custom properties (:root in style.css).
#[derive(Clone, Copy)]
pub struct Pal {
    pub bg: Color32,
    pub surface: Color32,
    pub surface2: Color32,
    pub ink: Color32,
    pub ink2: Color32,
    pub muted: Color32,
    pub line: Color32,
    pub line2: Color32,
    pub control: Color32,
    pub seal: Color32,
    pub seal2: Color32,
    pub seal_ink: Color32,
    pub verify: Color32,
    pub warn: Color32,
    pub amber: Color32,
}

/// The page has one dark look and a slightly lighter one where the system asks for light
/// (@media (prefers-color-scheme: light)); the app follows the system the same way.
pub fn pal(system_light: bool) -> Pal {
    let mut p = Pal {
        bg: rgb(0x1b1e24),
        surface: rgb(0x232833),
        surface2: rgb(0x1F232B),
        ink: rgb(0xe9ebe7),
        ink2: rgb(0xC6CAD1),
        muted: rgb(0x8F95A1),
        line: rgb(0x454E60),
        line2: rgb(0x525C70),
        control: rgb(0x5A6273),
        seal: rgb(0x2bd4e8),
        seal2: rgb(0x7FE7F3),
        seal_ink: rgb(0x071316),
        verify: rgb(0x2FB89E),
        warn: rgb(0xD2685C),
        amber: rgb(0xd9a441),
    };
    if system_light {
        p.bg = rgb(0x242830);
        p.ink2 = rgb(0xCDD1D8);
        p.muted = rgb(0x9AA0AC);
        p.line = rgb(0x505A6E);
        p.line2 = rgb(0x5E6980);
        p.surface = rgb(0x2C323E);
        p.surface2 = rgb(0x282D36);
    }
    p
}

/// The sizes that follow the window's width in the page (its clamp() rules), in points.
#[derive(Clone, Copy)]
pub struct Sz {
    /// --step-0, the body text.
    pub body: f32,
    /// --step--1, labels and notes.
    pub small: f32,
    /// The cards' padding.
    pub pad: f32,
    /// The window is phone-narrow (the page's max-width: 400px rules).
    pub narrow: bool,
}

pub fn sz(width: f32) -> Sz {
    let vw = width / 100.0;
    Sz {
        body: (14.4 + 0.25 * vw).clamp(15.2, 16.8),
        small: (11.84 + 0.2 * vw).clamp(12.48, 13.76),
        pad: (12.8 + 2.0 * vw).clamp(20.0, 28.0),
        narrow: width <= 400.0,
    }
}

pub fn sans(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("sans".into()))
}

#[allow(dead_code)]
pub fn sans_bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("sans-bold".into()))
}

pub fn mono(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("mono".into()))
}

pub fn mono_semi(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("mono-semi".into()))
}

/// One line of text, laid out; `spacing` is extra space between letters in points (CSS letter-spacing).
pub fn line(ui: &egui::Ui, text: &str, font: FontId, color: Color32, spacing: f32) -> Arc<Galley> {
    let mut job = LayoutJob::single_section(text.to_owned(), TextFormat { font_id: font, color, extra_letter_spacing: spacing, ..Default::default() });
    job.wrap.max_width = f32::INFINITY;
    ui.fonts(|f| f.layout_job(job))
}

/// Text that wraps at `width`, with the CSS line-height given as a factor of the font size.
pub fn para(ui: &egui::Ui, text: &str, font: FontId, color: Color32, spacing: f32, width: f32, line_height: f32) -> Arc<Galley> {
    let size = font.size;
    let mut job = LayoutJob::single_section(
        text.to_owned(),
        TextFormat { font_id: font, color, extra_letter_spacing: spacing, line_height: Some(size * line_height), ..Default::default() },
    );
    job.wrap.max_width = width;
    ui.fonts(|f| f.layout_job(job))
}

/// A paragraph made of parts with their own font and colour ("Joining as <strong>Anna</strong>"); a part
/// may be underlined (a link inside a text).
pub fn rich(ui: &egui::Ui, parts: &[(&str, FontId, Color32, bool)], width: f32, line_height: f32) -> Arc<Galley> {
    let mut job = LayoutJob::default();
    for (text, font, color, underline) in parts {
        let size = font.size;
        job.append(
            text,
            0.0,
            TextFormat {
                font_id: font.clone(),
                color: *color,
                line_height: Some(size * line_height),
                underline: if *underline { egui::Stroke::new(1.0_f32, *color) } else { egui::Stroke::NONE },
                ..Default::default()
            },
        );
    }
    job.wrap.max_width = width;
    ui.fonts(|f| f.layout_job(job))
}

/// The page's fonts: Calibri where the system has it (Windows), else its metric twin Carlito, for the
/// text; Inconsolata, the page's own file, for the labels.
pub fn fonts() -> FontDefinitions {
    let mut f = FontDefinitions::default();
    let mut add = |name: &str, data: FontData| {
        f.font_data.insert(name.to_owned(), Arc::new(data));
    };
    add("carlito", FontData::from_static(include_bytes!("../../assets/fonts/Carlito-Regular.ttf")));
    add("carlito-bold", FontData::from_static(include_bytes!("../../assets/fonts/Carlito-Bold.ttf")));
    add("inconsolata", FontData::from_static(include_bytes!("../../assets/fonts/Inconsolata-Regular.ttf")));
    add("inconsolata-semi", FontData::from_static(include_bytes!("../../assets/fonts/Inconsolata-SemiBold.ttf")));
    let mut sans = vec!["carlito".to_owned()];
    let mut bold = vec!["carlito-bold".to_owned()];
    if let Some(dir) = std::env::var_os("WINDIR").map(|w| std::path::PathBuf::from(w).join("Fonts")) {
        if let Ok(bytes) = std::fs::read(dir.join("calibri.ttf")) {
            add("calibri", FontData::from_owned(bytes));
            sans.insert(0, "calibri".to_owned());
        }
        if let Ok(bytes) = std::fs::read(dir.join("calibrib.ttf")) {
            add("calibri-bold", FontData::from_owned(bytes));
            bold.insert(0, "calibri-bold".to_owned());
        }
    }
    // egui's own fonts stay last in every family, for signs the page's fonts lack
    let rest = f.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let with = |first: Vec<String>| first.into_iter().chain(rest.iter().cloned()).collect::<Vec<_>>();
    f.families.insert(FontFamily::Name("sans".into()), with(sans.clone()));
    f.families.insert(FontFamily::Name("sans-bold".into()), with(bold));
    f.families.insert(FontFamily::Name("mono".into()), with(vec!["inconsolata".to_owned()]));
    f.families.insert(FontFamily::Name("mono-semi".into()), with(vec!["inconsolata-semi".to_owned()]));
    f.families.insert(FontFamily::Proportional, with(sans));
    f
}

/// egui's own parts (the pop-up lists, the text cursor and selection) in the page's colours, for the
/// system's dark and light setting alike.
pub fn apply(ctx: &egui::Context) {
    for (theme, light) in [(egui::Theme::Dark, false), (egui::Theme::Light, true)] {
        let p = pal(light);
        let mut v = egui::Visuals::dark();
        v.panel_fill = p.bg;
        v.window_fill = p.surface;
        v.window_stroke = egui::Stroke::new(1.0_f32, p.line);
        v.window_corner_radius = egui::CornerRadius::same(12);
        v.menu_corner_radius = egui::CornerRadius::same(12);
        v.popup_shadow = egui::Shadow { offset: [0, 14], blur: 34, spread: 0, color: Color32::from_black_alpha(122) };
        v.selection.bg_fill = alpha(p.seal, 0.35);
        v.selection.stroke = egui::Stroke::new(1.0_f32, p.ink);
        v.text_cursor.stroke = egui::Stroke::new(1.5_f32, p.ink);
        v.extreme_bg_color = p.surface2;
        v.override_text_color = Some(p.ink);
        ctx.set_visuals_of(theme, v);
    }
    ctx.all_styles_mut(|s| {
        s.spacing.menu_margin = egui::Margin::same(6);
        s.spacing.scroll = egui::style::ScrollStyle::thin();
    });
}
