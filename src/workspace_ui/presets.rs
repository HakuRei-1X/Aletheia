use crate::model::Project;
use eframe::egui::containers::menu::{MenuButton, MenuConfig};
use eframe::egui::{self, RichText};
use sl_envy_engine::text_presets::{original_pages, PresetScope, NATIVE_PRESETS};

#[derive(Clone, Default)]
struct PresetMenu {
    page: usize,
    last_applied: Option<String>,
    scope: PresetScope,
}

pub fn style_presets(ui: &mut egui::Ui, project: &mut Project) -> bool {
    let state_id = ui.make_persistent_id("style_preset_menu");
    let mut menu = ui
        .data(|data| data.get_temp::<PresetMenu>(state_id))
        .unwrap_or_default();
    let original_pages = original_pages();
    let pages = original_pages.len() + 1;
    let mut applied = false;
    ui.label(RichText::new("Preset").strong());
    let label = menu
        .last_applied
        .as_ref()
        .map_or_else(|| "Presets".into(), |name| format!("Presets · {name}"));
    let slot = ui.painter().add(egui::Shape::Noop);
    let button = egui::Button::new(label).fill(egui::Color32::TRANSPARENT).stroke(egui::Stroke::NONE);
    let (response, popup) = MenuButton::from_button(button)
        .config(MenuConfig::new().close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside))
        .ui(ui, |ui| {
            let width = 278.0;
            ui.set_min_width(width);
            ui.set_max_width(width);
            let name = original_pages
                .get(menu.page)
                .map_or("Native presets", |page| &page.name);
            ui.horizontal(|ui| {
                let previous = ui
                    .add_sized([32.0, 30.0], crate::workspace_ui::action("‹"))
                    .on_hover_text("Previous preset group")
                    .clicked();
                let title_width = width - 64.0 - 2.0 * ui.spacing().item_spacing.x;
                ui.add_sized(
                    [title_width, 30.0],
                    egui::Label::new(
                        RichText::new(format!("{name}  ·  {} / {pages}", menu.page + 1)).strong(),
                    )
                    .wrap(),
                );
                let next = ui
                    .add_sized([32.0, 30.0], crate::workspace_ui::action("›"))
                    .on_hover_text("Next preset group")
                    .clicked();
                if previous {
                    menu.page = (menu.page + pages - 1) % pages;
                } else if next {
                    menu.page = (menu.page + 1) % pages;
                }
            });
            ui.separator();
            if let Some(page) = original_pages.get(menu.page) {
                for preset in &page.presets {
                    if ui
                        .add_sized(
                            [width, 33.0],
                            super::option_button(
                                menu.last_applied.as_deref() == Some(preset.name.as_str()),
                                &preset.name,
                            ),
                        )
                        .clicked()
                    {
                        preset.apply(project, &menu.scope);
                        menu.last_applied = Some(preset.name.clone());
                        applied = true;
                        ui.close();
                    }
                }
                ui.label(
                    RichText::new(
                        "Installed fonts apply; Google fonts fall back to Liberation Sans. Glass effects are pending.",
                    )
                    .small()
                    .color(super::TEXT),
                );
            } else {
                applied = native_presets(ui, project, &mut menu.last_applied, &menu.scope, width);
            }
        });
    ui.painter().set(slot, super::button_face(ui, &response, popup.is_some(), false));
    ui.collapsing("Preset settings", |ui| {
        for (label, enabled) in [
            ("Text", &mut menu.scope.text),
            ("Outline & shadow", &mut menu.scope.outline),
            ("Glow", &mut menu.scope.glow),
            ("Box", &mut menu.scope.boxes),
            ("Position & fade", &mut menu.scope.position),
            ("Animation", &mut menu.scope.animation),
            ("Video effects", &mut menu.scope.video),
            ("Motion blur", &mut menu.scope.motion_blur),
        ] {
            ui.checkbox(enabled, label);
        }
    });
    ui.data_mut(|data| data.insert_temp(state_id, menu));
    applied
}

fn native_presets(
    ui: &mut egui::Ui,
    project: &mut Project,
    last_applied: &mut Option<String>,
    scope: &PresetScope,
    width: f32,
) -> bool {
    for preset in NATIVE_PRESETS {
        if ui
            .add_sized(
                [width, 33.0],
                super::option_button(last_applied.as_deref() == Some(preset.name), preset.name),
            )
            .clicked()
        {
            preset.apply(project, scope);
            *last_applied = Some(preset.name.into());
            ui.close();
            return true;
        }
    }
    false
}
