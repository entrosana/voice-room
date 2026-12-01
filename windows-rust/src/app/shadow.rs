//! CSS box-shadows as a browser paints them: the box's shape (grown by the spread, moved by the offset),
//! blurred with a Gaussian of half the blur radius, and only outside the box (an inset one: only inside).
//! epaint's own `Shadow` is a straight ramp as wide as the blur; a browser's reaches twice as far and fades
//! softly, so the page's glows looked paler here than there.
//!
//! The shadow is worked out once as a small picture (its alpha only), one of its pixels per screen pixel
//! and the box's edges on whole pixels, as the box itself is painted. It is drawn in nine parts: the four
//! corners as they are, the edges and the middle stretched. A shadow too small for that in one direction
//! is worked out at its full size in that direction.

use std::{collections::HashMap, sync::Mutex};

use eframe::egui::{pos2, Color32, ColorImage, Context, Mesh, Rect, Shape, TextureHandle, TextureOptions, Vec2};

/// A rounded box in the picture's pixels: left, top, right, bottom, corner radius.
#[derive(Clone, Copy, Debug)]
struct Box {
    min: [f32; 2],
    max: [f32; 2],
    radius: f32,
}

/// What a picture is made from, in eighths of a pixel: its size, the blurred shape, the box, the blur,
/// where it is cut into parts, and whether it is an inset shadow.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Key([i32; 15], bool);

struct Patch {
    tex: TextureHandle,
    size: [f32; 2],
}

static CACHE: Mutex<Option<HashMap<Key, Patch>>> = Mutex::new(None);

/// How much of the pixel around (x, y) a rounded box covers.
fn cover(x: f32, y: f32, b: &Box) -> f32 {
    let half = [(b.max[0] - b.min[0]) / 2.0, (b.max[1] - b.min[1]) / 2.0];
    if half[0] <= 0.0 || half[1] <= 0.0 {
        return 0.0;
    }
    let r = b.radius.max(0.0).min(half[0]).min(half[1]);
    let qx = (x - (b.min[0] + b.max[0]) / 2.0).abs() - (half[0] - r);
    let qy = (y - (b.min[1] + b.max[1]) / 2.0).abs() - (half[1] - r);
    let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
    let distance = outside + qx.max(qy).min(0.0) - r;
    (0.5 - distance).clamp(0.0, 1.0)
}

/// A Gaussian blur of a picture `w` wide, in both directions; beyond the picture there is nothing.
fn blur(a: &mut [f32], w: usize, h: usize, sigma: f32) {
    if sigma < 0.2 {
        return;
    }
    let reach = (3.0 * sigma).ceil() as isize;
    let kernel: Vec<f32> = (-reach..=reach).map(|i| (-((i * i) as f32) / (2.0 * sigma * sigma)).exp()).collect();
    let total: f32 = kernel.iter().sum();
    let mut b = vec![0.0f32; a.len()];
    for y in 0..h {
        for x in 0..w {
            let mut sum = 0.0;
            for (k, weight) in kernel.iter().enumerate() {
                let xx = x as isize + k as isize - reach;
                if xx >= 0 && (xx as usize) < w {
                    sum += weight * a[y * w + xx as usize];
                }
            }
            b[y * w + x] = sum / total;
        }
    }
    for y in 0..h {
        for x in 0..w {
            let mut sum = 0.0;
            for (k, weight) in kernel.iter().enumerate() {
                let yy = y as isize + k as isize - reach;
                if yy >= 0 && (yy as usize) < h {
                    sum += weight * b[yy as usize * w + x];
                }
            }
            a[y * w + x] = sum / total;
        }
    }
}

