//! The owner dashboard, drawn by the app: the page at /owner (site/switch.php), card for card, in the
//! page's own words. What it shows comes from the site as data (api.rs `dashboard`; the site answers so
//! only with the change in server/), and its buttons send the page's own forms, field for field.
use std::collections::HashMap;

use serde_json::Value;

use super::*;

const ROOMS_ABOUT: &str = "Everyone picks a room before joining. A room with a password needs it, from individual logins too; you never need one. A room without a password is open: anyone who opens the page can join it, under any name. Closing a room disconnects everyone in it and hides it until you open it again. Each room has a link with its name that opens the page with that room chosen; after a rename the old link still works. A room with a password can also be end-to-end encrypted: then its password never reaches this server and nobody can listen without it, you included, though you can still mute and remove people there.";
const PRIVATE_ABOUT: &str = "Every individual login can have one private room. With a password it is end-to-end encrypted: the password never reaches this server, so nobody can listen in without it, not you, not Metanet, not LiveKit. Without a password it is open: anyone with its link can join, and it is not encrypted. You see whose room it is and how many are in it, not who. You can delete one (everyone in it is disconnected; its owner can make a new one), but not enter a locked one without its password.";
const PEOPLE_ABOUT: &str = "An individual login starts with a personal link, an invitation for one person. With it they choose their own password, once. After that they log in with their name and that password on any device, with no time limit, until you revoke them. They can change their name and password themselves. Revoking one person changes nothing for the others.";
const ACCOUNT_ABOUT: &str = "Once a username is set, signing in with the password asks for it too (empty: the password alone). Username and password also work under Individual login on the room page: one login for both. A new password signs you out on your other devices; your owner link keeps working.";
const E2EE_NEW: &str = "End-to-end encrypted: the password stays on this device, the server keeps only a proof of it, and you need it too to join (it can't be recovered, only replaced)";
const E2EE_ROOM: &str = "End-to-end encrypted (the password stays on this device; you need it too)";

/// One of the page's forms, ready to send: its fields, and for an end-to-end encrypted room the
/// password that is turned into a proof on this device and never sent.
struct Post {
    fields: Vec<(String, String)>,
    secret: Option<String>,
}

fn form(action: &str, fields: &[(&str, &str)]) -> Post {
    let mut all = vec![("action".to_string(), action.to_string())];
    all.extend(fields.iter().map(|(k, v)| (k.to_string(), v.to_string())));
    Post { fields: all, secret: None }
}

#[derive(Default)]
struct RoomEdit {
    open: bool,
    pw: String,
    e2ee: Option<bool>,
    name: Option<String>,
}

/// What is typed into the dashboard's forms and which of its fold-outs are open.
pub struct Form {
    loaded_at: f64,
    rooms: HashMap<String, RoomEdit>,
    nr_name: String,
    nr_pw: String,
    nr_e2ee: bool,
    nr_listed: bool,
    mp_open: bool,
    mp_pw: String,
    mp_pw2: String,
    sw_to: Option<String>,
    sw_force: bool,
    np_name: String,
    oa_user: Option<String>,
    oa_cur: String,
    oa_new: String,
    oa_new2: String,
}

impl Default for Form {
    fn default() -> Self {
        Form {
            loaded_at: -100.0,
            rooms: HashMap::new(),
            nr_name: String::new(),
            nr_pw: String::new(),
            nr_e2ee: false,
            nr_listed: true,
            mp_open: false,
            mp_pw: String::new(),
            mp_pw2: String::new(),
            sw_to: None,
            sw_force: false,
            np_name: String::new(),
            oa_user: None,
            oa_cur: String::new(),
            oa_new: String::new(),
            oa_new2: String::new(),
        }
    }
}

fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or("")
}

fn b(v: &Value, k: &str) -> bool {
    v.get(k).and_then(Value::as_bool).unwrap_or(false)
}

fn list<'a>(v: &'a Value, k: &str) -> &'a [Value] {
    v.get(k).and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[])
}

/// .flash: what the last form answered.
fn flash(ui: &mut Ui, p: &Pal, sz: &Sz, text: &str, err: bool) {
    let hue = if err { p.warn } else { p.verify };
    egui::Frame::new()
        .fill(mix(hue, 0.10, p.surface))
        .stroke(Stroke::new(1.0_f32, alpha(hue, if err { 0.60 } else { 0.55 })))
        .corner_radius(8)
        .inner_margin(egui::Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            widgets::text(ui, theme::para(ui, text, theme::sans(sz.small), p.ink, 0.0, ui.available_width(), 1.6));
        });
    ui.add_space(14.0);
}

