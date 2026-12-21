//! The app and the system services it asks its host for (`HostHooks`), the Haiku way: file
//! panels, Tracker, the clipboard, the Locale Kit's languages, the Appearance preferences' colours,
//! and Media Kit audio. Mirrors `app_creator` in the desktop app's `main.rs`.

use chrono::TimeZone;
use filmcraft_engine::Session;
use filmcraft_engine::autosave::{AutosaveConfig, default_data_dir};
use filmcraft_ui_egui::FilmcraftApp;
use serde_json::json;

use crate::args::{self, Launch};
use crate::dialogs::{self, Mode};
use crate::host;

/// The document types FilmCraft becomes the preferred application of: its projects only. It opens
/// the movie types too (its `file_types` resource lists them, so Tracker offers it in Open With),
/// but double-clicking a movie should play it: a fresh system runs the post-install scripts before
/// anyone starts AirTime, the system's player, and AirTime only takes types over from MediaPlayer
/// or nobody, so claiming them here would leave movies opening in the editor.
const DOCUMENT_TYPES: &[&str] = &["application/x-filmcraft"];

/// Makes FilmCraft the preferred application of its project type if it has none (the
/// post-install script does the same when the package is installed).
pub fn claim_document_types() {
    let claimed = host::claim_types(crate::SIGNATURE, DOCUMENT_TYPES);
    if claimed > 0 {
        log::info!("preferred application for {claimed} document types");
    }
}

pub fn clipboard_text() -> Option<String> {
    host::clipboard_get("text/plain").map(|v| String::from_utf8_lossy(&v).trim_end_matches('\0').to_string())
}

/// An image on the clipboard (Paste in the Timeline and the Project panel): PNG, as browsers and
/// screenshot tools put it there.
fn clipboard_media() -> Option<filmcraft_ui_egui::ClipboardMedia> {
    let png = host::clipboard_get("image/png")?;
    let img = image::load_from_memory_with_format(&png, image::ImageFormat::Png).ok()?.to_rgba8();
    let (w, h) = img.dimensions();
    Some(filmcraft_ui_egui::ClipboardMedia::Image { width: w as usize, height: h as usize, rgba: img.into_raw() })
}

/// Opens a file with its preferred application, or (`reveal`) shows its folder in Tracker.
fn open_path(path: &str, reveal: bool) -> Result<(), String> {
    let p = std::path::Path::new(path);
    let target = if reveal { p.parent().unwrap_or(p) } else { p };
    std::process::Command::new("/bin/open").arg(target).spawn().map(|_| ()).map_err(|e| format!("can't open {path}: {e}"))
}

/// Local UTC offset at a unix time (auto-save file names and recovery times use local time).
fn local_offset(unix: i64) -> i32 {
    chrono::Local.timestamp_opt(unix, 0).single().map(|d| d.offset().local_minus_utc()).unwrap_or(0)
}

