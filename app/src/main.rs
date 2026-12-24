// Release builds are a Windows GUI program: no console window opens with the app.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! vNomen desktop app (egui). All math is done by the `engine` crate.

mod about;
mod align;
mod backstage;
mod beyond;
mod busy;
mod canvas;
mod clipboard;
mod complete;
mod conversion;
mod crash;
mod dialogs;
mod editor;
mod files;
mod fonts;
mod icons;
mod includes;
#[cfg(target_os = "macos")]
mod macos;
mod math_render;
mod menu;
mod motion;
mod names;
mod pages;
mod palette;
mod pdf;
mod pictures;
mod plot_view;
mod print;
mod ribbon;
mod rich_text;
mod search;
mod sections;
mod shot;
mod start;
mod svg_png;
mod table_view;
mod templates;

use eframe::egui::{self, Key, KeyboardShortcut, Modifiers, Rect};
use engine::{RegionResult, ResultKind, Worksheet};
use ribbon::{Action, Ribbon, RibbonContext};
use std::collections::HashMap;

/// A zoom factor as whole percent (0.6 → 60, never 59 or 60.0000038).
fn zoom_percent(z: f32) -> i32 {
    (z * 100.0).round() as i32
}

/// The next 10 % step up or down from `pct`, within 50–150 %; an off-step
/// value (67 % after Ctrl+wheel) goes to the neighbouring step (70 % or 60 %).
fn zoom_step(pct: i32, up: bool) -> i32 {
    let next = if up {
        (pct.div_euclid(ZOOM_STEP) + 1) * ZOOM_STEP
    } else {
        (pct + ZOOM_STEP - 1).div_euclid(ZOOM_STEP) * ZOOM_STEP - ZOOM_STEP
    };
    next.clamp(zoom_percent(ZOOM_MIN), zoom_percent(ZOOM_MAX))
}

fn main() -> eframe::Result {
    crash::install_hook();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("vNomen")
            // Linux: matches vnomen.desktop, so the taskbar shows the right name and icon
            .with_app_id("vnomen")
            .with_inner_size([1200.0, 820.0])
            .with_min_inner_size([640.0, 420.0])
            .with_icon(app_icon()),
        wgpu_options: low_power_gpu(),
        ..Default::default()
    };
    let app: eframe::AppCreator<'_> = Box::new(|cc| {
        #[cfg(target_os = "macos")]
        macos::set_context(&cc.egui_ctx);
        Ok(Box::new(VnomenApp::new(cc)))
    });
    // a crash in the graphics library, outside `VnomenApp::ui`, comes out here
    let run = std::panic::AssertUnwindSafe(|| {
        #[cfg(target_os = "macos")]
        return macos::run(options, app);
        #[cfg(not(target_os = "macos"))]
        eframe::run_native("vNomen", options, app)
    });
    std::panic::catch_unwind(run).unwrap_or_else(|_| crash::tell())
}

/// A shortcut as this computer's keyboard has it: on a Mac, `Ctrl+S` is Cmd+S
/// (in words: the interface fonts have no ⌘).
pub(crate) fn keys(text: &str) -> String {
    if cfg!(target_os = "macos") {
        text.replace("Ctrl", "Cmd")
    } else {
        text.to_string()
    }
}

/// Draw on the graphics card that drives the screens. A frame drawn on the
/// other card of a laptop has to be copied over to reach the screen, and on a
/// laptop whose screen hangs off the separate GPU (a MUX switch) the built-in
/// one is also the slower: measured on an RTX 3050 laptop, the start page took
/// 3 % of the RTX against 10 % of the Intel UHD. When that card is not known,
/// the low-power one (egui would wake the separate GPU). `WGPU_POWER_PREF`
/// (`low` or `high`) still decides when set.
///
/// On Windows with DirectX 12: NVIDIA's Vulkan driver takes the card away now and
/// then, which ends the program (tools/soak_check.py: four times in two hours,
/// while DirectX 12 on the same card went on). `WGPU_BACKEND` (`vulkan`, `dx12`,
/// `gl`) still decides when set.
fn low_power_gpu() -> eframe::egui_wgpu::WgpuConfiguration {
    use eframe::egui_wgpu::{WgpuConfiguration, WgpuSetup, WgpuSetupCreateNew};
    use eframe::wgpu::{Backend, Backends, PowerPreference};
    let mut setup = WgpuSetupCreateNew::without_display_handle();
    if cfg!(windows) && Backends::from_env().is_none() {
        setup.instance_descriptor.backends = Backends::DX12 | Backends::GL;
    }
    let from_env = PowerPreference::from_env();
    let screen = if from_env.is_none() {
        display_gpu()
    } else {
        None
    };
    let selector: Option<eframe::egui_wgpu::NativeAdapterSelectorMethod> =
        screen.map(|(vendor, device)| {
            std::sync::Arc::new(
                move |adapters: &[eframe::wgpu::Adapter],
                      surface: Option<&eframe::wgpu::Surface<'_>>| {
                    let usable = |a: &&eframe::wgpu::Adapter| {
                        surface.is_none_or(|s| a.is_surface_supported(s))
                    };
                    let on_screen_card = |a: &&eframe::wgpu::Adapter| {
                        let i = a.get_info();
                        i.vendor == vendor && i.device == device
                    };
                    // that card, on a native backend before OpenGL; else whatever works
                    adapters
                        .iter()
                        .filter(usable)
                        .filter(on_screen_card)
                        .min_by_key(|a| a.get_info().backend == Backend::Gl)
                        .or_else(|| adapters.iter().find(usable))
                        .cloned()
                        .ok_or_else(|| "no graphics adapter can draw this window".to_string())
                },
            ) as eframe::egui_wgpu::NativeAdapterSelectorMethod
        });
    WgpuConfiguration {
        wgpu_setup: WgpuSetup::CreateNew(WgpuSetupCreateNew {
            power_preference: from_env.unwrap_or(PowerPreference::LowPower),
            native_adapter_selector: selector,
            ..setup
        }),
        ..Default::default()
    }
}

/// PCI vendor and device of the graphics card the main screen is connected
/// to: DXGI lists that adapter first among those with outputs.
#[cfg(windows)]
fn display_gpu() -> Option<(u32, u32)> {
    use windows::Win32::Graphics::Dxgi::{
        CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE, IDXGIFactory1,
    };
    // SAFETY: plain DXGI queries; every interface is released when dropped.
    unsafe {
        let factory: IDXGIFactory1 = CreateDXGIFactory1().ok()?;
        (0..)
            .map_while(|i| factory.EnumAdapters1(i).ok())
            .find_map(|adapter| {
                let desc = adapter.GetDesc1().ok()?;
                let software = desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0;
                let has_screen = adapter.EnumOutputs(0).is_ok();
                (has_screen && !software).then_some((desc.VendorId, desc.DeviceId))
            })
    }
}

#[cfg(not(windows))]
fn display_gpu() -> Option<(u32, u32)> {
    None
}

/// The window icon (assets/vnomen.ico holds the same picture for the .exe; assets/icon.png is the 4096 px source).
fn app_icon() -> egui::IconData {
    let png = include_bytes!("../../assets/icon_256.png");
    match image::load_from_memory(png) {
        Ok(img) => {
            let img = img.to_rgba8();
            egui::IconData {
                width: img.width(),
                height: img.height(),
                rgba: img.into_raw(),
            }
        }
        Err(_) => egui::IconData::default(),
    }
}

const UNDO_LIMIT: usize = 200;
/// Canvas zoom: buttons and Ctrl +/− step by 10 %, between 50 % and 150 %.
const ZOOM_STEP: i32 = 10;
pub(crate) const ZOOM_MIN: f32 = 0.5;
pub(crate) const ZOOM_MAX: f32 = 1.5;
/// Interface sizes offered on the View tab (× the Windows display scale).
pub(crate) const UI_SCALES: [f32; 8] = [0.8, 0.9, 1.0, 1.1, 1.25, 1.5, 1.75, 2.0];

