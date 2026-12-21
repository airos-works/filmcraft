//! FilmCraft's touch layout (air/OS Mobile), after iMovie for iPad: a project browser (the open
//! project, the recent ones, New and Open), and the editor with the program viewer on top, a
//! metal transport bar (previous and next edit, play/pause, the timecode, Split and the clip's
//! actions in a native action sheet) and the app's own Timeline below it, which a finger scrolls.
//! The Media pane (the project's bin, with Import) and the Inspector (Effect Controls) open as
//! sheets: from the bottom on a phone, as a column on the right of a tablet. ⋯ has the File
//! commands (New, Open, Export, Save…) in a native action sheet.
//!
//! The app draws it through `filmcraft_ui_egui::touch_api` in its own UI pass, so playback,
//! shortcuts, dialogs and the project are the same objects as on the desktop, whose layout is
//! untouched.

use egui::{Align2, Color32, CornerRadius, Rect, Sense, Ui, pos2, vec2};
use filmcraft_ui_egui::FilmcraftApp;
use filmcraft_ui_egui::panels;

use super::kit::{self, Face, Glyph, Metrics, Segment, Shape2, SheetPlace};
use super::{SheetItem, Touch, glyph};

/// The panes the layout opens as sheets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pane {
    Media,
    Inspector,
}

const PANES: [(Pane, &str); 2] = [(Pane::Media, "Media"), (Pane::Inspector, "Inspector")];

/// The ⋯ sheet: the File menu's commands for a touch screen (activities first, with glyphs).
const SHARE: &[(&str, i32)] = &[
    ("file.newProject", glyph::ADD),
    ("file.open", glyph::FOLDER),
    ("file.exportMedia", glyph::ACTION),
    ("file.save", 0),
    ("file.saveAs", 0),
    ("file.import", 0),
    ("file.exportFrame", 0),
    ("file.revert", 0),
    ("app.settings.general", 0),
    ("app.about", 0),
];

/// The clip actions sheet: Clip and Edit commands for the selected clips; red ones remove them.
const CLIP: &[(&str, bool)] = &[
    ("sequence.addEdit", false),
    ("edit.duplicate", false),
    ("edit.copy", false),
    ("edit.paste", false),
    ("clip.speedDuration", false),
    ("clip.audioGain", false),
    ("clip.frameHold", false),
    ("clip.enable", false),
    ("clip.link", false),
    ("clip.nest", false),
    ("edit.rippleDelete", true),
    ("edit.clear", true),
];

const SHEET_SHARE: u32 = 1;
const SHEET_CLIP: u32 = 2;

/// The layout's own state, kept across frames and presentations.
#[derive(Default)]
pub struct Layout {
    /// The project browser is on show instead of the editor.
    browser: bool,
    pane: Option<Pane>,
    /// The commands of the action sheet on show, by item index.
    sheet: Vec<String>,
    /// The status line last seen (`None` until the first frame): the touch layout has no status
    /// bar, so a new message comes up as a toast.
    status: Option<String>,
}

/// The touch layout's state: the shared touch parts and this layout's.
pub struct State {
    pub touch: Touch,
    pub layout: Layout,
}

impl State {
    /// The window came into the touch layout: what happened meanwhile is not news.
    pub fn entered(&mut self) {
        self.layout.status = None;
    }
}

fn run(app: &mut FilmcraftApp, ctx: &egui::Context, id: &str) {
    if let Err(e) = filmcraft_ui_egui::menus::invoke(app, ctx, id, serde_json::json!({})) {
        app.status(e);
    }
}

fn menu_enabled(items: &[filmcraft_ui_egui::menus::MenuItem], id: &str) -> Option<(String, bool)> {
    items.iter().find(|it| it.id == id).map(|it| (it.label.clone(), it.enabled))
}

