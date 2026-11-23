//! Whistle, and little birds fly out of your ring: the web app's Easter egg (site/birds.js), rebuilt.
//!
//! Hearing the whistle is the web app's own test, number for number: a finer look at each person's
//! sound (1024 samples, about 21 ms, 47 Hz per step), about 30 times a second. A whistle is nearly one
//! pure tone: the loudest frequency lies between 650 and 4500 Hz, and at least 90 % of the sound's
//! energy sits within 190 Hz of it. Six such looks in a row are a whistle.
//!
//! The birds are the page's three shapes (body, two wings that beat), flying the page's path: out of
//! the ring, up and towards the side with more room, in two loose lines, smaller and fainter with the
//! distance; the higher the whistle, the steeper the flock climbs. Nothing is recorded or sent.
use std::{collections::HashMap, f32::consts::PI, time::Instant};

use super::*;

const F_LO: f32 = 650.0; // where a whistle's tone can be (Hz)
const F_HI: f32 = 4500.0;
const B_LO: f32 = 150.0; // the sound it is weighed against
const B_HI: f32 = 8000.0;
const LOBE: f32 = 190.0; // this far around the tone still counts as the tone (Hz)
const PURE: f32 = 0.9; // the tone's share of the energy
const LOUD: f32 = -55.0; // and its level (dB): a faint tone far away is no whistle
const ON: u32 = 6; // looks in a row to start
const OFF: u32 = 5; // and to stop
const AWAKE: f32 = 0.15; // ring bars below this: silence, not worth a look
const GAP: f64 = 0.190; // seconds between two birds of one whistle
const MAX: usize = 18; // birds in the air per person
const STEPS: usize = 12; // points along a bird's path
pub const LOOK: usize = 1024;
const BIN_HZ: f32 = 48_000.0 / LOOK as f32;

// the page's three shapes, in a box of 32 x 30
const BODY: &str = "M7.5 17L5.8 14.7L11 15.2C13.6 13.8 17.6 13.4 20.6 14.1C21.9 13 24 12.9 25.2 14L28.2 15.2L25.4 16.1C24.6 17.3 22.8 17.8 21.2 17.3C18.2 18.6 13.8 18.4 11 17.3Z";
const WING_FAR: &str = "M17 14.5C18 10 20.6 5.4 24.8 1.8C24.9 6.4 23.6 11 21.6 14.4Z";
const WING: &str = "M13.6 14.9C12.6 10.4 9.6 4.8 4.4 0.6C11.4 2.6 17.8 8.4 20 14.5Z";
const BOX: Vec2 = Vec2::new(32.0, 30.0);
/// The shoulders, in the box: the wings beat around this height.
const SHOULDER_Y: f32 = 15.4;
/// Picture points per box unit in the shapes' pictures.
const RES: f32 = 3.0;

/// One person's state over the looks.
#[derive(Default)]
struct Ear {
    run: u32,
    miss: u32,
    on: bool,
    hz: f32,
    /// When the sound it last looked at arrived: the same instant again is nothing new.
    heard: Option<Instant>,
    next: f64,
    lane: f32,
    dir: f32,
}

struct Bird {
    who: String,
    start: f64,
    length: f64,
    /// (position, how large) along the path; the opacity follows from how far along it is.
    path: [(Pos2, f32); STEPS + 1],
    /// Path fraction at each point (out of the ring briskly, then steady).
    way: [f32; STEPS + 1],
    tilt: f32,
    dir: f32,
    pale: bool,
    /// One wing stroke in seconds, and where in its beat it starts.
    flap: f32,
    lag: f32,
}

#[derive(Default)]
pub struct Birds {
    ears: HashMap<String, Ear>,
    flock: Vec<Bird>,
    seed: u32,
    shapes: Option<[egui::TextureHandle; 3]>,
}

