//! File → New: category tabs (Recent, Saved and the built-in categories of `file.newPresets`)
//! over a grid of preset cards, and a Preset Details column (name and Save Preset, size and
//! units, orientation, artboards, bleed, background contents and Advanced Options);
//! Close and Create. Advanced Options also contains multi-artboard arrangement and spacing.
//!
//! Fields: `file.new`'s params (`preset`, `name`, `width`, `height` (pt), `units`, `artboards`,
//! `artboardLayout`, `bleed`, `backgroundContents`, `colorMode`, `rasterEffectsPpi`,
//! `previewMode`), plus `category` (the tab), `advanced` (Advanced
//! Options open), `bleedLinked` and `presetName` (Save Preset's name). Setting `preset` fills the
//! fields from that preset; changing any of them afterwards makes the settings custom.

use serde_json::{Map, Value, json};
use vectorcraft_doc::Unit;
use vectorcraft_engine::cmd::newdoc::{self, ArtboardLayout, DocSettings, MAX_ARTBOARDS, PreviewMode, RASTER_PPI};

use super::{DialogSpec, form};
use crate::state::Dialog;
use crate::theme::{self, Tokens};
use crate::{VectorcraftApp, widgets};

pub(super) const KIND: &str = "newDocument";
pub(super) const SPEC: DialogSpec = DialogSpec::window(show, confirm);

/// The fields `file.new` takes.
const PARAMS: [&str; 12] = [
    "preset",
    "name",
    "width",
    "height",
    "units",
    "artboards",
    "artboardLayout",
    "bleed",
    "backgroundContents",
    "colorMode",
    "rasterEffectsPpi",
    "previewMode",
];
/// The preset the fields were last filled from (its fields as `apply` set them).
const APPLIED: &str = "__applied";
/// Save Preset's name field is showing.
const SAVING: &str = "__saving";
/// The units New Document offers (all ten).
const UNITS: [Unit; 10] = [
    Unit::Pixels,
    Unit::Points,
    Unit::Picas,
    Unit::Inches,
    Unit::Millimeters,
    Unit::Centimeters,
    Unit::Feet,
    Unit::Yards,
    Unit::Meters,
    Unit::FeetInches,
];
const BACKGROUNDS: [(&str, &str); 2] = [("transparent", "Transparent (Default)"), ("white", "White")];
const COLOR_MODES: [(&str, &str); 2] = [("rgb", "RGB Color"), ("cmyk", "CMYK Color")];
/// Width of the Preset Details column.
const DETAILS: f32 = 292.0;
/// Height of the dialog's content.
const HEIGHT: f32 = 464.0;
const WIDTH: f32 = 880.0;

/// Open New Document on the most recent settings (or Letter), named after the next untitled
/// document.
pub fn open(app: &mut VectorcraftApp) {
    let category = if app.session.prefs.recent_new_docs.is_empty() { "Print" } else { "Recent" };
    let first = newdoc::category(&app.session, category).and_then(|v| v.into_iter().next()).unwrap_or_default();
    let name = app.session.peek_untitled().replacen("Untitled", tl!("Untitled"), 1);
    let mut d = Dialog::new(KIND, json!({ "category": category, "name": name, "advanced": false }));
    apply(&mut d, &first);
    app.ui.dialog = Some(d);
}

/// Fill the fields from a preset.
fn apply(d: &mut Dialog, s: &DocSettings) {
    let v = settings_fields(s);
    d.fields.insert("bleedLinked".into(), json!(s.bleed.iter().all(|b| *b == s.bleed[0])));
    for (k, val) in &v {
        d.fields.insert(k.clone(), val.clone());
    }
    d.fields.insert(APPLIED.into(), Value::Object(v));
}

fn settings_fields(s: &DocSettings) -> Map<String, Value> {
    let Value::Object(mut v) = s.to_json() else { return Map::new() };
    for k in ["size", "orientation"] {
        v.remove(k);
    }
    if let Some(name) = v.remove("name") {
        v.insert("preset".into(), name);
    }
    v
}

fn selected_preset(d: &Dialog, s: &DocSettings) -> bool {
    d.fields.get(APPLIED).and_then(Value::as_object).is_some_and(|applied| *applied == settings_fields(s))
}

/// Keep the fields and the chosen preset in step: a new `preset` (also from `ui.dialog.set`) fills
/// the fields; a changed field makes the settings custom.
fn sync(app: &VectorcraftApp, d: &mut Dialog) {
    let preset = d.str("preset");
    match d.fields.get(APPLIED).and_then(Value::as_object) {
        Some(a) if a.get("preset").and_then(Value::as_str) == Some(preset.as_str()) => {
            // Unchanged fields keep the preset (falling through would apply it again).
            let edited = a.iter().any(|(k, v)| k != "preset" && d.fields.get(k) != Some(v));
            if edited {
                d.fields.insert("preset".into(), json!(""));
                d.fields.remove(APPLIED);
            }
        }
        _ if !preset.is_empty() => match newdoc::find(&app.session, &preset) {
            Some(s) => apply(d, &s),
            None => {
                d.fields.remove(APPLIED);
            }
        },
        _ => {}
    }
}

/// Create the document; the dialog stays open when that fails (bad size, …).
fn confirm(app: &mut VectorcraftApp, d: &Dialog) -> Result<Value, String> {
    let mut p: Map<String, Value> = PARAMS.iter().filter_map(|k| Some((k.to_string(), d.fields.get(*k)?.clone()))).collect();
    // Recent entries such as "Custom" aren't presets file.new knows.
    if newdoc::find(&app.session, &d.str("preset")).is_none() {
        p.remove("preset");
    }
    let r = app.run("file.new", Value::Object(p));
    if r.is_ok() {
        app.ui.dialog = None;
    }
    r
}

/// The units the size fields show.
fn unit(d: &Dialog) -> Unit {
    Unit::named(&d.str("units")).unwrap_or_default()
}

/// The artboard layout fields.
fn layout(d: &Dialog) -> (ArtboardLayout, u64, f64, bool) {
    let l = d.fields.get("artboardLayout");
    let get = |k: &str| l.and_then(|l| l.get(k));
    (
        get("layout").and_then(Value::as_str).and_then(ArtboardLayout::parse).unwrap_or_default(),
        get("columns").and_then(Value::as_u64).unwrap_or(1),
        get("spacing").and_then(Value::as_f64).unwrap_or(20.0),
        get("rightToLeft").and_then(Value::as_bool).unwrap_or(false),
    )
}

fn set_layout(d: &mut Dialog, key: &str, v: Value) {
    let mut l = d.fields.get("artboardLayout").cloned().filter(Value::is_object).unwrap_or_else(|| json!({}));
    l[key] = v;
    d.fields.insert("artboardLayout".into(), l);
}

/// The New Document dialog window `id` in the shared modal frame.
fn window(ctx: &egui::Context, id: &str, margin: i8, add: impl FnOnce(&mut egui::Ui)) {
    super::modal::show(ctx, id, egui::Id::new(("dialog", id)), 0.0, margin, add);
}

/// What the buttons of a window asked for.
#[derive(Default)]
struct Buttons {
    create: bool,
    close: bool,
    templates: bool,
}

impl Buttons {
    /// Act on the buttons (Enter also creates) once the window is drawn.
    fn finish(self, app: &mut VectorcraftApp, ctx: &egui::Context, d: Dialog) {
        let create =
            self.create || ctx.input(|i| i.key_pressed(egui::Key::Enter)) && ctx.memory(|m| m.focused().is_none()) && !egui::Popup::is_any_open(ctx);
        app.ui.dialog = Some(d);
        if self.close {
            app.ui.dialog = None;
        } else if self.templates {
            app.ui.dialog = None;
            if let Err(e) = app.run("file.newFromTemplate", json!({})) {
                app.status(e);
            }
        } else if create && let Err(e) = super::confirm(app) {
            app.status(e);
        }
    }
}