/// The window's contents in the touch layout (the app's UI pass calls it).
pub fn frame(app: &mut FilmcraftApp, ui: &mut Ui, st: &mut State) {
    let ctx = ui.ctx().clone();
    let m = st.touch.m;
    answers(app, &ctx, st);
    status_toast(app, st);
    m.apply_spacing(ui.style_mut());
    let full = ui.max_rect();
    ui.painter().rect_filled(full, 0.0, ui.visuals().window_fill);
    let phone = m.is_phone(full.width());
    if st.layout.browser {
        browser(app, ui, st, &m);
    } else {
        editor(app, ui, st, &m, phone);
    }
    filmcraft_ui_egui::touch_api::overlays(app, ui);
}

/// A new status message (an edit that could not be made, a save…) as a toast.
fn status_toast(app: &FilmcraftApp, st: &mut State) {
    let now = &app.ui.status;
    match &st.layout.status {
        Some(seen) if seen == now => {}
        Some(_) => {
            st.layout.status = Some(now.clone());
            if !now.trim().is_empty() {
                let text: String = now.chars().take(120).collect();
                st.touch.toast(&text, glyph::NONE);
            }
        }
        None => st.layout.status = Some(now.clone()),
    }
}

fn answers(app: &mut FilmcraftApp, ctx: &egui::Context, st: &mut State) {
    for tag in [SHEET_SHARE, SHEET_CLIP] {
        if let Some(index) = st.touch.take(tag) {
            let chosen = usize::try_from(index).ok().and_then(|i| st.layout.sheet.get(i).cloned());
            st.layout.sheet.clear();
            if let Some(id) = chosen {
                run(app, ctx, &id);
                if matches!(id.as_str(), "file.newProject" | "file.open") {
                    st.layout.browser = false;
                }
            }
        }
    }
}

fn project_name(app: &FilmcraftApp) -> String {
    let name = &app.session.project.name;
    if name.trim().is_empty() { filmcraft_ui_egui::i18n::t("Untitled Project").to_owned() } else { name.clone() }
}

fn open_share(app: &FilmcraftApp, st: &mut State) {
    let items = filmcraft_ui_egui::menus::menu_items(app);
    let mut sheet = Vec::new();
    st.layout.sheet.clear();
    for (id, g) in SHARE {
        let Some((label, true)) = menu_enabled(&items, id) else { continue };
        let short = label.trim_end_matches('…').trim_end_matches("...").to_owned();
        sheet.push(if *g != 0 { SheetItem::activity(short, *g) } else { SheetItem::action(label) });
        st.layout.sheet.push((*id).to_owned());
    }
    let title = project_name(app);
    st.touch.open_sheet(SHEET_SHARE, &title, &sheet);
}

fn open_clip_actions(app: &FilmcraftApp, st: &mut State) {
    let items = filmcraft_ui_egui::menus::menu_items(app);
    let mut sheet = Vec::new();
    st.layout.sheet.clear();
    for (id, red) in CLIP {
        let Some((label, true)) = menu_enabled(&items, id) else { continue };
        sheet.push(if *red { SheetItem::destructive(label) } else { SheetItem::action(label) });
        st.layout.sheet.push((*id).to_owned());
    }
    if sheet.is_empty() {
        st.touch.toast(filmcraft_ui_egui::i18n::t("Tap a clip in the Timeline first"), glyph::NONE);
        return;
    }
    st.touch.open_sheet(SHEET_CLIP, filmcraft_ui_egui::i18n::t("Clip"), &sheet);
}

// ------------------------------------------------------------------------------ the browser

