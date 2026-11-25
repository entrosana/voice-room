//! Whistle, and little birds fly out of your ring: the web app's Easter egg (site/birds.js), rebuilt.
//!
//! Hearing the whistle is the web app's own test, number for number; it runs with the rings' looks,
//! on their clock, at the page's 30 times a second (levels.rs). This file is what the window does with it.
//!
//! The birds are the page's three shapes (body, two wings that beat), flying the page's path: out of
//! the ring, up and towards the side with more room, in two loose lines, smaller and fainter with the
//! distance; the higher the whistle, the steeper the flock climbs. Nothing is recorded or sent.
use std::{collections::HashMap, f32::consts::PI};

use super::*;
use crate::levels::{Whistle, F_HI, F_LO, LOOKS};

const GAP: f64 = 0.150; // seconds between two birds of one whistle
const MAX: usize = 22; // birds in the air per person
const STEPS: usize = 12; // even steps along a bird's path, after the close ones at its start
/// Points along a bird's path: three close ones at the start (out of the ring and fully there within
/// about 0.1 s), then the even steps.
const POINTS: usize = 4 + STEPS;

// the page's three shapes, in a box of 32 x 30
const BODY: &str = "M7.5 17L5.8 14.7L11 15.2C13.6 13.8 17.6 13.4 20.6 14.1C21.9 13 24 12.9 25.2 14L28.2 15.2L25.4 16.1C24.6 17.3 22.8 17.8 21.2 17.3C18.2 18.6 13.8 18.4 11 17.3Z";
const WING_FAR: &str = "M17 14.5C18 10 20.6 5.4 24.8 1.8C24.9 6.4 23.6 11 21.6 14.4Z";
const WING: &str = "M13.6 14.9C12.6 10.4 9.6 4.8 4.4 0.6C11.4 2.6 17.8 8.4 20 14.5Z";
const BOX: Vec2 = Vec2::new(32.0, 30.0);
/// The shoulders, in the box: the wings beat around this height.
const SHOULDER_Y: f32 = 15.4;
/// Picture points per box unit in the shapes' pictures.
const RES: f32 = 3.0;

/// One person's flock as it leaves: which of their whistles the window has seen, when the next bird
/// is due, and which line and side the flock took.
#[derive(Default)]
struct Flight {
    starts: u32,
    next: f64,
    lane: f32,
    dir: f32,
}

struct Bird {
    who: String,
    start: f64,
    length: f64,
    /// (position, how large, how opaque) at each point of the path; in between, straight from one to the next.
    path: [(Pos2, f32, f32); POINTS],
    /// When each point is reached, as a share of the flight's time.
    at: [f32; POINTS],
    tilt: f32,
    dir: f32,
    pale: bool,
    /// One wing stroke in seconds, and where in its beat it starts.
    flap: f32,
    lag: f32,
}