/// The shadow's alpha, row by row. An outer shadow is the blurred shape with the box cut out of it (a
/// browser paints nothing of it inside the box, which shows where the box is see-through); an inset one
/// is what the blurred hole leaves, inside the box only.
fn picture(w: usize, h: usize, shape: &Box, sigma: f32, owner: &Box, inset: bool) -> Vec<f32> {
    let mut a = vec![0.0f32; w * h];
    for y in 0..h {
        for x in 0..w {
            a[y * w + x] = cover(x as f32 + 0.5, y as f32 + 0.5, shape);
        }
    }
    blur(&mut a, w, h, sigma);
    for y in 0..h {
        for x in 0..w {
            let inside = cover(x as f32 + 0.5, y as f32 + 0.5, owner);
            let v = &mut a[y * w + x];
            *v = if inset { (1.0 - *v) * inside } else { *v * (1.0 - inside) };
        }
    }
    a
}

/// One direction of the picture: where it starts on the screen (a whole pixel), how long it is on the
/// screen, and the lengths of its two end parts (0: drawn whole, not in parts).
struct Span {
    from: f32,
    len: f32,
    ends: [f32; 2],
}

/// `shape`, `owner`: this direction's (min, max, radius) in screen pixels. `margin`: the blur's reach.
fn span(shape: (f32, f32, f32), owner: (f32, f32, f32), margin: f32, inset: bool) -> Span {
    let from = if inset { (shape.0 - margin).min(owner.0) } else { shape.0 - margin }.floor();
    let to = if inset { (shape.1 + margin).max(owner.1) } else { shape.1 + margin }.ceil();
    // an end part: the shape's rounding and as far as the blur carries it along the edge, and the box's rounding
    let first = ((shape.0 + shape.2 + margin).max(owner.0 + owner.2) - from).ceil() + 1.0;
    let last = (to - (shape.1 - shape.2 - margin).min(owner.1 - owner.2)).ceil() + 1.0;
    let len = to - from;
    Span { from, len, ends: if first + last + 2.0 <= len { [first, last] } else { [0.0, 0.0] } }
}

#[allow(clippy::too_many_arguments)]
fn draw(ctx: &Context, rect: Rect, radius: f32, offset: Vec2, blur_radius: f32, spread: f32, color: Color32, inset: bool) -> Shape {
    if rect.width() <= 0.0 || rect.height() <= 0.0 || color.a() == 0 {
        return Shape::Noop;
    }
    let ppp = ctx.pixels_per_point();
    // in screen pixels, the box on whole ones as it is painted
    let b = [(rect.min.x * ppp).round(), (rect.min.y * ppp).round(), (rect.max.x * ppp).round(), (rect.max.y * ppp).round()];
    let grow = if inset { -spread } else { spread } * ppp;
    let s = [b[0] - grow + offset.x * ppp, b[1] - grow + offset.y * ppp, b[2] + grow + offset.x * ppp, b[3] + grow + offset.y * ppp];
    if s[2] <= s[0] || s[3] <= s[1] {
        return Shape::Noop;
    }
    let (r_box, r_shape) = (radius * ppp, (radius * ppp + grow).max(0.0));
    let sigma = blur_radius * ppp / 2.0;
    let margin = (3.0 * sigma).ceil().max(1.0);
    let x = span((s[0], s[2], r_shape), (b[0], b[2], r_box), margin, inset);
    let y = span((s[1], s[3], r_shape), (b[1], b[3], r_box), margin, inset);
    // the picture: the screen's pixels from (x.from, y.from), with the stretch between the end parts cut to 2
    let cut = |sp: &Span| if sp.ends[0] > 0.0 { sp.len - (sp.ends[0] + sp.ends[1] + 2.0) } else { 0.0 };
    let (cx, cy) = (cut(&x), cut(&y));
    let (w, h) = ((x.len - cx) as usize, (y.len - cy) as usize);
    let shape = Box { min: [s[0] - x.from, s[1] - y.from], max: [s[2] - x.from - cx, s[3] - y.from - cy], radius: r_shape };
    let owner = Box { min: [b[0] - x.from, b[1] - y.from], max: [b[2] - x.from - cx, b[3] - y.from - cy], radius: r_box };
    let e = |v: f32| (v * 8.0).round() as i32;
    let key = Key(
        [
            w as i32, h as i32, e(shape.min[0]), e(shape.min[1]), e(shape.max[0]), e(shape.max[1]), e(shape.radius),
            e(owner.min[0]), e(owner.min[1]), e(owner.max[0]), e(owner.max[1]), e(owner.radius), e(sigma), e(x.ends[0]), e(y.ends[0]),
        ],
        inset,
    );
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    let cache = cache.get_or_insert_with(HashMap::new);
    if cache.len() > 96 && !cache.contains_key(&key) {
        cache.clear(); // sizes that keep changing (a window being resized): start over rather than grow
    }
    let patch = cache.entry(key).or_insert_with(|| {
        let a = picture(w, h, &shape, sigma, &owner, inset);
        let pixels = a
            .iter()
            .map(|v| {
                let c = (v * 255.0).round() as u8;
                Color32::from_rgba_premultiplied(c, c, c, c)
            })
            .collect();
        Patch { tex: ctx.load_texture("shadow", ColorImage { size: [w, h], pixels }, TextureOptions::LINEAR), size: [w as f32, h as f32] }
    });
    // where the parts end: on the screen (in points), and in the picture (0 to 1)
    let cuts = |sp: &Span, pixels: f32| -> Vec<(f32, f32)> {
        let (from, to) = (sp.from / ppp, (sp.from + sp.len) / ppp);
        if sp.ends[0] > 0.0 {
            vec![(from, 0.0), (from + sp.ends[0] / ppp, sp.ends[0] / pixels), (to - sp.ends[1] / ppp, (pixels - sp.ends[1]) / pixels), (to, 1.0)]
        } else {
            vec![(from, 0.0), (to, 1.0)]
        }
    };
    let (xs, ys) = (cuts(&x, patch.size[0]), cuts(&y, patch.size[1]));
    let mut mesh = Mesh::with_texture(patch.tex.id());
    for y in ys.windows(2) {
        for x in xs.windows(2) {
            mesh.add_rect_with_uv(
                Rect::from_min_max(pos2(x[0].0, y[0].0), pos2(x[1].0, y[1].0)),
                Rect::from_min_max(pos2(x[0].1, y[0].1), pos2(x[1].1, y[1].1)),
                color,
            );
        }
    }
    Shape::mesh(mesh)
}

