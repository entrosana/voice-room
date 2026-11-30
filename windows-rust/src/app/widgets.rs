//! The page's controls, drawn by hand so they look as in the current Voice Room (site/style.css).
use std::sync::Arc;

use eframe::egui::{
    self, pos2, vec2, Color32, CornerRadius, CursorIcon, Frame, Galley, ImageSource, Margin, Pos2, Rect, Response, Sense, Shape, Stroke,
    StrokeKind, Ui, Vec2,
};

use crate::shadow;
use crate::theme::{self, alpha, mix, Pal, Sz};

/// The page's icons (assets/icons, taken from site/index.php by assets/prepare.py). White; tinted when drawn.
pub mod icons {
    use eframe::egui::{include_image, ImageSource};

    pub fn mic() -> ImageSource<'static> {
        include_image!("../../assets/icons/mic.svg")
    }
    pub fn mic_off() -> ImageSource<'static> {
        include_image!("../../assets/icons/mic-off.svg")
    }
    pub fn leave() -> ImageSource<'static> {
        include_image!("../../assets/icons/leave.svg")
    }
    pub fn options() -> ImageSource<'static> {
        include_image!("../../assets/icons/options.svg")
    }
    pub fn chevron() -> ImageSource<'static> {
        include_image!("../../assets/icons/chevron.svg")
    }
    pub fn check() -> ImageSource<'static> {
        include_image!("../../assets/icons/check.svg")
    }
    pub fn lock() -> ImageSource<'static> {
        include_image!("../../assets/icons/lock.svg")
    }
    pub fn entrosana() -> ImageSource<'static> {
        include_image!("../../assets/icons/entrosana.svg")
    }
}

/// Test aid (VOICEROOM_BOXES=file): where the window puts its parts, under names close to the page's own
/// (its CSS selectors), written out with the window's picture (VOICEROOM_SHOT). test/layout.sh lays them
/// beside the page's boxes as the browser reports them: the two must agree to the pixel.
pub mod boxes {
    use std::sync::{Mutex, OnceLock};

    use eframe::egui::Rect;

    static LIST: Mutex<Vec<(String, Rect)>> = Mutex::new(Vec::new());

    fn file() -> Option<&'static std::ffi::OsString> {
        static FILE: OnceLock<Option<std::ffi::OsString>> = OnceLock::new();
        FILE.get_or_init(|| std::env::var_os("VOICEROOM_BOXES")).as_ref()
    }

    /// A new frame: what the last one noted is old.
    pub fn begin() {
        if file().is_some() {
            if let Ok(mut l) = LIST.lock() {
                l.clear();
            }
        }
    }

    /// Whether boxes are noted at all (VOICEROOM_BOXES): to skip building a name that nobody reads.
    pub fn on() -> bool {
        file().is_some()
    }

    /// VOICEROOM_BOXES_EVERY=1 as well: the boxes are written after every frame, not only with the picture,
    /// so a test can find a button while the app runs and click it (test/calls.js, the owner's Remove).
    pub fn every() -> bool {
        static EVERY: OnceLock<bool> = OnceLock::new();
        *EVERY.get_or_init(|| file().is_some() && std::env::var_os("VOICEROOM_BOXES_EVERY").is_some())
    }

    pub fn mark(name: &str, rect: Rect) {
        if file().is_some() {
            if let Ok(mut l) = LIST.lock() {
                l.push((name.to_string(), rect));
            }
        }
    }

    /// The last frame's boxes as JSON: [{"name", "x", "y", "w", "h"}, ...], in the order they were drawn.
    pub fn write() {
        let (Some(path), Ok(l)) = (file(), LIST.lock()) else { return };
        let rows: Vec<String> = l.iter().map(|(n, r)| format!("{{\"name\":{:?},\"x\":{:.2},\"y\":{:.2},\"w\":{:.2},\"h\":{:.2}}}", n, r.min.x, r.min.y, r.width(), r.height())).collect();
        if let Err(e) = std::fs::write(path, format!("[\n{}\n]\n", rows.join(",\n"))) {
            log::warn!("boxes not written: {e}");
        }
    }
}

pub fn icon(ui: &Ui, src: ImageSource<'static>, rect: Rect, tint: Color32) {
    egui::Image::new(src).tint(tint).paint_at(ui, rect);
}

/// The chevron of the drop-downs, turned upside down while open.
pub fn chevron(ui: &Ui, center: Pos2, color: Color32, open: bool) {
    let rect = Rect::from_center_size(center, vec2(12.0, 8.0));
    let mut image = egui::Image::new(icons::chevron()).tint(color);
    if open {
        image = image.rotate(std::f32::consts::PI, Vec2::splat(0.5));
    }
    image.paint_at(ui, rect);
}

/// A text's line height as CSS has it and its font's own row height, both in points.
fn lines_of(galley: &Galley) -> (f32, f32) {
    let first = galley.rows.first().and_then(|r| r.glyphs.first());
    first.map(|g| (g.line_height, g.font_height)).unwrap_or((galley.size().y, galley.size().y))
}

/// How high the box is that CSS gives a laid-out text: its lines times its line-height, to the
/// fraction (the layout itself rounds every line to whole pixels).
pub fn text_height(galley: &Galley) -> f32 {
    galley.rows.len().max(1) as f32 * lines_of(galley).0
}

/// A font's letter box as a browser takes it for setting a line, in screen pixels: so much above the
/// baseline and so much below, each rounded to a whole pixel. (No font the app loads has a gap between
/// lines in the numbers read here, see theme::fonts.)
fn letter_box(g: &egui::epaint::text::Glyph, ppp: f32) -> (f32, f32) {
    ((g.font_impl_ascent * ppp).round(), ((g.font_impl_height - g.font_impl_ascent) * ppp).round())
}

/// Where a browser puts the baseline of a line of text, in screen pixels: the line box (its top at
/// `line_top`, `line_height` high) starts on a whole pixel, and the baseline lies
/// floor((line height + letters above - letters below) / 2) under that. Not the same as putting the letters
/// in the middle of the line and rounding: the two differ by a pixel in about every third line.
fn baseline_px(line_top: f32, line_height: f32, (up, down): (f32, f32), ppp: f32) -> f32 {
    (line_top * ppp).round() + ((line_height * ppp + up - down) / 2.0).floor()
}

/// How far down a laid-out text must be painted for the letters of its row `i` to stand on a browser's
/// baseline, when the text's box (lines of `line` height) starts at `top`. None: the row is empty.
fn row_at(galley: &Galley, i: usize, top: f32, line: f32, ppp: f32) -> Option<f32> {
    let g = galley.rows.get(i)?.glyphs.first()?;
    Some((baseline_px(top + i as f32 * line, line, letter_box(g, ppp), ppp) - (g.pos.y * ppp).round()) / ppp)
}

/// Where to paint a one-line text so that it stands as in a CSS line box `line_height` high whose middle
/// is at `center_y` (a label in a row of a grid, a button's word).
pub fn mid(ctx: &egui::Context, center_y: f32, line_height: f32, galley: &Galley) -> f32 {
    row_at(galley, 0, center_y - line_height / 2.0, line_height, ctx.pixels_per_point()).unwrap_or(center_y - galley.size().y / 2.0)
}