/// A spectrum as the web's AnalyserNode gives it without smoothing: dB per step of 47 Hz.
fn spectrum(x: &[f32; LOOK]) -> Vec<f32> {
    let n = LOOK;
    let (mut re, mut im): (Vec<f32>, Vec<f32>) = ((0..n).map(|i| x[i] * (0.42 - 0.5 * (2.0 * PI * i as f32 / n as f32).cos() + 0.08 * (4.0 * PI * i as f32 / n as f32).cos())).collect(), vec![0.0; n]);
    // the usual in-place transform: reorder, then combine in ever larger groups
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let ang = -2.0 * PI / len as f32;
        for start in (0..n).step_by(len) {
            for k in 0..len / 2 {
                let (c, s) = ((ang * k as f32).cos(), (ang * k as f32).sin());
                let (a, b) = (start + k, start + k + len / 2);
                let (tr, ti) = (re[b] * c - im[b] * s, re[b] * s + im[b] * c);
                re[b] = re[a] - tr;
                im[b] = im[a] - ti;
                re[a] += tr;
                im[a] += ti;
            }
        }
        len <<= 1;
    }
    (0..n / 2).map(|k| 20.0 * ((re[k] * re[k] + im[k] * im[k]).sqrt() / n as f32).max(1e-12).log10()).collect()
}

/// One look: the tone's frequency in Hz when the sound is one pure tone in a whistle's range, else 0.
fn tone(db: &[f32]) -> f32 {
    let k0 = ((B_LO / BIN_HZ).ceil() as usize).max(1);
    let k1 = ((B_HI / BIN_HZ).floor() as usize).min(db.len() - 1);
    let power: Vec<f32> = db.iter().map(|d| 10f32.powf(d / 10.0)).collect();
    let (mut peak, mut total) = (k0, 0.0);
    for k in k0..=k1 {
        total += power[k];
        if db[k] > db[peak] {
            peak = k;
        }
    }
    let hz = peak as f32 * BIN_HZ;
    if total <= 0.0 || !(F_LO..=F_HI).contains(&hz) {
        return 0.0; // the loudest thing must be the whistle itself
    }
    let w = ((LOBE / BIN_HZ).round() as usize).max(2);
    let near: f32 = (peak.saturating_sub(w).max(k0)..=(peak + w).min(k1)).map(|k| power[k]).sum();
    if near >= PURE * total && 10.0 * near.log10() >= LOUD {
        hz
    } else {
        0.0
    }
}

impl Ear {
    /// True while they whistle; `hz` is the pitch. One look that fails in between does not break a run.
    fn hear(&mut self, db: &[f32]) -> bool {
        let hz = tone(db);
        if hz > 0.0 {
            self.run += 1;
            self.miss = 0;
            self.hz = hz;
            if self.run >= ON {
                self.on = true;
            }
        } else {
            self.miss += 1;
            if self.miss >= if self.on { OFF } else { 2 } {
                self.run = 0;
                self.on = false;
            }
        }
        self.on
    }

    fn rest(&mut self) {
        self.run = 0;
        self.miss = 0;
        self.on = false;
    }
}

/// The points of an SVG path of M, L, C and Z in absolute numbers, its curves cut into short lines.
fn outline(d: &str) -> Vec<Pos2> {
    // each command letter with the numbers after it
    let mut nums: Vec<(char, Vec<f32>)> = Vec::new();
    let mut cmd = ' ';
    let mut buf = String::new();
    let flush = |cmd: char, buf: &mut String, nums: &mut Vec<(char, Vec<f32>)>| {
        if cmd != ' ' {
            nums.push((cmd, buf.split(|c: char| c == ' ' || c == ',').filter(|t| !t.is_empty()).filter_map(|t| t.parse().ok()).collect()));
        }
        buf.clear();
    };
    for ch in d.chars() {
        if ch.is_ascii_alphabetic() {
            flush(cmd, &mut buf, &mut nums);
            cmd = ch;
        } else {
            buf.push(ch);
        }
    }
    flush(cmd, &mut buf, &mut nums);
    let mut pts: Vec<Pos2> = Vec::new();
    for (cmd, v) in nums {
        match cmd {
            'M' | 'L' => pts.extend(v.chunks_exact(2).map(|c| pos2(c[0], c[1]))),
            'C' => {
                for c in v.chunks_exact(6) {
                    let p0 = *pts.last().unwrap_or(&Pos2::ZERO);
                    let (p1, p2, p3) = (pos2(c[0], c[1]), pos2(c[2], c[3]), pos2(c[4], c[5]));
                    for i in 1..=12 {
                        let t = i as f32 / 12.0;
                        let u = 1.0 - t;
                        pts.push((u * u * u * p0.to_vec2() + 3.0 * u * u * t * p1.to_vec2() + 3.0 * u * t * t * p2.to_vec2() + t * t * t * p3.to_vec2()).to_pos2());
                    }
                }
            }
            _ => {}
        }
    }
    pts
}