/// The project browser: the open project, the recent ones and the demo project as cards.
fn browser(app: &mut FilmcraftApp, ui: &mut Ui, st: &mut State, m: &Metrics) {
    let ctx = ui.ctx().clone();
    let mut share = false;
    kit::top_bar(
        ui,
        m,
        "fc-touch-top",
        filmcraft_ui_egui::i18n::t("Projects"),
        |_| {},
        |ui| {
            if kit::plain_button(ui, m, Face::Glyph(Glyph::More), true, false).clicked() {
                share = true;
            }
            if kit::plain_button(ui, m, Face::Glyph(Glyph::Folder), true, false).clicked() {
                run(app, &ctx, "file.open");
                st.layout.browser = false;
            }
            if kit::plain_button(ui, m, Face::Glyph(Glyph::Add), true, false).clicked() {
                run(app, &ctx, "file.newProject");
                st.layout.browser = false;
            }
        },
    );
    if share {
        open_share(app, st);
    }
    let rect = ui.available_rect_before_wrap();
    kit::paint_page(ui.painter(), rect, m, false);
    let mut cards: Vec<(String, String, Option<String>)> = vec![(project_name(app), filmcraft_ui_egui::i18n::t("Open now").to_owned(), None)];
    for (i, path) in app.session.prefs.general.recent_projects.iter().enumerate().take(12) {
        if app.session.path.as_deref() == Some(path.as_str()) {
            continue;
        }
        cards.push((filmcraft_ui_egui::menus::recent_name(path).trim_end_matches(".fcproj").to_owned(), path.clone(), Some(format!("file.openRecent.{i}"))));
    }
    cards.push((
        filmcraft_ui_egui::i18n::t("Demo project").to_owned(),
        filmcraft_ui_egui::i18n::t("A cut sequence with transitions, effects and music").to_owned(),
        Some("file.openDemoProject".into()),
    ));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink(m.font)).layout(egui::Layout::top_down(egui::Align::Min)));
    egui::ScrollArea::vertical().id_salt("fc-touch-projects").auto_shrink([false, false]).show(&mut child, |ui| {
        let width = ui.available_width();
        let columns = ((width / (m.target * 6.0)).floor() as usize).clamp(1, 4);
        let gap = m.font;
        let card_w = (width - gap * (columns as f32 - 1.0)) / columns as f32;
        let card_h = card_w * 9.0 / 16.0 + m.font * 3.2;
        for chunk in cards.chunks(columns) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for (name, detail, command) in chunk {
                    if project_card(ui, m, vec2(card_w, card_h), name, detail, command.is_none()).clicked() {
                        if let Some(c) = command {
                            run(app, &ctx, c);
                        }
                        st.layout.browser = false;
                    }
                }
            });
            ui.add_space(gap);
        }
    });
}

/// A project's card: a dark frame with a film glyph, its name and a line under it.
fn project_card(ui: &mut Ui, m: &Metrics, size: egui::Vec2, name: &str, detail: &str, current: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let s = m.skin;
    let picture = Rect::from_min_size(rect.min, vec2(rect.width(), rect.width() * 9.0 / 16.0));
    let p = ui.painter();
    p.rect_filled(picture.translate(vec2(0.0, 2.0)), CornerRadius::same(6), Color32::from_black_alpha(60));
    kit::gradient_rect(p, picture, 6.0, Color32::from_rgb(58, 60, 66), Color32::from_rgb(22, 23, 26));
    if current {
        p.rect_stroke(picture, CornerRadius::same(6), egui::Stroke::new(3.0, s.fill_top), egui::StrokeKind::Inside);
    }
    if resp.is_pointer_button_down_on() {
        p.rect_filled(picture, CornerRadius::same(6), Color32::from_white_alpha(40));
    }
    let g = (picture.height() * 0.4).min(m.target * 1.5);
    kit::paint_glyph(p, Glyph::Film, Rect::from_center_size(picture.center(), vec2(g, g)), Color32::from_gray(210));
    p.text(pos2(rect.left() + 2.0, picture.bottom() + m.font * 1.0), Align2::LEFT_CENTER, name, m.text_font(), s.page_text);
    let clip = p.with_clip_rect(rect);
    clip.text(pos2(rect.left() + 2.0, picture.bottom() + m.font * 2.4), Align2::LEFT_CENTER, detail, m.small_font(), s.page_secondary);
    resp
}

// ------------------------------------------------------------------------------ the editor