/// The same for a line at the page's usual line-height, 1.6 times its font size.
pub fn mid16(ctx: &egui::Context, center_y: f32, galley: &Galley) -> f32 {
    let size = galley.job.sections.first().map(|s| s.format.font_id.size).unwrap_or(galley.size().y);
    mid(ctx, center_y, size * 1.6, galley)
}

/// Paints a laid-out text into the box that starts at `at`, as a browser sets its lines: each line's
/// letters on the browser's baseline (see `baseline_px`), and under the parts marked as links (theme::rich)
/// a line 3 px below that baseline (the page's text-underline-offset).
pub fn paint_text(painter: &egui::Painter, at: Pos2, galley: Arc<Galley>) {
    let ppp = painter.ctx().pixels_per_point();
    let (line, _) = lines_of(&galley);
    let down: Vec<Option<f32>> = (0..galley.rows.len()).map(|i| row_at(&galley, i, at.y, line, ppp)).collect();
    let first = down.iter().flatten().next().copied().unwrap_or(at.y);
    for (row, row_down) in galley.rows.iter().zip(&down) {
        let top = row_down.unwrap_or(first);
        let mut run: Option<(f32, f32, f32, Color32)> = None; // from x, to x, the baseline, the colour
        for g in &row.glyphs {
            let mark = galley.job.sections[g.section_index as usize].format.underline;
            if mark.color == Color32::TRANSPARENT {
                continue;
            }
            let (from, to) = (g.pos.x, g.pos.x + g.advance_width);
            run = Some(match run {
                Some((a, b, y, c)) if (from - b).abs() < 0.5 => (a, to, y, c),
                Some((a, b, y, c)) => {
                    painter.hline(at.x + a..=at.x + b, top + y + 3.5, Stroke::new(1.0_f32, c));
                    (from, to, g.pos.y, mark.color)
                }
                None => (from, to, g.pos.y, mark.color),
            });
        }
        if let Some((a, b, y, c)) = run {
            painter.hline(at.x + a..=at.x + b, top + y + 3.5, Stroke::new(1.0_f32, c));
        }
    }
    if down.iter().flatten().all(|d| (d - first).abs() < 0.01) {
        painter.galley(pos2(at.x, first), galley, Color32::WHITE);
        return;
    }
    // rows that want different places (a pixel apart, by the rounding): each painted by itself, cut to its line
    let edge = |i: usize| ((at.y + i as f32 * line) * ppp).round() / ppp;
    for (i, row_down) in down.iter().enumerate() {
        let Some(d) = row_down else { continue };
        let band = Rect::from_min_max(pos2(f32::NEG_INFINITY, edge(i)), pos2(f32::INFINITY, edge(i + 1)));
        painter.with_clip_rect(band.intersect(painter.clip_rect())).galley(pos2(at.x, *d), galley.clone(), Color32::WHITE);
    }
}

/// Draws a laid-out text at the cursor in the box CSS gives it (see `text_height`, `paint_text`).
pub fn text(ui: &mut Ui, galley: Arc<Galley>) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(galley.size().x, text_height(&galley)), Sense::hover());
    paint_text(ui.painter(), rect.min, galley);
    resp
}

/// The same for a text with a link in it: its box, whether it was clicked, and where the laid-out text
/// itself begins (for asking it which letter is under the pointer).
pub fn text_click(ui: &mut Ui, galley: Arc<Galley>) -> (Response, Pos2) {
    let (rect, resp) = ui.allocate_exact_size(vec2(galley.size().x, text_height(&galley)), Sense::click());
    let (line, _) = lines_of(&galley);
    let begins = row_at(&galley, 0, rect.min.y, line, ui.ctx().pixels_per_point()).unwrap_or(rect.min.y);
    paint_text(ui.painter(), rect.min, galley);
    (resp, pos2(rect.min.x, begins))
}

/// The pills' height (.primary, .ctl): the label's line (0.95rem at 1.6), 0.85em above and below, the
/// border, as the browser adds them up.
const PILL: f32 = 52.125;

/// .card
pub fn card<R>(ui: &mut Ui, p: &Pal, s: &Sz, add: impl FnOnce(&mut Ui) -> R) -> R {
    card_named(ui, p, s, ".card", add)
}

/// .card, with the name the layout check knows it by ("#join", "#room").
pub fn card_named<R>(ui: &mut Ui, p: &Pal, s: &Sz, name: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    let under = ui.painter().add(Shape::Noop);
    // A frame's margin is whole pixels. The page's padding is not (22.19 px in a 470 px window), and a
    // fifth of a pixel decides on which pixel a border inside the card lands: the rest is space inside.
    let whole = s.pad.floor();
    let rest = s.pad - whole;
    let out = Frame::new()
        .fill(p.surface)
        .stroke(Stroke::new(1.0_f32, p.line))
        .corner_radius(14)
        .inner_margin(Margin::same(whole as i8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.add_space(rest);
            let inner = ui
                .horizontal(|ui| {
                    ui.add_space(rest);
                    ui.vertical(|ui| {
                        ui.set_width(ui.available_width() - rest);
                        add(ui)
                    })
                    .inner
                })
                .inner;
            ui.add_space(rest);
            inner
        });
    ui.painter().set(under, shadow::card(ui.ctx(), out.response.rect, 14.0));
    boxes::mark(name, out.response.rect);
    out.inner
}

/// .primary: the cyan pill ("Join").
pub fn primary(ui: &mut Ui, p: &Pal, icon_src: Option<ImageSource<'static>>, label: &str, enabled: bool) -> Response {
    let size = 15.2;
    let g = theme::line(ui, label, theme::mono_semi(size), p.seal_ink, 0.04 * size);
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), PILL), if enabled { Sense::click() } else { Sense::hover() });
    boxes::mark(".primary", rect);
    let resp = if enabled { resp.on_hover_cursor(CursorIcon::PointingHand) } else { resp };
    if ui.is_rect_visible(rect) {
        let fill = if !enabled { mix(p.seal, 0.6, p.surface) } else if resp.hovered() { p.seal2 } else { p.seal };
        let round = CornerRadius::same(27);
        let rect = if resp.is_pointer_button_down_on() { rect.translate(vec2(0.0, 1.0)) } else { rect };
        // box-shadow: 0 6px 18px -8px seal 55 % (a disabled button is 60 % there, its glow with it)
        let glow = alpha(p.seal, if enabled { 0.55 } else { 0.55 * 0.6 });
        ui.painter().add(shadow::outer(ui.ctx(), rect, rect.height() / 2.0, vec2(0.0, 6.0), 18.0, -8.0, glow));
        ui.painter().rect_filled(rect, round, fill);
        let gap = if icon_src.is_some() { 18.0 + 0.55 * size } else { 0.0 };
        let mut x = rect.center().x - (gap + g.size().x) / 2.0;
        if let Some(src) = icon_src {
            icon(ui, src, Rect::from_min_size(pos2(x, rect.center().y - 9.0), vec2(18.0, 18.0)), p.seal_ink);
            x += gap;
        }
        ui.painter().galley(pos2(x, mid16(ui.ctx(), rect.center().y, &g)), g, p.seal_ink);
    }
    resp
}

