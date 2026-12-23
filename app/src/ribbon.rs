//! Office-style ribbon: a File button, a row of tabs, and under it the active
//! tab's groups of large and small icon buttons. Double-click a tab (or use the
//! chevron on the right) to collapse the ribbon.

use crate::dialogs::Ticks as _;
use crate::icons;
use crate::motion;
use eframe::egui::{
    self, Align2, Color32, FontId, ImageSource, Pos2, Rect, RichText, Sense, Stroke, StrokeKind,
    Ui, Vec2, pos2, vec2,
};

const RIBBON_HEIGHT: f32 = 66.0;
const BIG_H: f32 = 66.0;
const SMALL_H: f32 = 21.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tab {
    Home,
    Insert,
    Math,
    Units,
    Matrix,
    Solve,
    Plot,
    Header,
    View,
    Help,
}

impl Tab {
    pub const ALL: [Tab; 10] = [
        Tab::Home,
        Tab::Insert,
        Tab::Math,
        Tab::Units,
        Tab::Matrix,
        Tab::Solve,
        Tab::Plot,
        Tab::Header,
        Tab::View,
        Tab::Help,
    ];

    fn label(self) -> &'static str {
        match self {
            Tab::Home => "Home",
            Tab::Insert => "Insert",
            Tab::Math => "Math",
            Tab::Units => "Units",
            Tab::Matrix => "Matrix",
            Tab::Solve => "Solve",
            Tab::Plot => "Plot",
            Tab::Header => "Header & Footer",
            Tab::View => "View",
            Tab::Help => "Help",
        }
    }
}

/// What the user asked for; executed by the app after the ribbon is drawn.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    ToggleBackstage,
    New,
    Open,
    OpenRecent(std::path::PathBuf),
    /// A new worksheet from a template.
    NewFrom(crate::templates::Template),
    SaveAsTemplate,
    Save,
    SaveAs,
    ExportHtml,
    /// File → Export as Word document (.docx).
    ExportDocx,
    /// Find text in the worksheet (Ctrl+F).
    Find,
    /// Insert → Picture: from a file, or from the clipboard.
    InsertPictureFile,
    PastePicture,
    /// Units → Conversion table (metric ↔ US customary).
    ConversionTable,
    /// View → Page view on/off, and the Page setup window.
    TogglePageView,
    /// View → Sections: show or hide section lines and their controls.
    ToggleSections,
    /// Math → FSA: Formula – Substitution – Answer for every calculation
    /// (or for none, when all have it).
    ToggleFsaAll,
    PageSetup,
    /// Header & Footer: new texts, project details or on/off.
    SetReport(Box<engine::Report>),
    /// Larger top and bottom margins, so that the header and footer fit.
    HeaderMargins,
    /// The Print dialog (saves a PDF).
    Print,
    /// Dot grid on the page on/off.
    ToggleGrid,
    /// Natural view: `:=` drawn as `=`, result `=` in blue.
    ToggleNatural,
    /// Strict naming: redefining a name in use is an error.
    ToggleStrictNames,
    /// Math font: an installed family, or `None` for the built-in Libertinus Math.
    MathFont(Option<String>),
    /// Format the text being edited (or the selected text region).
    Text(crate::rich_text::TextCommand),
    /// Digits after the decimal point in results.
    Decimals(usize),
    UnitSystem(engine::units::UnitSystem),
    Undo,
    Redo,
    Delete,
    /// Every region (Ctrl+A).
    SelectAll,
    Recalculate,
    ToggleAutoCalc,
    CopyResults,
    AddMath,
    AddText,
    /// Insert `text` at the cursor of the selected math region, then move the
    /// cursor `cursor_back` characters left (e.g. into the parentheses of `sqrt()`).
    Insert {
        text: String,
        cursor_back: usize,
    },
    /// Insert a unit name; `*` is added when it follows a name or bracket.
    InsertUnit(String),
    /// The Variables & units window.
    NamesWindow,
    /// Help → About.
    About,
    /// Status bar "Fix N units shown alone": `A =` becomes `1 A =`.
    FixUnits,
    /// Insert an empty matrix at the cursor (Ctrl+M: 2×2).
    InsertMatrix {
        rows: usize,
        cols: usize,
    },
    /// Add or delete the row (or column) at the cursor in the matrix being edited.
    MatrixEdit {
        row: bool,
        add: bool,
    },
    /// Insert a 2-D plot under the selected region.
    InsertPlot,
    /// `include` of a worksheet picked in a dialog.
    InsertInclude,
    /// A 3 × 3 table of text and formula cells.
    InsertTable,
    /// Zoom the selected plot about its centre (< 1 zooms in).
    PlotZoom(f64),
    /// Fit the selected plot's y range to its curves.
    PlotFit,
    /// x from -10 to 10, y fitted.
    PlotReset,
    /// Show/hide the grid (`grid`) or the legend.
    PlotToggle {
        grid: bool,
    },
    /// Draw trace `k` of the selected plot (`None`: every trace) in this style.
    PlotStyle(Option<usize>, engine::TraceStyle),
    /// The Plot options window: axes, units, second y-axis, names of points.
    PlotOptions,
    /// The selected plot to the clipboard as a picture.
    PlotCopy,
    /// Page (canvas) zoom: ±10 %, 100 %, or a value from the slider.
    ZoomIn,
    ZoomOut,
    ZoomReset,
    SetZoom(f32),
    /// Interface size (ribbon, panels, dialogs), × the Windows display scale.
    UiScale(f32),
    ToggleTheme,
    ToggleHelp,
    /// Open the user guide in the browser, at a chapter (`agents`, …) or the start.
    OpenGuide(Option<&'static str>),
}

fn insert(text: &str, cursor_back: usize) -> Action {
    Action::Insert {
        text: text.to_string(),
        cursor_back,
    }
}

/// Read-only app state the ribbon needs to enable/disable buttons.
pub struct RibbonContext {
    pub can_undo: bool,
    pub can_redo: bool,
    pub has_selection: bool,
    pub auto_calc: bool,
    pub backstage_open: bool,
    pub help_open: bool,
    pub plot_selected: bool,
    /// The selected plot's traces and how each is drawn.
    pub plot_traces: Vec<(String, engine::TraceStyle)>,
    /// Interface size chosen on the View tab (1.0 = as Windows).
    pub ui_scale: f32,
    /// Windows display scale (1.5 = 150 %).
    pub os_scale: f32,
    /// Name of the math font in use.
    pub math_font: String,
    pub grid: bool,
    pub natural: bool,
    pub page_view: bool,
    pub report: engine::Report,
    /// The margins are too small for the header or footer shown.
    pub header_tight: bool,
    pub show_sections: bool,
    /// Calculations shown as Formula – Substitution – Answer, of all calculations.
    pub fsa: (usize, usize),
    /// Installed font families (`None` while they are being listed).
    pub font_names: Option<std::sync::Arc<Vec<String>>>,
    /// Formatting at the caret of the text being edited (or of the selected text region).
    pub text: Option<crate::rich_text::TextState>,
    /// Text fonts used in this worksheet, most recently used first.
    pub recent_fonts: Vec<String>,
}

pub struct Ribbon {
    pub tab: Tab,
    pub collapsed: bool,
    /// Scrolled sideways, when the window is too narrow for the tab.
    scroll: SideScroll,
}

#[derive(Default)]
struct SideScroll {
    /// The tab it belongs to: another one starts at its left end.
    tab: Option<Tab>,
    offset: f32,
    /// Width of the tab's groups, from the last frame.
    content: f32,
}

impl Default for Ribbon {
    fn default() -> Self {
        Self {
            tab: Tab::Home,
            collapsed: false,
            scroll: SideScroll::default(),
        }
    }
}

