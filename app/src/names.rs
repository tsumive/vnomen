//! Units → Variables & units: what the worksheet has defined so far (with
//! values, click to go there) and every unit the engine knows (click to insert).

use eframe::egui::{self, RichText};
use engine::ResultKind;

use crate::VnomenApp;
use crate::ribbon::Action;

#[derive(Default, PartialEq, Clone, Copy)]
enum Page {
    #[default]
    Variables,
    Units,
}

#[derive(Default)]
pub(crate) struct NamesWindow {
    pub open: bool,
    page: Page,
    filter: String,
}

impl NamesWindow {
    pub fn toggle(&mut self) {
        self.open = !self.open;
    }
}

impl VnomenApp {
    pub(crate) fn names_window(&mut self, ctx: &egui::Context) -> Option<Action> {
        if !self.names.open {
            return None;
        }
        let mut action = None;
        let mut goto = None;
        let mut open = true;
        // the definitions in calculation order: (region, y, name, value or parameters)
        let mut defs: Vec<(u64, f32, String, String, bool)> = Vec::new();
        // the worksheet's own units: (name, size in SI)
        let mut own_units: Vec<(String, String)> = Vec::new();
        for id in self.ws.evaluation_order() {
            let Some(r) = self.results.get(&id) else {
                continue;
            };
            let y = self
                .ws
                .regions
                .iter()
                .find(|g| g.id == id)
                .map_or(0.0, |g| g.y);
            match (r.kind, &r.name) {
                (ResultKind::Define, Some(name))
                    if r.text.as_deref().is_some_and(|t| t.starts_with("unit ")) =>
                {
                    let size = match (&r.display, &r.unit) {
                        (Some(d), Some(u)) => format!("{d} {u}"),
                        (Some(d), None) => d.clone(),
                        _ => String::new(),
                    };
                    own_units.push((name.clone(), size));
                }
                // "x := …", and "σ := F/A = MPa" (defined and shown, in its unit)
                (ResultKind::Define | ResultKind::Eval, Some(name)) => {
                    let value = match (&r.display, &r.unit) {
                        // 28 MPa as it was typed, not 28000000 Pa
                        _ if typed_quantity(&r.input).is_some() => {
                            typed_quantity(&r.input).unwrap_or_default().to_string()
                        }
                        (Some(d), Some(u)) => format!("{d} {u}"),
                        (Some(d), None) => d.clone(),
                        _ => r
                            .text
                            .as_deref()
                            .and_then(|t| t.split_once(":="))
                            .map(|(_, v)| v.trim().to_string())
                            .unwrap_or_default(),
                    };
                    defs.push((id, y, name.clone(), value, false));
                }
                (ResultKind::Function, Some(name)) => {
                    let head = r
                        .input
                        .split(":=")
                        .next()
                        .unwrap_or(name)
                        .trim()
                        .to_string();
                    defs.push((
                        id,
                        y,
                        head,
                        r.input
                            .split_once(":=")
                            .map(|(_, b)| b.trim().to_string())
                            .unwrap_or_default(),
                        true,
                    ));
                }
                _ => {}
            }
            // the definitions an include brought in, at the include's place
            for d in r.included.iter().flatten() {
                use engine::include::DefinitionKind as K;
                match d.kind {
                    K::Unit => own_units.push((d.name.clone(), d.value.clone())),
                    k => defs.push((id, y, d.head.clone(), d.value.clone(), k == K::Function)),
                }
            }
        }
        crate::dialogs::tool_window(ctx, self.canvas_rect, "Variables & units", 460.0)
            .open(&mut open)
            .default_size([460.0, 520.0])
            .resizable(true)
            .show(ctx, |ui| {
                let w = &mut self.names;
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut w.page, Page::Variables, format!("Variables ({})", defs.len()));
                    ui.selectable_value(&mut w.page, Page::Units, format!("Units ({})", engine::units::UNITS.len() + own_units.len()));
                    ui.add_space(12.0);
                    ui.add(egui::TextEdit::singleline(&mut w.filter).hint_text("Find").desired_width(160.0));
                });
                ui.separator();
                let needle = w.filter.trim().to_lowercase();
                let hit = |s: &str| needle.is_empty() || s.to_lowercase().contains(&needle);
                match w.page {
                    Page::Variables => {
                        ui.label(
                            RichText::new("Defined so far, top to bottom. Click a name to go to it. A variable may share its name with a unit: after a number (5 A) the name is the unit.")
                                .weak()
                                .small(),
                        );
                        ui.add_space(4.0);
                        // both ways: a wide row scrolls instead of fixing the window's smallest width
                        egui::ScrollArea::both().auto_shrink(false).show(ui, |ui| {
                            egui::Grid::new("names-vars").striped(true).spacing([16.0, 4.0]).show(ui, |ui| {
                                ui.label("");
                                ui.label(RichText::new("Name").strong());
                                ui.label(RichText::new("Value").strong());
                                ui.end_row();
                                let mut any = false;
                                for (id, y, name, value, function) in &defs {
                                    if !hit(name) && !hit(value) {
                                        continue;
                                    }
                                    any = true;
                                    let mut label = name_job(ui, name);
                                    if engine::is_unit(name) && !function {
                                        let font = egui::TextStyle::Body.resolve(ui.style());
                                        label.append("  (also a unit)", 0.0, egui::TextFormat::simple(font, egui::Color32::PLACEHOLDER));
                                    }
                                    small_badge(ui, if *function { crate::complete::Kind::Func } else { crate::complete::Kind::Var });
                                    if ui.link(label).on_hover_text("Go to this definition").clicked() {
                                        goto = Some((*id, *y));
                                    }
                                    // a long value (a big matrix) is cut short; all of it on hover
                                    let value = &if *function { value.clone() } else { pretty_units(value) };
                                    let short = shorten(value, 80);
                                    let text = if *function { RichText::new(&short).italics() } else { RichText::new(&short) };
                                    let shown = ui.label(text);
                                    if short != *value {
                                        shown.on_hover_text(value);
                                    }
                                    ui.end_row();
                                }
                                if !any {
                                    ui.label(RichText::new(if defs.is_empty() { "Nothing defined yet: type x := 5 (or x=5)" } else { "No match" }).weak());
                                    ui.end_row();
                                }
                            });
                            ui.add_space(8.0);
                            ui.label(RichText::new("Built in: π (pi), e, i (imaginary unit), NaN. Functions: Help → Syntax (Shift+F1).").weak().small());
                        });
                    }
                    Page::Units => {
                        ui.label(
                            RichText::new("Write a unit after a number (12 kN) or after '=' (M = kN*m). Prefixes k, M, G, m, µ, n work on the units marked SI. Define your own with unit tonf := 9.80665 kN. Click to insert.")
                                .weak()
                                .small(),
                        );
                        ui.add_space(4.0);
                        // both ways: a wide row scrolls instead of fixing the window's smallest width
                        egui::ScrollArea::both().auto_shrink(false).show(ui, |ui| {
                            egui::Grid::new("names-units").striped(true).spacing([16.0, 4.0]).show(ui, |ui| {
                                for h in ["", "Unit", "Name", "Quantity", "Prefixes"] {
                                    ui.label(RichText::new(h).strong());
                                }
                                ui.end_row();
                                for (name, size) in &own_units {
                                    if !hit(name) && !hit(size) {
                                        continue;
                                    }
                                    small_badge(ui, crate::complete::Kind::Unit);
                                    if ui.link(RichText::new(name).color(crate::palette::unit())).on_hover_text("Insert this unit").clicked() {
                                        action = Some(Action::InsertUnit(name.clone()));
                                    }
                                    ui.label(format!("= {size}"));
                                    ui.label(RichText::new("this worksheet").weak());
                                    ui.label("");
                                    ui.end_row();
                                }
                                for info in engine::units::UNITS {
                                    let quantity = quantity(&info.dim);
                                    if !hit(info.symbol) && !hit(info.name) && !hit(&quantity) {
                                        continue;
                                    }
                                    small_badge(ui, crate::complete::Kind::Unit);
                                    if ui.link(RichText::new(info.symbol).color(crate::palette::unit())).on_hover_text("Insert this unit").clicked() {
                                        action = Some(Action::InsertUnit(info.symbol.to_string()));
                                    }
                                    ui.label(info.name);
                                    ui.label(RichText::new(quantity).weak());
                                    ui.label(if info.prefixable { "SI" } else { "" });
                                    ui.end_row();
                                }
                            });
                        });
                    }
                }
            });
        self.names.open = open;
        if let Some((id, y)) = goto {
            self.show_region(id, y);
        }
        action
    }
}