#[derive(Clone, Copy, PartialEq)]
pub enum Ctl {
    Plain,
    /// .ctl.off: the microphone is muted
    Off,
    /// .ctl.danger: Leave
    Danger,
}

/// What a browser shows for a `title`: a small note beside the pointer once it rests on the control.
pub fn hint(resp: Response, p: &Pal, s: &Sz, words: &str) -> Response {
    resp.on_hover_ui(|ui| {
        let width = theme::para(ui, words, theme::sans(s.small), p.ink, 0.0, f32::INFINITY, 1.5).size().x.min(280.0);
        text(ui, theme::para(ui, words, theme::sans(s.small), p.ink, 0.0, width, 1.5));
    })
}

/// .ctl: the outlined pills under the people ("Mute", "Leave").
pub fn ctl(ui: &mut Ui, p: &Pal, icon_src: Option<ImageSource<'static>>, label: &str, kind: Ctl, width: f32) -> Response {
    let size = 15.2;
    let color = if kind == Ctl::Plain { p.ink } else { p.warn };
    let g = theme::line(ui, label, theme::mono(size), color, 0.04 * size);
    let (rect, resp) = ui.allocate_exact_size(vec2(width, PILL), Sense::click());
    boxes::mark(".ctl", rect);
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    if ui.is_rect_visible(rect) {
        let round = CornerRadius::same(27);
        let rect = if resp.is_pointer_button_down_on() { rect.translate(vec2(0.0, 1.0)) } else { rect };
        let border = match kind {
            Ctl::Off => p.warn,
            Ctl::Danger if resp.hovered() => p.warn,
            _ if resp.hovered() => p.muted,
            _ => p.control,
        };
        if kind == Ctl::Off {
            ui.painter().rect_filled(rect, round, alpha(p.warn, 0.12));
        }
        ui.painter().rect_stroke(rect, round, Stroke::new(1.0_f32, border), StrokeKind::Inside);
        let gap = if icon_src.is_some() { 18.0 + 0.55 * size } else { 0.0 };
        let x = rect.center().x - (gap + g.size().x) / 2.0;
        if let Some(src) = icon_src {
            icon(ui, src, Rect::from_min_size(pos2(x, rect.center().y - 9.0), vec2(18.0, 18.0)), color);
        }
        ui.painter().galley(pos2(x + gap, mid16(ui.ctx(), rect.center().y, &g)), g, color);
    }
    resp
}

/// .linkbtn: small underlined text ("Copy link to this room").
pub fn link(ui: &mut Ui, p: &Pal, s: &Sz, label: &str) -> Response {
    link_at(ui, p, s, label, false, false)
}

/// .linkbtn as a block under a form ("Cancel", "Back"): in the middle, 14 px under what is above it;
/// `warn` is .warnlink ("Delete my private room").
pub fn link_block(ui: &mut Ui, p: &Pal, s: &Sz, label: &str, warn: bool) -> Response {
    ui.add_space(14.0);
    link_at(ui, p, s, label, true, warn)
}

fn link_at(ui: &mut Ui, p: &Pal, s: &Sz, label: &str, centered: bool, warn: bool) -> Response {
    // underlined text that wraps where the card ends (a long one must not widen what holds it)
    let lay = |ui: &Ui, color: Color32| theme::rich(ui, &[(label, theme::sans(s.small), color, true)], ui.available_width(), 1.6);
    let first = lay(ui, p.muted);
    let size = vec2(first.size().x, text_height(&first));
    let (rect, resp) = if centered {
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), size.y), Sense::hover());
        let rect = Rect::from_min_size(pos2(row.center().x - size.x / 2.0, row.min.y), size);
        (rect, ui.interact(rect, ui.id().with(("link", label)), Sense::click()))
    } else {
        ui.allocate_exact_size(size, Sense::click())
    };
    boxes::mark(".linkbtn", rect);
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    let color = if warn { p.warn } else if resp.hovered() { p.ink2 } else { p.muted };
    let g = lay(ui, color);
    paint_text(ui.painter(), rect.min, g);
    resp
}

/// label + input, as the page's form fields.
pub fn field(ui: &mut Ui, p: &Pal, s: &Sz, label: &str, value: &mut String, password: bool, limit: usize) -> Response {
    field_with(ui, p, s, label, value, password, limit, "", 17.6)
}

/// The same with a hint shown while it is empty, and its own space underneath.
#[allow(clippy::too_many_arguments)]
pub fn field_with(ui: &mut Ui, p: &Pal, s: &Sz, label: &str, value: &mut String, password: bool, limit: usize, hint: &str, below: f32) -> Response {
    let l = text(ui, theme::para(ui, label, theme::sans(s.small), p.ink2, 0.0, ui.available_width(), 1.6));
    boxes::mark("label", l.rect);
    ui.add_space(5.6);
    // the page's input: 16 px text, 0.62em above and below, 0.75em beside, a 1 px border: 40.81 px high
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), INPUT), Sense::hover());
    boxes::mark("input", rect);
    ui.painter().rect_filled(rect, 4, p.surface2);
    ui.painter().add(shadow::well(ui.ctx(), rect, 4.0));
    ui.painter().rect_stroke(rect, 4, Stroke::new(1.0_f32, p.control), StrokeKind::Inside);
    let row = ui.fonts(|f| f.row_height(&theme::sans(16.0)));
    let inner = Rect::from_min_max(pos2(rect.min.x + 13.0, rect.center().y - row / 2.0), pos2(rect.max.x - 13.0, rect.center().y + row / 2.0));
    let mut within = ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(egui::Layout::left_to_right(egui::Align::Center)));
    let edit = within.add(
        egui::TextEdit::singleline(value)
            .id_salt(label)
            .password(password)
            .frame(false)
            .margin(Margin::ZERO)
            .char_limit(limit)
            .desired_width(inner.width())
            .font(theme::sans(16.0))
            .hint_text(egui::RichText::new(hint).font(theme::sans(16.0)).color(p.muted))
            .text_color(p.ink),
    );
    if edit.has_focus() {
        ui.painter().rect_stroke(rect.expand(1.0), 5, Stroke::new(2.0_f32, p.seal), StrokeKind::Outside);
    }
    ui.add_space(below);
    edit
}

/// The page's input box (see `field_with`).
const INPUT: f32 = 40.81;