/// A shape as a picture: white, as opaque as the shape covers each point (16 samples per point).
fn picture(ctx: &egui::Context, name: &str, d: &str) -> egui::TextureHandle {
    let pts = outline(d);
    let (w, h) = ((BOX.x * RES) as usize, (BOX.y * RES) as usize);
    let inside = |x: f32, y: f32| {
        let mut odd = false;
        let mut j = pts.len() - 1;
        for i in 0..pts.len() {
            let (a, b) = (pts[i], pts[j]);
            if (a.y > y) != (b.y > y) && x < (b.x - a.x) * (y - a.y) / (b.y - a.y) + a.x {
                odd = !odd;
            }
            j = i;
        }
        odd
    };
    let mut pixels = Vec::with_capacity(w * h);
    for py in 0..h {
        for px in 0..w {
            let mut hit = 0;
            for sy in 0..4 {
                for sx in 0..4 {
                    if inside((px as f32 + (sx as f32 + 0.5) / 4.0) / RES, (py as f32 + (sy as f32 + 0.5) / 4.0) / RES) {
                        hit += 1;
                    }
                }
            }
            let a = (hit * 255 / 16) as u8;
            pixels.push(Color32::from_rgba_premultiplied(a, a, a, a));
        }
    }
    ctx.load_texture(name, egui::ColorImage { size: [w, h], pixels }, egui::TextureOptions::LINEAR)
}