/// The right side of `f_c := 28 MPa` when it is a number, with or without a
/// unit: `28 MPa`. `None` when there is something to calculate.
fn typed_quantity(input: &str) -> Option<&str> {
    let value = input.split_once(":=")?.1.trim();
    let digits = value.trim_start_matches(['-', '+']);
    let end = digits
        .find(|c: char| !c.is_ascii_digit() && c != '.')
        .unwrap_or(digits.len());
    if end == 0 {
        return None;
    }
    let mut unit = digits[end..].trim();
    // powers of ten: 2e5 N
    if let Some(rest) = unit.strip_prefix(['e', 'E']) {
        let exp = rest.trim_start_matches(['-', '+']);
        let n = exp.len() - exp.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        if n > 0 {
            unit = exp[n..].trim();
        }
    }
    let known = unit.is_empty()
        || unit.split(['*', '/', '·']).all(|part| {
            let name = part.trim().trim_matches(['(', ')']);
            let (name, power) = name.split_once('^').unwrap_or((name, "1"));
            engine::is_unit(name.trim()) && power.trim().parse::<i32>().is_ok()
        });
    known.then_some(value)
}

/// `kN*m/m^2` → `kN·m/m²`, as on the page.
pub(crate) fn pretty_units(value: &str) -> String {
    value
        .replace('*', "·")
        .replace("^2", "²")
        .replace("^3", "³")
}