#[derive(Default)]
pub struct Birds {
    flights: HashMap<String, Flight>,
    flock: Vec<Bird>,
    seed: u32,
    shapes: Option<[egui::TextureHandle; 3]>,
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
        self.flights.clear();
        self.flock.clear();
    }

    /// Forgets the flocks of people who are gone (should they come back, their whistles count from 0 again).
    pub fn keep(&mut self, here: impl Fn(&str) -> bool) {
        self.flights.retain(|who, _| here(who));
    }

    /// One person's whistle as the newest look has it (`tick`: that look's number). `avatar`: where
    /// their avatar is in the window (None: out of sight). A whistle that began since the window last
    /// drew sends its first three birds, even if it is over again (unless that was more than a second
    /// ago: the window was away); while it lasts, one more bird every now and then.
    pub fn whistle(&mut self, who: &str, w: Whistle, tick: u64, avatar: Option<Pos2>, window: Rect, now: f64) {
        let flight = self.flights.entry(who.to_string()).or_default();
        let began = w.starts != flight.starts && tick.saturating_sub(w.began) <= LOOKS as u64;
        flight.starts = w.starts;
        let due = now >= flight.next;
        if began {
            // the whistle starts: the first three leave together
            self.fly(who, avatar, w.hz, true, 0.0, window, now);
            self.fly(who, avatar, w.hz, false, 0.060, window, now);
            self.fly(who, avatar, w.hz, false, 0.120, window, now);
            if let Some(f) = self.flights.get_mut(who) {
                f.next = now + GAP;
            }
        } else if w.on && due {
            self.fly(who, avatar, w.hz, false, 0.0, window, now);
            let wait = GAP * (0.7 + 0.6 * self.random() as f64);
            if let Some(f) = self.flights.get_mut(who) {
                f.next = now + wait;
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
        let (mut lane, mut dir) = self.flights.get(who).map(|e| (e.lane, e.dir)).unwrap_or((1.0, 1.0));
        if lane == 0.0 {
            lane = 1.0;
        }
        if first || dir == 0.0 {
            dir = if c.x - window.min.x < window.width() * 0.6 { 1.0 } else { -1.0 }; // towards the side with more room
        }
        lane = -lane; // the two lines, in turn
        if let Some(e) = self.flights.get_mut(who) {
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
        let mut path = [(Pos2::ZERO, 0.0, 0.0); POINTS];
        let mut at = [0.0; POINTS];
        for i in 0..POINTS {
            // closer points at the start, then even steps
            let u = match i {
                0 => 0.0,
                1 => 0.012,
                2 => 0.025,
                _ => 0.05 + 0.95 * (i - 3) as f32 / STEPS as f32,
            };
            let t = 0.75 * u + 0.25 * (1.0 - (1.0 - u) * (1.0 - u)); // out of the ring briskly, then steady
            let d = r0 + far * t;
            let s = (apart + (t * turns * 2.0 * PI).sin() * sway) * t;
            let x = c.x + ux * d - uy * s * dir;
            let y = c.y + uy * d + ux * s * dir - lift * t * t;
            let grow = size * if t < 0.05 { 0.35 + 13.0 * t } else { 1.0 - 0.55 * (t - 0.05) }; // small in the distance
            let opacity = if t < 0.03 { t / 0.03 } else if t > 0.72 { (1.0 - t) / 0.28 } else { 1.0 };
            path[i] = (pos2(x, y), grow, opacity);
            at[i] = u;
        }
        let bird = Bird {
            who: who.to_string(),
            start: now + delay,
            length: 2.6 + 0.8 * self.random() as f64,
            path,
            at,
            tilt: -dir * a * 0.6, // nose up, a little less than its path
            dir,
            pale: self.random() < 0.3,
            flap: 0.11 + 0.06 * self.random(), // one stroke: 3 to 4.5 beats a second
            lag: 0.3 * self.random(),
        };
        self.flock.push(bird);
    }

    /// Draws the flock over everything else; while a dialog is open (`under`), under it and its dimming, as
    /// birds on the page stay under the browser's own dialog. Returns true while a bird is in the air.
    pub fn draw(&mut self, ctx: &egui::Context, p: &Pal, now: f64, under: bool) -> bool {
        self.flock.retain(|b| now < b.start + b.length);
        if self.flock.is_empty() {
            return false;
        }
        let shapes = self.shapes.get_or_insert_with(|| [picture(ctx, "bird-wing-far", WING_FAR), picture(ctx, "bird-wing", WING), picture(ctx, "bird-body", BODY)]);
        let order = if under { egui::Order::Middle } else { egui::Order::Foreground };
        let painter = ctx.layer_painter(egui::LayerId::new(order, egui::Id::new("flock")));
        for b in &self.flock {
            if now < b.start {
                continue; // it leaves a moment after the first
            }
            // where along its path: between two of its points
            let f = (((now - b.start) / b.length) as f32).clamp(0.0, 1.0);
            let i = (0..POINTS - 1).rev().find(|i| b.at[*i] <= f).unwrap_or(0);
            let part = ((f - b.at[i]) / (b.at[i + 1] - b.at[i])).clamp(0.0, 1.0);
            let (p0, g0, o0) = b.path[i];
            let (p1, g1, o1) = b.path[i + 1];
            let (at, grow, opacity) = (p0 + (p1 - p0) * part, g0 + (g1 - g0) * part, o0 + (o1 - o0) * part);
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

    #[test]
    fn the_shapes_are_read() {
        assert!(outline(BODY).len() > 40);
        assert!(outline(WING).len() > 20);
    }

    /// The window's part of a whistle: its start sends three birds at once, also when the window only
    /// hears of it after it is over; while it lasts more follow; someone who left and came back
    /// does not send birds for whistles from before.
    #[test]
    fn a_whistle_sends_birds_even_when_the_window_looks_late() {
        let window = Rect::from_min_size(pos2(0.0, 0.0), vec2(470.0, 880.0));
        let at = Some(pos2(60.0, 400.0));
        let mut birds = Birds::default();
        let w = |on: bool, starts: u32, began: u64| Whistle { on, hz: 2000.0, starts, began };
        birds.whistle("a", Whistle::default(), 1, at, window, 0.0);
        assert_eq!(birds.flock.len(), 0);
        // began and already ended between two frames
        birds.whistle("a", w(false, 1, 20), 30, at, window, 1.0);
        assert_eq!(birds.flock.len(), 3);
        // nothing more while nobody whistles
        birds.whistle("a", w(false, 1, 20), 60, at, window, 2.0);
        assert_eq!(birds.flock.len(), 3);
        // a whistle that lasts: three at its start, then one more each time the gap has passed
        birds.whistle("a", w(true, 2, 88), 90, at, window, 3.0);
        assert_eq!(birds.flock.len(), 6);
        birds.whistle("a", w(true, 2, 88), 91, at, window, 3.05);
        assert_eq!(birds.flock.len(), 6);
        birds.whistle("a", w(true, 2, 88), 96, at, window, 3.0 + GAP + 0.001);
        assert_eq!(birds.flock.len(), 7);
        // a whistle from while the window was away (minimised): no birds for it afterwards
        birds.whistle("a", w(false, 3, 200), 200 + 20 * LOOKS as u64, at, window, 30.0);
        assert_eq!(birds.flock.len(), 7);
        // gone and back: the count starts over on both sides
        birds.keep(|who| who != "a");
        birds.whistle("a", Whistle::default(), 901, at, window, 31.0);
        assert_eq!(birds.flock.len(), 7);
        // out of sight: no bird
        birds.whistle("b", w(true, 1, 901), 902, None, window, 31.0);
        assert_eq!(birds.flock.len(), 7);
        // a bird is fully there within about 0.1 s of leaving, and gone at the end of its flight
        let b = &birds.flock[0];
        assert!((b.path[0].2, b.path[POINTS - 1].2) == (0.0, 0.0) && b.path[2].2 == 1.0 && b.at[2] * (b.length as f32) < 0.1);
    }
}