impl Ribbon {
    pub fn show(&mut self, ui: &mut Ui, c: &RibbonContext) -> Option<Action> {
        let mut action = None;

        // ── Tab strip ───────────────────────────────────────────────
        ui.horizontal(|ui| {
            // a window too narrow for all the tabs: closer together
            let narrow = ui.available_width() < TABS_WIDTH;
            if narrow {
                ui.spacing_mut().button_padding.x = 3.0;
                ui.spacing_mut().item_spacing.x = 3.0;
            }
            let file = egui::Button::new(RichText::new("  File  ").color(Color32::WHITE).strong())
                .fill(crate::palette::main_button())
                .corner_radius(3);
            if ui.add(file).on_hover_text("New, export, about").clicked() {
                action = Some(Action::ToggleBackstage);
            }
            ui.add_space(6.0);
            for tab in Tab::ALL {
                let selected = self.tab == tab && !c.backstage_open;
                let text = RichText::new(tab.label()).size(if narrow { 13.5 } else { 14.0 });
                let r = ui.selectable_label(selected, text);
                if r.clicked() {
                    self.tab = tab;
                    if c.backstage_open {
                        action = Some(Action::ToggleBackstage);
                    }
                }
                if r.double_clicked() {
                    self.collapsed = !self.collapsed;
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let tip = if self.collapsed {
                    "Show the ribbon"
                } else {
                    "Collapse the ribbon"
                };
                if arrow_button(
                    ui,
                    if self.collapsed {
                        Arrow::Down
                    } else {
                        Arrow::Up
                    },
                )
                .on_hover_text(crate::keys(tip))
                .clicked()
                {
                    self.collapsed = !self.collapsed;
                }
            });
        });

        let open = motion::ramp(
            ui.ctx(),
            egui::Id::unique("vnomen-ribbon-open"),
            !self.collapsed && !c.backstage_open,
            motion::FAST,
        );
        if open <= 0.0 {
            return action;
        }

        // ── Groups of the active tab ────────────────────────────────
        ui.add_space(2.0);
        // the same height on every tab: the page below never jumps when switching
        let (body, _) = ui.allocate_exact_size(
            vec2(ui.available_width(), (RIBBON_HEIGHT + 18.0) * open),
            Sense::hover(),
        );
        if self.scroll.tab != Some(self.tab) {
            self.scroll = SideScroll {
                tab: Some(self.tab),
                ..SideScroll::default()
            };
        }
        let hidden = (self.scroll.content - body.width()).max(0.0);
        if hidden > 0.0 && ui.rect_contains_pointer(body) {
            let wheel = ui.input(|i| i.smooth_scroll_delta);
            self.scroll.offset -= wheel.x + wheel.y;
        }
        self.scroll.offset = self.scroll.offset.clamp(0.0, hidden);
        let offset = ui
            .ctx()
            .animate_value_with_time(
                ui.scope_id().with(("ribbon-scroll", self.tab.label())),
                self.scroll.offset,
                motion::time(motion::FASTER),
            )
            .min(hidden);
        // as wide as it needs to be: what does not fit is reached with the arrows
        let shown = motion::appear(ui.ctx(), "ribbon-tab", self.tab.label(), motion::FAST);
        let start = pos2(body.min.x - offset + 8.0 * (1.0 - shown), body.min.y);
        let mut inner = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(Rect::from_min_size(
                    start,
                    vec2(10_000.0, RIBBON_HEIGHT + 18.0),
                ))
                .layout(egui::Layout::left_to_right(egui::Align::Min)),
        );
        inner.set_clip_rect(body.intersect(ui.clip_rect()));
        inner.multiply_opacity(shown * open);
        {
            let ui = &mut inner;
            let a = match self.tab {
                Tab::Home => home_tab(ui, c),
                Tab::Insert => insert_tab(ui),
                Tab::Math => math_tab(ui, c),
                Tab::Units => units_tab(ui),
                Tab::Matrix => matrix_tab(ui),
                Tab::Solve => solve_tab(ui),
                Tab::Plot => plot_tab(ui, c),
                Tab::Header => header_tab(ui, c),
                Tab::View => view_tab(ui, c),
                Tab::Help => help_tab(ui, c),
            };
            if a.is_some() {
                action = a;
            }
        }
        self.scroll.content = inner.min_rect().max.x - start.x;
        let step = body.width() * 0.6;
        if offset > 0.5 && ribbon_end(ui, body, Arrow::Left) {
            self.scroll.offset -= step;
        }
        if offset < hidden - 0.5 && ribbon_end(ui, body, Arrow::Right) {
            self.scroll.offset += step;
        }
        action
    }
}

/// Width of the row of tabs at its normal spacing.
const TABS_WIDTH: f32 = 725.0;

/// The arrow over the left or right end of a tab that does not fit.
fn ribbon_end(ui: &mut Ui, body: Rect, arrow: Arrow) -> bool {
    let mut rect = body;
    if arrow == Arrow::Left {
        rect.max.x = rect.min.x + 24.0;
    } else {
        rect.min.x = rect.max.x - 24.0;
    }
    ui.painter().rect_filled(rect, 0, ui.visuals().panel_fill);
    let resp = ui
        .interact(
            rect,
            ui.scope_id().with(("ribbon-end", arrow == Arrow::Left)),
            Sense::click(),
        )
        .on_hover_text("More commands (or the mouse wheel)");
    paint_hover(ui, rect, &resp);
    paint_arrow(ui, rect.center(), arrow);
    resp.clicked()
}

fn home_tab(ui: &mut Ui, c: &RibbonContext) -> Option<Action> {
    let mut a = None;
    group(ui, "Worksheet", |ui| {
        if big_button(ui, icons::NEW, "New", true, "Start an empty worksheet") {
            a = Some(Action::New);
        }
        if big_button(
            ui,
            icons::OPEN,
            "Open",
            true,
            "Open a .vnomen worksheet or a text script (Ctrl+O)",
        ) {
            a = Some(Action::Open);
        }
        if big_button(
            ui,
            icons::SAVE,
            "Save",
            true,
            "Save the worksheet (Ctrl+S; Save As: Ctrl+Shift+S)",
        ) {
            a = Some(Action::Save);
        }
        if big_button(
            ui,
            icons::PDF,
            "Save as PDF",
            true,
            "Lay the pages out on paper and save them as a PDF, to print from any PDF viewer (Ctrl+P)",
        ) {
            a = Some(Action::Print);
        }
    });
    group(ui, "Edit", |ui| {
        if big_button(ui, icons::UNDO, "Undo", c.can_undo, "Undo (Ctrl+Z)") {
            a = Some(Action::Undo);
        }
        ui.vertical(|ui| {
            if small_button(ui, icons::REDO, "Redo", c.can_redo, "Redo (Ctrl+Y)") {
                a = Some(Action::Redo);
            }
            if small_button(
                ui,
                icons::DELETE,
                "Delete",
                c.has_selection,
                "Delete the selected regions (Delete)",
            ) {
                a = Some(Action::Delete);
            }
            if small_button(
                ui,
                icons::COPY,
                "Copy results",
                true,
                "Copy all results as text",
            ) {
                a = Some(Action::CopyResults);
            }
        });
        ui.vertical(|ui| {
            if small_button(
                ui,
                icons::FIND,
                "Find",
                true,
                "Find text in the worksheet (Ctrl+F)",
            ) {
                a = Some(Action::Find);
            }
        });
    });
    group(ui, "Calculate", |ui| {
        if big_button(
            ui,
            icons::RECALC,
            "Recalculate",
            true,
            "Recalculate the whole worksheet (F9)",
        ) {
            a = Some(Action::Recalculate);
        }
        ui.vertical(|ui| {
            let mut auto = c.auto_calc;
            if ui
                .tick(&mut auto, "Automatic")
                .on_hover_text("Recalculate after every edit")
                .changed()
            {
                a = Some(Action::ToggleAutoCalc);
            }
        });
    });
    group(ui, "Text", |ui| {
        if let Some(cmd) = text_group(ui, c) {
            a = Some(Action::Text(cmd));
        }
    });
    a
}

