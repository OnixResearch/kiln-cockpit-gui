//! Tactical HUD interaction tests: palette, chords, help, rail, decisions, audit, logs.

mod flow;
mod keymap;

fn press(app: &mut crate::shell::CockpitApp, key: &str, modifiers: iced::keyboard::Modifiers) {
    drop(app.update(crate::shell::Message::KeyPressed(
        iced::keyboard::Key::Character(key.into()),
        modifiers,
    )));
}

fn press_named(app: &mut crate::shell::CockpitApp, named: iced::keyboard::key::Named) {
    drop(app.update(crate::shell::Message::KeyPressed(
        iced::keyboard::Key::Named(named),
        iced::keyboard::Modifiers::empty(),
    )));
}

fn send(app: &mut crate::shell::CockpitApp, msg: crate::shell::UiMsg) {
    drop(app.update(crate::shell::Message::Ui(msg)));
}

/// Title of the first proof-admitted palette mutation for the seeded snapshot.
fn admitted_mutation_title(app: &crate::shell::CockpitApp) -> Result<String, String> {
    let auth = app.caller_auth_context();
    let unavailable = crate::core::unavailable_machine_names(&app.snapshot.machines);
    crate::core::upgrade::build_palette_entries(&app.snapshot, &app.modules, &auth, &unavailable)
        .into_iter()
        .find(|e| {
            matches!(
                e.action,
                Some(crate::core::upgrade::PaletteAction::Mutation(_))
            )
        })
        .map(|e| e.title)
        .ok_or_else(|| "no admitted palette mutation".to_owned())
}

fn populated(
    tab: crate::core::CockpitTab,
) -> Result<crate::shell::CockpitApp, String> {
    crate::probe::seed::build_populated_app(tab)
}