/// input.link: a link to read, select and copy, never to change.
pub fn link_field(ui: &mut Ui, p: &Pal, s: &Sz, label: &str, value: &str) {
    if !label.is_empty() {
        text(ui, theme::para(ui, label, theme::sans(s.small), p.ink2, 0.0, ui.available_width(), 1.6));
        ui.add_space(5.6);
    }
    let mut shown: &str = value;
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), INPUT), Sense::hover());
    ui.painter().rect_filled(rect, 4, p.surface2);
    ui.painter().add(shadow::well(ui.ctx(), rect, 4.0));
    ui.painter().rect_stroke(rect, 4, Stroke::new(1.0_f32, p.control), StrokeKind::Inside);
    let row = ui.fonts(|f| f.row_height(&theme::mono(14.0)));
    let inner = Rect::from_min_max(pos2(rect.min.x + 13.0, rect.center().y - row / 2.0), pos2(rect.max.x - 13.0, rect.center().y + row / 2.0));
    let mut within = ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(egui::Layout::left_to_right(egui::Align::Center)));
    within.add(
        egui::TextEdit::singleline(&mut shown)
            .id_salt(("link", label))
            .frame(false)
            .margin(Margin::ZERO)
            .desired_width(inner.width())
            .font(theme::mono(14.0))
            .text_color(p.seal2),
    );
    ui.add_space(17.6);
}

/// .check: a tick box with its label; a click anywhere on it flips it.
pub fn checkbox(ui: &mut Ui, p: &Pal, s: &Sz, label: &str, value: &mut bool) -> Response {
    // (the page's 4 px above it never show: they fall into the larger margin of the field or note above)
    let (side, gap) = (13.0, 0.6 * s.small);
    let g = theme::para(ui, label, theme::sans(s.small), p.ink2, 0.0, ui.available_width() - side - gap, 1.6);
    let h = text_height(&g).max(side + 0.3 * s.small);
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::click());
    boxes::mark(".check", rect);
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    if resp.clicked() {
        *value = !*value;
    }
    let b = Rect::from_min_size(pos2(rect.min.x, rect.min.y + 0.3 * s.small), Vec2::splat(side));
    if *value {
        ui.painter().rect_filled(b, 2, p.seal);
        let at = |x: f32, y: f32| pos2(b.min.x + x, b.min.y + y);
        ui.painter().add(egui::Shape::line(vec![at(3.0, 6.8), at(5.4, 9.2), at(10.0, 3.9)], Stroke::new(1.7_f32, p.seal_ink)));
    } else {
        ui.painter().rect_filled(b, 2, p.surface2);
        ui.painter().rect_stroke(b, 2, Stroke::new(1.0_f32, if resp.hovered() { p.muted } else { p.control }), StrokeKind::Inside);
    }
    paint_text(ui.painter(), pos2(b.max.x + gap, rect.min.y), g);
    ui.add_space(16.0);
    resp
}

/// .switch: on / off ("Tell me when someone joins").
pub fn switch(ui: &mut Ui, p: &Pal, on: bool, enabled: bool) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(46.0, 26.0), if enabled { Sense::click() } else { Sense::hover() });
    boxes::mark(".switch", rect);
    let resp = if enabled { resp.on_hover_cursor(CursorIcon::PointingHand) } else { resp };
    let t = ui.ctx().animate_bool_with_time(resp.id, on, 0.15);
    let fade = |c: Color32| if enabled { c } else { mix(c, 0.5, p.surface) };
    ui.painter().rect_filled(rect, 13, fade(mix(mix(p.seal, 0.22, p.surface2), t, p.surface2)));
    ui.painter().rect_stroke(rect, 13, Stroke::new(1.0_f32, fade(mix(p.seal, t, p.control))), StrokeKind::Inside);
    ui.painter().circle_filled(pos2(rect.min.x + 4.0 + 9.0 + 20.0 * t, rect.center().y), 9.0, fade(mix(p.seal, t, p.muted)));
    resp
}

/// How wide a small outlined pill with this label is.
pub fn small_ctl_width(ui: &Ui, s: &Sz, label: &str) -> f32 {
    theme::line(ui, label, theme::mono(s.small), Color32::WHITE, 0.04 * s.small).size().x + 2.0 * s.small + 2.0
}

/// .ctl.small: a small outlined pill ("Copy link", "Save name"). `warn` colours its text.
pub fn small_ctl(ui: &mut Ui, p: &Pal, s: &Sz, label: &str, warn: bool) -> Response {
    let color = if warn { p.warn } else { p.ink };
    let g = theme::line(ui, label, theme::mono(s.small), color, 0.04 * s.small);
    let size = vec2(g.size().x + 2.0 * s.small + 2.0, (s.small * 2.5 + 2.0).round());
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    boxes::mark(".ctl.small", rect);
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    let rect = if resp.is_pointer_button_down_on() { rect.translate(vec2(0.0, 1.0)) } else { rect };
    let border = if resp.hovered() { if warn { p.warn } else { p.muted } } else { p.control };
    ui.painter().rect_stroke(rect, CornerRadius::same(255), Stroke::new(1.0_f32, border), StrokeKind::Inside);
    ui.painter().galley(rect.center() - g.size() / 2.0, g, color);
    resp
}

/// The number on the account pill: how many asked to be your contact and wait for your answer (0.6.3, the
/// owner: «also make a info number showing on account name if there is a contact request»). Nothing at 0,
/// "9+" above 9.
pub fn badge_text(n: usize) -> Option<String> {
    match n {
        0 => None,
        1..=9 => Some(n.to_string()),
        _ => Some("9+".to_string()),
    }
}

/// The request number's red, as Telegram's notification badge (0.6.4, the owner 2026-11-24 ~22:30, with his phone's
/// launcher badges as the example; the page and Android use the same): #E53935 under a bold white number.
pub const BADGE_RED: Color32 = Color32::from_rgb(0xE5, 0x39, 0x35);