/// `box-shadow: <offset> <blur> <spread> <color>` around a box with rounded corners: only what lies outside
/// the box, so it may be painted under or over it.
pub fn outer(ctx: &Context, rect: Rect, radius: f32, offset: Vec2, blur: f32, spread: f32, color: Color32) -> Shape {
    draw(ctx, rect, radius, offset, blur, spread, color, false)
}

/// `box-shadow: inset <offset> <blur> <spread> <color>`: what the blurred hole leaves inside the box.
/// To be painted over the box's fill.
pub fn inset(ctx: &Context, rect: Rect, radius: f32, offset: Vec2, blur: f32, spread: f32, color: Color32) -> Shape {
    draw(ctx, rect, radius, offset, blur, spread, color, true)
}

/// The page's `--shadow` (cards, the account menu): 0 1px 2px black 35 % over 0 4px 12px black 30 %.
pub fn card(ctx: &Context, rect: Rect, radius: f32) -> Shape {
    Shape::Vec(vec![
        outer(ctx, rect, radius, Vec2::new(0.0, 4.0), 12.0, 0.0, Color32::from_black_alpha(77)),
        outer(ctx, rect, radius, Vec2::new(0.0, 1.0), 2.0, 0.0, Color32::from_black_alpha(89)),
    ])
}

/// The page's drop-down lists (.rsel-pop): 0 2px 8px black 32 % over 0 14px 34px black 48 %.
pub fn list(ctx: &Context, rect: Rect, radius: f32) -> Shape {
    Shape::Vec(vec![
        outer(ctx, rect, radius, Vec2::new(0.0, 14.0), 34.0, 0.0, Color32::from_black_alpha(122)),
        outer(ctx, rect, radius, Vec2::new(0.0, 2.0), 8.0, 0.0, Color32::from_black_alpha(82)),
    ])
}

