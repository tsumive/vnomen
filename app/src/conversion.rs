//! Units → Conversion table: the engine's metric ↔ US customary table, with a
//! quick converter. Clicking a unit inserts it into the region being edited.

use eframe::egui::{self, RichText, Ui};
use engine::units::format_factor;

use crate::VnomenApp;
use crate::names::pretty_units;
use crate::ribbon::Action;

#[derive(Default)]
pub(crate) struct ConversionWindow {
    pub open: bool,
    filter: String,
    value: String,
    /// Row of the table used by the converter.
    row: usize,
    /// Convert US → metric instead.
    flip: bool,
}

impl VnomenApp {
    pub(crate) fn conversion_window(&mut self, ctx: &egui::Context) -> Option<Action> {
        if !self.conversion.open {
            return None;
        }
        let mut action = None;
        let mut open = true;
        let table = engine::conversions();
        crate::dialogs::tool_window(ctx, self.canvas_rect, "Unit conversion: metric and US customary", 660.0)
            .open(&mut open)
            .default_size([660.0, 540.0])
            .resizable(true)
            .show(ctx, |ui| {
                let w = &mut self.conversion;
                // ── quick converter ──
                ui.horizontal(|ui| {
                    if w.value.is_empty() {
                        w.value = "1".into();
                    }
                    ui.add(egui::TextEdit::singleline(&mut w.value).desired_width(80.0));
                    let c = &table[w.row.min(table.len() - 1)];
                    let (from, to) = if w.flip { (c.us, c.metric) } else { (c.metric, c.us) };
                    egui::ComboBox::from_id_salt("conv-row")
                        .selected_text(from)
                        .width(110.0)
                        .show_ui(ui, |ui| {
                            for (i, r) in table.iter().enumerate() {
                                let label = if w.flip { format!("{}  →  {}", r.us, r.metric) } else { format!("{}  →  {}", r.metric, r.us) };
                                ui.selectable_value(&mut w.row, i, label);
                            }
                        });
                    if ui.button("⇄").on_hover_text("Swap the direction").clicked() {
                        w.flip = !w.flip;
                    }
                    let factor = if w.flip { 1.0 / c.factor } else { c.factor };
                    let shown = match w.value.trim().replace(',', ".").parse::<f64>() {
                        Ok(x) => format!("= {} {to}", format_factor(x * factor)),
                        Err(_) => "type a number".into(),
                    };
                    ui.label(RichText::new(shown).strong());
                });
                ui.label(
                    RichText::new("In a worksheet: show any result in another unit after '=', e.g. M = kip*ft. Click a unit below to insert it.")
                        .weak()
                        .small(),
                );
                ui.separator();
                ui.horizontal(|ui| {
                    ui.label("Find");
                    ui.add(egui::TextEdit::singleline(&mut w.filter).hint_text("quantity or unit, e.g. moment, ksi").desired_width(220.0));
                });
                ui.add_space(4.0);
                let needle = w.filter.trim().to_lowercase();
                egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                    egui::Grid::new("conv-grid").striped(true).spacing([14.0, 4.0]).show(ui, |ui| {
                        for h in ["Quantity", "Metric", "", "US customary", "", ""] {
                            ui.label(RichText::new(h).strong());
                        }
                        ui.end_row();
                        let mut last = "";
                        for (i, c) in table.iter().enumerate() {
                            let hay = format!("{} {} {}", c.quantity, c.metric, c.us).to_lowercase();
                            if !needle.is_empty() && !hay.contains(&needle) {
                                continue;
                            }
                            ui.label(if c.quantity != last { c.quantity } else { "" });
                            last = c.quantity;
                            let mut unit = |ui: &mut Ui, u: &str| {
                                if ui.link(format!("1 {}", pretty_units(u))).on_hover_text("Insert this unit").clicked() {
                                    action = Some(Action::InsertUnit(u.to_string()));
                                }
                            };
                            unit(ui, c.metric);
                            ui.label(format!("= {} {}", format_factor(c.factor), pretty_units(c.us)));
                            unit(ui, c.us);
                            ui.label(format!("= {} {}", format_factor(1.0 / c.factor), pretty_units(c.metric)));
                            if ui.small_button("convert").on_hover_text("Use this row in the converter above").clicked() {
                                w.row = i;
                            }
                            ui.end_row();
                        }
                        if needle.is_empty() || "temperature".contains(&needle) {
                            ui.label("Temperature");
                            ui.label("°C → °F");
                            ui.label("°F = °C·9/5 + 32");
                            ui.label("°F → °C");
                            ui.label("°C = (°F − 32)·5/9");
                            ui.label(RichText::new("fahrenheit(c), celsius(f)").weak());
                            ui.end_row();
                        }
                    });
                });
            });
        self.conversion.open = open;
        action
    }
}