/// .acct-btn: the pill in the top right corner ("Individual login", or your name once logged in); it shows the
/// name alone. `count`: open contact requests, a red badge with a bold white number in the UI's sans on the
/// pill's top-left outer corner, half outside it, like a phone app's badge (0.6.4, the owner: «i want it like this
/// on the left outer corner»; the page's .acct-btn.news::after: top and left -.7em, 1.6em round, font .78em;
/// Android's acctBadge). A circle for 1 to 9, a pill for "9+". 0.6.3 drew it after the name, in the room's colour.
pub fn account_pill(ui: &mut Ui, p: &Pal, s: &Sz, label: &str, logged_in: bool, count: usize, max_width: f32) -> Response {
    let pad = s.small;
    let room = (max_width - 2.0 * pad - 2.0).max(40.0);
    let plain = clipped(ui, label, theme::mono(s.small), p.ink2, 0.04 * s.small, room);
    let size = vec2(plain.size().x + 2.0 * pad + 2.0, (s.small * 2.5 + 2.0).round());
    let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), size.y.max(34.0)), Sense::hover());
    let rect = Rect::from_min_size(pos2(row.max.x - size.x, row.min.y), size);
    boxes::mark(".acct-btn", rect);
    let mut resp = ui.interact(rect, ui.id().with("acct"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
    // the badge's box, in the page's em of it (.78 of the pill's text): a click on it is a click on the pill
    let em = 0.78 * s.small;
    let badge = badge_text(count).map(|t| {
        let n = theme::line(ui, &t, theme::sans_bold(em), Color32::WHITE, 0.0);
        let h = (1.6 * em).round();
        let w = (n.size().x + 0.7 * em).max(h).round();
        (Rect::from_min_size(pos2(rect.min.x - 0.7 * em, rect.min.y - 0.7 * em), vec2(w, h)), n)
    });
    if let Some((b, _)) = &badge {
        resp = resp.union(ui.interact(*b, ui.id().with("acct-badge"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand));
    }
    let color = if logged_in || resp.hovered() { p.ink } else { p.ink2 };
    let border = if resp.hovered() { p.muted } else if logged_in { alpha(p.seal, 0.6) } else { p.control };
    ui.painter().rect_stroke(rect, CornerRadius::same(255), Stroke::new(1.0_f32, border), StrokeKind::Inside);
    let g = clipped(ui, label, theme::mono(s.small), color, 0.04 * s.small, room);
    ui.painter().galley(rect.center() - g.size() / 2.0, g, color);
    if let Some((b, n)) = badge {
        // above and left of the pill's own row: the clip widened by just the badge, so it is not cut there
        let painter = ui.painter().with_clip_rect(ui.clip_rect().union(b));
        painter.rect_filled(b, CornerRadius::same(255), BADGE_RED);
        let c = b.center();
        painter.galley(pos2(c.x - n.size().x / 2.0, mid16(ui.ctx(), c.y, &n)), n, Color32::WHITE);
    }
    resp
}

/// One line of the account menu.
pub fn menu_item(ui: &mut Ui, p: &Pal, s: &Sz, label: &str, warn: bool) -> Response {
    let g = theme::line(ui, label, theme::mono(s.small), p.ink2, 0.0);
    let size = vec2((g.size().x + 1.6 * s.small).max(ui.available_width()), (s.small * 1.6 + 1.1 * s.small).round());
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    if resp.hovered() {
        ui.painter().rect_filled(rect, 6, p.surface2);
    }
    let color = if warn { p.warn } else if resp.hovered() { p.ink } else { p.ink2 };
    let g = theme::line(ui, label, theme::mono(s.small), color, 0.0);
    ui.painter().galley(pos2(rect.min.x + 0.8 * s.small, mid16(ui.ctx(), rect.center().y, &g)), g, color);
    resp
}

#[derive(Clone, Copy, PartialEq)]
pub enum Hue {
    Private,
    Lock,
    Open,
    Quiet,
}

/// .rb: the quiet badges of a room ("Password", "Open", "Private", "Encrypted").
pub struct Badge {
    galley: Arc<Galley>,
    bg: Color32,
}

impl Badge {
    pub fn new(ui: &Ui, p: &Pal, hue: Hue, label: &str) -> Self {
        let h = match hue {
            Hue::Private => p.seal2,
            Hue::Lock => p.verify,
            Hue::Open => p.amber,
            Hue::Quiet => p.muted,
        };
        Badge { galley: theme::line(ui, label, theme::sans(11.52), mix(h, 0.64, p.ink2), 0.0), bg: alpha(h, 0.11) }
    }

    fn size(&self) -> Vec2 {
        vec2(self.galley.size().x + 11.52, 18.6)
    }

    pub fn row_size(list: &[Badge]) -> Vec2 {
        if list.is_empty() {
            return Vec2::ZERO;
        }
        vec2(list.iter().map(|b| b.size().x).sum::<f32>() + 4.0 * (list.len() - 1) as f32, 18.6)
    }

    /// Draws the badges in a row starting at `left_center`.
    pub fn paint_row(ui: &Ui, list: &[Badge], left_center: Pos2) {
        let mut x = left_center.x;
        for b in list {
            let size = b.size();
            let rect = Rect::from_min_size(pos2(x, left_center.y - size.y / 2.0), size);
            ui.painter().rect_filled(rect, 5, b.bg);
            ui.painter().galley(pos2(rect.min.x + 5.76, mid16(ui.ctx(), rect.center().y, &b.galley)), b.galley.clone(), Color32::WHITE);
            x += size.x + 4.0;
        }
    }
}

/// .seg: the segmented pills ("Saver | Standard | High"). Returns the segment clicked.
pub fn segmented(ui: &mut Ui, p: &Pal, s: &Sz, labels: &[&str], selected: usize, enabled: &[bool]) -> Option<usize> {
    let pad_x = 0.95 * s.small;
    let seg_h = s.small * 1.6 + 0.8 * s.small;
    let plain: Vec<_> = labels.iter().map(|l| theme::line(ui, l, theme::mono(s.small), p.ink2, 0.04 * s.small)).collect();
    // CSS letter-spacing also follows a word's last letter
    let widths: Vec<f32> = plain.iter().map(|g| g.size().x + 0.04 * s.small + 2.0 * pad_x).collect();
    let (outer, _) = ui.allocate_exact_size(vec2(widths.iter().sum::<f32>() + 8.0, seg_h + 8.0), Sense::hover());
    boxes::mark(".seg", outer);
    ui.painter().rect_stroke(outer, CornerRadius::same(255), Stroke::new(1.0_f32, p.control), StrokeKind::Inside);
    let mut clicked = None;
    let mut x = outer.min.x + 4.0;
    for (i, label) in labels.iter().enumerate() {
        let rect = Rect::from_min_size(pos2(x, outer.min.y + 4.0), vec2(widths[i], seg_h));
        x += widths[i];
        let on = *enabled.get(i).unwrap_or(&true);
        let resp = ui.interact(rect, ui.id().with(("seg", labels[0], i)), if on { Sense::click() } else { Sense::hover() });
        let (font, color) = if i == selected {
            ui.painter().rect_filled(rect, CornerRadius::same(255), if on { p.seal } else { mix(p.seal, 0.45, p.surface2) });
            (theme::mono_semi(s.small), p.seal_ink)
        } else if !on {
            (theme::mono(s.small), mix(p.ink2, 0.4, p.surface2))
        } else if resp.hovered() {
            (theme::mono(s.small), p.ink)
        } else {
            (theme::mono(s.small), p.ink2)
        };
        let g = theme::line(ui, label, font, color, 0.04 * s.small);
        ui.painter().galley(rect.center() - g.size() / 2.0, g, color);
        if on && resp.on_hover_cursor(CursorIcon::PointingHand).clicked() && i != selected {
            clicked = Some(i);
        }
    }
    clicked
}

/// .range: the volume slider. `value` 0..=100 in steps of 5. Returns true when it changed.
pub fn slider(ui: &mut Ui, p: &Pal, value: &mut u32, width: f32, enabled: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 26.0), if enabled { Sense::click_and_drag() } else { Sense::hover() });
    boxes::mark(".range", rect);
    let before = *value;
    if enabled {
        if let Some(pos) = resp.interact_pointer_pos() {
            let t = ((pos.x - rect.min.x - 9.0) / (rect.width() - 18.0)).clamp(0.0, 1.0);
            *value = ((t * 20.0).round() as u32) * 5;
        }
    }
    let (seal, rest) = if enabled { (p.seal, p.control) } else { (mix(p.seal, 0.45, p.surface2), mix(p.control, 0.6, p.surface2)) };
    let t = *value as f32 / 100.0;
    let cx = rect.min.x + 9.0 + t * (rect.width() - 18.0);
    let track = Rect::from_min_max(pos2(rect.min.x, rect.center().y - 3.0), pos2(rect.max.x, rect.center().y + 3.0));
    ui.painter().rect_filled(track, 3, rest);
    ui.painter().rect_filled(Rect::from_min_max(track.min, pos2(cx, track.max.y)), 3, seal);
    ui.painter().circle_filled(pos2(cx, rect.center().y), 13.0, alpha(seal, 0.2));
    ui.painter().circle_filled(pos2(cx, rect.center().y), 9.0, seal);
    if enabled {
        resp.on_hover_cursor(CursorIcon::PointingHand);
    }
    before != *value
}

