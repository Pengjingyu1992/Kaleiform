//! The Properties panel: context-sensitive sections like Illustrator's.

use egui::Ui;
use serde_json::json;
use vectorcraft_doc::{LiveShape, NodeKind, Unit};
use vectorcraft_engine::cmd::newdoc;

use super::{corner_radius_row, first_selected, pstate, set_pstate};
use crate::theme::Tokens;
use crate::widgets::{self, dim_label, divider, section_header};
use crate::{VectorcraftApp, icons};

pub fn show(app: &mut VectorcraftApp, ui: &mut Ui) {
    let t = Tokens::get(ui.ctx());
    let Some(st) = app.session.active() else {
        dim_label(ui, tl!("No document open"));
        return;
    };
    let n_sel = st.selection.len();
    let anchors = crate::chrome::anchor_controls(app);
    let first = first_selected(app);
    let has_compound = matches!(first.as_ref().map(|n| &n.kind), Some(NodeKind::Compound { .. }))
        || (n_sel > 1 && st.selection.nodes(&st.doc).iter().any(|n| matches!(n.kind, NodeKind::Compound { .. })));
    // Edit Artboards (the Artboard tool): the active artboard, whatever is selected.
    let editing_artboards = app.session.tool_id() == "artboard";
    let label = match (&first, n_sel) {
        _ if editing_artboards => tl!("Artboard").to_string(),
        (None, _) => tl!("Document").to_string(),
        (_, n) if n > 1 => crate::i18n::tn(n as u64, "{n} Object", "{n} Objects"),
        (Some(n), _) if crate::panels::image_trace::is_trace(n) => tl!("Image Tracing").to_string(),
        (Some(n), _) => tl!(n.kind_label()).to_string(),
    };
    ui.label(egui::RichText::new(label).font(crate::theme::emphasis(ui.ctx(), t.font_size)).color(t.text_strong));
    ui.add_space(8.0);
    if editing_artboards {
        artboard_sections(app, ui);
        return;
    }
    if first.is_none() {
        document_sections(app, ui);
        return;
    }
    transform_section(app, ui);
    crate::image_transfer::handle(app, ui);
    divider(ui);
    let is_image = n_sel == 1 && matches!(first.as_ref().map(|n| &n.kind), Some(NodeKind::Image(_)));
    if is_image {
        image_section(app, ui);
        divider(ui);
    }
    if let Some((preset, view)) = crate::panels::image_trace::selected_trace(app) {
        trace_section(app, ui, &preset, view);
        divider(ui);
    }
    if matches!(first.as_ref().map(|n| &n.kind), Some(NodeKind::Text(_))) {
        type_sections(app, ui);
        divider(ui);
    }
    appearance_section(app, ui);
    divider(ui);
    section_header(ui, tl!("Align"));
    ui.horizontal(|ui| {
        for (icon, tip, p) in [
            ("align-start-vertical", tl!("Horizontal Align Left"), json!({"horizontal": "left"})),
            ("align-center-vertical", tl!("Horizontal Align Center"), json!({"horizontal": "center"})),
            ("align-end-vertical", tl!("Horizontal Align Right"), json!({"horizontal": "right"})),
            ("align-start-horizontal", tl!("Vertical Align Top"), json!({"vertical": "top"})),
            ("align-center-horizontal", tl!("Vertical Align Center"), json!({"vertical": "center"})),
            ("align-end-horizontal", tl!("Vertical Align Bottom"), json!({"vertical": "bottom"})),
        ] {
            if widgets::icon_button(ui, icon, tip, false, 26.0).clicked() {
                let mut p = p;
                if n_sel == 1 {
                    p["to"] = json!("artboard");
                }
                app.run("object.align", p).ok();
            }
        }
    });
    if n_sel > 1 {
        divider(ui);
        section_header(ui, tl!("Pathfinder"));
        ui.horizontal(|ui| {
            for (icon, tip, op) in [
                ("squares-unite", tl!("Unite"), "unite"),
                ("squares-subtract", tl!("Minus Front"), "minusFront"),
                ("squares-intersect", tl!("Intersect"), "intersect"),
                ("squares-exclude", tl!("Exclude"), "exclude"),
            ] {
                if widgets::icon_button(ui, icon, tip, false, 28.0).clicked() {
                    app.run(&format!("object.pathfinder.{op}"), json!({})).ok();
                }
            }
            if widgets::icon_button(ui, "ellipsis", tl!("More Pathfinder options"), false, 28.0).clicked() {
                app.ui.open_panel = Some("pathfinder".into());
            }
        });
    }
    if anchors != crate::chrome::AnchorControls::None {
        divider(ui);
        section_header(ui, tl!("Anchor Point"));
        crate::chrome::anchor_buttons(app, ui, anchors);
    }
    divider(ui);
    section_header(ui, tl!("Quick Actions"));
    let is_group = matches!(first.as_ref().map(|n| &n.kind), Some(NodeKind::Group { .. }));
    let is_live = matches!(first.as_ref().map(|n| &n.kind), Some(NodeKind::Path { live: Some(l), .. }) if !matches!(l, LiveShape::Path { .. }));
    let mut actions: Vec<(&str, &str)> = vec![];
    if n_sel > 1 {
        actions.push((tl!("Group"), "object.group"));
        actions.push((tl!("Make Clipping Mask"), "object.clippingMask.make"));
    }
    if is_group {
        actions.push((tl!("Ungroup"), "object.ungroup"));
        actions.push((tl!("Isolate Group"), "object.isolate"));
    }
    if has_compound {
        actions.push((tl!("Release Compound Path"), "object.compoundPath.release"));
    }
    if is_live {
        actions.push((tl!("Expand Shape"), "object.expandShape"));
    }
    if multi_color(app, ui.ctx()) {
        actions.push((tl!("Recolor"), "ui.recolorDialog"));
    }
    if is_image {
        crate::panels::image_trace::trace_button(app, ui, ui.available_width());
        actions.push((tl!("Crop Image"), "ui.cropImage"));
        actions.push((tl!("Mask"), "object.maskImage"));
    }
    actions.push((tl!("Offset Path"), "object.path.offsetPath"));
    actions.push((tl!("Simplify"), "object.path.simplify"));
    actions.push((tl!("Arrange: Bring to Front"), "object.arrange.bringToFront"));
    actions.push((tl!("Lock"), "object.lock"));
    let w = (ui.available_width() - 6.0) / 2.0;
    for pair in actions.chunks(2) {
        ui.horizontal(|ui| {
            for (label, id) in pair {
                if widgets::command_button(ui, action_icon(id), label, egui::vec2(w, 26.0), false).clicked() {
                    crate::menus::invoke(app, id, json!({}));
                }
            }
        });
    }
}

