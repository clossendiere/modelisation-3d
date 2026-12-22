//! Web defaults and direct actions shared by the two beginner ribbon states.
use crate::{SolveApp, browser, scenario, ui_kit};
use serde_json::json;

#[cfg(any(target_arch = "wasm32", test))]
pub(crate) fn web_defaults(app: &mut SolveApp, migrated: bool) {
    if !migrated {
        if app.preferences.language == "en" {
            app.preferences.language = "fr".into();
        }
        if app.preferences.theme == "dark" {
            app.preferences.theme = "light".into();
        }
    }
    if matches!(app.preferences.theme.as_str(), "light" | "dark") {
        app.ui.dark = app.preferences.theme == "dark";
    }
}

pub(crate) fn action(app: &mut SolveApp, ui: &mut egui::Ui, tab: &str, response: egui::Response) {
    match tab {
        "MEASURE" => {
            scenario::publish_target("button:inspect.measure", response.rect);
            if response.clicked() {
                app.start_at("inspect.measure", Some(response.rect));
            }
        }
        "INSERT" | "LAYERS" => {
            ui_kit::Menu::button_with(ui, |_, _| response, |ui| {
                ui.set_min_width(crate::context_menu::LIST_W);
                if tab == "INSERT" {
                    insert(app, ui);
                } else {
                    layers(app, ui);
                }
            });
        }
        _ => {}
    }
}

const INSERT: [(&str, &str); 4] = [
    ("canvas.insert", "ui.beginner_image"),
    ("canvas.edit", "ui.beginner_edit_image"),
    ("sketch.insert_dxf", "cmd.sketch_insert_dxf"),
    ("sketch.insert_svg", "cmd.sketch_insert_svg"),
];

fn insert(app: &mut SolveApp, ui: &mut egui::Ui) {
    for (id, label) in INSERT {
        let Some(command) = solidcraft_engine::find_command(id) else { continue };
        let enabled = command.info(&app.session).enabled && (id != "canvas.edit" || !app.session.doc.canvases.is_empty());
        let key = crate::keymap::display_for(app, id).unwrap_or_default();
        let response = ui_kit::command_menu_button(ui, id, app.tr(label), command.icon, &key, enabled);
        scenario::publish_target(&format!("toolbar:{id}"), response.rect);
        if enabled && response.clicked() {
            ui.close();
            app.start_at(id, Some(response.rect));
        }
    }
    let note = ui_kit::command_menu_button(ui, "beginner.remark", app.tr("ui.beginner_remark"), "text", "", true);
    scenario::publish_target("toolbar:beginner.remark", note.rect);
    if note.clicked() {
        ui.close();
        app.remark = Some(Remark::new(app));
    }
}

/// List the document's existing drawing and image layers, using the same eye state
/// and undoable commands as the browser. Never hide the drawing being edited.
fn layers(app: &mut SolveApp, ui: &mut egui::Ui) {
    use solidcraft_engine::doc::FeatureKind;
    let mut rows = Vec::new();
    for f in &app.session.doc.features {
        if matches!(f.kind, FeatureKind::Sketch { .. }) {
            rows.push((false, f.id, crate::i18n::tr_name(&f.name), browser::sketch_visible(app, f.id)));
        }
    }
    for c in &app.session.doc.canvases {
        rows.push((true, c.id, crate::i18n::tr_name(&c.name), c.visible));
    }
    if rows.is_empty() {
        ui_kit::text(ui, app.tr("ui.beginner_empty_layers"), ui_kit::Text::Note("empty_layers"));
        return;
    }
    egui::ScrollArea::vertical().max_height(ui.ctx().content_rect().height() * 0.6).show(ui, |ui| {
        for (image, id, name, visible) in rows {
            let kind = if image { "image" } else { "sketch" };
            let handle = format!("layer:{kind}:{id}");
            let mut item = ui_kit::MenuItem::new(&handle, &name, "");
            item.enabled = image || app.session.active_sketch != Some(id);
            item.checked = Some(visible || !item.enabled);
            let response = item.show(ui);
            scenario::publish_target(&handle, response.rect);
            if item.enabled && response.clicked() {
                if image {
                    let _ = app.run("canvas.edit", json!({"canvas": id, "visible": !visible}));
                } else {
                    browser::set_sketch_visible(app, id, !visible);
                }
                ui.close();
            }
        }
    });
}

// A document note must never produce contours in DXF or change the model.
const REMARK: &str = "fr.clossendiere.remarque";

pub(crate) struct Remark {
    text: String,
    error: Option<String>,
}