/// .picker: a pill that shows the chosen entry and opens a list below. Returns the entry clicked.
pub fn picker(ui: &mut Ui, p: &Pal, s: &Sz, id: &str, entries: &[String], selected: usize, force_open: bool) -> Option<usize> {
    let shown = entries.get(selected).map(String::as_str).unwrap_or("");
    // the page's select: its text's own height (no line-height), 0.5em above and below, the border
    let h = ui.fonts(|f| f.row_height(&theme::mono(s.small))).round() + s.small + 2.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::click());
    boxes::mark(".picker", rect);
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    let popup = ui.id().with(id);
    if force_open && !ui.memory(|m| m.is_popup_open(popup)) {
        ui.memory_mut(|m| m.open_popup(popup)); // a picture of the open list (test aid)
    }
    let open = ui.memory(|m| m.is_popup_open(popup));
    ui.painter().rect_filled(rect, CornerRadius::same(255), p.surface2);
    ui.painter().rect_stroke(rect, CornerRadius::same(255), Stroke::new(1.0_f32, if resp.hovered() || open { p.muted } else { p.control }), StrokeKind::Inside);
    let room = rect.width() - 0.95 * s.small - 2.4 * s.small;
    let g = clipped(ui, shown, theme::mono(s.small), p.ink, 0.04 * s.small, room);
    ui.painter().galley(pos2(rect.min.x + 0.95 * s.small, mid16(ui.ctx(), rect.center().y, &g)), g, p.ink);
    chevron(ui, pos2(rect.max.x - 0.95 * s.small - 6.0, rect.center().y), p.ink2, open);
    if resp.clicked() {
        ui.memory_mut(|m| m.toggle_popup(popup));
    }
    let mut picked = None;
    egui::popup_below_widget(ui, popup, &resp, egui::PopupCloseBehavior::CloseOnClickOutside, |ui| {
        list_shadow(ui, popup);
        ui.set_min_width(rect.width() - 14.0);
        for (i, e) in entries.iter().enumerate() {
            let g = clipped(ui, e, theme::mono(s.small), if i == selected { Color32::WHITE } else { p.ink }, 0.04 * s.small, rect.width() - 40.0);
            let (row, r) = ui.allocate_exact_size(vec2(ui.available_width(), g.size().y + 14.0), Sense::click());
            if i == selected {
                ui.painter().rect_filled(row, 8, mix(p.seal, 0.13, p.surface));
            } else if r.hovered() {
                ui.painter().rect_filled(row, 8, mix(p.ink, 0.07, p.surface));
            }
            ui.painter().galley(pos2(row.min.x + 10.0, mid16(ui.ctx(), row.center().y, &g)), g, p.ink);
            if r.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                picked = Some(i);
                ui.memory_mut(|m| m.close_popup());
            }
        }
    });
    picked
}

/// The shadow of a drop-down list, from inside it: around where the list stood in the frame before (a
/// list is one frame old before it has one, which nobody sees). It lies outside the list only, so it may be
/// painted after it.
pub fn list_shadow(ui: &Ui, popup: egui::Id) {
    if let Some(rect) = ui.ctx().memory(|m| m.area_rect(popup)) {
        ui.painter().with_clip_rect(Rect::EVERYTHING).add(shadow::list(ui.ctx(), rect, 12.0));
    }
}