fn action_icon(id: &str) -> &'static str {
    match id {
        "object.group" => "group",
        "object.ungroup" | "object.compoundPath.release" => "ungroup",
        "ui.recolorDialog" => "palette",
        "ui.cropImage" => "frame",
        "object.path.simplify" => "spline",
        "object.arrange.bringToFront" => "layers",
        "object.lock" => "lock",
        _ => "square-dashed",
    }
}

/// The one selected image: its file (or Embedded), colour mode and resolution, and the Links
/// panel's actions for it.
fn image_section(app: &mut VectorcraftApp, ui: &mut Ui) {
    let t = Tokens::get(ui.ctx());
    let Some(i) = crate::place::selected_image_info(app) else { return };
    let (name, details) = crate::place::image_summary(i);
    let (Some(id), linked) = (i["id"].as_u64(), i["linked"] == true) else { return };
    section_header(ui, if linked { tl!("Linked File") } else { tl!("Embedded Image") });
    ui.add(egui::Label::new(egui::RichText::new(&name).size(12.0).color(t.text_strong)).truncate());
    dim_label(ui, &details);
    ui.add_space(4.0);
    let w = (ui.available_width() - 6.0) / 2.0;
    let links = crate::panels::links::ID;
    ui.horizontal(|ui| crate::place::link_buttons(app, ui, id, linked, &name, Some(w)));
    ui.horizontal(|ui| {
        if app.services.pick_open.is_some() && widgets::command_button(ui, "rotate-cw", tl!("Relink…"), egui::vec2(w, 26.0), false).clicked() {
            crate::panels::links::relink(app, vec![id]);
        }
        if widgets::command_button(ui, "link", tl!("Links"), egui::vec2(w, 26.0), false).clicked() {
            app.ui.open_panel = Some(links.into());
        }
    });
}

/// The one selected Image Trace object: its preset (choosing another traces it again with that
/// one), view, Expand and Release.
fn trace_section(app: &mut VectorcraftApp, ui: &mut Ui, preset: &str, view: vectorcraft_doc::TraceView) {
    section_header(ui, tl!("Image Trace"));
    ui.horizontal(|ui| {
        dim_label(ui, tl!("Preset:"));
        let width = (ui.available_width() - 24.0 - ui.spacing().item_spacing.x).max(40.0);
        crate::panels::image_trace::preset_dropdown(app, ui, preset, width);
        if widgets::icon_button(ui, "image", tl!("Image Trace"), false, 24.0).clicked() {
            app.ui.open_panel = Some("imageTrace".into());
        }
    });
    ui.horizontal(|ui| crate::panels::image_trace::view_row(app, ui, view, ui.available_width()));
    let w = (ui.available_width() - 6.0) / 2.0;
    ui.horizontal(|ui| {
        for (label, id) in [(tl!("Expand"), "imageTrace.expand"), (tl!("Release"), "imageTrace.release")] {
            let icon = if id == "imageTrace.expand" { "shapes" } else { "undo-2" };
            if ui
                .add_enabled_ui(crate::menus::enabled(app, id), |ui| widgets::command_button(ui, icon, label, egui::vec2(w, 26.0), false))
                .inner
                .clicked()
            {
                app.run(id, json!({})).ok();
            }
        }
    });
}

/// Whether the selection uses more than one colour (`recolor.colors`), which offers the Recolor
/// quick action; cached per document revision.
fn multi_color(app: &mut VectorcraftApp, ctx: &egui::Context) -> bool {
    let Some(st) = app.session.active() else { return false };
    let key = (st.uid, st.revision);
    match pstate::<Option<((u64, u64), bool)>>(ctx, "props-multi-color") {
        Some((k, multi)) if k == key => multi,
        _ => {
            let r = app.session.execute("recolor.colors", &json!({})).unwrap_or_default();
            let multi = r["colors"].as_array().is_some_and(|c| c.len() > 1);
            set_pstate(ctx, "props-multi-color", Some((key, multi)));
            multi
        }
    }
}

