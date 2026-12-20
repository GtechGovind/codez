//! Story F11: change settings.

mod support;

use codez_app::{
    features::settings::state::{Field, KeyStatus, PLAN_FIRST, Page, SHELL, Search, Storage, key_status},
    models::{ANTHROPIC, OPENAI},
    preferences::Preferences,
};
use codez_backend::{Backend, domain::Settings, keys::Keys};
use support::test_keys;
use tempfile::TempDir;

/// A backend with its own folder and its own keys.
struct Setup {
    _home: TempDir,
    backend: Backend,
    keys: Keys,
}

impl Setup {
    fn new(name: &str) -> Self {
        let home = tempfile::tempdir().unwrap();
        let keys = test_keys(name);
        Self { backend: Backend::new(home.path(), keys.clone()), keys, _home: home }
    }
}

#[test]
fn a_rejected_key_keeps_the_old_one() {
    let Setup { backend, keys, .. } = &Setup::new("settings-key");
    backend.set_api_key(ANTHROPIC.key_model, "old-key").unwrap();

    let refused = backend.set_api_key(ANTHROPIC.key_model, "  ").unwrap_err();

    assert_eq!(refused.to_string(), "the API key is empty");
    assert_eq!(keys.get(ANTHROPIC.id).unwrap().as_deref(), Some("old-key"));
}

#[test]
fn a_key_the_provider_refused_is_shown_as_rejected() {
    let connected = [ANTHROPIC.id].into();
    let rejected = [ANTHROPIC.id].into();
    let nothing = [].into();

    assert_eq!(key_status(ANTHROPIC, Some(&connected), &rejected), KeyStatus::Rejected);
    assert_eq!(key_status(ANTHROPIC, Some(&connected), &nothing), KeyStatus::Connected);
    assert_eq!(key_status(OPENAI, Some(&connected), &nothing), KeyStatus::Missing);
    assert_eq!(key_status(OPENAI, None, &nothing), KeyStatus::Checking);
}

#[test]
fn wrong_settings_are_refused_in_the_ui() {
    let Setup { backend, .. } = &Setup::new("settings-wrong");
    backend.save_settings(&Settings::default()).unwrap();
    // As the view does it: first the field, then the backend.
    let type_in = |field: Field, text: &str| {
        let (mut settings, mut preferences) = (backend.settings().unwrap(), Preferences::default());
        field.edit(text, &mut settings, &mut preferences)?;
        backend.save_settings(&settings)
    };

    for (field, text, reason) in [
        (Field::CommandTimeout, "0", "at least 1 second"),
        (Field::CommandTimeout, "soon", "\"soon\" is not a number"),
        (Field::OutputLimit, "0", "at least 1 KB"),
        (Field::OutputLimit, "-5", "at least 1 KB"),
        (Field::OutputLimit, "inf", "at least 1 KB"),
        (Field::OutputLimit, "1e30", "at most 10000 KB"),
        (Field::Endpoint, "localhost:8000", "must start with http"),
        (Field::Shell, "C:/nowhere/bash.exe", "there is no program at C:/nowhere/bash.exe"),
        (Field::TextSize, "40", "from 12 to 20"),
        (Field::TextSize, "NaN", "from 12 to 20"),
    ] {
        let refused = type_in(field, text).unwrap_err().to_string();
        assert!(refused.contains(reason), "{field:?} {text}: {refused}");
    }
    assert_eq!(backend.settings().unwrap(), Settings::default(), "the old values stay");

    type_in(Field::CommandTimeout, " 300 ").unwrap();
    type_in(Field::Endpoint, "http://localhost:8000/v1").unwrap();
    let settings = backend.settings().unwrap();
    assert_eq!(settings.command_timeout_s, 300);
    assert_eq!(Field::Endpoint.text(&settings, &Preferences::default()), "http://localhost:8000/v1");

    type_in(Field::Endpoint, "").unwrap();
    assert_eq!(backend.settings().unwrap().endpoint, None, "empty means none");
}

#[test]
fn numbers_have_units_and_separators() {
    let (mut settings, mut preferences) = (Settings::default(), Preferences::default());
    assert_eq!(Field::OutputLimit.text(&settings, &preferences), "16");
    assert_eq!(Field::OutputLimit.unit(), Some("KB"));
    assert!(Field::OutputLimit.about(&settings).unwrap().contains("4,000 tokens"));

    for (typed, bytes, shown) in
        [("1,200", 1_200_000, "1,200"), ("64 KB", 64_000, "64"), ("32.768", 32_768, "32.768")]
    {
        Field::OutputLimit.edit(typed, &mut settings, &mut preferences).unwrap();
        assert_eq!(settings.output_limit, bytes);
        assert_eq!(Field::OutputLimit.text(&settings, &preferences), shown);
    }
    Field::CommandTimeout.edit("3,600", &mut settings, &mut preferences).unwrap();
    assert_eq!(settings.command_timeout_s, 3_600);
    assert_eq!(Field::CommandTimeout.text(&settings, &preferences), "3,600");
}

#[test]
fn a_field_is_the_index_of_its_input() {
    for (index, field) in Field::ALL.into_iter().enumerate() {
        assert_eq!(field as usize, index);
    }
}

#[test]
fn settings_search_finds_rows() {
    let search = Search::new(" shell ");
    assert_eq!(search.pages(), [Page::Agent]);
    let found: Vec<_> = Page::Agent.rows().into_iter().filter(|row| search.finds(row)).collect();
    assert_eq!(found, [SHELL]);

    assert_eq!(Search::new("BASH").pages(), [Page::Agent], "other words find it too");
    assert_eq!(Search::new("nothing has this").pages(), []);

    let everything = Search::default();
    assert_eq!(everything.pages(), Page::ALL);
    assert!(!everything.finds(&SHELL), "without a search nothing is highlighted");
}

#[test]
fn storage_counts_all_files() {
    let home = tempfile::tempdir().unwrap();
    std::fs::create_dir(home.path().join("outputs")).unwrap();
    std::fs::write(home.path().join("session.json"), [0; 1000]).unwrap();
    std::fs::write(home.path().join("outputs/1.txt"), [0; 2000]).unwrap();

    let storage = Storage::of(home.path());

    assert_eq!(storage, Storage { files: 2, bytes: 3000 });
    assert_eq!(storage.size(), "3 KB");
    assert_eq!(Storage { files: 1, bytes: 38 * 1024 * 1024 }.size(), "38 MB");
}

#[test]
fn plan_first_is_a_switch_on_the_agent_page_and_is_saved() {
    let search = Search::new("plan");
    assert_eq!(search.pages(), [Page::Agent]);
    let found: Vec<_> = Page::Agent.rows().into_iter().filter(|row| search.finds(row)).collect();
    assert_eq!(found, [PLAN_FIRST]);
    assert_eq!(Search::new("approve").pages(), [Page::Agent], "other words find it too");

    let setup = Setup::new("plan-first-switch");
    assert!(setup.backend.settings().unwrap().plan_first, "on by default");
    let off = Settings { plan_first: false, ..setup.backend.settings().unwrap() };
    setup.backend.save_settings(&off).unwrap();
    assert!(!setup.backend.settings().unwrap().plan_first, "off is kept");
    let on = Settings { plan_first: true, ..off };
    setup.backend.save_settings(&on).unwrap();
    assert!(setup.backend.settings().unwrap().plan_first, "and on again");
}