pub struct VnomenApp {
    pub(crate) ws: Worksheet,
    pub(crate) results: HashMap<u64, RegionResult>,
    /// Region that last had keyboard focus; target of ribbon inserts and Delete.
    pub(crate) selected: Option<u64>,
    /// Regions picked with a selection box (move, copy and delete together).
    pub(crate) group: Vec<u64>,
    /// Regions moving with the current drag.
    pub(crate) moving: Vec<u64>,
    /// Corner where a selection box was started (page coordinates).
    pub(crate) box_start: Option<egui::Pos2>,
    /// The section name being typed is already on the undo list.
    pub(crate) renaming: bool,
    /// Region to focus on the next frame (after it was created).
    pub(crate) focus_next: Option<u64>,
    /// Worksheet as it was when the current text edit started (for undo).
    pub(crate) edit_snapshot: Option<Worksheet>,
    /// Something else changed during an edit: take a new `edit_snapshot`.
    pub(crate) snapshot_due: bool,
    pub(crate) dirty: bool,
    /// Region currently shown as a text box (being typed into).
    pub(crate) editing: Option<u64>,
    /// Lay out every region next frame, also those off screen (results changed).
    pub(crate) relayout: bool,
    /// Height of each FSA region last frame: when one changes (switched on or
    /// off, edited, recalculated), what is below it moves by the difference.
    /// Cleared on undo, redo and open, so those are not moved again.
    pub(crate) fsa_heights: HashMap<u64, f32>,
    /// Structured editor of the math region being edited, if any.
    pub(crate) editor: Option<editor::Editor>,
    pub(crate) text_editor: Option<rich_text::TextEditor>,
    pub(crate) text_fonts: rich_text::TextFonts,
    /// Text fonts picked, most recent first (for "Used in this worksheet").
    pub(crate) recent_fonts: Vec<String>,
    pub(crate) page_setup: pages::PageSetupWindow,
    pub(crate) plot_options: plot_view::PlotOptions,
    pub(crate) tables: table_view::TableState,
    pub(crate) watch: includes::Watch,
    pub(crate) print: print::PrintDialog,
    /// The page is being drawn off screen for printing.
    pub(crate) printing: bool,
    /// Total drag of the regions being moved, and Shift held (move along one axis).
    pub(crate) drag_total: egui::Vec2,
    pub(crate) axis_lock: bool,
    /// Page height right-clicked on (the blank-space menu).
    pub(crate) blank_at: Option<f32>,
    /// Page x right-clicked on (where "Paste here" puts regions).
    pub(crate) blank_x: f32,
    /// Regions copied with Copy or Cut.
    pub(crate) region_clip: Option<clipboard::RegionClip>,
    /// Space page view opened to move rows to the next sheet: (new top, height).
    pub(crate) page_gaps: Vec<(f32, f32)>,
    /// Trace text of the plot being edited, as typed (may not parse yet).
    pub(crate) plot_text: Option<(u64, String)>,
    /// The current drag on a plot pans it (true) or moves it (false).
    pub(crate) plot_pan: bool,
    /// File the worksheet was opened from / saved to.
    pub(crate) file: Option<std::path::PathBuf>,
    /// The worksheet as last saved, to tell whether it changed.
    pub(crate) saved: files::Saved,
    /// Date and size of the file when it was last read or written here.
    pub(crate) disk: engine::include::Stamp,
    /// Asking what to do: another program changed the file being saved.
    pub(crate) conflict: Option<files::Conflict>,
    pub(crate) prefs: files::Prefs,
    /// Waiting for "save changes?" before doing this.
    pub(crate) confirm: Option<files::Pending>,
    /// The user agreed to close (after saving or discarding).
    pub(crate) allow_close: bool,
    /// A message to show in a small window (failed open/save).
    pub(crate) error: Option<dialogs::Problem>,
    /// The dialog in front when this frame began (see dialogs.rs).
    pub(crate) dialog: Option<dialogs::Dialog>,
    pub(crate) last_export: Option<std::path::PathBuf>,
    /// Settings changed; written when the pointer is released (not every frame of a drag).
    pub(crate) prefs_changed: bool,
    /// Fonts installed in the system (listed in the background).
    pub(crate) font_library: fonts::FontLibrary,
    title: String,
    /// Scroll the page to this offset on the next frame (screenshots).
    pub(crate) scroll_to: Option<f32>,
    /// Ctrl + wheel: the zoom being eased towards, and the screen point kept still.
    pub(crate) zoom_anim: Option<canvas::ZoomAnim>,
    /// Last frame's page corner (screen) and scroll offset, to anchor zooming.
    pub(crate) page_min: egui::Pos2,
    pub(crate) scroll_offset: egui::Vec2,
    pub(crate) page_wider_than_view: bool,
    /// Right end of the rightmost region: the page grows to hold it.
    pub(crate) page_right: f32,
    /// Scroll the page sideways to here (once).
    pub(crate) scroll_to_x: Option<f32>,
    /// The scroll area's visible rect and inner width (last frame), for zoom landing.
    pub(crate) viewport: egui::Rect,
    pub(crate) view_width: f32,
    /// Enter finished an edit: the next Enter adds a new region below this one.
    pub(crate) enter_ready: Option<u64>,
    /// Where the last "go to error" went (page y, x), so the next click goes on from there.
    pub(crate) last_error_at: Option<(f32, f32)>,
    /// When (egui time) the next auto-save is due; set once there are changes.
    pub(crate) autosave_due: Option<f64>,
    /// Where an untitled worksheet is auto-saved (fixed for the session).
    pub(crate) autosave_path: Option<std::path::PathBuf>,
    /// Where the last "go to overlap" step landed (y, x).
    pub(crate) last_overlap_at: Option<(f32, f32)>,
    /// A region to flash briefly (found by "go to error"), and when it started.
    pub(crate) flash: Option<(u64, f64)>,
    pub(crate) motion: motion::Motion,
    /// The caret on the page (page points), and a caret x to aim for in the
    /// region entered with Up/Down: (region, x, from above).
    pub(crate) caret_page: Option<egui::Pos2>,
    /// Where the suggestion list hangs from, on screen: the caret's x, from the
    /// top of the region being typed in to the bottom of it (its error line too).
    pub(crate) caret_screen: Option<egui::Rect>,
    pub(crate) complete: complete::Completion,
    /// Tab presses taken from egui for the math editor (see `raw_input_hook`).
    pub(crate) pending_tabs: u32,
    /// Screenshot scripts: mouse events for the next frame's raw input.
    scripted_mouse: Vec<egui::Event>,
    pub(crate) caret_goal: Option<(u64, f32, bool)>,
    /// A text region asked to hop to a neighbour (arrow key at its edge).
    pub(crate) pending_hop: Option<(u64, egui::Key)>,
    /// `ctx.input().time` of this frame.
    pub(crate) frame_time: f64,
    /// When the last Ctrl + wheel event came (wheel scrolling pauses briefly after it).
    pub(crate) last_zoom_wheel: f64,
    /// Regions whose boxes overlap another region (from the last frame).
    pub(crate) overlapping: Vec<u64>,
    /// When `status` last changed (seconds), so a message fades back to the live status.
    status_shown: (String, f64),
    /// Zoom of the worksheet page only (the ribbon and panels keep their size).
    pub(crate) canvas_zoom: f32,
    /// A selected plot used the wheel this frame (so the page does not zoom too).
    pub(crate) plot_wheel: bool,
    /// Last-frame bounds of every region, relative to the page content origin.
    pub(crate) region_rects: HashMap<u64, Rect>,
    /// Size of each math region without the notes under it (page points).
    pub(crate) bare_sizes: HashMap<u64, egui::Vec2>,
    /// Where the `=` of each math region is, from its left edge (page points).
    pub(crate) equals: HashMap<u64, f32>,
    /// Worksheet before the current drag-move started (for undo).
    pub(crate) drag_snapshot: Option<Worksheet>,
    /// Caret blink: where the caret was (region, cursor, row length) and when it got there.
    pub(crate) caret_mark: Option<(u64, editor::Cursor, usize, f64)>,
    shot: Option<shot::ShotRequest>,
    undo: Vec<Worksheet>,
    redo: Vec<Worksheet>,
    ribbon: Ribbon,
    auto_calc: bool,
    backstage_open: bool,
    /// Page shown in the File window.
    file_page: backstage::Page,
    /// The find bar (Ctrl+F), when open.
    search: Option<search::Search>,
    help_open: bool,
    pub(crate) conversion: conversion::ConversionWindow,
    pub(crate) names: names::NamesWindow,
    pub(crate) about: about::AboutWindow,
    pub(crate) pictures: pictures::PictureCache,
    /// Width / height of a picture when its resize started.
    pub(crate) resize_aspect: f32,
    /// Page point of the picture corner that stays put while resizing.
    pub(crate) resize_fixed: egui::Pos2,
    /// The text region whose width is being dragged.
    pub(crate) text_resize: Option<rich_text::TextResize>,
    /// The text region typed in and its height in the last frame.
    pub(crate) text_height: Option<(u64, f32)>,
    /// A text region that was wrapped at the margin, and its height before.
    pub(crate) text_wrapped: Option<(u64, f32)>,
    dark: bool,
    calc_time_ms: f64,
    /// The start window (New, Open, recent files) instead of the canvas.
    pub(crate) start_open: bool,
    /// A recalculation still running on its thread.
    pub(crate) calc_job: Option<busy::CalcJob>,
    /// A worksheet from a crash, to be offered.
    pub(crate) recovered: Option<crash::Recovered>,
    /// Slow work waiting for the loading look to be drawn first.
    pub(crate) deferred: Option<busy::Deferred>,
    /// How long each kind of slow work took last time (ms).
    pub(crate) slow_ms: HashMap<&'static str, f64>,
    /// Where the canvas was drawn last frame (greyed while loading); the
    /// suggestion list stays inside it, off the ribbon and the status bar.
    pub(crate) canvas_rect: Option<egui::Rect>,
    status: String,
}