/// Edit Artboards (the Artboard tool): the active artboard's name, position and size, its preset and
/// orientation (#671) (with Scale Artwork with Artboard on, a new size scales its art, #602), Move
/// and Scale Artwork with Artboard, New Artboard and Delete Artboard, and Quick Actions: Rearrange All (#681) and
/// Exit back to the Selection tool (#530).
fn artboard_sections(app: &mut VectorcraftApp, ui: &mut Ui) {
    let units = app.session.general_unit();
    let n = app.session.active().map_or(0, |d| d.doc.artboards.len());
    let i = super::artboards::selected(app, n);
    let scale_art = super::artboards::scale_art(app);
    if let Some(ab) = app.session.active().and_then(|d| d.doc.artboards.get(i)).cloned() {
        // Its name as it is (names are never translated).
        ui.label(egui::RichText::new(&ab.name).size(13.0).color(Tokens::get(ui.ctx()).text));
        let fw = super::field_width(ui);
        egui::Grid::new("ab-grid").num_columns(4).spacing([4.0, 6.0]).min_col_width(0.0).show(ui, |ui| {
            let r = ab.rect;
            for (row, [(l1, k1, v1), (l2, k2, v2)]) in
                [[("X:", "x", r.x0), ("W:", "width", r.width())], [("Y:", "y", r.y0), ("H:", "height", r.height())]].into_iter().enumerate()
            {
                for (label, key, v) in [(l1, k1, v1), (l2, k2, v2)] {
                    dim_label(ui, label);
                    if let Some(v) = widgets::num_field(ui, ("ab", key, row), Some(v), units, fw) {
                        app.run("artboard.setProps", json!({"index": i, key: v, "scaleArt": scale_art})).ok();
                    }
                }
                ui.end_row();
            }
        });
        artboard_size_row(app, ui, i, ab.rect.width(), ab.rect.height());
        ui.add_space(2.0);
        super::artboards::art_options(app, ui);
    }
    ui.add_space(4.0);
    let w = (ui.available_width() - 6.0) / 2.0;
    ui.horizontal(|ui| {
        if widgets::command_button(ui, "plus", tl!("New Artboard"), egui::vec2(w, 26.0), false).clicked()
            && app.run("artboard.new", json!({})).is_ok()
        {
            super::artboards::select(app, n);
        }
        if ui.add_enabled_ui(n > 1, |ui| widgets::command_button(ui, "trash-2", tl!("Delete Artboard"), egui::vec2(w, 26.0), false)).inner.clicked() {
            app.run("artboard.delete", json!({"index": i})).ok();
        }
    });
    divider(ui);
    section_header(ui, tl!("Quick Actions"));
    ui.horizontal(|ui| {
        rearrange_button(app, ui, n, w);
        if widgets::command_button(ui, "undo-2", tl!("Exit"), egui::vec2(w, 26.0), false).clicked() {
            app.select_tool("selection");
        }
    });
}

/// Rearrange All (#681): opens Rearrange All Artboards; disabled with fewer than two artboards.
fn rearrange_button(app: &mut VectorcraftApp, ui: &mut Ui, artboards: usize, w: f32) {
    if ui
        .add_enabled_ui(artboards > 1, |ui| widgets::command_button(ui, "layout-grid", tl!("Rearrange All"), egui::vec2(w, 26.0), false))
        .inner
        .clicked()
    {
        super::artboards::open_rearrange(app);
    }
}

/// Artboard `i`'s size preset (New Document's saved and built-in presets, by category, either way
/// round; Custom when its `w` × `h` points match none) and its orientation. A preset sizes it in its
/// current orientation; the other orientation swaps its width and height. Its top-left corner stays
/// put either way.
fn artboard_size_row(app: &mut VectorcraftApp, ui: &mut Ui, i: usize, w: f64, h: f64) {
    let landscape = w > h;
    // A preset `pw` × `ph` turned to the artboard's orientation.
    let turned = |pw: f64, ph: f64| if (pw > ph) == landscape || pw == ph { (pw, ph) } else { (ph, pw) };
    let same = |s: &newdoc::DocSettings| {
        let (pw, ph) = turned(s.width, s.height);
        (pw - w).abs() < 0.01 && (ph - h).abs() < 0.01
    };
    // Recent holds documents made, not presets.
    let cats: Vec<(&str, Vec<newdoc::DocSettings>)> = newdoc::category_names()
        .filter(|c| !c.eq_ignore_ascii_case("Recent"))
        .filter_map(|c| Some((c, newdoc::category(&app.session, c)?)))
        .filter(|(_, l)| !l.is_empty())
        .collect();
    let current = cats.iter().flat_map(|(_, l)| l).find(|s| same(s)).map_or(tl!("Custom"), |s| crate::dialogs::preset_name(&s.name)).to_string();
    let mut size = None;
    ui.horizontal(|ui| {
        dim_label(ui, tl!("Preset:"));
        size = widgets::combo(ui, "ab-preset", &current, 140.0, false, |ui| {
            let mut chosen = None;
            for (cat, list) in &cats {
                ui.menu_button(tl!(cat), |ui| {
                    widgets::menu_scroll(ui, |ui| {
                        for s in list {
                            if widgets::menu_item_name(ui, crate::dialogs::preset_name(&s.name), true, same(s)) {
                                chosen = Some(turned(s.width, s.height));
                            }
                        }
                    });
                });
            }
            chosen
        });
        ui.spacing_mut().item_spacing.x = 2.0;
        for (is_landscape, tip) in [(false, tl!("Portrait")), (true, tl!("Landscape"))] {
            if widgets::orientation_button(ui, is_landscape, landscape == is_landscape, tip) && landscape != is_landscape {
                size = Some((h, w));
            }
        }
    });
    if let Some((width, height)) = size {
        let scale_art = super::artboards::scale_art(app);
        app.run("artboard.setProps", json!({"index": i, "width": width, "height": height, "scaleArt": scale_art})).ok();
    }
}

