//! The Home icon shows the Home screen over open documents; Cmd+N opens the New Document dialog.

use serde_json::json;

use crate::{VectorcraftApp, canvas};

fn app_with_doc() -> VectorcraftApp {
    let mut app = VectorcraftApp::new(vectorcraft_engine::Session::new(), crate::Services::default());
    app.run("file.new", json!({})).unwrap();
    app
}

#[test]
fn home_temporarily_hides_drawing_chrome_and_preserves_workspace_and_errors() {
    let mut app = app_with_doc();
    app.ui.open_panel = Some("imageTrace".into());
    let before = (app.ui.control_bar, app.ui.toolbar, app.ui.dock, app.ui.status_bar, app.ui.open_panel.clone());
    let ctx = egui::Context::default();
    let draw = |app: &mut VectorcraftApp| {
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            app.logic(ui.ctx());
            app.ui(ui);
        });
        out.textures_delta.clear();
        crate::tests_removeanchors::shapes_text(&out.shapes.into_iter().map(|s| s.shape).collect::<Vec<_>>())
    };
    for _ in 0..3 {
        draw(&mut app);
    }
    assert!(draw(&mut app).iter().any(|(s, _)| s == "Properties"));
    app.run("app.home", json!({})).unwrap();
    app.error("Synthetic open error");
    for _ in 0..3 {
        draw(&mut app);
    }
    let texts = draw(&mut app);
    assert!(!texts.iter().any(|(s, _)| matches!(s.as_str(), "Properties" | "Select an image to trace")));
    assert!(texts.iter().any(|(s, _)| s == "Synthetic open error"));
    assert_eq!(before, (app.ui.control_bar, app.ui.toolbar, app.ui.dock, app.ui.status_bar, app.ui.open_panel.clone()));
    app.ui.home = None;
    for _ in 0..3 {
        draw(&mut app);
    }
    assert!(draw(&mut app).iter().any(|(s, _)| s == "Properties"));
    assert_eq!(app.session.documents().len(), 1);
}

/// Draw one canvas frame; whether it drew the document (else the Home screen).
fn shows_document(app: &mut VectorcraftApp) -> bool {
    app.canvas_rect = None;
    let ctx = egui::Context::default();
    crate::theme::install_fonts(&ctx);
    let raw = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0))), ..Default::default() };
    let mut out = ctx.run_ui(raw, |ui| canvas::show(app, ui));
    out.textures_delta.clear();
    app.canvas_rect.is_some()
}

#[test]
fn home_shows_over_open_documents_until_a_document_is_chosen() {
    let mut app = app_with_doc();
    assert!(shows_document(&mut app));
    app.run("app.home", json!({})).unwrap();
    assert!(!shows_document(&mut app), "Home replaces the canvas");
    assert_eq!(app.session.documents().len(), 1, "the document stays open");
    assert!(app.ui.dialog.is_none(), "Home is not the New Document dialog");
    // Choosing the document's tab returns to it.
    app.ui.home = None;
    assert!(shows_document(&mut app));
    // A new document (from New or Open) replaces Home too.
    app.run("app.home", json!({})).unwrap();
    app.run("file.new", json!({})).unwrap();
    assert!(shows_document(&mut app));
    assert!(app.ui.home.is_none());
}

/// Draw one canvas frame; whether it drew any text (the Home screen's labels; an empty window
/// draws none).
fn draws_text(app: &mut VectorcraftApp) -> bool {
    fn has_text(s: &egui::Shape) -> bool {
        match s {
            egui::Shape::Text(_) => true,
            egui::Shape::Vec(v) => v.iter().any(has_text),
            _ => false,
        }
    }
    app.canvas_rect = None;
    let ctx = egui::Context::default();
    crate::theme::install_fonts(&ctx);
    let raw = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0))), ..Default::default() };
    let mut out = ctx.run_ui(raw, |ui| canvas::show(app, ui));
    out.textures_delta.clear();
    out.shapes.iter().any(|c| has_text(&c.shape))
}

/// General › Show The Home Screen When No Documents Are Open (#394): off, an app with no document
/// shows an empty window instead of the Home screen, and the Home button still opens it.
#[test]
fn home_screen_without_documents_follows_its_preference() {
    let mut app = VectorcraftApp::new(vectorcraft_engine::Session::new(), crate::Services::default());
    assert!(app.session.active().is_none());
    assert!(draws_text(&mut app), "Home with no document open (the default)");
    assert!(crate::menus::home_showing(&app));
    app.session.execute("prefs.set", &json!({"key": "showHomeScreen", "value": false})).unwrap();
    assert!(!draws_text(&mut app), "off: an empty window");
    assert!(!shows_document(&mut app));
    assert!(!crate::menus::home_showing(&app), "the Home button isn't lit");
    app.run("app.home", json!({})).unwrap();
    assert!(draws_text(&mut app), "the Home button still shows the Home screen");
    app.run("file.new", json!({})).unwrap();
    assert!(shows_document(&mut app));
    assert!(app.ui.home.is_none());
    app.run("file.close", json!({})).unwrap();
    assert!(app.session.active().is_none());
    assert!(!draws_text(&mut app), "closing the last document leaves the window empty");
    app.session.execute("prefs.set", &json!({"key": "showHomeScreen", "value": true})).unwrap();
    assert!(draws_text(&mut app), "on again: Home");
}