/// Settings ▸ Audio Hardware's extensions for a file panel: what `exts` names, no wildcard.
fn exts<'a>(e: &'a [&'a str]) -> Vec<&'a str> {
    e.iter().copied().filter(|x| !x.is_empty()).collect()
}

/// The app as the desktop app's `app_creator` builds it, with the air/OS services.
pub fn build_app(ctx: &egui::Context, launch: Launch) -> Result<FilmcraftApp, String> {
    let Launch { control, control_input_only, files, demo, project_folders, startup_flag, recover, data_dir, graphics: _ } = launch;
    let wake = ctx.clone();
    let (files_service, panels): (craft::dialogs::service::FileService, craft::dialogs::service::FilePanels) =
        craft::dialogs::service::FileService::new(craft::host::Wake::new(move || wake.request_repaint()));
    let services = filmcraft_ui_egui::framework::HostServices {
        files: std::sync::Arc::new(files_service),
        clipboard: craft::platform::clipboard::Clipboard::new(NativeClipboard),
    };
    filmcraft_ui_egui::framework::install(ctx, filmcraft_ui_egui::os_window::app_id(), services, frame_decision())
        .map_err(|error| format!("the UI runtime could not be installed: {error}"))?;

    // Start the control server before anything touches recovery state (#3436).
    let control_port = control.port;
    let control = control.port.map(|_| crate::control_server::start(&control, ctx));
    if control_input_only && let Some((_, _, Some(why))) = &control {
        return Err(crate::control_server::ControlServerRequired(why.reason()).to_string());
    }
    let mut session = if project_folders { Session::local_folder_editor() } else { Session::default() };
    if let Some(dir) = data_dir.clone().or_else(default_data_dir) {
        let mut cfg = AutosaveConfig::new(dir);
        cfg.local_offset = local_offset;
        if let Err(e) = session.start_autosave(cfg) {
            log::warn!("auto-save and crash recovery unavailable: {e}");
        }
    }
    // Voice-over recording reads the system's audio input through the Media Kit.
    session.voiceover.input = Some(Box::new(crate::audio_in::MediaKitIn::new()));
    let (project, media) = args::project_and_media(&files);
    if let Some(p) = project {
        if let Err(e) = session.execute("file.open", json!({"path": p})) {
            log::error!("{e}");
        }
    } else if !startup_flag && session.prefs.general.at_startup == "openMostRecent" {
        let recent = session.prefs.general.recent_projects.iter().find(|p| std::path::Path::new(p).exists()).cloned();
        match recent {
            Some(p) => {
                if let Err(e) = session.execute("file.open", json!({"path": p})) {
                    log::error!("{e}");
                }
            }
            None => {
                let _ = session.execute("file.openDemoProject", json!({}));
            }
        }
    } else if !startup_flag && session.prefs.general.at_startup == "emptyProject" {
    } else if demo {
        let _ = session.execute("file.openDemoProject", json!({}));
    }
    if !media.is_empty() {
        let _ = session.execute("file.import", json!({"paths": media}));
    }
    if recover == Some(true) && !session.recovery_candidates().is_empty() {
        let id = session.recovery_candidates()[0].id.clone();
        match session.execute("file.recover", json!({"id": id})) {
            Ok(r) => log::info!("recovered {r}"),
            Err(e) => log::error!("recovery failed: {e}"),
        }
    }
    let mut app = FilmcraftApp::new(session, ctx).with_file_panels(panels);
    // air/OS updates FilmCraft as a package (SoftwareUpdater): no start-up check.
    app.set_startup_update_check(false);
    if recover == Some(false) {
        app.dialog = None;
    }
    app.disable_updates();
    // Playback through a Media Kit sound player; Settings ▸ Audio Hardware applies on the first
    // frame.
    app.audio = Some(Box::new(crate::audio::MediaKitOut::new()));
    install_hooks(&mut app);
    if let Some((rx, listening, disabled)) = control {
        // A listener that failed to bind has nothing to hold open.
        if let Some(listening) = listening {
            app = app.with_control_listener(listening);
        }
        // A listener that never came up is reported where a user or agent will see it:
        // the status bar and `ui.inspect` → `control` (#3313).
        if let Some(port) = control_port {
            app.control_status = Some(filmcraft_ui_egui::ControlStatus { port, error: disabled.as_ref().map(crate::control_server::DisabledWhy::reason) });
        }
        app = if control_input_only { app.with_control_input_only(rx) } else { app.with_control(rx) };
        // Each cause is shown in the app as a fully translated sentence (the English
        // `reason()` stays for the log and the input-only error).
        match &disabled {
            Some(crate::control_server::DisabledWhy::Token) => {
                app = app.with_control_notice(filmcraft_ui_egui::ControlNotice::Token);
            }
            Some(crate::control_server::DisabledWhy::Bind { port, error }) => {
                app = app.with_control_notice(filmcraft_ui_egui::ControlNotice::Bind { port: *port, error: error.clone() });
            }
            None => {}
        }
    }
    Ok(app)
}

fn install_hooks(app: &mut FilmcraftApp) {
    let h = &mut app.hooks;
    // The file panels don't hold up the frame loop (`dialogs.rs`); the synchronous pickers are for
    // the few places that still call them.
    h.run_dialog = Some(Box::new(dialogs::run));
    h.pick_files = Some(Box::new(|e: &[&str]| dialogs::pick(Mode::OpenMany, "", &exts(e), "Import")));
    h.pick_file_for_relink = Some(Box::new(|e: &[&str], _hint| dialogs::pick(Mode::Open, "", &exts(e), "Link Media").into_iter().next()));
    h.pick_save = Some(Box::new(|name: &str| dialogs::pick(Mode::Save, name, &["fcproj"], "Save Project").into_iter().next()));
    h.pick_save_as = Some(Box::new(|filter: &str, e: &[&str], name: &str| dialogs::pick(Mode::Save, name, &exts(e), filter).into_iter().next()));
    h.pick_folder = Some(Box::new(|| dialogs::pick(Mode::Folder, "", &[], "Choose Folder").into_iter().next()));
    h.pick_folder_at = Some(Box::new(|dir: &str| dialogs::pick(Mode::Folder, dir, &[], "Choose Folder").into_iter().next()));
    h.pick_open_file = Some(Box::new(|filter: &str, e: &[&str]| dialogs::pick(Mode::Open, "", &exts(e), filter).into_iter().next()));
    h.pick_open_project = Some(Box::new(|| dialogs::pick(Mode::Open, "", &["fcproj"], "Open Project").into_iter().next()));
    h.open_path = Some(Box::new(open_path));
    h.open_url = Some(Box::new(|url: &str| if host::open_url(url) { Ok(()) } else { Err(format!("couldn't open {url}")) }));
    h.clipboard_media = Some(Box::new(clipboard_media));
    // Settings ▸ General ▸ Interface Language ▸ System Language: the Locale preferences' languages.
    h.system_languages = Some(Box::new(|| host::locale().1));
    // Settings ▸ Appearance ▸ Sync with system: the Appearance preferences' panel colour.
    h.system_theme = Some(Box::new(|_ctx: &egui::Context| Some(if host::dark() { egui::Theme::Dark } else { egui::Theme::Light })));
}

fn frame_decision() -> craft::window::policy::Decision {
    let backend = craft::host::target::Backend::from_env();
    // FilmCraft's caption buttons are the Windows ones wherever it draws them (KDE and GNOME too): 46 points wide, the
    // bar's height, flush with the window's edge, a line, a square and a cross, Close red under the pointer.
    craft::window::policy::decide_for_family(
        craft::window::Prefix::new("FILMCRAFT"),
        backend,
        craft::window::policy::TitleBarPref::default(),
        craft::window::policy::CaptionFamily::Windows,
    )
}

use craft::platform::clipboard::{BITMAP, ClipboardBackend, ClipboardError, ClipboardImage, Flavor, HTML, TEXT};
pub struct NativeClipboard;

impl ClipboardBackend for NativeClipboard {
    fn write(&mut self, flavors: &[Flavor]) -> Result<usize, ClipboardError> {
        let text = |mime: &str| flavors.iter().find(|f| f.mime == mime).and_then(|f| std::str::from_utf8(&f.data).ok());
        for (i, f) in flavors.iter().enumerate() {
            if matches!(f.mime.as_ref(), TEXT | HTML) && host::clipboard_set(text(TEXT).unwrap_or_default(), text(HTML)) {
                return Ok(i);
            }
            if let Some(image) = f.rgba8_image() {
                use image::ImageEncoder;
                let mut png = Vec::new();
                image::codecs::png::PngEncoder::new(&mut png)
                    .write_image(&image.rgba, image.width, image.height, image::ExtendedColorType::Rgba8)
                    .map_err(|_| ClipboardError::Unavailable)?;
                if host::clipboard_set_picture("image/png", &png) {
                    return Ok(i);
                }
            } else if f.mime.starts_with("image/") && host::clipboard_set_picture(&f.mime, &f.data) {
                return Ok(i);
            }
        }
        if flavors.is_empty() && host::clipboard_set("", None) {
            return Ok(0);
        }
        Err(ClipboardError::Unavailable)
    }

    fn read(&mut self, mimes: &[&str], limit: u64) -> Result<Option<Flavor>, ClipboardError> {
        for &mime in mimes {
            if mime == BITMAP {
                if let Some(image) = self.read_image(limit)? {
                    return Ok(Some(Flavor::rgba8(&image)));
                }
            } else if let Some(bytes) = host::clipboard_get(mime) {
                if bytes.len() as u64 > limit {
                    return Err(ClipboardError::TooLarge { limit });
                }
                return Ok(Some(Flavor::new(mime.to_owned(), bytes)));
            }
        }
        Ok(None)
    }

    fn read_image(&mut self, limit: u64) -> Result<Option<ClipboardImage>, ClipboardError> {
        for mime in ["image/png", "image/jpeg", "image/gif", "image/webp", "image/bmp"] {
            if let Some(bytes) = host::clipboard_get(mime) {
                if bytes.len() as u64 > limit {
                    return Err(ClipboardError::TooLarge { limit });
                }
                let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().map_err(|_| ClipboardError::Unavailable)?;
                let mut limits = image::Limits::default();
                limits.max_alloc = Some(limit);
                reader.limits(limits);
                if let Ok(img) = reader.decode() {
                    if u64::from(img.width()) * u64::from(img.height()) > limit / 4 {
                        return Err(ClipboardError::TooLarge { limit });
                    }
                    return Ok(Some(ClipboardImage { width: img.width(), height: img.height(), rgba: img.into_rgba8().into_raw() }));
                }
            }
        }
        Ok(None)
    }

    fn read_files(&mut self, limit: usize) -> Result<Option<Vec<std::path::PathBuf>>, ClipboardError> {
        let Some(bytes) = host::clipboard_get("text/uri-list") else { return Ok(None) };
        let paths: Vec<_> = String::from_utf8_lossy(&bytes)
            .lines()
            .filter_map(|line| line.strip_prefix("file://"))
            .filter(|p| p.starts_with('/'))
            .map(std::path::PathBuf::from)
            .collect();
        if paths.len() > limit {
            return Err(ClipboardError::TooLarge { limit: limit as u64 });
        }
        Ok(Some(paths))
    }

    fn has(&mut self, mimes: &[&str]) -> bool {
        mimes.iter().any(|&m| host::clipboard_get(if m == BITMAP { "image/png" } else { m }).is_some())
    }
}