fn show(app: &mut VectorcraftApp, ctx: &egui::Context) {
    let Some(mut d) = app.ui.dialog.clone() else { return };
    // Older automation clients may still use the retired dialog's name.
    d.kind = KIND.into();
    sync(app, &mut d);
    let t = Tokens::get(ctx);
    let mut b = Buttons::default();
    let room = (ctx.content_rect().width() - 36.0).max(320.0);
    let count = newdoc::category(&app.session, &d.str("category")).map_or(0, |list| list.len());
    let preferred = if matches!(d.str("category").as_str(), "Recent" | "Saved") {
        (DETAILS + 72.0 + (count.clamp(1, 4) as f32 * 128.0 - 10.0)).max(600.0)
    } else {
        WIDTH
    };
    let width = room.min(preferred);
    let height = (ctx.content_rect().height() - 48.0).clamp(200.0, HEIGHT + 36.0);
    let stacked = room < 600.0 || room < 700.0 && height >= 440.0;
    window(ctx, KIND, 0, |ui| {
        super::modal::drag_band(ui, ui.max_rect().top() + 44.0);
        ui.spacing_mut().item_spacing.x = 0.0;
        if stacked {
            let preset_height = if height >= 440.0 { 190.0 } else { (height - 180.0).clamp(70.0, 150.0) };
            egui::Frame::NONE.inner_margin(egui::Margin::symmetric(18, 12)).show(ui, |ui| {
                ui.set_width(width - 36.0);
                ui.set_height(preset_height);
                b.create |= presets(app, ui, &mut d, true);
            });
            egui::Frame::NONE.fill(t.panel_darker).inner_margin(egui::Margin::same(18)).show(ui, |ui| {
                detail_pane(app, ui, &mut d, &mut b, width - 36.0, (height - preset_height - 60.0).max(72.0));
            });
        } else {
            ui.horizontal_top(|ui| {
                egui::Frame::NONE.inner_margin(egui::Margin { left: 22, right: 14, top: 14, bottom: 18 }).show(ui, |ui| {
                    ui.vertical(|ui| {
                        ui.set_width((width - DETAILS - 72.0).max(160.0));
                        ui.set_height(height - 32.0);
                        if height >= 360.0 {
                            ui.add(
                                egui::Label::new(egui::RichText::new(tl!("New file")).font(theme::semibold(18.0)).color(t.text_strong))
                                    .selectable(false),
                            );
                            ui.add_space(4.0);
                        }
                        b.create |= presets(app, ui, &mut d, false);
                    });
                });
                // Match the 16-point dialog's inside curve at both trailing corners.
                let corners = egui::CornerRadius { ne: 15, se: 15, ..egui::CornerRadius::ZERO };
                egui::Frame::NONE.fill(t.panel_darker).corner_radius(corners).inner_margin(egui::Margin::same(18)).show(ui, |ui| {
                    detail_pane(app, ui, &mut d, &mut b, DETAILS, height - 36.0);
                });
            });
        }
    });
    b.finish(app, ctx, d);
}

/// Only the fields scroll; the footer stays reachable when Advanced Options is open.
fn detail_pane(app: &mut VectorcraftApp, ui: &mut egui::Ui, d: &mut Dialog, b: &mut Buttons, width: f32, height: f32) {
    ui.vertical(|ui| {
        ui.set_width(width);
        ui.set_height(height);
        egui::ScrollArea::vertical().id_salt("newdoc-details").max_height(height - 44.0).auto_shrink([false, false]).show(ui, |ui| {
            // Keep the floating scrollbar off the fields, even before scrolling is needed.
            ui.set_width(width - 12.0);
            details(app, ui, d);
        });
        ui.separator();
        ui.add_space(5.0);
        footer(ui, b, "Create");
    });
}

/// Preset cards wrap on wide screens and form a horizontal strip above the details on narrow ones.
fn presets(app: &VectorcraftApp, ui: &mut egui::Ui, d: &mut Dialog, strip: bool) -> bool {
    let t = Tokens::get(ui.ctx());
    let names: Vec<&str> = newdoc::category_names().collect();
    let mut cat = names.iter().position(|n| n.eq_ignore_ascii_case(&d.str("category"))).unwrap_or(0);
    // A very short stacked layout uses two menus so page thumbnails cannot push out the fields.
    if strip && ui.available_height() < 170.0 {
        if let Some(name) =
            widgets::dropdown(ui, "newdoc-compact-category", names.get(cat).copied().unwrap_or("Recent"), &names, ui.available_width())
                .and_then(|i| names.get(i))
        {
            d.fields.insert("category".into(), json!(name));
        }
        let list = newdoc::category(&app.session, &d.str("category")).unwrap_or_default();
        let labels: Vec<String> = list.iter().map(|s| format!("{} · {}", preset_name(&s.name), s.size_label())).collect();
        let current = list.iter().position(|s| selected_preset(d, s)).unwrap_or(0);
        let shown = labels.get(current).map_or("", String::as_str);
        if let Some(s) =
            widgets::dropdown_names(ui, "newdoc-compact-preset", shown, &labels.iter().map(String::as_str).collect::<Vec<_>>(), ui.available_width())
                .and_then(|i| list.get(i))
        {
            apply(d, s);
        }
        return false;
    }
    let mut tab = None;
    let mut show_grid_heading = true;
    ui.horizontal(|ui| {
        let width = (ui.available_width() - 30.0).max(40.0);
        let tabs_width =
            names.iter().map(|name| ui.painter().layout_no_wrap(tl!(name).to_string(), theme::semibold(13.0), t.text).size().x).sum::<f32>()
                + names.len().saturating_sub(1) as f32 * 18.0;
        ui.allocate_ui(egui::vec2(width, 30.0), |ui| {
            if tabs_width <= width {
                tab = widgets::tab_bar(ui, &names, cat);
            } else {
                // A clipped strip left a fragment of the next translated category visible.
                // Keep the active category readable; the adjacent menu exposes every category.
                show_grid_heading = cat > 1;
                ui.add(
                    egui::Label::new(egui::RichText::new(tl!(names.get(cat).copied().unwrap_or("Recent"))).font(theme::semibold(13.0))).truncate(),
                );
            }
        });
        let more = widgets::icon_button(ui, "chevron-down", tl!("Document Categories"), false, 24.0);
        if let Some(chosen) = egui::Popup::menu(&more)
            .show(|ui| {
                names.iter().enumerate().find_map(|(i, name)| {
                    ui.selectable_label(i == cat, tl!(name)).clicked().then(|| {
                        ui.close();
                        i
                    })
                })
            })
            .and_then(|r| r.inner)
        {
            tab = Some(chosen);
        }
    });
    if let Some(i) = tab {
        d.fields.insert("category".into(), json!(names[i]));
        cat = i;
        ui.ctx().request_repaint();
    }
    let list = names.get(cat).and_then(|c| newdoc::category(&app.session, c)).unwrap_or_default();
    ui.add_space(8.0);
    if show_grid_heading {
        let heading = if cat == 0 {
            tl!("RECENT")
        } else if cat == 1 {
            tl!("SAVED")
        } else {
            tl!("BLANK DOCUMENT PRESETS")
        };
        ui.label(egui::RichText::new(format!("{heading} ({})", list.len())).font(theme::semibold(11.0)).color(t.text_dim));
        ui.add_space(6.0);
    }
    if list.is_empty() {
        let hint = if cat == 1 { tl!("Presets you save with the Save Preset button appear here.") } else { tl!("Documents you create appear here.") };
        ui.label(egui::RichText::new(hint).color(t.text_dim));
        return false;
    }
    let mut create = false;
    let scroll = if strip { egui::ScrollArea::horizontal() } else { egui::ScrollArea::vertical() };
    scroll.id_salt(("newdoc-presets", cat, strip)).max_height(ui.available_height()).auto_shrink([false, false]).show(ui, |ui| {
        let layout = egui::Layout::left_to_right(egui::Align::Min).with_main_wrap(!strip);
        ui.with_layout(layout, |ui| {
            ui.spacing_mut().item_spacing = egui::vec2(10.0, 10.0);
            for s in &list {
                let selected = selected_preset(d, s);
                let label = if cat == 0 && s.name == "Custom" { tl!("Custom") } else { preset_name(&s.name) };
                let card = preset_card_impl(ui, s, label, selected, true);
                if card.clicked() || card.double_clicked() {
                    apply(d, s);
                }
                create |= card.double_clicked();
            }
        });
    });
    create
}

/// Is `name` a built-in preset's? Those are ours (translated); Recent and Saved hold the names of
/// the user's documents and presets, shown as they are.
fn is_builtin_preset(name: &str) -> bool {
    newdoc::CATEGORIES.iter().any(|(_, _, _, presets)| presets.iter().any(|(n, ..)| *n == name))
}

/// A preset's name as shown: a built-in one translated, the user's as it is.
pub(crate) fn preset_name(name: &str) -> &str {
    if is_builtin_preset(name) { tl!(name) } else { name }
}