#[test]
fn cmd_n_opens_the_new_document_dialog() {
    assert_eq!(crate::shortcut_editor::command_for_key("Cmd+N"), Some("file.newDialog"));
    let mut app = app_with_doc();
    app.run("file.newDialog", json!({})).unwrap();
    assert_eq!(app.ui.dialog.as_ref().map(|d| d.kind.as_str()), Some("newDocument"));
    assert_eq!(app.session.documents().len(), 1, "no document is made until the dialog's OK");
}

/// One Home screen frame (no document open) with `events`: the texts drawn and where.
fn home_texts(app: &mut VectorcraftApp, ctx: &egui::Context, events: Vec<egui::Event>) -> Vec<(String, egui::Rect)> {
    home_texts_sized(app, ctx, events, egui::vec2(1000.0, 900.0))
}

fn home_texts_sized(app: &mut VectorcraftApp, ctx: &egui::Context, events: Vec<egui::Event>, size: egui::Vec2) -> Vec<(String, egui::Rect)> {
    fn walk(s: &egui::Shape, out: &mut Vec<(String, egui::Rect)>) {
        match s {
            egui::Shape::Text(t) => out.push((t.galley.text().to_string(), t.visual_bounding_rect())),
            egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
            _ => {}
        }
    }
    let raw = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)), events, ..Default::default() };
    let mut out = ctx.run_ui(raw, |ui| canvas::show(app, ui));
    out.textures_delta.clear();
    let mut texts = vec![];
    out.shapes.iter().for_each(|c| walk(&c.shape, &mut texts));
    texts
}

/// The Home screen lists the first recent files (#663) by name; a click opens it,
/// and one that can't be opened says so. Without files, show the empty state.
#[test]
fn home_lists_recent_files_and_a_click_opens_one() {
    let mut app = VectorcraftApp::new(vectorcraft_engine::Session::new(), crate::Services::default());
    let ctx = egui::Context::default();
    crate::theme::install_fonts(&ctx);
    let has = |texts: &[(String, egui::Rect)], s: &str| texts.iter().any(|(t, _)| t == s);
    assert!(has(&home_texts(&mut app, &ctx, vec![]), "No recent items"), "none: empty state");
    let dir = std::env::temp_dir().join("vectorcraft-home-recent");
    let missing = dir.join("Gone.svg").to_string_lossy().into_owned();
    app.ui.recent_files = (0..9).map(|i| dir.join(format!("Drawing {i}.svg")).to_string_lossy().into_owned()).collect();
    app.ui.recent_files.insert(0, missing);
    let texts = home_texts(&mut app, &ctx, vec![]);
    assert!(has(&texts, "Recent") && has(&texts, "Gone.svg") && has(&texts, "Drawing 3.svg"), "{texts:?}");
    assert!(!has(&texts, "Drawing 4.svg"), "the first five only");
    assert!(!has(&texts, &dir.to_string_lossy()), "folders are only exposed in hover tooltips");
    let at = texts.iter().find(|(t, _)| t == "Gone.svg").map(|(_, r)| r.center()).unwrap();
    let press = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    home_texts(&mut app, &ctx, vec![egui::Event::PointerMoved(at), press(true)]);
    home_texts(&mut app, &ctx, vec![press(false)]);
    assert!(app.session.documents().is_empty());
    assert!(!app.ui.status.is_empty(), "a file that can't be opened says so");
}