/// .badge: a small outlined word behind a heading ("active").
fn badge(ui: &mut Ui, p: &Pal, at: Pos2, text: &str, on: bool) {
    let color = if on { p.seal } else { p.muted };
    let g = theme::line(ui, text, theme::mono(11.52), color, 0.06 * 11.52);
    let size = vec2(g.size().x + 2.0 * 0.6 * 11.52, (11.52_f32 * 1.6 + 2.0 * 0.1 * 11.52 + 2.0).round());
    let rect = Rect::from_min_size(pos2(at.x, at.y - size.y / 2.0), size);
    ui.painter().rect_stroke(rect, CornerRadius::same(255), Stroke::new(1.0_f32, if on { alpha(p.seal, 0.6) } else { p.line2 }), StrokeKind::Inside);
    ui.painter().galley(rect.center() - g.size() / 2.0, g, color);
}

/// .h2 with a badge behind it.
fn h2_badge(ui: &mut Ui, p: &Pal, text: &str, word: &str) {
    let g = theme::para(ui, text, theme::sans(18.4), p.ink, -0.09, f32::INFINITY, 1.6);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), widgets::text_height(&g)), Sense::hover());
    let after = rect.min.x + g.size().x + 0.5 * 11.52;
    widgets::paint_text(ui.painter(), rect.min, g);
    badge(ui, p, pos2(after, rect.center().y), word, false);
    ui.add_space(10.0);
}

fn h3(ui: &mut Ui, p: &Pal, text: &str) {
    ui.add_space(18.0);
    widgets::text(ui, theme::line(ui, text, theme::sans(15.2), p.ink2, 0.0));
    ui.add_space(8.0);
}

/// .unote: a quiet line under a block.
fn unote(ui: &mut Ui, p: &Pal, sz: &Sz, text: &str) {
    ui.add_space(10.0);
    widgets::text(ui, theme::para(ui, text, theme::sans(sz.small), p.muted, 0.0, ui.available_width(), 1.6));
}

/// .ulabel: what is measured on the left, its value on the right.
fn ulabel(ui: &mut Ui, p: &Pal, sz: &Sz, label: &str, value: &str) {
    ui.add_space(8.0);
    let v = theme::line(ui, value, theme::mono(sz.small), p.ink, 0.0);
    let l = widgets::clipped(ui, label, theme::sans(sz.small), p.ink2, 0.0, (ui.available_width() - v.size().x - 10.0).max(40.0));
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), l.size().y.max(v.size().y)), Sense::hover());
    ui.painter().galley(pos2(rect.min.x, widgets::mid16(ui.ctx(), rect.center().y, &l)), l, p.ink2);
    ui.painter().galley(pos2(rect.max.x - v.size().x, widgets::mid16(ui.ctx(), rect.center().y, &v)), v, p.ink);
    ui.add_space(4.0);
}

/// progress.bar
fn bar(ui: &mut Ui, p: &Pal, pct: f64, hot: bool) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 6.0), Sense::hover());
    ui.painter().rect_filled(rect, 3, p.surface);
    let w = rect.width() * (pct as f32 / 100.0).clamp(0.0, 1.0);
    if w > 0.5 {
        ui.painter().rect_filled(Rect::from_min_size(rect.min, vec2(w.max(6.0), 6.0)), 3, if hot { p.warn } else { p.seal });
    }
}