impl VnomenApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        if let Some(state) = &cc.wgpu_render_state {
            crash::note_lost_card(state);
        }
        // VNOMEN_FPS=1: also say which graphics card draws the window
        if std::env::var_os("VNOMEN_FPS").is_some()
            && let Some(rs) = &cc.wgpu_render_state
        {
            let info = rs.adapter.get_info();
            eprintln!(
                "vnomen: drawing on {} ({:?}, {:?})",
                info.name, info.device_type, info.backend
            );
        }
        egui_extras::install_image_loaders(&cc.egui_ctx);
        cc.egui_ctx.set_visuals(egui::Visuals::light());
        cc.egui_ctx.all_styles_mut(|s| {
            s.spacing.button_padding = egui::vec2(6.0, 3.0);
            // notes under a setting or in a window (egui: 9)
            s.text_styles
                .insert(egui::TextStyle::Small, egui::FontId::proportional(11.5));
        });

        let prefs = files::Prefs::load();
        motion::set_mode(prefs.animation);
        let ws = welcome_sheet();
        let saved = files::Saved::of(&ws);
        let mut app = Self {
            file: None,
            saved,
            prefs: prefs.clone(),
            confirm: None,
            dialog: None,
            allow_close: false,
            error: None,
            last_export: None,
            prefs_changed: false,
            font_library: fonts::FontLibrary::start(&cc.egui_ctx),
            title: String::new(),
            ws,
            results: HashMap::new(),
            selected: None,
            group: Vec::new(),
            moving: Vec::new(),
            box_start: None,
            renaming: false,
            focus_next: None,
            edit_snapshot: None,
            snapshot_due: false,
            dirty: true,
            editing: None,
            editor: None,
            scroll_to: None,
            zoom_anim: None,
            page_min: egui::Pos2::ZERO,
            scroll_offset: egui::Vec2::ZERO,
            page_wider_than_view: false,
            page_right: 0.0,
            scroll_to_x: None,
            viewport: egui::Rect::NOTHING,
            view_width: 0.0,
            enter_ready: None,
            last_error_at: None,
            disk: None,
            conflict: None,
            autosave_due: None,
            autosave_path: None,
            last_overlap_at: None,
            flash: None,
            motion: motion::Motion::default(),
            caret_page: None,
            caret_screen: None,
            complete: Default::default(),
            pending_tabs: 0,
            scripted_mouse: Vec::new(),
            caret_goal: None,
            text_editor: None,
            text_fonts: Default::default(),
            recent_fonts: Vec::new(),
            page_setup: Default::default(),
            plot_options: Default::default(),
            tables: Default::default(),
            watch: Default::default(),
            print: Default::default(),
            printing: false,
            drag_total: egui::Vec2::ZERO,
            axis_lock: false,
            blank_at: None,
            blank_x: 0.0,
            region_clip: None,
            page_gaps: Vec::new(),
            pending_hop: None,
            frame_time: 0.0,
            last_zoom_wheel: f64::NEG_INFINITY,
            overlapping: Vec::new(),
            status_shown: (String::new(), 0.0),
            canvas_zoom: prefs.canvas_zoom,
            plot_wheel: false,
            plot_text: None,
            plot_pan: false,
            region_rects: HashMap::new(),
            bare_sizes: HashMap::new(),
            equals: HashMap::new(),
            drag_snapshot: None,
            caret_mark: None,
            shot: shot::ShotRequest::from_env(),
            undo: Vec::new(),
            redo: Vec::new(),
            ribbon: Ribbon::default(),
            auto_calc: true,
            backstage_open: false,
            file_page: backstage::Page::from_env(),
            search: None,
            help_open: false,
            conversion: Default::default(),
            names: Default::default(),
            about: Default::default(),
            pictures: Default::default(),
            relayout: true,
            fsa_heights: HashMap::new(),
            resize_aspect: 1.0,
            resize_fixed: egui::Pos2::ZERO,
            text_resize: None,
            text_height: None,
            text_wrapped: None,
            dark: prefs.dark,
            calc_time_ms: 0.0,
            start_open: true,
            calc_job: None,
            recovered: None,
            deferred: None,
            slow_ms: HashMap::new(),
            canvas_rect: None,
            status: "Ready".into(),
        };
        if app.dark {
            cc.egui_ctx.set_visuals(egui::Visuals::dark());
        }
        // Ctrl +/− zoom the page, not the whole window (egui would scale everything)
        cc.egui_ctx.options_mut(|o| o.zoom_with_keyboard = false);
        // the interface follows the Windows display scale, times the user's choice
        cc.egui_ctx.set_zoom_factor(prefs.ui_scale);
        // math font: the one chosen last time, else the built-in Libertinus Math
        let chosen = prefs
            .math_font
            .as_deref()
            .and_then(|name| app.font_library.load(name));
        if prefs.math_font.is_some() && chosen.is_none() {
            app.status = format!(
                "Font '{}' is not installed — using {}",
                prefs.math_font.as_deref().unwrap_or(""),
                fonts::BUILTIN
            );
            app.prefs.math_font = None;
        }
        math_render::set_math_italic(fonts::install(&cc.egui_ctx, chosen));
        math_render::set_natural(app.prefs.natural);
        // `vnomen sheet.vnomen` (also how Windows opens a double-clicked file)
        if let Some(path) = std::env::args_os().nth(1).filter(|_| app.shot.is_none()) {
            app.open_path(std::path::Path::new(&path));
        }
        if let Some(path) = std::env::var_os("VNOMEN_OPEN").filter(|_| app.shot.is_some()) {
            app.open_path(std::path::Path::new(&path));
        }
        if app.shot.is_none() || std::env::var_os("VNOMEN_PREFS").is_some() {
            app.introduce();
            app.look_for_recovered();
        }
        // screenshots show the worksheet, unless VNOMEN_START=1 asks for the start window
        if app.shot.is_some() && std::env::var_os("VNOMEN_START").is_none() {
            app.start_open = false;
        }
        // screenshots of the find bar: VNOMEN_FIND=query
        if app.shot.is_some()
            && let Ok(q) = std::env::var("VNOMEN_FIND")
        {
            app.search = Some(search::Search {
                query: q,
                ..Default::default()
            });
        }
        if app.shot.is_some() && std::env::var("VNOMEN_TAB").is_ok_and(|t| t == "file") {
            app.backstage_open = true;
        }
        app.recalculate();
        if let Some(shot) = &app.shot {
            cc.egui_ctx.set_zoom_factor(shot.zoom);
            app.canvas_zoom = shot.canvas_zoom;
            app.prefs.natural = std::env::var_os("VNOMEN_NATURAL").is_some();
            app.prefs.grid = std::env::var_os("VNOMEN_NOGRID").is_none();
            app.prefs.page_view = std::env::var_os("VNOMEN_PAGES").is_some();
            if std::env::var_os("VNOMEN_PRINT").is_some()
                || std::env::var_os("VNOMEN_PDF").is_some()
            {
                app.print.open = true;
                app.print.save_requested = std::env::var_os("VNOMEN_PDF").is_some();
                if let Ok(m) = std::env::var("VNOMEN_PRINT") {
                    app.print.settings.mode = match m.as_str() {
                        "multiple" => print::Mode::Multiple,
                        "booklet" => print::Mode::Booklet,
                        "poster" => print::Mode::Poster,
                        _ => print::Mode::Size,
                    };
                }
            }
            math_render::set_natural(app.prefs.natural);
            app.scroll_to = shot.scroll;
            if let Some(tab) = shot.tab {
                app.ribbon.tab = tab;
            }
            if std::env::var("VNOMEN_EDIT").is_ok_and(|v| v == "plot") {
                let first = app.ws.evaluation_order().into_iter().find(|id| {
                    app.ws
                        .regions
                        .iter()
                        .any(|r| r.id == *id && matches!(r.kind, engine::RegionKind::Plot(_)))
                });
                if let Some(id) = first {
                    app.insert_plot_edit_for_shot(id);
                }
            } else if shot.edit_first {
                let first = app.ws.evaluation_order().into_iter().find(|id| {
                    app.ws
                        .regions
                        .iter()
                        .any(|r| r.id == *id && matches!(r.kind, engine::RegionKind::Math { .. }))
                });
                if let Some(id) = first {
                    app.start_editing(&cc.egui_ctx, id, None);
                }
            }
        }
        app
    }

    /// Save the current worksheet so the next change can be undone.
    /// While a region is being edited, what was typed so far becomes a step of
    /// its own first, so that the steps stay in order.
    pub(crate) fn push_undo(&mut self, before: Worksheet) {
        if let Some(typed) = self.edit_snapshot.take() {
            if canvas::regions_differ(&typed, &before) {
                self.record_undo(typed);
            }
            self.snapshot_due = true;
        }
        self.record_undo(before);
    }

    fn record_undo(&mut self, mut before: Worksheet) {
        // an empty region being typed in is not worth coming back to
        before.regions.retain(|r| !canvas::is_blank(&r.kind));
        self.end_quick_changes();
        self.undo.push(before);
        if self.undo.len() > UNDO_LIMIT {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    /// The next change of a setting is an undo step of its own, however soon it comes.
    pub(crate) fn end_quick_changes(&mut self) {
        self.page_setup.changed_at = None;
        self.plot_options.changed_at = None;
    }

    fn undo(&mut self) {
        if let Some(prev) = self.undo.pop() {
            self.redo.push(std::mem::replace(&mut self.ws, prev));
            self.after_history_jump();
        }
    }

    fn redo(&mut self) {
        if let Some(next) = self.redo.pop() {
            self.undo.push(std::mem::replace(&mut self.ws, next));
            self.after_history_jump();
        }
    }

    fn after_history_jump(&mut self) {
        self.end_quick_changes();
        self.fsa_heights.clear();
        self.tables.cell = None;
        self.edit_snapshot = None;
        self.editing = None;
        self.editor = None;
        if self
            .selected
            .is_some_and(|id| !self.ws.regions.iter().any(|r| r.id == id))
        {
            self.selected = None;
        }
        let ws = &self.ws;
        self.group
            .retain(|id| ws.regions.iter().any(|r| r.id == *id));
        self.dirty = true;
    }

    fn zoom_by(&mut self, up: bool) {
        let from = self.zoom_anim.map_or(self.canvas_zoom, |a| a.target);
        self.ease_zoom(zoom_step(zoom_percent(from), up) as f32 / 100.0);
    }

    /// Zoom to `z` about the middle of the view.
    fn ease_zoom(&mut self, z: f32) {
        let z = z.clamp(ZOOM_MIN, ZOOM_MAX);
        if !self.viewport.is_positive() || self.backstage_open {
            self.set_canvas_zoom(z);
        } else if z != self.canvas_zoom || self.zoom_anim.is_some() {
            self.zoom_anim = Some(canvas::ZoomAnim {
                target: z,
                shown: self.zoom_anim.map_or(self.canvas_zoom, |a| a.shown),
                anchor: self.viewport.center(),
            });
        }
    }

    /// The end of a frame: what has gone since the last one fades out.
    fn motion_end(&mut self, ctx: &egui::Context) {
        let selection = self.selection();
        let ids: std::collections::HashSet<u64> = self.ws.regions.iter().map(|r| r.id).collect();
        self.motion
            .end_frame(ctx, self.page_min, &selection, |id| ids.contains(&id));
        if self.zoom_anim.is_some() {
            ctx.request_repaint();
        }
    }

    /// Set the page zoom (clamped to 50–150 %, whole percent) and remember it.
    /// The status line: a message for a few seconds after it is set, otherwise
    /// what is going on now (editing, the selection), worked out every frame.
    fn status_text(&mut self, ctx: &egui::Context) -> String {
        const SHOW_FOR: f64 = 4.0;
        let now = ctx.input(|i| i.time);
        if self.status_shown.0 != self.status {
            self.status_shown = (self.status.clone(), now);
        }
        let age = now - self.status_shown.1;
        if age < SHOW_FOR && !self.status.is_empty() {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(SHOW_FOR - age));
            return self.status.clone();
        }
        let n = self.selection().len();
        if self.editing.is_some() && self.editing == self.tables.cell.map(|c| c.region) {
            "Table cell — text, or a formula: =M_u = kN*m. Tab next cell, Enter down, Esc to finish"
                .into()
        } else if self.editing.is_some() {
            "Editing — Enter for a new region below, Esc to finish".into()
        } else if n > 1 {
            format!(
                "{n} regions selected — drag one to move them all, Alt + drag to copy, Delete to remove"
            )
        } else if n == 1 {
            "1 region selected — Delete to remove, Alt + drag to copy".into()
        } else {
            "Ready".into()
        }
    }

    pub(crate) fn set_canvas_zoom(&mut self, z: f32) {
        self.zoom_anim = None;
        let z = ((z * 100.0).round() / 100.0).clamp(ZOOM_MIN, ZOOM_MAX);
        if z != self.canvas_zoom {
            self.canvas_zoom = z;
            self.prefs.canvas_zoom = z;
            self.prefs_changed = true;
        }
    }

    /// Bottom-right page zoom: − [slider 50–150 %] + and the percentage
    /// (click it for 100 %). Laid out right to left.
    fn zoom_control(&self, ui: &mut egui::Ui) -> Option<Action> {
        let mut action = None;
        let pct = format!("{:.0} %", self.canvas_zoom * 100.0);
        let label = ui
            .add_sized([42.0, 18.0], egui::Button::new(pct).frame(false))
            .on_hover_text(keys("Page zoom — click for 100 % (Ctrl + 0)"));
        if label.clicked() {
            action = Some(Action::ZoomReset);
        }
        let step = |ui: &mut egui::Ui, text: &str, enabled: bool, tip: &str| {
            ui.add_enabled(
                enabled,
                egui::Button::new(egui::RichText::new(text).size(15.0).strong())
                    .min_size(egui::vec2(22.0, 18.0)),
            )
            .on_hover_text(keys(tip))
            .clicked()
        };
        if step(
            ui,
            "+",
            self.canvas_zoom < ZOOM_MAX - 1e-3,
            "Zoom in 10 % (Ctrl + Plus)",
        ) {
            action = Some(Action::ZoomIn);
        }
        // Whole percents, and only the user's own drag/click/keys count as a change:
        // egui re-rounds an off-step value (60.0000038 %, or 67 % after Ctrl+wheel)
        // every frame and reports that as "changed", which used to undo the + click.
        let current = zoom_percent(self.canvas_zoom);
        let mut pct = current;
        ui.spacing_mut().slider_width = 110.0;
        let range = zoom_percent(ZOOM_MIN)..=zoom_percent(ZOOM_MAX);
        let slider = egui::Slider::new(&mut pct, range)
            .step_by(10.0)
            .show_value(false);
        let resp = ui
            .add(slider)
            .on_hover_text(keys("Page zoom, 50–150 % (Ctrl + mouse wheel)"));
        let by_user = resp.dragged() || resp.clicked() || resp.has_focus();
        if by_user && pct != current && action.is_none() {
            action = Some(Action::SetZoom(pct as f32 / 100.0));
        }
        if step(
            ui,
            "−",
            self.canvas_zoom > ZOOM_MIN + 1e-3,
            "Zoom out 10 % (Ctrl + Minus)",
        ) && action.is_none()
        {
            action = Some(Action::ZoomOut);
        }
        action
    }

    fn results_as_text(&self) -> String {
        let mut out = String::new();
        for id in self.ws.evaluation_order() {
            if let Some(r) = self.results.get(&id) {
                match r.kind {
                    ResultKind::Eval
                    | ResultKind::Symbolic
                    | ResultKind::Define
                    | ResultKind::Function => {
                        out += &format!("{}\n", r.text.as_deref().unwrap_or(r.input.trim()));
                    }
                    ResultKind::Error => {
                        let msg = r.error.as_ref().map(|e| e.message.as_str()).unwrap_or("");
                        out += &format!("{}   ⚠ {msg}\n", r.input.trim());
                    }
                    ResultKind::Plot | ResultKind::Table | ResultKind::Include => {
                        out += &format!("{}\n", r.text.as_deref().unwrap_or(""));
                    }
                    ResultKind::Empty => {}
                }
            }
        }
        out
    }

    fn apply(&mut self, ctx: &egui::Context, action: Action) {
        match action {
            Action::ToggleBackstage => self.backstage_open = !self.backstage_open,
            Action::New => self.request(ctx, files::Pending::New),
            Action::NewFrom(t) => self.request_template(ctx, t),
            Action::SaveAsTemplate => self.save_as_template(),
            Action::Open => self.request(ctx, files::Pending::Open(None)),
            Action::OpenRecent(path) => self.request(ctx, files::Pending::Open(Some(path))),
            Action::Save => {
                self.save(false);
            }
            Action::SaveAs => {
                self.save(true);
            }
            Action::ExportHtml => self.export_html(),
            Action::ExportDocx => self.export_docx(ctx),
            Action::ConversionTable => self.conversion.open = !self.conversion.open,
            Action::NamesWindow => self.names.toggle(),
            Action::About => self.about.open = !self.about.open,
            Action::FixUnits => self.apply_fixes(),
            Action::TogglePageView => {
                self.prefs.page_view = !self.prefs.page_view;
                self.prefs.save();
                self.status = if self.prefs.page_view {
                    "Page view: regions are kept inside the margins of each sheet (paper and margins: Page tab)".into()
                } else {
                    "Endless page".into()
                };
                if !self.prefs.page_view {
                    self.undo_page_gaps();
                }
            }
            Action::ToggleSections => {
                self.prefs.show_sections = !self.prefs.show_sections;
                self.prefs.save();
                self.status = if self.prefs.show_sections {
                    "Sections shown".into()
                } else {
                    "Sections hidden — folded sections are marked \"contains hidden item(s)\""
                        .into()
                };
            }
            Action::ToggleFsaAll => {
                let calc = self.calculation_regions();
                let all = !calc.is_empty()
                    && self
                        .ws
                        .regions
                        .iter()
                        .filter(|r| calc.contains(&r.id))
                        .all(|r| r.fsa);
                self.set_fsa(&calc, !all);
            }
            Action::SetReport(r) => self.set_report(ctx, *r),
            Action::SetPage(p) => self.set_page(ctx, p),
            Action::Align(how) => self.align_selection(how),
            Action::Table(change) => self.table_command(change),
            Action::HeaderMargins => self.make_room_for_header(ctx),
            Action::PageSetup => self.page_setup.open = !self.page_setup.open,
            Action::Print => {
                self.backstage_open = false;
                self.open_print();
            }
            Action::ToggleGrid => {
                self.prefs.grid = !self.prefs.grid;
                self.prefs.save();
            }
            Action::ToggleNatural => {
                self.prefs.natural = !self.prefs.natural;
                math_render::set_natural(self.prefs.natural);
                self.prefs.save();
            }
            Action::ToggleStrictNames => {
                self.prefs.strict_names = !self.prefs.strict_names;
                self.prefs.save();
                self.dirty = true;
            }
            Action::Text(cmd) => {
                // a ribbon control may hold the keyboard focus: give it back to the text
                ctx.memory_mut(|m| {
                    if let Some(f) = m.focused() {
                        m.surrender_focus(f);
                    }
                });
                self.text_command(cmd);
            }
            Action::MathFont(name) => {
                let data = match &name {
                    Some(n) => match self.font_library.load(n) {
                        Some(d) => Some(d),
                        None => {
                            self.error = Some(dialogs::Problem::new(
                                "The math font was not changed",
                                format!("Could not load the font '{n}'"),
                            ));
                            return;
                        }
                    },
                    None => None,
                };
                math_render::set_math_italic(fonts::install(ctx, data));
                self.status = format!("Math font: {}", name.as_deref().unwrap_or(fonts::BUILTIN));
                self.prefs.math_font = name;
                self.prefs.save();
            }
            Action::Decimals(n) => {
                self.page_undo(ctx);
                self.ws.format.decimals = n;
                self.prefs.format.decimals = n;
                self.prefs.save();
                self.dirty = true;
            }
            Action::UnitSystem(u) => {
                self.page_undo(ctx);
                self.ws.format.units = u;
                self.prefs.format.units = u;
                self.prefs.save();
                self.dirty = true;
            }
            Action::Undo => {
                self.stop_editing();
                self.prune_empty(None);
                self.undo();
            }
            Action::Redo => {
                self.stop_editing();
                self.prune_empty(None);
                self.redo();
            }
            Action::Delete => self.delete_selection(),
            Action::SelectAll => self.select_all_regions(),
            Action::InsertPictureFile => self.insert_picture_dialog(),
            Action::PastePicture => self.run_slow(
                "paste-picture",
                "Pasting the picture…",
                |app, _| app.paste_picture(),
                ctx,
            ),
            Action::Recalculate => {
                self.recalculate();
                if self.calc_job.is_none() {
                    self.status = format!("Recalculated in {:.2} ms", self.calc_time_ms);
                }
            }
            Action::ToggleAutoCalc => self.auto_calc = !self.auto_calc,
            Action::CopyResults => {
                ctx.copy_text(self.results_as_text());
                self.status = "Results copied to the clipboard".into();
            }
            Action::AddMath => self.add_region_after_selected(false),
            Action::AddText => self.add_region_after_selected(true),
            Action::Insert { text, cursor_back } => self.insert_at_cursor(ctx, &text, cursor_back),
            Action::InsertMatrix { rows, cols } => self.insert_matrix(ctx, rows, cols),
            Action::MatrixEdit { row, add } => {
                let done = self.editor.as_mut().is_some_and(|e| {
                    if add {
                        e.matrix_add(row)
                    } else {
                        e.matrix_remove(row)
                    }
                });
                if done {
                    self.sync_editor();
                } else {
                    self.status = "Click inside a matrix first".into();
                }
            }
            Action::InsertPlot(form) => self.insert_plot(form),
            Action::PlotForm(form) => {
                self.plot_change(|s| s.set_form(form));
            }
            Action::PlotPart(part) => {
                self.plot_change(|s| part.toggle(&mut s.surface));
            }
            Action::InsertInclude => self.insert_include(),
            Action::InsertTable => self.insert_table(),
            Action::PlotZoom(f) => {
                if !self.plot_zoom(f) {
                    self.status = "Select a plot first".into();
                }
            }
            Action::PlotFit => {
                if !self.plot_change(engine::PlotSpec::fit) {
                    self.status = "Select a plot first".into();
                }
            }
            Action::PlotReset => {
                if !self.plot_change(|s| {
                    let x = if s.x_log {
                        (0.1, 1000.0)
                    } else {
                        (-10.0, 10.0)
                    };
                    (s.x_min, s.x_max) = x;
                    if !s.form.is_curve() {
                        (s.y_min, s.y_max) = (Some(x.0), Some(x.1));
                    }
                    s.fit();
                }) {
                    self.status = "Select a plot first".into();
                }
            }
            Action::PlotToggle { grid } => {
                if !self.plot_change(|s| {
                    if grid {
                        s.grid = !s.grid
                    } else {
                        s.legend = !s.legend
                    }
                }) {
                    self.status = "Select a plot first".into();
                }
            }
            Action::PlotFont(title, change) => {
                self.plot_change(|s| {
                    change.apply(if title {
                        &mut s.title_font
                    } else {
                        &mut s.number_font
                    })
                });
            }
            Action::PlotOptions => self.plot_options.open = !self.plot_options.open,
            Action::PlotCopy => self.copy_plot_picture(),
            Action::PlotStyle(k, style) => {
                if !self.plot_change(|s| s.set_style(k, style)) {
                    self.status = "Select a plot first".into();
                }
            }
            Action::InsertUnit(unit) => {
                let needs_mul = self.editor.as_ref().is_some_and(|e| e.after_operand());
                let text = if needs_mul { format!("*{unit}") } else { unit };
                self.insert_at_cursor(ctx, &text, 0);
            }
            Action::ZoomIn => self.zoom_by(true),
            Action::ZoomOut => self.zoom_by(false),
            Action::ZoomReset => self.ease_zoom(1.0),
            Action::SetZoom(z) => self.set_canvas_zoom(z),
            Action::UiScale(s) => {
                ctx.set_zoom_factor(s);
                self.prefs.ui_scale = s;
                self.prefs.save();
            }
            Action::ToggleTheme => {
                self.dark = !self.dark;
                self.prefs.dark = self.dark;
                self.prefs.save();
                ctx.set_visuals(if self.dark {
                    egui::Visuals::dark()
                } else {
                    egui::Visuals::light()
                });
            }
            Action::ToggleHelp => self.help_open = !self.help_open,
            Action::OpenGuide(chapter) => {
                self.status = match crate::print::open_guide(chapter) {
                    Ok(()) => "Opened the user guide in your browser".into(),
                    Err(e) => format!("Could not open the user guide: {e}"),
                };
            }
            Action::Find => {
                self.backstage_open = false;
                self.open_search();
            }
        }
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) -> Option<Action> {
        let typing = ctx.memory(|m| m.focused().is_some());
        let math_editing = self.editor.is_some();
        ctx.input_mut(|i| {
            let mut sc = |m, k| i.consume_shortcut(&KeyboardShortcut::new(m, k));
            if sc(Modifiers::NONE, Key::F9) {
                return Some(Action::Recalculate);
            }
            if sc(Modifiers::NONE, Key::F3) {
                return Some(Action::NamesWindow);
            }
            if sc(Modifiers::SHIFT, Key::F1) {
                return Some(Action::ToggleHelp);
            }
            if sc(Modifiers::NONE, Key::F1) {
                return Some(Action::OpenGuide(None));
            }
            if !typing && sc(Modifiers::COMMAND, Key::Period) {
                return Some(Action::Insert {
                    text: "→".into(),
                    cursor_back: 0,
                });
            }
            if sc(Modifiers::COMMAND | Modifiers::SHIFT, Key::S) {
                return Some(Action::SaveAs);
            }
            if sc(Modifiers::COMMAND, Key::S) {
                return Some(Action::Save);
            }
            if sc(Modifiers::COMMAND, Key::P) {
                return Some(Action::Print);
            }
            if sc(Modifiers::COMMAND, Key::F) {
                return Some(Action::Find);
            }
            if sc(Modifiers::COMMAND, Key::O) {
                return Some(Action::Open);
            }
            if sc(Modifiers::COMMAND, Key::N) {
                return Some(Action::New);
            }
            if !typing && sc(Modifiers::COMMAND, Key::G) {
                return Some(Action::InsertPlot(engine::PlotForm::Curve));
            }
            if !typing && sc(Modifiers::COMMAND, Key::T) {
                return Some(Action::InsertTable);
            }
            if !typing && sc(Modifiers::COMMAND, Key::M) {
                return Some(Action::InsertMatrix { rows: 2, cols: 2 });
            }
            if sc(Modifiers::COMMAND, Key::Plus) || sc(Modifiers::COMMAND, Key::Equals) {
                return Some(Action::ZoomIn);
            }
            if sc(Modifiers::COMMAND, Key::Minus) {
                return Some(Action::ZoomOut);
            }
            if sc(Modifiers::COMMAND, Key::Num0) {
                return Some(Action::ZoomReset);
            }
            // While typing, the text box handles its own undo/redo/delete.
            if !typing {
                if sc(Modifiers::COMMAND, Key::Z) {
                    return Some(Action::Undo);
                }
                if sc(Modifiers::COMMAND, Key::Y)
                    || sc(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z)
                {
                    return Some(Action::Redo);
                }
                // the Delete key of a Mac is Backspace to egui
                if !math_editing
                    && (sc(Modifiers::NONE, Key::Delete)
                        || (cfg!(target_os = "macos") && sc(Modifiers::NONE, Key::Backspace)))
                {
                    return Some(Action::Delete);
                }
                if !math_editing && self.text_editor.is_none() && sc(Modifiers::COMMAND, Key::A) {
                    return Some(Action::SelectAll);
                }
            }
            None
        })
    }

    // the File window is in backstage.rs
}

