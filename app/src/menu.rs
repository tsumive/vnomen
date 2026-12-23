//! Right-click menus, in the manner of Word's: an icon beside each command, its
//! shortcut at the right, roomy lines, groups with a heading, and choices of one
//! kind side by side as pictures.

use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, ImageSource, Margin, Popup, PopupCloseBehavior,
    Rect, Response, Role, Sense, Stroke, Style, TextStyle, Ui, WidgetInfo,
    containers::menu::{MenuConfig, SubMenu, menu_style},
    pos2, vec2,
};

use crate::{icons, motion};

type Icon = ImageSource<'static>;

/// Height of a line, width of the icon column, size of an icon.
const LINE: f32 = 30.0;
pub(crate) const COLUMN: f32 = 38.0;
const ICON: f32 = 19.0;
/// Between a command and its shortcut (or the arrow of a submenu).
const GAP: f32 = 28.0;
const MIN_WIDTH: f32 = 236.0;

fn look(style: &mut Style) {
    menu_style(style);
    style.spacing.item_spacing.y = 0.0;
    style.spacing.menu_margin = Margin::symmetric(4, 5);
    style.visuals.menu_corner_radius = CornerRadius::same(8);
}

/// The menu of a right click on `resp`, while it is open.
pub(crate) fn show(resp: &Response, add: impl FnOnce(&mut Ui)) {
    popup(resp, PopupCloseBehavior::CloseOnClick, add);
}

/// The same for a menu with a field to type in: a click inside leaves it open
/// (its commands close it themselves).
pub(crate) fn show_form(resp: &Response, add: impl FnOnce(&mut Ui)) {
    popup(resp, PopupCloseBehavior::CloseOnClickOutside, add);
}

fn popup(resp: &Response, close: PopupCloseBehavior, add: impl FnOnce(&mut Ui)) {
    Popup::context_menu(resp)
        .style(look)
        .close_behavior(close)
        .show(|ui| {
            ui.set_min_width(MIN_WIDTH);
            add(ui);
        });
}

/// A menu under a button, opened by a click on it.
pub(crate) fn under(button: &Response, add: impl FnOnce(&mut Ui)) {
    Popup::menu(button).style(look).show(|ui| {
        ui.set_min_width(150.0);
        add(ui);
    });
}

/// What stands at the right end of a line.
enum End<'a> {
    Shortcut(&'a str),
    Arrow,
}

fn line(ui: &mut Ui, icon: Option<Icon>, text: &str, end: End, enabled: bool) -> Response {
    let font = TextStyle::Body.resolve(ui.style());
    let color = if enabled {
        ui.visuals().strong_text_color()
    } else {
        ui.visuals().weak_text_color().gamma_multiply(0.7)
    };
    let label = ui
        .painter()
        .layout_no_wrap(text.to_string(), font.clone(), color);
    let shortcut = match end {
        End::Shortcut(s) if !s.is_empty() => Some(ui.painter().layout_no_wrap(
            crate::keys(s),
            FontId::new(font.size * 0.88, font.family),
            ui.visuals().weak_text_color(),
        )),
        _ => None,
    };
    let right = shortcut.as_ref().map_or(14.0, |g| g.size().x);
    let needed = COLUMN + label.size().x + GAP + right + 10.0;
    let width = if ui.is_sizing_pass() {
        needed.max(ui.min_rect().width())
    } else {
        needed.max(ui.available_width())
    };
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(vec2(width, LINE), sense);
    resp.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, text));
    hover(ui, rect, &resp, enabled);
    if let Some(icon) = icon {
        let at = Rect::from_center_size(
            pos2(rect.min.x + COLUMN / 2.0, rect.center().y),
            egui::Vec2::splat(ICON),
        );
        icons::paint_in_menu(ui, icon, at, color, enabled);
    }
    let y = |g: &egui::Galley| rect.center().y - g.size().y / 2.0;
    let p = ui.painter();
    p.galley(pos2(rect.min.x + COLUMN, y(&label)), label.clone(), color);
    if let Some(g) = shortcut {
        p.galley(pos2(rect.max.x - 10.0 - g.size().x, y(&g)), g, color);
    }
    if matches!(end, End::Arrow) {
        let (x, y) = (rect.max.x - 14.0, rect.center().y);
        p.line(
            vec![
                pos2(x - 2.0, y - 4.0),
                pos2(x + 2.0, y),
                pos2(x - 2.0, y + 4.0),
            ],
            Stroke::new(1.4, color),
        );
    }
    resp
}

