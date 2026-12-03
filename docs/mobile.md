# FilmCraft on air/OS Mobile

FilmCraft declares the Mobile Kit (`MOBV` resource in
`apps/filmcraft-haiku/resources/FilmCraft.rdef`). Under MobileShell the main
window drops its border, its native menu bar and its size limits, and the
app draws a touch layout after iMovie for iPad instead of its dock. Back on
the desktop the window gets its frame, menu bar and limits back, and the
desktop workspace is exactly as it was. The project, its sequences, the
playhead and playback are the same objects in both layouts, so switching
keeps everything, unsaved edits included.

The layout comes from the window's width:

- **Phone**: narrower than 18 × `TargetSize()` (810 px at the default 12 pt
  font), for example 720×1280 in portrait.
- **Tablet**: anything wider, for example 1280×800.

## Layout

**Projects** (the project browser): a top bar with **⋯**, **Open** and
**New**, and cards for the open project, the recent projects and the demo
project. A tap opens one in the editor.

**Editor**

- Top bar: **‹ Projects**, the project's name, **↶ Undo**, **↷ Redo** and
  **⋯**; on a tablet also the Media | Inspector segments.
- The Program viewer on top (16:9 of the window's width at most, leaving the
  Timeline at least four touch targets), the picture alone.
- A metal transport bar under it: previous edit | play/pause | next edit, the
  playhead's timecode on an LCD (and the sequence's length on a tablet),
  **Split** (Add Edit at the playhead) and **Clip** (or **⋯** on a phone),
  which opens the selected clips' actions in a native action sheet: Add Edit,
  Duplicate, Copy, Paste, Speed/Duration, Audio Gain, Frame Hold, Enable,
  Link, Nest, and in red Ripple Delete and Clear (only what is enabled: with
  no clip selected that is Add Edit and Frame Hold at the playhead, and when
  nothing is enabled a toast says to tap a clip first).
- The app's own Timeline below, which a finger slide (MobileShell's scroll)
  scrolls and a tap selects in.
- Phone: a bottom bar with Media | Inspector. The Media pane (the project's
  bin, its Import and New Item buttons) and the Inspector (Effect Controls)
  open as bottom sheets on a phone and as a column on the right of a tablet.
- **⋯** is a native action sheet with New Project, Open and Export Media as
  activities, then Save, Save As, Import, Export Frame, Revert, Settings and
  About (only what is enabled).

## How it works

- `native/host.cpp`: `BMobileKit::PrepareWindow` on the main window; on
  `B_MOBILE_VIEW_CHANGED` the window hides or shows its `BMenuBar`, lifts or
  restores its size limits and sends `PC_MOBILE_VIEW` to Rust.
  `pc_host_mobile_metrics`, `pc_host_action_sheet` (answers with
  `PC_SHEET_ANSWER`) and `pc_host_toast`. `native/mobile-kit/MobileKit.h` is
  a pinned copy of the header-only kit (see its `UPSTREAM.md`).
- `src/touch/`: `kit.rs` draws the kit's materials with egui; it is the same
  file in every Craft. `mod.rs` holds the presentation flag, the metrics and
  the native sheets. `film.rs` is this layout. `src/shell.rs` installs it on
  `PC_MOBILE_VIEW`.
- `crates/ui-egui/src/touch_api.rs`: lets the host draw the window with its
  own layout inside the app's UI pass (input, shortcuts, playback and dialogs
  stay the app's) and draws the dialogs over it. The touch code is kept in
  these files, with one call in `app.rs`, so merges from upstream stay easy.

## Testing

Build with `tools/haiku/build.sh`, give the binary its resources (as
`tools/haiku/package.sh` does) and copy it to
`~/config/non-packaged/apps/FilmCraft` after quitting the installed copy.
Start `/Data/MobileShell` (from `build/mobile/bin`), then FilmCraft with a
project or a clip to import; quit the shell
(`hey application/x-vnd.airOS-MobileShell quit`) to come back to the desktop.
Phone and tablet were tested at 720×1280 and 1280×800 screen modes (in a
VM, start it with that mode: `screenmode` may refuse a portrait mode live).

In a VM with virtio-vga there is no Vulkan adapter or hardware decoder:
FilmCraft draws on the CPU and decodes in software, so playback of HD
footage drops frames; the layout and editing work the same.

## Not done

- No pinch to zoom the Timeline: MobileShell has no multi-touch. The
  Timeline's own zoom (its scroll bar ends, `=`/`-`) is mouse-sized.
- Trimming is the Timeline's mouse-sized edit handles; there are no large
  touch trim handles yet.
- Dialogs (Export Media, Speed/Duration, Settings, New Sequence) are the
  desktop's egui windows, sized for a mouse.
- The Source monitor, audio mixer, Essential Graphics and other panels are
  reachable only from the desktop layout.