fn document_sections(app: &mut VectorcraftApp, ui: &mut Ui) {
    let units = app.session.general_unit();
    ui.horizontal(|ui| {
        dim_label(ui, tl!("Units"));
        let labels: Vec<&str> = Unit::ALL.iter().map(|u| u.label()).collect();
        if let Some(i) = widgets::dropdown(ui, "units", units.label(), &labels, 140.0) {
            app.run("document.setUnits", json!({"units": labels[i]})).ok();
        }
    });
    let w = (ui.available_width() - 6.0) / 2.0;
    ui.horizontal(|ui| {
        if widgets::command_button(ui, "settings", tl!("Document Setup"), egui::vec2(w, 26.0), false).clicked() {
            app.run("file.documentSetup", json!({})).ok();
        }
        if widgets::command_button(ui, "frame", tl!("Edit Artboards"), egui::vec2(w, 26.0), false).clicked() {
            app.select_tool("artboard");
        }
    });
    let artboards = app.session.active().map_or(0, |d| d.doc.artboards.len());
    if artboards > 1 {
        rearrange_button(app, ui, artboards, w);
    }
    divider(ui);
    section_header(ui, tl!("Appearance"));
    fill_stroke_rows(app, ui);
    divider(ui);
    section_header(ui, tl!("Rulers & Grids"));
    ui.horizontal(|ui| {
        let v = app.ui.view.clone();
        if widgets::icon_button(ui, "ruler", tl!("Show Rulers (⌘R)"), v.rulers, 26.0).clicked() {
            app.run("view.rulers", json!({})).ok();
        }
        if widgets::icon_button(ui, "grid-3x3", tl!("Show Grid (⌘')"), v.grid, 26.0).clicked() {
            app.run("view.grid", json!({})).ok();
        }
        let transparency_grid = app.session.active().is_some_and(|d| d.transparency_grid);
        if widgets::icon_button(ui, "square-dashed", tl!("Show Transparency Grid"), transparency_grid, 26.0).clicked() {
            app.run("view.transparencyGrid", json!({})).ok();
        }
    });
    divider(ui);
    section_header(ui, tl!("Guides"));
    ui.horizontal(|ui| {
        let v = app.ui.view.clone();
        if widgets::icon_button(ui, "layout-grid", tl!("Show Guides"), v.guides, 26.0).clicked() {
            app.run("view.guides", json!({})).ok();
        }
        if widgets::icon_button(ui, "sparkles", tl!("Smart Guides (⌘U)"), v.smart_guides, 26.0).clicked() {
            app.run("view.smartGuides", json!({})).ok();
        }
    });
    divider(ui);
    section_header(ui, tl!("Snap Options"));
    let mut sp = app.ui.view.snap_to_point;
    if ui.checkbox(&mut sp, tl!("Snap to Point")).changed() {
        app.ui.view.snap_to_point = sp;
    }
    let mut sg = app.ui.view.snap_to_grid;
    if ui.checkbox(&mut sg, tl!("Snap to Grid")).changed() {
        app.ui.view.snap_to_grid = sg;
    }
    divider(ui);
    section_header(ui, tl!("Preferences"));
    let fw = super::field_width(ui);
    ui.horizontal(|ui| {
        dim_label(ui, tl!("Keyboard Increment"));
        if let Some(v) = widgets::num_field(ui, "kbinc", Some(app.session.prefs.keyboard_increment), units, fw) {
            app.session.prefs.keyboard_increment = v.max(0.001);
        }
    });
    let mut ss = app.session.prefs.scale_strokes;
    if ui.checkbox(&mut ss, tl!("Scale Strokes & Effects")).changed() {
        super::transform::set_pref(app, "scaleStrokes", ss);
    }
    divider(ui);
    section_header(ui, tl!("Quick Actions"));
    let w = (ui.available_width() - 6.0) / 2.0;
    ui.horizontal(|ui| {
        if widgets::command_button(ui, "settings", tl!("Document Setup"), egui::vec2(w, 26.0), false).clicked() {
            app.run("file.documentSetup", json!({})).ok();
        }
        if widgets::command_button(ui, "settings", tl!("Preferences"), egui::vec2(w, 26.0), false).clicked() {
            app.run("edit.preferences", json!({})).ok();
        }
    });
}

pub fn transform_section(app: &mut VectorcraftApp, ui: &mut Ui) {
    if app.session.active().is_none() {
        return;
    }
    let units = app.session.general_unit();
    // The bounding box, rotated with rotated objects (as in the Transform panel).
    let Some(bx) = app.selection_box() else {
        dim_label(ui, tl!("No Selection"));
        return;
    };
    let b = bx.rect;
    let refi: usize = ui.data(|d| d.get_temp(egui::Id::new("refpt"))).unwrap_or(4);
    let rp = bx.reference_point(refi);
    section_header(ui, tl!("Transform"));
    let room = ui.available_width();
    let minimum = [rp.x, rp.y, b.width(), b.height()]
        .into_iter()
        .map(|value| ui.painter().layout_no_wrap(units.format(value), egui::FontId::proportional(12.5), egui::Color32::WHITE).size().x)
        .fold(60.0_f32, f32::max)
        + 16.0;
    // Move the auxiliary controls up before compromising the coordinate text.
    // Exceptionally long values get a full-width row rather than losing precision.
    let compact = room < 247.0 || 2.0 * minimum + 127.0 > room;
    let single = 2.0 * minimum + 72.0 > room;
    let fw = if single { (room - 36.0).max(1.0) } else { ((room - if compact { 72.0 } else { 127.0 }) / 2.0).min(160.0) };
    let mut fields_left = None;
    if compact {
        ui.horizontal(|ui| {
            if let Some(i) = widgets::reference_point(ui, refi) {
                ui.data_mut(|d| d.insert_temp(egui::Id::new("refpt"), i));
            }
            super::transform::constrain_link(app, ui);
        });
    }
    let fields = |ui: &mut Ui| {
        let reference = (!compact).then(|| ui.allocate_space(egui::vec2(23.0, 0.0)).1);
        let mut fields_rect = egui::Rect::NOTHING;
        let link = app.session.prefs.constrain_proportions;
        for values in [[("X:", "x", "tx", rp.x), ("Y:", "y", "ty", rp.y)], [("W:", "width", "tw", b.width()), ("H:", "height", "th", b.height())]] {
            let group = widgets::input_frame(ui, false).inner_margin(egui::Margin::symmetric(3, 2)).show(ui, |ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    for (label, key, id, value) in values {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 0.0;
                            widgets::label_row(ui, label, 20.0, |ui| {
                                if let Some(v) = widgets::inline_num_field(ui, id, Some(value), units, fw) {
                                    let mut params = json!({key: v, "reference": refi});
                                    if matches!(key, "width" | "height") {
                                        params["proportional"] = json!(link);
                                    }
                                    app.run("object.setBounds", params).ok();
                                }
                                ui.ctx().accesskit_node_builder(ui.id().with(id), |node| node.set_label(label));
                            });
                        });
                    }
                });
            });
            fields_rect = fields_rect.union(group.response.rect);
            fields_left.get_or_insert(group.response.rect.left());
            if single {
                ui.end_row();
            }
        }
        if let Some(reference) = reference {
            let link = ui.allocate_space(egui::vec2(24.0, 0.0)).1;
            let centered = |slot: egui::Rect| {
                let side = slot.width();
                egui::Rect::from_center_size(egui::pos2(slot.center().x, fields_rect.center().y), egui::Vec2::splat(side))
            };
            let mut locator = ui.new_child(egui::UiBuilder::new().id_salt("transform-reference").max_rect(centered(reference)));
            if let Some(i) = widgets::reference_point(&mut locator, refi) {
                ui.data_mut(|d| d.insert_temp(egui::Id::new("refpt"), i));
            }
            let mut link_ui = ui.new_child(egui::UiBuilder::new().id_salt("transform-link").max_rect(centered(link)));
            super::transform::constrain_link(app, &mut link_ui);
        }
    };
    if single {
        ui.horizontal_wrapped(fields);
    } else {
        ui.horizontal(fields);
    }
    let fw = super::field_width(ui);
    ui.horizontal(|ui| {
        let gutter =
            if compact { 16.0 } else { (fields_left.unwrap_or(ui.cursor().left()) - ui.cursor().left() - ui.spacing().item_spacing.x).max(16.0) };
        ui.allocate_ui_with_layout(egui::vec2(gutter, 26.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.set_min_width(gutter);
            let icon = icons::icon(ui, "rotate-ccw", 16.0, Tokens::get(ui.ctx()).icon);
            crate::scrub::note_label(ui, icon.rect);
        });
        // The bounding box's angle: a new value turns the selection to it.
        if let Some(a) = widgets::plain_field(ui, "rot", bx.angle, "°", 2, fw) {
            app.run("object.rotate", json!({"angle": a, "absolute": true})).ok();
        }
        ui.add_space(10.0);
        if widgets::icon_button(ui, "flip-horizontal-2", tl!("Flip Along Horizontal Axis"), false, 24.0).clicked() {
            app.run("object.reflect", json!({"axis": "vertical"})).ok();
        }
        if widgets::icon_button(ui, "flip-vertical-2", tl!("Flip Along Vertical Axis"), false, 24.0).clicked() {
            app.run("object.reflect", json!({"axis": "horizontal"})).ok();
        }
    });
    // Live shape properties.
    if let Some(n) = first_selected(app)
        && let NodeKind::Path { live: Some(live), .. } = &n.kind
    {
        match live {
            vectorcraft_doc::LiveShape::Rectangle { .. } => corner_radius_row(app, ui, &n, "radius"),
            vectorcraft_doc::LiveShape::Polygon { sides, .. } => {
                let fw = super::field_width(ui);
                ui.horizontal(|ui| {
                    dim_label(ui, tl!("Sides:"));
                    if let Some(s) = widgets::plain_field(ui, "sides", *sides as f64, "", 0, fw) {
                        app.run("object.setLiveShape", json!({"sides": s as u32})).ok();
                    }
                });
                corner_radius_row(app, ui, &n, "radius");
            }
            _ => {}
        }
    }
}

