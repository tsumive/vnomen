//! Presses every button of the ribbon, one after another, and looks at what it
//! asks for: nothing twice, and nothing of 0.5.1 lost.

use super::*;
use std::cell::Cell;
use std::collections::HashMap;

thread_local! {
    /// The button to press (counted from 0) and those passed; `None`: no presses.
    static PRESS: Cell<Option<(usize, usize)>> = const { Cell::new(None) };
}

pub(super) fn pressing() -> bool {
    PRESS.get().is_some()
}

/// Is the button being drawn the one to press?
pub(super) fn press_next() -> bool {
    let Some((which, passed)) = PRESS.get() else {
        return false;
    };
    PRESS.set(Some((which, passed + 1)));
    which == passed
}

fn context() -> RibbonContext {
    RibbonContext {
        can_undo: true,
        can_redo: true,
        has_selection: true,
        auto_calc: true,
        backstage_open: false,
        help_open: false,
        plot_selected: true,
        table: Some(TableContext {
            in_cell: true,
            rows: 3,
            cols: 3,
            header_rows: 1,
            borders: true,
            align: Default::default(),
        }),
        to_align: (3, 3),
        plot_form: Default::default(),
        plot_fonts: Default::default(),
        plot_traces: vec![("sin(x)".into(), engine::TraceStyle::Line)],
        ui_scale: 1.0,
        os_scale: 1.0,
        math_font: crate::fonts::BUILTIN.into(),
        grid: true,
        natural: false,
        page_view: false,
        page: Default::default(),
        report: Default::default(),
        header_tight: true,
        show_sections: true,
        fsa: (1, 2),
        font_names: None,
        text: Some(Default::default()),
        recent_fonts: Vec::new(),
    }
}

const TABS: [Tab; 11] = [
    Tab::Home,
    Tab::Insert,
    Tab::Math,
    Tab::Solve,
    Tab::Matrix,
    Tab::Units,
    Tab::Page,
    Tab::View,
    Tab::Help,
    Tab::Plot,
    Tab::Table,
];

/// Draw `tab` once: what it asks for, and its width.
fn draw(egui_ctx: &egui::Context, c: &RibbonContext, tab: Tab) -> (Option<Action>, f32) {
    let mut out = (None, 0.0);
    let input = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(3000.0, 800.0))),
        ..Default::default()
    };
    let mut done = egui_ctx.run_ui(input, |ui| {
        ui.horizontal(|ui| {
            let left = ui.cursor().min.x;
            out.0 = tab_commands(ui, c, tab);
            out.1 = ui.min_rect().max.x - left;
        });
    });
    done.textures_delta.clear();
    out
}

/// Every action of the ribbon, and the tabs it is on.
fn all_actions() -> HashMap<String, Vec<Tab>> {
    let (egui_ctx, mut c) = (egui::Context::default(), context());
    let mut found: HashMap<String, Vec<Tab>> = HashMap::new();
    // the Plot tab has other commands for a surface and for contours
    let forms = [PlotForm::Surface, PlotForm::Contour].map(|f| (Tab::Plot, f));
    for (tab, form) in TABS.map(|t| (t, PlotForm::Curve)).into_iter().chain(forms) {
        c.plot_form.0 = form;
        let mut here = std::collections::HashSet::new();
        for k in 0.. {
            PRESS.set(Some((k, 0)));
            let (action, _) = draw(&egui_ctx, &c, tab);
            let (_, passed) = PRESS.take().unwrap();
            if k >= passed {
                break;
            }
            let action = action.unwrap_or_else(|| panic!("button {k} of {tab:?} does nothing"));
            let name = name(&action);
            assert!(here.insert(name.clone()), "{name} is twice on {tab:?}");
            found.entry(name).or_default().push(tab);
        }
    }
    found
}

/// Without what depends on the state, and the spaces of inserted text.
fn name(a: &Action) -> String {
    match a {
        Action::Insert { text, .. } => format!("insert {}", text.trim()),
        Action::InsertUnit(u) => format!("unit {u}"),
        Action::SetReport(r) if r.has_header() => "Header".into(),
        Action::SetReport(_) => "Footer".into(),
        other => format!("{other:?}"),
    }
}

#[test]
fn each_command_is_on_the_ribbon_once() {
    let twice: Vec<_> = all_actions()
        .into_iter()
        .filter(|(_, tabs)| tabs.iter().any(|t| *t != tabs[0]))
        .collect();
    assert!(twice.is_empty(), "{twice:?}");
}