impl eframe::App for VnomenApp {
    /// Leaving: hand what was copied to the desktop.
    fn on_exit(&mut self) {
        clipboard::release();
    }

    /// Tab while typing math belongs to the math editor (insert a suggestion,
    /// or leave the slot), not to egui, which would move the keyboard focus
    /// to the ribbon. Taken out here, before egui handles focus.
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        if self.shot.is_some() {
            // the real mouse may be over the hidden window: only the script counts
            raw_input.events.retain(|e| {
                !matches!(
                    e,
                    egui::Event::PointerMoved(_)
                        | egui::Event::MouseMoved(_)
                        | egui::Event::MouseWheel { .. }
                )
            });
        }
        raw_input.events.append(&mut self.scripted_mouse);
        if self.editor.is_none() || self.dialog.is_some() || ctx.memory(|m| m.focused().is_some()) {
            return;
        }
        raw_input.events.retain(|e| match e {
            egui::Event::Key {
                key: egui::Key::Tab,
                pressed,
                modifiers,
                ..
            } if !modifiers.command && !modifiers.alt => {
                if *pressed {
                    self.pending_tabs += 1;
                }
                false
            }
            _ => true,
        });
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        frame_rate_log();
        // a crash while drawing: say where the worksheet went (the hook has saved it)
        let ran =
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.frame_ui(ui, frame)));
        if ran.is_err() {
            crash::tell();
        }
    }
}

