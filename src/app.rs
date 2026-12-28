//! The window, laid out like Thunar's Bulk Rename.
use crate::look::{self, BACK, DIM, EDGE, Icon, LIST, RED, SELECTED, TEXT, bold, cell, font, grey, tool};
use chrono::{DateTime, Local};
use eframe::egui::{self, Align, Button, Color32, Frame, Id, Key, Layout, Modifiers, Panel, Rect, RichText, ScrollArea, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use rd_bulk_renamer::files::{self, Answer, Folders, Item, Steps};
use rd_bulk_renamer::rules::{Case, Digits, Mode, Order, Part, Put, Rules, Side, When};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};

const ROW: f32 = 25.0;

enum Event {
    /// Files chosen in the file window.
    Add(Vec<PathBuf>),
    /// The date a picture was taken.
    Taken(PathBuf, Option<DateTime<Local>>),
    /// A file could not be renamed: old name, new name, reason.
    Ask(String, String, String),
    /// The steps that can be undone, how files moved just now, an error, and
    /// whether this was an undo.
    Done(Steps, Steps, Option<String>, bool),
}

enum Dialog {
    Message(String, String),
    Ask(String, String, String),
    About,
}

pub struct App {
    ctx: egui::Context,
    items: Vec<Item>,
    chosen: BTreeSet<usize>,
    anchor: usize,
    /// Ascending or not, until the order is changed by hand.
    sort: Option<bool>,
    rules: Rules,
    saved: Rules,
    /// What is wrong with the rules.
    error: Option<String>,
    stale: bool,
    folders: Folders,
    split: f32,
    /// Where dragged rows would go.
    drop: Option<usize>,
    /// Every rename that can be undone.
    done: Vec<Steps>,
    busy: bool,
    note: String,
    dialog: Option<Dialog>,
    tx: Sender<Event>,
    rx: Receiver<Event>,
    answer: Option<Sender<Answer>>,
}

fn settings() -> PathBuf {
    match std::env::var_os("RD_BULK_RENAMER_DIR") {
        Some(d) => PathBuf::from(d),
        None => dirs::config_dir().unwrap_or_else(|| ".".into()).join("rd_bulk_renamer"),
    }
    .join("settings.json")
}