/// A small square toggle: a glyph (B, I, U, x², x₂) or an icon.
fn format_toggle(
    ui: &mut Ui,
    label: Option<RichText>,
    icon: Option<ImageSource<'static>>,
    on: bool,
    enabled: bool,
    tip: &str,
) -> bool {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(vec2(SMALL_H + 3.0, SMALL_H), sense);
    let resp = resp.on_hover_text(crate::keys(tip));
    if ui.is_rect_visible(rect) {
        if on {
            ui.painter().rect(
                rect.shrink(0.5),
                3,
                crate::palette::accent().gamma_multiply(0.18),
                Stroke::new(1.0, crate::palette::accent().gamma_multiply(0.7)),
                StrokeKind::Inside,
            );
        } else if enabled {
            paint_hover(ui, rect, &resp);
        }
        let color = button_colors(ui, enabled);
        if let Some(icon) = icon {
            icons::paint(
                ui,
                icon,
                Rect::from_center_size(rect.center(), Vec2::splat(16.0)),
                color,
                enabled,
            );
        }
        if let Some(text) = label {
            let galley = egui::WidgetText::from(text.color(color)).into_galley(
                ui,
                Some(egui::TextWrapMode::Extend),
                f32::INFINITY,
                egui::TextStyle::Body,
            );
            ui.painter()
                .galley(rect.center() - galley.size() / 2.0, galley, color);
        }
    }
    enabled && resp.clicked()
}

/// Home → Text: font and size, B I U x² x₂, alignment and line spacing.
fn text_group(ui: &mut Ui, c: &RibbonContext) -> Option<crate::rich_text::TextCommand> {
    use crate::rich_text::{SIZES, SPACINGS, TEXT_SIZE, TextCommand as T};
    use engine::{Script, TextAlign};
    let mut cmd = None;
    let enabled = c.text.is_some();
    let st = c.text.clone().unwrap_or_default();
    ui.vertical(|ui| {
        ui.add_space(6.0);
        ui.spacing_mut().item_spacing.y = 8.0;
        ui.add_enabled_ui(enabled, |ui| {
            ui.horizontal(|ui| {
                let font = st
                    .style
                    .font
                    .clone()
                    .unwrap_or_else(|| crate::fonts::TEXT_DEFAULT.to_string());
                let filter_id = egui::Id::unique("vnomen-text-font-filter");
                let r = egui::ComboBox::from_id_salt("vnomen-text-font")
                    .selected_text(&font)
                    .width(150.0)
                    .height(360.0)
                    .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                    .show_ui(ui, |ui| {
                        if let Some(name) =
                            font_list(ui, filter_id, &font, None, &c.recent_fonts, &c.font_names)
                        {
                            cmd = Some(T::Font(Some(name)));
                        }
                    });
                if r.inner.is_none() {
                    ui.data_mut(|d| d.remove::<String>(filter_id));
                }
                r.response.on_hover_text("Font of the selected text");
                let size = st.style.size.unwrap_or(TEXT_SIZE);
                egui::ComboBox::from_id_salt("vnomen-text-size")
                    .selected_text(format!("{size}"))
                    .width(64.0)
                    .height(320.0)
                    .show_ui(ui, |ui| {
                        for s in SIZES {
                            if ui.selectable_label(size == s, format!("{s}")).clicked() {
                                cmd = Some(T::Size(s));
                            }
                        }
                    })
                    .response
                    .on_hover_text("Font size (points)");
            });
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 1.0;
                let s = &st.style;
                if format_toggle(
                    ui,
                    Some(RichText::new("B").strong().size(14.0)),
                    None,
                    s.bold,
                    enabled,
                    "Bold (Ctrl+B)",
                ) {
                    cmd = Some(T::Bold);
                }
                if format_toggle(
                    ui,
                    Some(RichText::new("I").italics().size(14.0)),
                    None,
                    s.italic,
                    enabled,
                    "Italic (Ctrl+I)",
                ) {
                    cmd = Some(T::Italic);
                }
                if format_toggle(
                    ui,
                    Some(RichText::new("U").underline().size(14.0)),
                    None,
                    s.underline,
                    enabled,
                    "Underline (Ctrl+U)",
                ) {
                    cmd = Some(T::Underline);
                }
                if format_toggle(
                    ui,
                    Some(RichText::new("x²").size(14.0)),
                    None,
                    s.script == Script::Super,
                    enabled,
                    "Superscript (Ctrl+Shift++)",
                ) {
                    cmd = Some(T::Super);
                }
                if format_toggle(
                    ui,
                    Some(RichText::new("x₂").size(14.0)),
                    None,
                    s.script == Script::Sub,
                    enabled,
                    "Subscript (Ctrl+Shift+-)",
                ) {
                    cmd = Some(T::Sub);
                }
                ui.add_space(8.0);
                let al = st.paragraph.align;
                for (icon, a, tip) in [
                    (icons::ALIGN_LEFT, TextAlign::Left, "Align left (Ctrl+L)"),
                    (icons::ALIGN_CENTER, TextAlign::Center, "Center (Ctrl+E)"),
                    (icons::ALIGN_RIGHT, TextAlign::Right, "Align right (Ctrl+R)"),
                    (
                        icons::ALIGN_JUSTIFY,
                        TextAlign::Justify,
                        "Justify (Ctrl+J) — needs a text width: drag the right edge of the region",
                    ),
                ] {
                    if format_toggle(ui, None, Some(icon), al == a, enabled, tip) {
                        cmd = Some(T::Align(a));
                    }
                }
                ui.add_space(4.0);
                let (r, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                icons::paint(
                    ui,
                    icons::LINE_SPACING,
                    r,
                    button_colors(ui, enabled),
                    enabled,
                );
                let sp = st.paragraph.spacing;
                egui::ComboBox::from_id_salt("vnomen-line-spacing")
                    .selected_text(format!("{sp}"))
                    .width(44.0)
                    .show_ui(ui, |ui| {
                        for s in SPACINGS {
                            if ui
                                .selectable_label((sp - s).abs() < 1e-4, format!("{s}"))
                                .clicked()
                            {
                                cmd = Some(T::Spacing(s));
                            }
                        }
                    })
                    .response
                    .on_hover_text(crate::keys("Line spacing (Ctrl+1, Ctrl+5 = 1.5, Ctrl+2)"));
            });
        });
    });
    cmd
}

/// The math font picker: the built-in Libertinus Math, then every installed
/// family, with a search box. `Some(None)` picks the built-in font.
fn font_menu(ui: &mut Ui, c: &RibbonContext) -> Option<Option<String>> {
    let mut pick = None;
    ui.vertical(|ui| {
        ui.add_space(6.0);
        let filter_id = egui::Id::unique("vnomen-font-filter");
        let builtin = crate::fonts::BUILTIN;
        let r = egui::ComboBox::from_id_salt("vnomen-math-font")
            .selected_text(&c.math_font)
            .width(190.0)
            .height(360.0)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show_ui(ui, |ui| {
                let built_in = format!("{builtin} (built-in)");
                if let Some(name) = font_list(ui, filter_id, &c.math_font, Some((builtin, &built_in)), &[], &c.font_names) {
                    pick = Some(Some(name).filter(|n| n != builtin));
                }
            });
        if r.inner.is_none() {
            ui.data_mut(|d| d.remove::<String>(filter_id));
        }
        r.response
            .on_hover_text("Font for the math on the page. Fonts with math support (Libertinus Math, Cambria Math, STIX Two Math) look best.");
    });
    pick
}