/// The commands of 0.5.1 (as its tabs had them), apart from these:
/// `transpose()` is `^T`, `:=` was there twice, Σ and Π were `sum(,k,1,n)`.
const OF_0_5_1: &str = "New|Open|Save|Print|Undo|Redo|Delete|CopyResults|Find|Recalculate|ToggleAutoCalc\
    |Text(Bold)|Text(Italic)|Text(Underline)|Text(Super)|Text(Sub)\
    |Text(Align(Left))|Text(Align(Center))|Text(Align(Right))|Text(Align(Justify))\
    |AddMath|AddText|InsertPlot(Curve)|InsertTable|InsertInclude|InsertPictureFile|PastePicture\
    |InsertMatrix { rows: 2, cols: 2 }|InsertMatrix { rows: 3, cols: 1 }\
    |MatrixEdit { row: true, add: true }|MatrixEdit { row: true, add: false }\
    |MatrixEdit { row: false, add: true }|MatrixEdit { row: false, add: false }\
    |PlotZoom(0.8)|PlotZoom(1.25)|PlotFit|PlotReset|PlotToggle { grid: true }|PlotToggle { grid: false }\
    |PlotStyle(None, Line)|PlotStyle(None, Dots)|PlotStyle(None, Both)|PlotOptions|PlotCopy\
    |ToggleFsaAll|NamesWindow|ConversionTable|Header|Footer|TogglePageView|PageSetup|HeaderMargins\
    |ZoomIn|ZoomOut|ZoomReset|ToggleGrid|ToggleNatural|ToggleSections|ToggleTheme\
    |OpenGuide(None)|OpenGuide(Some(\"agents\"))|ToggleHelp|About";

const INSERTED_0_5_1: &str = "sqrt() ()/() ^ ! := = π α β γ δ ε θ λ μ ρ σ τ φ ω Δ Σ Ω e \
    sin() cos() tan() ln() log() exp() abs() max() if(,,) line() for(k,1..n,) while(,) [ i re() im() arg() conj() \
    → expand() factor() simplify() integral(,x) substitute(,x,) solve(,x) solve(,x,0,10) polyroots() \
    integral(,x,0,1) diff(,x) \\sum \\prod == diff(,x,0) \
    det() inverse() ^T lsolve(,) identity() augment(,) stack(,) rows() cols() norm() cross(,) \
    .. range(,,) sum() mean() sort()";

const UNITS_0_5_1: &str = "mm cm m km in ft m^2 mm^2 ha g kg t s min h lb day Hz N kN MN kN*m N*m kgf kN/m lbf kip \
    Pa kPa MPa GPa bar atm N/mm^2 psi ksi plf klf psf ksf pcf kip*ft ton mph J kJ kWh W kW hp deg rad K";

#[test]
fn no_command_of_0_5_1_is_lost() {
    let now = all_actions();
    let mut before: Vec<String> = OF_0_5_1.split('|').map(str::to_string).collect();
    before.extend(
        INSERTED_0_5_1
            .split_whitespace()
            .map(|t| format!("insert {t}")),
    );
    before.extend(UNITS_0_5_1.split_whitespace().map(|u| format!("unit {u}")));
    let lost: Vec<_> = before.iter().filter(|a| !now.contains_key(*a)).collect();
    assert!(lost.is_empty(), "{lost:?}");
}

#[test]
fn each_tab_fits_a_1200_point_window() {
    let egui_ctx = egui::Context::default();
    crate::fonts::install(&egui_ctx, None);
    let c = context();
    let mut wide = Vec::new();
    for tab in TABS {
        draw(&egui_ctx, &c, tab); // the fonts are there from the second frame on
        let (_, width) = draw(&egui_ctx, &c, tab);
        println!("{tab:?}: {width:.0}");
        if width > 1184.0 {
            wide.push((tab, width));
        }
    }
    assert!(wide.is_empty(), "{wide:?}");
}

#[test]
fn plot_and_table_tabs_go_with_the_selection() {
    let egui_ctx = egui::Context::default();
    let mut ribbon = Ribbon {
        tab: Tab::Plot,
        from: Tab::Units,
        ..Default::default()
    };
    let mut show = |c: &RibbonContext| {
        let mut done = egui_ctx.run_ui(Default::default(), |ui| {
            ribbon.show(ui, c);
        });
        done.textures_delta.clear();
        ribbon.tab
    };
    let mut c = context();
    assert_eq!(show(&c), Tab::Plot);
    c.plot_selected = false;
    assert_eq!(show(&c), Tab::Units);
}