impl App {
    pub fn new(cc: &eframe::CreationContext, start: Vec<PathBuf>) -> App {
        look::setup(&cc.egui_ctx);
        let (tx, rx) = channel();
        let rules: Rules = std::fs::read(settings()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        let mut app = App {
            ctx: cc.egui_ctx.clone(),
            items: Vec::new(),
            chosen: BTreeSet::new(),
            anchor: 0,
            sort: Some(true),
            saved: rules.clone(),
            rules,
            error: None,
            stale: true,
            folders: Folders::default(),
            split: 0.45,
            drop: None,
            done: Vec::new(),
            busy: false,
            note: String::new(),
            dialog: None,
            tx,
            rx,
            answer: None,
        };
        app.add(start);
        app
    }

    fn add(&mut self, paths: Vec<PathBuf>) {
        if self.busy {
            return;
        }
        let mut known: std::collections::HashSet<PathBuf> = self.items.iter().map(|i| i.path.clone()).collect();
        let mut failed = Vec::new();
        for p in paths {
            match Item::new(&p) {
                Ok(i) => {
                    if known.insert(i.path.clone()) {
                        self.items.push(i);
                    }
                }
                Err(e) => failed.push(format!("{}: {e}", p.display())),
            }
        }
        if !failed.is_empty() {
            let more = failed.len().saturating_sub(8);
            failed.truncate(8);
            if more > 0 {
                failed.push(format!("and {more} more"));
            }
            self.dialog = Some(Dialog::Message("Some files could not be added".into(), failed.join("\n")));
        }
        self.arrange();
        self.changed();
    }

    fn arrange(&mut self) {
        if let Some(up) = self.sort {
            // Folders first, as in a file manager.
            self.items.sort_by(|a, b| {
                let o = files::natural(&a.name, &b.name).then_with(|| a.path.cmp(&b.path));
                b.folder.cmp(&a.folder).then(if up { o } else { o.reverse() })
            });
            self.chosen.clear();
        }
    }

    /// The list is not what it was.
    fn changed(&mut self) {
        self.folders.forget();
        self.stale = true;
        self.note.clear();
    }

    fn remove(&mut self) {
        let mut i = 0;
        self.items.retain(|_| {
            i += 1;
            !self.chosen.contains(&(i - 1))
        });
        self.chosen.clear();
        self.changed();
    }

    fn clear(&mut self) {
        self.items.clear();
        self.chosen.clear();
        self.sort = Some(true);
        self.changed();
    }

    fn pick(&self, folders: bool) {
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let d = rfd::FileDialog::new();
            let found = if folders { d.set_title("Select folders to rename").pick_folders() } else { d.set_title("Select files to rename").pick_files() };
            if let Some(f) = found {
                let _ = tx.send(Event::Add(f));
                ctx.request_repaint();
            }
        });
    }

    fn can_rename(&self) -> bool {
        !self.busy && !self.stale && self.error.is_none() && self.items.iter().any(|i| !i.new.is_empty()) && self.items.iter().all(|i| i.problem.is_none())
    }

    fn rename(&mut self) {
        let moves: Vec<(PathBuf, String)> = self.items.iter().filter(|i| !i.new.is_empty()).map(|i| (i.path.clone(), i.new.clone())).collect();
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        let (answer, answers) = channel();
        self.answer = Some(answer);
        self.busy = true;
        self.save();
        std::thread::spawn(move || {
            let (steps, error) = files::run(&moves, |old, new, why| {
                let old = old.file_name().unwrap_or_default().to_string_lossy().into_owned();
                let _ = tx.send(Event::Ask(old, new.into(), why.into()));
                ctx.request_repaint();
                answers.recv().unwrap_or(Answer::Cancel)
            });
            let _ = tx.send(Event::Done(steps.clone(), steps, error, false));
            ctx.request_repaint();
        });
    }

    fn undo(&mut self) {
        let Some(mut steps) = self.done.pop() else { return };
        self.busy = true;
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let all = steps.clone();
            let error = files::undo(&mut steps).err();
            let moved = all[steps.len()..].iter().rev().map(|(from, to)| (to.clone(), from.clone())).collect();
            let _ = tx.send(Event::Done(steps, moved, error, true));
            ctx.request_repaint();
        });
    }

    fn poll(&mut self) {
        while let Ok(e) = self.rx.try_recv() {
            match e {
                Event::Add(paths) => self.add(paths),
                Event::Taken(path, date) => {
                    if let Some(i) = self.items.iter_mut().find(|i| i.path == path) {
                        i.dates.taken = date;
                        self.stale = true;
                    }
                }
                Event::Ask(old, new, why) => self.dialog = Some(Dialog::Ask(old, new, why)),
                Event::Done(steps, moved, error, undone) => self.finished(steps, &moved, error, undone),
            }
        }
    }

    /// The list shows the files under their names of now.
    fn finished(&mut self, steps: Steps, moved: &Steps, error: Option<String>, undone: bool) {
        self.busy = false;
        self.answer = None;
        let mut count = 0;
        for i in &mut self.items {
            let old = i.name.clone();
            i.go(files::follow(&i.path, moved));
            count += usize::from(i.name != old);
        }
        self.changed();
        let files = if count == 1 { "1 file".to_string() } else { format!("{count} files") };
        self.note = format!("{files} {}", if undone { "got the old name back" } else { "renamed" });
        if !steps.is_empty() {
            self.done.push(steps);
        }
        if let Some(e) = error {
            self.dialog = Some(Dialog::Message("Some files kept their new names".into(), e));
        }
    }

    /// The dates in pictures are read in the background, when they are wanted.
    fn read_dates(&mut self) {
        if self.rules.mode != Mode::Date || self.rules.when != When::Taken {
            return;
        }
        let paths: Vec<PathBuf> = self.items.iter_mut().filter(|i| !i.looked && !i.folder).map(|i| {
            i.looked = true;
            i.path.clone()
        }).collect();
        if paths.is_empty() {
            return;
        }
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            for p in paths {
                let date = files::taken(&p);
                if date.is_some() && tx.send(Event::Taken(p, date)).is_err() {
                    return;
                }
                ctx.request_repaint();
            }
        });
    }

    fn save(&mut self) {
        if self.rules == self.saved {
            return;
        }
        let file = settings();
        let text = serde_json::to_vec_pretty(&self.rules).unwrap();
        // Losing the settings is no reason to disturb.
        if let Some(d) = file.parent() {
            let _ = std::fs::create_dir_all(d).and_then(|()| std::fs::write(&file, text));
        }
        self.saved = self.rules.clone();
    }

    // ---- Drawing

    fn toolbar(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            let free = !self.busy;
            if tool(ui, Icon::Add, free, false, "Include additional files in the list of files to be renamed").clicked() {
                self.pick(false);
            }
            if tool(ui, Icon::Remove, free && !self.chosen.is_empty(), false, "Remove the selected files from the list. The files themselves are kept.").clicked() {
                self.remove();
            }
            ui.add_space(8.0);
            if tool(ui, Icon::Clear, free && !self.items.is_empty(), false, "Clear the list. The files themselves are kept.").clicked() {
                self.clear();
            }
            ui.add_space(8.0);
            if tool(ui, Icon::Undo, free && !self.done.is_empty(), false, "Undo the last rename (Ctrl+Z)").clicked() {
                self.undo();
            }
            ui.add_space(8.0);
            if tool(ui, Icon::About, true, false, "About rd_bulk_renamer").clicked() {
                self.dialog = Some(Dialog::About);
            }
        });
    }

    fn list(&mut self, ui: &mut Ui) {
        let all = ui.available_rect_before_wrap();
        ui.painter().rect(all, 0.0, LIST, Stroke::new(1.0, EDGE), StrokeKind::Inside);
        let r = all.shrink(1.0);
        let head = Rect::from_min_size(r.min, vec2(r.width(), ROW));
        let middle = r.left() + (r.width() * self.split).round();
        let sort = ui.interact(head.with_max_x(middle - 4.0), Id::unique("head"), Sense::click());
        if sort.on_hover_text("Click to sort by name. Drag files in the list to put them in another order.").clicked() && !self.busy {
            self.sort = Some(self.sort != Some(true));
            self.arrange();
            self.stale = true;
        }
        let p = ui.painter();
        cell(p, head.with_max_x(middle).shrink2(vec2(6.0, 0.0)), "Name", bold(12.5), grey(190));
        cell(p, head.with_min_x(middle).shrink2(vec2(6.0, 0.0)), "New Name", bold(12.5), grey(190));
        if let Some(up) = self.sort {
            let (c, s) = (pos2(middle - 14.0, head.center().y), if up { -2.5 } else { 2.5 });
            p.add(egui::Shape::convex_polygon(vec![c + vec2(-4.0, -s), c + vec2(4.0, -s), c + vec2(0.0, s)], grey(160), Stroke::NONE));
        }
        p.vline(middle, head.y_range(), Stroke::new(1.0, EDGE));
        p.hline(r.x_range(), head.bottom(), Stroke::new(1.0, EDGE));
        let grip = ui.interact(Rect::from_center_size(pos2(middle, head.center().y), vec2(8.0, ROW)), Id::unique("grip"), Sense::drag()).on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
        if let Some(at) = grip.interact_pointer_pos() {
            self.split = ((at.x - r.left()) / r.width()).clamp(0.2, 0.8);
        }

        let body = r.with_min_y(head.bottom() + 1.0);
        // The space around the files takes the menu and clicks too.
        let space = ui.interact(body, Id::unique("space"), Sense::click());
        if space.clicked() {
            self.chosen.clear();
        }
        space.context_menu(|ui| self.menu(ui, None));
        if self.items.is_empty() {
            ui.painter().text(body.center(), egui::Align2::CENTER_CENTER, "Add files with + or drop them here", font(13.0), DIM);
            ui.allocate_rect(all, Sense::hover());
            return;
        }
        ui.scope_builder(egui::UiBuilder::new().max_rect(body), |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ScrollArea::vertical().auto_shrink(false).show_rows(ui, ROW, self.items.len(), |ui, range| {
                for i in range {
                    self.row(ui, i, middle);
                }
            });
        });
    }

    fn row(&mut self, ui: &mut Ui, i: usize, middle: f32) {
        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::click_and_drag());
        let item = &self.items[i];
        let p = ui.painter();
        if self.chosen.contains(&i) {
            p.rect_filled(r, 0.0, SELECTED);
        }
        look::kind(p, pos2(r.left() + 14.0, r.center().y), &item.name, item.folder);
        cell(p, r.with_min_x(r.left() + 27.0).with_max_x(middle - 6.0), &item.name, font(13.0), TEXT);
        let new = r.with_min_x(middle + 5.0).with_max_x(r.right() - 4.0);
        match item.problem {
            // In red, like the original, but it also says why.
            Some(why) if item.new.is_empty() => cell(p, new, why, bold(13.0), RED),
            Some(_) => cell(p, new, &item.new, bold(13.0), RED),
            None => cell(p, new, &item.new, font(13.0), TEXT),
        }
        let tip = format!("{}{}", item.path.display(), item.problem.map_or(String::new(), |w| format!("\n\n{}: {w}", item.new)));

        if resp.clicked() || resp.drag_started() || resp.secondary_clicked() {
            let m = ui.input(|i| i.modifiers);
            let keep = !resp.clicked() && self.chosen.contains(&i);
            if m.shift && resp.clicked() {
                self.chosen = (self.anchor.min(i)..=self.anchor.max(i)).collect();
            } else if !keep {
                if !m.command {
                    self.chosen.clear();
                }
                if !self.chosen.remove(&i) {
                    self.chosen.insert(i);
                }
                self.anchor = i;
            }
            ui.memory_mut(|m| m.focused().into_iter().for_each(|f| m.surrender_focus(f)));
        }
        if resp.double_clicked() {
            open(&self.items[i].path);
        }
        // Drag to another place in the order, which decides the numbers.
        if resp.dragged() && let Some(at) = ui.input(|i| i.pointer.hover_pos()) {
            let row = i as f32 + ((at.y - r.top()) / ROW).round();
            self.drop = Some(row.clamp(0.0, self.items.len() as f32) as usize);
        }
        if self.drop == Some(i) || (self.drop == Some(i + 1) && i + 1 == self.items.len()) {
            let y = if self.drop == Some(i) { r.top() + 1.0 } else { r.bottom() - 1.0 };
            ui.painter().hline(r.x_range(), y, Stroke::new(2.0, Color32::from_rgb(110, 170, 240)));
        }
        if resp.drag_stopped() && let Some(to) = self.drop.take() && !self.busy {
            self.reorder(to);
            return;
        }
        resp.context_menu(|ui| self.menu(ui, Some(i)));
        if !egui::Popup::is_any_open(ui.ctx()) {
            resp.on_hover_text(tip);
        }
    }

    /// Moves the selected files to before row `to`.
    fn reorder(&mut self, to: usize) {
        let place = to - self.chosen.range(..to).count();
        let (mut moved, mut rest) = (Vec::new(), Vec::new());
        for (i, item) in std::mem::take(&mut self.items).into_iter().enumerate() {
            if self.chosen.contains(&i) { moved.push(item) } else { rest.push(item) }
        }
        let n = moved.len();
        rest.splice(place..place, moved);
        self.items = rest;
        self.chosen = (place..place + n).collect();
        self.anchor = place;
        self.sort = None;
        self.stale = true;
    }

    fn menu(&mut self, ui: &mut Ui, row: Option<usize>) {
        let free = !self.busy;
        let mut item = |label: &str, on: bool| {
            let hit = ui.add_enabled(on, Button::new(label).frame_when_inactive(false)).clicked();
            if hit {
                ui.close();
            }
            hit
        };
        if item("Add Files…", free) {
            self.pick(false);
        }
        if item("Add Folders…", free) {
            self.pick(true);
        }
        if item("Remove Files", free && !self.chosen.is_empty()) {
            self.remove();
            return;
        }
        if item("Clear", free && !self.items.is_empty()) {
            self.clear();
            return;
        }
        let Some(i) = row.and_then(|i| self.items.get(i)) else { return };
        ui.separator();
        let mut item = |label: &str| {
            let hit = ui.add(Button::new(label).frame_when_inactive(false)).clicked();
            if hit {
                ui.close();
            }
            hit
        };
        if item("Open") {
            open(&i.path);
        }
        if item("Open the Folder It Is In") {
            open(i.path.parent().unwrap_or(&i.path));
        }
        if item("Properties…") {
            let when = |d: Option<DateTime<Local>>| d.map_or("unknown".into(), |d| d.format("%Y-%m-%d %H:%M:%S").to_string());
            let folder = i.path.parent().unwrap_or(Path::new("/")).display();
            let size = if i.folder { "Folder".into() } else { format!("Size: {}", size(i.size)) };
            let text = format!("In: {folder}\n{size}\nModified: {}\nAccessed: {}", when(i.dates.modified), when(i.dates.accessed));
            self.dialog = Some(Dialog::Message(i.name.clone(), text));
        }
    }

    fn settings(&mut self, ui: &mut Ui) {
        let r = &mut self.rules;
        let label = |ui: &mut Ui, w: f32, text: &str| {
            ui.allocate_ui_with_layout(vec2(w, 30.0), Layout::right_to_left(Align::Center), |ui| {
                ui.set_width(w);
                ui.label(text);
            });
        };
        let field = |ui: &mut Ui, s: &mut String, w: f32| ui.add_sized(vec2(w, 30.0), egui::TextEdit::singleline(s).align(egui::Align2::LEFT_CENTER).margin(vec2(8.0, 4.0)));
        match r.mode {
            Mode::Insert => {
                ui.horizontal(|ui| {
                    choose(ui, "put", &mut r.put, Put::ALL, Put::label, 96.0);
                    ui.label("Text:");
                    field(ui, &mut r.put_text, ui.available_width());
                });
                ui.horizontal(|ui| {
                    label(ui, 96.0, "At position:");
                    spin(ui, &mut r.put_at);
                    choose(ui, "put side", &mut r.put_side, Side::ALL, Side::label, 175.0);
                });
            }
            Mode::Date => {
                ui.horizontal(|ui| {
                    label(ui, 80.0, "Insert time:");
                    choose(ui, "when", &mut r.when, When::ALL, When::label, 165.0);
                    ui.label("Format:");
                    field(ui, &mut r.format, ui.available_width()).on_hover_text("%Y is the year, %m the month and %d the day.\n%H is the hour, %M the minute and %S the second.");
                });
                ui.horizontal(|ui| {
                    label(ui, 80.0, "At position:");
                    spin(ui, &mut r.date_at);
                    choose(ui, "date side", &mut r.date_side, Side::ALL, Side::label, 175.0);
                });
            }
            Mode::Number => {
                ui.horizontal(|ui| {
                    label(ui, 104.0, "Number Format:");
                    choose(ui, "digits", &mut r.digits, Digits::ALL, Digits::label, 195.0);
                    label(ui, 72.0, "Start With:");
                    field(ui, &mut r.start, ui.available_width());
                });
                ui.horizontal(|ui| {
                    label(ui, 104.0, "Text Format:");
                    choose(ui, "order", &mut r.order, Order::ALL, Order::label, 195.0);
                    label(ui, 72.0, "Text:");
                    field(ui, &mut r.number_text, ui.available_width());
                });
            }
            Mode::Remove => {
                for (text, id, at, side) in [("Remove From Position:", "from side", &mut r.from, &mut r.from_side), ("To Position:", "to side", &mut r.to, &mut r.to_side)] {
                    ui.horizontal(|ui| {
                        label(ui, 146.0, text);
                        spin(ui, at);
                        choose(ui, id, side, Side::ALL, Side::label, 175.0);
                    });
                }
            }
            Mode::Replace => {
                let w = (ui.available_width() - 98.0 - 180.0).max(80.0);
                ui.horizontal(|ui| {
                    label(ui, 90.0, "Search For:");
                    field(ui, &mut r.find, w);
                    ui.checkbox(&mut r.regex, "Regular Expression").on_hover_text("The text is a pattern: \\d is any digit, .* anything.\n\\1 in the new text is what the first ( ) found.");
                });
                ui.horizontal(|ui| {
                    label(ui, 90.0, "Replace With:");
                    field(ui, &mut r.with, w);
                    ui.checkbox(&mut r.same_case, "Case Sensitive Search");
                });
            }
            Mode::Case => {
                ui.horizontal(|ui| {
                    ui.label("Convert to:");
                    choose(ui, "case", &mut r.case, Case::ALL, Case::label, 195.0);
                });
            }
        }
    }

    fn bottom(&mut self, ui: &mut Ui) {
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            choose(ui, "mode", &mut self.rules.mode, Mode::ALL, Mode::label, 185.0);
            if tool(ui, Icon::Help, true, true, "How this works").clicked() {
                self.dialog = Some(Dialog::Message(self.rules.mode.label().into(), help(self.rules.mode).into()));
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| choose(ui, "part", &mut self.rules.part, Part::ALL, Part::label, 145.0));
        });
        Frame::NONE.stroke(Stroke::new(1.0, EDGE)).inner_margin(10.0).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.set_height(67.0);
            self.settings(ui);
        });
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let go = Button::new("Rename Files").min_size(vec2(110.0, 34.0));
                if ui.add_enabled(self.can_rename(), go).on_hover_text("Click here to actually rename the files listed above to their new names.").clicked() {
                    self.rename();
                }
                if ui.add_enabled(!self.busy, Button::new("Close").min_size(vec2(92.0, 34.0))).clicked() {
                    self.ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                let bad = self.items.iter().filter(|i| i.problem.is_some()).count();
                let (text, ink) = match &self.error {
                    _ if self.busy => ("Renaming…".into(), DIM),
                    Some(e) => (e.clone(), RED),
                    None if bad > 0 => (format!("{bad} {} not possible. Point at the red ones to see why.", if bad == 1 { "name is" } else { "names are" }), RED),
                    None if !self.note.is_empty() => (self.note.clone(), Color32::from_rgb(140, 200, 140)),
                    None => {
                        let n = self.items.iter().filter(|i| !i.new.is_empty()).count();
                        (if self.items.is_empty() { String::new() } else { format!("{n} of {} will be renamed", self.items.len()) }, DIM)
                    }
                };
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| ui.add(egui::Label::new(RichText::new(&text).size(12.0).color(ink)).truncate()).on_hover_text(&text));
            });
        });
    }

    fn dialogs(&mut self) {
        let Some(d) = self.dialog.take() else { return };
        let mut keep = true;
        let mut answer = None;
        let modal = egui::Modal::new(Id::unique("dialog")).show(&self.ctx.clone(), |ui| {
            ui.set_width(380.0);
            let (title, text) = match &d {
                Dialog::Message(title, text) => (title.clone(), text.clone()),
                Dialog::Ask(old, new, why) => (
                    format!("Failed to rename “{old}” to “{new}”"),
                    format!("The reason: {why}.\n\nYou can skip this file and go on with the others, give the files renamed so far their old names back, or stop here and leave them as they are."),
                ),
                Dialog::About => (
                    format!("rd_bulk_renamer {}", env!("CARGO_PKG_VERSION")),
                    "A tool to rename many files at once, with the window and features of Thunar's Bulk Rename.\n\nCopyright (C) 2026 Rod (royrabbid). Free software under the GNU General Public License, version 3 or later.".into(),
                ),
            };
            ui.add(egui::Label::new(RichText::new(title).font(bold(14.0))).wrap());
            ui.add_space(4.0);
            ScrollArea::vertical().max_height(260.0).show(ui, |ui| ui.add(egui::Label::new(text).wrap()));
            ui.add_space(8.0);
            ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                if let Dialog::Ask(..) = d {
                    for (label, a) in [("Skip This File", Answer::Skip), ("Revert", Answer::Revert), ("Cancel", Answer::Cancel)] {
                        if ui.button(label).clicked() {
                            answer = Some(a);
                        }
                    }
                } else if ui.button("Close").clicked() {
                    keep = false;
                }
            });
        });
        let asking = matches!(d, Dialog::Ask(..));
        if let Some(a) = answer {
            keep = false;
            if let Some(tx) = &self.answer {
                let _ = tx.send(a);
            }
        } else if !asking && modal.should_close() {
            keep = false;
        }
        if keep {
            self.dialog = Some(d);
        }
    }

    fn keys(&mut self) {
        let ctx = self.ctx.clone();
        if self.dialog.is_some() || self.busy || ctx.text_edit_focused() || egui::Popup::is_any_open(&ctx) {
            return;
        }
        let hit = |m, k| ctx.input_mut(|i| i.consume_key(m, k));
        if hit(Modifiers::COMMAND, Key::A) {
            self.chosen = (0..self.items.len()).collect();
        } else if hit(Modifiers::COMMAND, Key::Z) {
            self.undo();
        } else if hit(Modifiers::COMMAND, Key::O) {
            self.pick(false);
        } else if hit(Modifiers::NONE, Key::Delete) && !self.chosen.is_empty() {
            self.remove();
        } else if hit(Modifiers::NONE, Key::Escape) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.poll();
        let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect());
        if !dropped.is_empty() {
            self.add(dropped);
        }
        // Stopping halfway would leave files with passing names.
        if self.busy && ctx.input(|i| i.viewport().close_requested()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }
        self.keys();
    }

    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        let before = self.rules.clone();
        let frame = Frame::NONE.fill(BACK).inner_margin(vec2(8.0, 5.0));
        Panel::top("tools").frame(frame).show_separator_line(false).show(ui, |ui| self.toolbar(ui));
        Panel::bottom("rules").frame(frame).show_separator_line(false).show(ui, |ui| ui.add_enabled_ui(!self.busy, |ui| self.bottom(ui)));
        egui::CentralPanel::default().frame(Frame::NONE.fill(BACK).inner_margin(vec2(8.0, 0.0))).show(ui, |ui| self.list(ui));
        if self.rules != before {
            self.stale = true;
            self.note.clear();
        }
        if self.stale && !self.busy {
            self.read_dates();
            self.error = files::preview(&mut self.items, &self.rules, &mut self.folders).err();
            self.stale = false;
            self.ctx.request_repaint();
        }
        if !egui::Popup::is_any_open(&self.ctx) && !ui.input(|i| i.pointer.any_down()) {
            self.drop = None;
        }
        self.dialogs();
    }

    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        self.save();
    }
}

