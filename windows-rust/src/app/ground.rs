//! The page's ground (body background in site/style.css), put together as a browser does. From below:
//! the flat background; a gradient over the first 558 px of the page that scrolls with it; three wide
//! glows fixed to the window (seal from below, green from the top right, seal from the top left); and a
//! tile of noise blended over all of it with soft-light, which lifts the ground by about 14 of 255 and
//! gives it its grain.
//!
//! The noise is the page's own SVG turbulence as Chromium paints it (assets/grain-1x.png and -2x.png,
//! written by test/ground.js --tile): its grey and its alpha. Soft-light with a grey lighter than the
//! middle adds `alpha * (2 * grey - 1) * (D(ground) - ground)` to the ground, a product of what the
//! tile holds and what the ground is at that place. So the tile's part is a texture and the ground's part
//! the colour of a coarse grid, added on top. (A grey darker than the middle darkens instead: 0.02 % of
//! this tile's pixels, by less than one step of 255; left out.)

use eframe::egui::{self, pos2, vec2, Color32, ColorImage, Mesh, Pos2, Rect, Shape, TextureHandle, Ui, Vec2};

use crate::theme::{alpha, mix, Pal};

/// The gradient at the top of the page: from the background with 3 % seal in it to the plain background,
/// over 62 % of 900 px.
const TOP: f32 = 0.62 * 900.0;

/// One of the three glows: `radial-gradient(<rx> <ry> at <cx> <cy>, <colour> <opacity>, transparent <stop>)`,
/// all in parts of the window's width and height.
struct Glow {
    seal: bool,
    opacity: f32,
    center: [f32; 2],
    radii: [f32; 2],
    stop: f32,
}

/// In the order they are painted (the style rule lists them from the top down).
const GLOWS: [Glow; 3] = [
    Glow { seal: true, opacity: 0.09, center: [0.50, 1.22], radii: [1.50, 1.30], stop: 0.74 },
    Glow { seal: false, opacity: 0.10, center: [0.90, -0.05], radii: [0.92, 0.82], stop: 0.74 },
    Glow { seal: true, opacity: 0.15, center: [0.18, -0.08], radii: [1.20, 0.92], stop: 0.72 },
];

fn rgb(c: Color32) -> [f32; 3] {
    [c.r() as f32 / 255.0, c.g() as f32 / 255.0, c.b() as f32 / 255.0]
}

/// The ground's colour under the noise at a place in the window (`at` from the window's top left corner,
/// `size` the window's, `scrolled` how far the page is scrolled), each channel 0 to 1.
fn under(p: &Pal, at: Pos2, size: Vec2, scrolled: f32) -> [f32; 3] {
    let (bg, seal, verify) = (rgb(p.bg), rgb(p.seal), rgb(p.verify));
    let t = ((at.y + scrolled) / TOP).clamp(0.0, 1.0);
    let mut c = [0.0f32; 3];
    for i in 0..3 {
        let top = seal[i] * 0.03 + bg[i] * 0.97;
        c[i] = top * (1.0 - t) + bg[i] * t;
    }
    for g in &GLOWS {
        let dx = (at.x - g.center[0] * size.x) / (g.radii[0] * size.x);
        let dy = (at.y - g.center[1] * size.y) / (g.radii[1] * size.y);
        let a = g.opacity * (1.0 - (dx * dx + dy * dy).sqrt() / g.stop).clamp(0.0, 1.0);
        let colour = if g.seal { seal } else { verify };
        for i in 0..3 {
            c[i] = colour[i] * a + c[i] * (1.0 - a);
        }
    }
    c
}

/// What soft-light adds per unit of the tile's weight: D(c) - c, with the standard's D.
fn lift(c: f32) -> f32 {
    let d = if c <= 0.25 { ((16.0 * c - 12.0) * c + 4.0) * c } else { c.sqrt() };
    d - c
}

/// The tile's weight for one of its pixels: alpha * (2 * grey - 1), nothing where the grey is below the middle.
fn weight(grey: u8, a: u8) -> f32 {
    (a as f32 / 255.0) * (2.0 * grey as f32 / 255.0 - 1.0).max(0.0)
}

fn tile(png: &[u8]) -> ColorImage {
    let img = image::load_from_memory(png).expect("the grain tile is a PNG").to_rgba8();
    let size = [img.width() as usize, img.height() as usize];
    let pixels = img
        .pixels()
        .map(|px| {
            let w = (weight(px[0], px[3]) * 255.0).round() as u8;
            Color32::from_rgba_premultiplied(w, w, w, w)
        })
        .collect();
    ColorImage { size, pixels }
}

#[derive(Default)]
pub struct Ground {
    /// The noise tile's weights as a texture, and how many screen pixels per point it was made for (1 or 2).
    grain: Option<(TextureHandle, u32)>,
}