fn hover(ui: &Ui, rect: Rect, resp: &Response, enabled: bool) {
    let over = enabled && (resp.hovered() || resp.has_focus());
    let t = motion::ramp(ui.ctx(), resp.id.with("hover"), over, motion::FASTER);
    let fill = crate::palette::accent().gamma_multiply(0.13 * t);
    ui.painter().rect_filled(rect, 5, fill);
}

/// A command. Closes the menu when clicked.
pub(crate) fn item(ui: &mut Ui, icon: Icon, text: &str, shortcut: &str) -> Response {
    item_if(ui, true, icon, text, shortcut)
}

pub(crate) fn item_if(
    ui: &mut Ui,
    enabled: bool,
    icon: Icon,
    text: &str,
    shortcut: &str,
) -> Response {
    let resp = line(ui, Some(icon), text, End::Shortcut(shortcut), enabled);
    if resp.clicked() {
        ui.close();
    }
    resp
}

/// A command that is on or off: a tick in the icon column when `on`.
pub(crate) fn check(ui: &mut Ui, on: bool, text: &str) -> Response {
    let resp = line(ui, None, text, End::Shortcut(""), true);
    if on {
        let c = pos2(resp.rect.min.x + COLUMN / 2.0, resp.rect.center().y);
        ui.painter().line(
            vec![
                c + vec2(-5.0, 0.0),
                c + vec2(-1.5, 4.0),
                c + vec2(5.5, -4.5),
            ],
            Stroke::new(1.8, crate::palette::accent()),
        );
    }
    if resp.clicked() {
        ui.close();
    }
    resp
}

/// A line that opens another menu beside it.
/// A click between its commands leaves it open: it may hold a field to type in.
pub(crate) fn submenu(ui: &mut Ui, icon: Icon, text: &str, add: impl FnOnce(&mut Ui)) {
    let resp = line(ui, Some(icon), text, End::Arrow, true);
    let config = MenuConfig::new()
        .style(look)
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside);
    SubMenu::new().config(config).show(ui, &resp, |ui| {
        ui.set_min_width(150.0);
        add(ui);
    });
}

/// A line between two groups, as wide as the texts.
pub(crate) fn separator(ui: &mut Ui) {
    let width = if ui.is_sizing_pass() {
        ui.min_rect().width()
    } else {
        ui.available_width()
    };
    let (rect, _) = ui.allocate_exact_size(vec2(width, 9.0), Sense::hover());
    let color = ui.visuals().widgets.noninteractive.bg_stroke.color;
    ui.painter().hline(
        rect.min.x + COLUMN..=rect.max.x,
        rect.center().y,
        Stroke::new(1.0, color),
    );
}

/// The name of a group (Word's "Paste Options:").
pub(crate) fn heading(ui: &mut Ui, text: &str, color: Option<Color32>) {
    let font = TextStyle::Body.resolve(ui.style());
    let color = color.unwrap_or(ui.visuals().strong_text_color());
    let g = ui.painter().layout_no_wrap(text.to_string(), font, color);
    let (rect, _) = ui.allocate_exact_size(vec2(COLUMN + g.size().x + 10.0, 26.0), Sense::hover());
    let at = pos2(rect.min.x + COLUMN, rect.center().y - g.size().y / 2.0);
    // twice, a hair apart: the interface font has no bold
    ui.painter().galley(at, g.clone(), color);
    ui.painter().galley(at + vec2(0.4, 0.0), g, color);
}

/// Choices side by side, each a picture over its name: (icon, name, tooltip,
/// can it be chosen). Returns the one clicked and closes the menu.
pub(crate) fn choices<const N: usize>(
    ui: &mut Ui,
    all: [(Icon, &str, &str, bool); N],
) -> Option<usize> {
    let mut clicked = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        ui.add_space(COLUMN - 12.0);
        for (k, (icon, name, tip, enabled)) in all.into_iter().enumerate() {
            let sense = if enabled {
                Sense::click()
            } else {
                Sense::hover()
            };
            let (rect, resp) = ui.allocate_exact_size(vec2(50.0, 46.0), sense);
            resp.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, tip));
            hover(ui, rect, &resp, enabled);
            let color = if enabled {
                ui.visuals().strong_text_color()
            } else {
                ui.visuals().weak_text_color().gamma_multiply(0.7)
            };
            let at = Rect::from_center_size(
                pos2(rect.center().x, rect.min.y + 16.0),
                egui::Vec2::splat(22.0),
            );
            icons::paint_in_menu(ui, icon, at, color, enabled);
            ui.painter().text(
                pos2(rect.center().x, rect.max.y - 9.0),
                Align2::CENTER_CENTER,
                name,
                FontId::proportional(11.0),
                color,
            );
            if resp.on_hover_text(tip).clicked() {
                clicked = Some(k);
            }
        }
    });
    if clicked.is_some() {
        ui.close();
    }
    clicked
}