/// .plist li: its frame.
fn row_frame<R>(ui: &mut Ui, p: &Pal, add: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Frame::new()
        .fill(p.surface2)
        .stroke(Stroke::new(1.0_f32, mix(p.line, 0.6, p.surface2)))
        .corner_radius(8)
        .inner_margin(egui::Margin { left: 14, right: 8, top: 8, bottom: 8 })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

/// A row's first line: a name with a quiet line under it on the left; on the right small buttons
/// (label, in the warning colour or not) or a value. Returns the button clicked.
fn row_head(ui: &mut Ui, p: &Pal, sz: &Sz, name: &str, small: &str, dim: bool, buttons: &[(&str, bool)], value: Option<(&str, bool)>) -> Option<usize> {
    let buttons_w = buttons.iter().map(|x| widgets::small_ctl_width(ui, sz, x.0)).sum::<f32>() + 6.0 * buttons.len().saturating_sub(1) as f32;
    let value_g = value.map(|(t, known)| theme::line(ui, t, theme::mono(sz.small), if known { p.ink } else { p.muted }, 0.0));
    let right = buttons_w.max(value_g.as_ref().map(|g| g.size().x + 6.0).unwrap_or(0.0));
    let text_w = (ui.available_width() - right - if right > 0.0 { 12.0 } else { 0.0 }).max(80.0);
    let fade = |c: Color32| if dim { mix(c, 0.65, p.surface2) } else { c };
    let name_g = theme::para(ui, name, theme::sans(sz.body), fade(p.ink), 0.0, text_w, 1.6);
    let small_g = (!small.is_empty()).then(|| theme::para(ui, small, theme::sans(sz.small), fade(p.muted), 0.0, text_w, 1.6));
    let h = (name_g.size().y + small_g.as_ref().map(|g| g.size().y).unwrap_or(0.0)).max(sz.small * 2.5 + 2.0);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::hover());
    let top = rect.center().y - (name_g.size().y + small_g.as_ref().map(|g| g.size().y).unwrap_or(0.0)) / 2.0;
    let name_h = name_g.size().y;
    ui.painter().galley(pos2(rect.min.x, top), name_g, p.ink);
    if let Some(g) = small_g {
        ui.painter().galley(pos2(rect.min.x, top + name_h), g, p.muted);
    }
    if let Some(g) = value_g {
        ui.painter().galley(pos2(rect.max.x - 6.0 - g.size().x, widgets::mid16(ui.ctx(), rect.center().y, &g)), g, p.ink);
    }
    let mut clicked = None;
    let mut x = rect.max.x - buttons_w;
    let bh = (sz.small * 2.5 + 2.0).round();
    for (i, (label, danger)) in buttons.iter().enumerate() {
        let w = widgets::small_ctl_width(ui, sz, label);
        let r = Rect::from_min_size(pos2(x, rect.center().y - bh / 2.0), vec2(w, bh));
        let resp = ui.put(r, |ui: &mut Ui| widgets::small_ctl(ui, p, sz, label, *danger));
        if resp.clicked() {
            clicked = Some(i);
        }
        x += w + 6.0;
    }
    clicked
}

/// .redit > summary: the line that folds a form in and out.
fn summary(ui: &mut Ui, p: &Pal, sz: &Sz, text: &str, open: &mut bool) {
    let g = theme::line(ui, text, theme::sans(sz.small), p.ink2, 0.0);
    let (rect, resp) = ui.allocate_exact_size(vec2(g.size().x + 16.0, g.size().y + 4.0), Sense::click());
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    let c = pos2(rect.min.x + 5.0, rect.center().y);
    let pts = if *open { vec![c + vec2(-4.0, -2.5), c + vec2(4.0, -2.5), c + vec2(0.0, 3.5)] } else { vec![c + vec2(-2.5, -4.0), c + vec2(-2.5, 4.0), c + vec2(3.5, 0.0)] };
    ui.painter().add(egui::Shape::convex_polygon(pts, p.ink2, Stroke::NONE));
    ui.painter().galley(pos2(rect.min.x + 16.0, widgets::mid16(ui.ctx(), rect.center().y, &g)), g, p.ink2);
    if resp.clicked() {
        *open = !*open;
    }
}

/// .opt: one choice of a few, in its own frame. Returns true when it was clicked.
fn option(ui: &mut Ui, p: &Pal, sz: &Sz, title: &str, mark: &str, about: &str, chosen: bool, current: bool, ready: bool) -> bool {
    let fade = |c: Color32| if ready { c } else { mix(c, 0.5, p.surface) };
    let out = egui::Frame::new()
        .fill(fade(p.surface2))
        .stroke(Stroke::new(1.0_f32, fade(if current { p.seal } else { p.line })))
        .corner_radius(8)
        .inner_margin(egui::Margin::symmetric(14, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let x = ui.cursor().min.x + 13.0 + 0.75 * sz.body;
            let w = ui.available_width() - 13.0 - 0.75 * sz.body;
            let parts = [(title, theme::sans_bold(sz.body), fade(p.ink), false), (if mark.is_empty() { "" } else { "  " }, theme::sans(sz.body), p.ink, false), (mark, theme::mono(sz.small), fade(p.seal), false)];
            let head = theme::rich(ui, &parts, w, 1.6);
            let small = theme::para(ui, about, theme::sans(sz.small), fade(p.muted), 0.0, w, 1.6);
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), head.size().y + small.size().y), Sense::hover());
            let c = pos2(rect.min.x + 6.5, rect.min.y + 0.3 * sz.body + 6.5 + 2.0);
            ui.painter().circle_filled(c, 6.5, fade(p.surface));
            ui.painter().circle_stroke(c, 6.0, Stroke::new(1.0_f32, fade(if chosen { p.seal } else { p.control })));
            if chosen {
                ui.painter().circle_filled(c, 3.5, fade(p.seal));
            }
            let head_h = head.size().y;
            ui.painter().galley(pos2(x, rect.min.y), head, p.ink);
            ui.painter().galley(pos2(x, rect.min.y + head_h), small, p.muted);
        });
    ui.add_space(10.0);
    let resp = ui.interact(out.response.rect, ui.id().with(("opt", title)), if ready { Sense::click() } else { Sense::hover() });
    ready && resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

