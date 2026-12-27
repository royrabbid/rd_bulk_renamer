//! Dark colours, fonts and small hand-drawn icons.
use eframe::egui::{self, Align2, Color32, FontFamily, FontId, Painter, Pos2, Rect, Response, Sense, Shape, Stroke, StrokeKind, Ui, pos2, vec2};
use std::sync::Arc;

pub const fn grey(v: u8) -> Color32 {
    Color32::from_gray(v)
}
pub const BACK: Color32 = grey(53);
pub const LIST: Color32 = grey(45);
pub const EDGE: Color32 = grey(27);
pub const TEXT: Color32 = grey(238);
pub const DIM: Color32 = grey(145);
pub const RED: Color32 = Color32::from_rgb(255, 112, 100);
pub const SELECTED: Color32 = Color32::from_rgb(33, 93, 156);

pub fn font(size: f32) -> FontId {
    FontId::proportional(size)
}
pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}

pub fn setup(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let mut names = fonts.families[&FontFamily::Proportional].clone();
    let mut strong = names.clone();
    let common = [
        ("/usr/share/fonts/truetype/noto", "NotoSans-Regular.ttf", "NotoSans-Bold.ttf"),
        ("/usr/share/fonts/noto", "NotoSans-Regular.ttf", "NotoSans-Bold.ttf"),
        ("/usr/share/fonts/truetype/dejavu", "DejaVuSans.ttf", "DejaVuSans-Bold.ttf"),
        ("/usr/share/fonts/truetype/liberation", "LiberationSans-Regular.ttf", "LiberationSans-Bold.ttf"),
        ("/usr/share/fonts/TTF", "DejaVuSans.ttf", "DejaVuSans-Bold.ttf"),
    ];
    let found = common.iter().find_map(|(d, r, b)| Some((std::fs::read(format!("{d}/{r}")).ok()?, std::fs::read(format!("{d}/{b}")).ok()?)));
    if let Some((r, b)) = found {
        for (name, data, list) in [("regular", r, &mut names), ("strong", b, &mut strong)] {
            fonts.font_data.insert(name.into(), Arc::new(egui::FontData::from_owned(data)));
            list.insert(0, name.into());
        }
    }
    fonts.families.insert(FontFamily::Proportional, names);
    fonts.families.insert(FontFamily::Name("bold".into()), strong);
    ctx.set_fonts(fonts);
    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|s| {
        for id in s.text_styles.values_mut() {
            id.size = 13.0;
        }
        let v = &mut s.visuals;
        *v = egui::Visuals::dark();
        v.override_text_color = Some(TEXT);
        v.panel_fill = BACK;
        v.window_fill = grey(48);
        v.extreme_bg_color = LIST;
        v.selection.bg_fill = SELECTED;
        for (w, fill) in [(&mut v.widgets.inactive, 56), (&mut v.widgets.hovered, 66), (&mut v.widgets.active, 40), (&mut v.widgets.open, 44)] {
            w.weak_bg_fill = grey(fill);
            w.bg_fill = grey(fill);
            w.bg_stroke = Stroke::new(1.0, EDGE);
            w.corner_radius = 4.into();
            w.expansion = 0.0;
        }
        s.interaction.selectable_labels = false;
        s.spacing.interact_size.y = 30.0;
        s.spacing.button_padding = vec2(10.0, 6.0);
        s.spacing.item_spacing = vec2(8.0, 7.0);
        s.spacing.scroll = egui::style::ScrollStyle::solid();
        s.spacing.scroll.fade.strength = 0.0;
    });
}

/// One line of text that ends in "…" when it does not fit.
pub fn cell(p: &Painter, r: Rect, text: &str, font: FontId, color: Color32) {
    if text.is_empty() || r.width() < 4.0 {
        return;
    }
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(r.width());
    let g = p.layout_job(job);
    p.galley(pos2(r.left(), r.center().y - g.size().y / 2.0), g, color);
}

#[derive(Clone, Copy, PartialEq)]
pub enum Icon {
    Add,
    Remove,
    Clear,
    Undo,
    About,
    Help,
}