impl Birds {
    fn random(&mut self) -> f32 {
        if self.seed == 0 {
            self.seed = 0x9e37_79b9 ^ std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos()).unwrap_or(1);
        }
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        (self.seed >> 8) as f32 / 16_777_216.0
    }

    pub fn clear(&mut self) {
        self.ears.clear();
        self.flock.clear();
    }

    /// One look at one person's newest sound. `lvl`: their ring's bars; `avatar`: where their avatar is
    /// in the window (None: out of sight); `arrived`: when that sound arrived.
    #[allow(clippy::too_many_arguments)]
    pub fn listen(&mut self, who: &str, sound: Option<(&[f32; LOOK], Instant)>, lvl: &[f32], muted: bool, avatar: Option<Pos2>, window: Rect, now: f64) {
        let awake = lvl.iter().any(|l| *l > AWAKE);
        let ear = self.ears.entry(who.to_string()).or_default();
        let Some((x, arrived)) = sound.filter(|_| !muted && awake) else {
            ear.rest();
            return;
        };
        if ear.heard == Some(arrived) {
            ear.rest(); // the same instant again: the sound stands still, nothing new to hear
            return;
        }
        ear.heard = Some(arrived);
        let was = ear.on;
        if !ear.hear(&spectrum(x)) {
            return;
        }
        let hz = ear.hz;
        if !was {
            // the whistle starts: the first two leave together
            self.fly(who, avatar, hz, true, 0.0, window, now);
            self.fly(who, avatar, hz, false, 0.090, window, now);
            if let Some(e) = self.ears.get_mut(who) {
                e.next = now + GAP;
            }
        } else if now >= ear.next {
            self.fly(who, avatar, hz, false, 0.0, window, now);
            let wait = GAP * (0.7 + 0.6 * self.random() as f64);
            if let Some(e) = self.ears.get_mut(who) {
                e.next = now + wait;
            }
        }
    }

    /// `first`: this bird opens a whistle, which settles which way its flock flies.
    #[allow(clippy::too_many_arguments)]
    fn fly(&mut self, who: &str, avatar: Option<Pos2>, hz: f32, first: bool, delay: f64, window: Rect, now: f64) {
        let Some(c) = avatar.filter(|c| window.y_range().contains(c.y)) else { return }; // their row is out of sight
        if self.flock.iter().filter(|b| b.who == who).count() >= MAX {
            return;
        }
        let (mut lane, mut dir) = self.ears.get(who).map(|e| (e.lane, e.dir)).unwrap_or((1.0, 1.0));
        if lane == 0.0 {
            lane = 1.0;
        }
        if first || dir == 0.0 {
            dir = if c.x - window.min.x < window.width() * 0.6 { 1.0 } else { -1.0 }; // towards the side with more room
        }
        lane = -lane; // the two lines, in turn
        if let Some(e) = self.ears.get_mut(who) {
            e.lane = lane;
            e.dir = dir;
        }
        let high = ((hz / F_LO).ln() / (F_HI / F_LO).ln()).clamp(0.0, 1.0); // 0 a low whistle .. 1 a high one
        let a = 0.45 + 0.5 * high + lane * 0.11 + (self.random() - 0.5) * 0.1; // rad above level: 26 to 54 degrees, the lines 12 apart
        let (ux, uy) = (dir * a.cos(), -a.sin());
        let room = (if dir > 0.0 { window.max.x - c.x } else { c.x - window.min.x }) / a.cos() - 30.0; // as far as the window's edge
        let far = room.clamp(200.0, 460.0) * (0.8 + 0.3 * self.random());
        let r0 = 21.0 + 3.0; // it starts on the ring
        let apart = lane * (5.0 + 9.0 * self.random()); // its line drifts off the other
        let sway = (1.5 + 2.0 * self.random()) * if self.random() < 0.5 { -1.0 } else { 1.0 };
        let turns = 1.0 + self.random();
        let lift = 10.0 + 22.0 * self.random(); // it keeps climbing: the path bends upward
        let size = 0.75 + 0.45 * self.random();
        let mut path = [(Pos2::ZERO, 0.0); STEPS + 1];
        let mut way = [0.0; STEPS + 1];
        for i in 0..=STEPS {
            let u = i as f32 / STEPS as f32;
            let t = 0.75 * u + 0.25 * (1.0 - (1.0 - u) * (1.0 - u)); // out of the ring briskly, then steady
            let d = r0 + far * t;
            let s = (apart + (t * turns * 2.0 * PI).sin() * sway) * t;
            let x = c.x + ux * d - uy * s * dir;
            let y = c.y + uy * d + ux * s * dir - lift * t * t;
            let grow = size * if t < 0.12 { 0.35 + 5.4 * t } else { 1.0 - 0.55 * (t - 0.12) }; // small in the distance
            path[i] = (pos2(x, y), grow);
            way[i] = t;
        }
        let bird = Bird {
            who: who.to_string(),
            start: now + delay,
            length: 2.6 + 0.8 * self.random() as f64,
            path,
            way,
            tilt: -dir * a * 0.6, // nose up, a little less than its path
            dir,
            pale: self.random() < 0.3,
            flap: 0.11 + 0.06 * self.random(), // one stroke: 3 to 4.5 beats a second
            lag: 0.3 * self.random(),
        };
        self.flock.push(bird);
    }

    /// Draws the flock over everything else. Returns true while a bird is in the air.
    pub fn draw(&mut self, ctx: &egui::Context, p: &Pal, now: f64) -> bool {
        self.flock.retain(|b| now < b.start + b.length);
        if self.flock.is_empty() {
            return false;
        }
        let shapes = self.shapes.get_or_insert_with(|| [picture(ctx, "bird-wing-far", WING_FAR), picture(ctx, "bird-wing", WING), picture(ctx, "bird-body", BODY)]);
        let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::new("flock")));
        for b in &self.flock {
            if now < b.start {
                continue; // it leaves a moment after the first
            }
            // where along its path: between two of its points
            let f = (((now - b.start) / b.length) as f32).clamp(0.0, 1.0) * STEPS as f32;
            let (i, part) = ((f.floor() as usize).min(STEPS - 1), f - f.floor().min(STEPS as f32 - 1.0));
            let (p0, g0) = b.path[i];
            let (p1, g1) = b.path[i + 1];
            let (at, grow) = (p0 + (p1 - p0) * part, g0 + (g1 - g0) * part);
            let t = b.way[i] + (b.way[i + 1] - b.way[i]) * part;
            let opacity = if t < 0.08 { t * 12.5 } else if t > 0.72 { (1.0 - t) / 0.28 } else { 1.0 };
            let tint = alpha(if b.pale { p.seal2 } else { p.seal }, opacity.clamp(0.0, 1.0));
            // the wings: up above the body, then down below it, eased, there and back
            let beat = |lead: f32| {
                let phase = ((now - b.start) as f32 + b.lag + lead) / b.flap;
                let x = phase.rem_euclid(2.0);
                let x = if x > 1.0 { 2.0 - x } else { x };
                let eased = x * x * (3.0 - 2.0 * x);
                1.0 - 1.8 * eased // from 1 (up) to -0.8 (down)
            };
            let (sin, cos) = b.tilt.sin_cos();
            // the page's element is 24 x 22.5 with the box of 32 x 30 in it, turned and sized around its middle
            let place = |q: Pos2| {
                let v = (q.to_vec2() - BOX / 2.0) * 0.75;
                let v = vec2(v.x * b.dir * grow, v.y * grow);
                at + vec2(v.x * cos - v.y * sin, v.x * sin + v.y * cos)
            };
            for (k, tex) in shapes.iter().enumerate() {
                let sy = match k {
                    0 => beat(0.03), // the far wing a touch ahead
                    1 => beat(0.0),
                    _ => 1.0,
                };
                let corner = |x: f32, y: f32| place(pos2(x, SHOULDER_Y + (y - SHOULDER_Y) * sy));
                let mut mesh = egui::Mesh::with_texture(tex.id());
                for (q, uv) in [(corner(0.0, 0.0), pos2(0.0, 0.0)), (corner(BOX.x, 0.0), pos2(1.0, 0.0)), (corner(BOX.x, BOX.y), pos2(1.0, 1.0)), (corner(0.0, BOX.y), pos2(0.0, 1.0))] {
                    mesh.vertices.push(egui::epaint::Vertex { pos: q, uv, color: tint });
                }
                mesh.indices.extend([0, 1, 2, 0, 2, 3]);
                painter.add(egui::Shape::mesh(mesh));
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sound(f: impl Fn(f32) -> f32) -> [f32; LOOK] {
        std::array::from_fn(|i| f(i as f32 / 48_000.0))
    }

    #[test]
    fn a_pure_tone_is_a_whistle_and_a_voice_is_not() {
        let whistle = sound(|t| 0.2 * (2.0 * PI * 1800.0 * t).sin());
        let hz = tone(&spectrum(&whistle));
        assert!((hz - 1800.0).abs() < 60.0, "heard {hz} Hz");
        // a voice: its energy is spread over its harmonics
        let voice = sound(|t| (1..=20).map(|h| (2.0 * PI * 150.0 * h as f32 * t).sin() / h as f32).sum::<f32>() * 0.1);
        assert_eq!(tone(&spectrum(&voice)), 0.0);
        // too low for a whistle, and too faint
        assert_eq!(tone(&spectrum(&sound(|t| 0.2 * (2.0 * PI * 300.0 * t).sin()))), 0.0);
        assert_eq!(tone(&spectrum(&sound(|t| 0.0002 * (2.0 * PI * 1800.0 * t).sin()))), 0.0);
    }

    #[test]
    fn six_looks_start_a_whistle_and_one_miss_does_not_end_it() {
        let whistle = spectrum(&sound(|t| 0.2 * (2.0 * PI * 2000.0 * t).sin()));
        let quiet = spectrum(&sound(|_| 0.0));
        let mut ear = Ear::default();
        for i in 1..=6 {
            assert_eq!(ear.hear(&whistle), i >= 6);
        }
        assert!(ear.hear(&quiet));
        assert!(ear.hear(&whistle));
        for _ in 0..4 {
            assert!(ear.hear(&quiet));
        }
        assert!(!ear.hear(&quiet));
    }

    #[test]
    fn the_shapes_are_read() {
        assert!(outline(BODY).len() > 40);
        assert!(outline(WING).len() > 20);
    }
}