/// The inside of a font picker: a search box (empty each time the list
/// opens), `first` (name, label), the fonts used in this worksheet, then
/// every installed family. Picking one closes the list.
fn font_list(
    ui: &mut Ui,
    filter_id: egui::Id,
    current: &str,
    first: Option<(&str, &str)>,
    recent: &[String],
    names: &Option<std::sync::Arc<Vec<String>>>,
) -> Option<String> {
    let mut pick = None;
    let mut filter: String = ui.data_mut(|d| d.get_temp(filter_id).unwrap_or_default());
    let search = ui.add(
        egui::TextEdit::singleline(&mut filter)
            .hint_text("Search fonts")
            .desired_width(170.0),
    );
    if !search.has_focus() && filter.is_empty() {
        search.request_focus();
    }
    ui.data_mut(|d| d.insert_temp(filter_id, filter.clone()));
    ui.separator();
    let wanted = filter.to_lowercase();
    let matches = |n: &str| wanted.is_empty() || n.to_lowercase().contains(&wanted);
    if let Some((name, label)) = first
        && matches(name)
        && ui.selectable_label(current == name, label).clicked()
    {
        pick = Some(name.to_string());
    }
    let used: Vec<&String> = recent.iter().filter(|n| matches(n)).take(3).collect();
    if !used.is_empty() {
        ui.weak("Used in this worksheet");
        for name in used {
            if ui
                .selectable_label(current == name.as_str(), name)
                .clicked()
            {
                pick = Some(name.clone());
            }
        }
        ui.separator();
        ui.weak("All fonts");
    }
    match names {
        None => {
            ui.weak("Listing installed fonts…");
        }
        Some(names) => {
            for name in names.iter().filter(|n| matches(n)) {
                if ui
                    .selectable_label(current == name.as_str(), name)
                    .clicked()
                {
                    pick = Some(name.clone());
                }
            }
        }
    }
    if pick.is_some() {
        ui.close();
    }
    pick
}

fn insert_tab(ui: &mut Ui) -> Option<Action> {
    let mut a = None;
    group(ui, "Regions", |ui| {
        if big_button(
            ui,
            icons::MATH,
            "Math",
            true,
            "Insert a math region (Enter)",
        ) {
            a = Some(Action::AddMath);
        }
        if big_button(ui, icons::TEXT, "Text", true, "Insert a text region (\")") {
            a = Some(Action::AddText);
        }
        if big_button(
            ui,
            icons::PLOT,
            "Plot",
            true,
            "Insert a 2-D plot (of the selected function, if any)",
        ) {
            a = Some(Action::InsertPlot);
        }
        if big_button(
            ui,
            icons::TABLE,
            "Table",
            true,
            "Insert a table: text cells, and formulas beginning with = (rows copied in Excel paste as a table)",
        ) {
            a = Some(Action::InsertTable);
        }
        if big_button(
            ui,
            icons::INCLUDE,
            "Include",
            true,
            "Bring in the variables, functions and units of another worksheet: include \"materials.vnomen\"",
        ) {
            a = Some(Action::InsertInclude);
        }
        if big_button(
            ui,
            icons::MATRIX,
            "Matrix",
            true,
            "Insert a 2×2 matrix (Ctrl+M); more sizes on the Matrix tab",
        ) {
            a = Some(Action::InsertMatrix { rows: 2, cols: 2 });
        }
    });
    group(ui, "Illustrations", |ui| {
        if big_button(
            ui,
            icons::PICTURE,
            "Picture",
            true,
            "Insert a PNG, JPEG or SVG picture from a file (or drop files on the page)",
        ) {
            a = Some(Action::InsertPictureFile);
        }
        ui.vertical(|ui| {
            if small_button(
                ui,
                icons::COPY,
                "Paste picture",
                true,
                "Paste a copied picture or picture files (Ctrl+V pastes copied bitmaps)",
            ) {
                a = Some(Action::PastePicture);
            }
        });
    });
    a
}

fn units_tab(ui: &mut Ui) -> Option<Action> {
    let mut a = None;
    let mut unit_grid = |ui: &mut Ui, caption: &str, rows: &[&[&str]], width: f32| {
        group(ui, caption, |ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                for row in rows {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 1.0;
                        for u in *row {
                            if text_button(ui, u, width) {
                                a = Some(Action::InsertUnit((*u).to_string()));
                            }
                        }
                    });
                }
            });
        });
    };
    unit_grid(
        ui,
        "Length & area",
        &[
            &["mm", "cm", "m"],
            &["km", "in", "ft"],
            &["m^2", "mm^2", "ha"],
        ],
        40.0,
    );
    unit_grid(
        ui,
        "Mass & time",
        &[&["g", "kg", "t"], &["s", "min", "h"], &["lb", "day", "Hz"]],
        36.0,
    );
    unit_grid(
        ui,
        "Force & moment",
        &[
            &["N", "kN", "MN"],
            &["kN*m", "N*m", "kgf"],
            &["kN/m", "lbf", "kip"],
        ],
        44.0,
    );
    unit_grid(
        ui,
        "Pressure & stress",
        &[
            &["Pa", "kPa", "MPa"],
            &["GPa", "bar", "atm"],
            &["N/mm^2", "psi", "ksi"],
        ],
        52.0,
    );
    unit_grid(
        ui,
        "US loads",
        &[
            &["plf", "klf", "psf"],
            &["ksf", "pcf", "kip*ft"],
            &["lb", "ton", "mph"],
        ],
        44.0,
    );
    unit_grid(
        ui,
        "Energy & other",
        &[
            &["J", "kJ", "kWh"],
            &["W", "kW", "hp"],
            &["deg", "rad", "K"],
        ],
        40.0,
    );
    group(ui, "Names", |ui| {
        if big_button(
            ui,
            icons::NAMES,
            "Variables\n& units",
            true,
            "The variables defined so far, and every unit vNomen knows (F3)",
        ) {
            a = Some(Action::NamesWindow);
        }
    });
    group(ui, "Convert", |ui| {
        if big_button(
            ui,
            icons::UNITS_TABLE,
            "Conversion
table",
            true,
            "Metric ↔ US customary table and a quick converter",
        ) {
            a = Some(Action::ConversionTable);
        }
    });
    group(ui, "Display", |ui| {
        ui.vertical(|ui| {
            if small_button(
                ui,
                icons::MATH,
                "Show in unit",
                true,
                "Type '= kN*m' to show a result in that unit",
            ) {
                a = Some(insert(" =", 0));
            }
            ui.add_space(2.0);
            ui.menu_button(RichText::new("All units ▾"), |ui| {
                ui.set_max_height(420.0);
                egui::ScrollArea::vertical().show(ui, |ui| {
                    for info in engine::units::UNITS {
                        let label = format!("{}  —  {}", info.symbol, info.name);
                        if ui.button(label).clicked() {
                            a = Some(Action::InsertUnit(info.symbol.to_string()));
                            ui.close();
                        }
                    }
                    ui.separator();
                    ui.label(
                        RichText::new("Prefixes k, M, G, m, µ, n work on SI units: kN, MPa, mm")
                            .weak(),
                    );
                });
            });
        });
    });
    a
}

/// Word-style size picker: hover a grid, click to insert that many rows × columns.
fn matrix_size_picker(ui: &mut Ui) -> Option<(usize, usize)> {
    const N: usize = 6;
    let cell = 18.0;
    let (rect, resp) = ui.allocate_exact_size(
        vec2(N as f32 * cell, N as f32 * cell + 20.0),
        Sense::click(),
    );
    let hover = resp.hover_pos().map(|p| {
        let r = (((p.y - rect.min.y) / cell) as usize).min(N - 1);
        let c = (((p.x - rect.min.x) / cell) as usize).min(N - 1);
        (r + 1, c + 1)
    });
    let painter = ui.painter();
    let stroke = ui
        .visuals()
        .widgets
        .inactive
        .fg_stroke
        .color
        .gamma_multiply(0.6);
    for r in 0..N {
        for c in 0..N {
            let min = rect.min + vec2(c as f32 * cell, r as f32 * cell);
            let box_rect = egui::Rect::from_min_size(min, vec2(cell, cell)).shrink(2.0);
            let lit = hover.is_some_and(|(hr, hc)| r < hr && c < hc);
            let fill = if lit {
                crate::palette::accent().gamma_multiply(0.45)
            } else {
                Color32::TRANSPARENT
            };
            painter.rect(
                box_rect,
                1,
                fill,
                Stroke::new(1.0, stroke),
                egui::StrokeKind::Inside,
            );
        }
    }
    let label = hover.map_or("Choose a size".to_string(), |(r, c)| format!("{r} × {c}"));
    painter.text(
        pos2(rect.center().x, rect.max.y - 9.0),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(12.0),
        ui.visuals().text_color(),
    );
    if resp.clicked() { hover } else { None }
}