#[test]
fn recent_row_opens_its_file_and_updates_the_order() {
    let mut app = VectorcraftApp::new(
        vectorcraft_engine::Session::new(),
        crate::Services {
            read: Some(Box::new(|_| Ok(br#"<svg xmlns="http://www.w3.org/2000/svg" width="80" height="40"/>"#.to_vec()))),
            ..Default::default()
        },
    );
    app.ui.recent_files = vec!["/art/New.svg".into(), "/art/Older.svg".into()];
    let ctx = egui::Context::default();
    crate::theme::install_fonts(&ctx);
    let texts = home_texts(&mut app, &ctx, vec![]);
    let at = texts.iter().find(|(t, _)| t == "Older.svg").map(|(_, r)| r.center()).unwrap();
    let press = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    home_texts(&mut app, &ctx, vec![egui::Event::PointerMoved(at), press(true)]);
    home_texts(&mut app, &ctx, vec![press(false)]);
    assert_eq!(app.session.documents().len(), 1);
    assert_eq!(app.ui.recent_files[0], "/art/Older.svg");
    assert!(!crate::menus::home_showing(&app));
}

#[test]
fn recent_rows_keep_their_vertical_order_and_obey_the_display_limit() {
    let mut app = VectorcraftApp::new(vectorcraft_engine::Session::new(), crate::Services::default());
    app.ui.recent_files = (0..6).map(|i| format!("/private/art/{i}-a-very-long-file-name-without-enough-space.svg")).collect();
    let ctx = egui::Context::default();
    crate::theme::install_fonts(&ctx);
    let texts = home_texts_sized(&mut app, &ctx, vec![], egui::vec2(400.0, 1400.0));
    let names: Vec<_> = texts.iter().filter(|(s, _)| s.contains("very-long-file-name")).collect();
    assert_eq!(names.len(), 5);
    assert!(names.windows(2).all(|w| w[1].1.top() > w[0].1.bottom()), "recent files use separate rows");
    assert!(names.iter().all(|(_, r)| r.height() < 20.0), "rows keep long names on one line");
    app.session.prefs.recent_files_count = 0;
    let texts = home_texts(&mut app, &ctx, vec![]);
    assert!(!texts.iter().any(|(s, _)| s.contains("very-long-file-name")));
}

#[test]
fn recent_manager_can_remove_one_item_and_then_clear_the_full_list() {
    let mut app = VectorcraftApp::new(vectorcraft_engine::Session::new(), crate::Services::default());
    app.ui.recent_files = (0..30).map(|i| format!("/private/qa/Drawing {i}.svg")).collect();
    let ctx = egui::Context::default();
    crate::theme::install_fonts(&ctx);
    let click = |app: &mut VectorcraftApp, label: &str| {
        let texts = home_texts(app, &ctx, vec![]);
        let at = texts.iter().find(|(t, _)| t == label).unwrap_or_else(|| panic!("missing {label}")).1.center();
        let press = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        home_texts(app, &ctx, vec![egui::Event::PointerMoved(at), press(true)]);
        home_texts(app, &ctx, vec![press(false)]);
        home_texts(app, &ctx, vec![]);
    };
    click(&mut app, "Manage");
    click(&mut app, "Drawing 0.svg");
    click(&mut app, "Remove Selected");
    assert_eq!(app.ui.recent_files.len(), 29);
    assert!(app.ui.recent_files[0].ends_with("Drawing 1.svg"));
    click(&mut app, "Select All");
    click(&mut app, "Remove Selected");
    assert!(app.ui.recent_files.is_empty());
    click(&mut app, "Done");
    assert!(home_texts(&mut app, &ctx, vec![]).iter().any(|(t, _)| t == "No recent items"));
}

#[test]
fn home_errors_can_retry_and_transient_notices_expire_without_restoring_old_status() {
    let reads = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let count = reads.clone();
    let mut app = VectorcraftApp::new(
        vectorcraft_engine::Session::new(),
        crate::Services {
            read: Some(Box::new(move |_| {
                if count.fetch_add(1, std::sync::atomic::Ordering::SeqCst) == 0 {
                    Err("Synthetic open error".into())
                } else {
                    Ok(br#"<svg xmlns="http://www.w3.org/2000/svg" width="80" height="40"/>"#.to_vec())
                }
            })),
            ..Default::default()
        },
    );
    assert!(crate::io::open_path(&mut app, "/synthetic/retry.svg").is_err());
    let notice = app.ui.home_notice.as_ref().unwrap();
    assert!(notice.error && notice.expires.is_none());
    assert_eq!(notice.retry_path.as_deref(), Some("/synthetic/retry.svg"));
    let ctx = egui::Context::default();
    crate::theme::install_fonts(&ctx);
    home_texts(&mut app, &ctx, vec![]);
    let mut buttons = crate::toolbar::tests::widget_rects(&ctx, egui::vec2(24.0, 24.0));
    buttons.sort_by(|a, b| a.left().total_cmp(&b.left()));
    assert_eq!(buttons.len(), 2);
    let at = buttons[0].center();
    for pressed in [true, false] {
        home_texts(
            &mut app,
            &ctx,
            vec![
                egui::Event::PointerMoved(at),
                egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() },
            ],
        );
    }
    assert_eq!(reads.load(std::sync::atomic::Ordering::SeqCst), 2);
    assert_eq!(app.session.documents().len(), 1);
    assert!(app.ui.home_notice.is_none());
    assert!(app.ui.status.is_empty(), "a successful retry clears the old failure from the drawing status bar too");
    app.run("app.home", json!({})).unwrap();
    app.status("Temporary success");
    app.ui.home_notice.as_mut().unwrap().expires = Some(0.0);
    assert!(!home_texts(&mut app, &ctx, vec![]).iter().any(|(s, _)| s == "Temporary success"));
    assert!(app.ui.home_notice.is_none());
    home_texts(&mut app, &ctx, vec![]);
    assert!(app.ui.home_notice.is_none(), "old status does not reappear");
}