fn appearance_section(app: &mut VectorcraftApp, ui: &mut Ui) {
    let Some(n) = first_selected(app) else { return };
    section_header(ui, tl!("Appearance"));
    fill_stroke_rows(app, ui);
    let fw = super::field_width(ui);
    ui.horizontal(|ui| {
        widgets::field_label(ui, egui::RichText::new(tl!("Opacity")).size(12.0));
        ui.add_space(8.0);
        if let Some(o) = widgets::plain_field(ui, "ap-op", n.opacity as f64 * 100.0, "%", 0, fw) {
            app.run("object.setProps", json!({"opacity": o.clamp(0.0, 100.0)})).ok();
        }
        if widgets::icon_button(ui, "ellipsis", tl!("Transparency"), false, 22.0).clicked() {
            app.ui.open_panel = Some("transparency".into());
        }
    });
    ui.horizontal(|ui| {
        // The fx button opens the effect menu, as the Appearance panel's does.
        let r = widgets::command_button(ui, "", "fx", egui::vec2(34.0, 26.0), false).on_hover_text(tl!("Add New Effect"));
        r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, r.enabled(), tl!("Add New Effect")));
        egui::Popup::menu(&r).show(|ui| super::appearance::fx_menu(app, ui));
        if widgets::icon_button(ui, "ellipsis", tl!("Appearance panel"), false, 22.0).clicked() {
            app.ui.open_panel = Some("appearance".into());
        }
    });
}

/// The Fill and Stroke rows, with the Control bar's widgets: the chips (a click opens the
/// swatches, Shift-click the mixer), the Stroke link that opens the Stroke panel as a popover
/// and the weight spinner with its presets. With nothing selected they set up the next object.
fn fill_stroke_rows(app: &mut VectorcraftApp, ui: &mut Ui) {
    let t = Tokens::get(ui.ctx());
    let weight = super::stroke::shown_weight(app, super::current_stroke(app).as_ref(), &super::stroke_mixed(app, ui.ctx()));
    let fw = super::field_width(ui);
    ui.horizontal(|ui| {
        super::paint_chip(app, ui, false, 22.0, true);
        ui.label(egui::RichText::new(tl!("Fill")).size(12.0).color(t.text));
    });
    ui.horizontal(|ui| {
        super::paint_chip(app, ui, true, 22.0, true);
        super::stroke::link(app, ui, tl!("Stroke"));
        ui.add_space(8.0);
        super::stroke::weight_field(app, ui, "ap-w", weight, fw);
    });
}