/// Template buttons: (label, text to insert, how far the cursor moves back).
fn template_grid(ui: &mut Ui, rows: &[&[(&str, &str, usize)]], width: f32) -> Option<Action> {
    let mut a = None;
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 1.0;
        for row in rows {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 1.0;
                for (label, text, back) in *row {
                    if text_button(ui, label, width) {
                        a = Some(insert(text, *back));
                    }
                }
            });
        }
    });
    a
}

fn matrix_tab(ui: &mut Ui) -> Option<Action> {
    let mut a = None;
    group(ui, "Insert", |ui| {
        if big_button(
            ui,
            icons::MATRIX,
            "2 × 2",
            true,
            "Insert a 2×2 matrix (Ctrl+M)",
        ) {
            a = Some(Action::InsertMatrix { rows: 2, cols: 2 });
        }
        ui.vertical(|ui| {
            ui.add_space(2.0);
            ui.menu_button(RichText::new("Size ▾"), |ui| {
                if let Some((rows, cols)) = matrix_size_picker(ui) {
                    a = Some(Action::InsertMatrix { rows, cols });
                    ui.close();
                }
            });
            ui.add_space(2.0);
            if text_button(ui, "Vector", 54.0) {
                a = Some(Action::InsertMatrix { rows: 3, cols: 1 });
            }
        });
    });
    group(ui, "Rows & columns", |ui| {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            for (row, label_add, label_del) in
                [(true, "+ Row", "− Row"), (false, "+ Column", "− Column")]
            {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 1.0;
                    if text_button(ui, label_add, 70.0) {
                        a = Some(Action::MatrixEdit { row, add: true });
                    }
                    if text_button(ui, label_del, 70.0) {
                        a = Some(Action::MatrixEdit { row, add: false });
                    }
                });
            }
            ui.label(
                RichText::new("Typing: , next column  ; next row")
                    .weak()
                    .size(11.0),
            );
        });
    });
    group(ui, "Matrix functions", |ui| {
        let rows: &[&[(&str, &str, usize)]] = &[
            &[
                ("det", "det()", 1),
                ("inverse", "inverse()", 1),
                ("Aᵀ", "^T", 0),
                ("lsolve", "lsolve(,)", 2),
            ],
            &[
                ("identity", "identity()", 1),
                ("augment", "augment(,)", 2),
                ("stack", "stack(,)", 2),
                ("transpose", "transpose()", 1),
            ],
            &[
                ("rows", "rows()", 1),
                ("cols", "cols()", 1),
                ("norm", "norm()", 1),
                ("cross", "cross(,)", 2),
            ],
        ];
        if let Some(x) = template_grid(ui, rows, 62.0) {
            a = Some(x);
        }
    });
    group(ui, "Vectors", |ui| {
        let rows: &[&[(&str, &str, usize)]] = &[
            &[("1..n", "..", 0), ("range", "range(,,)", 3)],
            &[("sum", "sum()", 1), ("mean", "mean()", 1)],
            &[("sort", "sort()", 1), ("max", "max()", 1)],
        ];
        if let Some(x) = template_grid(ui, rows, 50.0) {
            a = Some(x);
        }
    });
    a
}

fn plot_tab(ui: &mut Ui, c: &RibbonContext) -> Option<Action> {
    let mut a = None;
    let on = c.plot_selected;
    group(ui, "Insert", |ui| {
        if big_button(
            ui,
            icons::PLOT,
            "2-D plot",
            true,
            "Insert a plot under the selected region",
        ) {
            a = Some(Action::InsertPlot);
        }
    });
    group(ui, "View", |ui| {
        ui.vertical(|ui| {
            if small_button(
                ui,
                icons::ZOOM_IN,
                "Zoom in",
                on,
                "Zoom in (or the mouse wheel on a selected plot)",
            ) {
                a = Some(Action::PlotZoom(0.8));
            }
            if small_button(
                ui,
                icons::ZOOM_OUT,
                "Zoom out",
                on,
                "Zoom out (or the mouse wheel on a selected plot)",
            ) {
                a = Some(Action::PlotZoom(1.25));
            }
            if small_button(
                ui,
                icons::ZOOM_RESET,
                "Fit y",
                on,
                "Fit the y range to the curves (double-click the plot)",
            ) {
                a = Some(Action::PlotFit);
            }
        });
        ui.vertical(|ui| {
            if small_button(
                ui,
                icons::RECALC,
                "Reset view",
                on,
                "x from −10 to 10, y fitted",
            ) {
                a = Some(Action::PlotReset);
            }
            if small_button(ui, icons::PLOT_GRID, "Grid", on, "Show or hide the grid") {
                a = Some(Action::PlotToggle { grid: true });
            }
            if small_button(ui, icons::LEGEND, "Legend", on, "Show or hide the legend") {
                a = Some(Action::PlotToggle { grid: false });
            }
        });
    });
    group(ui, "Style", |ui| {
        use engine::TraceStyle;
        ui.vertical(|ui| {
            if small_button(
                ui,
                icons::PLOT_LINE,
                "Lines",
                on,
                "Draw every trace as a line",
            ) {
                a = Some(Action::PlotStyle(None, TraceStyle::Line));
            }
            if small_button(
                ui,
                icons::GRID,
                "Dots (scatter)",
                on,
                "Draw every trace as dots, without lines: a scatter plot of point data",
            ) {
                a = Some(Action::PlotStyle(None, TraceStyle::Dots));
            }
            if small_button(
                ui,
                icons::PLOT_LINE_DOTS,
                "Lines and dots",
                on,
                "Draw every trace as a line with a dot at each point",
            ) {
                a = Some(Action::PlotStyle(None, TraceStyle::Both));
            }
        });
        ui.vertical(|ui| {
            ui.add_enabled_ui(on && !c.plot_traces.is_empty(), |ui| {
                ui.menu_button(RichText::new("Each trace ▾"), |ui| {
                    for (k, (label, style)) in c.plot_traces.iter().enumerate() {
                        ui.menu_button(format!("{label}  —  {}", style.label()), |ui| {
                            for s in TraceStyle::ALL {
                                if ui.dot(*style == s, s.label()).clicked() {
                                    a = Some(Action::PlotStyle(Some(k), s));
                                    ui.close();
                                }
                            }
                        });
                    }
                })
                .response
                .on_hover_text("Choose how each trace is drawn: a line, dots or both");
            });
        });
    });
    group(ui, "Report", |ui| {
        ui.vertical(|ui| {
            if small_button(
                ui,
                icons::PAGE_SETUP,
                "Axes & options",
                on,
                "Axis titles and units, log scales, a second y-axis, names of points",
            ) {
                a = Some(Action::PlotOptions);
            }
            if small_button(
                ui,
                icons::COPY,
                "Copy as picture",
                on,
                "Copy the plot as a picture for Word, PowerPoint and other programs",
            ) {
                a = Some(Action::PlotCopy);
            }
        });
    });
    group(ui, "Mouse", |ui| {
        ui.vertical(|ui| {
            let weak = ui.visuals().weak_text_color();
            for line in [
                "Wheel: zoom (Shift x, Ctrl y)",
                "Drag inside: pan",
                "Drag margin: move · corner: resize",
                "Double-click: fit y",
            ] {
                ui.label(RichText::new(line).small().color(weak));
            }
        });
    });
    a
}