/// A preset card: a page-proportioned thumbnail, the name and the size (New Document, the Home
/// screen). Returns the card's response.
pub fn preset_card(ui: &mut egui::Ui, s: &DocSettings, selected: bool) -> egui::Response {
    preset_card_impl(ui, s, preset_name(&s.name), selected, false)
}

fn preset_card_impl(ui: &mut egui::Ui, s: &DocSettings, label: &str, selected: bool, compact: bool) -> egui::Response {
    let t = Tokens::get(ui.ctx());
    let size = if compact { egui::vec2(118.0, 126.0) } else { egui::vec2(146.0, 150.0) };
    let (r, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    let p = ui.painter();
    if resp.hovered() || selected {
        p.rect_filled(r, egui::CornerRadius::same(6), if selected { t.row_selected.gamma_multiply(0.45) } else { t.hover });
    }
    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, resp.enabled(), selected, format!("{label}, {}", s.size_label())));
    if resp.gained_focus() {
        resp.scroll_to_me(None);
    }
    if selected || resp.has_focus() {
        p.rect_stroke(r, egui::CornerRadius::same(6), egui::Stroke::new(2.0, t.accent), egui::StrokeKind::Inside);
    }
    let k = ((if compact { 50.0 } else { 60.0 }) / s.width.max(s.height).max(1e-9)) as f32;
    let page = egui::Rect::from_center_size(
        r.center_top() + egui::vec2(0.0, if compact { 42.0 } else { 48.0 }),
        egui::vec2((s.width as f32 * k).max(4.0), (s.height as f32 * k).max(4.0)),
    );
    p.rect_filled(page.translate(egui::vec2(2.0, 2.0)), 0.0, egui::Color32::from_black_alpha(80));
    p.rect_filled(page, 0.0, egui::Color32::WHITE);
    if !t.dark {
        // White paper still needs a visible edge on the light modal.
        p.rect_stroke(page, 0.0, egui::Stroke::new(1.0, t.text_dim.gamma_multiply(0.56)), egui::StrokeKind::Inside);
    }
    // The name on up to two lines, then the size.
    let mut job = egui::text::LayoutJob::single_section(
        label.to_string(),
        egui::TextFormat { font_id: theme::semibold(11.5), color: t.text_strong, ..Default::default() },
    );
    job.halign = egui::Align::Center;
    job.wrap = egui::text::TextWrapping { max_width: r.width() - 14.0, max_rows: 2, break_anywhere: false, overflow_character: Some('…') };
    let name = ui.fonts_mut(|f| f.layout_job(job));
    let name_h = name.size().y;
    let name_top = r.top() + if compact { 80.0 } else { 94.0 };
    p.galley(egui::pos2(r.center().x, name_top), name, t.text_strong);
    let mut job = egui::text::LayoutJob::simple(s.size_label(), egui::FontId::proportional(11.0), t.text_dim, r.width() - 12.0);
    job.halign = egui::Align::Center;
    job.wrap.max_rows = 1;
    let size = ui.fonts_mut(|f| f.layout_job(job));
    p.galley(egui::pos2(r.center().x, name_top + 4.0 + name_h), size, t.text_dim);
    resp.on_hover_text(label)
}

/// The Preset Details column.
fn details(app: &mut VectorcraftApp, ui: &mut egui::Ui, d: &mut Dialog) {
    let t = Tokens::get(ui.ctx());
    let width = ui.available_width();
    ui.spacing_mut().item_spacing = egui::vec2(8.0, 6.0);
    ui.label(egui::RichText::new(tl!("PRESET DETAILS")).font(theme::semibold(11.0)).color(t.text_dim));
    ui.add_space(8.0);
    let name = ui.label(egui::RichText::new(tl!("File Name:")).size(11.0).color(t.text_dim));
    ui.horizontal(|ui| {
        form::text_edit(ui, d, "name", width - 48.0).labelled_by(name.id);
        if widgets::icon_toggle(ui, "save", tl!("Save Preset"), d.bool(SAVING), 26.0).clicked() {
            let saving = !d.bool(SAVING);
            d.fields.insert(SAVING.into(), json!(saving));
            if saving && d.str("presetName").is_empty() {
                d.fields
                    .insert("presetName".into(), json!(tl!("Preset {}").replace("{}", &(app.session.prefs.new_doc_presets.len() + 1).to_string())));
            }
        }
    });
    if d.bool(SAVING) {
        save_row(app, ui, d);
    }
    ui.add_space(8.0);
    let unit = unit(d);
    let orientation_width = 54.0;
    let artboards_width = 84.0;
    let units_width = width - orientation_width - artboards_width - 16.0;
    ui.horizontal_top(|ui| {
        ui.allocate_ui_with_layout(egui::vec2(units_width, 46.0), egui::Layout::top_down(egui::Align::Min), |ui| {
            form::caption(ui, tl!("Units"));
            units_dropdown(ui, d, units_width + 4.0);
        });
        ui.allocate_ui_with_layout(egui::vec2(orientation_width, 46.0), egui::Layout::top_down(egui::Align::Min), |ui| {
            form::caption(ui, tl!("Orientation"));
            orientation(ui, d);
        });
        ui.allocate_ui_with_layout(egui::vec2(artboards_width, 46.0), egui::Layout::top_down(egui::Align::Min), |ui| {
            form::caption(ui, tl!("Artboards"));
            artboards(ui, d, artboards_width);
        });
    });
    ui.columns(2, |columns| {
        for (ui, (key, label)) in columns.iter_mut().zip([("width", tl!("Width")), ("height", tl!("Height"))]) {
            form::caption(ui, label);
            form::length(ui, d, key, unit, ui.available_width());
        }
    });
    ui.add_space(6.0);
    ui.add_space(8.0);
    form::caption(ui, tl!("Bleed"));
    form::bleed(ui, d, unit, (width - 48.0) / 4.0);
    ui.add_space(8.0);
    ui.columns(2, |columns| {
        form::caption(&mut columns[0], tl!("Color Mode"));
        let color_width = columns[0].available_width();
        let colors: Vec<(Value, String)> = COLOR_MODES.iter().map(|(v, l)| (json!(v), tl!(l).to_string())).collect();
        choice(&mut columns[0], d, "colorMode", &colors, color_width);

        form::caption(&mut columns[1], tl!("Background Contents"));
        let background_width = (columns[1].available_width() - 22.0 - columns[1].spacing().item_spacing.x - 6.0).max(54.0);
        background(&mut columns[1], d, background_width);
    });
    ui.add_space(8.0);
    ui.separator();
    advanced(ui, d, 90.0, width - 98.0);
}

fn footer(ui: &mut egui::Ui, b: &mut Buttons, create: &str) {
    ui.horizontal(|ui| {
        b.templates = widgets::icon_button(ui, "folder-open", tl!("New from Template"), false, 26.0).clicked();
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            b.create |= widgets::primary_button(ui, tl!(create)).clicked();
            ui.add_space(8.0);
            b.close = creation_secondary(ui, tl!("Close")).clicked();
        });
    });
}

fn creation_secondary(ui: &mut egui::Ui, text: &str) -> egui::Response {
    let t = Tokens::get(ui.ctx());
    let button = egui::Button::new(egui::RichText::new(text).font(theme::semibold(12.0)).color(t.text))
        .min_size(egui::vec2(72.0, 28.0))
        .corner_radius(14)
        .fill(t.hover)
        .stroke(egui::Stroke::new(1.0, t.divider));
    ui.add(button)
}

/// Save Preset: the preset's name, Save and Cancel.
fn save_row(app: &mut VectorcraftApp, ui: &mut egui::Ui, d: &mut Dialog) {
    let width = ui.available_width();
    ui.add_space(4.0);
    let name = ui.label(egui::RichText::new(tl!("Preset Name")).size(11.0).color(Tokens::get(ui.ctx()).text_dim));
    ui.horizontal(|ui| {
        let enter = form::text_edit(ui, d, "presetName", width - 144.0).labelled_by(name.id).lost_focus()
            && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
        if widgets::flat_button(ui, tl!("Save"), 54.0).clicked() || enter {
            let mut p: Map<String, Value> = PARAMS.iter().filter_map(|k| Some((k.to_string(), d.fields.get(*k)?.clone()))).collect();
            p.insert("name".into(), json!(d.str("presetName")));
            p.remove("preset");
            match app.run("file.newPresets.save", Value::Object(p)) {
                Ok(r) => {
                    d.fields.insert(SAVING.into(), json!(false));
                    d.fields.insert("category".into(), json!("Saved"));
                    d.fields.insert("preset".into(), r["name"].clone());
                    d.fields.remove(APPLIED);
                }
                Err(e) => app.status(e),
            }
        }
        if widgets::flat_button(ui, tl!("Cancel"), 60.0).clicked() {
            d.fields.insert(SAVING.into(), json!(false));
        }
    });
}