impl Ground {
    /// Paints the ground over the whole of `rect` (the window). The flat background is already there.
    pub fn paint(&mut self, ui: &Ui, p: &Pal, rect: Rect, scrolled: f32) {
        let size = rect.size();
        // the gradient at the top of the page
        let top = Rect::from_min_max(pos2(rect.min.x, rect.min.y - scrolled), pos2(rect.max.x, rect.min.y - scrolled + TOP));
        if top.max.y > rect.min.y {
            let mut mesh = Mesh::default();
            let c0 = mix(p.seal, 0.03, p.bg);
            mesh.colored_vertex(top.left_top(), c0);
            mesh.colored_vertex(top.right_top(), c0);
            mesh.colored_vertex(top.right_bottom(), p.bg);
            mesh.colored_vertex(top.left_bottom(), p.bg);
            mesh.add_triangle(0, 1, 2);
            mesh.add_triangle(0, 2, 3);
            ui.painter().add(Shape::mesh(mesh));
        }
        // the glows: each fades in a straight line from its middle to nothing at its stop
        for g in &GLOWS {
            let center = rect.min + vec2(g.center[0] * size.x, g.center[1] * size.y);
            let radii = vec2(g.radii[0] * size.x * g.stop, g.radii[1] * size.y * g.stop);
            let mut mesh = Mesh::default();
            mesh.colored_vertex(center, alpha(if g.seal { p.seal } else { p.verify }, g.opacity));
            let n = 96;
            for i in 0..=n {
                let a = i as f32 / n as f32 * std::f32::consts::TAU;
                mesh.colored_vertex(center + vec2(a.cos() * radii.x, a.sin() * radii.y), Color32::TRANSPARENT);
            }
            for i in 1..=n {
                mesh.add_triangle(0, i, i + 1);
            }
            ui.painter().add(Shape::mesh(mesh));
        }
        // the noise: the tile made for this screen (one of its pixels per screen pixel at 1x and at 2x)
        let ppp = ui.ctx().pixels_per_point();
        let made_for = if ppp >= 1.5 { 2 } else { 1 };
        if self.grain.as_ref().map(|g| g.1) != Some(made_for) {
            let png: &[u8] = if made_for == 2 { include_bytes!("../../assets/grain-2x.png") } else { include_bytes!("../../assets/grain-1x.png") };
            let options = egui::TextureOptions {
                magnification: egui::TextureFilter::Nearest,
                minification: egui::TextureFilter::Nearest,
                wrap_mode: egui::TextureWrapMode::Repeat,
                mipmap_mode: None,
            };
            self.grain = Some((ui.ctx().load_texture("grain", tile(png), options), made_for));
        }
        let Some((grain, _)) = &self.grain else { return };
        let per_point = ppp / (160.0 * made_for as f32); // tiles per point
        let step = 16.0;
        let (nx, ny) = ((size.x / step).ceil() as usize, (size.y / step).ceil() as usize);
        let mut mesh = Mesh::with_texture(grain.id());
        for j in 0..=ny {
            for i in 0..=nx {
                let at = pos2((i as f32 * step).min(size.x), (j as f32 * step).min(size.y));
                let c = under(p, at, size, scrolled);
                let add = |v: f32| (lift(v) * 255.0).round().clamp(0.0, 255.0) as u8;
                mesh.vertices.push(egui::epaint::Vertex {
                    pos: rect.min + at.to_vec2(),
                    uv: pos2(at.x * per_point, at.y * per_point),
                    // no alpha: the colour is added to what is there
                    color: Color32::from_rgba_premultiplied(add(c[0]), add(c[1]), add(c[2]), 0),
                });
            }
        }
        let row = (nx + 1) as u32;
        for j in 0..ny as u32 {
            for i in 0..nx as u32 {
                let a = j * row + i;
                mesh.add_triangle(a, a + 1, a + row + 1);
                mesh.add_triangle(a, a + row + 1, a + row);
            }
        }
        ui.painter().add(Shape::mesh(mesh));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme;

    /// The ground under the noise at three places of a 470 x 880 window, against the page's style rule
    /// worked out by hand (and checked against a browser's picture by test/ground.sh).
    #[test]
    fn the_ground_under_the_noise() {
        let p = theme::pal(false);
        let size = vec2(470.0, 880.0);
        let close = |got: [f32; 3], want: [f32; 3]| got.iter().zip(want).all(|(g, w)| (g * 255.0 - w).abs() < 0.6);
        // top left: the gradient's start and all three glows
        let c = under(&p, pos2(0.5, 0.5), size, 0.0);
        assert!(close(c, [29.25, 55.58, 63.54]), "top left {:?}", c.map(|v| v * 255.0));
        // the middle of the window
        let c = under(&p, pos2(235.5, 440.5), size, 0.0);
        assert!(close(c, [27.57, 36.53, 43.03]), "middle {:?}", c.map(|v| v * 255.0));
        // scrolled past the gradient: the same place is a little darker
        let c = under(&p, pos2(235.5, 440.5), size, 600.0);
        assert!(close(c, [27.48, 35.41, 41.83]), "scrolled {:?}", c.map(|v| v * 255.0));
    }

    /// Soft-light with the tile's average pixel (grey 187, alpha 128) lifts a dark ground by about 14 of 255.
    #[test]
    fn the_noise_lifts_the_ground() {
        let w = weight(187, 128);
        assert!((w - 0.2342).abs() < 0.001, "weight {w}");
        let lifted = (0.14 + w * lift(0.14)) * 255.0;
        assert!((lifted - 0.14 * 255.0 - 13.66).abs() < 0.1, "lift {}", lifted - 0.14 * 255.0);
        assert_eq!(weight(120, 255), 0.0);
        let image = tile(include_bytes!("../../assets/grain-1x.png"));
        assert_eq!(image.size, [160, 160]);
    }
}