fn solve_tab(ui: &mut Ui) -> Option<Action> {
    let mut a = None;
    group(ui, "Symbolic", |ui| {
        let rows: &[&[(&str, &str, usize)]] = &[
            &[("→ symbolic", "→", 0), ("expand", "expand()", 1)],
            &[("factor", "factor()", 1), ("simplify", "simplify()", 1)],
            &[
                ("∫ f dx", "integral(,x)", 3),
                ("substitute", "substitute(,x,)", 4),
            ],
        ];
        if let Some(x) = template_grid(ui, rows, 80.0) {
            a = Some(x);
        }
    });
    group(ui, "Solve", |ui| {
        let rows: &[&[(&str, &str, usize)]] = &[
            &[("solve(f, x)", "solve(,x)", 3)],
            &[("solve in [a, b]", "solve(,x,0,10)", 8)],
            &[("polyroots", "polyroots()", 1)],
        ];
        if let Some(x) = template_grid(ui, rows, 104.0) {
            a = Some(x);
        }
    });
    group(ui, "Calculus", |ui| {
        let rows: &[&[(&str, &str, usize)]] = &[
            &[
                ("∫ integral", "integral(,x,0,1)", 7),
                ("d/dx diff", "diff(,x)", 3),
            ],
            &[
                ("∑ sum", "sum(,k,1,n)", 7),
                ("∏ product", "product(,k,1,n)", 7),
            ],
            &[("== equation", "==", 0), ("d/dx at a", "diff(,x,0)", 5)],
        ];
        if let Some(x) = template_grid(ui, rows, 84.0) {
            a = Some(x);
        }
    });
    group(ui, "Programming", |ui| {
        let rows: &[&[(&str, &str, usize)]] = &[
            &[("line", "line()", 1), ("if", "if(,,)", 3)],
            &[("for", "for(k,1..n,)", 1), ("while", "while(,)", 2)],
            &[(":= local", ":=", 0), ("v[i]", "[", 0)],
        ];
        if let Some(x) = template_grid(ui, rows, 62.0) {
            a = Some(x);
        }
    });
    group(ui, "Complex", |ui| {
        let rows: &[&[(&str, &str, usize)]] = &[
            &[("i", "i", 0), ("re", "re()", 1), ("im", "im()", 1)],
            &[
                ("abs", "abs()", 1),
                ("arg", "arg()", 1),
                ("conj", "conj()", 1),
            ],
        ];
        if let Some(x) = template_grid(ui, rows, 40.0) {
            a = Some(x);
        }
    });
    a
}

fn math_tab(ui: &mut Ui, c: &RibbonContext) -> Option<Action> {
    let mut a = None;
    group(ui, "Calculations", |ui| {
        let (on, total) = c.fsa;
        let tip = match (on, total) {
            (_, 0) => {
                "Formula – Substitution – Answer: no calculations on the page yet".to_string()
            }
            (0, _) => format!(
                "Show all {total} calculations as Formula – Substitution – Answer (the = signs lined up). Right-click one calculation to switch only that one"
            ),
            (o, t) if o == t => format!(
                "All {t} calculations show Formula – Substitution – Answer. Click to show them on one line again"
            ),
            (o, t) => format!(
                "Mixed: {o} of {t} calculations show Formula – Substitution – Answer. Click to switch all of them on"
            ),
        };
        if tri_button(ui, icons::FSA, "FSA", on, total, &tip) {
            a = Some(Action::ToggleFsaAll);
        }
    });
    group(ui, "Operators", |ui| {
        if big_button(ui, icons::SQRT, "Root", true, "Square root: sqrt()") {
            a = Some(insert("sqrt()", 1));
        }
        if big_button(ui, icons::FRACTION, "Fraction", true, "Fraction: ()/()") {
            a = Some(insert("()/()", 4));
        }
        if big_button(ui, icons::POWER, "Power", true, "Power: ^") {
            a = Some(insert("^", 0));
        }
        ui.vertical(|ui| {
            if small_button(ui, icons::FACTORIAL, "Factorial", true, "n!") {
                a = Some(insert("!", 0));
            }
            if small_button(
                ui,
                icons::FUNCTION,
                "Define",
                true,
                "Definition operator :=",
            ) {
                a = Some(insert(" := ", 0));
            }
            if small_button(ui, icons::MATH, "Evaluate", true, "Show result: =") {
                a = Some(insert(" =", 0));
            }
        });
    });
    group(ui, "Constants & Greek", |ui| {
        if big_button(ui, icons::PI, "Pi", true, "Insert π") {
            a = Some(insert("π", 0));
        }
        let letters = [
            ["π", "α", "β", "γ", "δ", "ε"],
            ["θ", "λ", "μ", "ρ", "σ", "τ"],
            ["φ", "ω", "Δ", "Σ", "Ω", "e"],
        ];
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            for row in letters {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 1.0;
                    for l in row {
                        if glyph_button(ui, l) {
                            a = Some(insert(l, 0));
                        }
                    }
                });
            }
        });
    });
    group(ui, "Functions", |ui| {
        let common = [
            ["sin", "cos", "tan"],
            ["ln", "log", "exp"],
            ["abs", "max", "if"],
        ];
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            for row in common {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 1.0;
                    for f in row {
                        if text_button(ui, f, 34.0) {
                            a = Some(insert(&format!("{f}()"), 1));
                        }
                    }
                });
            }
        });
        ui.vertical(|ui| {
            ui.add_space(2.0);
            ui.menu_button(RichText::new("All functions ▾"), |ui| {
                egui::ScrollArea::vertical()
                    .max_height(320.0)
                    .show(ui, |ui| {
                        for b in engine::builtins::BUILTINS {
                            let r = ui.button(b.signature).on_hover_text(b.description);
                            if r.clicked() {
                                a = Some(insert(&format!("{}()", b.name), 1));
                                ui.close();
                            }
                        }
                    });
            });
        });
    });
    group(ui, "Math font", |ui| {
        if let Some(choice) = font_menu(ui, c) {
            a = Some(Action::MathFont(choice));
        }
    });
    a
}