/// `VNOMEN_FPS=1`: print the frames drawn each second to stderr, to check
/// that an idle window draws nothing and the start page only what it needs.
fn frame_rate_log() {
    use std::sync::Mutex;
    use std::time::Instant;
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    static COUNT: Mutex<Option<(Instant, u32)>> = Mutex::new(None);
    if !*ON.get_or_init(|| std::env::var_os("VNOMEN_FPS").is_some()) {
        return;
    }
    let mut c = COUNT.lock().unwrap_or_else(|e| e.into_inner());
    let (since, n) = c.get_or_insert((Instant::now(), 0));
    *n += 1;
    if since.elapsed().as_secs_f32() >= 1.0 {
        // not eprintln!, which panics when the terminal is gone
        use std::io::Write as _;
        let _ = writeln!(std::io::stderr(), "vnomen: {n} frames/s");
        *c = Some((Instant::now(), 0));
    }
}

impl VnomenApp {
    fn frame_ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        palette::set_dark(ctx.global_style().visuals.dark_mode);
        let mut visuals = ctx.global_style().visuals.clone();
        if palette::apply(&mut visuals) {
            ctx.global_style_mut(|s| s.visuals = visuals);
        }
        motion::begin_frame(&ctx);
        self.autosave_tick(&ctx);
        self.frame_time = ctx.input(|i| i.time);
        crash::test(ui, self.frame_time, frame);
        let mut scripted = Vec::new();
        for step in self
            .shot
            .as_mut()
            .map(|s| s.take_steps())
            .unwrap_or_default()
        {
            match step {
                shot::Step::Events(events) => {
                    // the mouse goes in before egui reads the input (next frame)
                    let (mouse, keys): (Vec<_>, Vec<_>) = events.into_iter().partition(|e| {
                        matches!(
                            e,
                            egui::Event::PointerMoved(_)
                                | egui::Event::PointerButton { .. }
                                | egui::Event::MouseWheel { .. }
                                | egui::Event::ModifiersChanged(_)
                        )
                    });
                    self.scripted_mouse.extend(mouse);
                    ctx.input_mut(|i| i.events.extend(keys));
                }
                shot::Step::NewRegion(x, y) => self.new_region_at(x, y, false),
                shot::Step::Action(name) => scripted.extend(script_action(&name)),
            }
        }
        let keys_held = self.hold_keys(&ctx);
        self.print_frame(&ctx);
        self.busy_tick(&ctx);
        self.dropped_worksheet(&ctx);
        #[cfg(target_os = "macos")]
        self.mac_requests(&ctx);
        if self.start_open {
            // nothing to lose yet: New and Open go ahead without asking to save
            match self.start_ui(ui) {
                Some(Action::New) => self.proceed(&ctx, files::Pending::New),
                Some(Action::NewFrom(t)) => self.proceed(&ctx, files::Pending::NewFrom(t)),
                Some(Action::Open) => self.proceed(&ctx, files::Pending::Open(None)),
                Some(Action::OpenRecent(path)) => {
                    self.proceed(&ctx, files::Pending::Open(Some(path)))
                }
                _ => {}
            }
            self.handle_close(&ctx);
            dialogs::give_keys_back(&ctx, keys_held);
            self.dialogs_ui(&ctx);
            self.update_title(&ctx);
            self.motion_end(&ctx);
            if let Some(shot) = &mut self.shot {
                shot.tick(&ctx);
            }
            return;
        }
        // Esc ends the first of these; a window beside the page closes only after them
        let esc_taken = self.backstage_open
            || self.search.is_some()
            || self.editor.is_some()
            || self.text_editor.is_some()
            || self.editing.is_some()
            || self.enter_ready.is_some();
        self.editor_keyboard(&ctx);
        self.text_keyboard(&ctx);
        let mut actions: Vec<Action> = self.handle_shortcuts(&ctx).into_iter().collect();
        actions.extend(scripted);