fn editor(app: &mut FilmcraftApp, ui: &mut Ui, st: &mut State, m: &Metrics, phone: bool) {
    let ctx = ui.ctx().clone();
    let mut share = false;
    let mut clip = false;
    let title = project_name(app);
    let items = filmcraft_ui_egui::menus::menu_items(app);
    let can = |id: &str| menu_enabled(&items, id).is_some_and(|(_, on)| on);
    let (undo, redo) = (can("edit.undo"), can("edit.redo"));
    // The left side only says what was tapped: the right one has the app.
    let mut back = false;
    kit::top_bar(
        ui,
        m,
        "fc-touch-top",
        &title,
        |ui| {
            if kit::button(ui, m, Shape2::Back, Face::Text(filmcraft_ui_egui::i18n::t("Projects")), true).clicked() {
                back = true;
            }
        },
        |ui| {
            if kit::plain_button(ui, m, Face::Glyph(Glyph::More), true, false).clicked() {
                share = true;
            }
            if kit::plain_button(ui, m, Face::Glyph(Glyph::Redo), redo, false).clicked() {
                run(app, &ctx, "edit.redo");
            }
            if kit::plain_button(ui, m, Face::Glyph(Glyph::Undo), undo, false).clicked() {
                run(app, &ctx, "edit.undo");
            }
            if !phone {
                ui.add_space(m.font);
                pane_segments(ui, m, &mut st.layout, 0.0);
            }
        },
    );
    if back {
        app.stop();
        st.layout.browser = true;
        st.layout.pane = None;
    }
    if phone {
        kit::bottom_bar(ui, m, "fc-touch-bottom", 1.0, |ui| {
            let r = ui.max_rect().shrink2(vec2(m.font * 0.5, 1.0));
            let mut row = ui.new_child(egui::UiBuilder::new().max_rect(r).layout(egui::Layout::left_to_right(egui::Align::Center)));
            let w = row.available_width();
            pane_segments(&mut row, m, &mut st.layout, w);
        });
    }
    if let Some(pane) = st.layout.pane {
        let place = if phone { SheetPlace::Bottom } else { SheetPlace::Side };
        let title = PANES.iter().find(|(p, _)| *p == pane).map_or("", |(_, t)| filmcraft_ui_egui::i18n::t(t));
        let open = kit::sheet_fixed(ui, m, "fc-touch-pane", place, title, |ui| {
            let rect = ui.max_rect();
            ui.painter().rect_filled(rect, 0.0, ui.visuals().panel_fill);
            kit::app_style(ui, |ui| match pane {
                Pane::Media => panels::project::show_embedded(app, ui, rect),
                Pane::Inspector => panels::effect_controls::show(app, ui, rect),
            });
        });
        if !open {
            st.layout.pane = None;
        }
    }
    let rest = ui.available_rect_before_wrap();
    // The viewer above, then the transport, then the Timeline: the viewer takes 16:9 of the width
    // at most, half the height at most, and leaves the Timeline at least four targets.
    let transport_h = m.target + 2.0;
    let viewer_h = (rest.width() * 9.0 / 16.0).min(rest.height() * 0.5).min(rest.height() - transport_h - m.target * 4.0).max(m.target * 2.0);
    let viewer = Rect::from_min_size(rest.min, vec2(rest.width(), viewer_h));
    let transport = Rect::from_min_size(pos2(rest.left(), viewer.bottom()), vec2(rest.width(), transport_h));
    let timeline = Rect::from_min_max(pos2(rest.left(), transport.bottom()), rest.max);
    ui.painter().rect_filled(viewer, 0.0, Color32::BLACK);
    // The picture alone: the monitor's own (mouse-sized) controls are the transport bar's here.
    let cinema = std::mem::replace(&mut app.ui.fullscreen_program, true);
    kit::app_style(ui, |ui| panels::monitor::show(app, ui, viewer, panels::monitor::Which::Program));
    app.ui.fullscreen_program = cinema;
    transport_bar(app, ui, m, transport, phone, &mut clip);
    kit::app_style(ui, |ui| panels::timeline::show(app, ui, timeline));
    if share {
        open_share(app, st);
    }
    if clip {
        open_clip_actions(app, st);
    }
}

fn pane_segments(ui: &mut Ui, m: &Metrics, layout: &mut Layout, width: f32) {
    let selected = layout.pane.and_then(|p| PANES.iter().position(|(q, _)| *q == p));
    let segments: Vec<Segment<'_>> = PANES.iter().map(|(_, t)| Segment::text(filmcraft_ui_egui::i18n::t(t))).collect();
    if let Some(i) = kit::segmented(ui, m, egui::Id::unique("fc-touch-panes"), width, selected, &segments) {
        layout.pane = if selected == Some(i) { None } else { Some(PANES[i].0) };
    }
}

