//! Save Changes (closing a modified document): Save / Don't Save / Cancel. The flow lives in
//! [`crate::unsaved`]; this is its face in the shared dialog frame.

use super::DialogSpec;

pub(super) const SPEC: DialogSpec = DialogSpec {
    heading: |_| tl!("Project has unsaved changes").into(),
    body: |_, ui, d| {
        let t = crate::theme::Tokens::get(ui.ctx());
        let name = d.str("name");
        let shown = compact_filename(&name);
        let label = ui.label(crate::i18n::fmt(tl!("Do you want to save the changes you made to “{name}”?"), &[("name", &shown)]));
        if shown != name {
            label.on_hover_text(name);
        }
        ui.add_space(4.0);
        ui.label(egui::RichText::new(tl!("Your changes will be lost if you don't save them.")).color(t.text_dim));
        false
    },
    confirm: |app, _| crate::unsaved::confirm(app),
    ok: Some("Save"),
    discard: Some("Don't Save"),
    // Keep the warning and all three decision buttons visible on small windows.
    max_width: Some(420.0),
    ..DialogSpec::FORM
};

/// Preserve both the identifiable start and the end (which usually includes the extension).
/// This affects only the prompt: the document's actual name and path stay intact.
fn compact_filename(name: &str) -> String {
    let len = name.chars().count();
    if len <= 54 {
        return name.to_owned();
    }
    let start: String = name.chars().take(36).collect();
    let end: String = name.chars().skip(len - 16).collect();
    format!("{start}…{end}")
}