fn choose<T: Copy + PartialEq>(ui: &mut Ui, id: &str, value: &mut T, all: &[T], label: fn(T) -> &'static str, width: f32) {
    egui::ComboBox::from_id_salt(id).width(width - 20.0).selected_text(label(*value)).show_ui(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 1.0;
        for v in all {
            ui.selectable_value(value, *v, label(*v));
        }
    });
}

/// A number with − and + beside it.
fn spin(ui: &mut Ui, n: &mut u32) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let id = ui.next_auto_id();
        let typed: Option<String> = ui.data(|d| d.get_temp(id));
        let mut text = typed.unwrap_or_else(|| n.to_string());
        let resp = ui.add_sized(vec2(48.0, 30.0), egui::TextEdit::singleline(&mut text).align(egui::Align2::RIGHT_CENTER).margin(vec2(8.0, 4.0)));
        if resp.has_focus() {
            // Can be empty for a moment while typing.
            text.retain(|c| c.is_ascii_digit());
            text.truncate(3);
            *n = text.parse().unwrap_or(0);
            ui.data_mut(|d| d.insert_temp(id, text));
        } else {
            ui.data_mut(|d| d.remove::<String>(id));
        }
        if ui.add_enabled(*n > 0, Button::new("−").min_size(vec2(28.0, 30.0))).clicked() {
            *n -= 1;
        }
        if ui.add_enabled(*n < 255, Button::new("+").min_size(vec2(28.0, 30.0))).clicked() {
            *n += 1;
        }
    });
}