/// A flat button with only an icon, like those above the list.
pub fn tool(ui: &mut Ui, icon: Icon, on: bool, frame: bool, tip: &str) -> Response {
    let (r, resp) = ui.allocate_exact_size(vec2(32.0, 32.0), if on { Sense::click() } else { Sense::hover() });
    let p = ui.painter();
    if frame || (on && resp.hovered()) {
        p.rect(r, 4.0, if on && resp.hovered() { grey(66) } else { grey(56) }, Stroke::new(1.0, EDGE), StrokeKind::Inside);
    }
    let ink = if on { TEXT } else { grey(110) };
    let (c, w) = (r.center(), Stroke::new(2.2, ink));
    match icon {
        Icon::Add | Icon::Remove => {
            p.hline(c.x - 7.0..=c.x + 7.0, c.y, w);
            if icon == Icon::Add {
                p.vline(c.x, c.y - 7.0..=c.y + 7.0, w);
            }
        }
        Icon::Clear => {
            p.add(Shape::convex_polygon(vec![c + vec2(-9.0, 0.0), c + vec2(-4.0, -6.5), c + vec2(9.0, -6.5), c + vec2(9.0, 6.5), c + vec2(-4.0, 6.5)], ink, Stroke::NONE));
            let (k, x) = (c + vec2(2.0, 0.0), Stroke::new(2.0, BACK));
            p.line_segment([k - vec2(3.0, 3.0), k + vec2(3.0, 3.0)], x);
            p.line_segment([k - vec2(3.0, -3.0), k + vec2(3.0, -3.0)], x);
        }
        Icon::Undo => {
            let arc = (0..=12).map(|i| (-100.0 + 190.0 * i as f32 / 12.0f32).to_radians()).map(|a| c + vec2(1.0, 1.0) + vec2(a.cos(), a.sin()) * 5.5).collect();
            p.line(arc, w);
            p.add(Shape::convex_polygon(vec![c + vec2(-7.0, -4.5), c + vec2(0.0, -9.0), c + vec2(0.0, 0.0)], ink, Stroke::NONE));
        }
        Icon::About => {
            let mut m = egui::Mesh::default();
            m.colored_vertex(c, ink);
            for i in 0..8 {
                let (a, d) = ((i as f32 * 45.0f32).to_radians(), if i % 2 == 0 { 9.0 } else { 3.4 });
                m.colored_vertex(c + vec2(a.cos(), a.sin()) * d, ink);
            }
            (0..8).for_each(|i| m.add_triangle(0, 1 + i, 1 + (i + 1) % 8));
            p.add(m);
        }
        Icon::Help => {
            p.circle_stroke(c, 7.5, Stroke::new(1.6, ink));
            p.text(c + vec2(0.0, 0.5), Align2::CENTER_CENTER, "?", bold(11.5), ink);
        }
    }
    resp.on_hover_text(tip)
}

/// A small picture for the kind of file.
pub fn kind(p: &Painter, c: Pos2, name: &str, folder: bool) {
    let blue = Color32::from_rgb(110, 165, 225);
    if folder {
        p.rect_filled(Rect::from_min_size(c + vec2(-7.0, -6.0), vec2(6.0, 4.0)), 1.0, blue);
        p.rect_filled(Rect::from_center_size(c + vec2(0.0, 0.5), vec2(14.0, 10.0)), 1.5, blue);
        return;
    }
    let end = name.rsplit('.').next().unwrap_or("").to_lowercase();
    let page = Rect::from_center_size(c, vec2(11.0, 14.0));
    match end.as_str() {
        "jpg" | "jpeg" | "png" | "gif" | "webp" | "bmp" | "tif" | "tiff" | "heic" | "svg" | "raw" | "cr2" | "nef" | "arw" => {
            p.rect_filled(Rect::from_center_size(c, vec2(14.0, 11.0)), 1.5, grey(215));
            p.add(Shape::convex_polygon(vec![c + vec2(-5.0, 4.0), c + vec2(-1.0, -1.5), c + vec2(3.0, 4.0)], Color32::from_rgb(70, 140, 90), Stroke::NONE));
            p.circle_filled(c + vec2(3.0, -1.5), 1.6, Color32::from_rgb(230, 160, 40));
        }
        "mp3" | "flac" | "ogg" | "m4a" | "wav" | "aac" | "opus" | "wma" | "aiff" => {
            let (ink, w) = (Color32::from_rgb(205, 150, 235), Stroke::new(1.5, Color32::from_rgb(205, 150, 235)));
            p.circle_filled(c + vec2(-4.0, 4.5), 2.3, ink);
            p.circle_filled(c + vec2(3.5, 3.0), 2.3, ink);
            p.line(vec![c + vec2(-2.0, 4.5), c + vec2(-2.0, -5.0), c + vec2(5.5, -6.5), c + vec2(5.5, 3.0)], w);
        }
        "mp4" | "mkv" | "avi" | "mov" | "webm" | "m4v" | "mpg" | "mpeg" | "wmv" | "flv" | "ts" => {
            p.rect_filled(Rect::from_center_size(c, vec2(14.0, 11.0)), 1.5, Color32::from_rgb(215, 110, 90));
            p.add(Shape::convex_polygon(vec![c + vec2(-2.0, -3.0), c + vec2(3.0, 0.0), c + vec2(-2.0, 3.0)], Color32::WHITE, Stroke::NONE));
        }
        _ => {
            p.rect_filled(page, 1.0, grey(215));
            for y in [-3.5, -0.5, 2.5] {
                p.hline(c.x - 3.0..=c.x + 3.0, c.y + y, Stroke::new(1.0, grey(120)));
            }
        }
    }
}