fn units_dropdown(ui: &mut egui::Ui, d: &mut Dialog, width: f32) {
    let labels = UNITS.map(Unit::label);
    if let Some(u) = widgets::dropdown(ui, "newdoc-units", unit(d).label(), &labels, width).and_then(|i| UNITS.get(i)) {
        d.fields.insert("units".into(), json!(u.label()));
    }
}

/// Portrait and landscape: choosing the other one swaps width and height.
fn orientation(ui: &mut egui::Ui, d: &mut Dialog) {
    let (w, h) = (d.f64("width", 612.0), d.f64("height", 792.0));
    let landscape = w > h;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        for (is_landscape, tip) in [(false, tl!("Portrait")), (true, tl!("Landscape"))] {
            if widgets::orientation_button(ui, is_landscape, landscape == is_landscape, tip) && landscape != is_landscape {
                d.fields.insert("width".into(), json!(h));
                d.fields.insert("height".into(), json!(w));
            }
        }
    });
}

fn artboards(ui: &mut egui::Ui, d: &mut Dialog, width: f32) {
    let n = d.f64("artboards", 1.0);
    ui.horizontal(|ui| {
        if let Some(v) = widgets::spin_plain(ui, "newdoc-artboards", n, "", 0, width, 1.0, 1.0, &[]) {
            d.fields.insert("artboards".into(), json!(v.round().clamp(1.0, MAX_ARTBOARDS as f64) as u64));
        }
    });
}

/// Background Contents with its chip: white, or white slashed in red for transparent.
fn background(ui: &mut egui::Ui, d: &mut Dialog, width: f32) {
    let t = Tokens::get(ui.ctx());
    let cur = d.str("backgroundContents");
    // The closed label is short enough to share a row without expanding the dialog.
    // The popup retains the full “Transparent (Default)” choice.
    let shown = if cur == "white" { "White" } else { "Transparent" };
    ui.horizontal(|ui| {
        if let Some((v, _)) = widgets::dropdown(ui, "newdoc-background", shown, &BACKGROUNDS.map(|b| b.1), width).and_then(|i| BACKGROUNDS.get(i)) {
            d.fields.insert("backgroundContents".into(), json!(v));
        }
        let (chip, _) = ui.allocate_exact_size(egui::vec2(22.0, 22.0), egui::Sense::hover());
        ui.painter().rect_filled(chip, 2.0, egui::Color32::WHITE);
        if cur != "white" {
            ui.painter().line_segment([chip.left_bottom(), chip.right_top()], egui::Stroke::new(1.5, t.bleed));
        }
        ui.painter().rect_stroke(chip, 2.0, egui::Stroke::new(1.0, t.input_border), egui::StrokeKind::Inside);
    });
}

/// A dropdown bound to `d.fields[key]` over (value, label) pairs.
fn choice(ui: &mut egui::Ui, d: &mut Dialog, key: &str, options: &[(Value, String)], width: f32) {
    let cur = d.fields.get(key).cloned().unwrap_or_default();
    let shown = options
        .iter()
        .find(|(v, _)| *v == cur || v.as_f64().is_some_and(|x| cur.as_f64() == Some(x)))
        .map_or_else(|| cur.to_string(), |(_, l)| l.clone());
    let labels: Vec<&str> = options.iter().map(|(_, l)| l.as_str()).collect();
    if let Some((v, _)) = widgets::dropdown(ui, ("newdoc", key), &shown, &labels, width).and_then(|i| options.get(i)) {
        d.fields.insert(key.into(), v.clone());
    }
}

/// Raster effects, preview and the arrangement of multiple artboards share the single dialog.
fn advanced(ui: &mut egui::Ui, d: &mut Dialog, label: f32, field: f32) {
    let open = d.bool("advanced");
    if widgets::section_toggle(ui, tl!("Advanced Options"), open) {
        d.fields.insert("advanced".into(), json!(!open));
    }
    if !open {
        return;
    }
    let ppi: Vec<(Value, String)> = RASTER_PPI.iter().map(|(v, l)| (json!(v), l.to_string())).collect();
    let previews: Vec<(Value, String)> =
        PreviewMode::ALL.iter().map(|m| (json!(m.id()), form::humanize(m.id()).trim_end_matches(':').to_string())).collect();
    for (key, name, options) in [("rasterEffectsPpi", tl!("Raster Effects"), &ppi), ("previewMode", tl!("Preview Mode"), &previews)] {
        widgets::label_row(ui, name, label, |ui| choice(ui, d, key, options, field + 4.0));
    }
    ui.add_space(8.0);
    ui.separator();
    arrangement(ui, d, label, field);
}