impl Remark {
    fn new(app: &SolveApp) -> Self {
        let text = app.session.doc.metadata.get(REMARK).and_then(|v| v.get("text")).and_then(|v| v.as_str()).unwrap_or_default();
        Self { text: text.into(), error: None }
    }

    fn apply(&self, app: &mut SolveApp) -> Result<(), String> {
        if self.text == Self::new(app).text {
            return Ok(());
        }
        if self.text.trim().is_empty() {
            app.run("document.metadata.remove", json!({"key": REMARK}))?;
        } else {
            app.run("document.metadata.set", json!({"key": REMARK, "value": {"text": self.text}}))?;
        }
        Ok(())
    }
}

pub(crate) fn show_remark(app: &mut SolveApp, ctx: &egui::Context) {
    let Some(mut note) = app.remark.take() else { return };
    let title = app.tr("ui.beginner_remark");
    let (closed, choice) = ui_kit::Window::new(egui::Id::new("beginner_remark"), "text", title).fields().show(ctx, true, |ui| {
        ui_kit::multiline_text_field(ui, app.tr("ui.text"), egui::Id::new("beginner_remark_text"), &mut note.text);
        if let Some(reason) = &note.error {
            ui_kit::text(ui, reason, ui_kit::Text::Report("remark_error", true));
        }
    });
    if closed || choice == ui_kit::Action::Cancel {
        return;
    }
    if choice == ui_kit::Action::Ok {
        match note.apply(app) {
            Ok(()) => return,
            Err(reason) => note.error = Some(reason),
        }
    }
    app.remark = Some(note);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scenario::Harness;

    fn start() -> Harness {
        let mut h = Harness::new();
        h.app.home.open = false;
        h.app.level = crate::workspace::PedagogicalLevel::Beginner;
        h.app.preferences.language = "fr".into();
        h.app.preferences.theme = "light".into();
        web_defaults(&mut h.app, true);
        h.settle();
        h
    }

    fn click(h: &mut Harness, handle: &str) {
        h.step(&json!({"click":{"handle":handle}})).unwrap();
        h.settle();
    }

    #[test]
    fn beginner_web_defaults_migrate_only_once() {
        let mut h = Harness::new();
        h.app.preferences.language = "en".into();
        h.app.preferences.theme = "dark".into();
        web_defaults(&mut h.app, false);
        assert_eq!(h.app.preferences.language, "fr");
        assert_eq!(h.app.preferences.theme, "light");
        assert!(!h.app.ui.dark);
        h.app.preferences.language = "en".into();
        h.app.preferences.theme = "dark".into();
        web_defaults(&mut h.app, true);
        assert!(h.app.ui.dark && h.app.preferences.language == "en");
    }

    #[test]
    fn beginner_french_menu_and_document_remark() {
        let mut h = start();
        for label in ["Insérer", "Mesurer", "Calques"] {
            assert!(h.widget(label).is_some(), "{label}");
        }
        click(&mut h, "tab:INSERT");
        for label in ["Image", "Modifier l’image", "Insérer un DXF", "Insérer un SVG", "Remarque"] {
            assert!(h.widget(label).is_some(), "{label}");
        }
        assert!(h.widget("Décalcomanie").is_none());
        click(&mut h, "toolbar:beginner.remark");
        let note = h.app.remark.as_mut().unwrap();
        note.text = "Vérifier la cote de 20 mm".into();
        h.step(&json!({"widget":"OK"})).unwrap();
        h.settle();
        assert!(h.app.remark.is_none());
        assert_eq!(Remark::new(&h.app).text, "Vérifier la cote de 20 mm");
        h.app.run("edit.undo", json!({})).unwrap();
        assert!(Remark::new(&h.app).text.is_empty());
    }

    #[test]
    fn beginner_measure_opens_the_tool_and_layers_toggle_a_sketch() {
        let mut h = start();
        h.app.run("sketch.create", json!({"plane":"XY"})).unwrap();
        let sketch = h.app.session.active_sketch.unwrap();
        h.app.run("sketch.rectangle.two_point", json!({"p0":[0,0],"p1":[20,10]})).unwrap();
        h.app.run("sketch.finish", json!({})).unwrap();
        h.settle();
        let was_visible = browser::sketch_visible(&h.app, sketch);
        click(&mut h, "tab:LAYERS");
        click(&mut h, &format!("layer:sketch:{sketch}"));
        assert_ne!(browser::sketch_visible(&h.app, sketch), was_visible);
        h.app.run("edit.undo", json!({})).unwrap();
        h.settle();
        click(&mut h, "button:inspect.measure");
        assert!(matches!(h.app.dialog.as_ref().map(|d| &d.kind), Some(crate::dialogs::Kind::Measure { .. })));
    }
}