/// The six texts of the header and footer, the details they show, and on/off.
fn header_tab(ui: &mut Ui, c: &RibbonContext) -> Option<Action> {
    let mut a = None;
    let mut r = c.report.clone();
    let field = |ui: &mut Ui, v: &mut String, id: egui::Id, w: f32, hint: &str| {
        let edit = egui::TextEdit::singleline(v)
            .id(id)
            .desired_width(w)
            .margin(egui::Margin::symmetric(4, 1))
            .hint_text(hint);
        ui.add_sized([w, SMALL_H - 2.0], edit)
    };
    let row_label = |ui: &mut Ui, w: f32, text: &str| {
        let (rect, _) = ui.allocate_exact_size(vec2(w, SMALL_H - 2.0), Sense::hover());
        ui.painter().text(
            rect.left_center(),
            Align2::LEFT_CENTER,
            text,
            FontId::proportional(12.5),
            ui.visuals().text_color(),
        );
    };
    group(ui, "Show", |ui| {
        let (header, footer) = (r.has_header(), r.has_footer());
        if toggle_button(
            ui,
            icons::HEADER,
            "Header",
            header,
            "Show the header on every page, in page view, PDF, Word and HTML. Switched off, its texts are kept",
        ) {
            r.show_header(!header);
        }
        if toggle_button(
            ui,
            icons::FOOTER,
            "Footer",
            footer,
            "Show the footer on every page. Switched off, its texts are kept",
        ) {
            r.show_footer(!footer);
        }
    });
    let texts = |k: usize| egui::Id::unique(("vnomen-header-text", k));
    let last = egui::Id::unique("vnomen-header-last");
    group(ui, "Texts", |ui| {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing = vec2(4.0, 2.0);
            ui.horizontal(|ui| {
                row_label(ui, 44.0, "");
                for name in ["Left", "Centre", "Right"] {
                    row_label(ui, 112.0, name);
                }
            });
            let (header, footer) = (r.has_header(), r.has_footer());
            let lines = [
                ("Header", &mut r.header, header, 0),
                ("Footer", &mut r.footer, footer, 3),
            ];
            for (name, line, shown, first) in lines {
                ui.horizontal(|ui| {
                    row_label(ui, 44.0, name);
                    // greyed while switched off, but an empty line can be typed in
                    let blank = line.iter().all(|t| t.trim().is_empty());
                    ui.add_enabled_ui(shown || blank, |ui| {
                        for (k, text) in line.iter_mut().enumerate() {
                            let resp = field(ui, text, texts(first + k), 112.0, "");
                            if resp.has_focus() {
                                ui.data_mut(|d| d.insert_temp(last, first + k));
                            }
                        }
                    });
                });
            }
            // typing in an empty line that was switched off shows it
            if r.header != c.report.header && !header {
                r.header_off = false;
            }
            if r.footer != c.report.footer && !footer {
                r.footer_off = false;
            }
        });
        ui.vertical(|ui| {
            ui.menu_button("Insert field", |ui| {
                for (name, what) in engine::report::FIELDS {
                    if ui
                        .button(format!("{name}  {what}"))
                        .on_hover_text("Goes into the text you typed in last")
                        .clicked()
                    {
                        let k = ui.data(|d| d.get_temp::<usize>(last)).unwrap_or(1);
                        let line = if k < 3 { &mut r.header } else { &mut r.footer };
                        insert_at_caret(ui.ctx(), texts(k), &mut line[k % 3], name);
                        if k < 3 {
                            r.header_off = false;
                        } else {
                            r.footer_off = false;
                        }
                        ui.close();
                    }
                }
            });
            if ui
                .button("Standard layout")
                .on_hover_text("Project, title and date above; author, file and page number below")
                .clicked()
            {
                r.standard_layout();
            }
        });
    });
    group(ui, "Project details", |ui| {
        let id = |k: usize| egui::Id::unique(("vnomen-header-detail", k));
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing = vec2(4.0, 2.0);
            for (k, name, hint, text) in [
                (0, "Project", "", &mut r.project),
                (1, "Title", "the file name", &mut r.title),
                (2, "Author", "", &mut r.author),
            ] {
                ui.horizontal(|ui| {
                    row_label(ui, 44.0, name);
                    field(ui, text, id(k), 140.0, hint);
                });
            }
        });
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            row_label(ui, 90.0, "Date");
            let mut today = r.date.is_none();
            if ui
                .tick(&mut today, "Today")
                .on_hover_text("The day the page is shown, printed or exported")
                .changed()
            {
                r.date = (!today).then(engine::date::today);
            }
            match &mut r.date {
                Some(d) => {
                    field(ui, d, id(3), 90.0, "");
                }
                None => {
                    ui.weak(engine::date::today());
                }
            }
        });
    });
    group(ui, "Page", |ui| {
        ui.vertical(|ui| {
            let mut paged = c.page_view;
            if ui
                .tick(&mut paged, "Page view")
                .on_hover_text("Show the worksheet as sheets of paper, with the header and footer on each")
                .changed()
            {
                a = Some(Action::TogglePageView);
            }
            if small_button(
                ui,
                icons::PAGE_SETUP,
                "Page setup",
                true,
                "Paper size, orientation and margins",
            ) {
                a = Some(Action::PageSetup);
            }
            let warn = RichText::new("Use 20 mm").color(ui.visuals().warn_fg_color);
            if c.header_tight
                && ui
                    .button(warn)
                    .on_hover_text("The margins are tight for a header or footer: make the top and bottom ones 20 mm")
                    .clicked()
            {
                a = Some(Action::HeaderMargins);
            }
        });
    });
    if r != c.report {
        a = Some(Action::SetReport(Box::new(r)));
    }
    a
}

/// Put `piece` where the caret of text field `id` was last, or at the end.
fn insert_at_caret(ctx: &egui::Context, id: egui::Id, text: &mut String, piece: &str) {
    let length = text.chars().count();
    let at = egui::TextEdit::load_state(ctx, id)
        .and_then(|s| s.cursor.char_range())
        .map_or(length, |r| r.primary.index.0.min(length));
    let byte = text.char_indices().nth(at).map_or(text.len(), |(b, _)| b);
    text.insert_str(byte, piece);
}

fn view_tab(ui: &mut Ui, c: &RibbonContext) -> Option<Action> {
    let mut a = None;
    group(ui, "Page zoom", |ui| {
        if big_button(
            ui,
            icons::ZOOM_IN,
            "Zoom in",
            true,
            "Zoom the page in 10 % (Ctrl + Plus, Ctrl + wheel)",
        ) {
            a = Some(Action::ZoomIn);
        }
        if big_button(
            ui,
            icons::ZOOM_OUT,
            "Zoom out",
            true,
            "Zoom the page out 10 % (Ctrl + Minus)",
        ) {
            a = Some(Action::ZoomOut);
        }
        if big_button(
            ui,
            icons::ZOOM_RESET,
            "100 %",
            true,
            "Page at 100 % (Ctrl + 0)",
        ) {
            a = Some(Action::ZoomReset);
        }
    });
    group(ui, "Interface size", |ui| {
        ui.vertical(|ui| {
            ui.add_space(6.0);
            let name = |s: f32| if (s - 1.0).abs() < 1e-3 { "100 % (as the system)".to_string() } else { format!("{:.0} %", s * 100.0) };
            egui::ComboBox::from_id_salt("vnomen-ui-scale")
                .selected_text(name(c.ui_scale))
                .width(150.0)
                .show_ui(ui, |ui| {
                    for s in crate::UI_SCALES {
                        if ui.selectable_label((c.ui_scale - s).abs() < 1e-3, name(s)).clicked() {
                            a = Some(Action::UiScale(s));
                        }
                    }
                })
                .response
                .on_hover_text("Size of the ribbon, menus and panels. The page has its own zoom (bottom right).");
            ui.add_space(4.0);
            ui.weak(format!("System display scale: {:.0} %", c.os_scale * 100.0));
        });
    });
    group(ui, "Show", |ui| {
        if toggle_button(
            ui,
            icons::GRID,
            "Grid",
            c.grid,
            "Show the dot grid on the page",
        ) {
            a = Some(Action::ToggleGrid);
        }
        if toggle_button(
            ui,
            icons::NATURAL,
            "Natural view",
            c.natural,
            "Natural view: definitions read \"x = 5\" (no :=) and the = that shows a result is blue",
        ) {
            a = Some(Action::ToggleNatural);
        }
    });
    group(ui, "Sections", |ui| {
        if toggle_button(
            ui,
            icons::SECTIONS,
            "Sections",
            c.show_sections,
            "Show section lines, their names and the margin controls. Hidden, folded sections stay folded and are marked \"contains hidden item(s)\"",
        ) {
            a = Some(Action::ToggleSections);
        }
    });
    group(ui, "Page", |ui| {
        if toggle_button(
            ui,
            icons::PAGES,
            "Page view",
            c.page_view,
            "Show the worksheet as sheets of paper; regions are kept inside the margins",
        ) {
            a = Some(Action::TogglePageView);
        }
        if big_button(
            ui,
            icons::PAGE_SETUP,
            "Page setup",
            true,
            "Paper size, orientation and margins",
        ) {
            a = Some(Action::PageSetup);
        }
    });
    group(ui, "Appearance", |ui| {
        if big_button(ui, icons::THEME, "Theme", true, "Switch light / dark") {
            a = Some(Action::ToggleTheme);
        }
    });
    a
}

fn help_tab(ui: &mut Ui, c: &RibbonContext) -> Option<Action> {
    let mut a = None;
    group(ui, "Help", |ui| {
        if big_button(
            ui,
            icons::GUIDE,
            "User guide",
            true,
            "How to use vNomen, with examples, in your browser (F1). Works offline",
        ) {
            a = Some(Action::OpenGuide(None));
        }
        let label = if c.help_open { "Hide syntax" } else { "Syntax" };
        if big_button(
            ui,
            icons::HELP,
            label,
            true,
            "The syntax and function reference beside the page (Shift+F1). Variables & units: F3",
        ) {
            a = Some(Action::ToggleHelp);
        }
        if big_button(
            ui,
            icons::CLI,
            "CLI / AI",
            true,
            "How scripts and AI assistants use vNomen through vnomen-cli and MCP (user guide)",
        ) {
            a = Some(Action::OpenGuide(Some("agents")));
        }
        if big_button(
            ui,
            icons::ABOUT,
            "About",
            true,
            "What vNomen is, its licence (MIT) and the open-source work inside it",
        ) {
            a = Some(Action::About);
        }
    });
    a
}

// ── Building blocks ─────────────────────────────────────────────────