fn arrangement(ui: &mut egui::Ui, d: &mut Dialog, label: f32, field: f32) {
    let (lay, cols, spacing, rtl) = layout(d);
    let n = d.f64("artboards", 1.0);
    ui.add_enabled_ui(n > 1.0, |ui| {
        widgets::label_row(ui, tl!("Layout:"), label, |ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            for (l, icon) in [
                (ArtboardLayout::GridByRow, "dc-grid-view"),
                (ArtboardLayout::GridByColumn, "grid-3x3"),
                (ArtboardLayout::Row, "arrow-left-right"),
                (ArtboardLayout::Column, "arrow-up-down"),
            ] {
                if widgets::icon_button(ui, icon, l.label(), lay == l, 26.0).clicked() {
                    set_layout(d, "layout", json!(l.id()));
                }
            }
            ui.add_space(6.0);
            if widgets::icon_toggle(ui, "chevrons-left", tl!("Change to Right-to-Left Layout"), rtl, 26.0).clicked() {
                set_layout(d, "rightToLeft", json!(!rtl));
            }
        });
        widgets::label_row(ui, tl!("Spacing:"), label, |ui| {
            if let Some(v) = widgets::num_field(ui, "newdoc-spacing", Some(spacing), unit(d), field) {
                set_layout(d, "spacing", json!(v.max(0.0)));
            }
        });
        ui.add_enabled_ui(matches!(lay, ArtboardLayout::GridByRow | ArtboardLayout::GridByColumn), |ui| {
            widgets::label_row(ui, tl!("Columns:"), label, |ui| {
                if let Some(v) = widgets::spin_plain(ui, "newdoc-columns", cols as f64, "", 0, field, 1.0, 1.0, &[]) {
                    set_layout(d, "columns", json!(v.round().clamp(1.0, n) as u64));
                }
            });
        });
    });
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use vectorcraft_engine::Session;

    use crate::VectorcraftApp;

    #[test]
    fn detail_scrollbar_has_a_gutter_and_does_not_shift_the_dimension_fields() {
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        crate::theme::apply(&ctx, Default::default());
        let mut app = VectorcraftApp::new(Session::new(), Default::default());
        app.run("file.newDialog", json!({})).unwrap();
        let mut d = app.ui.dialog.take().unwrap();
        let mut dimensions = vec![];
        for advanced in [false, true] {
            d.fields.insert("advanced".into(), json!(advanced));
            let mut out = egui::FullOutput::default();
            for _ in 0..4 {
                out = ctx.run_ui(
                    egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(292.0, 428.0))), ..Default::default() },
                    |ui| super::detail_pane(&mut app, ui, &mut d, &mut super::Buttons::default(), 292.0, 428.0),
                );
                out.textures_delta.clear();
            }
            let t = crate::theme::Tokens::get(&ctx);
            for s in &out.shapes {
                if let egui::Shape::Rect(r) = &s.shape
                    && r.fill == t.input
                    && r.rect.width() > 30.0
                    && s.clip_rect.intersects(r.rect)
                {
                    assert!(r.rect.right() <= 280.1, "{advanced}: scrollbar overlaps {r:?}");
                }
            }
            let labels: Vec<_> = out
                .shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    egui::Shape::Text(t) if ["Width", "Height"].contains(&t.galley.text()) => Some(t.visual_bounding_rect()),
                    _ => None,
                })
                .collect();
            assert_eq!(labels.len(), 2);
            dimensions.push(labels);
        }
        assert_eq!(dimensions[0], dimensions[1]);
    }

    #[test]
    fn details_keep_separate_dimensions_and_align_advanced_fields() {
        for width in [276.0, 292.0, 360.0] {
            for unit in super::UNITS {
                let ctx = egui::Context::default();
                crate::theme::install_fonts(&ctx);
                crate::theme::apply(&ctx, Default::default());
                let mut app = VectorcraftApp::new(Session::new(), Default::default());
                app.run("file.newDialog", json!({})).unwrap();
                let mut d = app.ui.dialog.take().unwrap();
                d.fields.insert("advanced".into(), json!(true));
                d.fields.insert(super::SAVING.into(), json!(true));
                d.fields.insert("artboards".into(), json!(4));
                d.fields.insert("units".into(), json!(unit.label()));
                let mut out = egui::FullOutput::default();
                for _ in 0..4 {
                    out = ctx.run_ui(
                        egui::RawInput {
                            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, 1000.0))),
                            ..Default::default()
                        },
                        |ui| super::details(&mut app, ui, &mut d),
                    );
                    out.textures_delta.clear();
                }
                let t = crate::theme::Tokens::get(&ctx);
                let mut inputs: Vec<_> = out
                    .shapes
                    .iter()
                    .filter_map(|s| match &s.shape {
                        egui::Shape::Rect(r) if r.fill == t.input && r.rect.width() > 30.0 && r.rect.height() > 15.0 => Some(r.rect),
                        _ => None,
                    })
                    .collect();
                // Steppers and their text fields form one editing control.
                for rect in &mut inputs {
                    if let Some(stepper) = out.shapes.iter().find_map(|s| match &s.shape {
                        egui::Shape::Rect(r)
                            if r.fill == t.input
                                && (r.rect.width() - 16.0).abs() < 0.1
                                && (r.rect.right() - rect.left()).abs() < 0.1
                                && (r.rect.top() - rect.top()).abs() < 1.0 =>
                        {
                            Some(r.rect)
                        }
                        _ => None,
                    }) {
                        *rect = rect.union(stepper);
                    }
                }
                for rect in &inputs {
                    assert!(rect.left() >= 0.0 && rect.right() <= width + 0.1, "{width}/{unit:?}: {rect:?}");
                }
                let controls = ctx.viewport(|vp| {
                    vp.prev_pass
                        .widgets
                        .layers()
                        .flat_map(|(_, widgets)| widgets.iter())
                        .filter(|w| w.sense.senses_click())
                        .map(|w| w.rect)
                        .collect::<Vec<_>>()
                });
                for rect in controls {
                    assert!(rect.left() >= 0.0 && rect.right() <= width + 0.1, "control outside details at {width}/{unit:?}: {rect:?}");
                }
                let text = |label: &str| {
                    out.shapes
                        .iter()
                        .find_map(|s| match &s.shape {
                            egui::Shape::Text(t) if t.galley.text() == label => Some(t.visual_bounding_rect()),
                            _ => None,
                        })
                        .unwrap()
                };
                assert!(text("Units").bottom() < text("Width").top(), "choose units before entering dimensions");
                let dimensions: Vec<_> = inputs.iter().filter(|r| r.top() > text("Width").bottom() && r.bottom() < text("Bleed").top()).collect();
                assert_eq!(dimensions.len(), 2, "width and height have independent editing surfaces: {inputs:?}");
                assert!((dimensions[0].width() - dimensions[1].width()).abs() < 0.1);
                assert!(dimensions[1].left() - dimensions[0].right() >= 7.0);
                assert!((text("Width").left() - dimensions[0].left()).abs() < 1.0);
                assert!((text("Height").left() - dimensions[1].left()).abs() < 1.0);
                let advanced: Vec<_> = inputs.iter().filter(|r| r.top() > text("Advanced Options").bottom()).collect();
                assert_eq!(advanced.len(), 4, "two choices, spacing and columns: {advanced:?}");
                for pair in advanced.windows(2) {
                    assert!((pair[0].left() - pair[1].left()).abs() < 0.1, "advanced left edges: {advanced:?}");
                    assert!((pair[0].right() - pair[1].right()).abs() < 0.1, "advanced right edges: {advanced:?}");
                    assert!(pair[0].bottom() < pair[1].top());
                }
            }
        }
    }

    #[test]
    fn recent_presets_with_the_same_size_keep_distinct_settings_and_one_selection() {
        let first = vectorcraft_engine::cmd::newdoc::DocSettings { name: "Custom".into(), width: 595.276, height: 841.89, ..Default::default() };
        let mut metric = first.clone();
        metric.units = vectorcraft_doc::Unit::Millimeters;
        let mut boards = metric.clone();
        boards.artboards = 4;
        let mut bleed = metric.clone();
        bleed.bleed = [10.0; 4];
        let presets = [first, metric, boards, bleed];
        let mut d = crate::state::Dialog::new(super::KIND, json!({}));
        for (index, preset) in presets.iter().enumerate() {
            super::apply(&mut d, preset);
            let selected: Vec<_> = presets.iter().enumerate().filter(|(_, s)| super::selected_preset(&d, s)).map(|(i, _)| i).collect();
            assert_eq!(selected, [index]);
        }
    }

    #[test]
    fn bleed_captions_and_values_fit_without_overlapping_at_small_widths() {
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        for width in [220.0, 260.0, 292.0] {
            for unit in [vectorcraft_doc::Unit::Points, vectorcraft_doc::Unit::Millimeters] {
                let mut d = crate::state::Dialog::new(super::KIND, json!({"bleed": [0, 0, 0, 0]}));
                let mut out = egui::FullOutput::default();
                for _ in 0..4 {
                    out = ctx.run_ui(
                        egui::RawInput {
                            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, 160.0))),
                            ..Default::default()
                        },
                        |ui| {
                            super::form::bleed(ui, &mut d, unit, 52.0);
                        },
                    );
                    out.textures_delta.clear();
                }
                let texts: Vec<_> = out
                    .shapes
                    .iter()
                    .filter_map(|s| if let egui::Shape::Text(t) = &s.shape { Some((t.galley.text(), t.visual_bounding_rect())) } else { None })
                    .collect();
                let values: Vec<_> = texts.iter().filter(|(text, _)| *text == unit.format(0.0)).map(|(_, r)| *r).collect();
                assert_eq!(values.len(), 4, "{width}/{unit:?}: {texts:?}");
                let captions: Vec<_> = texts.iter().filter(|(text, _)| ["Top", "Bottom", "Left", "Right"].contains(text)).map(|(_, r)| *r).collect();
                assert_eq!(captions.len(), 4);
                for (caption, value) in captions.iter().zip(&values) {
                    assert!(caption.bottom() <= value.top(), "{width}: {caption:?} / {value:?}");
                    assert!(value.right() <= width && value.left() >= 0.0, "{width}: {value:?}");
                }
                for pair in values.windows(2) {
                    assert!(pair[0].right() < pair[1].left());
                }
            }
        }
    }

    #[test]
    fn linked_bleed_does_not_revert_when_tabbing_into_another_field() {
        use egui::{Event, Key, Modifiers, PointerButton, Pos2, Rect, vec2};
        for source in [0, 3] {
            let ctx = egui::Context::default();
            crate::theme::install_fonts(&ctx);
            let mut d = crate::state::Dialog::new(super::KIND, json!({"bleed": [0, 0, 0, 0]}));
            let draw = |d: &mut crate::state::Dialog, events: Vec<Event>| {
                let modifiers = events
                    .iter()
                    .find_map(|event| match event {
                        Event::Key { modifiers, .. } => Some(*modifiers),
                        _ => None,
                    })
                    .unwrap_or_default();
                let mut out = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(320.0, 160.0))),
                        events: std::iter::once(Event::ModifiersChanged(modifiers)).chain(events).collect(),
                        ..Default::default()
                    },
                    |ui| super::form::bleed(ui, d, vectorcraft_doc::Unit::Points, 52.0),
                );
                out.textures_delta.clear();
                out
            };
            for _ in 0..3 {
                draw(&mut d, vec![]);
            }
            let out = draw(&mut d, vec![]);
            let fields: Vec<_> = out
                .shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    egui::Shape::Text(t) if t.galley.text() == "0 pt" => Some(t.visual_bounding_rect().center()),
                    _ => None,
                })
                .collect();
            assert_eq!(fields.len(), 4);
            let at = fields[source];
            draw(&mut d, vec![Event::PointerMoved(at)]);
            for pressed in [true, false] {
                draw(&mut d, vec![Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE }]);
            }
            assert!(ctx.memory(|m| m.focused()).is_some(), "source {source} at {at:?}");
            let out = draw(&mut d, vec![Event::Text("3 mm".into())]);
            assert!(
                out.shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Text(t) if t.galley.text() == "3 mm")),
                "source {source}: typing reached the field"
            );
            if source == 3 {
                let at = fields[0];
                draw(&mut d, vec![Event::PointerMoved(at)]);
                for pressed in [true, false] {
                    draw(&mut d, vec![Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE }]);
                }
            }
            for _ in 0..3 {
                let modifiers = Modifiers::NONE;
                draw(
                    &mut d,
                    [true, false].map(|pressed| Event::Key { key: Key::Tab, physical_key: None, pressed, repeat: false, modifiers }).to_vec(),
                );
                draw(&mut d, vec![]);
                for v in super::form::bleed_values(&d) {
                    assert!((v - 3.0 * 72.0 / 25.4).abs() < 1e-6, "source {source}: {:?}", d.fields["bleed"]);
                }
            }
        }
    }

    #[test]
    fn narrow_and_short_dialogs_keep_the_footer_and_fields_inside_the_window() {
        for brightness in crate::theme::Brightness::ALL {
            for scale in [1.0, 2.0] {
                for (width, height) in [(400.0, 500.0), (640.0, 500.0), (800.0, 500.0), (400.0, 360.0), (640.0, 360.0), (800.0, 360.0)] {
                    let ctx = egui::Context::default();
                    crate::theme::install_fonts(&ctx);
                    crate::theme::apply(&ctx, brightness);
                    let mut app = VectorcraftApp::new(Session::new(), Default::default());
                    app.run("file.newDialog", json!({})).unwrap();
                    set(&mut app, "advanced", json!(true));
                    set(&mut app, super::SAVING, json!(true));
                    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, height));
                    let mut out = egui::FullOutput::default();
                    for _ in 0..4 {
                        let mut raw = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
                        raw.viewports.get_mut(&egui::ViewportId::ROOT).unwrap().native_pixels_per_point = Some(scale);
                        out = ctx.run_ui(raw, |ui| crate::dialogs::show(&mut app, ui.ctx()));
                        out.textures_delta.clear();
                    }
                    let rect = ctx.memory(|m| m.area_rect(egui::Id::new(("dialog", super::KIND)))).unwrap();
                    assert!(screen.contains_rect(rect), "{brightness:?}/{scale}/{width}x{height}: {rect:?}");
                    for label in ["Create", "Close"] {
                        let (clip, text) = out
                            .shapes
                            .iter()
                            .find_map(|s| match &s.shape {
                                egui::Shape::Text(t) if t.galley.text() == label => Some((s.clip_rect, t)),
                                _ => None,
                            })
                            .unwrap();
                        let bounds = text.galley.rect.translate(text.pos.to_vec2());
                        assert!(rect.contains_rect(bounds) && clip.contains_rect(bounds), "{width}: {label} clipped");
                    }
                }
            }
        }
    }

    #[test]
    fn keyboard_starts_at_the_name_and_enter_on_save_preset_does_not_create() {
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        let mut app = VectorcraftApp::new(Session::new(), Default::default());
        app.run("file.newDialog", json!({})).unwrap();
        let mut run = |events| {
            ctx.run_ui(egui::RawInput { events, ..Default::default() }, |ui| crate::dialogs::show(&mut app, ui.ctx())).textures_delta.clear();
        };
        for _ in 0..3 {
            run(vec![]);
        }
        run(vec![egui::Event::Text("Keyboard drawing".into())]);
        let key = |key| {
            [true, false].map(|pressed| egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: Default::default() }).to_vec()
        };
        run(key(egui::Key::Tab));
        run(key(egui::Key::Enter));
        assert_eq!(field(&app, "name"), "Keyboard drawing");
        assert_eq!(field(&app, super::SAVING), true);
        assert!(app.session.documents().is_empty());
    }

    #[test]
    fn escape_closes_only_the_top_layer_and_dialog_close_restores_focus() {
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        let invoker = egui::Id::new("new-document-invoker");
        let mut app = VectorcraftApp::new(Session::new(), Default::default());
        let draw = |app: &mut VectorcraftApp, events| {
            ctx.run_ui(egui::RawInput { events, ..Default::default() }, |ui| {
                ui.interact(egui::Rect::from_min_size(egui::pos2(10.0, 10.0), egui::vec2(100.0, 28.0)), invoker, egui::Sense::click());
                crate::shortcuts::handle(app, ui.ctx());
                crate::dialogs::show(app, ui.ctx());
            })
            .textures_delta
            .clear();
        };
        draw(&mut app, vec![]);
        ctx.memory_mut(|m| m.request_focus(invoker));
        app.run("file.newDialog", json!({})).unwrap();
        for _ in 0..3 {
            draw(&mut app, vec![]);
        }
        assert_ne!(ctx.memory(|m| m.focused()), Some(invoker));
        egui::Popup::open_id(&ctx, egui::Id::new("nested-preset-menu"));
        let escape =
            || vec![egui::Event::Key { key: egui::Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }];
        draw(&mut app, escape());
        assert!(app.ui.dialog.is_some());
        egui::Popup::close_all(&ctx);
        draw(&mut app, vec![]);
        draw(&mut app, escape());
        assert!(app.ui.dialog.is_none());
        draw(&mut app, vec![]);
        assert_eq!(ctx.memory(|m| m.focused()), Some(invoker));
        assert!(app.session.documents().is_empty());
    }

    #[test]
    fn category_names_never_paint_partially_clipped_in_compact_translated_dialogs() {
        let previous = crate::i18n::current();
        for code in ["en", "zh-hans", "fr"] {
            crate::i18n::set_current(crate::i18n::Lang::from_code(code).unwrap());
            for width in [640.0, 800.0, 1440.0] {
                let ctx = egui::Context::default();
                crate::theme::install_fonts(&ctx);
                let mut app = VectorcraftApp::new(Session::new(), Default::default());
                app.run("file.newDialog", json!({})).unwrap();
                for category in ["Recent", "Print", "Social"] {
                    set(&mut app, "category", json!(category));
                    let mut out = egui::FullOutput::default();
                    for _ in 0..4 {
                        out = ctx.run_ui(
                            egui::RawInput {
                                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, 600.0))),
                                ..Default::default()
                            },
                            |ui| crate::dialogs::show(&mut app, ui.ctx()),
                        );
                        out.textures_delta.clear();
                    }
                    let mut shown = 0;
                    for shape in &out.shapes {
                        if let egui::Shape::Text(text) = &shape.shape
                            && super::newdoc::category_names().any(|name| tl!(name) == text.galley.text())
                        {
                            let bounds = text.galley.rect.translate(text.pos.to_vec2());
                            assert!(shape.clip_rect.expand(1.0).contains_rect(bounds), "{code}/{width}/{category}: {:?}", text.galley.text());
                            shown += 1;
                        }
                    }
                    assert!(shown > 0, "the active category stays visible");
                }
            }
        }
        crate::i18n::set_current(previous);
    }

    #[test]
    fn choosing_a_hidden_category_closes_its_menu_without_creating_a_document() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        crate::theme::install_fonts(&ctx);
        let mut app = VectorcraftApp::new(Session::new(), Default::default());
        app.run("file.newDialog", json!({})).unwrap();
        let draw = |app: &mut VectorcraftApp, events| {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 500.0))),
                    events,
                    ..Default::default()
                },
                |ui| crate::dialogs::show(app, ui.ctx()),
            );
            out.textures_delta.clear();
            out
        };
        for _ in 0..3 {
            draw(&mut app, vec![]);
        }
        let out = draw(&mut app, vec![]);
        let update = out.platform_output.accesskit_update.unwrap();
        let button = update.nodes.iter().find(|(_, node)| node.label() == Some("Document Categories")).and_then(|(_, node)| node.bounds()).unwrap();
        let click = |app: &mut VectorcraftApp, at: egui::Pos2| {
            for pressed in [true, false] {
                draw(
                    app,
                    vec![
                        egui::Event::PointerMoved(at),
                        egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() },
                    ],
                );
            }
        };
        click(&mut app, egui::pos2(((button.x0 + button.x1) / 2.0) as f32, ((button.y0 + button.y1) / 2.0) as f32));
        assert!(egui::Popup::is_any_open(&ctx));
        let out = draw(&mut app, vec![]);
        let at = out
            .shapes
            .iter()
            .rev()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text() == "Social" => Some(t.visual_bounding_rect().center()),
                _ => None,
            })
            .unwrap();
        click(&mut app, at);
        draw(&mut app, vec![]);
        assert_eq!(field(&app, "category"), "Social");
        assert!(!egui::Popup::is_any_open(&ctx));
        assert!(app.ui.dialog.is_some() && app.session.documents().is_empty());
    }

    #[test]
    fn split_pane_background_follows_the_windows_rounded_inside_edge() {
        for scale in [1.0, 1.25, 2.0] {
            for height in [500.0, 900.0] {
                let ctx = egui::Context::default();
                crate::theme::install_fonts(&ctx);
                crate::theme::apply(&ctx, Default::default());
                ctx.global_style_mut(|style| style.animation_time = 0.0);
                let mut app = VectorcraftApp::new(Session::new(), Default::default());
                app.run("file.newDialog", json!({})).unwrap();
                set(&mut app, "advanced", json!(true));
                let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000.0, height));
                let mut last = None;
                for _ in 0..4 {
                    let mut input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
                    input.viewports.get_mut(&egui::ViewportId::ROOT).unwrap().native_pixels_per_point = Some(scale);
                    let mut out = ctx.run_ui(input, |ui| crate::dialogs::show(&mut app, ui.ctx()));
                    out.textures_delta.clear();
                    last = Some(out);
                }
                let outer = ctx.memory(|m| m.area_rect(egui::Id::new(("dialog", super::KIND)))).unwrap();
                let t = crate::theme::Tokens::get(&ctx);
                let pane = last
                    .unwrap()
                    .shapes
                    .into_iter()
                    .find_map(|s| match s.shape {
                        egui::Shape::Rect(r) if r.fill == t.panel_darker && r.rect.width() > super::DETAILS && r.rect.height() > 200.0 => Some(r),
                        _ => None,
                    })
                    .unwrap();
                assert!(outer.contains_rect(pane.rect));
                assert!((pane.rect.right() - (outer.right() - 1.0)).abs() < 1.0 / scale);
                assert!((pane.rect.top() - (outer.top() + 1.0)).abs() < 1.0 / scale);
                assert!((pane.rect.bottom() - (outer.bottom() - 1.0)).abs() < 1.0 / scale);
                assert!(pane.corner_radius.ne >= 4 && pane.corner_radius.se >= 4, "square pane covers the window's right corners");
                assert_eq!((pane.corner_radius.nw, pane.corner_radius.sw), (0, 0), "the internal divider stays straight");
            }
        }
    }

    #[test]
    fn the_default_dialog_is_compact_and_advanced_fields_do_not_expand_it() {
        for advanced in [false, true] {
            for saving in [false, true] {
                let ctx = egui::Context::default();
                crate::theme::install_fonts(&ctx);
                crate::theme::apply(&ctx, Default::default());
                let mut app = VectorcraftApp::new(Session::new(), Default::default());
                app.run("file.newDialog", json!({})).unwrap();
                set(&mut app, "advanced", json!(advanced));
                set(&mut app, super::SAVING, json!(saving));
                let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1440.0, 1000.0));
                for _ in 0..4 {
                    let mut out =
                        ctx.run_ui(egui::RawInput { screen_rect: Some(screen), ..Default::default() }, |ui| crate::dialogs::show(&mut app, ui.ctx()));
                    out.textures_delta.clear();
                }
                let rect = ctx.memory(|m| m.area_rect(egui::Id::new(("dialog", super::KIND)))).unwrap();
                assert!(rect.width() <= 890.0 && rect.height() <= 510.0, "{advanced}/{saving}: {rect:?}");
                assert!(screen.contains_rect(rect));
                let cards: Vec<_> = ctx.viewport(|vp| {
                    vp.prev_pass
                        .widgets
                        .layers()
                        .flat_map(|(_, widgets)| widgets.iter())
                        .filter(|w| w.sense.senses_click() && w.rect.size() == egui::vec2(118.0, 126.0))
                        .map(|w| w.rect)
                        .collect()
                });
                assert!(!cards.is_empty());
                assert!(cards.iter().all(|card| rect.contains_rect(*card)), "cards stay in the preset pane");
            }
        }
    }

    #[test]
    fn create_controls_stay_visible_on_short_screens() {
        for height in [500.0, 600.0] {
            let ctx = egui::Context::default();
            crate::theme::install_fonts(&ctx);
            crate::theme::apply(&ctx, Default::default());
            let mut app = VectorcraftApp::new(Session::new(), Default::default());
            app.run("file.newDialog", json!({})).unwrap();
            set(&mut app, "advanced", json!(true));
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, height));
            for (kind, label) in [(super::KIND, "Create"), ("newDocumentMore", "Create")] {
                app.ui.dialog.as_mut().unwrap().kind = kind.into();
                let mut found = false;
                for _ in 0..4 {
                    let mut out =
                        ctx.run_ui(egui::RawInput { screen_rect: Some(screen), ..Default::default() }, |ui| crate::dialogs::show(&mut app, ui.ctx()));
                    for shape in &out.shapes {
                        if let egui::Shape::Text(text) = &shape.shape
                            && text.galley.text() == label
                        {
                            assert!(screen.contains_rect(text.galley.rect.translate(text.pos.to_vec2())), "{kind}: create button outside screen");
                            found = true;
                        }
                    }
                    out.textures_delta.clear();
                }
                assert!(found, "{kind}: visible create button");
            }
        }
    }

    /// Cards translate the built-in presets' names only: Recent and Saved show the user's names.
    #[test]
    fn only_built_in_preset_names_are_translated() {
        assert!(super::is_builtin_preset("Letter") && super::is_builtin_preset("Phone 390×844"));
        assert!(!super::is_builtin_preset("Black") && !super::is_builtin_preset("Untitled-1"));
        assert_eq!(super::preset_name("Black"), "Black");
    }

    fn frame(app: &mut VectorcraftApp) -> egui::FullOutput {
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        crate::theme::apply(&ctx, Default::default());
        let raw = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 1000.0))), ..Default::default() };
        let mut out = ctx.run_ui(raw, |ui| crate::dialogs::show(app, ui.ctx()));
        out.textures_delta.clear();
        out
    }

    fn set(app: &mut VectorcraftApp, k: &str, v: serde_json::Value) {
        app.ui.dialog.as_mut().unwrap().fields.insert(k.into(), v);
    }

    fn field(app: &VectorcraftApp, k: &str) -> serde_json::Value {
        app.ui.dialog.as_ref().unwrap().fields.get(k).cloned().unwrap_or_default()
    }

    /// A double-click on a preset card creates the document from it (#663); a click only chooses it.
    #[test]
    fn a_double_clicked_preset_creates_the_document() {
        let mut app = VectorcraftApp::new(Session::new(), Default::default());
        app.run("file.newDialog", json!({})).unwrap();
        set(&mut app, "category", json!("Mobile"));
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        // Frames 50 ms apart, so two clicks a frame apart make a double-click.
        let mut time = 0.0;
        let mut run = |app: &mut VectorcraftApp, events| {
            time += 0.05;
            let screen_rect = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 1000.0)));
            let raw = egui::RawInput { screen_rect, events, time: Some(time), ..Default::default() };
            let mut out = ctx.run_ui(raw, |ui| crate::dialogs::show(app, ui.ctx()));
            out.textures_delta.clear();
            out
        };
        run(&mut app, vec![]);
        // The first card of the category, found by its size line.
        let card = |app: &mut VectorcraftApp, run: &mut dyn FnMut(&mut VectorcraftApp, Vec<egui::Event>) -> egui::FullOutput| {
            let out = run(app, vec![]);
            let mut texts = vec![];
            fn walk(s: &egui::Shape, out: &mut Vec<(String, egui::Rect)>) {
                match s {
                    egui::Shape::Text(t) => out.push((t.galley.text().to_string(), t.visual_bounding_rect())),
                    egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
                    _ => {}
                }
            }
            out.shapes.iter().for_each(|c| walk(&c.shape, &mut texts));
            texts.into_iter().find(|(t, _)| t.starts_with("Phone 393")).map(|(_, r)| r.center()).unwrap()
        };
        let at = card(&mut app, &mut run);
        let press = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        run(&mut app, vec![egui::Event::PointerMoved(at), press(true)]);
        run(&mut app, vec![press(false)]);
        assert!(app.ui.dialog.is_some() && app.session.documents().is_empty(), "a click only chooses it");
        assert!(field(&app, "preset").as_str().is_some_and(|p| p == "Phone 393×852"), "{:?}", field(&app, "preset"));
        run(&mut app, vec![press(true)]);
        run(&mut app, vec![press(false)]);
        assert!(app.ui.dialog.is_none(), "the double-click created it: {:?}", app.ui.status);
        assert_eq!(app.session.documents().len(), 1);
    }

    #[test]
    fn color_mode_is_visible_with_advanced_options_closed() {
        let mut app = VectorcraftApp::new(Session::new(), Default::default());
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000.0, 700.0));
        app.run("file.newDialog", json!({})).unwrap();
        for (kind, mode, label, actual) in
            [("Print", "cmyk", "CMYK Color", vectorcraft_doc::ColorMode::Cmyk), ("Web", "rgb", "RGB Color", vectorcraft_doc::ColorMode::Rgb)]
        {
            set(&mut app, "category", json!(kind));
            set(&mut app, "colorMode", json!(mode));
            set(&mut app, "advanced", json!(false));
            let mut d = app.ui.dialog.take().unwrap();
            let mut out = egui::FullOutput::default();
            for _ in 0..3 {
                out = ctx.run_ui(egui::RawInput { screen_rect: Some(screen), ..Default::default() }, |ui| super::details(&mut app, ui, &mut d));
                out.textures_delta.clear();
            }
            assert!(out.shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Text(t) if t.galley.text()==label)));
            app.ui.dialog = Some(d);
            crate::dialogs::confirm(&mut app).unwrap();
            assert_eq!(app.session.active().unwrap().doc.color_mode, actual);
            app.run("file.newDialog", json!({})).unwrap();
        }
    }

    #[test]
    fn a_preset_fills_the_details_and_create_makes_the_document() {
        let mut app = VectorcraftApp::new(Session::new(), Default::default());
        app.run("file.newDialog", json!({})).unwrap();
        frame(&mut app);
        assert_eq!((field(&app, "category"), field(&app, "preset"), field(&app, "name")), (json!("Print"), json!("Letter"), json!("Untitled-1")));
        // Choosing a preset (as `ui.dialog.set` does) fills the fields.
        set(&mut app, "category", json!("Film & Video"));
        set(&mut app, "preset", json!("4K UHD"));
        frame(&mut app);
        assert_eq!((field(&app, "width"), field(&app, "units"), field(&app, "colorMode")), (json!(3840.0), json!("Pixels"), json!("rgb")));
        set(&mut app, "artboards", json!(4));
        set(&mut app, "artboardLayout", json!({"layout": "gridByRow", "columns": 2, "spacing": 10}));
        set(&mut app, "bleed", json!([0, 0, 0, 0]));
        set(&mut app, "previewMode", json!("pixel"));
        set(&mut app, "backgroundContents", json!("white"));
        frame(&mut app);
        assert_eq!(field(&app, "preset"), json!(""), "editing makes the settings custom");
        crate::dialogs::confirm(&mut app).unwrap();
        assert!(app.ui.dialog.is_none());
        let st = app.session.active().unwrap();
        let rects: Vec<_> = st.doc.artboards.iter().map(|a| (a.rect.x0, a.rect.y0)).collect();
        assert_eq!(rects, [(0.0, 0.0), (3850.0, 0.0), (0.0, 2170.0), (3850.0, 2170.0)]);
        assert_eq!(st.doc.setup.background, vectorcraft_doc::Background::White);
        assert!(app.ui.view.pixel_preview, "Pixel preview mode");
        // Next time Recent opens on it.
        app.run("file.newDialog", json!({})).unwrap();
        assert_eq!((field(&app, "category"), field(&app, "name")), (json!("Recent"), json!("Untitled-2")));
        frame(&mut app);
    }

    #[test]
    fn every_category_draws_and_the_legacy_name_uses_the_single_dialog() {
        let mut app = VectorcraftApp::new(Session::new(), Default::default());
        app.run("file.newDialog", json!({})).unwrap();
        set(&mut app, "advanced", json!(true));
        for c in vectorcraft_engine::cmd::newdoc::category_names() {
            set(&mut app, "category", json!(c));
            let out = frame(&mut app);
            assert!(!out.shapes.is_empty());
        }
        app.ui.dialog.as_mut().unwrap().kind = "newDocumentMore".into();
        set(&mut app, "artboards", json!(3));
        frame(&mut app);
        assert_eq!(app.ui.dialog.as_ref().unwrap().kind, super::KIND);
        assert_eq!(field(&app, "artboards"), json!(3));
        // Save Preset.
        set(&mut app, "category", json!("Print"));
        set(&mut app, "preset", json!("A5"));
        frame(&mut app);
        let p = app.run("file.newPresets.save", json!({"name": "Zine", "preset": "A5"}));
        assert!(p.is_ok());
        app.ui.dialog.as_mut().unwrap().kind = super::KIND.into();
        set(&mut app, "category", json!("Saved"));
        set(&mut app, "preset", json!("Zine"));
        frame(&mut app);
        assert!((field(&app, "width").as_f64().unwrap() - 148.0 * 72.0 / 25.4).abs() < 1e-6, "A5 wide");
        crate::dialogs::confirm(&mut app).unwrap();
        assert_eq!(app.session.prefs.recent_new_docs[0].name, "Zine");
    }

    #[test]
    fn arrangement_controls_edit_the_fields_used_to_create_artboards() {
        use egui::{Event, PointerButton, Rect, vec2};
        let mut app = VectorcraftApp::new(Session::new(), Default::default());
        app.run("file.newDialog", json!({})).unwrap();
        set(&mut app, "artboards", json!(4));
        let mut dialog = app.ui.dialog.take().unwrap();
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        let mut draw = |events| {
            let screen_rect = Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(400.0, 300.0)));
            let mut out = ctx.run_ui(egui::RawInput { screen_rect, events, ..Default::default() }, |ui| {
                ui.set_width(super::DETAILS);
                ui.spacing_mut().item_spacing = vec2(6.0, 4.0);
                super::arrangement(ui, &mut dialog, 90.0, super::DETAILS - 96.0);
            });
            out.textures_delta.clear();
        };
        draw(vec![]);
        let buttons: Vec<Rect> = ctx.viewport(|vp| {
            vp.prev_pass
                .widgets
                .layers()
                .flat_map(|(_, w)| w.iter())
                .filter(|w| w.sense.senses_click() && w.rect.size() == vec2(26.0, 26.0))
                .map(|w| w.rect)
                .collect()
        });
        assert_eq!(buttons.len(), 5);
        let click = |at, draw: &mut dyn FnMut(Vec<Event>)| {
            draw(vec![Event::PointerMoved(at)]);
            for pressed in [true, false] {
                draw(vec![Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Default::default() }]);
            }
        };
        click(buttons[1].center(), &mut draw);
        click(buttons[4].center(), &mut draw);
        let spinner = ctx
            .viewport(|vp| {
                vp.prev_pass
                    .widgets
                    .layers()
                    .flat_map(|(_, w)| w.iter())
                    .find(|w| w.sense.senses_click() && w.rect.size() == vec2(16.0, 26.0))
                    .map(|w| w.rect)
            })
            .unwrap();
        click(spinner.center_top() + vec2(0.0, 5.0), &mut draw);
        assert_eq!(dialog.fields["artboardLayout"]["layout"], "gridByColumn");
        assert_eq!(dialog.fields["artboardLayout"]["rightToLeft"], true);
        assert_eq!(dialog.fields["artboardLayout"]["columns"], 2);
        app.ui.dialog = Some(dialog);
        crate::dialogs::confirm(&mut app).unwrap();
        let boards = &app.session.active().unwrap().doc.artboards;
        assert_eq!(boards.len(), 4);
        assert!(boards[0].rect.x0 > boards[2].rect.x0, "right-to-left columns");
        assert_eq!(boards[0].rect.x0, boards[1].rect.x0, "column-first layout");
        assert!(boards[1].rect.y0 > boards[0].rect.y0);
    }
}