/// `f_c(x)` with the c lowered, as on the page.
fn name_job(ui: &egui::Ui, name: &str) -> egui::text::LayoutJob {
    let font = egui::TextStyle::Body.resolve(ui.style());
    let normal = egui::TextFormat::simple(font.clone(), egui::Color32::PLACEHOLDER);
    let low = egui::TextFormat {
        font_id: egui::FontId::new(font.size * 0.75, font.family),
        valign: egui::Align::BOTTOM,
        ..normal.clone()
    };
    let mut job = egui::text::LayoutJob::default();
    for (text, lowered) in name_parts(name) {
        let format = if lowered { &low } else { &normal };
        job.append(text, 0.0, format.clone());
    }
    job
}

/// `f_c(x)` → `f`, `c` (lowered), `(x)`.
fn name_parts(name: &str) -> Vec<(&str, bool)> {
    let mut parts = Vec::new();
    let mut rest = name;
    while let Some((before, after)) = rest.split_once('_') {
        let end = after
            .find(|c: char| !c.is_alphanumeric() && c != '_')
            .unwrap_or(after.len());
        parts.push((before, false));
        parts.push((&after[..end], true));
        rest = &after[end..];
    }
    parts.push((rest, false));
    parts.retain(|(t, _)| !t.is_empty());
    parts
}

/// `text` cut to `max` characters, with "…" when it was longer.
fn shorten(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        text.to_string()
    } else {
        let mut s: String = text.chars().take(max).collect();
        s.push('…');
        s
    }
}

/// "force", "pressure", …: what a unit measures, or its base units.
pub(crate) fn quantity(dim: &engine::units::Dim) -> String {
    const NAMES: &[([i8; 7], &str)] = &[
        ([0; 7], "angle / number"),
        ([1, 0, 0, 0, 0, 0, 0], "length"),
        ([2, 0, 0, 0, 0, 0, 0], "area"),
        ([3, 0, 0, 0, 0, 0, 0], "volume"),
        ([0, 1, 0, 0, 0, 0, 0], "mass"),
        ([0, 0, 1, 0, 0, 0, 0], "time"),
        ([0, 0, -1, 0, 0, 0, 0], "frequency"),
        ([0, 0, 0, 1, 0, 0, 0], "electric current"),
        ([0, 0, 0, 0, 1, 0, 0], "temperature"),
        ([0, 0, 0, 0, 0, 1, 0], "amount of substance"),
        ([0, 0, 0, 0, 0, 0, 1], "luminous intensity"),
        ([1, 0, -1, 0, 0, 0, 0], "speed"),
        ([1, 0, -2, 0, 0, 0, 0], "acceleration"),
        ([1, 1, -2, 0, 0, 0, 0], "force"),
        ([0, 1, -2, 0, 0, 0, 0], "force per length"),
        ([-1, 1, -2, 0, 0, 0, 0], "pressure, stress"),
        ([-2, 1, -2, 0, 0, 0, 0], "force per volume"),
        ([-3, 1, 0, 0, 0, 0, 0], "density"),
        ([2, 1, -2, 0, 0, 0, 0], "energy, moment"),
        ([2, 1, -3, 0, 0, 0, 0], "power"),
        ([0, 0, 1, 1, 0, 0, 0], "electric charge"),
        ([2, 1, -3, -1, 0, 0, 0], "voltage"),
        ([2, 1, -3, -2, 0, 0, 0], "resistance"),
        ([-2, -1, 4, 2, 0, 0, 0], "capacitance"),
    ];
    NAMES
        .iter()
        .find(|(d, _)| d == dim)
        .map_or_else(|| engine::value::unit_name(dim), |(_, n)| (*n).to_string())
}

/// The VAR / UNIT badge as a grid cell.
fn small_badge(ui: &mut egui::Ui, kind: crate::complete::Kind) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(34.0, 18.0), egui::Sense::hover());
    crate::complete::badge(ui, rect, kind);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_are_shown_as_typed_when_there_is_nothing_to_calculate() {
        assert_eq!(typed_quantity("f_c := 28 MPa"), Some("28 MPa"));
        assert_eq!(typed_quantity("M := -320 kN*m"), Some("-320 kN*m"));
        assert_eq!(typed_quantity("E := 2e5 N/mm^2"), Some("2e5 N/mm^2"));
        assert_eq!(typed_quantity("n := 2"), Some("2"));
        for calculated in [
            "a := 2*b",
            "a := b",
            "a := 2 m*3",
            "a := 2 + 3",
            "a := (1+2) m",
        ] {
            assert_eq!(typed_quantity(calculated), None, "{calculated}");
        }
        assert_eq!(pretty_units("35 kN*m/m^2"), "35 kN·m/m²");
    }

    #[test]
    fn subscripts_of_names_are_lowered() {
        assert_eq!(name_parts("f_c"), [("f", false), ("c", true)]);
        assert_eq!(name_parts("L"), [("L", false)]);
        assert_eq!(
            name_parts("M_u(x_1)"),
            [
                ("M", false),
                ("u", true),
                ("(x", false),
                ("1", true),
                (")", false)
            ]
        );
    }
}