/// A ribbon group: its buttons, a caption underneath, and a separator.
fn group(ui: &mut Ui, title: &str, add: impl FnOnce(&mut Ui)) {
    ui.vertical(|ui| {
        let content = ui
            .horizontal(|ui| {
                ui.set_min_height(RIBBON_HEIGHT);
                ui.set_max_height(RIBBON_HEIGHT);
                ui.spacing_mut().item_spacing.y = 1.5;
                add(ui)
            })
            .response
            .rect;
        let (rect, _) = ui.allocate_exact_size(vec2(content.width(), 14.0), Sense::hover());
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            title,
            FontId::proportional(11.0),
            ui.visuals().weak_text_color(),
        );
    });
    ui.add(egui::Separator::default().vertical().spacing(10.0));
}

fn button_colors(ui: &Ui, enabled: bool) -> Color32 {
    if enabled {
        ui.visuals().text_color()
    } else {
        ui.visuals().weak_text_color().gamma_multiply(0.6)
    }
}

fn paint_hover(ui: &Ui, rect: Rect, resp: &egui::Response) {
    let over = resp.hovered() || resp.has_focus();
    let t = motion::ramp(ui.ctx(), resp.id.with("hover"), over, motion::FASTER);
    if t > 0.0 {
        let pressed = resp.is_pointer_button_down_on();
        let v = if pressed {
            &ui.visuals().widgets.active
        } else {
            &ui.visuals().widgets.hovered
        };
        let fill = if pressed { v.bg_fill } else { v.weak_bg_fill };
        let mut stroke = v.bg_stroke;
        stroke.color = stroke.color.gamma_multiply(t);
        ui.painter()
            .rect(rect, 4, fill.gamma_multiply(t), stroke, StrokeKind::Inside);
    }
}

/// Large button: 30 pt icon above a label.
fn big_button(
    ui: &mut Ui,
    icon: ImageSource<'static>,
    label: &str,
    enabled: bool,
    tip: &str,
) -> bool {
    let galley = ui.painter().layout_no_wrap(
        label.to_string(),
        FontId::proportional(12.0),
        Color32::PLACEHOLDER,
    );
    let size = vec2((galley.size().x + 14.0).max(50.0), BIG_H);
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(size, sense);
    let resp = resp.on_hover_text(crate::keys(tip));
    if ui.is_rect_visible(rect) {
        if enabled {
            paint_hover(ui, rect, &resp);
        }
        let color = button_colors(ui, enabled);
        let icon_rect =
            Rect::from_center_size(pos2(rect.center().x, rect.top() + 22.0), Vec2::splat(30.0));
        icons::paint(ui, icon, icon_rect, color, enabled);
        let text_pos = Pos2::new(
            rect.center().x - galley.size().x / 2.0,
            rect.bottom() - galley.size().y - 5.0,
        );
        ui.painter().galley(text_pos, galley, color);
    }
    enabled && resp.clicked()
}

/// A big button that stays highlighted while its setting is on.
fn toggle_button(
    ui: &mut Ui,
    icon: ImageSource<'static>,
    label: &str,
    on: bool,
    tip: &str,
) -> bool {
    let at = ui.cursor().min;
    let clicked = big_button(ui, icon, label, true, tip);
    if on {
        let rect = Rect::from_min_size(at, vec2(ui.min_rect().max.x - at.x, BIG_H));
        ui.painter().rect(
            rect.shrink(1.0),
            4,
            crate::palette::accent().gamma_multiply(0.16),
            Stroke::new(1.0, crate::palette::accent().gamma_multiply(0.6)),
            egui::StrokeKind::Inside,
        );
    }
    clicked
}

/// A big button with three states: on (all), off (none) or mixed (some),
/// marked like a half-ticked check box.
fn tri_button(
    ui: &mut Ui,
    icon: ImageSource<'static>,
    label: &str,
    on: usize,
    total: usize,
    tip: &str,
) -> bool {
    let at = ui.cursor().min;
    let clicked = big_button(ui, icon, label, total > 0, tip);
    let rect = Rect::from_min_size(at, vec2(ui.min_rect().max.x - at.x, BIG_H)).shrink(1.0);
    if total > 0 && on == total {
        ui.painter().rect(
            rect,
            4,
            crate::palette::accent().gamma_multiply(0.16),
            Stroke::new(1.0, crate::palette::accent().gamma_multiply(0.6)),
            egui::StrokeKind::Inside,
        );
    } else if on > 0 {
        ui.painter().rect(
            rect,
            4,
            crate::palette::accent().gamma_multiply(0.06),
            Stroke::new(1.0, crate::palette::accent().gamma_multiply(0.45)),
            egui::StrokeKind::Inside,
        );
        // a small "partly" badge in the corner
        let badge =
            Rect::from_min_size(pos2(rect.max.x - 13.0, rect.min.y + 3.0), vec2(10.0, 10.0));
        ui.painter()
            .rect_filled(badge, 2, crate::palette::accent().gamma_multiply(0.85));
        ui.painter().line_segment(
            [
                pos2(badge.min.x + 2.5, badge.center().y),
                pos2(badge.max.x - 2.5, badge.center().y),
            ],
            Stroke::new(1.5, Color32::WHITE),
        );
    }
    clicked
}

/// Small button: 16 pt icon left of a label, three stack in one column.
fn small_button(
    ui: &mut Ui,
    icon: ImageSource<'static>,
    label: &str,
    enabled: bool,
    tip: &str,
) -> bool {
    let galley = ui.painter().layout_no_wrap(
        label.to_string(),
        FontId::proportional(12.5),
        Color32::PLACEHOLDER,
    );
    let size = vec2(galley.size().x + 30.0, SMALL_H);
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(size, sense);
    let resp = resp.on_hover_text(crate::keys(tip));
    if ui.is_rect_visible(rect) {
        if enabled {
            paint_hover(ui, rect, &resp);
        }
        let color = button_colors(ui, enabled);
        let icon_rect =
            Rect::from_center_size(pos2(rect.left() + 12.0, rect.center().y), Vec2::splat(16.0));
        icons::paint(ui, icon, icon_rect, color, enabled);
        let text_pos = pos2(rect.left() + 24.0, rect.center().y - galley.size().y / 2.0);
        ui.painter().galley(text_pos, galley, color);
    }
    enabled && resp.clicked()
}

/// Square button showing a single glyph (Greek letters). Fonts are vectors too.
fn glyph_button(ui: &mut Ui, glyph: &str) -> bool {
    text_button(ui, glyph, SMALL_H)
}

fn text_button(ui: &mut Ui, text: &str, width: f32) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(width, SMALL_H), Sense::click());
    let resp = resp.on_hover_text(format!("Insert {text}"));
    if ui.is_rect_visible(rect) {
        paint_hover(ui, rect, &resp);
        // units: kN*m → kN·m, m^2 → m²
        let label = text.replace('*', "·").replace("^2", "²").replace("^3", "³");
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(14.0),
            ui.visuals().text_color(),
        );
    }
    resp.clicked()
}

/// Which way an arrow points.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Arrow {
    Up,
    Down,
    Left,
    Right,
}

/// A small button with an arrow on it.
pub(crate) fn arrow_button(ui: &mut Ui, arrow: Arrow) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::click());
    paint_hover(ui, rect, &resp);
    paint_arrow(ui, rect.center(), arrow);
    resp
}

/// An arrowhead of line segments (no bitmap, no icon font needed).
fn paint_arrow(ui: &Ui, c: Pos2, arrow: Arrow) {
    let (long, short) = (4.5, 2.5);
    let (tip, side) = match arrow {
        Arrow::Up => (vec2(0.0, -short), vec2(long, 0.0)),
        Arrow::Down => (vec2(0.0, short), vec2(long, 0.0)),
        Arrow::Left => (vec2(-short, 0.0), vec2(0.0, long)),
        Arrow::Right => (vec2(short, 0.0), vec2(0.0, long)),
    };
    let stroke = Stroke::new(1.6, ui.visuals().text_color());
    for end in [c - tip - side, c - tip + side] {
        ui.painter().line_segment([end, c + tip], stroke);
    }
}