/// One line that ends in "…" when it is wider than `width`.
pub fn clipped(ui: &Ui, s: &str, font: egui::FontId, color: Color32, spacing: f32, width: f32) -> Arc<Galley> {
    let g = theme::line(ui, s, font.clone(), color, spacing);
    if g.size().x <= width {
        return g;
    }
    let chars: Vec<char> = s.chars().collect();
    let (mut lo, mut hi) = (0usize, chars.len());
    while lo < hi {
        let mid = (lo + hi + 1) / 2;
        let t: String = chars[..mid].iter().collect::<String>() + "…";
        if theme::line(ui, &t, font.clone(), color, spacing).size().x <= width {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    theme::line(ui, &(chars[..lo].iter().collect::<String>() + "…"), font, color, spacing)
}

/// A line with round ends (a canvas stroke with lineCap "round"), as one shape, so that a translucent
/// colour stays even along it.
fn capsule(a: Pos2, b: Pos2, width: f32, color: Color32) -> egui::Shape {
    use std::f32::consts::{FRAC_PI_2, PI};
    let r = width / 2.0;
    let d = b - a;
    let base = if d.length() > 1e-4 { d.angle() } else { 0.0 };
    let mut pts = Vec::with_capacity(14);
    for i in 0..=6 {
        let t = base + FRAC_PI_2 + PI * i as f32 / 6.0;
        pts.push(a + r * vec2(t.cos(), t.sin()));
    }
    for i in 0..=6 {
        let t = base - FRAC_PI_2 + PI * i as f32 / 6.0;
        pts.push(b + r * vec2(t.cos(), t.sin()));
    }
    egui::Shape::convex_polygon(pts, color, Stroke::NONE)
}

/// A circle's outline with its middle on the radius, as a canvas, an SVG and a CSS border-box have it.
/// (The drawing library puts a circle's outline outside the radius it is given: half its width too far
/// out. Until 0.4.0 the ring's base line therefore stood half a pixel too close to its bars.)
fn circle_line(painter: &egui::Painter, center: Pos2, radius: f32, stroke: Stroke) {
    painter.circle_stroke(center, radius - stroke.width / 2.0, stroke);
}

/// Bars around an avatar, mirrored left and right (the page's BARS = 40).
pub const HALF: usize = 20;

/// The page's canvas ring around an avatar (app.js draw()): a quiet base line that brightens with the
/// voice and turns warm when muted, and the bars, mirrored so the ring reads as one symmetric shape.
pub fn ring(ui: &Ui, p: &Pal, c: Pos2, lvl: Option<&[f32; HALF]>, avg: f32, muted: bool) {
    use std::f32::consts::{PI, SQRT_2};
    const R_RING: f32 = 23.5;
    const BAR_MAX: f32 = 7.0;
    const BAR_W: f32 = 1.7;
    let painter = ui.painter().with_clip_rect(Rect::from_center_size(c, Vec2::splat(64.0)).intersect(ui.clip_rect()));
    let (color, a) = if muted { (p.warn, 0.55) } else { (if avg > 0.02 { p.seal } else { p.line2 }, (0.45 + avg * 2.0).min(1.0)) };
    circle_line(&painter, c, R_RING, Stroke::new(1.0_f32, alpha(color, a)));
    let Some(lvl) = lvl else { return };
    if muted {
        return;
    }
    let a = (0.35 + avg * 2.2).min(1.0);
    // The canvas draws the bars with a shadow of their own colour, blurred by 2 + avg * 10 of its
    // pixels (it has up to two per point): a soft light around them that grows with the voice.
    // A blur spreads each bar into a bell shape across it (sigma is half the blur) and thins it out
    // where the bar is short compared with the blur. Three wider, fainter copies under each bar follow
    // that bell at 0.4, 1.2 and 2 sigma from the bar's edge. (Checked against the web app's own canvas
    // code with fixed bars: test/calib.html, test/calcmp.py.)
    let sigma = (2.0 + avg * 10.0) / 2.0 / ui.ctx().pixels_per_point().clamp(1.0, 2.0);
    let across = |d: f32| 0.5 * (erf((d + BAR_W / 2.0) / (SQRT_2 * sigma)) - erf((d - BAR_W / 2.0) / (SQRT_2 * sigma)));
    let bell = [0.4, 1.2, 2.0].map(|m| across(BAR_W / 2.0 + m * sigma));
    let ends = |k: usize, l: f32| {
        let len = 0.6 + l * BAR_MAX;
        let ang = -PI / 2.0 + ((k as f32 + 0.5) / HALF as f32) * PI; // top to bottom, right side
        [ang, PI - ang].map(|th| {
            let d = vec2(th.cos(), th.sin());
            (c + d * (R_RING + 2.0), c + d * (R_RING + 2.0 + len))
        })
    };
    // widest first: (how far it reaches beyond the bar's edge in sigmas, its share of the bell)
    for (reach, part) in [(2.4, bell[2]), (1.6, bell[1] - bell[2]), (0.8, bell[0] - bell[1])] {
        for (k, l) in lvl.iter().enumerate() {
            let along = erf((0.6 + l * BAR_MAX + BAR_W) / (2.0 * SQRT_2 * sigma)); // a short bar's light is thin
            let color = alpha(p.seal, (a * along * part).clamp(0.0, 1.0));
            for (from, to) in ends(k, *l) {
                // beyond a bar's ends the light falls off sooner than beside it: the copy is a little shorter
                let d = to - from;
                let pull = (0.35 * reach * sigma).min(d.length() / 2.0);
                let dir = if d.length() > 1e-4 { d.normalized() } else { Vec2::ZERO };
                painter.add(capsule(from + dir * pull, to - dir * pull, BAR_W + 2.0 * reach * sigma, color));
            }
        }
    }
    for (k, l) in lvl.iter().enumerate() {
        for (from, to) in ends(k, *l) {
            painter.add(capsule(from, to, BAR_W, alpha(p.seal, a)));
        }
    }
}

/// The error function, to within 1.5e-7 (Abramowitz and Stegun 7.1.26).
fn erf(x: f32) -> f32 {
    let t = 1.0 / (1.0 + 0.327_591_1 * x.abs());
    let y = 1.0 - (((((1.061_405_4 * t - 1.453_152) * t) + 1.421_413_7) * t - 0.284_496_74) * t + 0.254_829_6) * t * (-x * x).exp();
    y.copysign(x)
}

/// The header ring while it talks with the room: the loudest voice per band, how loud the room is on
/// average, and how far the outer ring has turned (degrees).
#[derive(Clone, Copy, Default)]
pub struct LogoLive {
    pub lvl: [f32; HALF],
    pub avg: f32,
    pub spin: f32,
}

/// The native app's own mark on the room logo: its broken outer ring in a beige rust (the owner,
/// 2026-11-23, «change the outer three lines of the logo of rust into a beige rusty colour», with a swatch).
pub const RUST: Color32 = Color32::from_rgb(194, 106, 72);

/// The room mark (index.php's SVG, app.js drawLogo()): core, inner rings, mirrored voice bars, a broken
/// outer ring (here in RUST, the page has it in the logo's colour). Outside the room it is the drawn logo;
/// in the room its bars follow the voices, the core swells and the outer ring turns.
pub fn logo(ui: &Ui, rect: Rect, color: Color32, live: Option<&LogoLive>) {
    use std::f32::consts::PI;
    const LOGO_HALF: usize = 22;
    const R0: f32 = 18.5;
    const BASE: f32 = 1.2;
    const AMP: f32 = 6.3;
    let painter = ui.painter();
    let k = rect.width() / 64.0;
    let c = rect.center();
    let at = |r: f32, deg: f32| c + k * r * vec2((deg * PI / 180.0).cos(), (deg * PI / 180.0).sin());
    let (avg, spin) = live.map(|l| (l.avg, l.spin)).unwrap_or((0.0, 0.0));
    // the broken outer ring: three arcs of 96 degrees
    for start in [-78.0_f32, 42.0, 162.0] {
        let pts: Vec<Pos2> = (0..=24).map(|i| at(30.0, start + spin + 96.0 * i as f32 / 24.0)).collect();
        painter.add(egui::Shape::line(pts, Stroke::new(1.3 * k, RUST)));
    }
    for i in 0..LOGO_HALF {
        let u = (i as f32 + 0.5) / LOGO_HALF as f32;
        let shape = 0.55 * (0.55 * i as f32 + 0.3).sin().abs() + 0.45 * (1.35 * i as f32 + 1.1).sin().abs();
        let env = (PI * u).sin().powf(0.6);
        let part = match live {
            // sides = the low voice band, top and bottom = the highs; silence rests at 30 % of the drawn shape
            Some(l) => {
                let band = ((u - 0.5).abs() * 2.0 * (HALF as f32 - 1.0)).round() as usize;
                (0.3 * shape).max(l.lvl[band.min(HALF - 1)] * 1.15).min(1.0)
            }
            None => shape,
        };
        let len = BASE + AMP * env * part;
        for deg in [-90.0 + u * 180.0, 270.0 - u * 180.0] {
            painter.add(capsule(at(R0, deg), at(R0 + len, deg), 1.6 * k, color));
        }
    }
    circle_line(painter, c, 15.5 * k, Stroke::new(1.5 * k, color));
    let dashed: Vec<Pos2> = (0..=72).map(|i| at(11.5, 5.0 * i as f32)).collect();
    painter.extend(egui::Shape::dashed_line(&dashed, Stroke::new(0.8 * k, alpha(color, 0.45)), 2.0 * k, 2.2 * k));
    painter.circle_filled(c, (8.5 + avg * 5.0) * k, alpha(color, (0.18 + avg * 0.55).min(1.0)));
    painter.circle_filled(c, (6.5 + avg * 2.0) * k, color);
}

/// A person's initials as the page shows them: the first letter, and for several words the last word's too.
pub fn initials(name: &str) -> String {
    let parts: Vec<&str> = name.split_whitespace().collect();
    let pick: Vec<&str> = match parts.len() {
        0 => vec!["?"],
        1 => vec![parts[0]],
        n => vec![parts[0], parts[n - 1]],
    };
    pick.iter().filter_map(|w| w.chars().next()).flat_map(char::to_uppercase).collect()
}

/// One row of the people list.
pub struct Row<'a> {
    /// What tells this row's controls from another row's.
    pub id: &'a str,
    pub name: &'a str,
    pub me: bool,
    pub speaking: bool,
    pub muted: bool,
    /// The ring's bars (None: a still ring).
    pub lvl: Option<&'a [f32; HALF]>,
    pub avg: f32,
    /// A moderator's small buttons: "Mute" or "Unmute" (None: neither), and "Remove".
    pub mute_pill: Option<&'static str>,
    pub kick_pill: bool,
}

#[derive(Clone, Copy, PartialEq)]
pub enum RowClick {
    Mute,
    Kick,
}

/// .person: the avatar in its ring, the name, "muted", and for a moderator the small buttons (.oact).
/// Returns the button clicked, and where the avatar's middle is (None: the row is out of sight).
pub fn person(ui: &mut Ui, p: &Pal, s: &Sz, row: &Row) -> (Option<RowClick>, Option<Pos2>) {
    // the page's box: a 1 px border, 2 px of padding, the ring's 64 px canvas
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 70.0), Sense::hover());
    boxes::mark(".person", rect);
    boxes::mark(".avwrap", Rect::from_min_size(pos2(rect.min.x + 3.0, rect.min.y + 3.0), Vec2::splat(64.0)));
    if !ui.is_rect_visible(rect) {
        return (None, None);
    }
    let speaking = row.speaking && !row.muted;
    if speaking {
        // .person.speaking: the whole row's frame lights up: 0 0 18px -2px seal 45 % around it
        ui.painter().add(shadow::outer(ui.ctx(), rect, 8.0, Vec2::ZERO, 18.0, -2.0, alpha(p.seal, 0.45)));
    }
    ui.painter().rect_filled(rect, 8, p.surface2);
    if speaking {
        // inset 0 0 14px -6px seal 50 %: a little of the light falls inwards, from inside the border
        ui.painter().add(shadow::inset(ui.ctx(), rect.shrink(1.0), 7.0, Vec2::ZERO, 14.0, -6.0, alpha(p.seal, 0.50)));
        // 0 0 0 1px seal 55 %: a ring outside the border, and the border itself in the seal's colour
        ui.painter().rect_stroke(rect, 9, Stroke::new(1.0_f32, alpha(p.seal, 0.55)), StrokeKind::Outside);
        ui.painter().rect_stroke(rect, 8, Stroke::new(1.0_f32, p.seal), StrokeKind::Inside);
    } else {
        ui.painter().rect_stroke(rect, 8, Stroke::new(1.0_f32, mix(p.line, 0.6, p.surface2)), StrokeKind::Inside);
    }
    // the avatar in its 64 px cell, the ring around it
    let c = pos2(rect.min.x + 3.0 + 32.0, rect.center().y);
    ring(ui, p, c, row.lvl, row.avg, row.muted);
    let dim = if row.muted { 0.55 } else { 1.0 };
    ui.painter().circle_filled(c, 21.0, mix(mix(p.seal, 0.14, p.surface), dim, p.surface2));
    circle_line(ui.painter(), c, 20.5, Stroke::new(1.0_f32, alpha(p.seal, 0.28 * dim)));
    let g = theme::line(ui, &initials(row.name), theme::mono_semi(15.2), mix(p.seal2, dim, p.surface2), 0.02 * 15.2);
    ui.painter().galley(c - g.size() / 2.0, g, p.seal2);

    // from the right: the moderator's buttons, then "muted", then the name takes what is left
    let mut clicked = None;
    let mut right = rect.max.x - 1.0 - 12.0; // the row's border, its padding
    let font = theme::mono(11.52);
    let mut pill = |ui: &mut Ui, label: &str, warn: bool, what: RowClick, right: &mut f32| {
        let color = if warn { p.warn } else { p.ink2 };
        let g = theme::line(ui, label, font.clone(), color, 0.04 * 11.52);
        let size = vec2(g.size().x + 2.0 * 0.7 * 11.52 + 2.0, (11.52_f32 * 1.6 + 2.0 * 0.3 * 11.52 + 2.0).round());
        let r = Rect::from_min_size(pos2(*right - size.x, rect.center().y - size.y / 2.0), size);
        let resp = ui.interact(r, ui.id().with((row.id, label)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        if boxes::on() {
            boxes::mark(&format!("{}:pill:{}", if what == RowClick::Kick { "kick" } else { "mute" }, row.id), r);
        }
        ui.painter().rect_stroke(r, CornerRadius::same(255), Stroke::new(1.0_f32, if resp.hovered() { p.muted } else { p.control }), StrokeKind::Inside);
        ui.painter().galley(r.center() - g.size() / 2.0, g, color);
        if resp.clicked() {
            clicked = Some(what);
        }
        *right = r.min.x - 6.0;
    };
    if row.kick_pill {
        pill(ui, "Remove", true, RowClick::Kick, &mut right);
    }
    if let Some(label) = row.mute_pill {
        pill(ui, label, false, RowClick::Mute, &mut right);
    }
    if row.kick_pill || row.mute_pill.is_some() {
        right += 6.0;
    }
    right -= 10.0; // the grid's gap before the buttons' column
    if row.muted {
        let st = theme::line(ui, "muted", theme::mono(s.small), p.warn, 0.0);
        boxes::mark(".pstate", Rect::from_center_size(pos2(right - st.size().x / 2.0, rect.center().y), vec2(st.size().x, s.small * 1.6)));
        ui.painter().galley(pos2(right - st.size().x, mid(ui.ctx(), rect.center().y, s.small * 1.6, &st)), st.clone(), p.warn);
        right -= st.size().x;
    }
    right -= 10.0;
    let x = rect.min.x + 3.0 + 64.0 + 10.0;
    let you = if row.me { Some(theme::line(ui, " (you)", theme::sans(s.body), p.muted, 0.0)) } else { None };
    let you_w = you.as_ref().map(|g| g.size().x).unwrap_or(0.0);
    let g = clipped(ui, row.name, theme::sans(s.body), p.ink, 0.0, (right - x - you_w).max(20.0));
    let y = mid16(ui.ctx(), rect.center().y, &g);
    let after = x + g.size().x;
    ui.painter().galley(pos2(x, y), g, p.ink);
    if let Some(you) = you {
        ui.painter().galley(pos2(after, y), you, p.muted);
    }
    (clicked, Some(c))
}

#[cfg(test)]
mod tests {
    use super::badge_text;

    #[test]
    fn the_request_number_hides_at_zero_and_stops_at_nine() {
        assert_eq!(badge_text(0), None);
        assert_eq!(badge_text(1).as_deref(), Some("1"));
        assert_eq!(badge_text(9).as_deref(), Some("9"));
        assert_eq!(badge_text(10).as_deref(), Some("9+"));
        assert_eq!(badge_text(250).as_deref(), Some("9+"));
    }
}