/// The page's inputs and its two large pickers: `inset 0 1px 2px rgba(22, 24, 29, .05)`, a breath of
/// shade under the upper edge. `rect` is the box with its 1 px border.
pub fn well(ctx: &Context, rect: Rect, radius: f32) -> Shape {
    inset(ctx, rect.shrink(1.0), radius - 1.0, Vec2::new(0.0, 1.0), 2.0, 0.0, Color32::from_rgba_premultiplied(1, 1, 1, 13))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(a: &[f32], w: usize, x: usize, y: usize) -> f32 {
        a[y * w + x]
    }

    /// Along a straight edge a blurred box is the Gaussian's own running sum: half at the edge, 16 % one
    /// sigma outside, 84 % one sigma inside, and next to nothing three sigmas out.
    #[test]
    fn a_blurred_edge_is_the_gaussians_running_sum() {
        let (sigma, m, w) = (6.0, 18usize, 156usize);
        let shape = Box { min: [18.0, 18.0], max: [138.0, 138.0], radius: 0.0 };
        // a box far smaller than its shadow's shape (a spread of 40), so that the shape's edge is seen whole
        let owner = Box { min: [58.0, 58.0], max: [98.0, 98.0], radius: 0.0 };
        let a = picture(w, w, &shape, sigma, &owner, false);
        let y = w / 2 - 30;
        // pixel centres sit half a pixel off the whole numbers: the edge runs between pixel 17 and 18
        let edge = (at(&a, w, m - 1, y) + at(&a, w, m, y)) / 2.0;
        assert!((edge - 0.5).abs() < 0.01, "at the edge {edge}");
        let outside = (at(&a, w, m - 7, y) + at(&a, w, m - 6, y)) / 2.0;
        assert!((outside - 0.1587).abs() < 0.01, "one sigma outside {outside}");
        let inside = (at(&a, w, m + 5, y) + at(&a, w, m + 6, y)) / 2.0;
        assert!((inside - 0.8413).abs() < 0.01, "one sigma inside {inside}");
        assert!(at(&a, w, 0, y) < 0.003, "three sigmas out {}", at(&a, w, 0, y));
        assert!(at(&a, w, w / 2, w / 2) < 0.001, "nothing inside the box itself");
    }

    /// An inset shadow is what the blurred hole leaves, and nothing outside the box.
    #[test]
    fn an_inset_shadow_stays_inside_its_box() {
        // inset 0 0 14px -6px on a box 100 x 60 with corners of 8: the hole is 6 larger all round
        let (sigma, m, w, h) = (7.0, 21usize, 154usize, 114usize);
        let hole = Box { min: [21.0, 21.0], max: [133.0, 93.0], radius: 14.0 };
        let owner = Box { min: [27.0, 27.0], max: [127.0, 87.0], radius: 8.0 };
        let a = picture(w, h, &hole, sigma, &owner, true);
        let y = h / 2;
        // one pixel inside the box, 6.5 from the hole's edge: what is left of a Gaussian 0.93 sigmas in
        let just_inside = at(&a, w, m + 6, y);
        assert!((just_inside - 0.1766).abs() < 0.012, "just inside the box {just_inside}");
        assert!(at(&a, w, m + 4, y) < 0.001, "outside the box");
        assert!(at(&a, w, w / 2, y) < 0.01, "the middle is clear");
    }

    /// Long shadows are drawn in parts, short ones whole; the picture starts on a whole pixel.
    #[test]
    fn long_shadows_are_drawn_in_parts() {
        // a card 426 wide with corners of 14, shadow 0 4px 12px: 18 px of reach
        let x = span((22.0, 448.0, 14.0), (22.0, 448.0, 14.0), 18.0, false);
        assert_eq!((x.from, x.len), (4.0, 462.0));
        assert_eq!(x.ends, [51.0, 51.0]);
        // the Join button's glow across its height (52 px, spread -8, moved 6 down): whole
        let y = span((14.0, 50.0, 18.0), (0.0, 52.0, 26.0), 27.0, false);
        assert_eq!(y.ends, [0.0, 0.0]);
        assert_eq!((y.from, y.len), (-13.0, 90.0));
    }
}