        egui::Panel::top("ribbon")
            .frame(
                egui::Frame::side_top_panel(ui.style()).inner_margin(egui::Margin::symmetric(8, 6)),
            )
            .show(ui, |ui| {
                let rc = RibbonContext {
                    can_undo: !self.undo.is_empty()
                        || self
                            .edit_snapshot
                            .as_ref()
                            .is_some_and(|typed| canvas::regions_differ(typed, &self.ws)),
                    can_redo: !self.redo.is_empty(),
                    has_selection: self.selected.is_some() || !self.group.is_empty(),
                    auto_calc: self.auto_calc,
                    backstage_open: self.backstage_open,
                    help_open: self.help_open,
                    ui_scale: ctx.zoom_factor(),
                    os_scale: ctx.native_pixels_per_point().unwrap_or(1.0),
                    math_font: self
                        .prefs
                        .math_font
                        .clone()
                        .unwrap_or_else(|| fonts::BUILTIN.to_string()),
                    grid: self.prefs.grid,
                    natural: self.prefs.natural,
                    page_view: self.prefs.page_view,
                    page: self.ws.page,
                    table: self.table_context(),
                    to_align: self.to_align(),
                    report: self.ws.report.clone(),
                    header_tight: self.header_is_tight(),
                    show_sections: self.prefs.show_sections,
                    fsa: {
                        let calc = self.calculation_regions();
                        let on = self
                            .ws
                            .regions
                            .iter()
                            .filter(|r| r.fsa && calc.contains(&r.id))
                            .count();
                        (on, calc.len())
                    },
                    font_names: self.font_library.names(),
                    text: self.text_state(),
                    recent_fonts: self.document_fonts(),
                    plot_selected: self.selected.is_some_and(|id| {
                        self.ws
                            .regions
                            .iter()
                            .any(|r| r.id == id && matches!(r.kind, engine::RegionKind::Plot(_)))
                    }),
                    plot_form: self.plot_form(),
                    plot_fonts: self.plot_fonts(),
                    plot_traces: self
                        .selected
                        .and_then(|id| self.ws.regions.iter().find(|r| r.id == id))
                        .and_then(|r| match &r.kind {
                            engine::RegionKind::Plot(s) => Some(
                                s.traces
                                    .iter()
                                    .enumerate()
                                    .map(|(k, t)| (t.clone(), s.style(k)))
                                    .collect(),
                            ),
                            _ => None,
                        })
                        .unwrap_or_default(),
                };
                actions.extend(self.ribbon.show(ui, &rc));
            });