fn open(path: &Path) {
    if let Ok(mut child) = std::process::Command::new("xdg-open").arg(path).spawn() {
        std::thread::spawn(move || child.wait());
    }
}

fn size(bytes: u64) -> String {
    let units = ["bytes", "kB", "MB", "GB", "TB"];
    let (mut n, mut u) = (bytes as f64, 0);
    while n >= 1000.0 && u + 1 < units.len() {
        n /= 1000.0;
        u += 1;
    }
    if u == 0 { format!("{bytes} bytes") } else { format!("{n:.1} {}", units[u]) }
}

fn help(mode: Mode) -> &'static str {
    match mode {
        Mode::Insert => "Puts a text into the names.\n\nInsert pushes the letters after it to the right. Overwrite writes over them.\n\nPosition 0 is before the first letter, counted from the front, or after the last one, counted from the back. Names shorter than the position stay the same.",
        Mode::Date => "Puts a date or time into the names: the current one, or when the file was last opened, last changed, or taken with a camera. Pictures without that date stay the same.\n\nIn the format, %Y is the year, %m the month, %d the day, %H the hour, %M the minute and %S the second. For example, %Y-%m-%d gives 2026-12-28.",
        Mode::Number => "Numbers the files in the order of the list. Click “Name” above the list to sort it, or drag files to another place.\n\n“Text - Number” and “Number - Text” replace the old name completely.\n\nWith a, b, c the start can be a letter too.",
        Mode::Remove => "Removes the letters between two positions.\n\nFrom 0 to 3, both from the front, removes the first three letters. From 3 to 0, both from the back, removes the last three.",
        Mode::Replace => "Looks for a text in the names and puts another one in its place. Leave “Replace With” empty to remove it.\n\nWith Regular Expression, the text is a pattern: \\d is a digit, \\s a space, .* anything, and ^ and $ the start and end. \\1 in the new text is what the first ( ) found.",
        Mode::Case => "Changes the names to small letters, capitals, a capital for each word, or a capital for the first letter only.",
    }
}