pub fn type_sections(app: &mut VectorcraftApp, ui: &mut Ui) {
    let Some(n) = first_selected(app) else {
        dim_label(ui, tl!("Select a text object"));
        return;
    };
    let NodeKind::Text(tx) = &n.kind else {
        dim_label(ui, tl!("Select a text object"));
        return;
    };
    let s = tx.first_style();
    section_header(ui, tl!("Character"));
    // The font, Font Size, Leading, Kerning and Tracking as in the Character panel.
    let w = ui.available_width();
    super::character::font_pickers(app, ui, &s, ("font", "font-style"), (w - 4.0, w - 4.0));
    super::character::metrics_grid(app, ui, "props-char", &s, w, false);
    section_header(ui, tl!("Paragraph"));
    ui.horizontal(|ui| {
        for (icon, j) in [("align-start-vertical", "left"), ("align-center-vertical", "center"), ("align-end-vertical", "right")] {
            if widgets::icon_button(ui, icon, j, false, 24.0).clicked() {
                app.run("text.setStyle", json!({"justify": j})).ok();
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use egui::{Event, PointerButton, Pos2, Rect, vec2};
    use vectorcraft_engine::Session;

    use super::*;

    /// One frame of the panel with `events` → the texts painted, with their rects.
    fn frame(app: &mut VectorcraftApp, ctx: &egui::Context, events: Vec<Event>) -> Vec<(String, Rect)> {
        frame_width(app, ctx, events, 300.0)
    }

    fn frame_width(app: &mut VectorcraftApp, ctx: &egui::Context, events: Vec<Event>, width: f32) -> Vec<(String, Rect)> {
        let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 700.0))), events, ..Default::default() };
        let mut out = ctx.run_ui(raw, |ui| show(app, ui));
        out.textures_delta.clear();
        out.shapes
            .iter()
            .filter_map(|s| {
                if let egui::Shape::Text(t) = &s.shape {
                    Some((t.galley.text().to_string(), Rect::from_min_size(t.pos, t.galley.size())))
                } else {
                    None
                }
            })
            .collect()
    }

    fn click(app: &mut VectorcraftApp, ctx: &egui::Context, texts: &[(String, Rect)], label: &str) {
        let at = texts.iter().find(|(t, _)| t == label).map(|(_, r)| r.center()).unwrap_or_else(|| panic!("no {label:?} in {texts:?}"));
        let b = |pressed| Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Default::default() };
        frame(app, ctx, vec![Event::PointerMoved(at), b(true)]);
        frame(app, ctx, vec![b(false)]);
    }

    #[test]
    fn release_compound_path_quick_action_uses_one_undo_step() {
        use vectorcraft_doc::NodeId;
        let mut app = VectorcraftApp::new(Session::new(), Default::default());
        app.run("file.new", json!({"width": 200, "height": 100})).unwrap();
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        let label = "Release Compound Path";
        app.run("shape.rectangle", json!({"x": 10, "y": 10, "width": 80, "height": 60})).unwrap();
        assert!(!frame_width(&mut app, &ctx, vec![], 400.0).iter().any(|(t, _)| t == label));
        app.run("shape.rectangle", json!({"x": 30, "y": 25, "width": 20, "height": 15})).unwrap();
        app.run("select.all", json!({})).unwrap();
        app.run("object.group", json!({})).unwrap();
        assert!(!frame_width(&mut app, &ctx, vec![], 400.0).iter().any(|(t, _)| t == label));
        app.run("object.ungroup", json!({})).unwrap();
        let compound = NodeId(app.run("object.compoundPath.make", json!({})).unwrap()["id"].as_u64().unwrap());
        for _ in 0..3 {
            frame_width(&mut app, &ctx, vec![], 400.0);
        }
        let texts = frame_width(&mut app, &ctx, vec![], 400.0);
        let at = texts.iter().find(|(t, _)| t == label).expect("release quick action").1.center();
        let before = app.session.active().unwrap().history.undo.len();
        frame_width(&mut app, &ctx, vec![Event::PointerMoved(at)], 400.0);
        for pressed in [true, false] {
            frame_width(
                &mut app,
                &ctx,
                vec![Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Default::default() }],
                400.0,
            );
        }
        let st = app.session.active().unwrap();
        assert_eq!(st.history.undo.len(), before + 1);
        assert!(st.doc.node(compound).is_none());
        assert_eq!(st.selection.len(), 2);
        assert!(st.selection.nodes(&st.doc).iter().all(|n| matches!(n.kind, NodeKind::Path { .. })));
        assert!(!frame_width(&mut app, &ctx, vec![], 400.0).iter().any(|(t, _)| t == label));
        app.run("edit.undo", json!({})).unwrap();
        assert!(matches!(app.session.active().unwrap().doc.node(compound).unwrap().kind, NodeKind::Compound { .. }));
        assert!(frame_width(&mut app, &ctx, vec![], 400.0).iter().any(|(t, _)| t == label));
        app.run("edit.redo", json!({})).unwrap();
        assert!(app.session.active().unwrap().doc.node(compound).is_none());
    }

    #[test]
    fn release_quick_action_detects_a_compound_after_a_plain_selected_path() {
        let mut app = VectorcraftApp::new(Session::new(), Default::default());
        app.run("file.new", json!({"width": 200, "height": 100})).unwrap();
        for x in [10, 30] {
            app.run("shape.rectangle", json!({"x": x, "y": 10, "width": 20, "height": 20})).unwrap();
        }
        app.run("select.all", json!({})).unwrap();
        let compound = app.run("object.compoundPath.make", json!({})).unwrap()["id"].as_u64().unwrap();
        let plain = app.run("shape.rectangle", json!({"x": 80, "y": 10, "width": 20, "height": 20})).unwrap()["id"].as_u64().unwrap();
        app.run("select.set", json!({"ids": [plain, compound]})).unwrap();
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        assert!(frame_width(&mut app, &ctx, vec![], 440.0).iter().any(|(t, _)| t == "Release Compound Path"));
    }

    /// #696: the number fields are all as wide: the Transform fields, the rotation, the corner
    /// radius, Opacity and the stroke weight.
    #[test]
    fn the_number_fields_are_all_as_wide() {
        let mut app = VectorcraftApp::new(Session::new(), Default::default());
        app.run("file.new", json!({"width": 200, "height": 100})).unwrap();
        app.run("shape.rectangle", json!({"x": 10, "y": 10, "width": 50, "height": 40})).unwrap();
        let ctx = egui::Context::default();
        frame(&mut app, &ctx, vec![]);
        let texts = frame(&mut app, &ctx, vec![]);
        // The field each value is shown in: the narrowest widget around its text that isn't the
        // text alone.
        let field = |value: &str| {
            let at = texts.iter().find(|(t, _)| t == value).map(|(_, r)| r.center()).unwrap_or_else(|| panic!("{value}: {texts:?}"));
            ctx.viewport(|vp| {
                vp.prev_pass
                    .widgets
                    .layers()
                    .flat_map(|(_, w)| w.iter())
                    .filter(|w| w.rect.contains(at) && w.rect.width() > 30.0 && w.rect.height() < 40.0)
                    .map(|w| w.rect.width())
                    .fold(f32::INFINITY, f32::min)
            })
        };
        let widths = [field("35 pt"), field("0°"), field("0 pt"), field("100%")];
        assert!(widths.iter().all(|w| (w - widths[0]).abs() < 1.0), "X, rotation, corner radius, opacity: {widths:?}");
    }

    #[test]
    fn transform_groups_have_insets_and_align_with_rotation() {
        for width in [230.0, 300.0, 440.0] {
            let mut app = VectorcraftApp::new(Session::new(), Default::default());
            app.run("file.new", json!({"width": 200, "height": 100})).unwrap();
            app.run("shape.rectangle", json!({"x": 10, "y": 10, "width": 50, "height": 40})).unwrap();
            let ctx = egui::Context::default();
            crate::theme::install_fonts(&ctx);
            crate::theme::apply(&ctx, Default::default());
            for _ in 0..3 {
                let mut out = ctx
                    .run_ui(egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 700.0))), ..Default::default() }, |ui| {
                        transform_section(&mut app, ui)
                    });
                out.textures_delta.clear();
                let text_at = |label: &str| {
                    out.shapes
                        .iter()
                        .find_map(|s| match &s.shape {
                            egui::Shape::Text(t) if t.galley.text() == label => Some(Rect::from_min_size(t.pos, t.galley.size())),
                            _ => None,
                        })
                        .unwrap()
                };
                let surfaces: Vec<_> = out
                    .shapes
                    .iter()
                    .filter_map(|s| match &s.shape {
                        egui::Shape::Rect(r) if r.fill == Tokens::get(&ctx).input => Some(r.rect),
                        _ => None,
                    })
                    .collect();
                let x = text_at("X:");
                let xy = surfaces.iter().find(|r| r.contains_rect(x) && r.height() > 50.0).unwrap();
                assert!(x.left() - xy.left() >= 3.0, "{width}: label touches group edge");
                assert!(surfaces.iter().all(|r| r.right() <= width + 1.0), "{width}: {surfaces:?}");
                if width >= 300.0 {
                    let rotation = surfaces.iter().find(|r| r.contains_rect(text_at("0°")) && r.height() < 40.0).unwrap();
                    assert!((rotation.left() - xy.left()).abs() < 1.0, "{width}: rotation {rotation:?}, group {xy:?}");
                    let reference = out
                        .shapes
                        .iter()
                        .filter_map(|s| match &s.shape {
                            egui::Shape::Rect(r) if r.rect.size() == vec2(5.0, 5.0) => Some(r.rect),
                            _ => None,
                        })
                        .fold(Rect::NOTHING, |a, b| a.union(b));
                    assert!((reference.center().y - xy.center().y).abs() <= 1.0, "{width}: reference {reference:?}, group {xy:?}");
                }
            }
        }
    }

    #[test]
    fn transform_preserves_fractional_values_and_units() {
        let width = 230.0;
        let mut app = VectorcraftApp::new(Session::new(), Default::default());
        app.run("file.new", json!({"width": 6000, "height": 4000})).unwrap();
        for x in [1234.125, 3500.5] {
            app.run("shape.rectangle", json!({"x": x, "y": 987.875, "width": 812.625, "height": 200.0})).unwrap();
        }
        app.run("select.all", json!({})).unwrap();
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        crate::theme::apply(&ctx, Default::default());
        let mut seen = 0;
        for _ in 0..3 {
            let mut out = ctx
                .run_ui(egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 700.0))), ..Default::default() }, |ui| {
                    transform_section(&mut app, ui)
                });
            out.textures_delta.clear();
            seen = 0;
            for s in out.shapes {
                if let egui::Shape::Text(t) = s.shape
                    && matches!(t.galley.text(), "2773.625 pt" | "1087.875 pt" | "3079 pt")
                {
                    seen += 1;
                    let painted = Rect::from_min_size(t.pos, t.galley.size());
                    assert!(painted.right() <= s.clip_rect.right() + 0.1, "{painted:?} outside {:?}", s.clip_rect);
                }
            }
        }
        assert_eq!(seen, 3);
    }

    /// #530: Edit Artboards shows the active artboard, with New Artboard, Delete Artboard and Exit.
    #[test]
    fn edit_artboards_adds_artboards_and_exits() {
        let mut app = VectorcraftApp::new(Session::new(), Default::default());
        app.run("file.new", json!({"width": 200, "height": 100})).unwrap();
        let ctx = egui::Context::default();
        let texts = frame(&mut app, &ctx, vec![]);
        click(&mut app, &ctx, &texts, "Edit Artboards");
        assert_eq!(app.session.tool_id(), "artboard");
        let texts = frame(&mut app, &ctx, vec![]);
        assert!(texts.iter().any(|(t, _)| t == "Artboard 1") && texts.iter().any(|(t, _)| t == "200 pt"), "{texts:?}");
        click(&mut app, &ctx, &texts, "New Artboard");
        let boards = |app: &VectorcraftApp| app.session.active().unwrap().doc.artboards.len();
        assert_eq!(boards(&app), 2);
        let texts = frame(&mut app, &ctx, vec![]);
        assert!(texts.iter().any(|(t, _)| t == "Artboard 2"), "the new artboard is the active one: {texts:?}");
        click(&mut app, &ctx, &texts, "Delete Artboard");
        assert_eq!(boards(&app), 1);
        let texts = frame(&mut app, &ctx, vec![]);
        click(&mut app, &ctx, &texts, "Exit");
        assert_eq!(app.session.tool_id(), "selection");
    }

    /// #681: Rearrange All opens Rearrange All Artboards in one click, from the Document section
    /// (only with several artboards) and from Edit Artboards' Quick Actions.
    #[test]
    fn rearrange_all_opens_the_dialog() {
        let mut app = VectorcraftApp::new(Session::new(), Default::default());
        app.run("file.new", json!({"width": 200, "height": 100})).unwrap();
        let ctx = egui::Context::default();
        assert!(!frame(&mut app, &ctx, vec![]).iter().any(|(t, _)| t == "Rearrange All"), "one artboard: nothing to rearrange");
        app.run("artboard.new", json!({})).unwrap();
        let texts = frame(&mut app, &ctx, vec![]);
        click(&mut app, &ctx, &texts, "Rearrange All");
        let kind = |app: &VectorcraftApp| app.ui.dialog.as_ref().map(|d| d.kind.clone());
        assert_eq!(kind(&app).as_deref(), Some(crate::dialogs::rearrange_artboards::KIND));
        app.ui.dialog = None;
        app.select_tool("artboard");
        let texts = frame(&mut app, &ctx, vec![]);
        click(&mut app, &ctx, &texts, "Rearrange All");
        assert_eq!(kind(&app).as_deref(), Some(crate::dialogs::rearrange_artboards::KIND));
    }

    /// #671: Edit Artboards shows the artboard's preset (Custom when it matches none) and its
    /// orientation; the other orientation swaps its width and height, its corner staying put.
    #[test]
    fn edit_artboards_shows_the_preset_and_flips_the_orientation() {
        let mut app = VectorcraftApp::new(Session::new(), Default::default());
        app.run("file.new", json!({"preset": "Letter"})).unwrap();
        app.run("artboard.setProps", json!({"index": 0, "x": 10, "y": 20})).unwrap();
        app.select_tool("artboard");
        let ctx = egui::Context::default();
        let texts = frame(&mut app, &ctx, vec![]);
        assert!(texts.iter().any(|(t, _)| t == "Preset:") && texts.iter().any(|(t, _)| t == "Letter"), "{texts:?}");
        // The row's clickable widgets, left to right: the preset combo, Portrait, Landscape.
        let row = texts.iter().find(|(t, _)| t == "Preset:").map(|(_, r)| *r).unwrap();
        let buttons: Vec<Rect> = ctx.viewport(|vp| {
            let mut r: Vec<Rect> = vp
                .prev_pass
                .widgets
                .layers()
                .flat_map(|(_, w)| w.iter())
                .filter(|w| w.sense.senses_click() && w.rect.y_range().contains(row.center().y) && w.rect.left() > row.right())
                .map(|w| w.rect)
                .collect();
            r.sort_by(|a, b| a.left().total_cmp(&b.left()));
            r
        });
        let landscape = buttons.last().unwrap().center();
        let press = |pressed| Event::PointerButton { pos: landscape, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        frame(&mut app, &ctx, vec![Event::PointerMoved(landscape), press(true)]);
        frame(&mut app, &ctx, vec![press(false)]);
        let rect = app.session.active().unwrap().doc.artboards[0].rect;
        assert_eq!((rect.x0, rect.y0, rect.width(), rect.height()), (10.0, 20.0, 792.0, 612.0), "landscape, same corner");
        let texts = frame(&mut app, &ctx, vec![]);
        assert!(texts.iter().any(|(t, _)| t == "Letter"), "still Letter, turned: {texts:?}");
        app.run("artboard.setProps", json!({"index": 0, "width": 333})).unwrap();
        assert!(frame(&mut app, &ctx, vec![]).iter().any(|(t, _)| t == "Custom"));
    }

    /// #602: Edit Artboards shows Move and Scale Artwork with Artboard; with Scale on, a new size
    /// (here the other orientation) takes the art on the artboard along.
    #[test]
    fn edit_artboards_scales_the_art_with_scale_artwork_with_artboard() {
        let mut app = VectorcraftApp::new(Session::new(), Default::default());
        app.run("file.new", json!({"width": 200, "height": 100})).unwrap();
        let r = app.run("shape.rectangle", json!({"x": 20, "y": 20, "width": 40, "height": 40})).unwrap()["id"].as_u64().unwrap();
        app.select_tool("artboard");
        let ctx = egui::Context::default();
        let texts = frame(&mut app, &ctx, vec![]);
        assert!(texts.iter().any(|(t, _)| t == "Move Artwork with Artboard"), "{texts:?}");
        assert_eq!(app.session.tool_options()["scaleArt"], false);
        click(&mut app, &ctx, &texts, "Scale Artwork with Artboard");
        assert_eq!(app.session.tool_options()["scaleArt"], true);
        // Portrait: 100 × 200, the art scaled by ½ across and 2 down.
        let texts = frame(&mut app, &ctx, vec![]);
        let row = texts.iter().find(|(t, _)| t == "Preset:").map(|(_, r)| *r).unwrap();
        let portrait = ctx.viewport(|vp| {
            let mut r: Vec<Rect> = vp
                .prev_pass
                .widgets
                .layers()
                .flat_map(|(_, w)| w.iter())
                .filter(|w| w.sense.senses_click() && w.rect.y_range().contains(row.center().y) && w.rect.left() > row.right())
                .map(|w| w.rect)
                .collect();
            r.sort_by(|a, b| a.left().total_cmp(&b.left()));
            r[r.len() - 2].center()
        });
        let press = |pressed| Event::PointerButton { pos: portrait, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        frame(&mut app, &ctx, vec![Event::PointerMoved(portrait), press(true)]);
        frame(&mut app, &ctx, vec![press(false)]);
        let d = &app.session.active().unwrap().doc;
        let ab = d.artboards[0].rect;
        assert_eq!((ab.width(), ab.height()), (100.0, 200.0));
        let b = d.node(vectorcraft_doc::NodeId(r)).unwrap().geometric_bounds().unwrap();
        assert_eq!((b.x0, b.y0, b.width(), b.height()), (10.0, 40.0, 20.0, 80.0));
    }
}