        egui::Panel::bottom("status").show(ui, |ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                // the zoom first: the rest gets the room that is left, and never lies under it
                actions.extend(self.zoom_control(ui));
                let paged = self.prefs.page_view;
                let view = egui::Button::new("Page view").selected(paged).frame_when_inactive(paged);
                let tip = if paged {
                    "Sheets of paper. Click for one endless page"
                } else {
                    "One endless page. Click to show sheets of paper"
                };
                if ui.add(view).on_hover_text(tip).clicked() {
                    actions.push(Action::TogglePageView);
                }
                ui.separator();
                if !self.auto_calc {
                    ui.colored_label(ui.visuals().warn_fg_color, "Manual calculation (F9)");
                }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.set_clip_rect(ui.clip_rect().intersect(ui.max_rect()));
                let errors = self.results.values().filter(|r| r.kind == ResultKind::Error).count();
                // a fixed slot, so the buttons after it stay put while the message changes
                let loading = self.busy();
                let msg = loading.clone().unwrap_or_else(|| self.status_text(ui.ctx()));
                let h = ui.spacing().interact_size.y;
                // narrower in a narrow window, where the counts matter more
                let slot = (ui.available_width() - 440.0).clamp(60.0, 360.0);
                ui.allocate_ui_with_layout(egui::vec2(slot, h), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.set_min_width(slot);
                    if loading.is_some() {
                        // what is loading, and a bar that only shows it is busy
                        busy::loading_bar(ui);
                        ui.add_space(4.0);
                        if self.can_stop()
                            && ui.small_button("Stop").on_hover_text("Stop calculating (Esc). What is done stays.").clicked()
                        {
                            self.stop_calculation();
                        }
                    }
                    ui.multiply_opacity(motion::appear(ui.ctx(), "status", &msg, motion::FAST));
                    ui.add(egui::Label::new(msg.clone()).truncate()).on_hover_text(msg);
                });
                ui.separator();
                ui.label(dialogs::count(self.ws.regions.len(), "region"));
                if !self.overlapping.is_empty() {
                    ui.separator();
                    let n = self.overlapping.len();
                    if status_link(ui, if n == 1 { "1 region overlaps".into() } else { format!("{n} regions overlap") }, ui.visuals().warn_fg_color)
                        .on_hover_text("Go to the next overlapping region (top to bottom; click again for the one after). They are outlined in orange.")
                        .clicked()
                    {
                        self.goto_next_overlap();
                    }
                }
                let beyond = self.beyond_page().len();
                if beyond > 0 {
                    ui.separator();
                    if status_link(ui, format!("{} right of the page", dialogs::count(beyond, "region")), ui.visuals().warn_fg_color)
                        .on_hover_text("These do not fit on paper. Click to select them and go there.")
                        .clicked()
                    {
                        self.select_beyond();
                    }
                }
                ui.separator();
                if errors > 0 {
                    let text = format!("{errors} error{}", if errors == 1 { "" } else { "s" });
                    if status_link(ui, text, ui.visuals().error_fg_color)
                        .on_hover_text("Go to the next error (top to bottom; click again for the one after)")
                        .clicked()
                    {
                        self.goto_next_error();
                    }
                    // a unit on its own (`A =`), from a worksheet made before 0.2.0
                    let fixable = self.fixable_count();
                    if fixable > 0 {
                        ui.separator();
                        let text = format!("Fix {fixable} unit{} shown alone", if fixable == 1 { "" } else { "s" });
                        if status_link(ui, text, ui.visuals().warn_fg_color)
                            .on_hover_text(keys(
                                "Since vNomen 0.2.0, a region such as A = asks for a variable A, so a unit on its own \
                                 is \"not defined\". Click to write these regions as 1 A =, which shows the unit. \
                                 Ctrl+Z undoes it.",
                            ))
                            .clicked()
                        {
                            actions.push(Action::FixUnits);
                        }
                    }
                } else {
                    ui.label("no errors");
                }
                let (checks, failed) = self
                    .results
                    .values()
                    .fold((0, 0), |(n, f), r| (n + r.checks(), f + r.failed_checks()));
                if failed > 0 {
                    ui.separator();
                    let text = format!("{failed} check{} failed", if failed == 1 { "" } else { "s" });
                    if status_link(ui, text, palette::verdict(false))
                        .on_hover_text("Go to the next check that is NOT OK (top to bottom; click again for the one after)")
                        .clicked()
                    {
                        self.goto_next_failed_check();
                    }
                } else if checks > 0 {
                    ui.separator();
                    ui.colored_label(
                        palette::verdict(true),
                        if checks == 1 { "1 check OK".to_string() } else { format!("all {checks} checks OK") },
                    );
                }
                // the least important: left out rather than cut in half
                if ui.available_width() > 120.0 {
                    ui.separator();
                    if self.calc_job.is_some() {
                        ui.label("calc …");
                    } else {
                        ui.label(format!("calc {:.2} ms", self.calc_time_ms));
                    }
                }
                });
            });
        });

        egui::Panel::right("help")
            .default_size(380.0)
            .size_range(300.0..=600.0)
            .show_collapsible(ui, &mut self.help_open, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink(false)
                    .show(ui, canvas::help_ui);
            });

        let panel = egui::CentralPanel::default().show(ui, |ui| {
            if self.backstage_open {
                actions.extend(self.backstage_ui(ui));
            } else {
                self.page_ui(ui);
            }
        });
        self.canvas_rect = (!self.backstage_open).then_some(panel.response.rect);
        if let Some(rect) = self.canvas_rect {
            self.busy_overlay(&ctx, rect, panel.response.layer_id);
        }
        self.search_ui(&ctx);

        actions.extend(self.conversion_window(&ctx));
        actions.extend(self.names_window(&ctx));
        self.plot_options_window(&ctx);
        self.completion_popup(&ctx);
        self.close_tool_window(&ctx, esc_taken);
        dialogs::give_keys_back(&ctx, keys_held);
        self.about_window(&ctx);
        self.print_dialog(&ctx);
        self.page_setup_window(&ctx); // over the print dialog, which opens it
        for a in actions {
            self.apply(&ctx, a);
        }
        if self.prefs_changed && !ctx.input(|i| i.pointer.any_down()) {
            self.prefs.save();
            self.prefs_changed = false;
        }
        self.handle_close(&ctx);
        self.dialogs_ui(&ctx);
        self.update_title(&ctx);
        self.watch_includes(&ctx);
        if self.dirty && self.auto_calc {
            self.recalculate();
        }
        crash::keep(self.modified().then_some((&self.ws, self.file.as_deref())));
        self.motion_end(&ctx);
        if let Some(shot) = &mut self.shot {
            // debug: VNOMEN_RECTS=out.json writes each region's box on the page (id → [x0, y0, x1, y1])
            if let Some(path) = std::env::var_os("VNOMEN_RECTS") {
                let boxes: std::collections::BTreeMap<u64, [f32; 4]> = self
                    .region_rects
                    .iter()
                    .map(|(id, r)| (*id, [r.min.x, r.min.y, r.max.x, r.max.y]))
                    .collect();
                let _ = std::fs::write(path, serde_json::to_string(&boxes).unwrap_or_default());
            }
            // debug: VNOMEN_STATUS=out.txt writes the last message of the status bar
            if let Some(path) = std::env::var_os("VNOMEN_STATUS") {
                let _ = std::fs::write(path, &self.status);
            }
            // debug: VNOMEN_SHEET=out.vnomen saves the worksheet as it is now
            if let Some(path) = std::env::var_os("VNOMEN_SHEET") {
                let _ = std::fs::write(path, engine::document::to_json(&self.ws));
            }
            shot.tick(&ctx);
        }
    }
}

