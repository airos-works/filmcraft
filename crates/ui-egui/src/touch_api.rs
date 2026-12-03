//! What an embedding host's touch layout (air/OS Mobile, `apps/filmcraft-haiku/src/touch`) needs
//! from the app: drawing the window with the host's own layout instead of the desktop's dock (the
//! UI pass's input handling, shortcuts, playback and dialogs stay the app's), and the dialogs the
//! desktop layout draws over its panels. Kept in this one file so merges from upstream stay easy.

use std::cell::RefCell;

use crate::FilmcraftApp;

/// A host's layout for the UI pass: it draws the window's contents into the `Ui`.
pub type Layout = Box<dyn FnMut(&mut FilmcraftApp, &mut egui::Ui)>;

thread_local! {
    static LAYOUT: RefCell<Option<Layout>> = const { RefCell::new(None) };
}

/// Draws the main window with `layout` instead of the desktop layout (`None`: the desktop's
/// again). Set on the interface thread.
pub fn set_layout(layout: Option<Layout>) {
    LAYOUT.with(|slot| *slot.borrow_mut() = layout);
}

/// The UI pass's drawing with the host's layout, when one is set; false when it is not.
pub(crate) fn draw(app: &mut FilmcraftApp, ui: &mut egui::Ui) -> bool {
    let Some(mut layout) = LAYOUT.with(|slot| slot.borrow_mut().take()) else { return false };
    crate::i18n::set_current(app.ui.language);
    layout(app, ui);
    LAYOUT.with(|slot| {
        let mut slot = slot.borrow_mut();
        if slot.is_none() {
            *slot = Some(layout);
        }
    });
    true
}

/// The dialogs and windows the desktop layout draws over its panels; a host layout calls it
/// after its own panels.
pub fn overlays(app: &mut FilmcraftApp, ctx: &egui::Context) {
    // The Timeline has had its chance to place a file drop this frame.
    app.pending_timeline_drop = None;
    crate::panels::dialogs::show(app, ctx);
    crate::panels::file_dialogs::show_overwrite(app, ctx);
    crate::updates_ui::show(app, ctx);
}