impl App {
    /// The whole dashboard: the page's cards, one under the other.
    pub(super) fn owner_view(&mut self, ui: &mut Ui, p: &Pal, sz: &Sz, st: &State) {
        // the page shows what was true when it was loaded; here it is read again every 10 s while open
        let now = ui.input(|i| i.time);
        if !st.dash.busy && now - self.dash.loaded_at > 10.0 {
            self.dash.loaded_at = now;
            self.send(Cmd::DashLoad);
        }
        ui.ctx().request_repaint_after(std::time::Duration::from_secs(1));

        if st.dash.off {
            widgets::card(ui, p, sz, |ui| {
                h2(ui, p, "Owner dashboard");
                occ(ui, p, sz, "This site does not hand its dashboard to the app yet. Until it does, the dashboard opens in your browser.");
                if widgets::primary(ui, p, None, "Open in the browser", true).clicked() {
                    ui.ctx().open_url(egui::OpenUrl::new_tab(format!("{}/owner", self.site.trim_end_matches('/'))));
                }
            });
            return;
        }
        let Some(d) = st.dash.data.clone() else {
            widgets::card(ui, p, sz, |ui| {
                let (text, err) = if st.dash.msg.is_empty() { ("Checking…", false) } else { (st.dash.msg.as_str(), st.dash.err) };
                widgets::text(ui, theme::para(ui, text, theme::sans(sz.small), if err { p.warn } else { p.muted }, 0.0, ui.available_width(), 1.6));
            });
            return;
        };
        if self.dash.oa_user.is_none() {
            self.dash.oa_user = Some(s(&d, "owner").to_string());
        }

        // the page shows a refused new room, account change or personal link at its own form; all else on top
        let at_form = |action: &str| st.dash.err && st.dash.action == action && !st.dash.msg.is_empty();
        let on_top = !st.dash.msg.is_empty() && !["addroom", "account", "addperson"].iter().any(|a| at_form(a));
        if on_top {
            flash(ui, p, sz, &st.dash.msg, st.dash.err);
        }
        let mut post: Option<Post> = None;

        // ---- in the rooms now
        widgets::card(ui, p, sz, |ui| {
            h2_badge(ui, p, "In the rooms now", s(&d, "backend_label"));
            let rooms = list(&d, "now");
            let private_now = d.get("private_now").and_then(Value::as_u64).unwrap_or(0);
            if !b(&d, "reachable") {
                occ(ui, p, sz, &format!("Could not reach {} to see who is in the rooms.", s(&d, "backend_label")));
            } else if rooms.is_empty() && private_now == 0 {
                occ(ui, p, sz, "Nobody is in any room.");
            } else {
                for room in rooms {
                    if b(room, "head") {
                        h3(ui, p, s(room, "name"));
                    }
                    for person in list(room, "people") {
                        let mut buttons: Vec<(&str, bool)> = Vec::new();
                        if b(person, "mute") {
                            buttons.push(("Mute", false));
                        } else if b(person, "unmute") {
                            buttons.push(("Unmute", false));
                        }
                        if b(person, "remove") {
                            buttons.push(("Remove", true));
                        }
                        let clicked = row_frame(ui, p, |ui| row_head(ui, p, sz, s(person, "name"), s(person, "small"), false, &buttons, None));
                        if let Some(i) = clicked {
                            let action = match buttons[i].0 {
                                "Mute" => "mute",
                                "Unmute" => "unmute",
                                _ => "kick",
                            };
                            post = Some(form(action, &[("room", s(room, "id")), ("identity", s(person, "identity"))]));
                        }
                        ui.add_space(8.0);
                    }
                    ui.add_space(8.0);
                }
                if private_now > 0 {
                    occ(ui, p, sz, &format!("In private rooms: {private_now} (who they are is not shown, see Private rooms)."));
                }
            }
        });

        // ---- rooms
        ui.add_space(16.0);
        widgets::card(ui, p, sz, |ui| {
            h2(ui, p, "Rooms");
            occ(ui, p, sz, ROOMS_ABOUT);
            let main = d.get("main").cloned().unwrap_or(Value::Null);
            row_frame(ui, p, |ui| row_head(ui, p, sz, s(&main, "name"), s(&main, "small"), false, &[], None));
            for room in list(&d, "rooms") {
                ui.add_space(8.0);
                let id = s(room, "id").to_string();
                let closed = b(room, "closed");
                let buttons: &[(&str, bool)] = if closed { &[("Open", false), ("Delete", true)] } else { &[("Close", true)] };
                let edit = self.dash.rooms.entry(id.clone()).or_default();
                ui.push_id(&id, |ui| {
                    row_frame(ui, p, |ui| {
                        if let Some(i) = row_head(ui, p, sz, s(room, "name"), s(room, "small"), closed, buttons, None) {
                            post = Some(form(["openroom", "deleteroom", "closeroom"][if closed { i } else { 2 }], &[("id", &id)]));
                        }
                        ui.add_space(12.0);
                        summary(ui, p, sz, "Password, name, link", &mut edit.open);
                        if !edit.open {
                            return;
                        }
                        ui.add_space(10.0);
                        let own_pw = b(room, "own_pw");
                        let e2ee = edit.e2ee.get_or_insert(b(room, "e2ee"));
                        let pw = widgets::field_with(ui, p, sz, if own_pw { "New password" } else { "Give it a password" }, &mut edit.pw, true, 4096, "", 8.0);
                        widgets::checkbox(ui, p, sz, E2EE_ROOM, e2ee);
                        ui.add_space(-8.0);
                        if (widgets::small_ctl(ui, p, sz, "Set password", false).clicked() || enter(&pw, ui)) && !edit.pw.is_empty() {
                            let mut f = form("roompw", &[("id", &id)]);
                            if *e2ee {
                                f.secret = Some(std::mem::take(&mut edit.pw)); // never sent: only its proof
                            } else {
                                f.fields.push(("password".to_string(), std::mem::take(&mut edit.pw)));
                            }
                            post = Some(f);
                        }
                        ui.add_space(12.0);
                        if own_pw {
                            let text = if b(room, "e2ee") { "Remove its password (then it is open to anyone and no longer encrypted)" } else { "Remove its password (then it is open to anyone)" };
                            if widgets::link(ui, p, sz, text).clicked() {
                                post = Some(form("roomnopw", &[("id", &id)]));
                            }
                            ui.add_space(12.0);
                        }
                        let name = edit.name.get_or_insert_with(|| s(room, "name").to_string());
                        let nm = widgets::field_with(ui, p, sz, "Name", name, false, 32, "", 8.0);
                        if widgets::small_ctl(ui, p, sz, "Rename", false).clicked() || enter(&nm, ui) {
                            post = Some(form("roomname", &[("id", &id), ("name", name.trim())]));
                            edit.name = None;
                        }
                        ui.add_space(12.0);
                        let listed = b(room, "listed");
                        if widgets::link(ui, p, sz, if listed { "Unlist it (only people with its link find it)" } else { "List it (everyone sees it in the room list)" }).clicked() {
                            post = Some(form("roomlisted", &[("id", &id), ("listed", if listed { "" } else { "1" })]));
                        }
                        ui.add_space(12.0);
                        widgets::link_field(ui, p, sz, "Link to this room", s(room, "link"));
                        ui.add_space(-17.6);
                    });
                });
            }
            // .padd: a new room
            ui.add_space(16.0 + 4.0);
            let a = widgets::field_with(ui, p, sz, "New room", &mut self.dash.nr_name, false, 32, "Name, e.g. Games", 17.6);
            let c = widgets::field_with(ui, p, sz, "Password (optional)", &mut self.dash.nr_pw, true, 4096, "Empty: open to anyone", 17.6);
            ui.add_space(-4.0);
            widgets::checkbox(ui, p, sz, E2EE_NEW, &mut self.dash.nr_e2ee);
            ui.add_space(-12.0);
            widgets::checkbox(ui, p, sz, "Listed: everyone sees it in the room list (unticked: only people with its link find it)", &mut self.dash.nr_listed);
            let go = widgets::primary(ui, p, None, "Create room", !st.dash.busy).clicked() || enter(&a, ui) || enter(&c, ui);
            let encrypted = self.dash.nr_e2ee && !self.dash.nr_pw.is_empty();
            if go && !self.dash.nr_name.trim().is_empty() && !(self.dash.nr_e2ee && self.dash.nr_pw.is_empty()) {
                let mut f = form("addroom", &[("name", self.dash.nr_name.trim()), ("listed", if self.dash.nr_listed { "1" } else { "" })]);
                let pw = std::mem::take(&mut self.dash.nr_pw);
                if encrypted {
                    f.secret = Some(pw);
                } else {
                    f.fields.push(("password".to_string(), pw));
                }
                post = Some(f);
                self.dash.nr_name.clear();
            }
            if at_form("addroom") {
                msg(ui, p, sz, &st.dash.msg, true);
            }
            // the main room's password (the general login)
            ui.add_space(6.0 + 16.0);
            summary(ui, p, sz, "Main room password", &mut self.dash.mp_open);
            if self.dash.mp_open {
                ui.add_space(10.0);
                let a = widgets::field(ui, p, sz, "New main room password", &mut self.dash.mp_pw, true, 4096);
                let c = widgets::field(ui, p, sz, "The same again", &mut self.dash.mp_pw2, true, 4096);
                occ(ui, p, sz, "The general login uses it. Whoever is in a room stays. Afterwards the vault copy (voice-room password) is out of date.");
                if widgets::small_ctl(ui, p, sz, "Set main room password", false).clicked() || enter(&a, ui) || enter(&c, ui) {
                    post = Some(form("mainpw", &[("password", &self.dash.mp_pw), ("password2", &self.dash.mp_pw2)]));
                    self.dash.mp_pw.clear();
                    self.dash.mp_pw2.clear();
                }
            }
        });

        // ---- private rooms
        ui.add_space(16.0);
        widgets::card(ui, p, sz, |ui| {
            h2(ui, p, "Private rooms");
            occ(ui, p, sz, PRIVATE_ABOUT);
            let rooms = list(&d, "private");
            if rooms.is_empty() {
                occ(ui, p, sz, "None yet.");
            }
            for (i, room) in rooms.iter().enumerate() {
                if i > 0 {
                    ui.add_space(8.0);
                }
                if row_frame(ui, p, |ui| row_head(ui, p, sz, s(room, "name"), s(room, "small"), false, &[("Delete", true)], None)).is_some() {
                    post = Some(form("closeprivate", &[("id", s(room, "id"))]));
                }
            }
        });

        // ---- usage this month
        ui.add_space(16.0);
        widgets::card(ui, p, sz, |ui| {
            h2(ui, p, "Usage this month");
            let usage = d.get("usage").cloned().unwrap_or(Value::Null);
            let block = |ui: &mut Ui, title: &str, v: &Value, add: &dyn Fn(&mut Ui, &Value)| {
                let on = b(v, "on");
                if on {
                    let r = Rect::from_min_size(ui.cursor().min, vec2(ui.available_width(), 10.0));
                    ui.painter().add(Shadow { offset: [0, 0], blur: 14, spread: 0, color: alpha(p.seal, 0.18) }.as_shape(r.expand2(vec2(-6.0, 40.0)).translate(vec2(0.0, 46.0)), 8));
                }
                egui::Frame::new()
                    .fill(p.surface2)
                    .stroke(Stroke::new(1.0_f32, if on { p.seal } else { mix(p.line, 0.7, p.surface2) }))
                    .corner_radius(8)
                    .inner_margin(egui::Margin::symmetric(14, 12))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        let g = theme::line(ui, title, theme::sans_bold(sz.body), p.ink, 0.0);
                        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), g.size().y.max(20.0)), Sense::hover());
                        let after = rect.min.x + g.size().x + 0.5 * 11.52;
                        ui.painter().galley(pos2(rect.min.x, widgets::mid16(ui.ctx(), rect.center().y, &g)), g, p.ink);
                        badge(ui, p, pos2(after, rect.center().y), if on { "active" } else { "standby" }, on);
                        add(ui, v);
                    });
                ui.add_space(12.0);
            };
            block(ui, "LiveKit Cloud", usage.get("cloud").unwrap_or(&Value::Null), &|ui, v| {
                let pct = |k: &str| v.get(k).and_then(Value::as_f64).unwrap_or(0.0);
                ulabel(ui, p, sz, "Participant-minutes", s(v, "minutes"));
                bar(ui, p, pct("minutes_pct"), pct("minutes_pct") >= 80.0);
                ulabel(ui, p, sz, "Data to listeners (estimate)", s(v, "data"));
                bar(ui, p, pct("data_pct"), pct("data_pct") >= 80.0);
                ulabel(ui, p, sz, "Most at once", s(v, "peak"));
                // .unote with its link
                ui.add_space(10.0);
                let f = theme::sans(sz.small);
                let (before, link) = ("Free plan, CHF 0. Exact figures: ", "LiveKit dashboard");
                let g = theme::rich(ui, &[(before, f.clone(), p.muted, false), (link, f.clone(), p.ink2, true), (".", f, p.muted, false)], ui.available_width(), 1.6);
                let (resp, origin) = widgets::text_click(ui, g.clone());
                let on_link = |at: Pos2| {
                    let i = g.cursor_from_pos(at - origin).ccursor.index;
                    (before.chars().count()..before.chars().count() + link.chars().count()).contains(&i)
                };
                if resp.hover_pos().map(on_link).unwrap_or(false) {
                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    if resp.clicked() {
                        ui.ctx().open_url(egui::OpenUrl::new_tab("https://cloud.livekit.io"));
                    }
                }
            });
            block(ui, "Metanet", usage.get("metanet").unwrap_or(&Value::Null), &|ui, v| {
                ulabel(ui, p, sz, "Server", s(v, "server"));
                if b(v, "running") {
                    let cpu = v.get("cpu_pct").and_then(Value::as_f64).unwrap_or(0.0);
                    ulabel(ui, p, sz, "CPU", s(v, "cpu"));
                    bar(ui, p, cpu, cpu >= 80.0);
                    ulabel(ui, p, sz, "Memory", s(v, "memory"));
                }
                ulabel(ui, p, sz, "Participant-minutes", s(v, "minutes"));
                unote(ui, p, sz, "Hosting S, unlimited traffic, already paid. Audio over TCP.");
            });
            ui.add_space(-12.0);
            unote(ui, p, sz, s(&usage, "note"));
        });

        // ---- media server
        ui.add_space(16.0);
        widgets::card(ui, p, sz, |ui| {
            h2(ui, p, "Media server");
            let backends = list(&d, "backends");
            let current = backends.iter().find(|x| b(x, "current")).map(|x| s(x, "id").to_string()).unwrap_or_default();
            let chosen = self.dash.sw_to.clone().unwrap_or_else(|| current.clone());
            for x in backends {
                let id = s(x, "id");
                if option(ui, p, sz, s(x, "label"), if b(x, "current") { "active" } else { "" }, s(x, "about"), chosen == id, b(x, "current"), b(x, "ready")) {
                    self.dash.sw_to = Some(id.to_string());
                }
            }
            ui.add_space(-6.0);
            widgets::checkbox(ui, p, sz, "Switch even if people are in the room (they get disconnected and rejoin on the new server)", &mut self.dash.sw_force);
            if widgets::primary(ui, p, None, "Switch", !st.dash.busy).clicked() {
                post = Some(form("switch", &[("to", &chosen), ("force", if self.dash.sw_force { "1" } else { "" })]));
                self.dash.sw_force = false;
                self.dash.sw_to = None;
            }
        });

        // ---- individual logins
        ui.add_space(16.0);
        widgets::card(ui, p, sz, |ui| {
            h2(ui, p, "Individual logins");
            occ(ui, p, sz, PEOPLE_ABOUT);
            if !st.dash.link.is_empty() {
                // a personal link is shown exactly once
                let f = theme::sans(sz.small);
                let parts = [
                    (if st.dash.relinked { "New link for " } else { "Personal link for " }, f.clone(), p.muted, false),
                    (st.dash.link_name.as_str(), theme::sans_bold(sz.small), p.ink, false),
                    (if st.dash.relinked { ": their old password and logins no longer work" } else { "" }, f.clone(), p.muted, false),
                    (". Copy it now, it is shown only this once, and send it to them. It works once: whoever saves a password with it gets the login.", f, p.muted, false),
                ];
                widgets::text(ui, theme::rich(ui, &parts, ui.available_width(), 1.6));
                ui.add_space(8.0);
                widgets::link_field(ui, p, sz, "", &st.dash.link);
                ui.add_space(-4.0);
                if widgets::small_ctl(ui, p, sz, "Copy link", false).clicked() {
                    ui.ctx().copy_text(st.dash.link.clone());
                }
                ui.add_space(16.0);
            }
            for person in list(&d, "people") {
                let clicked = row_frame(ui, p, |ui| row_head(ui, p, sz, s(person, "name"), s(person, "small"), false, &[("New link", false), ("Revoke", true)], None));
                if let Some(i) = clicked {
                    post = Some(form(if i == 0 { "relink" } else { "revoke" }, &[("id", s(person, "id"))]));
                }
                ui.add_space(8.0);
            }
            ui.add_space(8.0 + 4.0);
            let a = widgets::field_with(ui, p, sz, "New personal link for", &mut self.dash.np_name, false, 32, "Name, e.g. simon", 17.6);
            if (widgets::primary(ui, p, None, "Create link", !st.dash.busy).clicked() || enter(&a, ui)) && !self.dash.np_name.trim().is_empty() {
                post = Some(form("addperson", &[("name", self.dash.np_name.trim())]));
                self.dash.np_name.clear();
            }
            if at_form("addperson") {
                msg(ui, p, sz, &st.dash.msg, true);
            }
            h3(ui, p, "General login (room password), last 30 days");
            let guests = list(&d, "guests");
            if guests.is_empty() {
                occ(ui, p, sz, "Nobody.");
            } else {
                for (i, g) in guests.iter().enumerate() {
                    if i > 0 {
                        ui.add_space(8.0);
                    }
                    row_frame(ui, p, |ui| row_head(ui, p, sz, s(g, "name"), s(g, "small"), false, &[], Some((s(g, "spent"), b(g, "measured")))));
                }
                unote(ui, p, sz, &format!("{} To shut out everyone on the general login: change the room password (voice-room passwd).", s(&d, "guests_note")));
            }
        });

        // ---- your owner account
        ui.add_space(16.0);
        let mut out = false;
        widgets::card(ui, p, sz, |ui| {
            h2(ui, p, "Your owner account");
            let account = d.get("account").cloned().unwrap_or(Value::Null);
            occ(ui, p, sz, &format!("Signing in with the password: {}", s(&account, "state")));
            if b(&account, "locked") {
                ui.add_space(-8.0);
                if widgets::small_ctl(ui, p, sz, "Reopen password sign-in", false).clicked() {
                    post = Some(form("pwreopen", &[]));
                }
                ui.add_space(16.0);
            }
            let user = self.dash.oa_user.get_or_insert_with(String::new);
            let a = widgets::field_with(ui, p, sz, "Username", user, false, 32, "None yet", 17.6);
            let c = widgets::field(ui, p, sz, "Current password", &mut self.dash.oa_cur, true, 4096);
            let e = widgets::field(ui, p, sz, "New password (leave empty to keep it; any length)", &mut self.dash.oa_new, true, 4096);
            let f = widgets::field(ui, p, sz, "The same new password again", &mut self.dash.oa_new2, true, 4096);
            occ(ui, p, sz, ACCOUNT_ABOUT);
            let go = widgets::primary(ui, p, None, "Save", !st.dash.busy).clicked() || [&a, &c, &e, &f].iter().any(|r| enter(r, ui));
            if go && !self.dash.oa_cur.is_empty() {
                let user = self.dash.oa_user.clone().unwrap_or_default();
                post = Some(form("account", &[("username", user.trim()), ("current", &self.dash.oa_cur), ("newpw", &self.dash.oa_new), ("newpw2", &self.dash.oa_new2)]));
                for pw in [&mut self.dash.oa_cur, &mut self.dash.oa_new, &mut self.dash.oa_new2] {
                    pw.clear();
                }
                self.dash.oa_user = None; // filled again with what the site then says
            }
            if at_form("account") {
                msg(ui, p, sz, &st.dash.msg, true);
            }
        });

        // ---- signing out
        ui.add_space(14.0);
        if widgets::ctl(ui, p, None, "Sign out", Ctl::Plain, ui.available_width()).clicked() {
            out = true;
        }
        if widgets::link_block(ui, p, sz, "Sign out on all devices", false).clicked() {
            post = Some(form("logoutall", &[]));
        }

        if out {
            self.card = Card::Join;
            self.send(Cmd::Logout);
        } else if let Some(post) = post.filter(|_| !st.dash.busy) {
            self.dash.loaded_at = now;
            self.send(Cmd::DashPost { fields: post.fields, secret: post.secret });
        }
    }
}