/// Ribbon commands a recording script can run (`{!name}`, see shot.rs).
fn script_action(name: &str) -> Option<Action> {
    Some(match name {
        "fsa" => Action::ToggleFsaAll,
        "plot" => Action::InsertPlot(engine::PlotForm::Curve),
        "surface" => Action::InsertPlot(engine::PlotForm::Surface),
        "contour" => Action::InsertPlot(engine::PlotForm::Contour),
        "table" => Action::InsertTable,
        "undo" => Action::Undo,
        "natural" => Action::ToggleNatural,
        "find" => Action::Find,
        "text" => Action::AddText,
        "names" => Action::NamesWindow,
        "help" => Action::ToggleHelp,
        "conversion" => Action::ConversionTable,
        "redo" => Action::Redo,
        "save" => Action::Save,
        "new" => Action::New,
        "decimals" => Action::Decimals(2),
        "unitsystem" => Action::UnitSystem(engine::units::UnitSystem::ALL[1]),
        "zoomin" => Action::ZoomIn,
        "fit" => Action::PlotFit,
        "plotzoom" => Action::PlotZoom(0.5),
        "delete" => Action::Delete,
        "selectall" => Action::SelectAll,
        "file" => Action::ToggleBackstage,
        "matrix" => Action::InsertMatrix { rows: 2, cols: 2 },
        "reset" => Action::PlotReset,
        "plotoptions" => Action::PlotOptions,
        "plotcopy" => Action::PlotCopy,
        "pagesetup" => Action::PageSetup,
        "about" => Action::About,
        "fixunits" => Action::FixUnits,
        "titlefont" => Action::PlotFont(true, ribbon::FontChange::Font(Some("Georgia".into()))),
        "titlesize" => Action::PlotFont(true, ribbon::FontChange::Size(Some(16.0))),
        "numbersize" => Action::PlotFont(false, ribbon::FontChange::Size(Some(12.0))),
        "dots" => Action::PlotStyle(None, engine::TraceStyle::Dots),
        _ => return None,
    })
}

/// The version as shown in the app. The macOS build says that it is a preview.
pub(crate) const VERSION: &str = if cfg!(target_os = "macos") {
    concat!(env!("CARGO_PKG_VERSION"), " (macOS preview)")
} else {
    env!("CARGO_PKG_VERSION")
};

/// Demo worksheet shown at start-up; shows off placement and 2-D rendering.
fn welcome_sheet() -> Worksheet {
    let mut ws = Worksheet::new();
    let mut math = |x: f32, y: f32, s: &str| {
        ws.add_math(x, y, s);
    };
    math(0.0, 50.0, "F := 12 kN");
    math(200.0, 50.0, "L := 5 m");
    math(0.0, 100.0, "M := F*L/4");
    math(300.0, 110.0, "M = kN*m");
    math(500.0, 110.0, "M =");
    math(0.0, 220.0, "f(x) := x^2 + 2*x + 1");
    math(300.0, 220.0, "f(3) =");
    math(0.0, 270.0, "c := sqrt(3^2 + 4^2)");
    math(300.0, 280.0, "root(27, 3) + abs(-2) =");
    math(0.0, 340.0, "h(a, b) := (a + b)/(a - b)^2");
    math(300.0, 350.0, "h(5, 3) =");
    math(0.0, 500.0, "fact(n) := if(n <= 1, 1, n*fact(n - 1))");
    math(0.0, 550.0, "fact(10)/1e6 =");
    math(300.0, 550.0, "σ_max := F/(20 cm)^2");
    math(300.0, 620.0, "σ_max = MPa");
    math(0.0, 700.0, "1 ft + 3 in = mm");
    math(300.0, 700.0, "F + L =");
    math(0.0, 630.0, "q =");
    math(0.0, 830.0, "A := [4, 7; 2, 6]");
    math(300.0, 830.0, "A^-1 =");
    math(0.0, 920.0, "b := [1; 2] kN");
    math(300.0, 920.0, "lsolve(A, b) = kN");
    math(0.0, 1010.0, "z := 3 + 4i");
    math(300.0, 1010.0, "abs(z) + sqrt(-9) =");
    math(0.0, 1060.0, "solve(x^3 - 2*x - 5, x) =");
    math(300.0, 1060.0, "integral(x^2, x, 0, 3) =");
    math(
        0.0,
        1110.0,
        "s(n) := line(t := 0, for(k, 1..n, t := t + k^2), t)",
    );
    math(0.0, 1160.0, "s(10) =");
    math(0.0, 1300.0, "diff(x^2*sin(x), x) →");
    math(360.0, 1300.0, "integral(3*x^2 + 2/x, x) →");
    math(0.0, 1370.0, "expand((u + v)^3) →");
    math(360.0, 1370.0, "factor(x^3 - 7*x + 6) →");
    math(0.0, 1440.0, "solve(x^2 - 2*x == 1, x) →");
    math(0.0, 1560.0, "expand(f(t + 1)) →");
    math(360.0, 1560.0, "sqrt(8) + 1/3 + 1/6 →");
    math(400.0, 1700.0, "P := [0, 1; 1, 3; 2, 2.5; 3, 4; 4, 3.2]");
    ws.add_plot(
        0.0,
        1700.0,
        engine::PlotSpec::new(&["sin(x)", "f(x)/10", "tan(x)"], -6.0, 6.0),
    );
    ws.add_plot(
        400.0,
        1900.0,
        engine::PlotSpec {
            width: 320.0,
            height: 200.0,
            ..engine::PlotSpec::new(&["P", "2*sqrt(x)"], 0.0, 4.5)
        },
    );
    ws.add_text(
        0.0,
        0.0,
        "Welcome to vNomen — click empty space to add math, click a formula to edit.",
    );
    ws.add_text(0.0, 180.0, "Functions, roots and powers");
    ws.add_text(0.0, 460.0, "Recursion, units and errors");
    ws.add_text(
        0.0,
        780.0,
        "Matrices, complex numbers, solvers and programming",
    );
    ws.add_text(
        0.0,
        1250.0,
        keys("Symbolic algebra — end a line with → (type -> or press Ctrl+.)"),
    );
    ws.add_text(
        0.0,
        1650.0,
        "Plots — click one to edit its functions; wheel to zoom, drag to pan",
    );
    ws
}

/// A clickable status-bar item drawn as a link: underlined, a hand cursor, and
/// a soft highlight while hovered.
fn status_link(ui: &mut egui::Ui, text: String, color: egui::Color32) -> egui::Response {
    // only the words are underlined, not the ⚠ in front
    let font = egui::TextStyle::Body.resolve(ui.style());
    let mut job = egui::text::LayoutJob::default();
    job.append("⚠ ", 0.0, egui::TextFormat::simple(font.clone(), color));
    job.append(
        &text,
        0.0,
        egui::TextFormat {
            underline: egui::Stroke::new(1.0, color),
            ..egui::TextFormat::simple(font, color)
        },
    );
    let galley = ui.fonts_mut(|f| f.layout_job(job));
    let (rect, resp) =
        ui.allocate_exact_size(galley.size() + egui::vec2(8.0, 2.0), egui::Sense::click());
    if resp.hovered() {
        ui.painter()
            .rect_filled(rect, 3, color.gamma_multiply(0.15));
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    ui.painter()
        .galley(rect.min + egui::vec2(4.0, 1.0), galley, color);
    resp
}

#[cfg(test)]
mod zoom_tests {
    use super::*;

    /// What the app stores after a step: percent → f32 factor, rounded like set_canvas_zoom.
    fn stored(pct: i32) -> f32 {
        (((pct as f32 / 100.0) * 100.0).round() / 100.0).clamp(ZOOM_MIN, ZOOM_MAX)
    }

    #[test]
    fn plus_and_minus_walk_every_step() {
        let mut z = 0.5;
        for want in [60, 70, 80, 90, 100, 110, 120, 130, 140, 150, 150] {
            z = stored(zoom_step(zoom_percent(z), true));
            assert_eq!(zoom_percent(z), want);
        }
        for want in [140, 130, 120, 110, 100, 90, 80, 70, 60, 50, 50] {
            z = stored(zoom_step(zoom_percent(z), false));
            assert_eq!(zoom_percent(z), want);
        }
    }

    #[test]
    fn off_step_values_go_to_the_neighbouring_step() {
        assert_eq!(zoom_step(67, true), 70);
        assert_eq!(zoom_step(67, false), 60);
        assert_eq!(zoom_step(60, true), 70);
        assert_eq!(zoom_percent(0.6), 60);
        assert_eq!(zoom_percent(0.7), 70);
    }
}