/// The playhead's timecode and the sequence's duration.
fn timecodes(app: &FilmcraftApp) -> Option<(String, String)> {
    let q = app.session.active_sequence()?;
    let rate = q.settings.frame_rate;
    let df = q.settings.drop_frame;
    let at = filmcraft_time::format_timecode_frames(rate.frame_at(app.session.playhead()), rate, df);
    let total = filmcraft_time::format_timecode_frames(rate.frame_at(q.duration()), rate, df);
    Some((at, total))
}

/// Previous and next edit, play/pause, the timecode on an LCD, Split and the clip's actions.
fn transport_bar(app: &mut FilmcraftApp, ui: &mut Ui, m: &Metrics, rect: Rect, phone: bool, clip: &mut bool) {
    let ctx = ui.ctx().clone();
    kit::paint_bar(ui.painter(), rect, m, false);
    let inner = rect.shrink2(vec2(m.font * 0.5, 1.0));
    let mut left = ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(egui::Layout::left_to_right(egui::Align::Center)));
    left.spacing_mut().item_spacing.x = m.font * 0.3;
    let playing = app.playback.playing;
    let segments = [Segment::glyph(Glyph::Previous), Segment::glyph(if playing { Glyph::Pause } else { Glyph::Play }), Segment::glyph(Glyph::Next)];
    match kit::segmented(&mut left, m, egui::Id::unique("fc-touch-transport"), m.target * 3.6, None, &segments) {
        Some(0) => run(app, &ctx, "playhead.prevEdit"),
        Some(1) => app.toggle_play(1.0),
        Some(2) => run(app, &ctx, "playhead.nextEdit"),
        _ => {}
    }
    let mut right = ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(egui::Layout::right_to_left(egui::Align::Center)));
    right.spacing_mut().item_spacing.x = m.font * 0.3;
    if kit::button(
        &mut right,
        m,
        Shape2::Rounded,
        if phone { Face::Glyph(Glyph::More) } else { Face::GlyphText(Glyph::More, filmcraft_ui_egui::i18n::t("Clip")) },
        true,
    )
    .clicked()
    {
        *clip = true;
    }
    if kit::button(
        &mut right,
        m,
        Shape2::Rounded,
        if phone { Face::Glyph(Glyph::Scissors) } else { Face::GlyphText(Glyph::Scissors, filmcraft_ui_egui::i18n::t("Split")) },
        true,
    )
    .clicked()
    {
        run(app, &ctx, "sequence.addEdit");
    }
    // The LCD between them.
    let lcd_left = left.min_rect().right() + m.font * 0.6;
    let lcd_right = right.min_rect().left() - m.font * 0.6;
    if lcd_right - lcd_left > m.target * 2.0
        && let Some((at, total)) = timecodes(app)
    {
        let s = m.skin;
        let h = m.control;
        let lcd = Rect::from_min_max(pos2(lcd_left, rect.center().y - h / 2.0), pos2(lcd_right, rect.center().y + h / 2.0));
        let lcd = Rect::from_center_size(lcd.center(), vec2(lcd.width().min(m.target * 7.0), lcd.height()));
        let face = kit::plate(ui.painter(), lcd, (h / 6.0).ceil(), s.display_top, s.display_bottom, m);
        let text = if phone || face.width() < m.target * 4.5 { at } else { format!("{at}  /  {total}") };
        ui.painter().text(face.center(), Align2::CENTER_CENTER, text, egui::FontId::monospace(m.font * 1.1), s.display_text);
    }
    if playing {
        ctx.request_repaint();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sheets_list_each_command_once() {
        let mut seen = std::collections::HashSet::new();
        for (id, _) in SHARE {
            assert!(seen.insert(*id), "{id}");
        }
        for (id, _) in CLIP {
            assert!(seen.insert(*id), "{id}");
        }
    }
}
